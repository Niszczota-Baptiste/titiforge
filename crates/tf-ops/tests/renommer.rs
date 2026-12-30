//! **Remplacer par NOM en gardant l'état — chêne → sapin.**
//!
//! Deux moitiés, et la jonction entre elles :
//!
//!  · la RÈGLE, pure : ce qu'un état devient, propriété par propriété, et ce
//!    que l'essence lit dans un exemple ;
//!  · l'OPÉRATION sur un vrai monde, croisée case par case avec la règle :
//!    l'étage palette (une section couverte) et l'étage bloc (une bordure)
//!    doivent rendre ce que la règle rend pour chaque case — c'est le
//!    croisement chemin rapide / chemin lent que ce dépôt exige de toute
//!    stratégie rapide. Les cases se comparent par NOM : un `StateId` n'a de
//!    sens que relativement à son interner.

use std::collections::{BTreeMap, BTreeSet};

use tf_anvil::Interner;
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{construire, Params, Valeur};
use tf_ops::edition::{copier, Erreur};
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::{essence_depuis, Ensemble, Forme, Issue, Noms, RegleDeNom};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

const FACINGS: [&str; 4] = ["north", "south", "east", "west"];
const SHAPES: [&str; 5] = [
    "straight",
    "inner_left",
    "inner_right",
    "outer_left",
    "outer_right",
];

/// Un PACK minuscule : ce que le jeu déclare pour les escaliers, les dalles,
/// les planches — et une chaise `minefield:*`, pour l'espace de noms.
///
/// `dark_spruce_planks` n'existe pas, exprès : c'est ce que l'essence
/// `oak → spruce` calcule pour `dark_oak_planks`, et elle doit le DIRE au lieu
/// de l'écrire.
fn pack() -> BTreeMap<String, tf_blocks::Declarees> {
    let mut p: BTreeMap<String, tf_blocks::Declarees> = BTreeMap::new();
    let ens = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    let escalier = || {
        let mut d = tf_blocks::Declarees::new();
        d.insert("facing".into(), ens(&FACINGS));
        d.insert("half".into(), ens(&["top", "bottom"]));
        d.insert("shape".into(), ens(&SHAPES));
        d
    };
    for n in [
        "minecraft:oak_stairs",
        "minecraft:spruce_stairs",
        "minecraft:dark_oak_stairs",
        "minecraft:birch_stairs",
    ] {
        p.insert(n.into(), escalier());
    }
    let mut dalle = tf_blocks::Declarees::new();
    dalle.insert("type".into(), ens(&["top", "bottom", "double"]));
    for n in ["minecraft:oak_slab", "minecraft:spruce_slab"] {
        p.insert(n.into(), dalle.clone());
    }
    // Une dalle qui ne connaît pas `double` : une valeur que l'arrivant ne
    // déclare pas ne passe pas.
    let mut demi = tf_blocks::Declarees::new();
    demi.insert("type".into(), ens(&["top", "bottom"]));
    p.insert("minecraft:demi_slab".into(), demi);
    for n in [
        "minecraft:oak_planks",
        "minecraft:spruce_planks",
        "minecraft:dark_oak_planks",
        "minecraft:stone",
        "minecraft:andesite",
    ] {
        p.insert(n.into(), tf_blocks::Declarees::new());
    }
    let mut chaise = tf_blocks::Declarees::new();
    chaise.insert("facing".into(), ens(&FACINGS));
    for n in ["minefield:oak_chair", "minefield:spruce_chair"] {
        p.insert(n.into(), chaise.clone());
    }
    p
}

fn bloc(de: &str, vers: &str) -> RegleDeNom {
    let (de, filtre) = tf_anvil::split_key(de);
    let (vers, imposees) = tf_anvil::split_key(vers);
    RegleDeNom::Bloc {
        de: de.into(),
        filtre,
        vers: vers.into(),
        imposees,
    }
}

fn devient(s: &str) -> Issue {
    Issue::Devient(s.to_string())
}

// ── LA RÈGLE ─────────────────────────────────────────────────────────────

/// **L'état passe, propriété par propriété.** Même famille : tout passe, y
/// compris `waterlogged`, que le pack ne déclare pas — un escalier inondé
/// reste inondé en sapin.
#[test]
fn un_escalier_garde_son_orientation_et_son_eau() {
    let p = pack();
    let r = bloc("minecraft:oak_stairs", "minecraft:spruce_stairs");
    assert_eq!(
        r.issue(
            "minecraft:oak_stairs|facing=north,half=top,shape=outer_left,waterlogged=true",
            Some(&p)
        ),
        devient("minecraft:spruce_stairs|facing=north,half=top,shape=outer_left,waterlogged=true")
    );
    // Un état sans propriété — écrit par le moteur, défaut omis — reste sans.
    assert_eq!(
        r.issue("minecraft:oak_stairs", Some(&p)),
        devient("minecraft:spruce_stairs")
    );
    // Ce qui n'est pas visé ne bouge pas.
    assert_eq!(r.issue("minecraft:oak_planks", Some(&p)), Issue::Hors);
    assert_eq!(
        r.issue("minecraft:oak_stairs_xl|facing=north", Some(&p)),
        Issue::Hors,
        "le NOM entier, pas un préfixe"
    );
}

/// **Ce qui décrit une forme que l'arrivant n'a pas, part.** Un escalier
/// devenu planche perd `facing`, `half`, `shape` — et `waterlogged`, qu'aucun
/// des deux ne déclare : une planche n'est pas de la même famille.
#[test]
fn devenu_planche_un_escalier_perd_sa_forme() {
    let p = pack();
    let r = bloc("minecraft:oak_stairs", "minecraft:oak_planks");
    assert_eq!(
        r.issue(
            "minecraft:oak_stairs|facing=north,half=top,shape=straight,waterlogged=true",
            Some(&p)
        ),
        devient("minecraft:oak_planks")
    );
}

/// **Une valeur que l'arrivant ne connaît pas ne passe pas** : `type=double`
/// vers une dalle qui n'a que `top` et `bottom` retombe sur le défaut du jeu.
#[test]
fn une_valeur_inconnue_de_l_arrivant_retombe_au_defaut() {
    let p = pack();
    let r = bloc("minecraft:oak_slab", "minecraft:demi_slab");
    assert_eq!(
        r.issue("minecraft:oak_slab|type=double,waterlogged=false", Some(&p)),
        devient("minecraft:demi_slab|waterlogged=false"),
        "même famille (`type` des deux côtés) : `waterlogged` passe, `double` non"
    );
    assert_eq!(
        r.issue("minecraft:oak_slab|type=top", Some(&p)),
        devient("minecraft:demi_slab|type=top")
    );
}

/// **Le départ FILTRE, l'arrivée IMPOSE** : `oak_stairs[half=top]` ne prend
/// que les escaliers du haut, `spruce_stairs[waterlogged=false]` les assèche.
#[test]
fn filtrer_au_depart_imposer_a_l_arrivee() {
    let p = pack();
    let r = bloc(
        "minecraft:oak_stairs|half=top",
        "minecraft:spruce_stairs|waterlogged=false",
    );
    assert_eq!(
        r.issue(
            "minecraft:oak_stairs|facing=east,half=bottom,shape=straight,waterlogged=true",
            Some(&p)
        ),
        Issue::Hors,
        "un escalier du BAS n'est pas visé"
    );
    assert_eq!(
        r.issue(
            "minecraft:oak_stairs|facing=east,half=top,shape=straight,waterlogged=true",
            Some(&p)
        ),
        devient("minecraft:spruce_stairs|facing=east,half=top,shape=straight,waterlogged=false")
    );
    // Assécher sans renommer : le même nom, une propriété imposée.
    let r = bloc(
        "minecraft:oak_stairs",
        "minecraft:oak_stairs|waterlogged=false",
    );
    assert_eq!(
        r.issue(
            "minecraft:oak_stairs|facing=east,waterlogged=true",
            Some(&p)
        ),
        devient("minecraft:oak_stairs|facing=east,waterlogged=false")
    );
    assert_eq!(
        r.issue(
            "minecraft:oak_stairs|facing=east,waterlogged=false",
            Some(&p)
        ),
        Issue::Hors,
        "déjà sec : rien ne change, rien ne s'écrit"
    );
}

/// **Sans pack, ou pour un arrivant que le pack ne connaît pas, tout passe** :
/// retirer une propriété serait deviner.
#[test]
fn sans_savoir_on_garde_tout() {
    let r = bloc("minecraft:oak_stairs", "monmod:escalier");
    let cle = "minecraft:oak_stairs|facing=north,half=top";
    let attendu = devient("monmod:escalier|facing=north,half=top");
    assert_eq!(r.issue(cle, None), attendu);
    assert_eq!(r.issue(cle, Some(&pack())), attendu, "arrivant inconnu");
}

/// **L'essence se LIT dans un exemple** : ce qui diffère, une fois retirés les
/// mots communs en tête et en queue.
#[test]
fn l_essence_se_lit_dans_un_exemple() {
    let e = |a: &str, b: &str| essence_depuis(a, b);
    let mots = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        e("minecraft:oak_planks", "minecraft:spruce_planks"),
        Ok(RegleDeNom::Essence {
            de: mots(&["oak"]),
            vers: mots(&["spruce"])
        })
    );
    assert_eq!(
        e("minecraft:dark_oak_log", "minecraft:birch_log"),
        Ok(RegleDeNom::Essence {
            de: mots(&["dark", "oak"]),
            vers: mots(&["birch"])
        })
    );
    assert_eq!(
        e(
            "minecraft:stripped_oak_log|axis=y",
            "minecraft:stripped_spruce_log"
        ),
        Ok(RegleDeNom::Essence {
            de: mots(&["oak"]),
            vers: mots(&["spruce"])
        }),
        "un mot commun en tête ET en queue ; les propriétés de l'exemple ne comptent pas"
    );
    // Ce qui ne dit pas une substitution est refusé, en le disant.
    for (a, b) in [
        ("minecraft:oak_planks", "minecraft:oak_planks"),
        ("minecraft:oak_log", "minecraft:stripped_oak_log"),
        ("minecraft:oak_planks", "minefield:spruce_planks"),
    ] {
        let err = e(a, b).expect_err(&format!("{a} → {b} doit être refusé"));
        assert!(!err.is_empty());
    }
}

/// **L'essence remplace des MOTS, garde l'espace de noms, et n'écrit que ce
/// que le pack connaît.**
#[test]
fn l_essence_renomme_par_mots_et_nomme_ce_qui_manque() {
    let p = pack();
    let r = essence_depuis("minecraft:oak_planks", "minecraft:spruce_planks").unwrap();
    assert_eq!(
        r.issue("minecraft:oak_stairs|facing=west,half=bottom", Some(&p)),
        devient("minecraft:spruce_stairs|facing=west,half=bottom")
    );
    assert_eq!(
        r.issue("minefield:oak_chair|facing=south", Some(&p)),
        devient("minefield:spruce_chair|facing=south"),
        "un minefield:* reste un minefield:*"
    );
    assert_eq!(
        r.issue("minecraft:dark_oak_planks", Some(&p)),
        Issue::SansEquivalent("minecraft:dark_spruce_planks".into()),
        "un nom calculé que le pack ne connaît pas deviendrait de l'AIR en jeu"
    );
    for hors in [
        "minecraft:stone",
        "minecraft:cloak",
        "minecraft:oaky_planks",
    ] {
        assert_eq!(
            r.issue(hors, Some(&p)),
            Issue::Hors,
            "{hors} : pas le MOT oak"
        );
    }
    // Une essence de PLUSIEURS mots se remplace d'un bloc : `dark_oak` →
    // `birch`, et le reste du nom suit sans un mot en trop.
    let r2 = essence_depuis("minecraft:dark_oak_planks", "minecraft:birch_planks").unwrap();
    assert_eq!(
        r2.issue("minecraft:dark_oak_stairs|facing=east", Some(&p)),
        devient("minecraft:birch_stairs|facing=east")
    );
    assert_eq!(r2.issue("minecraft:oak_stairs", Some(&p)), Issue::Hors);
    // Sans pack, l'essence ne sait pas ce qui existe : rien ne s'écrit.
    assert_eq!(
        r.issue("minecraft:oak_planks", None),
        Issue::SansEquivalent("minecraft:spruce_planks".into())
    );
}

// ── L'OPÉRATION, SUR UN VRAI MONDE ──────────────────────────────────────

fn monde() -> Staging<MemorySource, MemorySource> {
    let m = MemorySource::new();
    m.put_region(SURFACE, DOSSIER, ZERO, region(&Terrain::peuplee(3)));
    Staging::new(m, MemorySource::new())
}

fn boite(a: [i32; 3], b: [i32; 3]) -> BBox {
    BBox::new(
        BlockPos::new(a[0], a[1], a[2]),
        BlockPos::new(b[0], b[1], b[2]),
    )
}

/// Ce qui est sur le chantier : des escaliers dans plusieurs états, des
/// planches, du chêne noir, une chaise Minefield — et de la pierre, que rien
/// ne doit toucher.
const CHANTIER: [(u32, &str); 6] = [
    (
        3,
        "minecraft:oak_stairs|facing=north,half=bottom,shape=straight,waterlogged=false",
    ),
    (
        2,
        "minecraft:oak_stairs|facing=east,half=top,shape=outer_left,waterlogged=true",
    ),
    (2, "minecraft:oak_planks"),
    (1, "minecraft:dark_oak_planks"),
    (1, "minefield:oak_chair|facing=south"),
    (1, "minecraft:stone"),
];

/// La zone semée : trois chunks sur deux, deux sections de haut.
fn zone() -> BBox {
    boite([0, -48, 0], [47, -17, 31])
}

fn lancer(
    st: &Staging<MemorySource, MemorySource>,
    op: &str,
    p: &Params,
    sel: &BBox,
    interner: &mut Interner,
    opts: &Options,
) -> Result<CompteRendu, Erreur> {
    let t = construire(op, p, interner).unwrap_or_else(|e| panic!("{op} : {e}"));
    executer(&t, st, &SURFACE, DOSSIER, sel, interner, opts)
}

fn semer(st: &Staging<MemorySource, MemorySource>, interner: &mut Interner) {
    let mut p = Params::new();
    p.poser(
        "melange",
        Valeur::Melange(CHANTIER.iter().map(|(n, b)| (*n, b.to_string())).collect()),
    );
    lancer(st, "melanger", &p, &zone(), interner, &Options::default()).unwrap();
}

/// Les NOMS de chaque case d'une boîte, dans l'ordre YZX de `copier`.
fn noms(
    st: &Staging<MemorySource, MemorySource>,
    b: &BBox,
    interner: &mut Interner,
) -> Vec<String> {
    let p = copier(st, &SURFACE, DOSSIER, b, interner).unwrap();
    p.blocs
        .iter()
        .map(|&id| interner.resolve(id).unwrap_or("?").to_string())
        .collect()
}

fn params(de: &str, vers: &str) -> Params {
    let mut p = Params::new();
    p.poser("de", Valeur::texte(de));
    p.poser("vers", Valeur::texte(vers));
    p
}

/// **Le croisement.** Pour chaque case du témoin : dans la sélection (et la
/// forme), ce que la RÈGLE dit de son état d'avant ; hors d'elle, son état
/// d'avant. Rend le nombre de cases qui ont changé.
fn croiser(
    avant: &[String],
    apres: &[String],
    temoin: &BBox,
    vise: &dyn Fn(i32, i32, i32) -> bool,
    regle: &RegleDeNom,
    noms: Option<&dyn Noms>,
) -> u64 {
    let (sx, _, sz) = temoin.size();
    let mut changees = 0;
    for (i, (a, b)) in avant.iter().zip(apres).enumerate() {
        let (x, y, z) = (
            temoin.min.x + (i as u32 % sx) as i32,
            temoin.min.y + (i as u32 / (sx * sz)) as i32,
            temoin.min.z + ((i as u32 / sx) % sz) as i32,
        );
        let attendu = if vise(x, y, z) {
            match regle.issue(a, noms) {
                Issue::Devient(k) => k,
                _ => a.clone(),
            }
        } else {
            a.clone()
        };
        assert_eq!(b, &attendu, "case ({x}, {y}, {z}), avant « {a} »");
        if a != b {
            changees += 1;
        }
    }
    changees
}

/// **Chemin rapide contre chemin lent, sur une sélection ALIGNÉE** : chaque
/// section y est entièrement couverte, donc l'étage PALETTE seul — et le
/// résultat doit être, case par case, ce que la règle donne.
#[test]
fn l_etage_palette_rend_ce_que_la_regle_dit_case_par_case() {
    let st = monde();
    let mut interner = Interner::new();
    semer(&st, &mut interner);
    let sel = boite([0, -48, 0], [31, -33, 31]);
    let temoin = boite([0, -50, 0], [47, -15, 31]);
    let avant = noms(&st, &temoin, &mut interner);
    let p = pack();
    let opts = Options {
        compter: true,
        noms: Some(&p),
        ..Options::default()
    };
    let cr = lancer(
        &st,
        "essence",
        &params("minecraft:oak_planks", "minecraft:spruce_planks"),
        &sel,
        &mut interner,
        &opts,
    )
    .unwrap();
    let apres = noms(&st, &temoin, &mut interner);
    let regle = essence_depuis("minecraft:oak_planks", "minecraft:spruce_planks").unwrap();
    let n = croiser(
        &avant,
        &apres,
        &temoin,
        &|x, y, z| sel.contains(BlockPos::new(x, y, z)),
        &regle,
        Some(&p),
    );
    assert!(n > 1000, "le chantier doit avoir changé : {n} cases");
    assert_eq!(
        cr.rapport.blocs,
        Some(n),
        "le compte annoncé est le compte RÉEL"
    );
    let [_, section, palette, bloc, _] = cr.rapport.etages;
    assert_eq!((section, bloc), (0, 0), "{:?}", cr.rapport.etages);
    assert!(palette > 0, "l'étage palette doit avoir servi");
    // Le bilan, en noms.
    let b = cr.bilan.expect("un renommage rend son bilan");
    for (de, vers) in [
        ("minecraft:oak_stairs", "minecraft:spruce_stairs"),
        ("minecraft:oak_planks", "minecraft:spruce_planks"),
        ("minefield:oak_chair", "minefield:spruce_chair"),
    ] {
        assert!(
            b.renommes.contains(&(de.into(), vers.into())),
            "{de} → {vers} : {:?}",
            b.renommes
        );
    }
    assert_eq!(
        b.sans_equivalent.iter().collect::<Vec<_>>(),
        vec![&(
            "minecraft:dark_oak_planks".to_string(),
            "minecraft:dark_spruce_planks".to_string()
        )],
        "le chêne noir est NOMMÉ, pas renommé"
    );
}

/// **La même chose sur une sélection de BORDURE** — décalée, coupée en plein
/// milieu des sections : l'étage bloc s'en charge, et ce qui est hors de la
/// sélection, dans les mêmes sections, ne bouge pas.
#[test]
fn l_etage_bloc_rend_ce_que_la_regle_dit_et_rien_au_dela() {
    let st = monde();
    let mut interner = Interner::new();
    semer(&st, &mut interner);
    let sel = boite([3, -45, 5], [40, -20, 27]);
    let temoin = zone();
    let avant = noms(&st, &temoin, &mut interner);
    let p = pack();
    let opts = Options {
        compter: true,
        noms: Some(&p),
        ..Options::default()
    };
    let cr = lancer(
        &st,
        "remplacer-etat",
        &params("minecraft:oak_stairs", "minecraft:spruce_stairs"),
        &sel,
        &mut interner,
        &opts,
    )
    .unwrap();
    let apres = noms(&st, &temoin, &mut interner);
    let n = croiser(
        &avant,
        &apres,
        &temoin,
        &|x, y, z| sel.contains(BlockPos::new(x, y, z)),
        &bloc("minecraft:oak_stairs", "minecraft:spruce_stairs"),
        Some(&p),
    );
    assert!(n > 1000, "{n}");
    assert_eq!(cr.rapport.blocs, Some(n));
    assert!(cr.rapport.etages[3] > 0, "{:?}", cr.rapport.etages);
}

/// **Une FORME borne le renommage** : seules ses cases changent, même dans une
/// section que la sélection couvre entièrement — et l'opération ne paie que
/// la PORTÉE de la forme, pas la hauteur de la sélection.
#[test]
fn une_forme_ne_renomme_que_ses_cases() {
    let st = monde();
    let mut interner = Interner::new();
    semer(&st, &mut interner);
    let sel = boite([0, -64, 0], [31, -1, 31]);
    let cases: Ensemble = (0..32)
        .flat_map(|x| (0..32).map(move |z| BlockPos::new(x, -40, z)))
        .filter(|p| (p.x + p.z) % 3 == 0)
        .collect();
    let forme = Forme::cases(cases.clone());
    let avant = noms(&st, &sel, &mut interner);
    let p = pack();
    let opts = Options {
        forme,
        noms: Some(&p),
        ..Options::default()
    };
    let cr = lancer(
        &st,
        "essence",
        &params("minecraft:oak_planks", "minecraft:spruce_planks"),
        &sel,
        &mut interner,
        &opts,
    )
    .unwrap();
    // Quatre sections portent la forme (deux chunks sur deux, une tranche) ;
    // la sélection en compte seize. Ce qui a été VISITÉ se compte.
    assert_eq!(
        cr.rapport.etages.iter().sum::<usize>(),
        4,
        "{:?}",
        cr.rapport.etages
    );
    let apres = noms(&st, &sel, &mut interner);
    let regle = essence_depuis("minecraft:oak_planks", "minecraft:spruce_planks").unwrap();
    let n = croiser(
        &avant,
        &apres,
        &sel,
        &|x, y, z| cases.contient(BlockPos::new(x, y, z)),
        &regle,
        Some(&p),
    );
    assert!(n > 50, "{n}");
}

/// **Sans pack, l'essence REFUSE**, avant d'écrire quoi que ce soit : elle
/// calcule des noms, et un nom que le jeu ne connaît pas devient de l'air.
#[test]
fn sans_pack_l_essence_refuse_et_n_ecrit_rien() {
    let st = monde();
    let mut interner = Interner::new();
    semer(&st, &mut interner);
    let avant = noms(&st, &zone(), &mut interner);
    let r = lancer(
        &st,
        "essence",
        &params("minecraft:oak_planks", "minecraft:spruce_planks"),
        &zone(),
        &mut interner,
        &Options::default(),
    );
    match r {
        Err(Erreur::SansPack { .. }) => {}
        autre => panic!("refus attendu : {:?}", autre.map(|c| c.rapport.blocs)),
    }
    assert_eq!(noms(&st, &zone(), &mut interner), avant);
}

/// **Le coffre reste** : un renommage change le nom d'un bloc, pas ce qu'il
/// est. Le témoin est un `//replace` ordinaire sur la même case, qui écrase
/// le coffre — c'est la règle de la jonction, et elle a raison pour lui.
#[test]
fn un_renommage_garde_le_coffre_que_remplacer_ecrase() {
    let case = Terrain::case_coffre(0, 0, 0);
    let ici = boite(case, case);
    let mut entites = Vec::new();
    for op in ["remplacer-etat", "remplacer"] {
        let st = monde();
        let mut interner = Interner::new();
        let avant = copier(&st, &SURFACE, DOSSIER, &ici, &mut interner).unwrap();
        assert_eq!(avant.entites.len(), 1, "la fixture a son coffre ici");
        let nom = interner.resolve(avant.blocs[0]).unwrap().to_string();
        let vers = if nom == "minecraft:stone" {
            "minecraft:andesite"
        } else {
            "minecraft:stone"
        };
        let cr = lancer(
            &st,
            op,
            &params(&nom, vers),
            &ici,
            &mut interner,
            &Options::default(),
        )
        .unwrap();
        assert!(!cr.rapport.patches.is_empty(), "{op} doit écrire");
        let apres = copier(&st, &SURFACE, DOSSIER, &ici, &mut interner).unwrap();
        assert_eq!(interner.resolve(apres.blocs[0]), Some(vers), "{op}");
        entites.push(apres.entites.len());
    }
    assert_eq!(
        entites,
        vec![1, 0],
        "renommer GARDE le coffre ; remplacer l'écrase"
    );
}

/// **Un voisin dans la MÊME section n'écrit rien.** La palette de la section
/// porte l'escalier, la case sélectionnée non : l'arrivant entre dans la
/// palette avant la boucle, et doit en ressortir — sinon la section change
/// d'octets pour zéro bloc changé, et le journal garde un correctif vide.
#[test]
fn un_voisin_dans_la_meme_section_n_ecrit_rien() {
    let st = monde();
    let mut interner = Interner::new();
    let escalier = "minecraft:oak_stairs[facing=north]";
    let mut p = Params::new();
    p.poser("bloc", Valeur::texte(escalier));
    let ici = boite([4, -40, 4], [4, -40, 4]);
    lancer(&st, "poser", &p, &ici, &mut interner, &Options::default()).unwrap();
    let pack = pack();
    let opts = Options {
        noms: Some(&pack),
        ..Options::default()
    };
    let voisin = boite([5, -40, 4], [6, -39, 5]);
    let cr = lancer(
        &st,
        "remplacer-etat",
        &params("minecraft:oak_stairs", "minecraft:spruce_stairs"),
        &voisin,
        &mut interner,
        &opts,
    )
    .unwrap();
    assert!(
        cr.rapport.patches.is_empty(),
        "{} correctif(s) pour zéro bloc",
        cr.rapport.patches.len()
    );
    assert_eq!(
        noms(&st, &ici, &mut interner),
        ["minecraft:oak_stairs|facing=north"]
    );
}

/// **Une sélection qui ne contient rien de visé n'écrit rien** — et le bilan
/// le dit, au lieu de laisser croire à un bouton mort.
#[test]
fn rien_de_vise_rien_d_ecrit() {
    let st = monde();
    let mut interner = Interner::new();
    let p = pack();
    let opts = Options {
        noms: Some(&p),
        ..Options::default()
    };
    let cr = lancer(
        &st,
        "essence",
        &params("minecraft:oak_planks", "minecraft:spruce_planks"),
        &zone(),
        &mut interner,
        &opts,
    )
    .unwrap();
    assert!(cr.rapport.patches.is_empty());
    let b = cr.bilan.unwrap();
    assert!(b.renommes.is_empty() && b.sans_equivalent.is_empty());
}

/// **Rien ne change → refusé à la construction**, en disant quoi faire.
#[test]
fn renommer_un_bloc_en_lui_meme_est_refuse() {
    let mut interner = Interner::new();
    let e = construire(
        "remplacer-etat",
        &params("minecraft:oak_stairs", "minecraft:oak_stairs"),
        &mut interner,
    )
    .expect_err("rien ne change");
    assert!(e.to_string().contains("waterlogged"), "{e}");
    assert!(construire(
        "remplacer-etat",
        &params(
            "minecraft:oak_stairs",
            "minecraft:oak_stairs[waterlogged=false]"
        ),
        &mut interner,
    )
    .is_ok());
    assert!(construire(
        "essence",
        &params("minecraft:oak_log", "minecraft:stripped_oak_log"),
        &mut interner,
    )
    .is_err());
}

/// **Une forme PARTIELLE sur une section que la portée couvre entièrement
/// garde l'étage bloc.** Un damier qui remplit sa section de bout en bout :
/// sa boîte EST la section, donc la portée la couvre — et pourtant une case
/// sur deux est hors de la forme. L'étage palette réécrirait les deux.
#[test]
fn un_damier_qui_couvre_sa_section_ne_renomme_que_ses_cases() {
    let st = monde();
    let mut interner = Interner::new();
    semer(&st, &mut interner);
    let section = boite([16, -48, 0], [31, -33, 15]);
    let damier: Ensemble = (16..32)
        .flat_map(|x| (-48..-32).flat_map(move |y| (0..16).map(move |z| BlockPos::new(x, y, z))))
        .filter(|p| (p.x + p.y + p.z).rem_euclid(2) == 0)
        .collect();
    let avant = noms(&st, &section, &mut interner);
    let p = pack();
    let opts = Options {
        forme: Forme::cases(damier.clone()),
        compter: true,
        noms: Some(&p),
        ..Options::default()
    };
    let cr = lancer(
        &st,
        "essence",
        &params("minecraft:oak_planks", "minecraft:spruce_planks"),
        &zone(),
        &mut interner,
        &opts,
    )
    .unwrap();
    let apres = noms(&st, &section, &mut interner);
    let regle = essence_depuis("minecraft:oak_planks", "minecraft:spruce_planks").unwrap();
    let n = croiser(
        &avant,
        &apres,
        &section,
        &|x, y, z| damier.contient(BlockPos::new(x, y, z)),
        &regle,
        Some(&p),
    );
    assert!(n > 500, "{n}");
    assert_eq!(cr.rapport.blocs, Some(n));
    assert_eq!(
        cr.rapport.etages,
        [0, 0, 0, 1, 0],
        "une section, à l'étage bloc"
    );
}

/// **Rien rendu, section INTACTE** — le contrat qu'une opération doit à la
/// jonction, vérifié sur la section elle-même : l'arrivant entre dans la
/// palette avant la boucle, et doit en ressortir quand aucune case ne l'a
/// pris. La jonction ne réencode pas une section qui rend `Rien`, donc rien
/// d'autre ne le verrait — jusqu'au jour où elle le ferait.
#[test]
fn rien_rendu_section_intacte() {
    use tf_anvil::{bits_for, Packing, Section, VOL};
    use tf_ops::plan::{Etage, Operation};
    use tf_ops::Renommer;
    use tf_world::coords::SectionPos;

    let mut interner = Interner::new();
    let air = interner.intern("minecraft:air");
    let chene = interner.intern("minecraft:oak_stairs|facing=north");
    let mut idx = vec![0u16; VOL];
    idx[0] = 1; // un escalier en (0, 0, 0), de l'air partout ailleurs
    let mut s = Section {
        y: 0,
        palette: vec![air, chene],
        bits: bits_for(2),
        data: Box::new([]),
        packing: Packing::NoStraddle,
    };
    s.repack(&idx);
    let avant = (s.palette.clone(), s.bits, s.data.clone());

    let pack = pack();
    let op = Renommer::nouveau(
        bloc("minecraft:oak_stairs", "minecraft:spruce_stairs"),
        Some(&pack),
    );
    let voisin = boite([1, 0, 0], [3, 2, 1]);
    let r = op.appliquer_nommee(
        &mut s,
        &voisin,
        SectionPos { x: 0, y: 0, z: 0 },
        &mut interner,
    );
    assert_eq!(r.etage, Etage::Rien);
    assert_eq!((s.palette.clone(), s.bits, s.data.clone()), avant);

    // Et sur la case de l'escalier, il change — par la même section.
    let ici = boite([0, 0, 0], [0, 0, 0]);
    let r = op.appliquer_nommee(&mut s, &ici, SectionPos { x: 0, y: 0, z: 0 }, &mut interner);
    assert_eq!((r.etage, r.blocs), (Etage::Bloc, Some(1)));
    assert_eq!(
        interner.resolve(s.palette[s.unpack()[0] as usize]),
        Some("minecraft:spruce_stairs|facing=north")
    );
}
