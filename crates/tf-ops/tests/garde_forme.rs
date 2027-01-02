//! **Peindre en gardant la forme** (`garde_forme.rs`) : une dalle, un
//! escalier, un quart de bloc repeints restent ce qu'ils sont, dans la
//! nouvelle matière. La règle pure d'abord, puis le monde écrit, croisé case
//! par case à elle — pour chaque peintre.

use std::collections::{BTreeMap, BTreeSet};

use tf_anvil::Interner;
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{
    besoin_du_pack, construire, descripteur, Composee, Params, Travail, Valeur,
};
use tf_ops::edition::{appliquer, copier, Erreur};
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::garde_forme::{forme_du_nom, garder_la_forme, occupation_de, SUFFIXES_DE_FORME};
use tf_ops::plan::Plan;
use tf_ops::{Forme, Issue, Masque, Motif, Noms};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

type St = Staging<MemorySource, MemorySource>;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };
const AIR: &str = "minecraft:air";

const BAS: u8 = 0x0F;
const HAUT: u8 = 0xF0;
const PLEINE: u8 = 0xFF;
const FACINGS: [&str; 4] = ["north", "east", "south", "west"];
const SHAPES: [&str; 5] = [
    "straight",
    "inner_left",
    "inner_right",
    "outer_left",
    "outer_right",
];
const ARETES: [&str; 4] = ["bottom_south", "bottom_north", "top_east", "north_west"];

fn bit(x: u8, y: u8, z: u8) -> u8 {
    1 << (y * 4 + z * 2 + x)
}

/// Le côté `f` d'une couche : nord z = 0, est x = 1, sud z = 1, ouest x = 0.
fn cote(f: usize, y: u8) -> u8 {
    let mut m = 0;
    for z in 0..2 {
        for x in 0..2 {
            let dedans = match f {
                0 => z == 0,
                1 => x == 1,
                2 => z == 1,
                _ => x == 0,
            };
            if dedans {
                m |= bit(x, y, z);
            }
        }
    }
    m
}

fn oppose(f: usize) -> usize {
    (f + 2) % 4
}

/// Un pack qui sait les NOMS et les FORMES : ce que la table des règles
/// donne à l'application.
struct Pack {
    declarees: BTreeMap<String, tf_blocks::Declarees>,
    formes: BTreeMap<String, Vec<(String, u8)>>,
}

impl Noms for Pack {
    fn declarees(&self, nom: &str) -> Option<&tf_blocks::Declarees> {
        self.declarees.get(nom)
    }
    fn formes(&self, nom: &str) -> Option<&[(String, u8)]> {
        self.formes.get(nom).map(Vec::as_slice)
    }
}

fn declarees(v: &[(&str, &[&str])]) -> tf_blocks::Declarees {
    v.iter()
        .map(|(k, vals)| {
            (
                k.to_string(),
                vals.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>(),
            )
        })
        .collect()
}

/// Pierre, granite, andésite, terre ; les escaliers des trois pierres, les
/// dalles du SERVEUR (droites et verticales) pour la pierre et le granite,
/// une dalle du jeu sans `vertical` pour l'andésite ; le quart de bloc du
/// serveur pour la pierre et le granite, aucun pour l'andésite.
fn pack() -> Pack {
    let mut d = BTreeMap::new();
    let mut f = BTreeMap::new();
    for n in ["stone", "granite", "andesite", "dirt"] {
        let nom = format!("minecraft:{n}");
        d.insert(nom.clone(), declarees(&[]));
        f.insert(nom.clone(), vec![(nom, PLEINE)]);
    }
    for n in ["stone", "granite", "andesite"] {
        let nom = format!("minecraft:{n}_stairs");
        d.insert(
            nom.clone(),
            declarees(&[
                ("facing", &FACINGS),
                ("half", &["bottom", "top"]),
                ("shape", &SHAPES),
            ]),
        );
        let mut v = Vec::new();
        for (i, facing) in FACINGS.iter().enumerate() {
            for half in ["bottom", "top"] {
                for shape in SHAPES {
                    let o = if half == "bottom" {
                        BAS | cote(i, 1)
                    } else {
                        HAUT | cote(i, 0)
                    };
                    v.push((
                        format!("{nom}|facing={facing},half={half},shape={shape}"),
                        o,
                    ));
                }
            }
        }
        f.insert(nom, v);
    }
    for n in ["stone", "granite"] {
        let nom = format!("minecraft:{n}_slab");
        d.insert(
            nom.clone(),
            declarees(&[
                ("facing", &FACINGS),
                ("type", &["bottom", "double", "top"]),
                ("vertical", &["false", "true"]),
            ]),
        );
        let mut v = Vec::new();
        for (i, facing) in FACINGS.iter().enumerate() {
            for ty in ["bottom", "double", "top"] {
                for vertical in ["false", "true"] {
                    let o = match (ty, vertical) {
                        ("double", _) => PLEINE,
                        ("bottom", "false") => BAS,
                        ("top", "false") => HAUT,
                        ("bottom", _) => cote(oppose(i), 0) | cote(oppose(i), 1),
                        _ => cote(i, 0) | cote(i, 1),
                    };
                    v.push((
                        format!("{nom}|facing={facing},type={ty},vertical={vertical}"),
                        o,
                    ));
                }
            }
        }
        f.insert(nom, v);
    }
    d.insert(
        "minecraft:andesite_slab".into(),
        declarees(&[("type", &["bottom", "double", "top"])]),
    );
    f.insert(
        "minecraft:andesite_slab".into(),
        vec![
            ("minecraft:andesite_slab|type=bottom".into(), BAS),
            ("minecraft:andesite_slab|type=double".into(), PLEINE),
            ("minecraft:andesite_slab|type=top".into(), HAUT),
        ],
    );
    for n in ["stone", "granite"] {
        let nom = format!("minefield:{n}_quarter_block");
        d.insert(
            nom.clone(),
            declarees(&[
                ("edge", &ARETES),
                ("north", &["false", "true"]),
                ("east", &["false", "true"]),
            ]),
        );
        let mut v: Vec<(String, u8)> = vec![
            (format!("{nom}|edge=bottom_south"), cote(2, 0)),
            (format!("{nom}|edge=bottom_north"), cote(0, 0)),
            (format!("{nom}|edge=top_east"), cote(1, 1)),
            (
                format!("{nom}|edge=north_west"),
                bit(0, 0, 0) | bit(0, 1, 0),
            ),
        ];
        // Les prolongements seuls ne remplissent rien : c'est le multipart.
        v.push((format!("{nom}|north=true"), 0));
        v.push((format!("{nom}|east=true"), 0));
        f.insert(nom, v);
    }
    Pack {
        declarees: d,
        formes: f,
    }
}

fn escalier(n: &str, facing: &str, half: &str, shape: &str) -> String {
    format!("minecraft:{n}_stairs|facing={facing},half={half},shape={shape}")
}

fn dalle(n: &str, facing: &str, ty: &str, vertical: bool) -> String {
    format!("minecraft:{n}_slab|facing={facing},type={ty},vertical={vertical}")
}

fn quart(n: &str, arete: &str) -> String {
    format!("minefield:{n}_quarter_block|east=false,edge={arete},north=false")
}

// ── la règle pure ───────────────────────────────────────────────────────────

/// **La forme se lit sur le nom** — et jamais sur un nom qui ne serait QUE
/// le suffixe. Un suffixe qui en finit un autre passe avant lui : sans ça,
/// un `_flat_stairs` du serveur deviendrait un escalier ordinaire.
#[test]
fn la_forme_se_lit_sur_le_nom() {
    for (nom, attendu) in [
        ("minecraft:stone_stairs", Some("_stairs")),
        ("minecraft:stone_slab", Some("_slab")),
        ("minefield:stone_quarter_block", Some("_quarter_block")),
        ("minefield:stone_flat_stairs", Some("_flat_stairs")),
        ("minecraft:oak_fence_gate", Some("_fence_gate")),
        ("minecraft:oak_fence", Some("_fence")),
        ("minecraft:cobblestone_wall", Some("_wall")),
        ("minecraft:oak_trapdoor", Some("_trapdoor")),
        ("oak_door", Some("_door")),
        ("minecraft:stone", None),
        ("minecraft:grass_block", None),
        ("minecraft:stone_bricks", None),
        ("minecraft:_slab", None),
        ("_stairs", None),
    ] {
        assert_eq!(forme_du_nom(nom), attendu, "{nom}");
    }
    for (i, a) in SUFFIXES_DE_FORME.iter().enumerate() {
        for b in &SUFFIXES_DE_FORME[i + 1..] {
            assert!(!b.ends_with(a), "{b} finit par {a} : il doit passer AVANT");
        }
    }
}

/// **Une forme garde ses propriétés et prend la matière** — par la règle de
/// « Remplacer en gardant l'état » : ce que l'arrivant déclare passe, ce
/// qu'il ne déclare pas tombe, sauf entre blocs de la même famille.
#[test]
fn une_forme_garde_ses_proprietes_et_prend_la_matiere() {
    let p = pack();
    let andesite = "minecraft:andesite";
    for (actuel, attendu) in [
        (
            escalier("stone", "east", "top", "outer_left"),
            escalier("andesite", "east", "top", "outer_left"),
        ),
        (
            escalier("stone", "west", "bottom", "straight"),
            escalier("andesite", "west", "bottom", "straight"),
        ),
        // La dalle du jeu ne déclare ni `facing` ni `vertical` : ils tombent,
        // et c'est juste, puisqu'elle remplit les mêmes huitièmes.
        (
            dalle("stone", "north", "top", false),
            "minecraft:andesite_slab|type=top".into(),
        ),
        (
            dalle("stone", "south", "double", true),
            "minecraft:andesite_slab|type=double".into(),
        ),
        // Un bloc sans forme prend la matière, comme au pinceau ordinaire.
        ("minecraft:stone".into(), andesite.into()),
        ("minecraft:dirt".into(), andesite.into()),
    ] {
        assert_eq!(
            garder_la_forme(andesite, &actuel, &p),
            Issue::Devient(attendu),
            "{actuel}"
        );
    }
    // Entre deux familles du serveur, la dalle verticale reste verticale.
    assert_eq!(
        garder_la_forme(
            "minecraft:granite",
            &dalle("stone", "east", "bottom", true),
            &p
        ),
        Issue::Devient(dalle("granite", "east", "bottom", true))
    );
    assert_eq!(
        garder_la_forme("minecraft:granite", &quart("stone", "top_east"), &p),
        Issue::Devient(quart("granite", "top_east"))
    );
    // Déjà ce qu'il deviendrait : rien à écrire.
    assert_eq!(garder_la_forme(andesite, andesite, &p), Issue::Hors);
    assert_eq!(
        garder_la_forme(
            "minecraft:stone",
            &escalier("stone", "east", "bottom", "straight"),
            &p
        ),
        Issue::Hors
    );
}

/// **Une forme que la matière n'a pas RESTE**, et se nomme : en faire un
/// bloc plein casserait la forme qu'on voulait garder. Et un arrivant qui
/// EXISTE mais ne remplit pas les mêmes huitièmes n'est pas la même forme :
/// la dalle verticale de pierre n'a pas d'équivalent dans la dalle du jeu.
#[test]
fn une_forme_que_la_matiere_n_a_pas_reste_et_se_nomme() {
    let p = pack();
    assert_eq!(
        garder_la_forme("minecraft:andesite", &quart("stone", "bottom_south"), &p),
        Issue::SansEquivalent("minecraft:andesite_quarter_block".into())
    );
    assert_eq!(
        garder_la_forme(
            "minecraft:andesite",
            &dalle("stone", "east", "bottom", true),
            &p
        ),
        Issue::SansEquivalent("minecraft:andesite_slab".into())
    );
    // Une matière que le pack ne connaît pas : ses formes non plus.
    assert_eq!(
        garder_la_forme(
            "minecraft:diorite",
            &escalier("stone", "east", "bottom", "straight"),
            &p
        ),
        Issue::SansEquivalent("minecraft:diorite_stairs".into())
    );
}

/// **Peindre AVEC une forme la pose telle quelle**, partout : un escalier n'a
/// pas de famille à offrir, et le geste dit ce qu'il pose.
#[test]
fn peindre_avec_une_forme_la_pose_telle_quelle() {
    let p = pack();
    let marche = escalier("andesite", "east", "bottom", "straight");
    for actuel in [
        "minecraft:stone".to_string(),
        dalle("stone", "north", "top", false),
        quart("stone", "north_west"),
    ] {
        assert_eq!(
            garder_la_forme(&marche, &actuel, &p),
            Issue::Devient(marche.clone()),
            "{actuel}"
        );
    }
    assert_eq!(garder_la_forme(&marche, &marche, &p), Issue::Hors);
}

/// **L'occupation se lit sur les propriétés que le pack CITE** : une variante
/// ne nomme pas `waterlogged`, un multipart remplit l'union de ses parties —
/// et ce que le pack ignore n'a pas d'occupation.
#[test]
fn l_occupation_se_lit_sur_les_proprietes_que_le_pack_cite() {
    let p = pack();
    let mouille = "minecraft:stone_stairs|facing=east,half=bottom,shape=straight,waterlogged=true";
    assert_eq!(occupation_de(&p, mouille), Some(BAS | cote(1, 1)));
    assert_eq!(
        occupation_de(&p, &quart("stone", "bottom_south")),
        Some(cote(2, 0))
    );
    assert_eq!(
        occupation_de(
            &p,
            "minefield:stone_quarter_block|east=true,edge=north_west,north=true"
        ),
        Some(bit(0, 0, 0) | bit(0, 1, 0)),
        "les prolongements ne remplissent rien de plus"
    );
    assert_eq!(occupation_de(&p, "minecraft:stone"), Some(PLEINE));
    assert_eq!(occupation_de(&p, "minecraft:diorite"), None, "bloc inconnu");
    assert_eq!(
        occupation_de(
            &p,
            "minecraft:stone_stairs|facing=up,half=bottom,shape=straight"
        ),
        None,
        "état que le pack ne cite pas"
    );
}

// ── le catalogue ────────────────────────────────────────────────────────────

const PEINTRES: [&str; 4] = ["peindre", "melanger", "degrade", "bruit"];

fn params_de(op: &str, formes: bool) -> Params {
    let mut p = descripteur(op).unwrap().defauts();
    p.poser("formes", Valeur::texte(if formes { "oui" } else { "non" }));
    match op {
        "peindre" => {
            p.poser("bloc", Valeur::texte("minecraft:andesite"));
        }
        "melanger" => {
            p.poser(
                "melange",
                Valeur::Melange(vec![
                    (3, "minecraft:andesite".into()),
                    (2, "minecraft:granite".into()),
                    (1, "minecraft:dirt".into()),
                ]),
            );
        }
        "degrade" | "bruit" => {
            p.poser(
                "blocs",
                Valeur::Melange(vec![
                    (1, "minecraft:andesite".into()),
                    (1, "minecraft:granite".into()),
                ]),
            );
            if op == "degrade" {
                p.poser("depuis", Valeur::Vecteur([0, -62, 0]));
                p.poser("vers", Valeur::Vecteur([20, -62, 0]));
            }
        }
        _ => {}
    }
    p
}

/// **Chaque peintre a l'interrupteur, éteint par défaut** — un journal
/// d'hier se rejoue comme hier —, et allumé il part par le MÊME masque et le
/// MÊME motif que le peintre ordinaire : seule l'exécution change.
#[test]
fn chaque_peintre_garde_les_formes_sur_demande() {
    for op in PEINTRES {
        let d = descripteur(op).unwrap();
        assert_eq!(
            d.defauts().get("formes"),
            Some(&Valeur::texte("non")),
            "{op}"
        );
        let mut i = Interner::new();
        let Travail::Direct { plan, .. } = construire(op, &params_de(op, false), &mut i).unwrap()
        else {
            panic!("{op} : éteint, c'est le plan ordinaire")
        };
        let Travail::Composee(Composee::GarderFormes { id, masque, motif }) =
            construire(op, &params_de(op, true), &mut i).unwrap()
        else {
            panic!("{op} : allumé, il garde les formes")
        };
        assert_eq!(id, op);
        assert_eq!(masque, plan.masque, "{op}");
        assert_eq!(motif, plan.motif, "{op}");
    }
}

/// **Le pack n'est attendu que s'il sert** : toujours pour le lissage en
/// formes, pour un peintre seulement interrupteur allumé, jamais pour une
/// opération qui n'a pas l'interrupteur — même si on le lui passe.
#[test]
fn le_pack_n_est_attendu_que_s_il_sert() {
    let lisser = descripteur("lisser-formes").unwrap().defauts();
    assert!(besoin_du_pack("lisser-formes", &lisser));
    for op in PEINTRES {
        assert!(!besoin_du_pack(op, &params_de(op, false)), "{op}");
        assert!(besoin_du_pack(op, &params_de(op, true)), "{op}");
    }
    let mut poser = descripteur("poser").unwrap().defauts();
    poser.poser("formes", Valeur::texte("oui"));
    assert!(!besoin_du_pack("poser", &poser));
    assert!(!besoin_du_pack("inconnue", &poser));
}

// ── le monde ────────────────────────────────────────────────────────────────

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

/// 32 × 32 colonnes, de −64 à −1, vidées.
fn monde() -> St {
    let t = Terrain {
        side: 2,
        sections: 4,
        ..Terrain::default()
    };
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
    let st = Staging::new(src, MemorySource::new());
    poser(&st, boite((0, -64, 0), (31, -1, 31)), AIR);
    st
}

fn poser(st: &St, b: BBox, bloc: &str) {
    let mut i = Interner::new();
    let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(i.intern(bloc)));
    appliquer(st, &SURFACE, Folder::Region, &b, &plan, &i).unwrap();
}

/// Le monde d'une boîte, PAR NOMS.
fn noms(st: &St, b: &BBox) -> BTreeMap<BlockPos, String> {
    let mut i = Interner::new();
    let p = copier(st, &SURFACE, Folder::Region, b, &mut i).unwrap();
    let mut out = BTreeMap::new();
    let mut k = 0;
    for y in b.min.y..=b.max.y {
        for z in b.min.z..=b.max.z {
            for x in b.min.x..=b.max.x {
                out.insert(
                    BlockPos::new(x, y, z),
                    i.resolve(p.blocs[k]).unwrap().to_string(),
                );
                k += 1;
            }
        }
    }
    out
}

/// Une planche d'échantillons : tous les états du pack de la pierre, et des
/// blocs pleins, posés un par case sur deux couches, de l'air entre eux.
fn echantillons(st: &St) -> BBox {
    let mut etats: Vec<String> = vec!["minecraft:stone".into(), "minecraft:dirt".into()];
    for facing in FACINGS {
        for half in ["bottom", "top"] {
            for shape in ["straight", "outer_left"] {
                etats.push(escalier("stone", facing, half, shape));
            }
        }
        for ty in ["bottom", "top"] {
            for vertical in [false, true] {
                etats.push(dalle("stone", facing, ty, vertical));
            }
        }
    }
    for a in ARETES {
        etats.push(quart("stone", a));
    }
    etats.push(escalier("granite", "south", "top", "straight"));
    for (k, e) in etats.iter().enumerate() {
        let (x, y, z) = (
            (k % 10) as i32 * 2,
            -62 + (k / 10 % 2) as i32 * 2,
            (k / 20) as i32 * 2,
        );
        poser(st, boite((x, y, z), (x, y, z)), e);
    }
    boite((0, -63, 0), (20, -59, 6))
}

fn peindre(
    st: &St,
    op: &str,
    formes: bool,
    sel: &BBox,
    o: &Options,
) -> Result<CompteRendu, Erreur> {
    let mut i = Interner::new();
    let t = construire(op, &params_de(op, formes), &mut i).unwrap();
    executer(&t, st, &SURFACE, Folder::Region, sel, &mut i, o)
}

fn avec_pack(p: &Pack) -> Options<'_> {
    Options {
        noms: Some(p as &dyn Noms),
        compter: true,
        seed: 7,
        ..Options::default()
    }
}

/// **Le monde peint est la règle pure, case par case**, pour chaque
/// peintre : le masque et le motif du peintre ordinaire choisissent la
/// matière, `garder_la_forme` en fait l'état — ce que l'exécution a écrit
/// doit être exactement ça, air compris, et le compte aussi.
#[test]
fn le_monde_peint_est_la_regle_pure_case_par_case() {
    let p = pack();
    for op in PEINTRES {
        let st = monde();
        let sel = echantillons(&st);
        let avant = noms(&st, &sel);
        let cr = peindre(&st, op, true, &sel, &avec_pack(&p)).unwrap();
        let apres = noms(&st, &sel);
        let mut i = Interner::new();
        let Travail::Direct { plan, .. } = construire(op, &params_de(op, false), &mut i).unwrap()
        else {
            panic!()
        };
        let mut changes = 0u64;
        for (pos, actuel) in &avant {
            let id = i.intern(actuel);
            let attendu = if plan.masque.accepte(id) {
                let m = plan.motif.choisir(pos.x, pos.y, pos.z, 7, id);
                match garder_la_forme(i.resolve(m).unwrap(), actuel, &p) {
                    Issue::Devient(k) => k,
                    Issue::Hors | Issue::SansEquivalent(_) => actuel.clone(),
                }
            } else {
                actuel.clone()
            };
            changes += u64::from(attendu != *actuel);
            assert_eq!(apres[pos], attendu, "{op} en {pos:?} ({actuel})");
        }
        assert!(changes > 0, "{op} : le test doit peindre quelque chose");
        assert_eq!(cr.rapport.blocs, Some(changes), "{op} : le compte");
    }
}

/// **Une forme garde sa forme, au pinceau** — ce que la règle dit, vu dans
/// le monde : l'escalier reste escalier, la dalle de la pierre devient celle
/// de l'andésite, et ce que l'andésite n'a pas reste en pierre.
#[test]
fn le_pinceau_garde_la_forme_de_chaque_case() {
    let p = pack();
    let st = monde();
    poser(
        &st,
        boite((0, -62, 0), (0, -62, 0)),
        &escalier("stone", "east", "top", "straight"),
    );
    poser(
        &st,
        boite((2, -62, 0), (2, -62, 0)),
        &dalle("stone", "north", "bottom", false),
    );
    poser(
        &st,
        boite((4, -62, 0), (4, -62, 0)),
        &quart("stone", "top_east"),
    );
    poser(&st, boite((6, -62, 0), (6, -62, 0)), "minecraft:stone");
    let sel = boite((0, -62, 0), (6, -62, 0));
    let cr = peindre(&st, "peindre", true, &sel, &avec_pack(&p)).unwrap();
    let apres = noms(&st, &sel);
    assert_eq!(
        apres[&BlockPos::new(0, -62, 0)],
        escalier("andesite", "east", "top", "straight")
    );
    assert_eq!(
        apres[&BlockPos::new(2, -62, 0)],
        "minecraft:andesite_slab|type=bottom"
    );
    assert_eq!(apres[&BlockPos::new(4, -62, 0)], quart("stone", "top_east"));
    assert_eq!(apres[&BlockPos::new(6, -62, 0)], "minecraft:andesite");
    assert_eq!(
        apres[&BlockPos::new(1, -62, 0)],
        AIR,
        "l'air reste de l'air"
    );
    let b = cr.formes.expect("le bilan des formes");
    assert!(b.renommes.contains(&(
        "minecraft:stone_stairs".into(),
        "minecraft:andesite_stairs".into()
    )));
    assert!(b.renommes.contains(&(
        "minecraft:stone_slab".into(),
        "minecraft:andesite_slab".into()
    )));
    assert!(
        !b.renommes.iter().any(|(a, _)| a == "minecraft:stone"),
        "un bloc plein n'est pas une forme gardée"
    );
    assert_eq!(
        b.sans_equivalent.iter().cloned().collect::<Vec<_>>(),
        vec![(
            "minefield:stone_quarter_block".to_string(),
            "minecraft:andesite_quarter_block".to_string()
        )]
    );
    assert!(cr.bilan.is_none(), "ce n'est pas un renommage");
    // Les bornes décrivent ce qui a été ÉCRIT : le quart resté en pierre
    // n'y est pas pour rien, mais la dernière case écrite est en x = 6.
    assert_eq!(cr.rapport.bornes, Some(boite((0, -62, 0), (6, -62, 0))));
}

/// **Éteint, le peintre ordinaire** : un escalier repeint devient un bloc
/// plein — c'est le comportement d'avant, et un journal d'hier le rejoue.
#[test]
fn eteint_le_pinceau_repeint_en_blocs_pleins() {
    let p = pack();
    let st = monde();
    poser(
        &st,
        boite((0, -62, 0), (0, -62, 0)),
        &escalier("stone", "east", "top", "straight"),
    );
    let sel = boite((0, -62, 0), (0, -62, 0));
    let cr = peindre(&st, "peindre", false, &sel, &avec_pack(&p)).unwrap();
    assert_eq!(noms(&st, &sel)[&sel.min], "minecraft:andesite");
    assert!(cr.formes.is_none());
}

/// **Sans pack, garder les formes REFUSE** avant d'écrire : deviner quelles
/// formes existent, c'est écrire des blocs que le jeu ne connaît peut-être
/// pas.
#[test]
fn sans_pack_garder_les_formes_refuse() {
    let st = monde();
    let sel = echantillons(&st);
    let avant = noms(&st, &sel);
    let r = peindre(&st, "peindre", true, &sel, &Options::default());
    assert!(matches!(r, Err(Erreur::SansPack { .. })), "{r:?}");
    assert_eq!(noms(&st, &sel), avant, "rien n'a été écrit");
}

/// **Une section entière se repeint par sa PALETTE** quand la matière ne
/// dépend pas de la case : l'étage rapide du pinceau ordinaire, gardé — et
/// le monde est celui du chemin lent.
#[test]
fn une_section_entiere_se_repeint_par_sa_palette() {
    let p = pack();
    let st = monde();
    let section = boite((0, -64, 0), (15, -49, 15));
    poser(
        &st,
        section,
        &escalier("stone", "north", "bottom", "straight"),
    );
    poser(
        &st,
        boite((3, -60, 3), (3, -60, 3)),
        &quart("stone", "bottom_north"),
    );
    poser(&st, boite((5, -55, 9), (5, -55, 9)), "minecraft:dirt");
    let cr = peindre(&st, "peindre", true, &section, &avec_pack(&p)).unwrap();
    assert!(
        cr.rapport.etages[2] >= 1,
        "étage palette : {:?}",
        cr.rapport.etages
    );
    assert_eq!(
        cr.rapport.etages[3], 0,
        "aucune case par case : {:?}",
        cr.rapport.etages
    );
    assert_eq!(cr.rapport.blocs, Some(4096 - 1), "tout sauf le quart");
    let apres = noms(&st, &section);
    let marche = escalier("andesite", "north", "bottom", "straight");
    for (pos, n) in &apres {
        let attendu = match (pos.x, pos.y, pos.z) {
            (3, -60, 3) => quart("stone", "bottom_north"),
            (5, -55, 9) => "minecraft:andesite".into(),
            _ => marche.clone(),
        };
        assert_eq!(*n, attendu, "{pos:?}");
    }
}

/// **La forme libre borne ce qui est peint** : un trait de pinceau ne
/// repeint que ses cases, jamais sa boîte.
#[test]
fn la_forme_libre_borne_ce_qui_est_peint() {
    let p = pack();
    let st = monde();
    let rangee = boite((0, -62, 0), (9, -62, 0));
    poser(
        &st,
        rangee,
        &escalier("stone", "east", "bottom", "straight"),
    );
    let cases = [BlockPos::new(2, -62, 0), BlockPos::new(7, -62, 0)];
    let o = Options {
        forme: Forme::cases(cases.iter().copied().collect()),
        ..avec_pack(&p)
    };
    peindre(&st, "peindre", true, &rangee, &o).unwrap();
    for (pos, n) in noms(&st, &rangee) {
        let attendu = if cases.contains(&pos) {
            escalier("andesite", "east", "bottom", "straight")
        } else {
            escalier("stone", "east", "bottom", "straight")
        };
        assert_eq!(n, attendu, "{pos:?}");
    }
}

/// **Une section d'un seul bloc se compte entière** : ses 4 096 cases, sans
/// rien dépacker — et le monde est celui du chemin lent.
#[test]
fn une_section_d_un_seul_escalier_se_compte_entiere() {
    let p = pack();
    let st = monde();
    let section = boite((16, -64, 16), (31, -49, 31));
    poser(&st, section, &escalier("stone", "west", "top", "straight"));
    let cr = peindre(&st, "peindre", true, &section, &avec_pack(&p)).unwrap();
    assert_eq!(cr.rapport.blocs, Some(4096));
    let marche = escalier("andesite", "west", "top", "straight");
    assert!(noms(&st, &section).values().all(|n| *n == marche));
}

/// **Rien à peindre, rien d'écrit** : une bordure de section qui ne porte que
/// de l'air, dans une section dont les escaliers sont HORS de la sélection,
/// ne change rien — pas même sa palette.
#[test]
fn une_bordure_sans_rien_a_peindre_n_ecrit_rien() {
    let p = pack();
    let st = monde();
    poser(
        &st,
        boite((0, -64, 0), (3, -64, 3)),
        &escalier("stone", "east", "bottom", "straight"),
    );
    let cr = peindre(
        &st,
        "peindre",
        true,
        &boite((8, -60, 8), (10, -58, 10)),
        &avec_pack(&p),
    )
    .unwrap();
    assert!(cr.rapport.patches.is_empty(), "{:?}", cr.rapport.etages);
}
