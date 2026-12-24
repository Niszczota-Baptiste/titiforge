//! **Extruder : la face, ses fronts, ses colonnes — puis sur un monde.**
//!
//! Les trois morceaux purs se testent sur des mondes écrits en une ligne de
//! prédicat ; l'opération, sur une copie de travail, case par case, avec ce
//! qu'elle ne doit PAS toucher autant que ce qu'elle écrit.

use std::collections::BTreeSet;

use tf_anvil::{Interner, StateId};
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{construire, Params, Valeur};
use tf_ops::executer::{executer, Options};
use tf_ops::extrusion::{boite_lue, colonnes, face, fronts, voisine, COUCHES_MAX};
use tf_ops::{Ensemble, Forme};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::niveau::MondeVide;
use tf_world::selection::Direction;
use tf_world::source::{Dimension, Folder, MemorySource, Panne};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn en_liste(e: &Ensemble) -> BTreeSet<BlockPos> {
    e.cases().collect()
}

// ── la face ─────────────────────────────────────────────────────────────────

/// Un mur de 5 × 4 en x = 0, et un retour perpendiculaire qui part de son
/// bord vers l'est : la face du mur ne grimpe pas sur le retour, qui est dans
/// un AUTRE plan — même s'il le touche par une arête.
#[test]
fn la_face_reste_dans_son_plan() {
    let mut plein: BTreeSet<BlockPos> = BTreeSet::new();
    for y in 0..4 {
        for z in 0..5 {
            plein.insert(p(0, y, z));
        }
        // Le retour, à l'est du bord z = 4.
        for x in 1..4 {
            plein.insert(p(x, y, 4));
        }
    }
    let accepte = |c: BlockPos| plein.contains(&c);
    let expose = |c: BlockPos| !plein.contains(&c);
    // Vu de l'OUEST : tout le mur, et rien du retour.
    let f = face(p(0, 1, 1), Direction::MoinsX, &accepte, &expose, 1000);
    let attendu: BTreeSet<_> = (0..4)
        .flat_map(|y| (0..5).map(move |z| p(0, y, z)))
        .collect();
    assert_eq!(en_liste(&f.cases), attendu);
    assert!(!f.tronquee);
    // Vu de l'EST : la case (0, y, 4) est cachée par le retour qui s'y
    // accole — elle n'est pas dans la face.
    let f = face(p(0, 1, 1), Direction::PlusX, &accepte, &expose, 1000);
    let attendu: BTreeSet<_> = (0..4)
        .flat_map(|y| (0..4).map(move |z| p(0, y, z)))
        .collect();
    assert_eq!(en_liste(&f.cases), attendu);
    // Le retour, vu du nord, est sa propre face : trois de large, pas un
    // bloc du mur.
    let f = face(p(2, 1, 4), Direction::MoinsZ, &accepte, &expose, 1000);
    let attendu: BTreeSet<_> = (0..4)
        .flat_map(|y| (1..4).map(move |x| p(x, y, 4)))
        .collect();
    assert_eq!(en_liste(&f.cases), attendu);
}

/// Deux dalles qui ne se touchent que par un COIN sont deux faces : on relie
/// par les côtés.
#[test]
fn une_face_ne_passe_pas_par_les_coins() {
    let plein: BTreeSet<BlockPos> = [p(0, 0, 0), p(1, 0, 1)].into_iter().collect();
    let accepte = |c: BlockPos| plein.contains(&c);
    let expose = |c: BlockPos| !plein.contains(&c);
    let f = face(p(0, 0, 0), Direction::PlusY, &accepte, &expose, 100);
    assert_eq!(en_liste(&f.cases), [p(0, 0, 0)].into_iter().collect());
}

/// Ce que `accepte` refuse arrête la face — c'est par là que passe le
/// critère « même bloc » de la coque : un cadre de chêne autour d'un mur de
/// pierre arrête la face de pierre.
#[test]
fn le_critere_borne_la_face() {
    // Un sol de 6 × 6 en y = 0, dont la couronne est d'un autre bloc.
    let interieur = |c: BlockPos| c.y == 0 && (1..5).contains(&c.x) && (1..5).contains(&c.z);
    let sol = |c: BlockPos| c.y == 0 && (0..6).contains(&c.x) && (0..6).contains(&c.z);
    let f = face(p(2, 0, 2), Direction::PlusY, &interieur, &|c| !sol(c), 1000);
    assert_eq!(f.cases.len(), 16);
    assert!(f.cases.cases().all(interieur));
    // Le départ refusé : rien du tout, pas l'air autour.
    let f = face(p(0, 0, 0), Direction::PlusY, &interieur, &|c| !sol(c), 1000);
    assert!(f.cases.is_empty());
    // Un départ CACHÉ ne sélectionne rien non plus.
    let f = face(p(2, 0, 2), Direction::PlusY, &interieur, &|_| false, 1000);
    assert!(f.cases.is_empty());
}

/// **La limite coupe, et le dit** ; une face qui tient pile dans la limite
/// n'est pas « tronquée ».
#[test]
fn la_limite_tronque_et_le_dit() {
    let sol = |c: BlockPos| c.y == 0 && (0..10).contains(&c.x) && (0..10).contains(&c.z);
    let expose = |c: BlockPos| !sol(c);
    let f = face(p(5, 0, 5), Direction::PlusY, &sol, &expose, 30);
    assert_eq!(f.cases.len(), 30);
    assert!(f.tronquee);
    let f = face(p(5, 0, 5), Direction::PlusY, &sol, &expose, 100);
    assert_eq!(f.cases.len(), 100);
    assert!(
        !f.tronquee,
        "cent cases dans une limite de cent : rien n'a coupé"
    );
    let f = face(p(5, 0, 5), Direction::PlusY, &sol, &expose, 0);
    assert!(f.cases.is_empty());
}

/// Au bord du monde entier, la voisine n'existe pas : ni débordement, ni
/// case prise à l'autre bout.
#[test]
fn le_bord_des_entiers_n_est_pas_une_voisine() {
    assert_eq!(voisine(p(i32::MAX, 0, 0), [1, 0, 0], 1), None);
    assert_eq!(voisine(p(0, i32::MIN, 0), [0, -1, 0], 3), None);
    assert_eq!(voisine(p(3, 4, 5), [0, 0, -1], 2), Some(p(3, 4, 3)));
    let tout = |_: BlockPos| true;
    let f = face(p(i32::MAX, 0, 0), Direction::PlusX, &tout, &tout, 10);
    assert!(f.cases.is_empty(), "sa face regarde hors du monde");
}

// ── les fronts ──────────────────────────────────────────────────────────────

#[test]
fn le_front_d_une_boite_est_sa_tranche() {
    let sel = BBox::new(p(0, 0, 0), p(3, 2, 4));
    let haut: BTreeSet<_> = fronts(&Forme::Boite, &sel, Direction::PlusY)
        .into_iter()
        .collect();
    let attendu: BTreeSet<_> = (0..=4)
        .flat_map(|z| (0..=3).map(move |x| p(x, 2, z)))
        .collect();
    assert_eq!(haut, attendu);
    let ouest: BTreeSet<_> = fronts(&Forme::Boite, &sel, Direction::MoinsX)
        .into_iter()
        .collect();
    assert!(ouest.iter().all(|c| c.x == 0));
    assert_eq!(ouest.len(), 3 * 5);
    // Le chemin général d'un volume — un pavé — rend la même tranche que le
    // chemin direct de la boîte.
    let pave: BTreeSet<_> = fronts(&Forme::pave(sel), &sel, Direction::PlusY)
        .into_iter()
        .collect();
    assert_eq!(pave, attendu);
}

/// Un U vu d'en haut : le haut de ses DEUX bras est du front, le creux non.
#[test]
fn le_front_d_un_u_est_le_haut_de_ses_deux_bras() {
    let mut e = Ensemble::new();
    for x in 0..5 {
        e.inserer(p(x, 0, 0));
    }
    for y in 1..3 {
        e.inserer(p(0, y, 0));
        e.inserer(p(4, y, 0));
    }
    let sel = e.bornes().unwrap();
    let f: BTreeSet<_> = fronts(&Forme::cases(e), &sel, Direction::PlusY)
        .into_iter()
        .collect();
    let attendu: BTreeSet<_> = [p(0, 2, 0), p(4, 2, 0), p(1, 0, 0), p(2, 0, 0), p(3, 0, 0)]
        .into_iter()
        .collect();
    assert_eq!(f, attendu);
}

#[test]
fn la_boite_lue_suit_le_sens_du_geste() {
    let fr = [p(0, 5, 0), p(3, 5, 2)];
    assert_eq!(
        boite_lue(&fr, Direction::PlusY, 4),
        Some(BBox::new(p(0, 5, 0), p(3, 9, 2)))
    );
    // Reculer de trois lit la face et les DEUX couches derrière elle.
    assert_eq!(
        boite_lue(&fr, Direction::PlusY, -3),
        Some(BBox::new(p(0, 3, 0), p(3, 5, 2)))
    );
    assert_eq!(
        boite_lue(&fr, Direction::MoinsY, 2),
        Some(BBox::new(p(0, 3, 0), p(3, 5, 2)))
    );
    assert_eq!(boite_lue(&fr, Direction::PlusY, 0), None);
    assert_eq!(boite_lue(&[], Direction::PlusY, 3), None);
}

// ── les colonnes ────────────────────────────────────────────────────────────

const AIR: StateId = 0;
const PIERRE: StateId = 1;
const BRIQUE: StateId = 2;
const TORCHE: StateId = 3;

/// Une rangée de deux cases de face — pierre et brique — avec une torche à
/// deux pas devant la brique : la pierre avance de trois, la brique d'UN, et
/// rien ne flotte derrière la torche.
#[test]
fn une_colonne_avance_dans_l_air_et_s_arrete_a_l_obstacle() {
    let etat = |c: BlockPos| match (c.x, c.y, c.z) {
        (0, 0, 0) => PIERRE,
        (0, 0, 1) => BRIQUE,
        (2, 0, 1) => TORCHE,
        _ => AIR,
    };
    let fr = [p(0, 0, 0), p(0, 0, 1)];
    let e = colonnes(&fr, Direction::PlusX, 3, &etat, &|s| s == AIR, &|c| {
        fr.contains(&c)
    });
    let poses: BTreeSet<_> = e.poses.iter().copied().collect();
    let attendu: BTreeSet<_> = [
        (p(1, 0, 0), PIERRE),
        (p(2, 0, 0), PIERRE),
        (p(3, 0, 0), PIERRE),
        (p(1, 0, 1), BRIQUE),
    ]
    .into_iter()
    .collect();
    assert_eq!(poses, attendu);
    assert!(e.retraits.is_empty());
    // Une passe par état, dans un ordre fixe.
    let par = e.par_etat();
    assert_eq!(
        par.keys().copied().collect::<Vec<_>>(),
        vec![PIERRE, BRIQUE]
    );
    assert_eq!(par[&PIERRE].len(), 3);
}

/// Un front d'air n'a rien à prolonger, et la forme elle-même arrête une
/// colonne comme ce qui est bâti.
#[test]
fn ni_l_air_ni_la_forme_ne_s_extrudent() {
    let etat = |c: BlockPos| if c.y == 0 { PIERRE } else { AIR };
    let e = colonnes(
        &[p(0, 5, 0)],
        Direction::PlusY,
        3,
        &etat,
        &|s| s == AIR,
        &|_| false,
    );
    assert!(e.est_vide(), "un front d'air n'avance pas");
    // Le bras bas d'un U : sa colonne bute sur le bras haut, qui est DANS la
    // forme, même si c'est de l'air que l'on y lit.
    let dedans = |c: BlockPos| c == p(0, 0, 0) || c == p(0, 3, 0);
    let e = colonnes(
        &[p(0, 0, 0)],
        Direction::PlusY,
        9,
        &etat,
        &|s| s == AIR,
        &dedans,
    );
    let ys: Vec<i32> = e.poses.iter().map(|(c, _)| c.y).collect();
    assert_eq!(ys, vec![1, 2]);
}

/// Reculer vide depuis la face, jusqu'à la première case d'air : un mur
/// d'une épaisseur reculé de trois est PERCÉ, pas creusé jusqu'à la pièce
/// d'en face.
#[test]
fn une_colonne_recule_jusqu_au_vide() {
    // En x = 0 le mur, en x = −1 l'air de la pièce, en x = −2 un meuble.
    let etat = |c: BlockPos| match c.x {
        0 => PIERRE,
        -2 => BRIQUE,
        _ => AIR,
    };
    let e = colonnes(
        &[p(0, 0, 0), p(0, 1, 0)],
        Direction::PlusX,
        -3,
        &etat,
        &|s| s == AIR,
        &|_| false,
    );
    assert!(e.poses.is_empty());
    assert_eq!(
        en_liste(&e.retraits),
        [p(0, 0, 0), p(0, 1, 0)].into_iter().collect()
    );
    // Deux fronts d'une même colonne ne désignent pas deux fois une case.
    let plein = |_: BlockPos| PIERRE;
    let e = colonnes(
        &[p(0, 0, 0), p(0, 2, 0)],
        Direction::PlusY,
        -4,
        &plein,
        &|s| s == AIR,
        &|_| false,
    );
    assert_eq!(e.retraits.len(), 6, "y = −3 … 2, une fois chacune");
}

#[test]
fn les_couches_sont_bornees() {
    let etat = |c: BlockPos| if c == p(0, 0, 0) { PIERRE } else { AIR };
    let e = colonnes(
        &[p(0, 0, 0)],
        Direction::PlusY,
        i32::MAX,
        &etat,
        &|s| s == AIR,
        &|_| false,
    );
    assert_eq!(e.poses.len(), COUCHES_MAX as usize);
}

// ── sur un monde ────────────────────────────────────────────────────────────

fn monde() -> Staging<MemorySource, MemorySource> {
    let t = Terrain::petite();
    let m = MemorySource::new();
    m.put_region(SURFACE, DOSSIER, RegionPos { x: 0, z: 0 }, region(&t));
    Staging::new(m, MemorySource::new())
}

fn poser(st: &Staging<MemorySource, MemorySource>, i: &mut Interner, bloc: &str, b: BBox) {
    let mut prm = Params::new();
    prm.poser("bloc", Valeur::texte(bloc));
    let t = construire("poser", &prm, i).unwrap();
    executer(&t, st, &SURFACE, DOSSIER, &b, i, &Options::default()).unwrap();
}

fn nom(st: &Staging<MemorySource, MemorySource>, i: &mut Interner, c: BlockPos) -> String {
    let pr = tf_ops::edition::copier(st, &SURFACE, DOSSIER, &BBox::new(c, c), i).unwrap();
    let id = pr.get(0, 0, 0).unwrap();
    i.resolve(id).unwrap().to_string()
}

fn extruder(direction: Direction, couches: i64, i: &mut Interner) -> tf_ops::Travail {
    let mut prm = Params::new();
    prm.poser("direction", Valeur::Direction(direction));
    prm.poser("couches", Valeur::Entier(couches));
    construire("extruder", &prm, i).unwrap()
}

/// Une poche d'air, un mur d'or d'une épaisseur et un diamant posé à deux
/// pas devant lui. Avancer de trois pose l'or devant le mur, sauf derrière
/// le diamant ; reculer de deux depuis le nouveau front ramène le mur à son
/// épaisseur d'avant ; et rien d'autre de la poche ne bouge.
#[test]
fn extruder_un_mur_puis_le_faire_reculer() {
    let st = monde();
    let mut i = Interner::new();
    let poche = BBox::new(p(2, -46, 2), p(20, -36, 20));
    poser(&st, &mut i, "minecraft:air", poche);
    let mur = BBox::new(p(5, -44, 5), p(5, -40, 12));
    poser(&st, &mut i, "minecraft:gold_block", mur);
    let obstacle = p(7, -42, 8);
    poser(
        &st,
        &mut i,
        "minecraft:diamond_block",
        BBox::new(obstacle, obstacle),
    );
    let avant = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &poche, &mut i).unwrap();

    let la_face = Ensemble::depuis_boite(&mur);
    let opts = Options {
        forme: Forme::cases(la_face),
        compter: true,
        ..Options::default()
    };
    let t = extruder(Direction::PlusX, 3, &mut i);
    let cr = executer(&t, &st, &SURFACE, DOSSIER, &mur, &mut i, &opts).unwrap();
    let apres = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &poche, &mut i).unwrap();
    let or = i.get("minecraft:gold_block").unwrap();
    let mut ecrites = 0u64;
    let (sx, sy, sz) = poche.size();
    for ly in 0..sy {
        for lz in 0..sz {
            for lx in 0..sx {
                let c = p(
                    poche.min.x + lx as i32,
                    poche.min.y + ly as i32,
                    poche.min.z + lz as i32,
                );
                let dans_l_axe = (-44..=-40).contains(&c.y) && (5..=12).contains(&c.z);
                let devant = dans_l_axe && (6..=8).contains(&c.x);
                let derriere_le_diamant = c.y == obstacle.y && c.z == obstacle.z && c.x >= 7;
                let (a, b) = (
                    avant.get(lx, ly, lz).unwrap(),
                    apres.get(lx, ly, lz).unwrap(),
                );
                if devant && !derriere_le_diamant {
                    assert_eq!(b, or, "{c:?} devait avancer en or");
                    ecrites += 1;
                } else {
                    assert_eq!(b, a, "{c:?} n'était pas à toucher");
                }
            }
        }
    }
    assert_eq!(
        ecrites,
        5 * 8 * 3 - 2,
        "toute la face, moins ce que cache le diamant"
    );
    assert_eq!(
        cr.rapport.blocs,
        Some(ecrites),
        "le compte annoncé est le réel"
    );
    assert_eq!(
        nom(&st, &mut i, p(8, -42, 8)),
        "minecraft:air",
        "rien ne flotte"
    );

    // Reculer de deux depuis le NOUVEAU front, x = 8.
    let front = BBox::new(p(8, -44, 5), p(8, -40, 12));
    let opts = Options {
        forme: Forme::cases(Ensemble::depuis_boite(&front)),
        ..Options::default()
    };
    let t = extruder(Direction::PlusX, -2, &mut i);
    executer(&t, &st, &SURFACE, DOSSIER, &front, &mut i, &opts).unwrap();
    for y in -44..=-40 {
        for z in 5..=12 {
            let ici = (y, z) == (obstacle.y, obstacle.z);
            assert_eq!(nom(&st, &mut i, p(6, y, z)), "minecraft:gold_block");
            assert_eq!(nom(&st, &mut i, p(8, y, z)), "minecraft:air");
            // La colonne du diamant avait un front d'AIR : elle ne recule
            // pas, et le diamant reste.
            let x7 = nom(&st, &mut i, p(7, y, z));
            if ici {
                assert_eq!(x7, "minecraft:diamond_block");
            } else {
                assert_eq!(x7, "minecraft:air", "({y}, {z})");
            }
        }
    }
}

/// La forme BOÎTE extrude la tranche de la sélection qui regarde par là — la
/// même chose que la face donnée en cases.
#[test]
fn la_boite_et_ses_cases_extrudent_pareil() {
    let mur = BBox::new(p(5, -44, 5), p(6, -40, 12));
    let mut resultats = Vec::new();
    for forme in [
        Forme::Boite,
        Forme::cases(Ensemble::depuis_boite(&BBox::new(
            p(6, -44, 5),
            p(6, -40, 12),
        ))),
    ] {
        let st = monde();
        let mut i = Interner::new();
        poser(
            &st,
            &mut i,
            "minecraft:air",
            BBox::new(p(2, -46, 2), p(20, -36, 20)),
        );
        poser(&st, &mut i, "minecraft:gold_block", mur);
        poser(
            &st,
            &mut i,
            "minecraft:oak_planks",
            BBox::new(p(6, -42, 5), p(6, -42, 12)),
        );
        let t = extruder(Direction::PlusX, 2, &mut i);
        let opts = Options {
            forme,
            ..Options::default()
        };
        executer(&t, &st, &SURFACE, DOSSIER, &mur, &mut i, &opts).unwrap();
        let lu: Vec<String> = (-44..=-40)
            .flat_map(|y| (7..=9).map(move |x| (x, y)))
            .map(|(x, y)| nom(&st, &mut i, p(x, y, 8)))
            .collect();
        resultats.push(lu);
    }
    assert_eq!(resultats[0], resultats[1]);
    // Et chaque colonne a prolongé SON état : la rangée de planches avance en
    // planches au milieu de l'or.
    let r = &resultats[0];
    assert_eq!(r[2 * 3], "minecraft:oak_planks", "y = −42, x = 7");
    assert_eq!(r[2 * 3 + 1], "minecraft:oak_planks", "y = −42, x = 8");
    assert_eq!(r[0], "minecraft:gold_block");
    assert_eq!(r[2], "minecraft:air", "deux couches, pas trois");
}

/// **Une panne à la SECONDE passe ne laisse rien** : la passe de l'or est
/// défaite quand celle des planches refuse d'écrire.
///
/// Sur un monde VIDE, à cheval sur deux régions : l'or est arrêté par des
/// diamants avant la frontière, donc sa passe n'écrit que la région 0 ; les
/// planches la franchissent, et la région 1 refuse. Une panne par BUDGET ne
/// prouverait rien — elle refuserait aussi l'écriture qui défait.
#[test]
fn une_seconde_passe_qui_echoue_defait_la_premiere() {
    let st =
        Staging::new(MemorySource::new(), MemorySource::new()).avec_monde_vide(Some(MondeVide {
            data_version: 2975,
            biome: "minecraft:the_void".into(),
        }));
    let mut i = Interner::new();
    let mur = BBox::new(p(509, 64, 0), p(509, 66, 3));
    poser(&st, &mut i, "minecraft:gold_block", mur);
    poser(
        &st,
        &mut i,
        "minecraft:oak_planks",
        BBox::new(p(509, 65, 0), p(509, 65, 3)),
    );
    for y in [64, 66] {
        poser(
            &st,
            &mut i,
            "minecraft:diamond_block",
            BBox::new(p(511, y, 0), p(511, y, 3)),
        );
    }
    let (or, planches) = (
        i.get("minecraft:gold_block").unwrap(),
        i.get("minecraft:oak_planks").unwrap(),
    );
    assert!(
        or < planches,
        "la passe de l'or doit précéder celle des planches, sinon rien n'est à défaire"
    );
    let boite = BBox::new(p(505, 62, -1), p(516, 68, 4));
    let avant = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &boite, &mut i).unwrap();
    st.overlay().tomber_en_panne(Panne {
        region: Some(RegionPos { x: 1, z: 0 }),
        ..Default::default()
    });
    let t = extruder(Direction::PlusX, 4, &mut i);
    let opts = Options {
        forme: Forme::cases(Ensemble::depuis_boite(&mur)),
        ..Options::default()
    };
    let r = executer(&t, &st, &SURFACE, DOSSIER, &mur, &mut i, &opts);
    st.overlay().tomber_en_panne(Panne::default());
    assert!(
        r.is_err(),
        "la passe des planches devait échouer sur la région 1"
    );
    let apres = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &boite, &mut i).unwrap();
    assert!(apres.blocs == avant.blocs, "la passe de l'or est défaite");
    assert_eq!(nom(&st, &mut i, p(510, 64, 1)), "minecraft:air");

    // Sans panne, la même extrusion écrit bien les deux passes : le test
    // ci-dessus défaisait donc quelque chose.
    let cr = executer(&t, &st, &SURFACE, DOSSIER, &mur, &mut i, &opts).unwrap();
    assert!(!cr.rapport.patches.is_empty());
    assert_eq!(nom(&st, &mut i, p(510, 64, 1)), "minecraft:gold_block");
    assert_eq!(nom(&st, &mut i, p(511, 64, 1)), "minecraft:diamond_block");
    assert_eq!(nom(&st, &mut i, p(513, 65, 2)), "minecraft:oak_planks");
    assert_eq!(
        nom(&st, &mut i, p(514, 65, 2)),
        "minecraft:air",
        "quatre couches"
    );
}

/// Zéro couche n'écrit rien et ne lit rien.
#[test]
fn zero_couche_ne_fait_rien() {
    let st = monde();
    let mut i = Interner::new();
    let t = extruder(Direction::PlusY, 0, &mut i);
    let sel = BBox::new(p(0, -48, 0), p(31, -33, 31));
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel,
        &mut i,
        &Options::default(),
    )
    .unwrap();
    assert!(cr.rapport.patches.is_empty());
    assert_eq!(cr.cases_materialisees, 0);
}
