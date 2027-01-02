//! **Lisser EN FORMES** — le `//smooth` qui habille la surface de dalles,
//! d'escaliers et de quarts de bloc.
//!
//! Le pack de ces tests reprend les formes de la PIERRE du serveur, mesurées
//! sur le codex du site (`tf_assets::occupation`) — dalle et escalier
//! VERTICAUX compris, le quart de bloc et ses `center_axis_*` dessinés comme
//! des arêtes, la forme `outer` qui ne dessine rien. Le test
//! `le_pack_des_tests_est_celui_du_serveur` le croise au vrai pack quand
//! `TF_PACK` le désigne :
//!
//! ```text
//! TF_PACK=../titisite/public/codex cargo test -p tf-ops --test lissage_formes
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tf_anvil::Interner;
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{construire, descripteur, Composee, Params, Travail, Valeur};
use tf_ops::edition::{appliquer, copier, Erreur};
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::lissage_formes::{
    bit, candidats, choisir, debout, famille, hauteur_de, occupation_visee, Choix, Demande,
    Surface, PLEINE, UN,
};
use tf_ops::plan::Plan;
use tf_ops::{Forme, Masque, Motif, Noms};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };
const AIR: &str = "minecraft:air";
const PIERRE: &str = "minecraft:stone";
type St = Staging<MemorySource, MemorySource>;

// ── le pack : les formes de la pierre du serveur ────────────────────────────

/// Les colonnes de chaque côté (nord, est, sud, ouest) ; une colonne est
/// `x + 2 z` : 0 nord-ouest, 1 nord-est, 2 sud-ouest, 3 sud-est.
const COTES: [[usize; 2]; 4] = [[0, 1], [1, 3], [2, 3], [0, 2]];
const FACINGS: [&str; 4] = ["north", "east", "south", "west"];
const BAS: u8 = 0x0F;
const HAUT: u8 = 0xF0;

fn colonne(c: usize, bas: bool, haut: bool) -> u8 {
    (if bas { 1 << c } else { 0 }) | (if haut { 0x10 << c } else { 0 })
}

fn cote(f: usize, bas: bool, haut: bool) -> u8 {
    colonne(COTES[f][0], bas, haut) | colonne(COTES[f][1], bas, haut)
}

fn coin(a: usize, b: usize) -> usize {
    *COTES[a].iter().find(|c| COTES[b].contains(c)).unwrap()
}

fn oppose(f: usize) -> usize {
    (f + 2) % 4
}

fn antihoraire(f: usize) -> usize {
    (f + 3) % 4
}

fn horaire(f: usize) -> usize {
    (f + 1) % 4
}

/// Un escalier du BAS, droit : sa moitié haute du côté où il regarde.
fn marche(f: usize) -> u8 {
    BAS | cote(f, false, true)
}

/// Les états d'un escalier, dans l'ordre où la table des règles les range —
/// celui des clés du blockstate (facing, half, shape, vertical).
fn escaliers(nom: &str, avec_verticaux: bool) -> Vec<(String, u8)> {
    let mut v = Vec::new();
    // L'ordre des clés du pack : est, nord, sud, ouest.
    for f in [1, 0, 2, 3] {
        let facing = FACINGS[f];
        let haut = |c: usize| colonne(c, false, true);
        let formes: [(&str, u8); 6] = [
            (
                "inner_left",
                marche(f) | haut(coin(oppose(f), antihoraire(f))),
            ),
            ("inner_right", marche(f) | haut(coin(oppose(f), horaire(f)))),
            // Le serveur déclare une forme `outer` qui ne dessine rien.
            ("outer", 0),
            ("outer_left", BAS | haut(coin(f, antihoraire(f)))),
            ("outer_right", BAS | haut(coin(f, horaire(f)))),
            ("straight", marche(f)),
        ];
        for (shape, o) in formes {
            if avec_verticaux {
                v.push((
                    format!("{nom}|facing={facing},half=bottom,shape={shape},vertical=false"),
                    o,
                ));
                if shape == "straight" {
                    // L'escalier VERTICAL : trois colonnes pleines, une vide.
                    let vide = colonne(coin(oppose(f), antihoraire(f)), true, true);
                    v.push((
                        format!("{nom}|facing={facing},half=bottom,shape=straight,vertical=true"),
                        PLEINE & !vide,
                    ));
                }
            } else {
                v.push((
                    format!("{nom}|facing={facing},half=bottom,shape={shape}"),
                    o,
                ));
            }
        }
        // Retourné : un surplomb.
        let retourne = HAUT | cote(f, true, false);
        if avec_verticaux {
            v.push((
                format!("{nom}|facing={facing},half=top,shape=straight,vertical=false"),
                retourne,
            ));
        } else {
            v.push((
                format!("{nom}|facing={facing},half=top,shape=straight"),
                retourne,
            ));
        }
    }
    if avec_verticaux {
        // Les formes tournantes de l'escalier vertical, mesurées sur le pack
        // du serveur (`tf_assets::occupation`) : aucune règle ne les déduit.
        let mesurees: [(&str, [u8; 5]); 4] = [
            ("east", [0xEF, 0xEF, 0x8E, 0xAE, 0xCE]),
            ("north", [0xBF, 0xBF, 0x2B, 0x3B, 0xAB]),
            ("south", [0xDF, 0xDF, 0x4D, 0xCD, 0x5D]),
            ("west", [0x7F, 0x7F, 0x17, 0x57, 0x37]),
        ];
        for (facing, o) in mesurees {
            for (shape, o) in [
                "inner_left",
                "inner_right",
                "outer",
                "outer_left",
                "outer_right",
            ]
            .iter()
            .zip(o)
            {
                v.push((
                    format!("{nom}|facing={facing},half=bottom,shape={shape},vertical=true"),
                    o,
                ));
            }
        }
    }
    v
}

/// La dalle du serveur : droite ou VERTICALE, et un `facing`.
fn dalles_du_serveur(nom: &str) -> Vec<(String, u8)> {
    let mut v = Vec::new();
    for ty in ["bottom", "double", "top"] {
        for vertical in [false, true] {
            for f in [1, 0, 2, 3] {
                let o = match (ty, vertical) {
                    ("bottom", false) => BAS,
                    ("top", false) => HAUT,
                    ("double", _) => PLEINE,
                    ("bottom", true) => cote(oppose(f), true, true),
                    _ => cote(f, true, true),
                };
                v.push((
                    format!("{nom}|facing={},type={ty},vertical={vertical}", FACINGS[f]),
                    o,
                ));
            }
        }
    }
    v
}

/// Le quart de bloc du serveur, dans l'ordre de ses règles : les arêtes, puis
/// les `center_axis_*` — que le codex dessine comme des arêtes —, puis les
/// prolongements, qui seuls ne remplissent rien.
fn quarts_du_serveur(nom: &str) -> Vec<(String, u8)> {
    let bas = |f: usize| cote(f, true, false);
    let haut = |f: usize| cote(f, false, true);
    let plein = |c: usize| colonne(c, true, true);
    let mut v: Vec<(String, u8)> = [
        ("bottom_south", bas(0)),
        ("bottom_east", bas(3)),
        ("bottom_north", bas(2)),
        ("bottom_west", bas(1)),
        ("top_south", haut(0)),
        ("top_east", haut(3)),
        ("top_north", haut(2)),
        ("top_west", haut(1)),
        ("south_east", plein(1)),
        ("south_west", plein(0)),
        ("north_east", plein(3)),
        ("north_west", plein(2)),
        ("center_axis_y", plein(2)),
        ("center_axis_x", bas(0)),
        ("center_axis_z", bas(3)),
    ]
    .iter()
    .map(|(e, o)| (format!("{nom}|edge={e}"), *o))
    .collect();
    for cote in ["north", "east", "south", "west", "up", "down"] {
        v.push((format!("{nom}|{cote}=true"), 0));
    }
    v
}

/// Ce que le pack sait : des formes, et rien des noms.
struct Pack(BTreeMap<String, Vec<(String, u8)>>);

impl Noms for Pack {
    fn declarees(&self, _nom: &str) -> Option<&tf_blocks::Declarees> {
        None
    }
    fn formes(&self, nom: &str) -> Option<&[(String, u8)]> {
        self.0.get(nom).map(Vec::as_slice)
    }
}

fn pack() -> Pack {
    let mut m = BTreeMap::new();
    let cube = |n: &str| (n.to_string(), vec![(n.to_string(), PLEINE)]);
    for n in [PIERRE, "minecraft:oak_planks", "minecraft:dirt"] {
        let (k, v) = cube(n);
        m.insert(k, v);
    }
    m.insert(
        "minecraft:stone_slab".into(),
        dalles_du_serveur("minecraft:stone_slab"),
    );
    m.insert(
        "minecraft:stone_stairs".into(),
        escaliers("minecraft:stone_stairs", true),
    );
    m.insert(
        "minefield:stone_quarter_block".into(),
        quarts_du_serveur("minefield:stone_quarter_block"),
    );
    // Des escaliers qui ne déclarent que leur forme droite.
    m.insert(
        "minecraft:granite".into(),
        vec![("minecraft:granite".into(), PLEINE)],
    );
    m.insert(
        "minecraft:granite_stairs".into(),
        FACINGS
            .iter()
            .enumerate()
            .map(|(f, facing)| {
                (
                    format!("minecraft:granite_stairs|facing={facing},half=bottom,shape=straight"),
                    marche(f),
                )
            })
            .collect(),
    );
    // Une famille du jeu, sans rien de vertical ni de quart de bloc.
    m.insert(
        "minecraft:oak_slab".into(),
        vec![
            ("minecraft:oak_slab|type=bottom".into(), BAS),
            ("minecraft:oak_slab|type=double".into(), PLEINE),
            ("minecraft:oak_slab|type=top".into(), HAUT),
        ],
    );
    m.insert(
        "minecraft:oak_stairs".into(),
        escaliers("minecraft:oak_stairs", false),
    );
    Pack(m)
}

fn tout(matiere: &str) -> Demande {
    Demande {
        matiere: matiere.into(),
        escaliers: true,
        escaliers_verticaux: true,
        dalles: true,
        dalles_verticales: true,
        quarts: true,
        rayon: 3,
        passes: 1,
    }
}

// ── les règles pures ────────────────────────────────────────────────────────

/// **Les noms où chercher une forme** : le nom, puis sans `_planks`,
/// `_block` ou `s` final ; son espace de noms d'abord, puis le jeu et le
/// serveur.
#[test]
fn les_formes_d_une_matiere_se_cherchent_par_son_nom() {
    assert_eq!(
        candidats("minecraft:stone", "_stairs"),
        ["minecraft:stone_stairs", "minefield:stone_stairs"]
    );
    let c = candidats("minecraft:stone_bricks", "_slab");
    assert_eq!(c[0], "minecraft:stone_bricks_slab");
    assert!(
        c.contains(&"minecraft:stone_brick_slab".to_string()),
        "{c:?}"
    );
    let c = candidats("minecraft:oak_planks", "_stairs");
    assert!(c.contains(&"minecraft:oak_stairs".to_string()), "{c:?}");
    let c = candidats("minecraft:quartz_block", "_stairs");
    assert!(c.contains(&"minecraft:quartz_stairs".to_string()), "{c:?}");
    let c = candidats("minefield:marbre", "_quarter_block");
    assert_eq!(
        c,
        [
            "minefield:marbre_quarter_block",
            "minecraft:marbre_quarter_block"
        ],
        "son espace d'abord, puis le jeu — le serveur y est déjà"
    );
    let c = candidats("minecraft:stone|foo=bar", "_slab");
    assert_eq!(
        c[0], "minecraft:stone_slab",
        "l'état de la matière ne compte pas"
    );
    assert!(
        !candidats("minecraft:s", "_slab").contains(&"minecraft:_slab".to_string()),
        "un nom qui n'est qu'un « s » ne se vide pas"
    );
}

/// **La forme la plus proche** : le moins de huitièmes différents ; à
/// égalité, la moins pleine, puis la première.
#[test]
fn la_forme_choisie_est_la_plus_proche_puis_la_moins_pleine() {
    let formes = [BAS, marche(1), 0x05];
    assert_eq!(choisir(BAS, &formes), Choix::Forme(0), "exacte");
    assert_eq!(choisir(marche(1), &formes), Choix::Forme(1));
    assert_eq!(choisir(PLEINE, &formes), Choix::Plein);
    assert_eq!(choisir(0, &formes), Choix::Vide);
    // Un huitième du haut de trop : la dalle (4) et l'escalier (6) sont à un
    // huitième ; la moins pleine gagne.
    assert_eq!(choisir(BAS | 0x20, &formes), Choix::Forme(0));
    // Un huitième seul : le vide et le quart (0x05) sont à un ; le vide gagne.
    assert_eq!(choisir(0x01, &formes), Choix::Vide);
    // Sept huitièmes : l'escalier est à un, le plein aussi — l'escalier.
    assert_eq!(choisir(marche(1) | 0x10, &formes), Choix::Forme(1));
    // Sans aucune forme, le plus proche du vide ou du plein.
    assert_eq!(choisir(0x07, &[]), Choix::Vide);
    assert_eq!(choisir(0x7F, &[]), Choix::Plein);
    // À égalité parfaite, la première : deux formes de même occupation.
    assert_eq!(choisir(BAS, &[BAS, BAS]), Choix::Forme(0));
}

/// **Tenir debout, et la hauteur d'une case.**
#[test]
fn une_forme_debout_donne_sa_hauteur_en_huitiemes() {
    assert!(debout(BAS) && debout(PLEINE) && debout(0) && debout(marche(0)));
    assert!(!debout(HAUT), "une dalle du haut est un surplomb");
    assert!(!debout(0x10), "un huitième du haut sur rien");
    assert!(debout(0x11), "une colonne pleine tient");
    assert_eq!(hauteur_de(0), 0);
    assert_eq!(hauteur_de(PLEINE), UN);
    assert_eq!(hauteur_de(BAS), UN / 2);
    assert_eq!(hauteur_de(marche(2)), 3 * UN / 4);
    assert_eq!(
        hauteur_de(HAUT),
        UN,
        "une dalle du haut : on marche dessus à la case suivante"
    );
    assert_eq!(hauteur_de(0x05), UN / 4);
}

/// **L'occupation visée** : un huitième du bas est plein STRICTEMENT
/// au-dessus de `y + ¼`, un du haut au-dessus de `y + ¾` — en négatif aussi ;
/// sur le seuil pile, le huitième est à moitié plein, et reste vide.
#[test]
fn l_occupation_visee_suit_la_surface_au_quart_pres() {
    let plat = |s: i64| [16 * s; 4];
    // Une surface à −40 pile : la case −41 est pleine, la case −40 vide.
    assert_eq!(occupation_visee(&plat(-40 * UN), -41), PLEINE);
    assert_eq!(occupation_visee(&plat(-40 * UN), -40), 0);
    // À −39,5 : une dalle.
    assert_eq!(occupation_visee(&plat(-40 * UN + UN / 2), -40), BAS);
    // Au quart pile : rien ; juste au-dessus : le bas. De même aux trois
    // quarts.
    assert_eq!(occupation_visee(&plat(-40 * UN + UN / 4), -40), 0);
    assert_eq!(occupation_visee(&plat(-40 * UN + UN / 4 + 1), -40), BAS);
    assert_eq!(occupation_visee(&plat(-40 * UN + 3 * UN / 4), -40), BAS);
    assert_eq!(
        occupation_visee(&plat(-40 * UN + 3 * UN / 4 + 1), -40),
        PLEINE
    );
    // Un quart par colonne : la colonne sud-est seule monte.
    let q = [
        16 * 10 * UN,
        16 * 10 * UN,
        16 * 10 * UN,
        16 * (10 * UN + UN),
    ];
    assert_eq!(occupation_visee(&q, 10), colonne(3, true, true));
    // La colonne nord-est seule : x = 1, z = 0 — pas le sud-ouest.
    let q = [16 * 10 * UN, 16 * 11 * UN, 16 * 10 * UN, 16 * 10 * UN];
    assert_eq!(occupation_visee(&q, 10), colonne(1, true, true));
    assert_eq!(bit(1, 1, 1), 0x80);
}

/// **Les quarts d'une colonne** : 9, 3, 3, 1 ; un voisin sans sol prend la
/// hauteur de la colonne.
#[test]
fn les_quarts_d_une_colonne_interpolent_ses_voisines() {
    let mut s = Surface::vide(0, 0, 3, 3);
    for z in 0..3 {
        for x in 0..3 {
            s.set(x, z, (x as i64) * UN);
        }
    }
    let q = s.quarts(1, 1).unwrap();
    // Côté ouest : 9·1 + 3·0 + 3·1 + 0 = 12 ; côté est : 9 + 3·2 + 3 + 2 = 20.
    assert_eq!(q, [12 * UN, 20 * UN, 12 * UN, 20 * UN]);
    // Au bord, le dehors vaut la colonne.
    assert_eq!(s.quarts(0, 0).unwrap()[0], 0);
    let mut trou = s.clone();
    trou.s[4] = tf_ops::lissage_formes::SANS;
    assert_eq!(trou.quarts(1, 1), None, "sans sol, pas de quarts");
    // Le quart nord-est de (0, 1) : elle-même à 0 (× 9), sa voisine est sans
    // sol qui prend donc 0 (× 3), sa voisine nord à 0 (× 3), la diagonale
    // nord-est à un bloc (× 1).
    assert_eq!(
        trou.quarts(0, 1).unwrap()[1],
        UN,
        "la voisine sans sol prend la hauteur de la colonne"
    );
    // Et d'une colonne qui n'est pas à zéro : le quart nord-ouest de (2, 1),
    // dont la voisine ouest est sans sol — 9 × 2 + 3 × 2 + 3 × 2 + 1.
    assert_eq!(trou.quarts(2, 1).unwrap()[0], 31 * UN);
}

/// **Lisser du plat ne change rien**, et une colonne sans sol ne tire
/// personne — la surface du lissage d'avant, en virgule fixe.
#[test]
fn la_surface_se_moyenne_sans_se_deformer() {
    let mut s = Surface::vide(-5, -5, 8, 8);
    for z in -5..3 {
        for x in -5..3 {
            s.set(x, z, -37 * UN + UN / 2);
        }
    }
    assert_eq!(s.lissee(3, 2), s);
    let mut marche = Surface::vide(0, 0, 2, 1);
    marche.set(0, 0, -3 * UN);
    marche.set(1, 0, -4 * UN - 1);
    let l = marche.lissee(1, 1);
    assert_eq!(l.get(0, 0), Some((-7 * UN - 1).div_euclid(2)), "plancher");
    assert_eq!(s.lissee(0, 4), s, "un rayon nul ne change rien");
    // Une colonne sans sol ne tire personne vers le bas, et reste sans sol.
    let mut trou = Surface::vide(0, 0, 3, 1);
    trou.set(0, 0, 100 * UN);
    trou.set(2, 0, 100 * UN);
    let l = trou.lissee(1, 1);
    assert_eq!(l.get(0, 0), Some(100 * UN));
    assert_eq!(l.get(1, 0), None);
    assert_eq!(l.s[1], tf_ops::lissage_formes::SANS);
}

// ── la famille ──────────────────────────────────────────────────────────────

/// **La famille de la pierre** : les trois blocs de forme trouvés, et une
/// forme par occupation — droite et debout. La dalle d'abord, puis ses
/// verticales, les escaliers droits, les verticaux, les quarts ; ni surplomb,
/// ni forme tournante, ni `outer` qui ne remplit rien, ni `center_axis_*`
/// qui répète une arête.
#[test]
fn la_famille_de_la_pierre_reunit_vingt_et_une_formes() {
    let f = famille(&pack(), &tout(PIERRE)).unwrap();
    assert_eq!(f.plein, PIERRE);
    assert_eq!(
        f.blocs,
        [
            ("plein", PIERRE.to_string()),
            ("dalles", "minecraft:stone_slab".to_string()),
            ("escaliers", "minecraft:stone_stairs".to_string()),
            (
                "quarts de bloc",
                "minefield:stone_quarter_block".to_string()
            ),
        ]
    );
    assert!(f.absents.is_empty(), "{:?}", f.absents);
    let cles: Vec<&str> = f.formes.iter().map(|x| x.cle.as_str()).collect();
    assert_eq!(f.formes.len(), 21, "{cles:#?}");
    assert_eq!(
        cles[0], "minecraft:stone_slab|facing=east,type=bottom,vertical=false",
        "à occupation égale, la première déclarée"
    );
    for x in &f.formes {
        assert!(x.occupation != 0 && x.occupation != PLEINE && debout(x.occupation));
        if x.cle.contains("_stairs") {
            assert!(x.cle.contains("shape=straight"), "{}", x.cle);
            assert!(x.cle.contains("half=bottom"), "{}", x.cle);
            let e = x.escalier.as_ref().expect("un escalier le dit");
            assert_eq!(e.regle, x.cle.contains("vertical=false"), "{}", x.cle);
        } else {
            assert!(x.escalier.is_none());
        }
        assert!(!x.cle.contains("center_axis"), "{}", x.cle);
    }
    let occ: Vec<u8> = f.formes.iter().map(|x| x.occupation).collect();
    let mut uniques = occ.clone();
    uniques.sort();
    uniques.dedup();
    assert_eq!(uniques.len(), occ.len(), "une forme par occupation");
    // Les variantes d'un escalier droit, par la table du pack.
    let droit = f
        .formes
        .iter()
        .find(|x| {
            x.cle == "minecraft:stone_stairs|facing=east,half=bottom,shape=straight,vertical=false"
        })
        .unwrap();
    let e = droit.escalier.as_ref().unwrap();
    assert_eq!((e.facing, e.bas), (1, true));
    assert_eq!(
        e.variantes[3],
        "minecraft:stone_stairs|facing=east,half=bottom,shape=outer_left,vertical=false"
    );
    // L'escalier vertical porte ses formes tournantes, que le pack déclare ;
    // elles ne servent qu'au jour où l'on saura la règle du serveur.
    let vertical = f
        .formes
        .iter()
        .find(|x| {
            x.cle == "minecraft:stone_stairs|facing=north,half=bottom,shape=straight,vertical=true"
        })
        .unwrap();
    let e = vertical.escalier.as_ref().unwrap();
    assert!(!e.regle);
    assert_eq!(
        e.variantes[1],
        "minecraft:stone_stairs|facing=north,half=bottom,shape=inner_left,vertical=true"
    );
    // Tout ce que la famille connaît, posé ou non : 1 + 24 + 52 + 21.
    assert_eq!(f.connues.len(), 1 + 24 + 52 + 21);
    // Un escalier dont le pack ne déclare QUE la forme droite : ses formes
    // tournantes retombent sur elle — jamais un état inventé.
    let g = famille(&pack(), &tout("minecraft:granite")).unwrap();
    assert_eq!(g.formes.len(), 4);
    for x in &g.formes {
        let e = x.escalier.as_ref().unwrap();
        assert!(e.variantes.iter().all(|v| *v == x.cle), "{:?}", e.variantes);
    }
}

/// **Demander moins, c'est poser moins** : chaque interrupteur retire ses
/// formes, et rien d'autre.
#[test]
fn chaque_interrupteur_retire_ses_formes() {
    let p = pack();
    let compte = |d: Demande| famille(&p, &d).unwrap().formes.len();
    let d = tout(PIERRE);
    assert_eq!(
        compte(Demande {
            escaliers: false,
            ..d.clone()
        }),
        17
    );
    assert_eq!(
        compte(Demande {
            escaliers_verticaux: false,
            ..d.clone()
        }),
        17
    );
    assert_eq!(
        compte(Demande {
            dalles: false,
            ..d.clone()
        }),
        20
    );
    assert_eq!(
        compte(Demande {
            dalles_verticales: false,
            ..d.clone()
        }),
        17
    );
    assert_eq!(
        compte(Demande {
            quarts: false,
            ..d.clone()
        }),
        13
    );
    let rien = Demande {
        escaliers: false,
        escaliers_verticaux: false,
        dalles: false,
        dalles_verticales: false,
        quarts: false,
        ..d
    };
    let f = famille(&p, &rien).unwrap();
    assert!(f.formes.is_empty());
    assert_eq!(f.blocs.len(), 1, "seul le bloc plein");
}

/// **Une famille du jeu** : des planches aux dalles et escaliers de chêne ;
/// ni verticaux ni quarts — et la famille le DIT.
#[test]
fn ce_que_le_pack_n_a_pas_est_nomme() {
    let f = famille(&pack(), &tout("minecraft:oak_planks")).unwrap();
    assert_eq!(f.blocs[1], ("dalles", "minecraft:oak_slab".to_string()));
    assert_eq!(
        f.blocs[2],
        ("escaliers", "minecraft:oak_stairs".to_string())
    );
    assert_eq!(
        f.absents,
        ["dalles verticales", "escaliers verticaux", "quarts de bloc"]
    );
    assert_eq!(f.formes.len(), 5, "une dalle, quatre escaliers droits");
    assert_eq!(f.formes[0].cle, "minecraft:oak_slab|type=bottom");
    // Rien de demandé qui manque : rien d'absent.
    let sans = Demande {
        escaliers_verticaux: false,
        dalles_verticales: false,
        quarts: false,
        ..tout("minecraft:oak_planks")
    };
    assert!(famille(&pack(), &sans).unwrap().absents.is_empty());
    // Les dalles VERTICALES seules : le bloc existe, mais rien n'en sort — il
    // ne se nomme pas, et ce qui manque se dit.
    let verticales = Demande {
        escaliers: false,
        escaliers_verticaux: false,
        dalles: false,
        quarts: false,
        ..tout("minecraft:oak_planks")
    };
    let f = famille(&pack(), &verticales).unwrap();
    assert_eq!(f.blocs.len(), 1, "{:?}", f.blocs);
    assert_eq!(f.absents, ["dalles verticales"]);
}

/// **Refus nommés** : un bloc que le pack ignore, un bloc qui ne remplit pas
/// sa case.
#[test]
fn une_matiere_qui_ne_remplit_pas_sa_case_est_refusee() {
    let p = pack();
    let e = famille(&p, &tout("minecraft:inconnu")).unwrap_err();
    assert!(
        e.contains("minecraft:inconnu") && e.contains("inconnu du pack"),
        "{e}"
    );
    let e = famille(&p, &tout("minecraft:stone_slab")).unwrap_err();
    assert!(e.contains("stone_slab") && e.contains("PLEIN"), "{e}");
    let e = famille(
        &p,
        &tout("minecraft:stone_slab|facing=east,type=bottom,vertical=false"),
    )
    .unwrap_err();
    assert!(e.contains("ne remplit pas"), "{e}");
    // Un état que le pack ne déclare pas : on ne sait pas ce qu'il remplit.
    let e = famille(&p, &tout("minecraft:stone|foo=bar")).unwrap_err();
    assert!(e.contains("minecraft:stone|foo=bar"), "{e}");
    // Un état plein d'un bloc de forme est une matière.
    let f = famille(
        &p,
        &tout("minecraft:stone_slab|facing=east,type=double,vertical=false"),
    )
    .unwrap();
    assert_eq!(
        f.plein,
        "minecraft:stone_slab|facing=east,type=double,vertical=false"
    );
}

// ── sur un monde ────────────────────────────────────────────────────────────

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

/// 64 × 64 colonnes, de −64 à −1, vidées : on ne regarde que ce qu'on pose.
fn monde() -> St {
    let t = Terrain {
        side: 4,
        sections: 4,
        ..Terrain::default()
    };
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
    let st = Staging::new(src, MemorySource::new());
    poser(&st, boite((0, -64, 0), (63, -1, 63)), AIR);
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

fn lisser(st: &St, sel: &BBox, d: &Demande, o: &Options) -> Result<CompteRendu, Erreur> {
    let mut p = Params::new();
    let oui = |b: bool| Valeur::texte(if b { "oui" } else { "non" });
    p.poser("matiere", Valeur::texte(&d.matiere));
    p.poser("escaliers", oui(d.escaliers));
    p.poser("escaliers_verticaux", oui(d.escaliers_verticaux));
    p.poser("dalles", oui(d.dalles));
    p.poser("dalles_verticales", oui(d.dalles_verticales));
    p.poser("quarts", oui(d.quarts));
    p.poser("rayon", Valeur::Entier(d.rayon as i64));
    p.poser("passes", Valeur::Entier(d.passes as i64));
    let mut i = Interner::new();
    let t = construire("lisser-formes", &p, &mut i).unwrap();
    executer(&t, st, &SURFACE, Folder::Region, sel, &mut i, o)
}

fn avec_pack(p: &Pack) -> Options<'_> {
    Options {
        noms: Some(p as &dyn Noms),
        compter: true,
        ..Options::default()
    }
}

/// Une falaise de quatre blocs, face à l'est, sur toute la profondeur : le
/// sol à −40 à l'ouest de x = 32, à −36 à l'est.
fn falaise(st: &St) {
    poser(st, boite((0, -64, 0), (31, -41, 63)), PIERRE);
    poser(st, boite((32, -64, 0), (63, -37, 63)), PIERRE);
}

/// Une butte carrée de six blocs sur un sol plat : quatre pentes et quatre
/// coins.
fn butte(st: &St) {
    poser(st, boite((0, -64, 0), (63, -41, 63)), PIERRE);
    poser(st, boite((24, -40, 24), (39, -35, 39)), PIERRE);
}

const SEL: ((i32, i32, i32), (i32, i32, i32)) = ((8, -64, 8), (55, -20, 55));
const AUTOUR: ((i32, i32, i32), (i32, i32, i32)) = ((0, -64, 0), (63, -16, 63));

/// La valeur d'une propriété dans une clé canonique.
fn prop<'a>(etat: &'a str, k: &str) -> Option<&'a str> {
    etat.split_once('|')?
        .1
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .find(|(a, _)| *a == k)
        .map(|(_, v)| v)
}

/// La hauteur de chaque colonne, relue par les NOMS : la première case qui
/// n'est pas de l'air, plus ce que sa forme remplit selon le pack.
fn hauteurs(monde: &BTreeMap<BlockPos, String>, p: &Pack, sel: &BBox) -> BTreeMap<(i32, i32), i64> {
    let mut h = BTreeMap::new();
    for z in sel.min.z..=sel.max.z {
        for x in sel.min.x..=sel.max.x {
            for y in (sel.min.y..=sel.max.y).rev() {
                let n = &monde[&BlockPos::new(x, y, z)];
                if n == AIR {
                    continue;
                }
                let nom = n.split_once('|').map_or(n.as_str(), |(a, _)| a);
                let o = p
                    .formes(nom)
                    .and_then(|v| v.iter().find(|(c, _)| c == n))
                    .map_or(PLEINE, |(_, o)| *o);
                h.insert((x, z), y as i64 * UN + hauteur_de(o));
                break;
            }
        }
    }
    h
}

/// **Une pente de pierre se couvre de dalles et d'escaliers qui montent vers
/// l'est** — et rien d'autre ne bouge : ni hors de la sélection, ni hors de
/// ce que les bornes annoncent, ni hors de la famille.
#[test]
fn une_falaise_lissee_se_couvre_de_dalles_et_d_escaliers() {
    let st = monde();
    falaise(&st);
    let autour = boite(AUTOUR.0, AUTOUR.1);
    let avant = noms(&st, &autour);
    let p = pack();
    let sel = boite(SEL.0, SEL.1);
    let cr = lisser(&st, &sel, &tout(PIERRE), &avec_pack(&p)).unwrap();
    let apres = noms(&st, &autour);
    let bornes = cr.rapport.bornes.expect("il a écrit");
    let mut changes = 0;
    let mut par_bloc: BTreeMap<String, usize> = BTreeMap::new();
    for (c, n) in &apres {
        if avant[c] == *n {
            continue;
        }
        changes += 1;
        assert!(sel.contains(*c), "{c:?} hors de la sélection : {n}");
        assert!(bornes.contains(*c), "{c:?} hors des bornes annoncées");
        let nom = n.split_once('|').map_or(n.as_str(), |(a, _)| a).to_string();
        *par_bloc.entry(nom).or_default() += 1;
    }
    assert_eq!(
        cr.rapport.blocs,
        Some(changes as u64),
        "le compte est exact"
    );
    for nom in par_bloc.keys() {
        assert!(
            [
                AIR,
                PIERRE,
                "minecraft:stone_slab",
                "minecraft:stone_stairs",
                "minefield:stone_quarter_block"
            ]
            .contains(&nom.as_str()),
            "{nom} n'est pas de la famille : {par_bloc:?}"
        );
    }
    assert!(
        par_bloc.get("minecraft:stone_slab").is_some_and(|n| *n > 0),
        "{par_bloc:?}"
    );
    assert!(
        par_bloc
            .get("minecraft:stone_stairs")
            .is_some_and(|n| *n > 0),
        "{par_bloc:?}"
    );
    // La falaise est la même sur toute la profondeur : loin des bords nord
    // et sud de la sélection — où la surface se raccorde à la falaise d'avant,
    // restée au-dehors —, chaque escalier monte vers l'est, droit.
    for (c, n) in apres.iter().filter(|(_, n)| n.contains("_stairs")) {
        if c.z < sel.min.z + 2 || c.z > sel.max.z - 2 {
            continue;
        }
        assert_eq!(prop(n, "facing"), Some("east"), "{c:?} : {n}");
        assert_eq!(prop(n, "vertical"), Some("false"), "{c:?} : {n}");
        assert_eq!(prop(n, "shape"), Some("straight"), "{c:?} : {n}");
    }
    // La surface relue ne s'écarte de la surface lisse que de la marche d'un
    // huitième de colonne, et monte de l'ouest vers l'est sans jamais
    // redescendre.
    let h = hauteurs(&apres, &p, &sel);
    for z in sel.min.z..=sel.max.z {
        let mut avant_x = i64::MIN;
        for x in sel.min.x..=sel.max.x {
            let v = h[&(x, z)];
            assert!(v >= avant_x, "({x}, {z}) redescend : {v} après {avant_x}");
            avant_x = v;
        }
    }
    assert_eq!(h[&(sel.min.x, 30)], -40 * UN, "le pied reste au pied");
    assert_eq!(h[&(sel.max.x, 30)], -36 * UN, "le haut reste en haut");
}

/// **Un escalier porte la forme que le JEU lui recalculerait**
/// (`StairBlock.getStairsShape`), transcrite ici à part, sur les noms : un
/// voisin de devant perpendiculaire fait une marche extérieure, de derrière
/// une marche intérieure. Sur un terrain de plots en désordre, les quatre
/// marches tournantes doivent apparaître — sinon le test ne prouverait rien —,
/// d'où des escaliers et des dalles seuls : les formes verticales et les
/// quarts prendraient les coins.
#[test]
fn les_escaliers_prennent_la_forme_que_le_jeu_leur_donnerait() {
    let st = monde();
    plots(&st, 1, 1, 6);
    let p = pack();
    let sel = boite(SEL.0, SEL.1);
    let d = Demande {
        escaliers_verticaux: false,
        dalles_verticales: false,
        quarts: false,
        rayon: 1,
        ..tout(PIERRE)
    };
    lisser(&st, &sel, &d, &avec_pack(&p)).unwrap();
    let apres = noms(&st, &boite(AUTOUR.0, AUTOUR.1));
    let mut formes: BTreeMap<String, usize> = BTreeMap::new();
    for (c, n) in &apres {
        if !n.contains("_stairs") {
            continue;
        }
        let forme = prop(n, "shape").unwrap().to_string();
        assert_eq!(
            Some(forme.as_str()),
            forme_du_jeu(&apres, *c),
            "{c:?} : {n}"
        );
        *formes.entry(forme).or_default() += 1;
    }
    for f in ["inner_left", "inner_right", "outer_left", "outer_right"] {
        assert!(formes.contains_key(f), "aucune marche {f} : {formes:?}");
    }
}

/// **L'escalier VERTICAL reste droit**, et il compte comme un voisin pour
/// la règle des escaliers droits — c'est un escalier pour le jeu. Sur des
/// pentes raides, toutes les formes servent : le test l'exige.
#[test]
fn l_escalier_vertical_reste_droit_et_compte_comme_voisin() {
    let st = monde();
    plots(&st, 2, 3, 4);
    let p = pack();
    let sel = boite(SEL.0, SEL.1);
    let d = Demande {
        rayon: 1,
        ..tout(PIERRE)
    };
    lisser(&st, &sel, &d, &avec_pack(&p)).unwrap();
    let apres = noms(&st, &boite(AUTOUR.0, AUTOUR.1));
    let mut verticaux = 0;
    for (c, n) in &apres {
        if !n.contains("_stairs") {
            continue;
        }
        if prop(n, "vertical") == Some("true") {
            verticaux += 1;
            assert_eq!(prop(n, "shape"), Some("straight"), "{c:?}");
        } else {
            assert_eq!(prop(n, "shape"), forme_du_jeu(&apres, *c), "{c:?} : {n}");
        }
    }
    assert!(verticaux > 0, "aucun escalier vertical posé");
    let mut genres: BTreeMap<&str, usize> = BTreeMap::new();
    for n in apres.values() {
        let g = match (
            n.split_once('|').map(|(a, _)| a),
            prop(n, "vertical"),
            prop(n, "edge"),
        ) {
            (Some("minecraft:stone_slab"), Some("false"), _) => "dalle",
            (Some("minecraft:stone_slab"), Some("true"), _) => "dalle verticale",
            (Some("minecraft:stone_stairs"), Some("false"), _) => "escalier",
            (Some("minecraft:stone_stairs"), Some("true"), _) => "escalier vertical",
            (Some("minefield:stone_quarter_block"), _, Some(e)) if e.starts_with("bottom") => {
                "quart couché"
            }
            (Some("minefield:stone_quarter_block"), _, Some(_)) => "quart debout",
            _ => continue,
        };
        *genres.entry(g).or_default() += 1;
    }
    assert_eq!(genres.len(), 6, "chaque forme sert : {genres:?}");

    // Sans quarts ni dalles verticales, des escaliers VERTICAUX ont des
    // escaliers perpendiculaires devant ou derrière : la règle du jeu les
    // tournerait — ils restent droits. Le test l'exige, sinon il ne
    // prouverait rien.
    let st = monde();
    plots(&st, 2, 3, 4);
    let d = Demande {
        rayon: 1,
        quarts: false,
        dalles_verticales: false,
        ..tout(PIERRE)
    };
    lisser(&st, &sel, &d, &avec_pack(&p)).unwrap();
    let apres = noms(&st, &boite(AUTOUR.0, AUTOUR.1));
    let mut tourneraient = 0;
    for (c, n) in &apres {
        if n.contains("_stairs") && prop(n, "vertical") == Some("true") {
            assert_eq!(prop(n, "shape"), Some("straight"), "{c:?}");
            if forme_du_jeu(&apres, *c) != Some("straight") {
                tourneraient += 1;
            }
        }
    }
    assert!(
        tourneraient > 0,
        "aucun escalier vertical que la règle tournerait"
    );
}

/// Des plots de 4 × 4 colonnes sur un sol à −44, chacun haut d'un nombre de
/// marches de `pas` blocs tiré sous `n` : des pentes dans tous les sens, des
/// coins rentrants et saillants — raides dès que le pas dépasse un bloc, là
/// où les formes VERTICALES servent.
fn plots(st: &St, graine: u64, pas: i32, n: u64) {
    poser(st, boite((0, -64, 0), (63, -45, 63)), PIERRE);
    for z in 0..16 {
        for x in 0..16 {
            let h = (tf_ops::hash3(x, 0, z, graine) % n) as i32 * pas;
            if h > 0 {
                poser(
                    st,
                    boite((4 * x, -44, 4 * z), (4 * x + 3, -45 + h, 4 * z + 3)),
                    PIERRE,
                );
            }
        }
    }
}

/// `StairBlock.getStairsShape`, sur les noms.
fn forme_du_jeu(monde: &BTreeMap<BlockPos, String>, p: BlockPos) -> Option<&'static str> {
    let etat = monde.get(&p)?;
    let escalier = |n: &String| n.contains("_stairs");
    if !escalier(etat) {
        return None;
    }
    let (f, moitie) = (prop(etat, "facing")?, prop(etat, "half")?);
    let pas = |d: &str| match d {
        "north" => (0, -1),
        "south" => (0, 1),
        "east" => (1, 0),
        _ => (-1, 0),
    };
    let gauche = |d: &str| match d {
        "north" => "west",
        "west" => "south",
        "south" => "east",
        _ => "north",
    };
    let inverse = |d: &str| match d {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        _ => "east",
    };
    let axe = |d: &str| d == "north" || d == "south";
    let voisin = |d: &str| {
        let (dx, dz) = pas(d);
        monde.get(&BlockPos::new(p.x + dx, p.y, p.z + dz))
    };
    let peut_prendre = |cote: &str| match voisin(cote) {
        Some(v) if escalier(v) => prop(v, "facing") != Some(f) || prop(v, "half") != Some(moitie),
        _ => true,
    };
    if let Some(v) = voisin(f).filter(|v| escalier(v) && prop(v, "half") == Some(moitie)) {
        let d1 = prop(v, "facing")?;
        if axe(d1) != axe(f) && peut_prendre(inverse(d1)) {
            return Some(if d1 == gauche(f) {
                "outer_left"
            } else {
                "outer_right"
            });
        }
    }
    if let Some(v) = voisin(inverse(f)).filter(|v| escalier(v) && prop(v, "half") == Some(moitie)) {
        let d2 = prop(v, "facing")?;
        if axe(d2) != axe(f) && peut_prendre(d2) {
            return Some(if d2 == gauche(f) {
                "inner_left"
            } else {
                "inner_right"
            });
        }
    }
    Some("straight")
}

/// **Relisser ce qui est lissé ne le fait pas monter.** Une dalle relue
/// comme un bloc plein ferait gagner une demi-case à chaque passage ; la
/// hauteur moyenne de la sélection ne doit bouger que de l'arrondi.
#[test]
fn relisser_ne_fait_pas_monter_le_terrain() {
    let st = monde();
    butte(&st);
    let p = pack();
    let sel = boite(SEL.0, SEL.1);
    let autour = boite(AUTOUR.0, AUTOUR.1);
    lisser(&st, &sel, &tout(PIERRE), &avec_pack(&p)).unwrap();
    let h1 = hauteurs(&noms(&st, &autour), &p, &sel);
    lisser(&st, &sel, &tout(PIERRE), &avec_pack(&p)).unwrap();
    let h2 = hauteurs(&noms(&st, &autour), &p, &sel);
    let moyenne = |h: &BTreeMap<(i32, i32), i64>| h.values().sum::<i64>() / h.len() as i64;
    let ecart = moyenne(&h2) - moyenne(&h1);
    assert!(
        ecart.abs() <= UN / 16,
        "la moyenne a bougé de {} seizièmes",
        ecart * 16 / UN
    );
}

/// **Du plat reste plat** : pas une case écrite.
#[test]
fn un_terrain_plat_ne_change_pas() {
    let st = monde();
    poser(&st, boite((0, -64, 0), (63, -41, 63)), PIERRE);
    let p = pack();
    let cr = lisser(&st, &boite(SEL.0, SEL.1), &tout(PIERRE), &avec_pack(&p)).unwrap();
    assert_eq!(cr.rapport.blocs, Some(0));
    assert!(cr.rapport.patches.is_empty(), "rien à écrire");
    let e = cr.rapport.etages;
    assert!(e[0] > 0 && e[1..].iter().all(|n| *n == 0), "{e:?}");
    // Sans compter, pas de compte : le rapport ne l'invente pas.
    let sans = Options {
        compter: false,
        ..avec_pack(&p)
    };
    let cr = lisser(&st, &boite(SEL.0, SEL.1), &tout(PIERRE), &sans).unwrap();
    assert_eq!(cr.rapport.blocs, None);
}

/// **Un état de la famille qui ne remplit rien n'est pas du sol** : un
/// prolongement de quart de bloc qui flotte au-dessus d'un sol plat ne
/// soulève pas le terrain autour de lui.
#[test]
fn un_etat_qui_ne_remplit_rien_n_est_pas_du_sol() {
    let st = monde();
    poser(&st, boite((0, -64, 0), (63, -41, 63)), PIERRE);
    // Un carré de sept sur sept : un seul prolongement ne ferait bouger la
    // moyenne que d'un seizième de bloc, sous le seuil d'un huitième.
    poser(
        &st,
        boite((27, -37, 27), (33, -37, 33)),
        "minefield:stone_quarter_block|north=true",
    );
    let p = pack();
    let cr = lisser(&st, &boite(SEL.0, SEL.1), &tout(PIERRE), &avec_pack(&p)).unwrap();
    assert_eq!(cr.rapport.blocs, Some(0));
}

/// **Le bord se raccorde au monde du dehors** : hors de la sélection, la
/// surface est celle du MONDE — c'est ce qui y sera encore après. Recalculé
/// ici à part : la surface brute des hauteurs posées, lissée DANS la
/// sélection, gardée dehors ; chaque case de la colonne du bord doit porter
/// la forme que cette surface choisit.
#[test]
fn le_bord_se_raccorde_au_monde_du_dehors() {
    let st = monde();
    // Haut à l'ouest de x = 20 (dessus à −30), bas à l'est (à −40) ; la
    // sélection commence à la falaise.
    poser(&st, boite((0, -64, 0), (19, -31, 63)), PIERRE);
    poser(&st, boite((20, -64, 0), (63, -41, 63)), PIERRE);
    let p = pack();
    let sel = boite((20, -64, 8), (50, -20, 55));
    let d = tout(PIERRE);
    let cr = lisser(&st, &sel, &d, &avec_pack(&p)).unwrap();
    assert!(
        cr.rapport.blocs.unwrap() > 0,
        "le bord monte vers le dehors"
    );

    let m = d.rayon as i32;
    let (x0, z0) = (sel.min.x - m, sel.min.z - m);
    let w = (sel.max.x - sel.min.x + 1 + 2 * m) as u32;
    let prof = (sel.max.z - sel.min.z + 1 + 2 * m) as u32;
    let mut brute = Surface::vide(x0, z0, w, prof);
    for z in z0..z0 + prof as i32 {
        for x in x0..x0 + w as i32 {
            brute.set(x, z, if x < 20 { -30 * UN } else { -40 * UN });
        }
    }
    let lisse = brute.lissee(d.rayon, d.passes);
    let mut voulue = brute.clone();
    for z in sel.min.z..=sel.max.z {
        for x in sel.min.x..=sel.max.x {
            voulue.set(x, z, lisse.get(x, z).unwrap());
        }
    }
    let f = famille(&p, &d).unwrap();
    let masques: Vec<u8> = f.formes.iter().map(|x| x.occupation).collect();
    let apres = noms(&st, &boite((20, -45, 30), (20, -25, 30)));
    let q = voulue.quarts(20, 30).unwrap();
    let nom = |s: &str| {
        s.split_once('|')
            .map_or(s.to_string(), |(a, _)| a.to_string())
    };
    let mut formes = 0;
    for y in -45..=-25 {
        let n = &apres[&BlockPos::new(20, y, 30)];
        let attendu = match occupation_visee(&q, y) {
            0 => AIR.to_string(),
            PLEINE => PIERRE.to_string(),
            v => match choisir(v, &masques) {
                Choix::Vide => AIR.to_string(),
                Choix::Plein => PIERRE.to_string(),
                Choix::Forme(i) => {
                    formes += 1;
                    f.formes[i].cle.clone()
                }
            },
        };
        // Un escalier peut tourner en coin : c'est son BLOC et son sens
        // qu'on compare ici, sa forme a son propre test.
        if attendu.contains("_stairs") {
            assert_eq!(nom(n), nom(&attendu), "y = {y}");
            assert_eq!(prop(n, "facing"), prop(&attendu, "facing"), "y = {y}");
        } else {
            assert_eq!(*n, attendu, "y = {y}");
        }
    }
    assert!(formes > 0, "la colonne du bord porte des formes");
}

/// **La matière comble en montant, jamais une grotte** : le sol de terre
/// reste de la terre, la grotte sous le dessus reste vide, et ce qui monte
/// est de la pierre.
#[test]
fn la_matiere_comble_sous_la_surface_mais_pas_les_grottes() {
    let st = monde();
    poser(&st, boite((0, -64, 0), (31, -41, 63)), "minecraft:dirt");
    poser(&st, boite((32, -64, 0), (63, -33, 63)), PIERRE);
    let grotte = boite((24, -52, 20), (31, -46, 40));
    poser(&st, grotte, AIR);
    let autour = boite(AUTOUR.0, AUTOUR.1);
    let avant = noms(&st, &autour);
    let p = pack();
    lisser(&st, &boite(SEL.0, SEL.1), &tout(PIERRE), &avec_pack(&p)).unwrap();
    let apres = noms(&st, &autour);
    for y in grotte.min.y..=grotte.max.y {
        for z in grotte.min.z..=grotte.max.z {
            for x in grotte.min.x..=grotte.max.x {
                assert_eq!(
                    apres[&BlockPos::new(x, y, z)],
                    AIR,
                    "la grotte s'est remplie"
                );
            }
        }
    }
    let mut monte = 0;
    for (c, n) in &apres {
        if avant[c] == *n {
            continue;
        }
        assert!(!n.contains("dirt"), "{c:?} : de la terre posée");
        if avant[c] == AIR && c.x < 32 {
            monte += 1;
        }
        if avant[c] == "minecraft:dirt" && *n != AIR {
            // Une case de terre que la surface coupe prend une FORME —
            // jamais le bloc plein : pleine, elle l'était déjà.
            assert!(n.contains("stone") && n != PIERRE, "{c:?} : {n}");
        }
    }
    assert!(monte > 0, "le pied de la falaise a monté");
    // Sous la surface, la terre est restée de la terre.
    assert_eq!(apres[&BlockPos::new(12, -50, 30)], "minecraft:dirt");

    // Avec des dalles SEULES, une case presque pleine prend le bloc plein
    // plutôt qu'une dalle — et une case de terre presque pleine le reste. La
    // terre est cette fois le HAUT : la surface l'entame au bord.
    let st = monde();
    poser(&st, boite((0, -64, 0), (31, -33, 63)), "minecraft:dirt");
    poser(&st, boite((32, -64, 0), (63, -41, 63)), PIERRE);
    let avant = noms(&st, &autour);
    let dalles = Demande {
        escaliers: false,
        escaliers_verticaux: false,
        dalles_verticales: false,
        quarts: false,
        ..tout(PIERRE)
    };
    lisser(&st, &boite(SEL.0, SEL.1), &dalles, &avec_pack(&p)).unwrap();
    let apres = noms(&st, &autour);
    let (mut pleins, mut entamee) = (0, 0);
    for (c, n) in &apres {
        if avant[c] == "minecraft:dirt" {
            assert!(
                *n != PIERRE,
                "{c:?} : la terre presque pleine a pris le bloc plein"
            );
            if n != &avant[c] {
                entamee += 1;
            }
        }
        if avant[c] == AIR && *n == PIERRE {
            pleins += 1;
        }
    }
    assert!(pleins > 0, "le bloc plein sert");
    assert!(entamee > 0, "la surface entame la terre");
}

/// **Une forme qui surplombe une grotte ne la fait pas combler** : une dalle
/// de la famille qui flotte au-dessus du vide, au milieu d'un plateau qui la
/// recouvre, devient pleine — l'air dessous reste de l'air.
#[test]
fn une_forme_en_surplomb_ne_fait_pas_combler_sa_grotte() {
    let st = monde();
    poser(&st, boite((0, -64, 0), (63, -31, 63)), PIERRE);
    // Un puits d'une colonne, fermé en haut par une dalle.
    poser(&st, boite((30, -40, 30), (30, -31, 30)), AIR);
    poser(
        &st,
        boite((30, -31, 30), (30, -31, 30)),
        "minecraft:stone_slab|facing=east,type=bottom,vertical=false",
    );
    let p = pack();
    lisser(&st, &boite(SEL.0, SEL.1), &tout(PIERRE), &avec_pack(&p)).unwrap();
    let apres = noms(&st, &boite((30, -41, 30), (30, -30, 30)));
    assert_eq!(
        apres[&BlockPos::new(30, -31, 30)],
        PIERRE,
        "la dalle recouverte redevient pleine"
    );
    for y in -40..=-32 {
        assert_eq!(apres[&BlockPos::new(30, y, 30)], AIR, "y = {y} : comblé");
    }
}

/// **Un habillage recouvert redevient plein** : dans un plateau, une
/// colonne creuse coiffée d'une marche d'escalier et d'une dalle — deux
/// formes de la famille empilées, d'un lissage d'avant. Le plateau autour
/// la recouvre : les deux redeviennent pleines, et l'air au-dessus aussi.
#[test]
fn un_habillage_recouvert_redevient_plein() {
    let st = monde();
    poser(&st, boite((0, -64, 0), (63, -31, 63)), PIERRE);
    poser(&st, boite((30, -33, 30), (30, -31, 30)), AIR);
    poser(
        &st,
        boite((30, -33, 30), (30, -33, 30)),
        "minecraft:stone_stairs|facing=east,half=bottom,shape=straight,vertical=false",
    );
    poser(
        &st,
        boite((30, -32, 30), (30, -32, 30)),
        "minecraft:stone_slab|facing=east,type=bottom,vertical=false",
    );
    let p = pack();
    lisser(&st, &boite(SEL.0, SEL.1), &tout(PIERRE), &avec_pack(&p)).unwrap();
    let apres = noms(&st, &boite((30, -34, 30), (30, -30, 30)));
    for y in -33..=-31 {
        assert_eq!(apres[&BlockPos::new(30, y, 30)], PIERRE, "y = {y}");
    }
    assert_eq!(apres[&BlockPos::new(30, -30, 30)], AIR);
}

/// **Une forme ne borne que l'écriture** : un cylindre au milieu de la falaise
/// n'écrit que dans lui — la surface, elle, s'est calculée sur toute la
/// sélection.
#[test]
fn une_forme_borne_l_ecriture() {
    let st = monde();
    falaise(&st);
    let p = pack();
    let sel = boite(SEL.0, SEL.1);
    let autour = boite(AUTOUR.0, AUTOUR.1);
    let avant = noms(&st, &autour);
    let forme = Forme::Cylindre {
        centre: [32, -40, 30],
        rayons: [8.0, 8.0],
        demi_hauteur: 30.0,
    };
    let o = Options {
        forme: forme.clone(),
        ..avec_pack(&p)
    };
    let cr = lisser(&st, &sel, &tout(PIERRE), &o).unwrap();
    let apres = noms(&st, &autour);
    let mut changes = 0;
    for (c, n) in &apres {
        if avant[c] != *n {
            changes += 1;
            assert!(forme.contient(c.x, c.y, c.z), "{c:?} hors du cylindre");
        }
    }
    assert!(changes > 0);
    assert_eq!(cr.rapport.blocs, Some(changes));
}

/// **Sans pack, refus** — les formes ne se lisent que là — et sans rien
/// écrire.
#[test]
fn sans_pack_le_lissage_en_formes_refuse() {
    let st = monde();
    falaise(&st);
    let sel = boite(SEL.0, SEL.1);
    let e = lisser(&st, &sel, &tout(PIERRE), &Options::default()).unwrap_err();
    assert!(matches!(e, Erreur::SansPack { .. }), "{e}");
    let p = pack();
    let e = lisser(&st, &sel, &tout("minecraft:oak_slab"), &avec_pack(&p)).unwrap_err();
    assert!(matches!(e, Erreur::Famille { .. }), "{e}");
    assert!(e.to_string().contains("minecraft:oak_slab"), "{e}");
    assert!(e.to_string().contains("Rien n'a été écrit"), "{e}");
}

/// **Le descripteur** : sous `//smooth`, avec le pack, et des défauts qui
/// disent « toutes les formes, de la pierre ».
#[test]
fn le_descripteur_du_lissage_en_formes() {
    let d = descripteur("lisser-formes").unwrap();
    assert!(d.we.contains(&"//smooth"));
    assert!(d.cout.pack && d.cout.forme && d.cout.colonne);
    let mut i = Interner::new();
    let t = construire("lisser-formes", &d.defauts(), &mut i).unwrap();
    assert_eq!(t.id(), "lisser-formes");
    let Travail::Composee(Composee::LisserFormes(dem)) = t else {
        panic!("le lissage en formes est une composée")
    };
    assert_eq!(
        dem,
        Demande {
            rayon: 2,
            ..tout(PIERRE)
        }
    );
    let mut p = d.defauts();
    p.poser("dalles", Valeur::texte("non"));
    p.poser("quarts", Valeur::texte("non"));
    p.poser("escaliers_verticaux", Valeur::texte("non"));
    p.poser("matiere", Valeur::texte("stone_bricks"));
    let Travail::Composee(Composee::LisserFormes(dem)) =
        construire("lisser-formes", &p, &mut i).unwrap()
    else {
        panic!()
    };
    assert!(!dem.dalles && dem.escaliers && !dem.quarts && !dem.escaliers_verticaux);
    assert!(dem.dalles_verticales);
    assert_eq!(
        dem.matiere, "minecraft:stone_bricks",
        "la matière se lit comme un bloc"
    );
    p.poser("quarts", Valeur::texte("peut-etre"));
    assert!(
        construire("lisser-formes", &p, &mut i).is_err(),
        "un mot hors du choix est refusé"
    );
}

// ── le vrai pack ────────────────────────────────────────────────────────────

// ── le relief en formes ─────────────────────────────────────────────────────

/// Un relief du catalogue, ses réglages par-dessus ses défauts.
fn relief(
    st: &St,
    op: &str,
    reglages: &[(&str, Valeur)],
    sel: &BBox,
    o: &Options,
) -> Result<CompteRendu, Erreur> {
    let mut p = descripteur(op).unwrap().defauts();
    for (k, v) in reglages {
        p.poser(k, v.clone());
    }
    let mut i = Interner::new();
    let t = construire(op, &p, &mut i).unwrap();
    executer(&t, st, &SURFACE, Folder::Region, sel, &mut i, o)
}

/// Un sol plat de pierre : le dessus de ses blocs à −41, sa surface à −40.
fn plat(st: &St) {
    poser(st, boite((0, -64, 0), (63, -41, 63)), PIERRE);
}

fn oui(b: bool) -> Valeur {
    Valeur::texte(if b { "oui" } else { "non" })
}

/// La plus haute marche entre deux colonnes voisines le long de x.
fn plus_haute_marche(h: &BTreeMap<(i32, i32), i64>) -> i64 {
    h.iter()
        .filter_map(|(&(x, z), &a)| h.get(&(x + 1, z)).map(|&b| (a - b).abs()))
        .max()
        .unwrap_or(0)
}

fn rampe(en_formes: bool, vers: [i32; 3]) -> Vec<(&'static str, Valeur)> {
    vec![
        ("depuis", Valeur::Vecteur([8, -41, 32])),
        ("vers", Valeur::Vecteur(vers)),
        ("attenuation", Valeur::Entier(0)),
        ("en_formes", oui(en_formes)),
        ("matiere", Valeur::texte(PIERRE)),
    ]
}

/// La rampe posée sur un sol plat, et la surface relue de l'intérieur.
/// Sur les deux rangées du bord, la rampe retombe vers le terrain resté plat
/// DEHORS : c'est un talus — dalles verticales, quarts de bloc —, pas la
/// rampe. On la juge à l'intérieur.
fn poser_la_rampe(
    en_formes: bool,
    vers: [i32; 3],
) -> (BTreeMap<BlockPos, String>, BTreeMap<(i32, i32), i64>) {
    let p = pack();
    let sel = boite((8, -64, 28), (56, -20, 36));
    let st = monde();
    plat(&st);
    relief(&st, "pente", &rampe(en_formes, vers), &sel, &avec_pack(&p)).unwrap();
    let monde = noms(&st, &sel);
    let h = hauteurs(&monde, &p, &sel)
        .into_iter()
        .filter(|((_, z), _)| (29..=35).contains(z))
        .collect();
    (monde, h)
}

/// **La pente en formes suit la rampe à la demi-case**, là où la pente
/// ordinaire monte par marches d'un bloc : huit blocs sur quarante-huit
/// colonnes, une montée de 1/6. La surface relue — chaque forme comptée pour
/// ce qu'elle remplit — reste à moins d'une demi-case de la rampe EXACTE,
/// calculée ici à la main, et deux colonnes voisines ne diffèrent jamais
/// d'un bloc entier. Si douce, la rampe est toute en DALLES : un escalier
/// n'épouse qu'une pente raide.
#[test]
fn la_pente_en_formes_suit_la_rampe_a_la_demi_case() {
    let vers = [56, -33, 32];
    let (ordinaire, marches) = poser_la_rampe(false, vers);
    assert_eq!(
        plus_haute_marche(&marches),
        UN,
        "la pente ordinaire monte par blocs"
    );
    assert!(ordinaire.values().all(|n| n == PIERRE || n == AIR));
    let (monde_formes, h) = poser_la_rampe(true, vers);
    assert!(plus_haute_marche(&h) <= UN / 2, "{}", plus_haute_marche(&h));
    for (&(x, z), &v) in &h {
        // Le dessus visé en (x, z) : −41 + 8·(x − 8)/48, la surface un bloc
        // au-dessus.
        let voulue = (-40 * UN * 6 + (x as i64 - 8) * UN) as f64 / 6.0;
        assert!(
            (v as f64 - voulue).abs() <= (UN / 2) as f64,
            "({x}, {z}) : {} au lieu de {}",
            v as f64 / UN as f64,
            voulue / UN as f64
        );
    }
    let dalles = monde_formes
        .iter()
        .filter(|(c, n)| (29..=35).contains(&c.z) && n.contains("_slab"))
        .count();
    assert!(dalles >= 7 * 20, "{dalles} dalles seulement");
}

/// **Une rampe à 45° s'habille d'ESCALIERS** qui montent vers l'est — au
/// milieu de la rampe, loin des bords —, chacun de la forme que le jeu lui
/// recalculerait ; la surface reste à moins d'une demi-case de la rampe. Elle
/// passe exactement sur les seuils des huitièmes : c'est la règle d'égalité
/// d'`occupation_visee` qui en fait un escalier, pas un bloc coiffé d'un
/// quart.
#[test]
fn une_rampe_raide_s_habille_d_escaliers() {
    let (monde_formes, h) = poser_la_rampe(true, [16, -33, 32]);
    for (&(x, z), &v) in &h {
        let voulue = (-40 + (x - 8).clamp(0, 8)) as i64 * UN;
        assert!(
            (v - voulue).abs() <= UN / 2,
            "({x}, {z}) : {v} au lieu de {voulue}"
        );
    }
    let mut escaliers = 0;
    for (c, n) in &monde_formes {
        if n.contains("_stairs") && (30..=34).contains(&c.z) {
            assert_eq!(prop(n, "facing"), Some("east"), "{c:?} : {n}");
            assert_eq!(prop(n, "vertical"), Some("false"), "{c:?} : {n}");
            assert_eq!(
                Some(prop(n, "shape").unwrap()),
                forme_du_jeu(&monde_formes, *c)
            );
            escaliers += 1;
        }
    }
    assert!(escaliers >= 5 * 7, "{escaliers} escaliers seulement");
}

/// **Éteint, c'est le relief d'avant** : même terrassement, au bloc près ;
/// allumé, le même terrassement et la famille demandée.
#[test]
fn le_relief_ne_s_habille_que_sur_demande() {
    for op in ["elever", "aplanir", "pente"] {
        let d = descripteur(op).unwrap();
        assert_eq!(d.defauts().get("en_formes"), Some(&oui(false)), "{op}");
        let mut p = d.defauts();
        if op == "pente" {
            p.poser("vers", Valeur::Vecteur([9, 4, 0]));
        }
        let mut i = Interner::new();
        let Ok(Travail::Composee(Composee::Relief(t))) = construire(op, &p, &mut i) else {
            panic!("{op} : éteint, le relief ordinaire")
        };
        p.poser("en_formes", oui(true));
        p.poser("matiere", Valeur::texte("minecraft:oak_planks"));
        p.poser("quarts", oui(false));
        let Ok(Travail::Composee(Composee::ReliefFormes { relief, famille })) =
            construire(op, &p, &mut i)
        else {
            panic!("{op} : allumé, en formes")
        };
        assert_eq!(relief, t, "{op}");
        assert_eq!(famille.matiere, "minecraft:oak_planks");
        assert!(!famille.quarts && famille.dalles && famille.escaliers);
    }
}

/// **Une butte élevée en formes** : six blocs au milieu, l'atténuation
/// jusqu'au bord. La surface relue est celle que le calcul PUR vise
/// (`relief_en_formes`) à moins d'une demi-case, sans surplomb ni trou sous
/// elle, et chaque escalier a la forme que le jeu lui recalculerait.
#[test]
fn une_butte_elevee_en_formes_est_la_surface_visee() {
    let p = pack();
    let st = monde();
    plat(&st);
    let sel = boite((16, -64, 16), (47, -20, 47));
    let reglages = [
        ("hauteur", Valeur::Entier(6)),
        ("attenuation", Valeur::Entier(100)),
        ("en_formes", oui(true)),
        ("matiere", Valeur::texte(PIERRE)),
    ];
    let cr = relief(&st, "elever", &reglages, &sel, &avec_pack(&p)).unwrap();
    assert!(cr.rapport.blocs.unwrap() > 0);
    // La surface visée, par le calcul pur, sur le sol plat relu à la main.
    let mut pr = descripteur("elever").unwrap().defauts();
    for (k, v) in &reglages {
        pr.poser(k, v.clone());
    }
    let Ok(Travail::Composee(Composee::ReliefFormes { relief: t, .. })) =
        construire("elever", &pr, &mut Interner::new())
    else {
        panic!()
    };
    let mut lue = Surface::vide(15, 15, 34, 34);
    for s in lue.s.iter_mut() {
        *s = -40 * UN;
    }
    let dedans = tf_ops::terrassement::emprise(&Forme::Boite, &sel).dedans;
    let voulue = tf_ops::executer::relief_en_formes(&t, &lue, &dedans, &sel);
    let apres = noms(&st, &sel);
    let h = hauteurs(&apres, &p, &sel);
    let mut pire = 0;
    for (&(x, z), &v) in &h {
        pire = pire.max((v - voulue.get(x, z).unwrap()).abs());
    }
    assert!(pire <= UN / 2, "écart {} case", pire as f64 / UN as f64);
    assert!(h.values().any(|&v| v >= -35 * UN), "le milieu est monté");
    for (c, n) in &apres {
        if c.y < -41 {
            assert_ne!(n, AIR, "{c:?} : le sol ne se creuse pas");
        }
        if n != AIR && c.y > sel.min.y {
            let dessous = &apres[&BlockPos::new(c.x, c.y - 1, c.z)];
            assert_ne!(dessous, AIR, "{c:?} : {n} en surplomb");
        }
        if n.contains("_stairs") {
            assert_eq!(
                Some(prop(n, "shape").unwrap()),
                forme_du_jeu(&apres, *c),
                "{c:?}"
            );
        }
    }
    for genre in ["_slab", "_stairs"] {
        assert!(apres.values().any(|n| n.contains(genre)), "aucun {genre}");
    }
}

/// **Un relief qui ne change rien ne décode rien** : aplanir un sol plat à
/// sa propre hauteur n'écrit pas un bloc et ne touche aucun chunk.
#[test]
fn un_relief_en_formes_qui_ne_change_rien_n_ecrit_rien() {
    let p = pack();
    let st = monde();
    plat(&st);
    let sel = boite((8, -64, 8), (40, -20, 40));
    let cr = relief(
        &st,
        "aplanir",
        &[
            ("niveau", Valeur::Entier(-41)),
            ("en_formes", oui(true)),
            ("matiere", Valeur::texte(PIERRE)),
        ],
        &sel,
        &avec_pack(&p),
    )
    .unwrap();
    assert!(cr.rapport.patches.is_empty(), "{:?}", cr.rapport.blocs);
    assert_eq!(cr.rapport.etages, [0; 5], "aucune section parcourue");
}

/// **Une colonne dont le dessus dépasse la sélection n'est pas à nous**,
/// en formes comme au bloc près : un pilier qui sort par le haut reste
/// entier quand on arase tout autour.
#[test]
fn une_colonne_qui_depasse_la_selection_reste_entiere() {
    let p = pack();
    let st = monde();
    plat(&st);
    poser(&st, boite((20, -40, 20), (20, -10, 20)), PIERRE);
    let sel = boite((8, -64, 8), (40, -20, 40));
    relief(
        &st,
        "aplanir",
        &[
            ("niveau", Valeur::Entier(-45)),
            ("attenuation", Valeur::Entier(0)),
            ("en_formes", oui(true)),
            ("matiere", Valeur::texte(PIERRE)),
        ],
        &sel,
        &avec_pack(&p),
    )
    .unwrap();
    let pilier = noms(&st, &boite((20, -50, 20), (20, -10, 20)));
    assert!(pilier.values().all(|n| n == PIERRE), "{pilier:?}");
    assert_eq!(
        noms(&st, &boite((30, -44, 30), (30, -44, 30)))[&BlockPos::new(30, -44, 30)],
        AIR,
        "autour, le sol est arasé"
    );
}

/// **Un trait de relief en formes monte au-dessus de ses propres cases** :
/// la forme — ici une couche d'un bloc au niveau du sol, ce qu'un pinceau
/// laisse — ne dit que QUELLES colonnes bougent ; le terrain monte de quatre
/// dans ses colonnes, et pas ailleurs.
#[test]
fn un_trait_de_relief_en_formes_monte_au_dessus_de_ses_cases() {
    let p = pack();
    let st = monde();
    plat(&st);
    let mut trait_ = tf_ops::Ensemble::new();
    for z in 20..=27 {
        trait_.inserer_rangee(-41, z, 20, 27);
    }
    let sel = boite((12, -64, 12), (35, -20, 35));
    let mut pr = descripteur("elever").unwrap().defauts();
    for (k, v) in [
        ("hauteur", Valeur::Entier(4)),
        ("attenuation", Valeur::Entier(0)),
        ("en_formes", oui(true)),
        ("matiere", Valeur::texte(PIERRE)),
    ] {
        pr.poser(k, v);
    }
    let mut i = Interner::new();
    let t = construire("elever", &pr, &mut i).unwrap();
    let o = Options {
        forme: Forme::cases(trait_),
        ..avec_pack(&p)
    };
    executer(&t, &st, &SURFACE, Folder::Region, &sel, &mut i, &o).unwrap();
    let h = hauteurs(&noms(&st, &sel), &p, &sel);
    assert_eq!(
        h[&(23, 23)],
        -36 * UN,
        "le milieu du trait est monté de quatre"
    );
    assert_eq!(h[&(12, 12)], -40 * UN, "hors du trait, rien ne bouge");
    assert_eq!(h[&(19, 23)], -40 * UN, "la colonne d'à côté non plus");
}

/// **Un habillage EMPILÉ que le relief recouvre redevient plein** : une
/// dalle posée sur un escalier, le terrain élevé de trois en formes — sous la
/// nouvelle surface, plus une forme partielle, ni la dalle ni l'escalier
/// d'en dessous.
#[test]
fn un_habillage_empile_que_le_relief_recouvre_redevient_plein() {
    let p = pack();
    let st = monde();
    plat(&st);
    let escalier = "minecraft:stone_stairs|facing=east,half=bottom,shape=straight,vertical=false";
    let dalle = "minecraft:stone_slab|facing=north,type=bottom,vertical=false";
    // Sur toute la sélection et une case autour : chaque colonne, et chacune
    // de ses voisines, porte l'empilement.
    poser(&st, boite((7, -41, 7), (32, -41, 32)), escalier);
    poser(&st, boite((7, -40, 7), (32, -40, 32)), dalle);
    let sel = boite((8, -64, 8), (31, -20, 31));
    relief(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(3)),
            ("attenuation", Valeur::Entier(0)),
            ("en_formes", oui(true)),
            ("matiere", Valeur::texte(PIERRE)),
        ],
        &sel,
        &avec_pack(&p),
    )
    .unwrap();
    for (c, n) in noms(&st, &boite((8, -42, 8), (31, -39, 31))) {
        assert_eq!(n, PIERRE, "{c:?} : une forme partielle sous la surface");
    }
}

/// **Au-dessus de zéro aussi** : la surface visée se serre au haut de la
/// sélection en 4 096ᵉ de bloc, comme le reste. Un sol à y = 10, élevé de
/// quatre sous une sélection qui monte à 40 : il monte de quatre — un
/// plafond compté en blocs l'aurait ramené vers zéro, rasé.
#[test]
fn au_dessus_de_zero_le_relief_en_formes_monte_aussi() {
    let p = pack();
    let t = Terrain {
        side: 2,
        sections: 8,
        ..Terrain::default()
    };
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
    let st = Staging::new(src, MemorySource::new());
    poser(&st, boite((0, -64, 0), (31, 63, 31)), AIR);
    poser(&st, boite((0, -64, 0), (31, 10, 31)), PIERRE);
    let sel = boite((4, -64, 4), (27, 40, 27));
    relief(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(4)),
            ("attenuation", Valeur::Entier(0)),
            ("en_formes", oui(true)),
            ("matiere", Valeur::texte(PIERRE)),
        ],
        &sel,
        &avec_pack(&p),
    )
    .unwrap();
    let h = hauteurs(&noms(&st, &sel), &p, &sel);
    assert_eq!(h[&(15, 15)], 15 * UN);
}

/// **La berge d'un ravin ne se creuse pas** : élever d'un bloc un terrain
/// qui longe un ravin de vingt, hors de la sélection. Les quarts des colonnes
/// du bord lisent le fond du ravin ; l'écriture, elle, reste entre l'ancienne
/// et la nouvelle surface de CHAQUE colonne, une case de marge.
#[test]
fn la_berge_d_un_ravin_ne_se_creuse_pas() {
    let p = pack();
    let st = monde();
    plat(&st);
    poser(&st, boite((0, -60, 24), (63, -41, 31)), AIR);
    let sel = boite((8, -64, 8), (40, -20, 23));
    relief(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(1)),
            ("attenuation", Valeur::Entier(0)),
            ("en_formes", oui(true)),
            ("matiere", Valeur::texte(PIERRE)),
        ],
        &sel,
        &avec_pack(&p),
    )
    .unwrap();
    let berge = noms(&st, &boite((8, -60, 23), (40, -43, 23)));
    assert!(berge.values().all(|n| n == PIERRE), "la berge creusée");
}

/// **Contre un mur, la colonne ne grimpe pas** : élever de deux un terrain
/// qui longe un mur de vingt, hors de la sélection. Les quarts du bord lisent
/// le haut du mur ; l'écriture, elle, s'arrête à la nouvelle surface de
/// chaque colonne — rien au-dessus.
#[test]
fn contre_un_mur_la_colonne_ne_grimpe_pas() {
    let p = pack();
    let st = monde();
    plat(&st);
    poser(&st, boite((0, -40, 24), (63, -21, 31)), PIERRE);
    let sel = boite((8, -64, 8), (40, -20, 23));
    relief(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(2)),
            ("attenuation", Valeur::Entier(0)),
            ("en_formes", oui(true)),
            ("matiere", Valeur::texte(PIERRE)),
        ],
        &sel,
        &avec_pack(&p),
    )
    .unwrap();
    let pied = noms(&st, &boite((8, -38, 23), (40, -30, 23)));
    assert!(
        pied.values().all(|n| n == AIR),
        "la colonne a grimpé contre le mur"
    );
    // Aux deux bouts, la colonne longe aussi le terrain resté bas dehors :
    // sa case du dessus y prend une forme. Le sol se juge entre les deux.
    let sol = noms(&st, &boite((10, -39, 23), (38, -39, 23)));
    assert!(
        sol.values().all(|n| n == PIERRE),
        "le sol est monté de deux"
    );
}

/// **Le cône en formes** : un cratère de six blocs autour du départ, sa
/// surface à moins d'une demi-case du cône EXACT — la distance au départ,
/// calculée ici à la main.
#[test]
fn le_cone_en_formes_suit_le_cone_a_la_demi_case() {
    let p = pack();
    let st = monde();
    plat(&st);
    let sel = boite((8, -64, 8), (40, -20, 40));
    let (cx, cz, r) = (24, 24, 12);
    relief(
        &st,
        "pente",
        &[
            ("depuis", Valeur::Vecteur([cx, -47, cz])),
            ("vers", Valeur::Vecteur([cx + r, -41, cz])),
            ("forme", Valeur::texte("cône")),
            ("attenuation", Valeur::Entier(0)),
            ("en_formes", oui(true)),
            ("matiere", Valeur::texte(PIERRE)),
        ],
        &sel,
        &avec_pack(&p),
    )
    .unwrap();
    let interieur = boite((14, -64, 14), (34, -20, 34));
    let h = hauteurs(&noms(&st, &interieur), &p, &interieur);
    for (&(x, z), &v) in &h {
        let d = (((x - cx).pow(2) + (z - cz).pow(2)) as f64).sqrt();
        let voulue = (-46.0 + 6.0 * (d / r as f64).min(1.0)) * UN as f64;
        assert!(
            (v as f64 - voulue).abs() <= (UN / 2) as f64 + 1.0,
            "({x}, {z}) : {} au lieu de {}",
            v as f64 / UN as f64,
            voulue / UN as f64
        );
    }
}

/// **Sans pack, le relief en formes refuse** avant d'écrire.
#[test]
fn sans_pack_le_relief_en_formes_refuse() {
    let st = monde();
    plat(&st);
    let sel = boite((8, -64, 28), (56, -20, 36));
    let avant = noms(&st, &sel);
    let r = relief(
        &st,
        "pente",
        &rampe(true, [56, -33, 32]),
        &sel,
        &Options::default(),
    );
    assert!(matches!(r, Err(Erreur::SansPack { .. })), "{r:?}");
    assert_eq!(noms(&st, &sel), avant);
}

// ── poser en formes ─────────────────────────────────────────────────────────

fn poser_en_formes(
    st: &St,
    forme: Forme,
    garder: bool,
    o: &Options,
) -> Result<CompteRendu, Erreur> {
    let mut p = descripteur("poser-formes").unwrap().defauts();
    p.poser("matiere", Valeur::texte(PIERRE));
    p.poser("garder", oui(garder));
    let mut i = Interner::new();
    let t = construire("poser-formes", &p, &mut i).unwrap();
    let sel = match &forme {
        Forme::Cases(e) => e.bornes().unwrap(),
        _ => boite((8, -60, 28), (40, -50, 34)),
    };
    let o = Options {
        forme,
        noms: o.noms,
        compter: o.compter,
        ..Options::default()
    };
    executer(&t, st, &SURFACE, Folder::Region, &sel, &mut i, &o)
}

/// Un ruban d'une case d'épaisseur, large de trois, qui monte d'un bloc
/// toutes les quatre colonnes — ce que l'outil Chemin pose « à plat » sur une
/// pente de 1/4 —, dans le vide : un pont.
fn ruban() -> tf_ops::Ensemble {
    let mut e = tf_ops::Ensemble::new();
    for x in 8..=40 {
        let y = -60 + (x - 8) / 4;
        for z in 30..=32 {
            e.inserer(BlockPos::new(x, y, z));
        }
    }
    e
}

/// **Un chemin en pente se pose en dalles** : le ruban du chemin, posé en
/// formes, n'a plus une seule marche d'un bloc — son dessus, moyenné le long
/// du ruban SEUL, s'habille de dalles —, et rien n'est écrit hors du ruban et
/// de la case juste au-dessus.
#[test]
fn un_chemin_en_pente_se_pose_en_dalles() {
    let p = pack();
    let st = monde();
    let e = ruban();
    let cr = poser_en_formes(&st, Forme::cases(e.clone()), false, &avec_pack(&p)).unwrap();
    assert!(cr.rapport.blocs.unwrap() > 0);
    let autour = boite((0, -64, 24), (48, -40, 38));
    let apres = noms(&st, &autour);
    let mut permis = e.clone();
    for c in e.cases() {
        permis.inserer(BlockPos::new(c.x, c.y + 1, c.z));
    }
    for (c, n) in &apres {
        if !permis.contient(*c) {
            assert_eq!(n, AIR, "{c:?} : écrit hors du ruban");
        }
    }
    let milieu = boite((8, -64, 31), (40, -40, 31));
    let h = hauteurs(&noms(&st, &milieu), &p, &milieu);
    assert!(plus_haute_marche(&h) <= UN / 2, "{}", plus_haute_marche(&h));
    assert!(
        apres
            .values()
            .any(|n| n.starts_with("minecraft:stone_slab")),
        "des dalles"
    );
    assert!(
        e.cases()
            .any(|c| apres[&BlockPos::new(c.x, c.y + 1, c.z)] != AIR),
        "l'habit pose aussi AU-DESSUS du ruban, là où la moyenne monte"
    );
    // Les deux bouts gardent leur hauteur à la demi-case : l'habit suit le
    // ruban, il ne le redessine pas.
    assert!((h[&(8, 31)] - (-59 * UN)).abs() <= UN / 2);
    assert!((h[&(40, 31)] - (-51 * UN)).abs() <= UN / 2);
}

/// **Une boîte n'a rien à habiller** : son dessus est plat, et poser en
/// formes pose ce que « poser » poserait.
#[test]
fn une_boite_se_pose_sans_habit() {
    let p = pack();
    let st = monde();
    let sel = boite((8, -60, 28), (40, -50, 34));
    poser_en_formes(&st, Forme::Boite, false, &avec_pack(&p)).unwrap();
    assert!(noms(&st, &sel).values().all(|n| n == PIERRE));
}

/// **« Garder ce qui est bâti »** : la forme ne remplit que l'air — la terre
/// sous le ruban reste de la terre.
#[test]
fn poser_en_formes_garde_ce_qui_est_bati() {
    let p = pack();
    let st = monde();
    let mut e = ruban();
    for c in ruban().cases() {
        e.inserer(BlockPos::new(c.x, c.y - 1, c.z));
    }
    let dessous = BlockPos::new(20, -58, 31);
    poser(&st, boite((20, -58, 31), (20, -58, 31)), "minecraft:dirt");
    poser_en_formes(&st, Forme::cases(e), true, &avec_pack(&p)).unwrap();
    assert_eq!(
        noms(&st, &BBox::single(dessous))[&dessous],
        "minecraft:dirt"
    );
    // Deux cases d'épaisseur : le dessus est celui de la couche du HAUT, et
    // il s'habille comme le ruban seul.
    let milieu = boite((8, -64, 31), (40, -40, 31));
    let h = hauteurs(&noms(&st, &milieu), &p, &milieu);
    assert!(plus_haute_marche(&h) <= UN / 2, "{}", plus_haute_marche(&h));
    assert!((h[&(8, 31)] - (-59 * UN)).abs() <= UN / 2);
}

/// **Sans pack, poser en formes refuse** avant d'écrire.
#[test]
fn sans_pack_poser_en_formes_refuse() {
    let st = monde();
    let r = poser_en_formes(&st, Forme::cases(ruban()), false, &Options::default());
    assert!(matches!(r, Err(Erreur::SansPack { .. })), "{r:?}");
    assert!(noms(&st, &boite((8, -60, 30), (40, -50, 32)))
        .values()
        .all(|n| n == AIR));
}

fn chemin_du_pack() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("TF_PACK")?);
    if p.is_relative() && !p.exists() {
        let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(&p);
        if r.exists() {
            return Some(r);
        }
    }
    Some(p)
}

/// **Le pack de ces tests est celui du serveur** : chaque état qu'il déclare
/// pour la famille de la pierre existe dans le vrai pack, avec la même
/// occupation — et la famille qu'on en tire est la même.
#[test]
fn le_pack_des_tests_est_celui_du_serveur() {
    let Some(racine) = chemin_du_pack() else {
        eprintln!("TF_PACK non défini : test sauté");
        return;
    };
    let src = tf_assets::Dossier::ouvrir(&racine).expect("pack lisible");
    let mut cat = tf_assets::Catalogue::new(tf_assets::catalogue::Disposition::Codex);
    cat.charger_codex(&src).expect("un codex");
    cat.resoudre_modeles(&src);
    let table = tf_blocks::Table::deriver(&cat);
    let p = pack();
    for nom in [
        PIERRE,
        "minecraft:stone_slab",
        "minecraft:stone_stairs",
        "minefield:stone_quarter_block",
    ] {
        let vrai = table.formes(nom).unwrap_or_else(|| panic!("{nom} absent"));
        for (cle, o) in p.formes(nom).unwrap() {
            let trouve = vrai.iter().find(|(c, _)| c == cle);
            assert_eq!(
                trouve.map(|(_, x)| *x),
                Some(*o),
                "{cle} : {:08b} attendu",
                o
            );
        }
    }
    let ici = famille(&p, &tout(PIERRE)).unwrap();
    let la = famille(&table, &tout(PIERRE)).unwrap();
    assert_eq!(la.blocs, ici.blocs);
    let cles = |f: &tf_ops::lissage_formes::Famille| -> Vec<(String, u8)> {
        f.formes
            .iter()
            .map(|x| (x.cle.clone(), x.occupation))
            .collect()
    };
    assert_eq!(
        cles(&la),
        cles(&ici),
        "les mêmes formes, dans le même ordre"
    );
}
