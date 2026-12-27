//! Le PRISME — une face tracée sur n'importe quel plan, poussée le long de
//! sa normale : le pousser-tirer de SketchUp.
//!
//! Un prisme est une dalle COUCHÉE. Les tests le disent dans ce sens-là : un
//! prisme debout couvre exactement les cases de la dalle des mêmes points,
//! et un prisme couché exactement celles du prisme debout, axes renommés —
//! la dalle, elle, est déjà croisée à une référence lente (`trace.rs`).

use std::collections::BTreeSet;

use tf_ops::trace::{dalle, dans_le_plan, du_plan, prisme, Prisme, Refus, LONGUEUR_MAX};
use tf_world::coords::{BBox, BlockPos};

/// Aucune hauteur de monde : rien n'est rogné.
const PARTOUT: (i32, i32) = (i32::MIN, i32::MAX);

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn cases_de(pr: &Prisme) -> BTreeSet<(i32, i32, i32)> {
    pr.construire().cases().map(|c| (c.x, c.y, c.z)).collect()
}

/// Des faces qui exercent chaque cas du balayage : un rectangle, un
/// triangle aux arêtes en biais, un L concave, une face d'un seul point et
/// une d'un segment — et des coordonnées NÉGATIVES, qui franchissent les
/// sections dans les deux sens.
fn faces() -> Vec<Vec<[i32; 2]>> {
    vec![
        vec![[0, 0], [9, 0], [9, 5], [0, 5]],
        vec![[-7, -3], [12, 2], [1, 19]],
        vec![
            [-20, -20],
            [-4, -20],
            [-4, -12],
            [-12, -12],
            [-12, 3],
            [-20, 3],
        ],
        vec![[30, -40]],
        vec![[-3, 14], [21, 9]],
    ]
}

/// **Le repère du plan est une bijection**, et il dit ce qu'il promet : sur
/// le sol, c'est le repère des murs et des dalles ; sur un plan vertical,
/// `v` est la hauteur — c'est elle que la hauteur du monde rogne.
#[test]
fn le_repere_du_plan_se_defait_et_dit_ce_qu_il_promet() {
    for c in [
        p(3, -64, 17),
        p(-17, 200, -1),
        p(0, 0, 0),
        p(i32::MAX, i32::MIN, 5),
    ] {
        for axe in 0..3 {
            let (uv, w) = dans_le_plan(axe, c);
            assert_eq!(du_plan(axe, uv, w), c, "axe {axe}");
            assert_eq!(w, [c.x, c.y, c.z][axe], "w est la coordonnée de l'axe");
        }
        assert_eq!(
            dans_le_plan(1, c),
            ([c.x, c.z], c.y),
            "le sol est le repère des dalles"
        );
        assert_eq!(
            dans_le_plan(0, c).0[1],
            c.y,
            "plan vertical : v est la hauteur"
        );
        assert_eq!(
            dans_le_plan(2, c).0[1],
            c.y,
            "plan vertical : v est la hauteur"
        );
    }
}

/// **Un prisme debout est une dalle** : mêmes points, même tranche de
/// couches, mêmes cases — la face est la même règle des deux côtés.
#[test]
fn un_prisme_debout_est_une_dalle() {
    for f in faces() {
        for (w0, w1) in [(64, 64), (60, 75), (-70, -61), (15, 16)] {
            let d = dalle(&f, w1, (w1 - w0 + 1) as u32).unwrap();
            let pr = prisme(&f, 1, w0, w1, PARTOUT).unwrap();
            assert_eq!(pr.construire(), d.construire(), "{f:?} de {w0} à {w1}");
            // L'ordre des deux couches n'y change rien.
            assert_eq!(prisme(&f, 1, w1, w0, PARTOUT).unwrap(), pr);
        }
    }
}

/// **Un prisme couché est le prisme debout, axes renommés** : chacune de
/// ses cases, ramenée dans le repère du plan, est une case du prisme debout
/// — et il n'en a ni plus ni moins.
#[test]
fn un_prisme_couche_est_le_prisme_debout_tourne() {
    for f in faces() {
        let debout = prisme(&f, 1, -3, 9, PARTOUT).unwrap();
        for axe in [0, 2] {
            let couche = prisme(&f, axe, -3, 9, PARTOUT).unwrap();
            let ramene: BTreeSet<(i32, i32, i32)> = couche
                .construire()
                .cases()
                .map(|c| {
                    let ([u, v], w) = dans_le_plan(axe, c);
                    (u, w, v)
                })
                .collect();
            assert_eq!(ramene, cases_de(&debout), "{f:?}, axe {axe}");
        }
    }
}

/// **Le coût se dit avant de construire, EXACTEMENT** — sur les trois axes,
/// à cheval sur les sections et sous zéro : octets, cases et boîte sont ceux
/// de l'ensemble qu'on construira.
#[test]
fn ce_qu_un_prisme_coutera_se_dit_sans_le_construire() {
    for f in faces() {
        for axe in 0..3 {
            for (w0, w1) in [(0, 0), (-17, 40), (15, 16), (-1, -1)] {
                let pr = prisme(&f, axe, w0, w1, PARTOUT).unwrap();
                let e = pr.construire();
                assert_eq!(
                    pr.octets(),
                    e.octets() as u64,
                    "{f:?}, axe {axe}, {w0}..{w1}"
                );
                assert_eq!(pr.cases(), e.len());
                assert_eq!(pr.bornes(), e.bornes());
                assert!(!pr.est_vide());
            }
        }
    }
}

/// **Appartenir se dit sans construire**, et dit la même chose que
/// l'ensemble — y compris autour, là où il n'y a rien.
#[test]
fn appartenir_se_dit_sans_construire() {
    let f = vec![[-7, -3], [12, 2], [1, 19]];
    for axe in 0..3 {
        let pr = prisme(&f, axe, 4, 6, PARTOUT).unwrap();
        let e = pr.construire();
        let b = pr.bornes().unwrap();
        for x in b.min.x - 1..=b.max.x + 1 {
            for y in b.min.y - 1..=b.max.y + 1 {
                for z in b.min.z - 1..=b.max.z + 1 {
                    let c = p(x, y, z);
                    assert_eq!(pr.contient(c), e.contient(c), "{c:?}, axe {axe}");
                }
            }
        }
    }
}

/// **La hauteur du monde ROGNE** — les couches d'un prisme debout, les
/// rangées d'un prisme couché — et ce qui en sort tout entier est vide.
#[test]
fn la_hauteur_du_monde_rogne_le_prisme() {
    let monde = (-64, 319);
    let carre = vec![[0, 0], [7, 0], [7, 7], [0, 7]];
    // Debout, tiré au-delà du plafond : il s'y arrête.
    let pr = prisme(&carre, 1, 300, 340, monde).unwrap();
    assert_eq!(pr.bornes().unwrap().max.y, 319);
    assert_eq!(pr.bornes().unwrap().min.y, 300);
    assert_eq!(pr.cases(), 64 * 20);
    // Et sous le fond.
    let pr = prisme(&carre, 1, -80, -60, monde).unwrap();
    assert_eq!(pr.bornes().unwrap().min.y, -64);
    assert_eq!(pr.cases(), 64 * 5);
    // Tout entier dehors : vide, pas refusé.
    assert!(prisme(&carre, 1, 320, 330, monde).unwrap().est_vide());
    assert!(prisme(&carre, 1, -70, -65, monde).unwrap().est_vide());
    // Couché sur un mur qui monte de 310 à 329 : ses rangées au-dessus du
    // plafond s'en vont, les autres restent entières.
    let mur = vec![[0, 310], [5, 310], [5, 329], [0, 329]];
    for axe in [0, 2] {
        let pr = prisme(&mur, axe, 10, 12, monde).unwrap();
        let b = pr.bornes().unwrap();
        assert_eq!((b.min.y, b.max.y), (310, 319), "axe {axe}");
        assert_eq!(pr.cases(), 6 * 10 * 3);
        let sous = vec![[0, -70], [5, -70], [5, -60], [0, -60]];
        let pr = prisme(&sous, axe, 10, 12, monde).unwrap();
        assert_eq!(pr.bornes().unwrap().min.y, -64);
        assert_eq!(pr.cases(), 6 * 5 * 3);
        let dehors = vec![[0, 400], [5, 400], [5, 410]];
        assert!(prisme(&dehors, axe, 10, 12, monde).unwrap().est_vide());
    }
}

/// **Un prisme démesuré se refuse AVANT de construire** : trop gros, ou un
/// contour qu'on ne parcourt pas — une faute de frappe dans une saisie ne
/// doit ni figer la fenêtre ni l'abattre.
#[test]
fn un_prisme_demesure_se_refuse_avant_de_construire() {
    let immense = vec![[0, 0], [8191, 0], [8191, 8191], [0, 8191]];
    for axe in 0..3 {
        match prisme(&immense, axe, 0, 0, PARTOUT) {
            Err(Refus::TropGros { octets, plafond }) => assert!(octets > plafond),
            r => panic!("axe {axe} : {r:?}"),
        }
        let long = vec![[0, 0], [LONGUEUR_MAX as i32 + 5, 0]];
        assert!(matches!(
            prisme(&long, axe, 0, 0, PARTOUT),
            Err(Refus::TropLong { .. })
        ));
    }
    // Rien de tracé : rien à pousser.
    assert!(prisme(&[], 1, 0, 9, PARTOUT).unwrap().est_vide());
    // Une boîte d'une case est une case, sur chaque axe.
    for axe in 0..3 {
        let pr = prisme(&[[4, 5]], axe, 6, 6, PARTOUT).unwrap();
        assert_eq!(
            pr.bornes(),
            Some(BBox::new(du_plan(axe, [4, 5], 6), du_plan(axe, [4, 5], 6)))
        );
    }
}
