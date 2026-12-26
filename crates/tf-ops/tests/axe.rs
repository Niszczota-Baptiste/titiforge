//! **Autour d'un axe, d'un angle libre** — le réseau, la révolution, la
//! torsion (`axe.rs`).
//!
//! Ce qui doit tenir, et se casse sans bruit : le sinus est le même sur
//! toutes les machines (une empreinte FIGÉE), un quart de tour est EXACT
//! (croisé à `Transfo::position`, le chemin des rotations d'un quart), une
//! rangée pas à pas rend le calcul direct, chaque bloc d'un réseau arrive là
//! où la rotation l'envoie, rien n'est inventé à 45°, et une passe qui
//! échoue ne laisse rien.
//!
//! Le monde se compare par NOMS, jamais par identifiants : chaque lecture a
//! son interner, et deux numérotations ne se comparent pas.

use std::collections::{BTreeMap, BTreeSet};

use tf_anvil::Interner;
use tf_bench::{region, region_en, Terrain};
use tf_blocks::Transfo;
use tf_ops::axe::{
    angles_de_torsion, angles_du_reseau, quart_entre, rayon_arrondi, Angle, Axe, Rotation,
    SensDeRotation, TORSION_MAX, UN,
};
use tf_ops::catalogue::{
    construire, descripteur, Composee, Params, Travail, Valeur, SENS_DE_ROTATION,
};
use tf_ops::edition::{appliquer, copier, rejouer, Erreur, Sens};
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::plan::Plan;
use tf_ops::{Collage, Ensemble, Forme, Masque, Motif};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::journal::Journal;
use tf_world::source::{Dimension, Folder, MemorySource, Panne};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };
const R1: RegionPos = RegionPos { x: 1, z: 0 };
const AIR: &str = "minecraft:air";
type St = Staging<MemorySource, MemorySource>;

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

fn cases(b: &BBox) -> Vec<BlockPos> {
    let mut v = Vec::new();
    for y in b.min.y..=b.max.y {
        for z in b.min.z..=b.max.z {
            for x in b.min.x..=b.max.x {
                v.push(BlockPos::new(x, y, z));
            }
        }
    }
    v
}

// ── l'angle, pur ────────────────────────────────────────────────────────────

/// Le cosinus et le sinus de la bibliothèque, en virgule fixe — la
/// référence d'une précision, jamais d'une empreinte : `f64::sin` n'est pas
/// tenu d'être le même partout, et c'est la raison d'être du nôtre.
fn reference(num: i64, den: i64) -> (i64, i64) {
    let t = (num as f64 / den as f64).to_radians();
    let f = |v: f64| (v * UN as f64).round() as i64;
    (f(t.cos()), f(t.sin()))
}

/// **À une unité de virgule fixe près** — un milliardième — sur deux tours,
/// en degrés entiers puis en septièmes et en 383ièmes (les angles d'un
/// réseau de sept, d'une torsion de 384 couches).
#[test]
fn le_sinus_est_celui_de_la_bibliotheque_a_une_unite_pres() {
    let mut cas: Vec<(i64, i64)> = (-720..=720).map(|d| (d, 1)).collect();
    cas.extend((0..=7 * 360).map(|n| (n, 7)));
    cas.extend((0..=383 * 2).map(|n| (n * 37, 383)));
    for (num, den) in cas {
        let r = Angle::fraction(num, den).unwrap().rotation();
        let (c, s) = reference(num, den);
        assert!(
            (r.cos - c).abs() <= 1 && (r.sin - s).abs() <= 1,
            "{num}/{den} : ({}, {}) contre ({c}, {s})",
            r.cos,
            r.sin
        );
    }
}

/// **Un quart de tour est EXACT** : aucun arrondi, donc un réseau de quatre
/// tombe sur les cases de `Transfo`, et un tour complet ne dérive pas.
#[test]
fn les_quarts_de_tour_sont_exacts() {
    for (d, c, s, q) in [
        (0, UN, 0, 0),
        (90, 0, UN, 1),
        (180, -UN, 0, 2),
        (270, 0, -UN, 3),
        (360, UN, 0, 0),
        (-90, 0, -UN, 3),
        (450, 0, UN, 1),
        (-720, UN, 0, 0),
    ] {
        let r = Angle::degres(d).rotation();
        assert_eq!((r.cos, r.sin, r.quart), (c, s, q), "{d}°");
    }
    // Le même quart, écrit en fraction.
    assert_eq!(
        Angle::fraction(360, 4).unwrap().rotation(),
        Angle::degres(90).rotation()
    );
}

/// L'angle se RÉDUIT avant tout flottant : un tour de plus ne change rien,
/// et l'angle opposé rend exactement le sinus opposé — pas à une unité près.
#[test]
fn un_angle_se_reduit_exactement() {
    for d in 0..=360 {
        let r = Angle::degres(d).rotation();
        assert_eq!(Angle::degres(d + 360).rotation(), r, "{d}°");
        assert_eq!(Angle::degres(d - 720).rotation(), r, "{d}°");
        let o = Angle::degres(-d).rotation();
        assert_eq!((o.cos, o.sin), (r.cos, -r.sin), "−{d}°");
    }
    // Un dénominateur négatif retourne le signe ; nul, il n'y a pas d'angle.
    assert_eq!(Angle::fraction(1, -2), Angle::fraction(-1, 2));
    assert_eq!(Angle::fraction(3, 0), None);
    assert_eq!(Angle::fraction(1, i64::MIN), None);
    assert_eq!(Angle::fraction(i64::MIN, -1), None);
}

/// **L'empreinte de la table, FIGÉE.** Un dernier bit qui changerait — une
/// autre série, un autre ordre d'opérations, une fusion `a * b + c` en un
/// seul arrondi — ferait basculer des cases, et deux machines rendraient deux
/// mondes. Ce nombre est le même partout, ou le test le dit.
#[test]
fn la_table_des_sinus_est_figee() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut melanger = |v: i64| {
        for o in v.to_le_bytes() {
            h ^= u64::from(o);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for (num, den) in (0..360).map(|d| (d, 1)).chain((0..7 * 360).map(|n| (n, 7))) {
        let r = Angle::fraction(num, den).unwrap().rotation();
        melanger(r.cos);
        melanger(r.sin);
    }
    assert_eq!(h, EMPREINTE, "empreinte {h:#018x}");
}

const EMPREINTE: u64 = 0x3246_c06e_6f6f_36bd;

/// Le quart le plus proche : 45° pile monte, d'un côté comme de l'autre.
#[test]
fn le_quart_le_plus_proche_arrondit_vers_le_haut() {
    for (d, q) in [
        (0, 0),
        (44, 0),
        (45, 1),
        (46, 1),
        (134, 1),
        (135, 2),
        (224, 2),
        (225, 3),
        (314, 3),
        (315, 0),
        (-45, 0),
        (-46, 3),
        (-135, 3), // 225° : l'égalité monte, dans un sens comme dans l'autre
    ] {
        assert_eq!(Angle::degres(d).quart(), q, "{d}°");
        assert_eq!(Angle::degres(d).rotation().quart, q, "{d}°");
    }
    // Un demi-degré de part et d'autre de 45°, en fraction.
    assert_eq!(Angle::fraction(89, 2).unwrap().quart(), 0);
    assert_eq!(Angle::fraction(91, 2).unwrap().quart(), 1);
}

/// Un vecteur tourné de `q` quarts, exactement.
fn tourner_quarts(v: (i64, i64), q: u8) -> (i64, i64) {
    (0..q).fold(v, |(x, z), _| (-z, x))
}

/// **Le quart entre deux directions, sans un flottant** — croisé à deux
/// références qui ne partagent rien avec lui : la direction tournée de 0 à
/// 3 quarts dont `v` est le plus près (à ±45°, la borne basse comprise), et
/// l'arc tangente de la bibliothèque loin des égalités.
#[test]
fn le_quart_entre_deux_directions_suit_l_arc_tangente() {
    let pres = |p: (i64, i64), v: (i64, i64)| {
        let d = p.0 * v.0 + p.1 * v.1;
        let c = p.0 * v.1 - p.1 * v.0;
        d > 0 && -d <= c && c < d
    };
    for px in -4..=4i64 {
        for pz in -4..=4i64 {
            for vx in -5..=5i64 {
                for vz in -5..=5i64 {
                    let (p, v) = ((px, pz), (vx, vz));
                    let q = quart_entre(p, v);
                    if p == (0, 0) || v == (0, 0) {
                        assert_eq!(q, 0);
                        continue;
                    }
                    let voulus: Vec<u8> =
                        (0..4).filter(|&k| pres(tourner_quarts(p, k), v)).collect();
                    assert_eq!(voulus, vec![q], "{p:?} → {v:?}");
                    let a = ((vz as f64).atan2(vx as f64) - (pz as f64).atan2(px as f64))
                        .to_degrees()
                        .rem_euclid(360.0);
                    if ((a % 90.0) - 45.0).abs() > 1e-6 {
                        assert_eq!(q, (((a + 45.0) / 90.0).floor() as u8) % 4, "{p:?} → {v:?}");
                    }
                }
            }
        }
    }
    // Les égalités, montées comme `Angle::quart` les monte.
    for d in [45, 135, 225, 315] {
        let v = tourner_quarts((1, 1), ((d - 45) / 90) as u8);
        assert_eq!(quart_entre((1, 0), v), Angle::degres(d).quart(), "{d}°");
    }
}

/// Le rayon arrondi est celui de la racine de la bibliothèque — qui est
/// correctement arrondie, et ne tombe jamais sur un milieu : `(k + ½)²`
/// n'est le carré d'aucun entier.
#[test]
fn le_rayon_arrondi_est_la_racine_arrondie() {
    for dx in -60..=60i64 {
        for dz in -60..=60i64 {
            let r = ((dx * dx + dz * dz) as f64).sqrt().round() as u64;
            assert_eq!(rayon_arrondi(dx, dz), r, "({dx}, {dz})");
        }
    }
    // Aux bornes des entiers, sans déborder — là où un flottant n'a plus
    // les chiffres, par l'encadrement exact : `k` arrondi est le rayon `d`
    // si et seulement si `k² − k < d² ≤ k² + k`.
    assert_eq!(rayon_arrondi(i64::MIN, 0), 1 << 63);
    for (dx, dz) in [
        (i64::MIN, i64::MIN),
        (i64::MAX, -7),
        (3_037_000_499, 3_037_000_500),
    ] {
        let k = u128::from(rayon_arrondi(dx, dz));
        let d2 = u128::from(dx.unsigned_abs()).pow(2) + u128::from(dz.unsigned_abs()).pow(2);
        assert!(k * k - k < d2 && d2 <= k * k + k, "({dx}, {dz}) : {k}");
    }
}

/// L'image et l'antécédent sont réciproques : exactement, au facteur `UN²`
/// près, sur un quart de tour.
#[test]
fn l_image_et_l_antecedent_sont_reciproques() {
    for q in [0, 90, 180, 270] {
        let r = Angle::degres(q).rotation();
        for (x, z) in [(3, -7), (0, 5), (-11, -2)] {
            let (ix, iz) = r.image(x, z);
            let (ax, az) = r.antecedent((ix / i128::from(UN)) as i64, (iz / i128::from(UN)) as i64);
            assert_eq!(
                (ax, az),
                (
                    i128::from(x) * i128::from(UN),
                    i128::from(z) * i128::from(UN)
                )
            );
        }
    }
    let r = Angle::degres(90).rotation();
    assert_eq!(r.image(1, 0), (0, i128::from(UN)), "l'est va au sud");
}

// ── les rangées ─────────────────────────────────────────────────────────────

/// La source d'une case d'arrivée, calculée DIRECTEMENT, par une division
/// plancher : la référence de la rangée pas à pas.
fn source_directe(axe: Axe, r: Rotation, x: i64, z: i64) -> (i64, i64) {
    let (vx, vz) = r.antecedent(2 * x + 1 - axe.x2, 2 * z + 1 - axe.z2);
    let un = i128::from(UN);
    let case = |a2: i64, v: i128| (i128::from(a2) * un + v).div_euclid(2 * un) as i64;
    (case(axe.x2, vx), case(axe.z2, vz))
}

/// Des axes de toutes les parités : au milieu d'une colonne, sur une arête,
/// sur un coin, de part et d'autre de zéro, et loin.
fn axes() -> Vec<Axe> {
    vec![
        Axe::colonne(0, 0),
        Axe::colonne(-7, 12),
        Axe { x2: 10, z2: 3 },
        Axe { x2: -4, z2: -8 },
        Axe::centre(&boite((100, 0, -40), (103, 0, -38))),
        Axe::colonne(30_000_000, -30_000_000),
    ]
}

/// **Une rangée pas à pas rend le calcul direct, case pour case** : la
/// réciproque est linéaire à coefficients entiers, donc ajouter le pas n'a
/// aucun arrondi à accumuler — sur des rangées longues, loin de l'axe.
#[test]
fn une_rangee_pas_a_pas_rend_le_calcul_direct() {
    let angles: Vec<Angle> = (0..360)
        .step_by(7)
        .map(Angle::degres)
        .chain((1..24).map(|n| Angle::fraction(n * 15, 7).unwrap()))
        .collect();
    for axe in axes() {
        let (cx, cz) = (axe.x2.div_euclid(2), axe.z2.div_euclid(2));
        for a in &angles {
            let r = a.rotation();
            for z in [cz - 40, cz - 1, cz, cz + 3, cz + 77] {
                let x0 = cx - 60;
                for (i, s) in axe.rangee(r, x0, z).take(150).enumerate() {
                    let x = x0 + i as i64;
                    assert_eq!(s, source_directe(axe, r, x, z), "{a:?} {axe:?} ({x}, {z})");
                }
            }
        }
    }
}

/// **Un quart de tour envoie chaque case comme `Transfo::position`** autour
/// du milieu d'une colonne — le chemin des rotations d'un quart, qui ne
/// partage rien avec celui-ci. Sur un coin, chaque centre tombe encore sur
/// un centre : la rotation y est une permutation de cases.
#[test]
fn un_quart_de_tour_tombe_sur_les_cases_de_transfo() {
    for (d, t) in [
        (90, Transfo::Rot90),
        (180, Transfo::Rot180),
        (270, Transfo::Rot270),
    ] {
        let r = Angle::degres(d).rotation();
        for (ax, az) in [(0, 0), (-7, 12), (500, -3)] {
            let axe = Axe::colonne(ax, az);
            for sz in az - 9..=az + 9 {
                for sx in ax - 9..=ax + 9 {
                    let p = t.position([sx, 0, sz], [ax, 0, az]);
                    let s = axe
                        .rangee(r, i64::from(p[0]), i64::from(p[2]))
                        .next()
                        .unwrap();
                    assert_eq!(s, (i64::from(sx), i64::from(sz)), "{t:?} ({sx}, {sz})");
                }
            }
        }
        // Sur un coin (les deux demi-coordonnées paires), une permutation.
        let axe = Axe { x2: 6, z2: -4 };
        let mut vues = BTreeSet::new();
        for z in -12..=8i64 {
            for x in -7..=13i64 {
                vues.insert(axe.rangee(r, x, z).next().unwrap());
            }
        }
        assert_eq!(vues.len(), 21 * 21, "{t:?} : deux cases sur une source");
    }
}

/// Les coins d'une boîte tournée d'un quart sont les coins de la boîte
/// tournée : exactement, en demi-blocs.
#[test]
fn les_coins_tournes_d_un_quart_sont_exacts() {
    let axe = Axe::colonne(10, 20);
    let r = Angle::degres(90).rotation();
    let un = i128::from(UN);
    let coins = axe.coins(r, 12, 14, 20, 21);
    // Boîte (12..=14, 20..=21), en demi-blocs : x ∈ [24, 30], z ∈ [40, 44] ;
    // l'axe en (21, 41). Un quart : (dx, dz) → (−dz, dx).
    let voulus = [(24, 40), (30, 40), (30, 44), (24, 44)].map(|(x, z): (i128, i128)| {
        let (dx, dz) = (x - 21, z - 41);
        ((21 - dz) * un, (41 + dx) * un)
    });
    assert_eq!(coins, voulus);
}

// ── les angles des opérations ───────────────────────────────────────────────

#[test]
fn les_angles_d_un_reseau_et_d_une_torsion() {
    let rot = |v: Vec<Angle>| v.into_iter().map(Angle::rotation).collect::<Vec<_>>();
    let deg = |v: &[i64]| {
        v.iter()
            .map(|&d| Angle::degres(d).rotation())
            .collect::<Vec<_>>()
    };
    // Un tour : 360/N, le dernier ne retombe pas sur l'original.
    assert_eq!(rot(angles_du_reseau(4, 360)), deg(&[90, 180, 270]));
    // Moins d'un tour : le dernier AU BOUT de l'angle.
    assert_eq!(rot(angles_du_reseau(3, 180)), deg(&[90, 180]));
    assert_eq!(rot(angles_du_reseau(2, 90)), deg(&[90]));
    // Dans l'autre sens, les mêmes angles en négatif.
    assert_eq!(rot(angles_du_reseau(3, -180)), deg(&[-90, -180]));
    assert_eq!(rot(angles_du_reseau(4, -360)), deg(&[-90, -180, -270]));
    assert!(angles_du_reseau(1, 360).is_empty());
    assert!(angles_du_reseau(0, 360).is_empty());
    // Un réseau de sept : des septièmes de tour, exacts avant le flottant.
    assert_eq!(
        rot(angles_du_reseau(7, 360))[2],
        Angle::fraction(3 * 360, 7).unwrap().rotation()
    );

    // La torsion : zéro en bas, l'angle en haut.
    let t = rot(angles_de_torsion(5, 90));
    assert_eq!(t.len(), 5);
    assert_eq!(t[0], Angle::degres(0).rotation());
    assert_eq!(t[2], Angle::degres(45).rotation());
    assert_eq!(t[4], Angle::degres(90).rotation());
    assert_eq!(t[1], Angle::fraction(90, 4).unwrap().rotation());
    assert!(angles_de_torsion(1, 90).is_empty());
    assert_eq!(rot(angles_de_torsion(2, -30)), deg(&[0, -30]));
}

// ── le catalogue ────────────────────────────────────────────────────────────

fn construit(op: &str, p: &[(&str, Valeur)]) -> Composee {
    let mut i = Interner::new();
    let mut params = Params::new();
    for (n, v) in p {
        params.poser(n, v.clone());
    }
    match construire(op, &params, &mut i).unwrap() {
        Travail::Composee(c) => c,
        t => panic!("{op} : {t:?}"),
    }
}

/// **Le sens donne le SIGNE de l'angle**, tapé sans casse ni accent ; les
/// bornes se serrent ; les noms qu'on tape en venant d'ailleurs mènent aux
/// trois opérations.
#[test]
fn les_trois_operations_se_construisent_et_le_sens_donne_le_signe() {
    assert_eq!(
        construit(
            "reseau",
            &[
                ("axe", Valeur::Vecteur([1, 2, 3])),
                ("nombre", Valeur::Entier(6)),
                ("angle", Valeur::Entier(120)),
                ("sens", Valeur::texte("Antihoraire")),
            ]
        ),
        Composee::Reseau {
            axe: [1, 2, 3],
            nombre: 6,
            angle: -120
        }
    );
    assert_eq!(
        construit("reseau", &[]),
        Composee::Reseau {
            axe: [0, 0, 0],
            nombre: 4,
            angle: 360
        }
    );
    assert_eq!(
        construit(
            "revolution",
            &[
                ("axe", Valeur::Vecteur([-5, 0, 9])),
                ("angle", Valeur::Entier(180)),
            ]
        ),
        Composee::Revolution {
            axe: [-5, 0, 9],
            angle: 180
        }
    );
    assert_eq!(
        construit(
            "torsion",
            &[
                ("angle", Valeur::Entier(45)),
                ("sens", Valeur::texte("antihoraire"))
            ]
        ),
        Composee::Torsion { angle: -45 }
    );
    // Deux tours, pas un degré de plus : le plafond est une décision de la
    // fiche, qui change exprès et pas par accident.
    assert_eq!(TORSION_MAX, 2 * 360);
    // Les bornes se SERRENT, comme partout dans le catalogue.
    assert_eq!(
        construit("torsion", &[("angle", Valeur::Entier(10_000))]),
        Composee::Torsion {
            angle: TORSION_MAX as i32
        }
    );
    assert_eq!(
        construit("reseau", &[("nombre", Valeur::Entier(1))]),
        Composee::Reseau {
            axe: [0, 0, 0],
            nombre: 2,
            angle: 360
        }
    );
    for (we, id) in [
        ("//array", "reseau"),
        ("//revolve", "revolution"),
        ("//lathe", "revolution"),
        ("//twist", "torsion"),
    ] {
        assert_eq!(descripteur(we).map(|d| d.id), Some(id), "{we}");
    }
}

/// Les mots du sens viennent de l'énumération, et y retournent.
#[test]
fn les_sens_de_rotation_ont_leur_mot_et_leur_signe() {
    assert_eq!(
        SENS_DE_ROTATION.to_vec(),
        SensDeRotation::TOUS.map(SensDeRotation::nom).to_vec()
    );
    for s in SensDeRotation::TOUS {
        assert_eq!(SensDeRotation::depuis_nom(s.nom()), Some(s));
    }
    assert_eq!(SensDeRotation::depuis_nom("trigo"), None);
    assert_eq!(SensDeRotation::Horaire.signe(), 1);
    assert_eq!(SensDeRotation::Antihoraire.signe(), -1);
}

// ── le moteur : le monde ────────────────────────────────────────────────────

/// Deux régions CONTIGUËS de terrain, basses : x ∈ [0, 1024), y ∈ [−64, 0).
fn monde() -> St {
    let t = Terrain {
        side: 32,
        sections: 4,
        ..Terrain::default()
    };
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
    src.put_region(SURFACE, Folder::Region, R1, region_en(&t, 1, 0));
    Staging::new(src, MemorySource::new())
}

fn poser(st: &St, b: BBox, bloc: &str) {
    let mut i = Interner::new();
    let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(i.intern(bloc)));
    appliquer(st, &SURFACE, Folder::Region, &b, &plan, &i).unwrap();
}

fn poser_en(st: &St, c: (i32, i32, i32), bloc: &str) {
    poser(st, BBox::single(BlockPos::new(c.0, c.1, c.2)), bloc);
}

/// Le monde d'une boîte, PAR NOMS.
fn noms(st: &St, b: &BBox) -> BTreeMap<BlockPos, String> {
    let mut i = Interner::new();
    let p = copier(st, &SURFACE, Folder::Region, b, &mut i).unwrap();
    cases(b)
        .into_iter()
        .zip(&p.blocs)
        .map(|(c, s)| (c, i.resolve(*s).unwrap().to_string()))
        .collect()
}

/// Exécute une opération du catalogue ; rend aussi l'interner du travail,
/// le seul où les identifiants du compte rendu ont un sens.
fn faire(
    st: &St,
    sel: &BBox,
    op: &str,
    p: &[(&str, Valeur)],
    o: &Options,
) -> (Result<CompteRendu, Erreur>, Interner) {
    let mut i = Interner::new();
    let mut params = Params::new();
    for (n, v) in p {
        params.poser(n, v.clone());
    }
    let travail = construire(op, &params, &mut i).unwrap();
    let r = executer(&travail, st, &SURFACE, Folder::Region, sel, &mut i, o);
    (r, i)
}

fn reseau(
    st: &St,
    sel: &BBox,
    axe: [i32; 3],
    nombre: i64,
    angle: i64,
    sens: &str,
    o: &Options,
) -> Result<CompteRendu, Erreur> {
    faire(
        st,
        sel,
        "reseau",
        &[
            ("axe", Valeur::Vecteur(axe)),
            ("nombre", Valeur::Entier(nombre)),
            ("angle", Valeur::Entier(angle)),
            ("sens", Valeur::texte(sens)),
        ],
        o,
    )
    .0
}

/// La boîte qui contient la sélection et ses images par ces quarts de tour
/// autour de la colonne de l'axe, plus un bloc tout autour : rien ne doit
/// bouger au-delà.
fn emprise(sel: &BBox, axe: [i32; 3], transfos: &[Transfo]) -> BBox {
    let (mut lo, mut hi) = (sel.min, sel.max);
    for t in transfos {
        for c in [sel.min, sel.max] {
            let p = t.position([c.x, c.y, c.z], axe);
            lo = BlockPos::new(lo.x.min(p[0]), lo.y, lo.z.min(p[2]));
            hi = BlockPos::new(hi.x.max(p[0]), hi.y, hi.z.max(p[2]));
        }
    }
    boite(
        (lo.x - 1, lo.y - 1, lo.z - 1),
        (hi.x + 1, hi.y + 1, hi.z + 1),
    )
}

/// **Ce qu'un réseau d'angles droits doit rendre, calculé à part** : chaque
/// case de la sélection que `dedans` retient, posée sur son image par
/// `Transfo::position` autour de la colonne de l'axe — son air aussi si
/// `avec_air`. L'original reste en place.
fn attendu(
    avant: &BTreeMap<BlockPos, String>,
    sel: &BBox,
    axe: [i32; 3],
    transfos: &[Transfo],
    dedans: &dyn Fn(BlockPos) -> bool,
    avec_air: bool,
) -> BTreeMap<BlockPos, String> {
    let mut apres = avant.clone();
    for t in transfos {
        for c in cases(sel).into_iter().filter(|&c| dedans(c)) {
            let s = &avant[&c];
            if avec_air || s != AIR {
                let p = t.position([c.x, c.y, c.z], axe);
                apres.insert(BlockPos::new(p[0], p[1], p[2]), s.clone());
            }
        }
    }
    apres
}

/// Une sélection de 3 × 2 × 4 à l'est de l'axe, vidée, avec trois repères
/// qui ne se ressemblent pas : tout le reste est de l'air, qui ne doit RIEN
/// écraser à l'arrivée — le terrain y est plein.
fn reperes(st: &St) -> (BBox, [i32; 3]) {
    let sel = boite((126, -60, 118), (128, -59, 121));
    poser(st, sel, AIR);
    poser_en(st, (126, -60, 118), "minecraft:gold_block");
    poser_en(st, (128, -59, 121), "minecraft:diamond_block");
    poser_en(st, (127, -60, 119), "minecraft:emerald_block");
    (sel, [120, 7, 120])
}

/// **Quatre exemplaires sur un tour : chaque repère sur sa case tournée**, et
/// l'air de la sélection n'écrase rien — croisé à `Transfo::position`.
#[test]
fn un_reseau_de_quatre_pose_chaque_bloc_sur_sa_case_tournee() {
    let st = monde();
    let (sel, axe) = reperes(&st);
    let quarts = [Transfo::Rot90, Transfo::Rot180, Transfo::Rot270];
    let zone = emprise(&sel, axe, &quarts);
    let avant = noms(&st, &zone);
    let cr = reseau(&st, &sel, axe, 4, 360, "horaire", &Options::default()).unwrap();
    assert_eq!(cr.extrait, Some([3, 2, 4]));
    assert!(
        cr.sans_regle,
        "aucune règle fournie : l'hôte doit le savoir"
    );
    assert_eq!(
        noms(&st, &zone),
        attendu(&avant, &sel, axe, &quarts, &|_| true, false)
    );
}

/// **Moins d'un tour pose le dernier AU BOUT de l'angle** : trois exemplaires
/// sur un demi-tour, un quart et un demi-tour.
#[test]
fn un_reseau_partiel_pose_le_dernier_au_bout_de_l_angle() {
    let st = monde();
    let (sel, axe) = reperes(&st);
    let voulus = [Transfo::Rot90, Transfo::Rot180];
    let zone = emprise(
        &sel,
        axe,
        &[Transfo::Rot90, Transfo::Rot180, Transfo::Rot270],
    );
    let avant = noms(&st, &zone);
    reseau(&st, &sel, axe, 3, 180, "horaire", &Options::default()).unwrap();
    assert_eq!(
        noms(&st, &zone),
        attendu(&avant, &sel, axe, &voulus, &|_| true, false)
    );
}

/// **Le sens, vu du dessus** : horaire, un quart envoie l'est au sud ;
/// antihoraire, au nord.
#[test]
fn l_antihoraire_tourne_dans_l_autre_sens() {
    let tous = [Transfo::Rot90, Transfo::Rot180, Transfo::Rot270];
    let mut rendus = Vec::new();
    for (sens, t) in [
        ("horaire", Transfo::Rot90),
        ("antihoraire", Transfo::Rot270),
    ] {
        let st = monde();
        let (sel, axe) = reperes(&st);
        let zone = emprise(&sel, axe, &tous);
        let avant = noms(&st, &zone);
        reseau(&st, &sel, axe, 2, 90, sens, &Options::default()).unwrap();
        let apres = noms(&st, &zone);
        assert_eq!(
            apres,
            attendu(&avant, &sel, axe, &[t], &|_| true, false),
            "{sens}"
        );
        rendus.push(apres);
    }
    assert_ne!(rendus[0], rendus[1]);
}

/// La copie d'un réseau, classée par l'angle de la case autour de l'axe :
/// l'exemplaire `k` d'un réseau de `n` sur un tour.
fn exemplaire(c: BlockPos, axe: [i32; 3], n: u32) -> u32 {
    let a = f64::from(c.z - axe[2])
        .atan2(f64::from(c.x - axe[0]))
        .to_degrees()
        .rem_euclid(360.0);
    ((a / (360.0 / f64::from(n))).round() as u32) % n
}

/// **À 45°, rien n'est inventé** : chaque case qui change prend un bloc de la
/// sélection, chaque exemplaire en a à peu près autant que l'original (une
/// rotation libre garde l'aire, au bord près), et chacun tombe là où la
/// rotation l'envoie — ramené de son angle, il retombe sur la sélection.
#[test]
fn a_quarante_cinq_degres_rien_n_est_invente() {
    let st = monde();
    let sel = boite((140, -60, 98), (144, -60, 102)); // 5 × 1 × 5, à 22 blocs
    let axe = [120, 0, 100];
    let motif = [
        "minecraft:gold_block",
        "minecraft:diamond_block",
        "minecraft:bricks",
    ];
    // Le plan vidé : chaque bloc posé change sa case, donc se compte.
    let zone = boite((95, -61, 75), (145, -59, 125));
    poser(&st, boite((95, -60, 75), (145, -60, 125)), AIR);
    for (k, c) in cases(&sel).into_iter().enumerate() {
        poser_en(&st, (c.x, c.y, c.z), motif[k % 3]);
    }
    let avant = noms(&st, &zone);
    reseau(&st, &sel, axe, 8, 360, "horaire", &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    let mut par_exemplaire = [0u32; 8];
    for (c, s) in &apres {
        if avant[c] == *s {
            continue;
        }
        assert!(motif.contains(&s.as_str()), "{c:?} : {s} inventé");
        assert_eq!(
            c.y, -60,
            "{c:?} : une rotation verticale ne change pas de couche"
        );
        let k = exemplaire(*c, axe, 8);
        par_exemplaire[k as usize] += 1;
        // Ramenée de l'angle de son exemplaire, la case retombe sur la
        // sélection, à un bloc près.
        let t = -(45.0 * f64::from(k)).to_radians();
        let (dx, dz) = (f64::from(c.x - axe[0]), f64::from(c.z - axe[2]));
        let (x, z) = (dx * t.cos() - dz * t.sin(), dx * t.sin() + dz * t.cos());
        let (x, z) = (x + f64::from(axe[0]), z + f64::from(axe[2]));
        assert!(
            x > f64::from(sel.min.x) - 1.5
                && x < f64::from(sel.max.x) + 1.5
                && z > f64::from(sel.min.z) - 1.5
                && z < f64::from(sel.max.z) + 1.5,
            "{c:?} (exemplaire {k}) ne vient pas de la sélection"
        );
    }
    assert_eq!(par_exemplaire[0], 0, "l'original ne change pas");
    for (k, &n) in par_exemplaire.iter().enumerate().skip(1) {
        // Les angles droits sont exacts ; les autres gardent l'aire à 25 % près.
        if k % 2 == 0 {
            assert_eq!(n, 25, "exemplaire {k}");
        } else {
            assert!((19..=31).contains(&n), "exemplaire {k} : {n} cases");
        }
    }
}

/// **Un réseau libre se rejoue au bloc près** : deux mondes neufs, la même
/// opération, le même résultat — par noms.
#[test]
fn un_reseau_libre_se_rejoue_au_bloc_pres() {
    let rendu = || {
        let st = monde();
        let sel = boite((140, -60, 98), (144, -59, 102));
        poser(&st, sel, "minecraft:bricks");
        reseau(
            &st,
            &sel,
            [120, 0, 100],
            7,
            300,
            "antihoraire",
            &Options::default(),
        )
        .unwrap();
        noms(&st, &boite((95, -61, 75), (145, -58, 125)))
    };
    assert_eq!(rendu(), rendu());
}

/// Une règle complète pour l'escalier : un quart envoie l'est au sud.
fn regle_escalier(cle: &str, t: Transfo) -> Option<String> {
    let faces = ["east", "south", "west", "north"];
    let f = cle.strip_prefix("minecraft:oak_stairs|facing=")?;
    let i = faces.iter().position(|x| *x == f)?;
    let n = match t {
        Transfo::Rot90 => 1,
        Transfo::Rot180 => 2,
        Transfo::Rot270 => 3,
        _ => return None,
    };
    Some(format!(
        "minecraft:oak_stairs|facing={}",
        faces[(i + n) % 4]
    ))
}

/// **Un état tourne du quart le PLUS PROCHE de l'angle de sa copie** : sur un
/// réseau de huit, 45° tourne déjà l'escalier d'un quart, 315° le ramène.
#[test]
fn les_etats_d_une_copie_tournent_du_quart_le_plus_proche() {
    let st = monde();
    let sel = boite((131, -60, 99), (133, -60, 101)); // 3 × 1 × 3, à 12 blocs
    let axe = [120, 0, 100];
    poser(&st, sel, "minecraft:oak_stairs|facing=east");
    let zone = boite((105, -60, 85), (135, -60, 115));
    let avant = noms(&st, &zone);
    let regle = regle_escalier;
    let o = Options {
        regle: Some(&regle),
        ..Options::default()
    };
    let cr = reseau(&st, &sel, axe, 8, 360, "horaire", &o).unwrap();
    assert!(!cr.sans_regle);
    assert!(
        cr.intacts.is_empty(),
        "la règle connaît tout : {:?}",
        cr.intacts
    );
    let faces = ["east", "south", "west", "north"];
    let mut vus = BTreeSet::new();
    for (c, s) in noms(&st, &zone) {
        if s == avant[&c] {
            continue;
        }
        let k = exemplaire(c, axe, 8);
        let q = Angle::degres(45 * i64::from(k)).quart();
        assert_eq!(
            s,
            format!("minecraft:oak_stairs|facing={}", faces[usize::from(q)]),
            "{c:?}, exemplaire {k}"
        );
        vus.insert(k);
    }
    assert_eq!(vus, (1..8).collect(), "chaque copie a ses escaliers");
}

/// Sans règle, les états restent et l'hôte le sait ; avec une règle qui ne
/// sait rien, ce qu'elle n'a pas tourné est NOMMÉ.
#[test]
fn ce_que_la_regle_ne_sait_pas_tourner_est_nomme() {
    let st = monde();
    let sel = boite((131, -60, 99), (131, -60, 99));
    poser(&st, sel, "minecraft:oak_stairs|facing=east");
    let muette = |_: &str, _: Transfo| None;
    let o = Options {
        regle: Some(&muette),
        ..Options::default()
    };
    let p = [
        ("axe", Valeur::Vecteur([120, 0, 100])),
        ("nombre", Valeur::Entier(4)),
    ];
    let (cr, i) = faire(&st, &sel, "reseau", &p, &o);
    let cr = cr.unwrap();
    assert!(!cr.sans_regle);
    let nommes: Vec<&str> = cr.intacts.iter().map(|&s| i.resolve(s).unwrap()).collect();
    assert_eq!(nommes, ["minecraft:oak_stairs|facing=east"]);
    let (cr, _) = faire(&st, &sel, "reseau", &p, &Options::default());
    assert!(cr.unwrap().sans_regle);
}

/// **Un lasso ne copie que lui** : ce qui est dans la boîte mais hors de la
/// forme ne voyage pas.
#[test]
fn un_reseau_de_lasso_ne_copie_que_le_lasso() {
    let st = monde();
    let (sel, axe) = reperes(&st);
    let mut e = Ensemble::new();
    for c in [(126, -60, 118), (127, -60, 118), (128, -59, 121)] {
        e.inserer(BlockPos::new(c.0, c.1, c.2));
    }
    let quarts = [Transfo::Rot90, Transfo::Rot180, Transfo::Rot270];
    let zone = emprise(&sel, axe, &quarts);
    let avant = noms(&st, &zone);
    let o = Options {
        forme: Forme::cases(e.clone()),
        ..Options::default()
    };
    reseau(&st, &sel, axe, 4, 360, "horaire", &o).unwrap();
    let voulu = attendu(&avant, &sel, axe, &quarts, &|c| e.contient(c), false);
    assert_ne!(
        voulu,
        attendu(&avant, &sel, axe, &quarts, &|_| true, false),
        "l'émeraude est hors du lasso : sans elle, le test ne prouve rien"
    );
    assert_eq!(noms(&st, &zone), voulu);
}

/// **Avec l'air, l'air de la sélection s'écrit à l'arrivée** — et le dehors
/// d'un lasso, jamais : il voyage sous un marqueur que la pose saute. Une
/// règle qui connaît tout est fournie : le marqueur n'est pas un état
/// qu'elle ignore, il ne doit pas apparaître parmi les intacts — ni coûter
/// une table de seize gigaoctets.
#[test]
fn avec_l_air_l_air_de_la_selection_ecrase_son_arrivee() {
    let identite = |cle: &str, _: Transfo| Some(cle.to_string());
    for lasso in [false, true] {
        let st = monde();
        let (sel, axe) = reperes(&st);
        // La colonne de l'est dehors, et un TROU dans une colonne gardée :
        // celui-là voyage dans la carte de la copie, sous le marqueur, et la
        // pose doit le sauter comme le reste.
        let trou = BlockPos::new(126, -59, 119);
        let mut e = Ensemble::new();
        for c in cases(&sel).into_iter().filter(|c| c.x < 128 && *c != trou) {
            e.inserer(c);
        }
        let quarts = [Transfo::Rot90, Transfo::Rot180, Transfo::Rot270];
        // Ses images portent un bloc que rien d'autre n'écrit : ce qui
        // passerait par le trou s'y verrait.
        for t in &quarts {
            let p = t.position([trou.x, trou.y, trou.z], axe);
            poser_en(&st, (p[0], p[1], p[2]), "minecraft:sponge");
        }
        let zone = emprise(&sel, axe, &quarts);
        let avant = noms(&st, &zone);
        let dedans = |c: BlockPos| !lasso || e.contient(c);
        let voulu = attendu(&avant, &sel, axe, &quarts, &dedans, true);
        assert_ne!(voulu, attendu(&avant, &sel, axe, &quarts, &dedans, false));
        let o = Options {
            avec_air: true,
            forme: if lasso {
                Forme::cases(e.clone())
            } else {
                Forme::Boite
            },
            regle: Some(&identite),
            ..Options::default()
        };
        let cr = reseau(&st, &sel, axe, 4, 360, "horaire", &o).unwrap();
        assert!(cr.intacts.is_empty(), "{:?}", cr.intacts);
        assert_eq!(noms(&st, &zone), voulu, "lasso : {lasso}");
    }
}

/// **Avec l'air et un angle libre**, les cases d'arrivée que la rotation ne
/// fait venir de nulle part restent intactes : seul ce qui vient de la
/// sélection s'écrit.
#[test]
fn avec_l_air_un_angle_libre_n_ecrit_que_ce_qui_vient_de_la_selection() {
    let st = monde();
    let sel = boite((140, -60, 98), (144, -60, 102));
    poser(&st, sel, AIR);
    poser_en(&st, (142, -60, 100), "minecraft:gold_block");
    let axe = [120, 0, 100];
    let zone = boite((95, -61, 75), (145, -59, 125));
    let avant = noms(&st, &zone);
    let o = Options {
        avec_air: true,
        ..Options::default()
    };
    reseau(&st, &sel, axe, 8, 360, "horaire", &o).unwrap();
    let apres = noms(&st, &zone);
    let mut airs = 0;
    for (c, s) in &apres {
        if *s == avant[c] {
            continue;
        }
        assert!(s == AIR || s == "minecraft:gold_block", "{c:?} : {s}");
        airs += usize::from(s == AIR);
        let k = exemplaire(*c, axe, 8);
        let t = -(45.0 * f64::from(k)).to_radians();
        let (dx, dz) = (f64::from(c.x - axe[0]), f64::from(c.z - axe[2]));
        let x = dx * t.cos() - dz * t.sin() + f64::from(axe[0]);
        let z = dx * t.sin() + dz * t.cos() + f64::from(axe[2]);
        assert!(
            (138.5..146.5).contains(&x) && (96.5..104.5).contains(&z),
            "{c:?} écrit hors de l'image de la sélection"
        );
    }
    assert!(
        airs > 100,
        "l'air des copies doit écraser le terrain : {airs}"
    );
}

/// **Un seul Ctrl+Z défait le réseau entier** — toutes les copies.
#[test]
fn annuler_defait_tout_le_reseau_et_refaire_le_rend() {
    let st = monde();
    let (sel, axe) = reperes(&st);
    let zone = emprise(
        &sel,
        axe,
        &[Transfo::Rot90, Transfo::Rot180, Transfo::Rot270],
    );
    let avant = noms(&st, &zone);
    let cr = reseau(&st, &sel, axe, 4, 360, "horaire", &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    assert_ne!(apres, avant);
    let mut journal = Journal::new();
    cr.rapport
        .journaliser(&mut journal, "Copies en réseau", "reseau", Vec::new(), 0)
        .unwrap();
    let (e, _) = journal.annuler().unwrap();
    rejouer(&st, e, Sens::Annuler).unwrap();
    assert_eq!(noms(&st, &zone), avant);
    let (e, _) = journal.refaire().unwrap();
    rejouer(&st, e, Sens::Refaire).unwrap();
    assert_eq!(noms(&st, &zone), apres);
}

/// **La deuxième copie refuse : la première est défaite.** Le quart de tour
/// tombe dans r.0.0, le demi-tour dans r.1.0, qui refuse ses écritures.
#[test]
fn une_copie_qui_refuse_defait_celles_d_avant() {
    let st = monde();
    let axe = [500, 0, 100];
    let sel = boite((485, -60, 99), (487, -59, 101)); // 15 blocs à l'ouest
    poser(&st, sel, "minecraft:gold_block");
    let quarts = [Transfo::Rot90, Transfo::Rot180, Transfo::Rot270];
    let p = Transfo::Rot180.position([sel.min.x, 0, 0], axe);
    assert!(p[0] >= 512, "le demi-tour doit tomber dans r.1.0");
    let zone = emprise(&sel, axe, &quarts);
    let avant = noms(&st, &zone);
    let touchees = st.touched();
    st.overlay().tomber_en_panne(Panne {
        region: Some(R1),
        ..Default::default()
    });
    let r = reseau(&st, &sel, axe, 4, 360, "horaire", &Options::default());
    assert!(matches!(r, Err(Erreur::Source(_))), "{r:?}");
    st.overlay().tomber_en_panne(Panne::default());
    assert_eq!(noms(&st, &zone), avant, "la première copie est restée");
    assert_eq!(st.touched(), touchees);
}

/// **Le plafond se vérifie avant de LIRE** : un réseau dont une copie
/// sortirait des coordonnées se refuse sans rien toucher.
#[test]
fn un_reseau_hors_des_coordonnees_se_refuse_sans_rien_toucher() {
    let st = monde();
    let sel = boite((100, -60, 100), (102, -60, 102));
    let r = reseau(
        &st,
        &sel,
        [i32::MAX - 5, 0, 100],
        2,
        360,
        "horaire",
        &Options::default(),
    );
    assert!(matches!(r, Err(Erreur::HorsDesCoordonnees)), "{r:?}");
    assert!(st.touched().is_empty());
}

// ── les coffres ─────────────────────────────────────────────────────────────

/// Un monde peuplé : trois coffres par chunk, chacun NOMMÉ par son chunk.
fn monde_peuple() -> St {
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::peuplee(3)));
    Staging::new(src, MemorySource::new())
}

/// Les coffres d'une boîte qui viennent du chunk `(cx, cz)`.
fn coffres_de(st: &St, b: &BBox, cx: i32, cz: i32) -> Vec<[i32; 3]> {
    let mut i = Interner::new();
    let p = copier(st, &SURFACE, Folder::Region, b, &mut i).unwrap();
    let marque = format!("Coffre {cx}/{cz}#");
    let mut v: Vec<[i32; 3]> = p
        .entites
        .iter()
        .filter(|e| String::from_utf8_lossy(&e.nbt).contains(&marque))
        .map(|e| e.case)
        .collect();
    v.sort();
    v
}

/// **Une copie copie ses coffres** : quatre exemplaires d'angles droits, trois
/// coffres chacun, sur la case où son bloc est arrivé.
#[test]
fn un_reseau_copie_les_coffres_de_chaque_exemplaire() {
    let st = monde_peuple();
    let sel = boite((80, -40, 80), (95, -28, 95)); // le chunk (5, 5)
    let axe = [100, 0, 100];
    let quarts = [Transfo::Rot90, Transfo::Rot180, Transfo::Rot270];
    let zone = emprise(&sel, axe, &quarts);
    let origine = coffres_de(&st, &zone, 5, 5);
    assert_eq!(origine.len(), 3);
    let cr = reseau(&st, &sel, axe, 4, 360, "horaire", &Options::default()).unwrap();
    assert_eq!(cr.entites_copiees, 9);
    let mut voulus: Vec<[i32; 3]> = origine.clone();
    for t in quarts {
        for c in &origine {
            let w = [zone.min.x + c[0], zone.min.y + c[1], zone.min.z + c[2]];
            let p = t.position(w, axe);
            voulus.push([p[0] - zone.min.x, p[1] - zone.min.y, p[2] - zone.min.z]);
        }
    }
    voulus.sort();
    assert_eq!(coffres_de(&st, &zone, 5, 5), voulus);
}

/// **La torsion DÉPLACE** : un coffre ne s'y dédouble pas.
#[test]
fn une_torsion_ne_dedouble_pas_un_coffre() {
    let st = monde_peuple();
    let sel = boite((80, -40, 80), (95, -28, 95));
    let zone = boite((70, -41, 70), (105, -27, 105));
    assert_eq!(coffres_de(&st, &zone, 5, 5).len(), 3);
    let (cr, _) = faire(
        &st,
        &sel,
        "torsion",
        &[("angle", Valeur::Entier(90))],
        &Options::default(),
    );
    assert_eq!(cr.unwrap().entites_copiees, 3);
    assert_eq!(coffres_de(&st, &zone, 5, 5).len(), 3);
}

/// Les colonnes de départ qu'une rotation RELIT, sur une fenêtre d'arrivée —
/// par la rangée, le chemin même des blocs.
fn relues(axe: Axe, r: Rotation, f: &BBox) -> BTreeSet<(i64, i64)> {
    let n = (f.max.x - f.min.x + 1) as usize;
    (f.min.z..=f.max.z)
        .flat_map(|z| axe.rangee(r, i64::from(f.min.x), i64::from(z)).take(n))
        .collect()
}

/// La case où arrive le CENTRE de la colonne `(x, z)`, en flottants : la
/// référence de l'image directe. `None` près d'un bord de case, où un
/// arrondi pourrait départager autrement.
fn arrivee_du_centre(axe: Axe, degres: f64, x: i32, z: i32) -> Option<(i32, i32)> {
    let p = image_du_centre(axe, degres, x, z);
    let loin = |v: f64| (v - v.round()).abs() > 1e-6;
    (loin(p.0) && loin(p.1)).then(|| (p.0.floor() as i32, p.1.floor() as i32))
}

fn image_du_centre(axe: Axe, degres: f64, x: i32, z: i32) -> (f64, f64) {
    let (ax, az) = (axe.x2 as f64 / 2.0, axe.z2 as f64 / 2.0);
    let (dx, dz) = (f64::from(x) + 0.5 - ax, f64::from(z) + 0.5 - az);
    let t = degres.to_radians();
    (
        ax + dx * t.cos() - dz * t.sin(),
        az + dx * t.sin() + dz * t.cos(),
    )
}

/// **Chaque exemplaire a exactement les coffres de l'original**, même celui
/// qui ne RELIT pas la colonne du coffre : le réseau est choisi pour en
/// avoir un — une copie par la réciproque l'y perdrait. Chaque coffre est là
/// où arrive le centre de sa case.
#[test]
fn chaque_exemplaire_a_exactement_ses_coffres() {
    let [cx, cy, cz] = Terrain::case_coffre(5, 5, 0);
    let sel = boite((cx - 1, cy - 1, cz - 1), (cx + 2, cy + 1, cz + 2));
    let colonne = (i64::from(cx), i64::from(cz));
    // L'axe à 15 à 23 blocs à l'ouest : la sélection couvre moins de
    // 17° vu de lui, donc douze exemplaires ne se recouvrent pas.
    let essai = (15..=23).find_map(|d| {
        (-3..=3).find_map(|e| {
            let centre = [cx - d, 0, cz - e];
            let axe = Axe::colonne(centre[0], centre[2]);
            let fenetre = boite(
                (centre[0] - 27, 0, centre[2] - 27),
                (centre[0] + 27, 0, centre[2] + 27),
            );
            (5..=12u32)
                .find(|&n| {
                    angles_du_reseau(n, 360)
                        .into_iter()
                        .any(|a| !relues(axe, a.rotation(), &fenetre).contains(&colonne))
                })
                .map(|n| (centre, axe, n))
        })
    });
    let (centre, axe, nombre) =
        essai.expect("aucun réseau n'oublie la colonne du coffre : le test ne prouverait rien");
    let st = monde_peuple();
    let zone = boite(
        (centre[0] - 28, cy - 1, centre[2] - 28),
        (centre[0] + 28, cy + 1, centre[2] + 28),
    );
    let cr = reseau(
        &st,
        &sel,
        centre,
        i64::from(nombre),
        360,
        "horaire",
        &Options::default(),
    )
    .unwrap();
    assert_eq!(cr.entites_copiees, nombre as usize - 1);
    let mut voulus: Vec<[i32; 3]> = (0..nombre)
        .map(|k| {
            let a = 360.0 * f64::from(k) / f64::from(nombre);
            let (x, z) = arrivee_du_centre(axe, a, cx, cz).expect("loin d'un bord");
            [x - zone.min.x, cy - zone.min.y, z - zone.min.z]
        })
        .collect();
    voulus.sort();
    assert_eq!(coffres_de(&st, &zone, 5, 5), voulus);
}

/// **Deux centres dans la même case : le second coffre prend la case libre
/// la plus proche**, et aucun n'écrase l'autre. Le second coffre vient de
/// `//stack`, contenu compris ; l'angle et l'axe sont choisis pour que les
/// deux centres tombent ensemble.
#[test]
fn deux_coffres_sur_une_case_ne_s_ecrasent_pas() {
    let st = monde_peuple();
    let [cx, cy, cz] = Terrain::case_coffre(5, 5, 0);
    let (cr, _) = faire(
        &st,
        &BBox::single(BlockPos::new(cx, cy, cz)),
        "empiler",
        &[],
        &Options::default(),
    );
    cr.unwrap();
    let paire = boite((cx, cy, cz), (cx + 1, cy, cz));
    assert_eq!(coffres_de(&st, &paire, 5, 5).len(), 2);
    // L'ordre où le moteur les place : celui de l'extrait.
    let mut i = Interner::new();
    let ordre: Vec<i32> = copier(&st, &SURFACE, Folder::Region, &paire, &mut i)
        .unwrap()
        .entites
        .iter()
        .map(|e| cx + e.case[0])
        .collect();
    assert_eq!(ordre.len(), 2);

    // Le plus proche des huit voisins, en flottants, départagé par (dz, dx).
    let voisin = |p: (f64, f64), base: (i32, i32)| -> Option<(i32, i32)> {
        let mut v: Vec<(f64, i32, i32)> = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
            .filter(|&d| d != (0, 0))
            .map(|(dx, dz)| {
                let (mx, mz) = (f64::from(base.0 + dx) + 0.5, f64::from(base.1 + dz) + 0.5);
                ((p.0 - mx).powi(2) + (p.1 - mz).powi(2), dz, dx)
            })
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        // Une égalité à l'arrondi près se départagerait autrement.
        ((v[1].0 - v[0].0).abs() > 1e-9).then(|| (base.0 + v[0].2, base.1 + v[0].1))
    };
    let essai = (30..=60).find_map(|a| {
        (6..=12).find_map(|ox| {
            (-3..=3).find_map(|oz| {
                let centre = [cx - ox, 0, cz - oz];
                let axe = Axe::colonne(centre[0], centre[2]);
                let premier = arrivee_du_centre(axe, f64::from(a), ordre[0], cz)?;
                let second = arrivee_du_centre(axe, f64::from(a), ordre[1], cz)?;
                if premier != second {
                    return None;
                }
                let p = image_du_centre(axe, f64::from(a), ordre[1], cz);
                Some((centre, a, premier, voisin(p, premier)?))
            })
        })
    });
    let (centre, angle, base, deplace) =
        essai.expect("aucun angle ne fait tomber les deux centres dans une case");
    let zone = boite((centre[0] - 16, cy, cz - 16), (centre[0] + 16, cy, cz + 16));
    let cr = reseau(
        &st,
        &paire,
        centre,
        2,
        i64::from(angle),
        "horaire",
        &Options::default(),
    )
    .unwrap();
    assert_eq!(cr.entites_copiees, 2);
    let rel = |(x, z): (i32, i32)| [x - zone.min.x, 0, z - zone.min.z];
    let mut voulus = vec![rel((cx, cz)), rel((cx + 1, cz)), rel(base), rel(deplace)];
    voulus.sort();
    assert_eq!(coffres_de(&st, &zone, 5, 5), voulus);
}

/// **Un coffre que la rotation ne relit pas arrive quand même** — une fois.
/// La torsion efface avant de reposer : par la réciproque seule, ce coffre
/// partait avec son contenu. La sélection et l'angle sont choisis pour que
/// la couche du haut, qui tourne de tout l'angle, ne relise pas sa colonne.
#[test]
fn un_coffre_que_la_rotation_ne_relit_pas_arrive_quand_meme() {
    let [cx, cy, cz] = Terrain::case_coffre(5, 5, 0);
    // Le coffre loin du centre de la sélection : près de l'axe, les quatre
    // cases voisines de l'axe sont toujours relues.
    let cotes = [(0, 6), (6, 0), (1, 7), (7, 1), (0, 9), (9, 0)];
    let marges: Vec<(i32, i32, i32, i32)> = cotes
        .iter()
        .flat_map(|&(o, e)| cotes.iter().map(move |&(n, s)| (o, e, n, s)))
        .collect();
    let fenetre = boite((cx - 16, 0, cz - 16), (cx + 16, 0, cz + 16));
    let essai = (1..=89i64).find_map(|a| {
        marges.iter().find_map(|&(o, e, n, s)| {
            let sel = boite((cx - o, cy - 1, cz - n), (cx + e, cy, cz + s));
            let axe = Axe::centre(&sel);
            let oublie = !relues(axe, Angle::degres(a).rotation(), &fenetre)
                .contains(&(i64::from(cx), i64::from(cz)));
            let ou = arrivee_du_centre(axe, a as f64, cx, cz)?;
            oublie.then_some((sel, a, ou))
        })
    });
    let (sel, angle, (ox, oz)) =
        essai.expect("aucune torsion n'oublie le coffre : le test ne prouverait rien");
    let st = monde_peuple();
    let zone = boite((cx - 16, cy - 1, cz - 16), (cx + 16, cy, cz + 16));
    assert_eq!(coffres_de(&st, &zone, 5, 5).len(), 1);
    let cr = torsion(&st, &sel, angle, &Options::default()).unwrap();
    assert_eq!(cr.entites_copiees, 1);
    assert_eq!(
        coffres_de(&st, &zone, 5, 5),
        vec![[ox - zone.min.x, cy - zone.min.y, oz - zone.min.z]]
    );
}

// ── la torsion ──────────────────────────────────────────────────────────────

fn torsion(st: &St, sel: &BBox, angle: i64, o: &Options) -> Result<CompteRendu, Erreur> {
    faire(st, sel, "torsion", &[("angle", Valeur::Entier(angle))], o).0
}

/// **La couche du bas reste, celle du haut tourne d'un quart EXACT** autour
/// du centre ; entre les deux, rien n'est inventé, et l'air de l'extrait
/// n'écrase pas le terrain où il tombe.
#[test]
fn une_torsion_tourne_le_haut_d_un_quart_et_laisse_le_bas() {
    let st = monde();
    let sel = boite((200, -60, 200), (204, -56, 204)); // 5 × 5 × 5
    poser(&st, sel, AIR);
    let pierres = [
        "minecraft:gold_block",
        "minecraft:diamond_block",
        "minecraft:bricks",
    ];
    for (k, c) in [(200, 200), (203, 201), (204, 204), (201, 203)]
        .into_iter()
        .enumerate()
    {
        for y in -60..=-56 {
            poser_en(&st, (c.0, y, c.1), pierres[(k + (y + 60) as usize) % 3]);
        }
    }
    let zone = boite((196, -61, 196), (208, -55, 208));
    let avant = noms(&st, &zone);
    torsion(&st, &sel, 90, &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    let centre = [202, 0, 202];
    for c in cases(&sel) {
        if c.y == -60 {
            assert_eq!(apres[&c], avant[&c], "{c:?} : le bas reste");
        }
        if c.y == -56 {
            let p = Transfo::Rot90.position([c.x, c.y, c.z], centre);
            let p = BlockPos::new(p[0], p[1], p[2]);
            assert_eq!(
                apres[&p], avant[&c],
                "{c:?} → {p:?} : le haut tourne d'un quart"
            );
        }
    }
    for (c, s) in &apres {
        if s != &avant[c] {
            assert!(
                *s == AIR || pierres.contains(&s.as_str()),
                "{c:?} : {s} inventé"
            );
        }
        if !sel.contains(*c) {
            // Hors de la sélection, seule une pierre peut arriver : l'air de
            // l'extrait n'y écrase rien.
            assert!(
                s == &avant[c] || pierres.contains(&s.as_str()),
                "{c:?} : {s}"
            );
        }
    }
}

/// Une torsion dans l'autre sens, et d'un demi-tour : le haut est le demi-tour
/// exact, quel que soit le sens.
#[test]
fn une_torsion_d_un_demi_tour_rend_le_haut_retourne() {
    for sens in ["horaire", "antihoraire"] {
        let st = monde();
        let sel = boite((200, -60, 200), (204, -57, 204));
        poser(&st, sel, AIR);
        poser_en(&st, (200, -57, 201), "minecraft:gold_block");
        poser_en(&st, (204, -60, 203), "minecraft:diamond_block");
        let zone = boite((196, -61, 196), (208, -56, 208));
        let avant = noms(&st, &zone);
        let (cr, _) = faire(
            &st,
            &sel,
            "torsion",
            &[
                ("angle", Valeur::Entier(180)),
                ("sens", Valeur::texte(sens)),
            ],
            &Options::default(),
        );
        cr.unwrap();
        // Les couches du milieu sont vides : rien d'autre ne bouge, dedans
        // comme autour.
        let mut voulu = avant.clone();
        voulu.insert(BlockPos::new(200, -57, 201), AIR.into());
        voulu.insert(BlockPos::new(204, -57, 203), "minecraft:gold_block".into());
        assert_eq!(noms(&st, &zone), voulu, "{sens}");
    }
}

/// **Une seule couche ne se tord pas** : refusé avant de lire, en disant quoi
/// faire à la place.
#[test]
fn une_torsion_d_une_seule_couche_se_refuse() {
    let st = monde();
    let sel = boite((200, -60, 200), (204, -60, 204));
    let r = torsion(&st, &sel, 90, &Options::default());
    match r {
        Err(
            e @ Erreur::Refus {
                operation: "Torsion",
                ..
            },
        ) => {
            assert!(e.to_string().contains("au moins deux"), "{e}");
        }
        r => panic!("{r:?}"),
    }
    assert!(st.touched().is_empty());
}

/// **La pose refuse APRÈS l'effacement** : la sélection effacée est rendue.
/// Au bout de r.0.0, les coins tordus débordent dans r.1.0, qui refuse ses
/// écritures — la garde, elle, n'écrit rien et passe.
#[test]
fn une_torsion_dont_la_pose_refuse_rend_le_build() {
    let st = monde();
    let sel = boite((503, -60, 100), (511, -56, 108)); // 9 × 5 × 9
    poser(&st, sel, "minecraft:bricks");
    poser_en(&st, (511, -56, 108), "minecraft:gold_block");
    let zone = boite((498, -61, 95), (516, -55, 113));
    let avant = noms(&st, &zone);
    let touchees = st.touched();
    st.overlay().tomber_en_panne(Panne {
        region: Some(R1),
        ..Default::default()
    });
    let r = torsion(&st, &sel, 90, &Options::default());
    assert!(matches!(r, Err(Erreur::Source(_))), "{r:?}");
    st.overlay().tomber_en_panne(Panne::default());
    assert_eq!(noms(&st, &zone), avant, "la sélection effacée est restée");
    assert_eq!(st.touched(), touchees);
}

/// **Un seul Ctrl+Z défait la torsion** — effacer et reposer.
#[test]
fn annuler_defait_la_torsion_et_refaire_la_rend() {
    let st = monde();
    let sel = boite((200, -60, 200), (204, -56, 204));
    poser_en(&st, (200, -56, 200), "minecraft:gold_block");
    let zone = boite((196, -61, 196), (208, -55, 208));
    let avant = noms(&st, &zone);
    let cr = torsion(&st, &sel, 60, &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    assert_ne!(apres, avant);
    let mut journal = Journal::new();
    cr.rapport
        .journaliser(&mut journal, "Torsion", "torsion", Vec::new(), 0)
        .unwrap();
    let (e, _) = journal.annuler().unwrap();
    rejouer(&st, e, Sens::Annuler).unwrap();
    assert_eq!(noms(&st, &zone), avant);
    let (e, _) = journal.refaire().unwrap();
    rejouer(&st, e, Sens::Refaire).unwrap();
    assert_eq!(noms(&st, &zone), apres);
}

/// **Tordre un lasso ne tord que lui** : la boîte hors de la forme n'est ni
/// effacée ni écrasée.
#[test]
fn une_torsion_de_lasso_ne_tord_que_lui() {
    let st = monde();
    let sel = boite((200, -60, 200), (204, -56, 204));
    poser(&st, sel, "minecraft:bricks");
    let mut e = Ensemble::new();
    for y in -60..=-56 {
        e.inserer(BlockPos::new(202, y, 200));
    }
    poser(
        &st,
        boite((202, -60, 200), (202, -56, 200)),
        "minecraft:gold_block",
    );
    let zone = boite((196, -61, 196), (208, -55, 208));
    let avant = noms(&st, &zone);
    let o = Options {
        forme: Forme::cases(e.clone()),
        ..Options::default()
    };
    torsion(&st, &sel, 90, &o).unwrap();
    let apres = noms(&st, &zone);
    for c in cases(&sel).into_iter().filter(|c| !e.contient(*c)) {
        // Le terrain de la boîte hors du lasso : intact, sauf là où l'or
        // tordu est arrivé.
        assert!(
            apres[&c] == avant[&c] || apres[&c] == "minecraft:gold_block",
            "{c:?} : {}",
            apres[&c]
        );
    }
    // Le haut a tourné d'un quart : la colonne nord monte vers l'est.
    assert_eq!(apres[&BlockPos::new(204, -56, 202)], "minecraft:gold_block");
    assert_eq!(apres[&BlockPos::new(202, -56, 200)], AIR);
    assert_eq!(apres[&BlockPos::new(202, -60, 200)], "minecraft:gold_block");
}

// ── la révolution ───────────────────────────────────────────────────────────

fn revolution(
    st: &St,
    sel: &BBox,
    axe: [i32; 3],
    angle: i64,
    sens: &str,
    o: &Options,
) -> Result<CompteRendu, Erreur> {
    faire(
        st,
        sel,
        "revolution",
        &[
            ("axe", Valeur::Vecteur(axe)),
            ("angle", Valeur::Entier(angle)),
            ("sens", Valeur::texte(sens)),
        ],
        o,
    )
    .0
}

/// **Chaque rayon du profil sur son cercle** : la colonne prend le bloc du
/// profil à SA distance de l'axe, arrondie au bloc — par la racine de la
/// bibliothèque, pas par le calcul entier de l'opération.
#[test]
fn une_revolution_pose_chaque_rayon_sur_son_cercle() {
    let st = monde();
    let zone = boite((290, -61, 90), (310, -57, 110));
    poser(&st, zone, AIR);
    let sel = boite((302, -60, 100), (305, -58, 100)); // un profil de côté
    poser_en(&st, (302, -60, 100), "minecraft:gold_block");
    poser_en(&st, (305, -60, 100), "minecraft:diamond_block");
    poser_en(&st, (304, -59, 100), "minecraft:emerald_block");
    let axe = [300, 0, 100];
    let avant = noms(&st, &zone);
    let cr = revolution(&st, &sel, axe, 360, "horaire", &Options::default()).unwrap();
    assert_eq!(cr.extrait, Some([4, 3, 1]));
    let mut voulu = avant.clone();
    for c in cases(&zone) {
        let (dx, dz) = (f64::from(c.x - axe[0]), f64::from(c.z - axe[2]));
        let r = (dx * dx + dz * dz).sqrt().round() as i64;
        let bloc = match (c.y, r) {
            (-60, 2) => "minecraft:gold_block",
            (-60, 5) => "minecraft:diamond_block",
            (-59, 4) => "minecraft:emerald_block",
            _ => continue,
        };
        voulu.insert(c, bloc.to_string());
    }
    assert_eq!(noms(&st, &zone), voulu);
}

/// **Un état tourne avec sa colonne** : un escalier qui regarde l'est à l'est
/// de l'axe regarde le sud au sud, l'ouest à l'ouest — du quart le plus
/// proche de l'angle entre son profil et la colonne, calculé ici par l'arc
/// tangente de la bibliothèque (aucune case de ce cercle n'est à 45° pile).
#[test]
fn une_revolution_tourne_les_etats_avec_la_colonne() {
    let st = monde();
    let zone = boite((292, -60, 92), (308, -60, 108));
    poser(&st, zone, AIR);
    let sel = boite((305, -60, 100), (305, -60, 100));
    poser(&st, sel, "minecraft:oak_stairs|facing=east");
    let axe = [300, 0, 100];
    let regle = regle_escalier;
    let o = Options {
        regle: Some(&regle),
        ..Options::default()
    };
    revolution(&st, &sel, axe, 360, "horaire", &o).unwrap();
    let faces = ["east", "south", "west", "north"];
    let mut poses = 0;
    for (c, s) in noms(&st, &zone) {
        let (dx, dz) = (c.x - axe[0], c.z - axe[2]);
        if ((f64::from(dx * dx + dz * dz)).sqrt().round() as i64) != 5 {
            assert_eq!(s, AIR, "{c:?}");
            continue;
        }
        let a = f64::from(dz)
            .atan2(f64::from(dx))
            .to_degrees()
            .rem_euclid(360.0);
        let q = (((a + 45.0) / 90.0).floor() as usize) % 4;
        assert_eq!(
            s,
            format!("minecraft:oak_stairs|facing={}", faces[q]),
            "{c:?}"
        );
        poses += 1;
    }
    assert!(poses >= 28, "{poses} colonnes sur le cercle de rayon 5");
}

/// **Un demi-tour ne balaie qu'un côté** : depuis le profil, à l'est, le sens
/// horaire passe par le SUD ; l'antihoraire, par le nord. Le diamètre est des
/// deux.
#[test]
fn une_demi_revolution_ne_balaie_qu_un_cote() {
    for (sens, signe) in [("horaire", 1), ("antihoraire", -1)] {
        let st = monde();
        let zone = boite((292, -60, 92), (308, -60, 108));
        poser(&st, zone, AIR);
        let sel = boite((305, -60, 100), (305, -60, 100));
        poser(&st, sel, "minecraft:gold_block");
        let axe = [300, 0, 100];
        revolution(&st, &sel, axe, 180, sens, &Options::default()).unwrap();
        let apres = noms(&st, &zone);
        // Le cercle de rayon 5, du côté balayé — le diamètre compris : ses
        // deux bouts sont le début et la fin du balayage.
        let voulus: BTreeSet<BlockPos> = cases(&zone)
            .into_iter()
            .filter(|c| {
                let (dx, dz) = (i64::from(c.x - axe[0]), i64::from(c.z - axe[2]));
                rayon_arrondi(dx, dz) == 5 && dz * signe >= 0
            })
            .collect();
        let poses: BTreeSet<BlockPos> = apres
            .iter()
            .filter(|(_, s)| *s != AIR)
            .map(|(c, _)| *c)
            .collect();
        assert_eq!(poses, voulus, "{sens}");
        assert_eq!(
            voulus.len(),
            15,
            "treize colonnes d'un côté, et le diamètre"
        );
    }
}

/// **Un axe loin du profil se refuse avant de lire** : l'axe par défaut est à
/// l'origine du monde, et un profil à cent mille blocs ferait balayer des
/// dizaines de milliards de colonnes avant que la boîte se refuse.
#[test]
fn une_revolution_autour_d_un_axe_lointain_se_refuse_d_abord() {
    let st = monde();
    let sel = boite((300, -60, 100), (305, -58, 100));
    let r = revolution(
        &st,
        &sel,
        [100_000, 0, 100_000],
        360,
        "horaire",
        &Options::default(),
    );
    assert!(matches!(r, Err(Erreur::TropGros { .. })), "{r:?}");
    assert!(st.touched().is_empty());
}

/// **Un secteur étroit ne paie que son secteur.** À 1 500 blocs de l'axe, le
/// disque entier pèserait 3 001² × 64 × 4 octets — plus que le plafond, et
/// le tour complet se REFUSE ; dix degrés n'en demandent qu'une boîte de
/// 1 502 × 264 colonnes, et se font. Les colonnes posées sont celles du
/// cercle, dans le secteur — par la racine et l'arc tangente de la
/// bibliothèque, pas par le calcul entier de l'opération.
#[test]
fn un_secteur_etroit_ne_se_refuse_pas_pour_le_disque_entier() {
    let st = monde();
    let sel = boite((1000, -64, 10), (1000, -1, 10));
    poser(&st, sel, "minecraft:bricks");
    let axe = [-500, 0, 10];
    let tout = revolution(&st, &sel, axe, 360, "horaire", &Options::default());
    assert!(matches!(tout, Err(Erreur::TropGros { .. })), "{tout:?}");
    let cr = revolution(&st, &sel, axe, 10, "horaire", &Options::default()).unwrap();
    assert_eq!(cr.extrait, Some([1, 64, 1]));
    let zone = boite((970, -64, 9), (1001, -64, 275));
    let voulus: BTreeSet<BlockPos> = cases(&zone)
        .into_iter()
        .filter(|c| {
            let (dx, dz) = (i64::from(c.x - axe[0]), i64::from(c.z - axe[2]));
            let a = (dz as f64).atan2(dx as f64).to_degrees();
            rayon_arrondi(dx, dz) == 1500 && (0.0..=10.0).contains(&a)
        })
        .collect();
    let poses: BTreeSet<BlockPos> = noms(&st, &zone)
        .into_iter()
        .filter(|(_, s)| s == "minecraft:bricks")
        .map(|(c, _)| c)
        .collect();
    assert_eq!(poses, voulus);
    assert!(poses.len() > 250, "{} colonnes sur l'arc", poses.len());
}

/// **Les coffres du profil se répètent** sur chaque colonne qui prend leur
/// bloc.
#[test]
fn une_revolution_repete_les_coffres_du_profil() {
    let st = monde_peuple();
    // Le premier coffre du chunk (5, 5) est en (81, −30, 82) ; l'axe à quatre
    // blocs à l'ouest, sur sa rangée.
    let [x, y, z] = Terrain::case_coffre(5, 5, 0);
    let sel = boite((x, y, z), (x, y, z));
    let axe = [x - 4, 0, z];
    let zone = boite((x - 9, y, z - 5), (x + 1, y, z + 5));
    let (cr, _) = faire(
        &st,
        &sel,
        "revolution",
        &[("axe", Valeur::Vecteur(axe))],
        &Options::default(),
    );
    let cr = cr.unwrap();
    let coffres = coffres_de(&st, &zone, 5, 5);
    // Le cercle de rayon arrondi 4 : chaque colonne a son coffre.
    let cercle = cases(&zone)
        .into_iter()
        .filter(|c| rayon_arrondi(i64::from(c.x - axe[0]), i64::from(c.z - axe[2])) == 4)
        .count();
    assert_eq!(cr.entites_copiees, cercle);
    assert_eq!(coffres.len(), cercle);
}

// ── les bornes : ce qu'une opération annonce est ce qu'elle a écrit ────────

/// Les colonnes (x0, x1, z0, z1) des cases qui ont changé entre deux relevés.
fn colonnes_changees(
    avant: &BTreeMap<BlockPos, String>,
    apres: &BTreeMap<BlockPos, String>,
) -> (i32, i32, i32, i32) {
    let mut b = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for (c, s) in apres {
        if avant[c] != *s {
            b = (b.0.min(c.x), b.1.max(c.x), b.2.min(c.z), b.3.max(c.z));
        }
    }
    b
}

fn colonnes_de(b: BBox) -> (i32, i32, i32, i32) {
    (b.min.x, b.max.x, b.min.z, b.max.z)
}

/// **Les bornes d'un réseau sont celles de ce qu'il a posé** — pas la
/// sélection entière tournée : l'instantané d'annulation et le remaillage
/// s'y fient (invariant n° 8), et trois repères dans une boîte d'air ne
/// doivent pas faire relire huit boîtes.
#[test]
fn les_bornes_d_un_reseau_sont_celles_de_ce_qu_il_pose() {
    let st = monde();
    let (sel, axe) = reperes(&st);
    let zone = boite((100, -61, 100), (140, -58, 140));
    let avant = noms(&st, &zone);
    let cr = reseau(&st, &sel, axe, 8, 360, "horaire", &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    let b = cr.rapport.bornes.expect("le réseau a écrit");
    assert_eq!(colonnes_de(b), colonnes_changees(&avant, &apres));
}

/// **Une colonne qui ne porte que du vide ne compte pas dans les bornes** :
/// le réseau la saute, elle n'arrive nulle part. Un repère au milieu d'une
/// sélection de cinq sur quatre, une copie : une colonne écrite, et des
/// bornes d'une colonne — pas la boîte tournée de toute la sélection.
#[test]
fn une_colonne_vide_ne_compte_pas_dans_les_bornes_d_un_reseau() {
    let st = monde();
    let sel = boite((126, -60, 118), (130, -59, 121));
    poser(&st, sel, AIR);
    poser_en(&st, (128, -60, 119), "minecraft:gold_block");
    let zone = boite((100, -61, 100), (140, -58, 140));
    let avant = noms(&st, &zone);
    let cr = reseau(
        &st,
        &sel,
        [120, 7, 120],
        2,
        180,
        "horaire",
        &Options::default(),
    )
    .unwrap();
    let apres = noms(&st, &zone);
    let b = cr.rapport.bornes.expect("le réseau a écrit");
    let changees = colonnes_changees(&avant, &apres);
    assert_eq!(
        (changees.0, changees.2),
        (changees.1, changees.3),
        "une colonne"
    );
    assert_eq!(colonnes_de(b), changees);
}

/// **Une copie qui ne reçoit rien n'arrête pas le réseau.** Un bloc seul, à
/// cinq colonnes de l'axe : à 45°, l'image de son centre tombe presque sur un
/// COIN de quatre cases, et aucune ne le tire — un bloc de départ peut ne
/// servir à personne, c'est le prix d'une rotation libre. La copie à 90°, elle,
/// tombe juste, et doit être posée quand même. Le test EXIGE que la copie à
/// 45° soit vide : sans elle, il ne couvrirait plus rien, sans le dire.
#[test]
fn une_copie_qui_ne_recoit_rien_n_arrete_pas_le_reseau() {
    let st = monde();
    let zone = boite((110, -61, 110), (130, -59, 130));
    poser(&st, boite((110, -60, 110), (130, -60, 130)), AIR);
    let sel = boite((125, -60, 120), (125, -60, 120));
    poser(&st, sel, "minecraft:gold_block");
    let avant = noms(&st, &zone);
    reseau(
        &st,
        &sel,
        [120, 0, 120],
        3,
        90,
        "horaire",
        &Options::default(),
    )
    .unwrap();
    let apres = noms(&st, &zone);
    let changees: Vec<(BlockPos, &str)> = apres
        .iter()
        .filter(|(c, s)| avant[*c] != **s)
        .map(|(c, s)| (*c, s.as_str()))
        .collect();
    // L'est va au sud : (5, 0) devient (0, 5), et rien d'autre ne change.
    assert_eq!(
        changees,
        [(BlockPos::new(120, -60, 125), "minecraft:gold_block")]
    );
}

/// **Les bornes d'une révolution ne s'étirent pas jusqu'à l'axe** quand le
/// profil n'y touche pas : trente degrés d'un profil à vingt blocs, c'est un
/// arc, pas un quartier. L'arc part du profil, qui se repose sur lui-même —
/// il est dans les bornes sans rien changer.
#[test]
fn les_bornes_d_une_revolution_sont_celles_de_son_arc() {
    let st = monde();
    let sel = boite((320, -60, 200), (322, -60, 200));
    poser(&st, sel, "minecraft:gold_block");
    let zone = boite((295, -61, 175), (325, -59, 225));
    let avant = noms(&st, &zone);
    let cr = revolution(&st, &sel, [300, 0, 200], 30, "horaire", &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    let b = cr.rapport.bornes.expect("la révolution a écrit");
    let (x0, x1, z0, z1) = colonnes_changees(&avant, &apres);
    assert!(x0 >= 316, "l'arc commence loin de l'axe : {x0}");
    let voulu = (x0.min(320), x1.max(322), z0.min(200), z1.max(200));
    assert_eq!(colonnes_de(b), voulu);
}

/// **Les bornes d'une torsion : la sélection qu'elle efface, et ce qu'elle
/// pose** — pas l'union des enveloppes de chaque couche tournée.
#[test]
fn les_bornes_d_une_torsion_sont_sa_selection_et_ce_qu_elle_pose() {
    let st = monde();
    let sel = boite((200, -60, 200), (204, -56, 204));
    poser(&st, sel, AIR);
    for (x, z) in [(200, 200), (204, 201), (203, 204)] {
        poser(&st, boite((x, -60, z), (x, -56, z)), "minecraft:bricks");
    }
    let zone = boite((194, -61, 194), (210, -55, 210));
    let avant = noms(&st, &zone);
    let cr = torsion(&st, &sel, 90, &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    let (x0, x1, z0, z1) = colonnes_changees(&avant, &apres);
    let voulu = (x0.min(200), x1.max(204), z0.min(200), z1.max(204));
    assert_eq!(colonnes_de(cr.rapport.bornes.unwrap()), voulu);
}

// ── refuser avant de lire : ce que la sélection contient n'y change rien ───

/// **Le refus ne dépend pas de ce que la sélection contient — il passe avant
/// de la lire.** Une sélection d'air qui sortirait des coordonnées se refuse
/// comme une pleine, pour les trois opérations ; lue d'abord, elle ne
/// poserait rien, et l'opération « réussirait » sur un geste impossible.
#[test]
fn les_trois_operations_se_refusent_avant_de_lire() {
    // Le réseau : une copie au-delà des entiers.
    let st = monde();
    let sel = boite((100, -60, 100), (102, -60, 102));
    poser(&st, sel, AIR);
    let r = reseau(
        &st,
        &sel,
        [i32::MAX - 5, 0, 100],
        2,
        360,
        "horaire",
        &Options::default(),
    );
    assert!(
        matches!(r, Err(Erreur::HorsDesCoordonnees)),
        "réseau : {r:?}"
    );

    // La torsion : au bord des entiers, la couche du milieu en sort.
    let st = monde();
    let sel = boite((i32::MAX - 4, -60, 100), (i32::MAX, -58, 104));
    let r = torsion(&st, &sel, 90, &Options::default());
    assert!(
        matches!(r, Err(Erreur::HorsDesCoordonnees)),
        "torsion : {r:?}"
    );

    // La révolution : le disque d'un profil à 1 399 blocs dépasse le
    // plafond ; celui de son coin le plus PROCHE, à 1 395, le tiendrait.
    let st = monde();
    let sel = boite((995, -64, 10), (999, -1, 10));
    poser(&st, sel, AIR);
    let r = revolution(
        &st,
        &sel,
        [-400, 0, 10],
        360,
        "horaire",
        &Options::default(),
    );
    assert!(
        matches!(r, Err(Erreur::TropGros { .. })),
        "révolution : {r:?}"
    );
}

/// **Une torsion dont l'arrivée tomberait sur du terrain jamais généré se
/// refuse AVANT d'effacer** : au coin du monde, la couche tournée déborde
/// vers des chunks qui n'existent pas. Effacer d'abord perdrait ce qui ne
/// pourrait pas y arriver.
///
/// « Défait » ne se distingue pas de « jamais écrit » sur le monde d'après :
/// l'effacement défait rend les mêmes octets. Donc AUCUNE écriture ne
/// passe : un effacement tenté avant la garde échouerait sur la panne, et
/// le refus ne parlerait plus du terrain.
#[test]
fn une_torsion_qui_n_aurait_pas_ou_arriver_ne_touche_a_rien() {
    let st = monde();
    let sel = boite((0, -60, 0), (8, -58, 8));
    let avant = noms(&st, &sel);
    assert!(avant.values().any(|s| s != AIR), "du terrain à tordre");
    st.overlay().tomber_en_panne(Panne {
        budget: Some(0),
        ..Default::default()
    });
    let r = torsion(&st, &sel, 90, &Options::default());
    st.overlay().tomber_en_panne(Panne::default());
    let e = r.expect_err("le coin du monde n'a pas de voisin au nord-ouest");
    assert!(e.to_string().contains("jamais générés"), "{e}");
    assert_eq!(noms(&st, &sel), avant);
    assert!(st.touched().is_empty(), "rien n'a été écrit");
}

/// **Une torsion de l'air ne fait rien, et ne se refuse pas** : sans l'air,
/// rien ne part, donc rien n'arrive.
#[test]
fn une_torsion_de_l_air_ne_fait_rien() {
    let st = monde();
    let zone = boite((295, -61, 295), (309, -56, 309));
    let sel = boite((300, -60, 300), (304, -57, 304));
    poser(&st, sel, AIR);
    let avant = noms(&st, &zone);
    let cr = torsion(&st, &sel, 45, &Options::default()).unwrap();
    assert_eq!(noms(&st, &zone), avant);
    assert_eq!(cr.rapport.bornes, None);
}

/// **Compter une torsion compte ses deux passes** : l'effacement, puis la
/// pose — comme la rotation sur place. Sur deux couches d'un carré impair,
/// le haut tourne d'un quart EXACT et retombe dans la sélection : chaque
/// case pleine s'efface puis se repose, donc compte deux fois.
#[test]
fn compter_une_torsion_compte_l_effacement_et_la_pose() {
    let st = monde();
    let sel = boite((200, -60, 200), (204, -59, 204));
    let pleines = noms(&st, &sel).values().filter(|s| *s != AIR).count() as u64;
    assert!(pleines > 0);
    let o = Options {
        compter: true,
        ..Options::default()
    };
    let cr = torsion(&st, &sel, 90, &o).unwrap();
    assert_eq!(cr.rapport.blocs, Some(2 * pleines));
    let st = monde();
    let sans = torsion(&st, &sel, 90, &Options::default()).unwrap();
    assert_eq!(sans.rapport.blocs, None, "compter n'est pas rendu d'office");
}

// ── la révolution : la silhouette du profil, et ses bouts ──────────────────

/// **Le profil se lit comme sa silhouette** : à rayon et hauteur égaux, une
/// case bâtie l'emporte sur l'air, et la PREMIÈRE bâtie dans l'ordre YZX sur
/// les suivantes. Trois cases au rayon 3 : de l'air d'abord, du diamant
/// ensuite, de l'or enfin — le cercle est de diamant, et l'air écrit le reste.
#[test]
fn le_profil_se_lit_comme_sa_silhouette() {
    let st = monde();
    let axe = [600, 0, 300];
    let sel = boite((597, -60, 300), (603, -60, 303));
    poser(&st, sel, AIR);
    poser_en(&st, (603, -60, 300), "minecraft:diamond_block");
    poser_en(&st, (600, -60, 303), "minecraft:gold_block");
    let o = Options {
        avec_air: true,
        ..Options::default()
    };
    revolution(&st, &sel, axe, 360, "horaire", &o).unwrap();
    let zone = boite((594, -60, 294), (606, -60, 306));
    let apres = noms(&st, &zone);
    for c in cases(&zone) {
        let r = rayon_arrondi(i64::from(c.x - axe[0]), i64::from(c.z - axe[2]));
        match r {
            3 => assert_eq!(apres[&c], "minecraft:diamond_block", "{c:?}"),
            0..=2 => assert_eq!(apres[&c], AIR, "{c:?}"),
            _ => {}
        }
    }
}

/// **Un balayage plus étroit que l'écart entre deux colonnes ne pose rien, et
/// ne se refuse pas.** Le profil part de son centre, à 7° de l'est ; un degré
/// à quatre blocs de l'axe, c'est sept centièmes de bloc, et aucune colonne
/// de ce rayon n'a son centre dans le secteur — le profil lui-même est à 0°
/// et à 14°.
#[test]
fn un_balayage_plus_etroit_qu_une_colonne_ne_pose_rien() {
    let st = monde();
    let axe = [600, 0, 300];
    let zone = boite((594, -60, 294), (606, -60, 306));
    poser(&st, zone, AIR);
    let sel = boite((604, -60, 300), (604, -60, 301));
    poser(&st, sel, "minecraft:gold_block");
    let avant = noms(&st, &zone);
    let cr = revolution(&st, &sel, axe, 1, "horaire", &Options::default()).unwrap();
    assert_eq!(noms(&st, &zone), avant);
    assert_eq!(cr.rapport.bornes, None);
}

/// **Un profil centré sur l'axe part de l'est** : il n'a pas de direction à
/// lui, et un demi-tour horaire depuis l'est balaie le sud — ses deux bouts
/// compris, l'est et l'ouest.
#[test]
fn un_profil_centre_sur_l_axe_part_de_l_est() {
    let st = monde();
    let axe = [600, 0, 300];
    let zone = boite((594, -60, 294), (606, -60, 306));
    poser(&st, zone, AIR);
    let sel = boite((597, -60, 300), (603, -60, 300));
    poser_en(&st, (597, -60, 300), "minecraft:gold_block");
    poser_en(&st, (603, -60, 300), "minecraft:gold_block");
    revolution(&st, &sel, axe, 180, "horaire", &Options::default()).unwrap();
    let voulus: BTreeSet<BlockPos> = cases(&zone)
        .into_iter()
        .filter(|c| {
            let (dx, dz) = (i64::from(c.x - axe[0]), i64::from(c.z - axe[2]));
            rayon_arrondi(dx, dz) == 3 && dz >= 0
        })
        .collect();
    let poses: BTreeSet<BlockPos> = noms(&st, &zone)
        .into_iter()
        .filter(|(_, s)| s != AIR)
        .map(|(c, _)| c)
        .collect();
    assert_eq!(poses, voulus);
}

/// **Trois quarts de tour : tout le cercle sauf le quart ouvert** — les deux
/// bouts compris. Depuis l'est, horaire, le quart qui manque est celui du
/// nord-est, strictement.
#[test]
fn trois_quarts_de_revolution_laissent_le_quart_ouvert() {
    let st = monde();
    let axe = [600, 0, 300];
    let zone = boite((594, -60, 294), (606, -60, 306));
    poser(&st, zone, AIR);
    let sel = BBox::single(BlockPos::new(605, -60, 300));
    poser(&st, sel, "minecraft:gold_block");
    revolution(&st, &sel, axe, 270, "horaire", &Options::default()).unwrap();
    let voulus: BTreeSet<BlockPos> = cases(&zone)
        .into_iter()
        .filter(|c| {
            let (dx, dz) = (i64::from(c.x - axe[0]), i64::from(c.z - axe[2]));
            rayon_arrondi(dx, dz) == 5 && !(dx > 0 && dz < 0)
        })
        .collect();
    let poses: BTreeSet<BlockPos> = noms(&st, &zone)
        .into_iter()
        .filter(|(_, s)| s != AIR)
        .map(|(c, _)| c)
        .collect();
    assert_eq!(poses, voulus);
}

// ── le bloc d'un coffre tourne comme les autres ─────────────────────────────

/// Une règle qui MARQUE le quart : chaque état tourné devient `tf:quartN`.
fn regle_quarts(_cle: &str, t: Transfo) -> Option<String> {
    let n = match t {
        Transfo::Rot90 => 1,
        Transfo::Rot180 => 2,
        Transfo::Rot270 => 3,
        _ => return None,
    };
    Some(format!("tf:quart{n}"))
}

/// **Le bloc d'un coffre tourne avec sa copie** — il est posé à part des
/// autres (par l'image directe), et il prend le même quart qu'eux.
#[test]
fn le_bloc_d_un_coffre_tourne_avec_sa_copie() {
    let st = monde_peuple();
    let [cx, cy, cz] = Terrain::case_coffre(5, 5, 0);
    let sel = boite((cx - 1, cy - 1, cz - 1), (cx + 2, cy + 1, cz + 2));
    let axe = [cx - 21, 0, cz];
    let regle: &dyn Fn(&str, Transfo) -> Option<String> = &regle_quarts;
    let o = Options {
        regle: Some(regle),
        ..Options::default()
    };
    let cr = reseau(&st, &sel, axe, 4, 360, "horaire", &o).unwrap();
    assert_eq!(cr.entites_copiees, 3);
    for (q, t) in [
        (1, Transfo::Rot90),
        (2, Transfo::Rot180),
        (3, Transfo::Rot270),
    ] {
        let [x, y, z] = t.position([cx, cy, cz], [axe[0], cy, axe[2]]);
        let c = BlockPos::new(x, y, z);
        let ici = BBox::single(c);
        assert_eq!(noms(&st, &ici)[&c], format!("tf:quart{q}"), "{t:?}");
        assert_eq!(coffres_de(&st, &ici, 5, 5).len(), 1, "{t:?}");
    }
}

/// Un monde où le premier coffre du chunk (5, 5) est posé sur de l'AIR — son
/// entrée sans bloc pour la porter, ce qu'une vieille save ou un outil fautif
/// laisse derrière lui. Le collage AVEC l'air l'y pose : une entité posée
/// gagne sur le verdict d'orphelinage.
fn monde_au_coffre_orphelin() -> (St, BlockPos) {
    let st = monde_peuple();
    let [x, y, z] = Terrain::case_coffre(5, 5, 0);
    let ici = BBox::single(BlockPos::new(x, y, z));
    let mut i = Interner::new();
    let mut p = copier(&st, &SURFACE, Folder::Region, &ici, &mut i).unwrap();
    assert_eq!(p.entites.len(), 1);
    let air = i.intern(AIR);
    p.blocs[0] = air;
    let collage = Collage {
        presse: &p,
        coin: ici.min,
        avec_air: true,
        air,
        compter: false,
    };
    appliquer(&st, &SURFACE, Folder::Region, &ici, &collage, &i).unwrap();
    assert_eq!(noms(&st, &ici)[&ici.min], AIR);
    assert_eq!(coffres_de(&st, &ici, 5, 5).len(), 1, "l'orphelin est là");
    (st, ici.min)
}

/// **Un coffre sur de l'air ne se répète pas autour du cercle**, même avec
/// l'air. Le collage avec l'air le garde, parce qu'il pose UNE fois ; une
/// révolution le sèmerait sur chaque colonne de son rayon — des dizaines
/// d'entités sans bloc, que le jeu rejettera une à une au chargement. Le
/// coffre d'origine, lui, reste où il est : sa case n'a pas changé.
#[test]
fn un_coffre_sur_de_l_air_ne_se_repete_pas_autour_du_cercle() {
    let (st, o) = monde_au_coffre_orphelin();
    let axe = [o.x - 5, 0, o.z];
    let avec_air = Options {
        avec_air: true,
        ..Options::default()
    };
    let cr = revolution(&st, &BBox::single(o), axe, 360, "horaire", &avec_air).unwrap();
    assert_eq!(cr.entites_copiees, 0);
    let cercle: Vec<BlockPos> = cases(&boite((o.x - 11, o.y, o.z - 6), (o.x + 1, o.y, o.z + 6)))
        .into_iter()
        .filter(|c| rayon_arrondi(i64::from(c.x - axe[0]), i64::from(c.z - axe[2])) == 5)
        .collect();
    assert!(cercle.len() > 20 && cercle.contains(&o), "{}", cercle.len());
    for c in cercle {
        let n = coffres_de(&st, &BBox::single(c), 5, 5).len();
        assert_eq!(n, usize::from(c == o), "{c:?}");
    }
}

/// **Un coffre sur de l'air ne se copie pas, et ne se compte pas** — comme
/// au collage, qui ne pose pas une entité sur une case qu'il n'écrit pas.
#[test]
fn un_coffre_sur_de_l_air_ne_se_copie_pas() {
    let (st, o) = monde_au_coffre_orphelin();
    let sel = boite((o.x - 1, o.y, o.z - 1), (o.x + 1, o.y, o.z + 1));
    let axe = [o.x - 21, 0, o.z];
    let cr = reseau(&st, &sel, axe, 4, 360, "horaire", &Options::default()).unwrap();
    assert_eq!(cr.entites_copiees, 0);
    for t in [Transfo::Rot90, Transfo::Rot180, Transfo::Rot270] {
        let [x, y, z] = t.position([o.x, o.y, o.z], [axe[0], o.y, axe[2]]);
        let ici = BBox::single(BlockPos::new(x, y, z));
        assert!(coffres_de(&st, &ici, 5, 5).is_empty(), "{t:?}");
    }
}
