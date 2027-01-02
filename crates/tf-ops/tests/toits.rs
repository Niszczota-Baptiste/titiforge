//! **Les toits : une emprise, une forme, et des escaliers posés comme le jeu
//! les poserait.**
//!
//! Ce qu'une capture ne dirait pas : qu'un arêtier porte des marches
//! EXTÉRIEURES tournées vers le haut du toit, qu'une noue porte des marches
//! INTÉRIEURES, qu'une arête impaire prend le faîtage — et surtout que le
//! toit est STABLE : chaque marche porte déjà la forme que le jeu lui
//! recalculerait au premier voisin qui change. Ce dernier point se vérifie
//! contre une transcription INDÉPENDANTE de `StairBlock.getStairsShape`,
//! écrite ici depuis le code du jeu et non depuis `toit.rs` : relire le code
//! sous test ne prouverait que sa cohérence avec lui-même.
//!
//! Les états attendus sont écrits À LA MAIN.

use std::collections::{BTreeMap, HashMap};

use tf_anvil::Interner;
use tf_ops::edition::{copier, rejouer, Sens};
use tf_ops::elements::{
    bornes, contient, faire, rendre, tracer, Categorie, Choix, Document, Element, ErreurElement,
    Gabarit, GabaritToit, Implantation, Rendu, TypeElement,
};
use tf_ops::toit::{FormeToit, Orientation, Toit, COLONNES_MAX};
use tf_ops::trace::Refus;
use tf_world::coords::{BBox, BlockPos, Height};
use tf_world::journal::Journal;
use tf_world::niveau::MondeVide;
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const MONDE: Height = Height::MODERNE;
const ESCALIER: &str = "minecraft:spruce_stairs";
const DALLE: &str = "minecraft:spruce_slab";
const PLANCHES: &str = "minecraft:spruce_planks";
const BASE: i32 = 70;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn rect(x0: i32, z0: i32, x1: i32, z1: i32) -> Vec<[i32; 2]> {
    vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
}

fn gabarit(forme: FormeToit, debord: u32, pignons: bool) -> GabaritToit {
    GabaritToit {
        forme,
        couverture: ESCALIER.into(),
        faitage: DALLE.into(),
        pignons: pignons.then(|| PLANCHES.into()),
        debord,
        formes: None,
    }
}

fn type_toit(g: GabaritToit) -> TypeElement {
    TypeElement {
        id: 1,
        nom: "toit".into(),
        gabarit: Gabarit::Toit(g),
    }
}

fn element(points: Vec<[i32; 2]>, base: i32, orientation: Orientation, monde: Height) -> Element {
    Element {
        id: 2,
        type_id: 1,
        dim: SURFACE,
        monde,
        implantation: Implantation::Toit {
            points,
            base,
            orientation,
        },
    }
}

/// Le rendu d'un toit à la base habituelle, dans un monde moderne.
fn toit(
    forme: FormeToit,
    points: Vec<[i32; 2]>,
    orientation: Orientation,
    debord: u32,
    pignons: bool,
) -> Rendu {
    let t = type_toit(gabarit(forme, debord, pignons));
    rendre(&t, &element(points, BASE, orientation, MONDE)).unwrap()
}

/// L'état d'un escalier tel que le jeu l'écrit.
fn marche(facing: &str, shape: &str) -> String {
    format!("{ESCALIER}|facing={facing},half=bottom,shape={shape},waterlogged=false")
}

/// Le nom et les propriétés d'une clé de bloc.
fn proprietes(cle: &str) -> (String, BTreeMap<String, String>) {
    let (nom, props) = cle.split_once('|').unwrap_or((cle, ""));
    let m = props
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    (nom.to_string(), m)
}

// ── la règle du jeu, transcrite À PART ─────────────────────────────────────
//
// `StairBlock.getStairsShape` (1.18) :
//
//   Direction direction = state.getValue(FACING);
//   BlockState front = level.getBlockState(pos.relative(direction));
//   if (isStairs(front) && state.getValue(HALF) == front.getValue(HALF)) {
//     Direction d1 = front.getValue(FACING);
//     if (d1.getAxis() != direction.getAxis() && canTakeShape(state, level, pos, d1.getOpposite()))
//       return d1 == direction.getCounterClockWise() ? OUTER_LEFT : OUTER_RIGHT;
//   }
//   BlockState back = level.getBlockState(pos.relative(direction.getOpposite()));
//   if (isStairs(back) && state.getValue(HALF) == back.getValue(HALF)) {
//     Direction d2 = back.getValue(FACING);
//     if (d2.getAxis() != direction.getAxis() && canTakeShape(state, level, pos, d2))
//       return d2 == direction.getCounterClockWise() ? INNER_LEFT : INNER_RIGHT;
//   }
//   return STRAIGHT;
//
//   canTakeShape(state, level, pos, face) : le voisin en `face` n'est pas un
//   escalier, ou son FACING diffère, ou son HALF diffère.

fn decalage(d: &str) -> (i32, i32) {
    match d {
        "north" => (0, -1),
        "south" => (0, 1),
        "east" => (1, 0),
        "west" => (-1, 0),
        _ => panic!("direction inconnue : {d}"),
    }
}

fn oppose(d: &str) -> &'static str {
    match d {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        _ => "east",
    }
}

fn antihoraire(d: &str) -> &'static str {
    match d {
        "north" => "west",
        "west" => "south",
        "south" => "east",
        _ => "north",
    }
}

fn axe(d: &str) -> char {
    if d == "north" || d == "south" {
        'z'
    } else {
        'x'
    }
}

/// Les escaliers d'un rendu : leur case, leur `facing` et leur `half`.
fn escaliers(r: &Rendu) -> HashMap<BlockPos, (String, String, String)> {
    let mut m = HashMap::new();
    for (cle, e) in &r.couches {
        let (nom, props) = proprietes(cle);
        if nom != ESCALIER {
            continue;
        }
        for c in e.cases() {
            m.insert(
                c,
                (
                    props["facing"].clone(),
                    props["half"].clone(),
                    props["shape"].clone(),
                ),
            );
        }
    }
    m
}

fn forme_du_jeu(esc: &HashMap<BlockPos, (String, String, String)>, c: BlockPos) -> &'static str {
    let (f, half, _) = &esc[&c];
    let voisin = |d: &str| {
        let (dx, dz) = decalage(d);
        esc.get(&p(c.x + dx, c.y, c.z + dz))
    };
    let peut = |face: &str| match voisin(face) {
        Some((g, h, _)) => !(g == f && h == half),
        None => true,
    };
    if let Some((d1, h1, _)) = voisin(f) {
        if h1 == half && axe(d1) != axe(f) && peut(oppose(d1)) {
            return if d1 == antihoraire(f) {
                "outer_left"
            } else {
                "outer_right"
            };
        }
    }
    if let Some((d2, h2, _)) = voisin(oppose(f)) {
        if h2 == half && axe(d2) != axe(f) && peut(d2) {
            return if d2 == antihoraire(f) {
                "inner_left"
            } else {
                "inner_right"
            };
        }
    }
    "straight"
}

/// **Le toit est stable** : chaque marche est celle que le jeu recalculerait.
fn verifier_stable(r: &Rendu, quoi: &str) {
    let esc = escaliers(r);
    for (&c, (_, _, shape)) in &esc {
        assert_eq!(
            shape,
            forme_du_jeu(&esc, c),
            "{quoi} : la marche en {c:?} serait recalculée par le jeu"
        );
    }
}

/// Chaque colonne porte UNE pièce du toit, à la bonne hauteur.
fn par_colonne(r: &Rendu) -> HashMap<(i32, i32), Vec<(i32, String)>> {
    let mut m: HashMap<(i32, i32), Vec<(i32, String)>> = HashMap::new();
    for (cle, e) in &r.couches {
        for c in e.cases() {
            m.entry((c.x, c.z)).or_default().push((c.y, cle.clone()));
        }
    }
    for v in m.values_mut() {
        v.sort();
    }
    m
}

// ── deux pans ───────────────────────────────────────────────────────────────

#[test]
fn deux_pans_sur_une_largeur_paire_se_rejoignent_dos_a_dos() {
    // 10 × 6, pans au nord et au sud : trois rangées qui montent de chaque
    // côté, et les deux du milieu dos à dos — pas de faîtage.
    let r = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 9, 5),
        Orientation::Sud,
        0,
        false,
    );
    let attendu = [
        (0, 70, "south"),
        (1, 71, "south"),
        (2, 72, "south"),
        (3, 72, "north"),
        (4, 71, "north"),
        (5, 70, "north"),
    ];
    for x in 0..=9 {
        for (z, y, f) in attendu {
            assert_eq!(
                r.bloc(p(x, y, z)),
                Some(marche(f, "straight").as_str()),
                "({x}, {z})"
            );
        }
    }
    assert_eq!(r.cases(), 60, "une pièce par colonne, rien d'autre");
    verifier_stable(&r, "deux pans pair");
}

/// **Deux cases de profondeur : deux marches dos à dos.** Aucune colonne n'a
/// d'amont ; c'est le DEHORS qui dit où descendre — un voisin absent est un
/// aval. À croupe, les quatre bouts tournent en plus, comme les angles d'une
/// grande croupe.
#[test]
fn deux_cases_de_profondeur_se_rejoignent_dos_a_dos() {
    let r = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 7, 1),
        Orientation::Sud,
        0,
        false,
    );
    for x in 0..=7 {
        assert_eq!(
            r.bloc(p(x, 70, 0)),
            Some(marche("south", "straight").as_str()),
            "{x}"
        );
        assert_eq!(
            r.bloc(p(x, 70, 1)),
            Some(marche("north", "straight").as_str()),
            "{x}"
        );
    }
    assert_eq!(r.cases(), 16);
    verifier_stable(&r, "deux pans de deux cases");

    let r = toit(
        FormeToit::Croupe,
        rect(0, 0, 7, 1),
        Orientation::Sud,
        0,
        false,
    );
    assert_eq!(
        r.bloc(p(3, 70, 0)),
        Some(marche("south", "straight").as_str())
    );
    assert_eq!(
        r.bloc(p(3, 70, 1)),
        Some(marche("north", "straight").as_str())
    );
    for (x, z, f) in [
        (0, 0, "east"),
        (7, 0, "south"),
        (7, 1, "west"),
        (0, 1, "north"),
    ] {
        assert_eq!(
            r.bloc(p(x, 70, z)),
            Some(marche(f, "outer_right").as_str()),
            "({x}, {z})"
        );
    }
    verifier_stable(&r, "croupe de deux cases");
}

#[test]
fn deux_pans_sur_une_largeur_impaire_portent_un_faitage() {
    let r = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 9, 4),
        Orientation::Nord,
        0,
        false,
    );
    for x in 0..=9 {
        assert_eq!(
            r.bloc(p(x, 72, 2)),
            Some(DALLE),
            "la rangée du milieu est le faîtage"
        );
        assert_eq!(
            r.bloc(p(x, 71, 1)),
            Some(marche("south", "straight").as_str())
        );
        assert_eq!(
            r.bloc(p(x, 71, 3)),
            Some(marche("north", "straight").as_str())
        );
    }
}

#[test]
fn nord_et_sud_font_le_meme_toit_a_deux_pans() {
    let a = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 7, 4),
        Orientation::Nord,
        1,
        true,
    );
    let b = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 7, 4),
        Orientation::Sud,
        1,
        true,
    );
    assert_eq!(a, b);
    let c = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 7, 4),
        Orientation::Est,
        1,
        true,
    );
    assert_ne!(a, c, "est-ouest tourne le faîtage");
}

#[test]
fn le_debord_descend_d_une_case_par_rangee_et_fait_le_tour() {
    let r = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 9, 5),
        Orientation::Sud,
        1,
        false,
    );
    // L'emprise élargie : x de −1 à 10, z de −1 à 6.
    assert_eq!(
        r.bloc(p(-1, 69, -1)),
        Some(marche("south", "straight").as_str())
    );
    assert_eq!(
        r.bloc(p(4, 70, 0)),
        Some(marche("south", "straight").as_str()),
        "sur le contour de l'emprise, la marche est à la base — sur le haut du mur"
    );
    assert_eq!(
        r.bloc(p(10, 69, 6)),
        Some(marche("north", "straight").as_str())
    );
    assert_eq!(
        r.tout().bornes().unwrap(),
        BBox::new(p(-1, 69, -1), p(10, 72, 6))
    );
    assert_eq!(r.cases(), 12 * 8);
}

#[test]
fn les_pignons_ferment_les_deux_bouts_sous_les_pans() {
    // 10 × 7 : le pan monte de 0 à 3 puis redescend ; sous les marches du
    // contour des BOUTS, du niveau jusqu'à la case d'en dessous.
    let r = toit(
        FormeToit::DeuxPans,
        rect(0, 0, 9, 6),
        Orientation::Sud,
        1,
        true,
    );
    let pignon: Vec<BlockPos> = r
        .couches
        .iter()
        .filter(|(b, _)| b == PLANCHES)
        .flat_map(|(_, e)| e.cases().collect::<Vec<_>>())
        .collect();
    // Hauteurs du pignon le long d'un bout : 0 1 2 3 2 1 0 planches, deux bouts.
    assert_eq!(pignon.len(), 2 * (1 + 2 + 3 + 2 + 1));
    for x in [0, 9] {
        for y in 70..=72 {
            assert_eq!(
                r.bloc(p(x, y, 3)),
                Some(PLANCHES),
                "pignon en ({x}, {y}, 3)"
            );
        }
        assert_eq!(
            r.bloc(p(x, 73, 3)),
            Some(DALLE),
            "le faîtage coiffe le pignon"
        );
    }
    assert!(
        pignon.iter().all(|c| c.x == 0 || c.x == 9),
        "les longs côtés sont au pied des pans : rien dessous"
    );
    assert_eq!(
        r.bloc(p(-1, 73, 3)),
        Some(DALLE),
        "le débord prolonge le faîtage"
    );
    for y in 70..=72 {
        assert_eq!(r.bloc(p(-1, y, 3)), None, "le débord reste en l'air");
    }
}

// ── croupe ──────────────────────────────────────────────────────────────────

#[test]
fn une_croupe_monte_de_tous_ses_bords_et_tourne_ses_angles() {
    let r = toit(
        FormeToit::Croupe,
        rect(0, 0, 9, 5),
        Orientation::Sud,
        0,
        false,
    );
    // Les angles : une marche EXTÉRIEURE dont le quart haut regarde le
    // dedans du toit.
    assert_eq!(
        r.bloc(p(0, 70, 0)),
        Some(marche("east", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(9, 70, 0)),
        Some(marche("south", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(9, 70, 5)),
        Some(marche("west", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(0, 70, 5)),
        Some(marche("north", "outer_right").as_str())
    );
    // Les bords : droites, vers le haut du toit.
    assert_eq!(
        r.bloc(p(4, 70, 0)),
        Some(marche("south", "straight").as_str())
    );
    assert_eq!(
        r.bloc(p(0, 70, 3)),
        Some(marche("east", "straight").as_str())
    );
    assert_eq!(
        r.bloc(p(9, 70, 2)),
        Some(marche("west", "straight").as_str())
    );
    assert_eq!(
        r.bloc(p(4, 70, 5)),
        Some(marche("north", "straight").as_str())
    );
    // L'arête du haut : deux rangées dos à dos, des marches extérieures aux
    // deux bouts — là où les arêtiers arrivent.
    assert_eq!(
        r.bloc(p(2, 72, 2)),
        Some(marche("east", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(7, 72, 2)),
        Some(marche("south", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(7, 72, 3)),
        Some(marche("west", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(2, 72, 3)),
        Some(marche("north", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(4, 72, 2)),
        Some(marche("south", "straight").as_str())
    );
    assert_eq!(
        r.bloc(p(4, 72, 3)),
        Some(marche("north", "straight").as_str())
    );
    assert_eq!(r.cases(), 60);
    verifier_stable(&r, "croupe 10 × 6");
}

#[test]
fn un_sommet_de_croupe_pair_est_une_pointe() {
    // 4 × 4 : le dernier anneau fait 2 × 2. Chaque marche regarde sa voisine
    // horaire, et les quatre quarts hauts se retrouvent au centre.
    let r = toit(
        FormeToit::Croupe,
        rect(0, 0, 3, 3),
        Orientation::Sud,
        0,
        false,
    );
    assert_eq!(
        r.bloc(p(1, 71, 1)),
        Some(marche("east", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(2, 71, 1)),
        Some(marche("south", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(2, 71, 2)),
        Some(marche("west", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(1, 71, 2)),
        Some(marche("north", "outer_right").as_str())
    );
    verifier_stable(&r, "pointe paire");
}

#[test]
fn un_sommet_de_croupe_impair_porte_le_faitage() {
    let r = toit(
        FormeToit::Croupe,
        rect(0, 0, 4, 4),
        Orientation::Sud,
        0,
        false,
    );
    assert_eq!(r.bloc(p(2, 72, 2)), Some(DALLE));
    assert_eq!(
        r.bloc(p(1, 71, 1)),
        Some(marche("east", "outer_right").as_str())
    );
    assert_eq!(
        r.bloc(p(2, 71, 1)),
        Some(marche("south", "straight").as_str())
    );
}

#[test]
fn une_arete_impaire_de_croupe_est_toute_en_faitage() {
    // 9 × 5 : l'arête du haut fait une case de large, de x = 2 à 6.
    let r = toit(
        FormeToit::Croupe,
        rect(0, 0, 8, 4),
        Orientation::Sud,
        0,
        false,
    );
    for x in 2..=6 {
        assert_eq!(r.bloc(p(x, 72, 2)), Some(DALLE), "x = {x}");
    }
    assert_eq!(
        r.bloc(p(1, 71, 2)),
        Some(marche("east", "straight").as_str())
    );
}

#[test]
fn une_noue_porte_des_marches_interieures_en_diagonale() {
    // Un L : le carré 21 × 21 moins l'angle nord-est (x ≥ 11, z ≤ 9). La noue
    // part de l'angle rentrant (10, 10) à 45° vers le sud-ouest.
    let l = vec![[0, 0], [10, 0], [10, 10], [20, 10], [20, 20], [0, 20]];
    let r = toit(FormeToit::Croupe, l, Orientation::Sud, 0, false);
    assert_eq!(
        r.bloc(p(10, 70, 10)),
        Some(marche("south", "inner_right").as_str())
    );
    assert_eq!(
        r.bloc(p(9, 71, 11)),
        Some(marche("south", "inner_right").as_str())
    );
    assert_eq!(
        r.bloc(p(8, 72, 12)),
        Some(marche("south", "inner_right").as_str())
    );
    // De part et d'autre : les pans droits qui s'y rejoignent.
    assert_eq!(
        r.bloc(p(10, 70, 9)),
        Some(marche("west", "straight").as_str())
    );
    assert_eq!(
        r.bloc(p(11, 70, 10)),
        Some(marche("south", "straight").as_str())
    );
    verifier_stable(&r, "noue en L");
}

#[test]
fn l_orientation_ne_change_rien_a_une_croupe() {
    let a = toit(
        FormeToit::Croupe,
        rect(0, 0, 11, 6),
        Orientation::Nord,
        2,
        false,
    );
    for o in [Orientation::Est, Orientation::Sud, Orientation::Ouest] {
        assert_eq!(a, toit(FormeToit::Croupe, rect(0, 0, 11, 6), o, 2, false));
    }
}

// ── appentis ────────────────────────────────────────────────────────────────

#[test]
fn un_appentis_regarde_son_bas_et_ferme_son_mur_haut() {
    // 6 × 4, le pan regarde le sud : il monte vers le nord.
    let r = toit(
        FormeToit::Appentis,
        rect(0, 0, 5, 3),
        Orientation::Sud,
        0,
        true,
    );
    for x in 0..=5 {
        for (z, y) in [(3, 70), (2, 71), (1, 72), (0, 73)] {
            assert_eq!(
                r.bloc(p(x, y, z)),
                Some(marche("north", "straight").as_str()),
                "({x}, {z})"
            );
        }
        // Le mur haut, au nord, fermé jusque sous la marche.
        for y in 70..=72 {
            assert_eq!(r.bloc(p(x, y, 0)), Some(PLANCHES), "mur haut en ({x}, {y})");
        }
    }
    // Les côtés : des triangles ; le bas, rien.
    assert_eq!(r.bloc(p(0, 70, 2)), Some(PLANCHES));
    assert_eq!(
        r.bloc(p(0, 71, 2)),
        Some(marche("north", "straight").as_str())
    );
    assert_eq!(r.bloc(p(3, 69, 3)), None);
    assert!(
        !r.couches.iter().any(|(b, _)| b == DALLE),
        "un appentis n'a pas de faîtage"
    );
    verifier_stable(&r, "appentis");
}

#[test]
fn un_appentis_tourne_avec_son_orientation() {
    for (o, facing) in [
        (Orientation::Nord, "south"),
        (Orientation::Est, "west"),
        (Orientation::Sud, "north"),
        (Orientation::Ouest, "east"),
    ] {
        let r = toit(FormeToit::Appentis, rect(0, 0, 4, 4), o, 0, false);
        for (cle, _) in &r.couches {
            assert_eq!(proprietes(cle).1["facing"], facing, "orienté {}", o.nom());
        }
    }
    // Et il MONTE vers ce que ses marches regardent : le bord haut à
    // l'opposé de son orientation, quatre marches au-dessus du bord bas.
    for (o, facing, haut, bas) in [
        (Orientation::Nord, "south", (2, 4), (2, 0)),
        (Orientation::Est, "west", (0, 2), (4, 2)),
        (Orientation::Sud, "north", (2, 0), (2, 4)),
        (Orientation::Ouest, "east", (4, 2), (0, 2)),
    ] {
        let r = toit(FormeToit::Appentis, rect(0, 0, 4, 4), o, 0, false);
        let m = marche(facing, "straight");
        assert_eq!(
            r.bloc(p(haut.0, 74, haut.1)),
            Some(m.as_str()),
            "{}",
            o.nom()
        );
        assert_eq!(r.bloc(p(bas.0, 70, bas.1)), Some(m.as_str()), "{}", o.nom());
    }
}

// ── la stabilité, sur des emprises quelconques ─────────────────────────────

/// Un générateur à graine — un test se rejoue.
struct Graine(u64);

impl Graine {
    fn tirer(&mut self, n: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as i32
    }
}

#[test]
fn chaque_marche_est_celle_que_le_jeu_recalculerait() {
    let mut emprises: Vec<Vec<[i32; 2]>> = vec![
        rect(0, 0, 0, 0),
        rect(0, 0, 1, 0),
        rect(0, 0, 1, 1),
        rect(0, 0, 2, 7),
        rect(0, 0, 12, 3),
        rect(-5, -5, 5, 5),
        // un T, une croix, un U
        vec![
            [0, 0],
            [14, 0],
            [14, 4],
            [9, 4],
            [9, 12],
            [5, 12],
            [5, 4],
            [0, 4],
        ],
        vec![
            [4, 0],
            [8, 0],
            [8, 4],
            [12, 4],
            [12, 8],
            [8, 8],
            [8, 12],
            [4, 12],
            [4, 8],
            [0, 8],
            [0, 4],
            [4, 4],
        ],
        vec![
            [0, 0],
            [3, 0],
            [3, 8],
            [9, 8],
            [9, 0],
            [12, 0],
            [12, 11],
            [0, 11],
        ],
        // un losange : des bords en biais
        vec![[8, 0], [16, 8], [8, 16], [0, 8]],
    ];
    let mut g = Graine(0x5eed_7017);
    for _ in 0..40 {
        let n = 3 + g.tirer(6) as usize;
        emprises.push((0..n).map(|_| [g.tirer(24) - 4, g.tirer(24) - 4]).collect());
    }
    let mut marches = 0;
    for (k, e) in emprises.iter().enumerate() {
        for forme in FormeToit::TOUTES {
            for o in Orientation::TOUTES {
                for debord in [0, 1, 3] {
                    let r = toit(forme, e.clone(), o, debord, true);
                    verifier_stable(&r, &format!("emprise n° {k}, {}, {}", forme.nom(), o.nom()));
                    marches += escaliers(&r).len();
                }
            }
        }
    }
    assert!(
        marches > 50_000,
        "le croisement doit porter sur du volume : {marches}"
    );
}

#[test]
fn les_couches_sont_disjointes_et_une_colonne_porte_une_piece() {
    let l = vec![[0, 0], [10, 0], [10, 10], [20, 10], [20, 20], [0, 20]];
    for forme in FormeToit::TOUTES {
        let r = toit(forme, l.clone(), Orientation::Est, 2, true);
        let mut vues = 0;
        for (_, e) in &r.couches {
            vues += e.len();
        }
        assert_eq!(
            vues,
            r.tout().len(),
            "{} : des couches se recouvrent",
            forme.nom()
        );
        for (col, v) in par_colonne(&r) {
            let toit: Vec<_> = v.iter().filter(|(_, b)| b != PLANCHES).collect();
            assert_eq!(toit.len(), 1, "{} : colonne {col:?}", forme.nom());
            assert!(
                v.iter()
                    .filter(|(_, b)| b == PLANCHES)
                    .all(|(y, _)| *y < toit[0].0),
                "le pignon est SOUS la pièce du toit"
            );
        }
    }
}

// ── le monde, les bornes, le coût ──────────────────────────────────────────

#[test]
fn un_toit_s_arrete_au_plafond_du_monde() {
    let monde = Height {
        min_y: 0,
        max_y: 72,
    };
    let t = type_toit(gabarit(FormeToit::DeuxPans, 0, true));
    let r = rendre(
        &t,
        &element(rect(0, 0, 9, 9), BASE, Orientation::Sud, monde),
    )
    .unwrap();
    assert_eq!(r.tout().bornes().unwrap().max.y, 72);
    assert_eq!(
        r.bloc(p(0, 72, 2)),
        Some(marche("south", "straight").as_str())
    );
    assert_eq!(r.bloc(p(4, 73, 4)), None);
    verifier_stable(&r, "toit coupé");
    // Entièrement au-dessus du monde : rien à poser.
    let haut = rendre(&t, &element(rect(0, 0, 9, 9), 200, Orientation::Sud, monde)).unwrap();
    assert!(haut.est_vide());
    assert_eq!(
        bornes(&t, &element(rect(0, 0, 9, 9), 200, Orientation::Sud, monde)).unwrap(),
        None
    );
}

/// **Au fond du monde, les pignons partent du fond** — pas d'en dessous, où
/// rien ne s'écrit. Seules les rangées qui y montent sont posées.
#[test]
fn un_toit_s_arrete_au_fond_du_monde() {
    let fond = MONDE.min_y;
    let t = type_toit(gabarit(FormeToit::DeuxPans, 0, true));
    let r = rendre(
        &t,
        &element(rect(0, 0, 9, 9), fond - 2, Orientation::Sud, MONDE),
    )
    .unwrap();
    assert_eq!(r.tout().bornes().unwrap().min.y, fond);
    // Rang 4 au bord ouest : la marche à fond + 2, le pignon dessous jusqu'au
    // fond ; rang 2, la marche AU fond et pas de pignon.
    assert_eq!(
        r.bloc(p(0, fond + 2, 4)),
        Some(marche("south", "straight").as_str())
    );
    assert_eq!(r.bloc(p(0, fond + 1, 4)), Some(PLANCHES));
    assert_eq!(r.bloc(p(0, fond, 4)), Some(PLANCHES));
    assert_eq!(
        r.bloc(p(0, fond, 2)),
        Some(marche("south", "straight").as_str())
    );
    assert_eq!(r.bloc(p(0, fond, 1)), None, "rang 1 : sous le fond");
    verifier_stable(&r, "toit au fond");
}

#[test]
fn emprise_bornes_et_contient_disent_la_meme_chose_que_le_rendu() {
    let emprises = [
        rect(0, 0, 9, 5),
        vec![[0, 0], [10, 0], [10, 10], [20, 10], [20, 20], [0, 20]],
        vec![[8, 0], [16, 8], [8, 16], [0, 8]],
        rect(3, 3, 3, 9),
    ];
    for e in &emprises {
        for forme in FormeToit::TOUTES {
            for o in [Orientation::Nord, Orientation::Est] {
                for debord in [0, 2] {
                    let t = type_toit(gabarit(forme, debord, true));
                    let el = element(e.clone(), BASE, o, MONDE);
                    let r = rendre(&t, &el).unwrap();
                    let tout = r.tout();
                    let boite = tout.bornes().unwrap();
                    let emprise = el.emprise(&t).unwrap();
                    assert!(
                        emprise.contains(boite.min) && emprise.contains(boite.max),
                        "{} : l'emprise {emprise:?} ne couvre pas {boite:?}",
                        forme.nom()
                    );
                    assert_eq!(bornes(&t, &el).unwrap(), Some(boite));
                    // Une case de marge autour de l'emprise : `contient` doit
                    // aussi dire NON dehors.
                    let (a, b) = (emprise.min, emprise.max);
                    for x in a.x - 1..=b.x + 1 {
                        for y in a.y - 1..=b.y + 1 {
                            for z in a.z - 1..=b.z + 1 {
                                let c = p(x, y, z);
                                assert_eq!(contient(&t, &el, c), tout.contient(c), "{c:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn le_cout_se_borne_avant_de_construire() {
    let t = Toit {
        points: &[[0, 0], [40, 0], [40, 25], [0, 25]],
        forme: FormeToit::Croupe,
        orientation: Orientation::Sud,
        base: BASE,
        debord: 2,
        pignons: true,
    }
    .calculer(MONDE.min_y, MONDE.max_y)
    .unwrap();
    let r = toit(
        FormeToit::Croupe,
        rect(0, 0, 40, 25),
        Orientation::Sud,
        2,
        true,
    );
    assert!(t.octets() >= r.tout().octets() as u64);
    assert_eq!(t.cases(), r.cases());
}

#[test]
fn un_toit_trop_large_se_refuse_avant_toute_reservation() {
    let cote = (COLONNES_MAX as f64).sqrt() as i32 + 2;
    let t = type_toit(gabarit(FormeToit::Croupe, 0, false));
    let el = element(rect(0, 0, cote, cote), BASE, Orientation::Sud, MONDE);
    match rendre(&t, &el) {
        Err(ErreurElement::Refus(Refus::TropLarge { colonnes, plafond })) => {
            assert!(colonnes > plafond);
        }
        autre => panic!("attendu un refus de largeur, obtenu {autre:?}"),
    }
    assert!(bornes(&t, &el).is_err());
    assert!(
        !contient(&t, &el, p(1, BASE, 1)),
        "un toit refusé ne couvre rien"
    );
}

// ── le type et le document ─────────────────────────────────────────────────

#[test]
fn le_gabarit_se_normalise_ou_se_refuse() {
    let g = Gabarit::Toit(GabaritToit {
        forme: FormeToit::DeuxPans,
        couverture: "Spruce_Stairs".into(),
        faitage: "spruce_slab".into(),
        pignons: Some("minecraft:Spruce_Planks".into()),
        debord: 4,
        formes: None,
    });
    assert_eq!(
        g.normaliser().unwrap(),
        Gabarit::Toit(gabarit(FormeToit::DeuxPans, 4, true))
    );
    let trop = Gabarit::Toit(gabarit(FormeToit::DeuxPans, 5, false));
    let e = trop.normaliser().unwrap_err();
    assert!(e.contains("débord"), "{e}");
    let vide = Gabarit::Toit(GabaritToit {
        couverture: "  ".into(),
        ..gabarit(FormeToit::Croupe, 0, false)
    });
    assert!(vide.normaliser().unwrap_err().contains("escaliers"));
}

#[test]
fn un_document_qui_porte_un_toit_monte_en_version_3_et_se_relit() {
    let t = type_toit(gabarit(FormeToit::Appentis, 2, true));
    let e = element(rect(-3, 4, 9, 11), 66, Orientation::Ouest, MONDE);
    let d = Document {
        prochain: 3,
        types: vec![t],
        elements: vec![e],
    };
    let octets = d.encoder();
    assert_eq!(&octets[4..6], &[3, 0], "la version d'un document à toit");
    assert_eq!(Document::decoder(&octets).unwrap(), d);
    // Un type de toit SANS toit suffit à monter la version.
    let type_seul = Document {
        elements: Vec::new(),
        ..d.clone()
    };
    assert_eq!(&type_seul.encoder()[4..6], &[3, 0]);
    assert_eq!(Document::decoder(&type_seul.encoder()).unwrap(), type_seul);
    // Tronqué à chaque longueur : refusé, jamais une panique.
    for n in 1..octets.len() {
        assert!(Document::decoder(&octets[..n]).is_err(), "tronqué à {n}");
    }
}

#[test]
fn un_toit_dans_un_document_d_avant_les_toits_se_refuse() {
    let t = type_toit(gabarit(FormeToit::Croupe, 1, false));
    let e = element(rect(0, 0, 5, 5), 66, Orientation::Sud, MONDE);
    let d = Document {
        prochain: 3,
        types: vec![t],
        elements: vec![e],
    };
    let mut octets = d.encoder();
    assert_eq!(octets[4], 3);
    // Forgé en version 2 : la catégorie n'existait pas encore, aucun
    // écrivain ne l'a produit.
    octets[4] = 2;
    assert!(Document::decoder(&octets).is_err());
    // Une forme ou une orientation inconnue : refusées aussi.
    let mut forme = d.clone();
    forme.types[0].gabarit = Gabarit::Toit(gabarit(FormeToit::Croupe, 1, false));
    let b = forme.encoder();
    let i = b
        .windows(2)
        .position(|w| w == [4, FormeToit::Croupe.code()])
        .expect("la catégorie suivie de la forme");
    let mut forge = b.clone();
    forge[i + 1] = 9;
    assert!(Document::decoder(&forge).is_err(), "une forme inconnue");
}

// ── dans un monde ──────────────────────────────────────────────────────────

fn vide() -> Staging<MemorySource, MemorySource> {
    Staging::new(MemorySource::new(), MemorySource::new()).avec_monde_vide(Some(MondeVide {
        data_version: 2975,
        biome: "minecraft:the_void".into(),
    }))
}

fn etat(st: &Staging<MemorySource, MemorySource>, c: BlockPos) -> String {
    let mut i = Interner::new();
    let pr = copier(st, &SURFACE, Folder::Region, &BBox::single(c), &mut i).unwrap();
    i.resolve(pr.blocs[0]).unwrap().to_string()
}

#[test]
fn tracer_un_toit_l_ecrit_dans_le_monde_et_un_ctrl_z_le_retire() {
    let st = vide();
    let mut journal = Journal::new();
    let mut interner = Interner::new();
    let choix = Choix::Nouveau {
        nom: "Toit".into(),
        gabarit: Gabarit::Toit(gabarit(FormeToit::Croupe, 1, false)),
    };
    let imp = Implantation::Toit {
        points: rect(0, 0, 7, 5),
        base: BASE,
        orientation: Orientation::Sud,
    };
    let (_, records) = faire(&st, &mut journal, "toit", 0, |d| {
        tracer(&st, &SURFACE, d, choix, imp, MONDE, &mut interner)
    })
    .unwrap();
    assert!(records.is_some(), "le tracé laisse une entrée de journal");
    let doc = Document::lire(&st).unwrap().1;
    assert_eq!(doc.types_de(Categorie::Toit).count(), 1);
    assert_eq!(doc.elements.len(), 1);
    assert_eq!(etat(&st, p(-1, 69, -1)), marche("east", "outer_right"));
    assert_eq!(etat(&st, p(3, 70, 0)), marche("south", "straight"));
    // Le document dit ce que le monde porte : un élément sous la case.
    let e = doc
        .element_en(&SURFACE, p(3, 70, 0))
        .expect("le toit sous la case");
    assert_eq!(e.implantation.categorie(), Categorie::Toit);
    let (e, _) = journal.annuler().unwrap();
    rejouer(&st, e, Sens::Annuler).unwrap();
    assert_eq!(etat(&st, p(3, 70, 0)), "minecraft:air");
    assert!(Document::lire(&st).unwrap().1.elements.is_empty());
}

/// **Le sens qu'un toit prend seul** : le faîtage dans la longueur, donc les
/// pans de part et d'autre du plus long côté — et est-ouest à égalité.
#[test]
fn l_orientation_naturelle_suit_le_long_cote() {
    assert_eq!(Orientation::naturelle(&rect(0, 0, 9, 5)), Orientation::Sud);
    assert_eq!(Orientation::naturelle(&rect(0, 0, 5, 9)), Orientation::Est);
    assert_eq!(
        Orientation::naturelle(&rect(-3, -3, 3, 3)),
        Orientation::Sud,
        "à égalité, le faîtage court est-ouest"
    );
    assert_eq!(Orientation::naturelle(&[[4, 4]]), Orientation::Sud);
}

// ── le toit au huitième près ────────────────────────────────────────────────

fn huitiemes(
    forme: FormeToit,
    points: &[[i32; 2]],
    orientation: Orientation,
    debord: u32,
    pente: u32,
) -> tf_ops::huitiemes::Huitiemes {
    Toit {
        points,
        forme,
        orientation,
        base: BASE,
        debord,
        pignons: false,
    }
    .huitiemes(pente, MONDE.min_y, MONDE.max_y)
    .unwrap()
}

const BAS_: u8 = 0x0F;
const HAUT_: u8 = 0xF0;

/// **À 45°, le toit au huitième près EST le toit d'escaliers** : mêmes
/// cases, et chaque case hors du faîtage a la forme d'une marche — le bas
/// plein, la moitié haute du côté de l'amont, six huitièmes.
#[test]
fn a_45_degres_le_toit_au_huitieme_est_le_toit_d_escaliers() {
    for forme in [FormeToit::DeuxPans, FormeToit::Croupe] {
        let pts = rect(0, 0, 9, 13);
        let h = huitiemes(forme, &pts, Orientation::Nord, 1, 2);
        let t = Toit {
            points: &pts,
            forme,
            orientation: Orientation::Nord,
            base: BASE,
            debord: 1,
            pignons: false,
        }
        .calculer(MONDE.min_y, MONDE.max_y)
        .unwrap();
        let mut classiques: Vec<BlockPos> = t.pieces().map(|(p, _)| p).collect();
        classiques.sort();
        let mut fins: Vec<BlockPos> = h.cases().cases().collect();
        fins.sort();
        assert_eq!(fins, classiques, "{forme:?}");
        let mut marches = 0;
        for (p, piece) in t.pieces() {
            if let tf_ops::toit::Piece::Escalier { .. } = piece {
                let m = h.masque(p);
                if m.count_ones() == 6 && m & BAS_ == BAS_ {
                    marches += 1;
                }
            }
        }
        assert!(
            marches * 10 >= t.pieces().count() * 7,
            "{forme:?} : {marches}"
        );
    }
}

/// **Un toit bas est fait de dalles** : à une demi-case par bloc, chaque
/// case du pan est une dalle — du bas ou du haut, alternées en montant.
#[test]
fn un_toit_bas_est_fait_de_dalles_alternees() {
    let h = huitiemes(
        FormeToit::DeuxPans,
        &rect(0, 0, 9, 13),
        Orientation::Nord,
        0,
        1,
    );
    let (mut bas, mut haut) = (0, 0);
    for p in h.cases().cases() {
        match h.masque(p) {
            BAS_ => bas += 1,
            HAUT_ => haut += 1,
            // Le faîtage, au milieu, peut réunir les deux pans.
            m => assert!(m == 0xFF || p.z == 6 || p.z == 7, "{p:?} : {m:08b}"),
        }
    }
    assert!(bas > 20 && haut > 20, "{bas} {haut}");
}

/// **Un toit raide est étanche** : à deux blocs par bloc, chaque colonne du
/// pan se tient d'un seul tenant, et touche sa voisine d'aval — aucune
/// fente entre deux rangées de marches.
#[test]
fn un_toit_raide_est_etanche() {
    let h = huitiemes(
        FormeToit::DeuxPans,
        &rect(0, 0, 9, 13),
        Orientation::Nord,
        0,
        4,
    );
    let mut colonnes: BTreeMap<(i32, i32), Vec<i32>> = BTreeMap::new();
    for p in h.cases().cases() {
        colonnes.entry((p.x, p.z)).or_default().push(p.y);
    }
    for ((x, z), mut ys) in colonnes.clone() {
        ys.sort();
        assert_eq!(
            ys.last().unwrap() - ys[0] + 1,
            ys.len() as i32,
            "({x}, {z}) troué"
        );
        // La voisine vers le bord (z − 1 sur le pan nord) ne passe pas
        // au-dessus du bas de celle-ci sans la toucher.
        if let Some(v) = colonnes.get(&(x, z - 1)) {
            let (vb, vh) = (*v.iter().min().unwrap(), *v.iter().max().unwrap());
            assert!(
                vh + 1 >= ys[0] && vb <= *ys.last().unwrap(),
                "({x}, {z}) décollée"
            );
        }
    }
}
