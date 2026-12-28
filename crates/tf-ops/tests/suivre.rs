//! **Suivre un tracé** — le profil balayé le long d'une directrice
//! (`suivre.rs`).
//!
//! Ce qui doit tenir, et se casse sans bruit : la distance à une polyligne
//! est celle de la géométrie (croisée à un calcul en flottants refait à part),
//! un rectangle a des coins CARRÉS, un coin trop serré s'arrondit, l'arc se
//! coupe là où le mur de l'arc s'arrête, la couche d'une ellipse est la plus
//! petite qui contient la case ; la BANDE rend exactement ce que la recherche
//! case par case trouverait, tuile par tuile, et son plafond se compte au plus
//! juste ; suivre un cercle EST une révolution, octet pour octet ; et ce qui ne
//! peut pas se faire se refuse avant d'écrire — ou défait ce qui l'a été.
//!
//! Le monde se compare par NOMS, jamais par identifiants : chaque lecture a
//! son interner.

use std::collections::{BTreeMap, HashSet};

use tf_anvil::Interner;
use tf_bench::{region, region_en, Terrain};
use tf_blocks::Transfo;
use tf_ops::axe::rayon_arrondi;
use tf_ops::catalogue::{self, construire, descripteur, Params, Valeur};
use tf_ops::edition::{appliquer, copier, Erreur};
use tf_ops::elements::POINTS_MAX;
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::figure::{arc, cercle, ellipse, COTE_MAX, RAYON_MAX};
use tf_ops::plan::Plan;
use tf_ops::suivre::{Champ, Directrice, Ecart, BORD, COLONNES_MAX, TUILE};
use tf_ops::symetrie::{Image, Manques, Symetrie};
use tf_ops::trace::{dalle, mur};
use tf_ops::{Masque, Motif};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource, Panne, RegionSource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };
const R2: RegionPos = RegionPos { x: 2, z: 0 };
const AIR: &str = "minecraft:air";
const BRIQUES: &str = "minecraft:stone_bricks";
type St = Staging<MemorySource, MemorySource>;

/// Un tirage DÉTERMINISTE (splitmix64) : tout ce fichier se rejoue.
struct Tirage(u64);

impl Tirage {
    fn suivant(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn entre(&mut self, a: i64, b: i64) -> i64 {
        a + (self.suivant() % (b - a + 1) as u64) as i64
    }
}

/// Une polyligne au hasard, ouverte ou fermée, de deux à six points dans
/// `[−25, 25]²`, que le normaliseur ACCEPTE.
fn polyligne_au_hasard(t: &mut Tirage) -> (Vec<[i32; 2]>, bool) {
    loop {
        let fermee = t.suivant().is_multiple_of(2);
        let n = t.entre(2, 6) as usize;
        let points: Vec<[i32; 2]> = (0..n)
            .map(|_| [t.entre(-25, 25) as i32, t.entre(-25, 25) as i32])
            .collect();
        if let Ok(Directrice::Polyligne { points, fermee }) =
            (Directrice::Polyligne { points, fermee }).normaliser()
        {
            return (points, fermee);
        }
    }
}

fn directrice_au_hasard(t: &mut Tirage) -> Directrice {
    match t.suivant() % 4 {
        0 => {
            let (points, fermee) = polyligne_au_hasard(t);
            Directrice::Polyligne { points, fermee }
        }
        1 => Directrice::Cercle {
            centre: [t.entre(-10, 10) as i32, t.entre(-10, 10) as i32],
            rayon: t.entre(1, 25) as u32,
        },
        2 => Directrice::Arc {
            centre: [t.entre(-10, 10) as i32, t.entre(-10, 10) as i32],
            rayon: t.entre(1, 25) as u32,
            huitieme: t.entre(0, 7) as u32,
            angle: t.entre(1, 359) as u32,
        },
        _ => {
            let a = [t.entre(-20, 20) as i32, t.entre(-20, 20) as i32];
            Directrice::Ellipse {
                a,
                b: [
                    a[0] + t.entre(-30, 30) as i32,
                    a[1] + t.entre(-30, 30) as i32,
                ],
            }
        }
    }
}

// ── la distance : ce qu'elle VEUT dire ─────────────────────────────────────

/// **Le long d'un tronçon droit, la distance est l'écart en travers** —
/// positive à DROITE du sens de parcours : au sud d'un tronçon qui va vers
/// l'est. Au-delà de ses bouts, rien : un tracé ouvert s'arrête net.
#[test]
fn le_long_d_un_troncon_la_distance_est_l_ecart_en_travers() {
    let champ = Directrice::Polyligne {
        points: vec![[0, 0], [20, 0]],
        fermee: false,
    }
    .champ();
    for z in -10..=10 {
        for x in -5..=25 {
            let e = champ.ecart(x, z);
            if (0..=20).contains(&x) {
                let e = e.unwrap_or_else(|| panic!("({x}, {z})"));
                assert_eq!(e.d, z, "({x}, {z})");
                assert_eq!(e.normale, (0, 20), "la normale regarde le SUD");
            } else {
                assert_eq!(e, None, "({x}, {z}) est au-delà d'un bout");
            }
        }
    }
}

/// **Un rectangle a des coins CARRÉS** — le rempart : au-dehors, la distance
/// est celle de Tchebychev (le coin se prolonge en onglet), au-dedans la
/// distance au bord le plus proche. Parcouru dans l'autre sens, chaque
/// distance change de signe et rien d'autre.
#[test]
fn un_rectangle_a_des_coins_carres() {
    let points = vec![[0, 0], [40, 0], [40, 30], [0, 30]];
    let champ = Directrice::Polyligne {
        points: points.clone(),
        fermee: true,
    }
    .champ();
    let mut a_rebours = points;
    a_rebours.reverse();
    let retourne = Directrice::Polyligne {
        points: a_rebours,
        fermee: true,
    }
    .champ();
    for z in -12..=42 {
        for x in -12..=52 {
            let dehors = (-x).max(x - 40).max(0).max((-z).max(z - 30).max(0));
            // Parcouru est, sud, ouest, nord : l'intérieur est à DROITE.
            let voulu = if dehors > 0 {
                -dehors
            } else {
                x.min(40 - x).min(z).min(30 - z)
            };
            let e = champ.ecart(x, z).unwrap_or_else(|| panic!("({x}, {z})"));
            assert_eq!(e.d, voulu, "({x}, {z})");
            assert_eq!(
                retourne.ecart(x, z).map(|e| e.d),
                Some(-voulu),
                "({x}, {z})"
            );
        }
    }
}

/// **Un coin plus serré que 120° s'arrondit** autour de son sommet : l'onglet
/// y ferait une pointe de plus de deux fois la largeur. À 119°, encore un
/// onglet — la plus grande des distances aux deux bords prolongés.
#[test]
fn un_coin_plus_serre_que_120_degres_s_arrondit() {
    // `u = (10, 0)` puis `w` : (−6, 10) tourne de 121°, (−5, 9) de 119°.
    for (w, rond) in [([-6, 10], true), ([-5, 9], false)] {
        let v = [10, 0];
        let champ = Directrice::Polyligne {
            points: vec![[0, 0], v, [v[0] + w[0], v[1] + w[1]]],
            fermee: false,
        }
        .champ();
        let (wx, wz) = (f64::from(w[0]), f64::from(w[1]));
        let mut vus = 0;
        for z in -30..=0 {
            for x in 10..=40 {
                let (qx, qz) = (i64::from(x - v[0]), i64::from(z - v[1]));
                // Au-delà des deux tronçons : le dehors du coin.
                if qx <= 0 || qx * i64::from(w[0]) + qz * i64::from(w[1]) >= 0 {
                    continue;
                }
                let (fx, fz) = (qx as f64, qz as f64);
                let loin = if rond {
                    (fx * fx + fz * fz).sqrt()
                } else {
                    let au_premier = fz.abs();
                    let au_second = (wx * fz - wz * fx).abs() / (wx * wx + wz * wz).sqrt();
                    au_premier.max(au_second)
                };
                // Un virage à droite : son dehors est à GAUCHE, négatif.
                assert_eq!(
                    champ.ecart(i64::from(x), i64::from(z)).map(|e| e.d),
                    Some(-(loin.round() as i64)),
                    "({x}, {z}), rond : {rond}"
                );
                vus += 1;
            }
        }
        assert!(vus > 100, "{vus} cases dans le coin");
    }
}

/// **Au coin d'un virage serré, une case reste de SON côté du tracé.** Juste
/// au-dehors du second tronçon, à 0,7 bloc de lui, elle est à un bloc pile
/// du premier, au-dedans : l'arrondi met les deux au même bloc, de signes
/// contraires, et le premier tronçon l'emportait — la case prenait la
/// colonne du profil de l'autre côté du mur. La distance exacte tranche ;
/// la bande, rangée par rangée, dit la même chose.
#[test]
fn au_coin_d_un_virage_serre_une_case_reste_de_son_cote() {
    let d = Directrice::Polyligne {
        points: vec![[0, 0], [14, 0], [4, 10]],
        fermee: false,
    };
    let champ = d.champ();
    // Le second tronçon va vers le sud-ouest ; sa droite est au nord-ouest.
    let dehors = Ecart {
        d: -1,
        normale: (-10, -10),
    };
    assert_eq!(champ.ecart(14, 1), Some(dehors));
    let tuiles = champ.tuiles(-1, -1, COLONNES_MAX).unwrap();
    let bande: Vec<((i64, i64), Ecart)> = tuiles
        .iter()
        .flat_map(|(&t, s)| champ.bande_dans(-1, -1, t, s))
        .collect();
    assert!(bande.contains(&((14, 1), dehors)), "{bande:?}");
    // Le premier tronçon, seul, l'aurait mise au-dedans : c'est bien
    // l'arrondi qui les mettait à égalité.
    let premier = Directrice::Polyligne {
        points: vec![[0, 0], [14, 0]],
        fermee: false,
    };
    assert_eq!(premier.champ().ecart(14, 1).map(|e| e.d), Some(1));
}

/// **La distance signée à une polyligne, en FLOTTANTS**, refaite autrement :
/// chaque tronçon sur lequel la case se projette, chaque coin dont elle est
/// au-delà — onglet si le coin tourne d'au plus 120° (le cosinus, jamais le
/// critère entier de l'opération), arrondi sinon —, puis le plus proche à
/// la distance EXACTE — un carré de rationnels, en produits croisés sur de
/// petits entiers —, le premier à égalité exacte ; l'onglet prend de même
/// le plus loin de ses deux bords. `Some(None)` : rien ne couvre la case.
/// `None` : une distance trop près d'un demi-bloc pour que des flottants
/// tranchent. `exacte` à faux, elle départage sur l'ARRONDI, le premier à
/// égalité — la règle d'avant, gardée pour mesurer ce qu'elle coûtait.
#[allow(clippy::type_complexity)]
fn reference(
    points: &[[i32; 2]],
    fermee: bool,
    x: i64,
    z: i64,
    exacte: bool,
) -> Option<Option<(i64, (i64, i64))>> {
    // Une distance exacte au carré, `n / q` : assez petite ici pour des
    // produits croisés en i128.
    type Carre = (i128, i128);
    // `a` (arrondie à `ka`) est-elle plus proche que `b` ?
    let avant = |ka: i64, a: Carre, kb: i64, b: Carre| {
        if exacte {
            a.0 * b.1 < b.0 * a.1
        } else {
            ka.abs() < kb.abs()
        }
    };
    let n = points.len();
    let pt = |i: usize| {
        let [a, b] = points[i % n];
        (i64::from(a), i64::from(b))
    };
    let f = |v: (i64, i64)| (v.0 as f64, v.1 as f64);
    let arrondir = |d: f64| -> Option<i64> {
        let r = d.abs();
        ((r - r.floor() - 0.5).abs() > 1e-9).then(|| r.round() as i64)
    };
    // `c / √l2`, son carré exact.
    let carre = |c: i64, l2: i64| (i128::from(c).pow(2), i128::from(l2));
    let mut candidats: Vec<(i64, (i64, i64), Carre)> = Vec::new();
    let nt = if fermee { n } else { n - 1 };
    for i in 0..nt {
        let (a, b) = (pt(i), pt(i + 1));
        let t = (b.0 - a.0, b.1 - a.1);
        let (tx, tz) = f(t);
        let (qx, qz) = f((x - a.0, z - a.1));
        let s = qx * tx + qz * tz;
        if s < 0.0 || s > tx * tx + tz * tz {
            continue;
        }
        let d = (tx * qz - tz * qx) / (tx * tx + tz * tz).sqrt();
        let k = arrondir(d)?;
        let c = t.0 * (z - a.1) - t.1 * (x - a.0);
        candidats.push((
            if d < 0.0 { -k } else { k },
            (-t.1, t.0),
            carre(c, t.0 * t.0 + t.1 * t.1),
        ));
    }
    let sommets = if fermee { 0..n } else { 1..n - 1 };
    for i in sommets {
        let (a, v, b) = (pt(i + n - 1), pt(i), pt(i + 1));
        let (u, w) = ((v.0 - a.0, v.1 - a.1), (b.0 - v.0, b.1 - v.1));
        let ((ux, uz), (wx, wz)) = (f(u), f(w));
        let tour = ux * wz - uz * wx;
        let (qx, qz) = f((x - v.0, z - v.1));
        if tour == 0.0 || qx * ux + qz * uz <= 0.0 || qx * wx + qz * wz >= 0.0 {
            continue;
        }
        let signe = if tour > 0.0 { -1 } else { 1 };
        let cos = (ux * wx + uz * wz) / ((ux * ux + uz * uz) * (wx * wx + wz * wz)).sqrt();
        let q = (x - v.0, z - v.1);
        if cos >= -0.5 {
            let du = arrondir((ux * qz - uz * qx) / (ux * ux + uz * uz).sqrt())?;
            let dw = arrondir((wx * qz - wz * qx) / (wx * wx + wz * wz).sqrt())?;
            let cu = carre(u.0 * q.1 - u.1 * q.0, u.0 * u.0 + u.1 * u.1);
            let cw = carre(w.0 * q.1 - w.1 * q.0, w.0 * w.0 + w.1 * w.1);
            let (k, t, c) = if avant(du, cu, dw, cw) {
                (dw, w, cw)
            } else {
                (du, u, cu)
            };
            candidats.push((signe * k, (-t.1, t.0), c));
        } else {
            let k = arrondir((qx * qx + qz * qz).sqrt())?;
            candidats.push((
                signe * k,
                (signe * q.0, signe * q.1),
                (i128::from(q.0 * q.0 + q.1 * q.1), 1),
            ));
        }
    }
    let mut meilleur: Option<(i64, (i64, i64), Carre)> = None;
    for c in candidats {
        if meilleur.is_none_or(|m| avant(c.0, c.2, m.0, m.2)) {
            meilleur = Some(c);
        }
    }
    Some(meilleur.map(|(d, normale, _)| (d, normale)))
}

/// **Case par case, la distance entière est celle des flottants** — sur
/// deux cents polylignes tirées au hasard, ouvertes et fermées, et chaque
/// case d'un carré de 71 de côté autour d'elles : la valeur ET la normale.
#[test]
fn la_distance_a_une_polyligne_est_celle_des_flottants() {
    let mut t = Tirage(17);
    let (mut comparees, mut sautees) = (0u32, 0u32);
    for _ in 0..200 {
        let (points, fermee) = polyligne_au_hasard(&mut t);
        let champ = Directrice::Polyligne {
            points: points.clone(),
            fermee,
        }
        .champ();
        for z in -35..=35 {
            for x in -35..=35 {
                let Some(voulu) = reference(&points, fermee, x, z, true) else {
                    sautees += 1;
                    continue;
                };
                let e = champ.ecart(x, z).map(|e| (e.d, e.normale));
                assert_eq!(e, voulu, "({x}, {z}) — {points:?}, fermée : {fermee}");
                comparees += 1;
            }
        }
    }
    assert!(comparees > 1_000_000, "{comparees} cases comparées");
    assert!(sautees < comparees / 10_000, "{sautees} cases sautées");
}

/// **Départager sur l'ARRONDI enverrait des cases de l'autre côté du
/// tracé** — la règle d'avant. Deux tronçons tombent souvent au même bloc,
/// un de chaque côté : le premier gagnait, et la case prenait la colonne du
/// profil d'en face. Sur les mêmes polylignes, la référence rejouée avec
/// cette règle : chaque case qui change garde son nombre de blocs et change
/// de CÔTÉ — deux candidats du même côté au même bloc rendent le même
/// écart. `--nocapture` en donne le compte.
#[test]
fn departager_sur_l_arrondi_changerait_des_cases_de_cote() {
    let mut t = Tirage(17);
    let (mut couvertes, mut changees, mut touches) = (0u32, 0u32, 0u32);
    for _ in 0..200 {
        let (points, fermee) = polyligne_au_hasard(&mut t);
        let mut touche = false;
        for z in -35..=35 {
            for x in -35..=35 {
                let (Some(exacte), Some(arrondie)) = (
                    reference(&points, fermee, x, z, true),
                    reference(&points, fermee, x, z, false),
                ) else {
                    continue;
                };
                let (Some((d, _)), Some((k, _))) = (exacte, arrondie) else {
                    assert_eq!(exacte, arrondie, "({x}, {z}) — {points:?}");
                    continue;
                };
                couvertes += 1;
                if d != k {
                    assert_eq!(d, -k, "({x}, {z}) — {points:?}, fermée : {fermee}");
                    changees += 1;
                    touche = true;
                }
            }
        }
        touches += u32::from(touche);
    }
    println!(
        "départagées sur l'arrondi : {changees} cases sur {couvertes} changent de côté, \
         sur {touches} tracés de 200"
    );
    assert!(changees * 100 > couvertes, "{changees} sur {couvertes}");
    assert!(touches > 100, "{touches} tracés touchés");
}

/// **Le cercle est la règle de la révolution** : la distance au centre
/// arrondie au bloc — par la racine de la bibliothèque —, moins le rayon ;
/// la normale part du centre.
#[test]
fn la_distance_a_un_cercle_est_celle_de_la_revolution() {
    for rayon in [1u32, 4, 17] {
        let champ = Directrice::Cercle {
            centre: [3, -2],
            rayon,
        }
        .champ();
        for z in -30..=30 {
            for x in -30..=30 {
                let (dx, dz) = (x - 3, z + 2);
                let r = ((dx * dx + dz * dz) as f64).sqrt().round() as i64;
                let e = champ.ecart(x, z).expect("un cercle couvre tout le plan");
                assert_eq!((e.d, e.normale), (r - i64::from(rayon), (dx, dz)));
            }
        }
    }
}

/// Les cases d'une liste de rangées.
fn cases(rangees: &[(i32, i32, i32)]) -> HashSet<(i32, i32)> {
    rangees
        .iter()
        .flat_map(|&(z, a, b)| (a..=b).map(move |x| (x, z)))
        .collect()
}

/// **L'arc se coupe là où le mur de l'arc s'arrête** : sur l'anneau du
/// cercle — ce que le mur d'un cercle fermé couvre —, une case est couverte
/// par l'arc tracé SI ET SEULEMENT SI la directrice en arc lui donne une
/// distance. Le profil balayé le long d'un arc s'arrête donc pile au bout du
/// mur courbe, dans les huit directions et à tout angle.
#[test]
fn l_arc_se_coupe_la_ou_s_arrete_le_mur_de_l_arc() {
    let centre = [5, -7];
    for rayon in [1u32, 3, 7, 12, 20] {
        let anneau = cases(
            mur(&cercle(centre, rayon).unwrap(), true, 0, 1, 1)
                .unwrap()
                .rangees(),
        );
        for huitieme in 0..8 {
            for angle in [1u32, 30, 45, 90, 120, 180, 200, 270, 359] {
                let le_mur = cases(
                    mur(
                        &arc(centre, rayon, huitieme, angle).unwrap(),
                        false,
                        0,
                        1,
                        1,
                    )
                    .unwrap()
                    .rangees(),
                );
                let champ = Directrice::Arc {
                    centre,
                    rayon,
                    huitieme,
                    angle,
                }
                .champ();
                for &(x, z) in &anneau {
                    assert_eq!(
                        champ.ecart(i64::from(x), i64::from(z)).is_some(),
                        le_mur.contains(&(x, z)),
                        "({x}, {z}) — rayon {rayon}, huitième {huitieme}, {angle}°"
                    );
                }
                // Le centre n'a pas de direction : il n'est jamais dans l'arc.
                assert_eq!(
                    champ.ecart(i64::from(centre[0]), i64::from(centre[1])),
                    None
                );
            }
        }
    }
}

/// La règle de l'ellipse de la figure, dans sa boîte agrandie de `d` par
/// côté : `(2i + 1 − sx)² · B² + (2j + 1 − sz)² · A² ≤ A² · B²`.
fn dans_la_couche(a: [i32; 2], b: [i32; 2], d: i64, x: i64, z: i64) -> bool {
    let (x0, z0) = (i64::from(a[0].min(b[0])), i64::from(a[1].min(b[1])));
    let (sx, sz) = (
        i64::from(a[0].abs_diff(b[0])) + 1,
        i64::from(a[1].abs_diff(b[1])) + 1,
    );
    let (ga, gb) = (i128::from(sx + 2 * d), i128::from(sz + 2 * d));
    let (gx, gz) = (
        i128::from(2 * (x - x0) + 1 - sx),
        i128::from(2 * (z - z0) + 1 - sz),
    );
    ga >= 1 && gb >= 1 && gx * gx * gb * gb + gz * gz * ga * ga <= ga * ga * gb * gb
}

/// **La couche d'une ellipse est la plus PETITE qui contient la case** —
/// trouvée ici couche par couche, en montant, et non par la dichotomie de
/// l'opération. La normale est le gradient de cette couche : elle part vers
/// le dehors.
#[test]
fn la_couche_d_une_ellipse_est_la_plus_petite_qui_contient_la_case() {
    let mut t = Tirage(5);
    for _ in 0..60 {
        let a = [t.entre(-10, 10) as i32, t.entre(-10, 10) as i32];
        let b = [
            a[0] + t.entre(-25, 25) as i32,
            a[1] + t.entre(-25, 25) as i32,
        ];
        let champ = Directrice::Ellipse { a, b }.champ();
        let (x0, x1) = (i64::from(a[0].min(b[0])), i64::from(a[0].max(b[0])));
        let (z0, z1) = (i64::from(a[1].min(b[1])), i64::from(a[1].max(b[1])));
        for z in z0 - 15..=z1 + 15 {
            for x in x0 - 15..=x1 + 15 {
                let mut d = -60;
                while !dans_la_couche(a, b, d, x, z) {
                    d += 1;
                }
                let e = champ.ecart(x, z).expect("une ellipse couvre tout le plan");
                assert_eq!(e.d, d, "({x}, {z}) — {a:?} {b:?}");
                // Vers le dehors : la case un peu plus loin le long de la
                // normale n'est pas dans une couche plus petite.
                let (gx, gz) = (
                    2 * (x - x0) + 1 - (x1 - x0 + 1),
                    2 * (z - z0) + 1 - (z1 - z0 + 1),
                );
                assert!(
                    e.normale.0 * gx + e.normale.1 * gz >= 0,
                    "({x}, {z}) : la normale {:?} rentre",
                    e.normale
                );
            }
        }
    }
}

/// **La couche zéro d'une ellipse est la figure** : les cases de distance
/// au plus nulle sont exactement celles qu'une dalle posée sur
/// `figure::ellipse` couvre — le tracé et sa bande parlent de la même arène.
#[test]
fn la_couche_zero_d_une_ellipse_est_la_figure() {
    let mut t = Tirage(9);
    for _ in 0..40 {
        let a = [t.entre(-10, 10) as i32, t.entre(-10, 10) as i32];
        let b = [
            a[0] + t.entre(-30, 30) as i32,
            a[1] + t.entre(-30, 30) as i32,
        ];
        let face = cases(dalle(&ellipse(a, b).unwrap(), 0, 1).unwrap().rangees());
        let champ = Directrice::Ellipse { a, b }.champ();
        for z in a[1].min(b[1]) - 2..=a[1].max(b[1]) + 2 {
            for x in a[0].min(b[0]) - 2..=a[0].max(b[0]) + 2 {
                let d = champ.ecart(i64::from(x), i64::from(z)).unwrap().d;
                assert_eq!(d <= 0, face.contains(&(x, z)), "({x}, {z}) — {a:?} {b:?}");
            }
        }
    }
}

/// **Une ellipse dans une boîte carrée impaire EST le cercle** : mêmes
/// distances, normales de même direction.
#[test]
fn une_ellipse_carree_impaire_est_le_cercle() {
    for r in [0i32, 1, 2, 6, 13] {
        let (cx, cz) = (4, -9);
        let ellipse = Directrice::Ellipse {
            a: [cx - r, cz - r],
            b: [cx + r, cz + r],
        }
        .champ();
        // Le cercle de rayon 0 n'est pas un tracé : comparé à la règle.
        for z in cz - r - 12..=cz + r + 12 {
            for x in cx - r - 12..=cx + r + 12 {
                let (dx, dz) = (i64::from(x - cx), i64::from(z - cz));
                let e = ellipse.ecart(i64::from(x), i64::from(z)).unwrap();
                assert_eq!(
                    e.d,
                    rayon_arrondi(dx, dz) as i64 - i64::from(r),
                    "({x}, {z})"
                );
                let (nx, nz) = e.normale;
                assert_eq!(nx * dz - nz * dx, 0, "({x}, {z}) : {:?}", e.normale);
                assert!(nx * dx + nz * dz >= 0, "({x}, {z}) : {:?}", e.normale);
            }
        }
    }
}

// ── la bande : exactement la recherche directe ──────────────────────────────

/// Toute la bande, tuile par tuile, comme l'opération la pose — chaque
/// morceau rangé par `(z, x)` et DANS sa tuile —, rangée par `(z, x)`.
fn bande(champ: &Champ, dmin: i64, dmax: i64) -> Vec<((i64, i64), Ecart)> {
    let mut v = Vec::new();
    for (&tuile, sources) in &champ.tuiles(dmin, dmax, u64::MAX).unwrap() {
        let morceau = champ.bande_dans(dmin, dmax, tuile, sources);
        let cle = |c: &((i64, i64), Ecart)| (c.0 .1, c.0 .0);
        assert!(morceau.windows(2).all(|p| cle(&p[0]) < cle(&p[1])));
        for &((x, z), _) in &morceau {
            assert_eq!((z.div_euclid(TUILE), x.div_euclid(TUILE)), tuile);
        }
        v.extend(morceau);
    }
    v.sort_by_key(|&((x, z), _)| (z, x));
    v
}

/// Une boîte `[x0, x1, z0, z1]` où la bande tient À COUP SÛR : à moins de
/// `2w + 1` d'un sommet d'une polyligne (la pointe d'un onglet), de
/// `R + dmax + 1` du centre d'un cercle, à `dmax` de la boîte d'une ellipse.
fn boite_de_la_bande(d: &Directrice, dmin: i64, dmax: i64) -> [i64; 4] {
    let autour = |x0: i32, x1: i32, z0: i32, z1: i32, m: i64| {
        [
            i64::from(x0) - m,
            i64::from(x1) + m,
            i64::from(z0) - m,
            i64::from(z1) + m,
        ]
    };
    match d {
        Directrice::Polyligne { points, .. } => {
            let x = points.iter().map(|p| p[0]);
            let z = points.iter().map(|p| p[1]);
            let w = dmin.abs().max(dmax.abs());
            autour(
                x.clone().min().unwrap(),
                x.max().unwrap(),
                z.clone().min().unwrap(),
                z.max().unwrap(),
                2 * w + 1,
            )
        }
        Directrice::Cercle { centre, rayon } | Directrice::Arc { centre, rayon, .. } => {
            let [x, z] = *centre;
            autour(x, x, z, z, i64::from(*rayon) + dmax + 1)
        }
        Directrice::Ellipse { a, b } => autour(
            a[0].min(b[0]),
            a[0].max(b[0]),
            a[1].min(b[1]),
            a[1].max(b[1]),
            dmax,
        ),
    }
}

/// La même directrice, poussée de `(dx, dz)`.
fn decaler(d: Directrice, dx: i32, dz: i32) -> Directrice {
    let p = |[x, z]: [i32; 2]| [x + dx, z + dz];
    match d {
        Directrice::Polyligne { points, fermee } => Directrice::Polyligne {
            points: points.into_iter().map(p).collect(),
            fermee,
        },
        Directrice::Cercle { centre, rayon } => Directrice::Cercle {
            centre: p(centre),
            rayon,
        },
        Directrice::Arc {
            centre,
            rayon,
            huitieme,
            angle,
        } => Directrice::Arc {
            centre: p(centre),
            rayon,
            huitieme,
            angle,
        },
        Directrice::Ellipse { a, b } => Directrice::Ellipse { a: p(a), b: p(b) },
    }
}

/// **La bande rend exactement ce que la recherche case par case trouverait**
/// — mêmes colonnes, même écart —, tuile par tuile : chaque morceau dans SA
/// tuile, aucune colonne en double à leurs frontières. Autour de la boîte où
/// elle doit tenir, aucune colonne n'a de distance dans l'intervalle. Sur
/// quatre cents directrices des quatre genres, à cheval sur les frontières de
/// tuiles — à l'origine, puis poussées ailleurs —, et des intervalles de
/// toutes sortes, négatifs compris.
#[test]
fn la_bande_est_exactement_la_recherche_directe() {
    let mut t = Tirage(3);
    let mut colonnes = 0usize;
    for n in 0..400 {
        let mut d = directrice_au_hasard(&mut t);
        if n % 2 == 1 {
            let mut pas = || (t.entre(-3, 3) * TUILE + t.entre(-30, 30)) as i32;
            d = decaler(d, pas(), pas());
        }
        let champ = d.champ();
        let dmin = t.entre(-8, 4);
        let dmax = dmin + t.entre(0, 8);
        let [x0, x1, z0, z1] = boite_de_la_bande(&d, dmin, dmax);
        // Une tuile ne vient que d'une rangée, et les rangées tiennent dans la
        // boîte : aucune n'est nommée hors d'elle.
        for &(tz, tx) in champ.tuiles(dmin, dmax, u64::MAX).unwrap().keys() {
            let (gauche, haut) = (tx * TUILE, tz * TUILE);
            assert!(
                gauche <= x1 && x0 < gauche + TUILE && haut <= z1 && z0 < haut + TUILE,
                "tuile ({tz}, {tx}) hors de la boîte — {d}, {dmin}..{dmax}"
            );
        }
        let mut direct = Vec::new();
        for z in z0 - 3..=z1 + 3 {
            for x in x0 - 3..=x1 + 3 {
                let Some(e) = champ.ecart(x, z) else {
                    continue;
                };
                if (dmin..=dmax).contains(&e.d) {
                    assert!(
                        (x0..=x1).contains(&x) && (z0..=z1).contains(&z),
                        "({x}, {z}) hors de la boîte — {d}, {dmin}..{dmax}"
                    );
                    direct.push(((x, z), e));
                }
            }
        }
        assert_eq!(bande(&champ, dmin, dmax), direct, "{d}, {dmin}..{dmax}");
        colonnes += direct.len();
    }
    assert!(colonnes > 100_000, "{colonnes} colonnes croisées");
}

/// **Le plafond se compte au plus juste, et ne décide que s'il passe.** Un
/// anneau — cercle, ellipse — ne fait parcourir QUE sa bande : elle passe à
/// son compte exact, et se refuse une colonne en dessous en rendant ce compte.
/// Partout, un refus rend plus que le plafond, et un plafond qui passe rend
/// les mêmes tuiles que s'il n'y en avait pas.
#[test]
fn le_plafond_se_compte_au_plus_juste() {
    let mut t = Tirage(17);
    let mut anneaux = 0;
    for _ in 0..300 {
        let d = directrice_au_hasard(&mut t);
        let champ = d.champ();
        let dmin = t.entre(-8, 4);
        let dmax = dmin + t.entre(0, 8);
        let n = bande(&champ, dmin, dmax).len() as u64;
        if matches!(d, Directrice::Cercle { .. } | Directrice::Ellipse { .. }) && n > 0 {
            anneaux += 1;
            assert!(champ.tuiles(dmin, dmax, n).is_ok(), "{d}, {dmin}..{dmax}");
            assert_eq!(
                champ.tuiles(dmin, dmax, n - 1).err(),
                Some(n),
                "{d}, {dmin}..{dmax}"
            );
        }
        let toutes = champ.tuiles(dmin, dmax, u64::MAX).unwrap();
        let plafond = t.entre(0, 3 * n as i64 + 20) as u64;
        match champ.tuiles(dmin, dmax, plafond) {
            Ok(tuiles) => assert_eq!(tuiles, toutes, "{d}, {dmin}..{dmax}"),
            Err(vus) => assert!(vus > plafond, "{d} : {vus} ≤ {plafond}"),
        }
    }
    assert!(anneaux > 50, "{anneaux} anneaux");
}

/// **Une polyligne ne fait parcourir que ses rangées** : le compte du plafond
/// est, à la colonne près, celui que la règle annonce — pour chaque tronçon,
/// les colonnes qui se projettent dessus à au plus `h` de son axe,
/// `h = ⌊√((2w + 1)² l2) / 2⌋ + 1` ; pour chaque coin qui tourne, son carré,
/// de demi-côté `2w` en onglet (au plus 120°, jugé ici en FLOTTANTS) et `w`
/// arrondi. Recompté case par case.
#[test]
fn une_polyligne_ne_fait_parcourir_que_ses_rangees() {
    let mut t = Tirage(29);
    for _ in 0..200 {
        let (points, fermee) = polyligne_au_hasard(&mut t);
        let dmin = t.entre(-8, 4);
        let dmax = dmin + t.entre(0, 8);
        let w = dmin.abs().max(dmax.abs());
        let p: Vec<(i64, i64)> = points
            .iter()
            .map(|q| (i64::from(q[0]), i64::from(q[1])))
            .collect();
        let n = p.len();
        let mut attendu = 0u64;
        for i in 0..if fermee { n } else { n - 1 } {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let (tx, tz) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
            let l2 = tx * tx + tz * tz;
            let h = (i128::from(2 * w + 1).pow(2) * l2).isqrt() / 2 + 1;
            for z in a.1.min(b.1) - w - 2..=a.1.max(b.1) + w + 2 {
                for x in a.0.min(b.0) - w - 2..=a.0.max(b.0) + w + 2 {
                    let (px, pz) = (i128::from(x - a.0), i128::from(z - a.1));
                    let s = px * tx + pz * tz;
                    if (0..=l2).contains(&s) && (tx * pz - tz * px).abs() <= h {
                        attendu += 1;
                    }
                }
            }
        }
        for i in if fermee { 0..n } else { 1..n - 1 } {
            let (a, v, b) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (u, w2) = ((v.0 - a.0, v.1 - a.1), (b.0 - v.0, b.1 - v.1));
            if u.0 * w2.1 - u.1 * w2.0 == 0 {
                continue;
            }
            let norme = |q: (i64, i64)| ((q.0 * q.0 + q.1 * q.1) as f64).sqrt();
            let cos = (u.0 * w2.0 + u.1 * w2.1) as f64 / norme(u) / norme(w2);
            let r = if cos >= -0.5 { 2 * w } else { w };
            attendu += ((2 * r + 1) * (2 * r + 1)) as u64;
        }
        let d = Directrice::Polyligne {
            points: points.clone(),
            fermee,
        };
        let champ = d.champ();
        assert!(
            champ.tuiles(dmin, dmax, attendu).is_ok(),
            "{d}, {dmin}..{dmax}"
        );
        assert_eq!(
            champ.tuiles(dmin, dmax, attendu - 1).err(),
            Some(attendu),
            "{d}, {dmin}..{dmax}"
        );
    }
}

/// **Un tracé sans deux points distincts n'a de distance nulle part** — le
/// normaliseur le refuse, mais le champ reste TOTAL : ni panique, ni bande.
#[test]
fn un_trace_sans_deux_points_n_a_de_distance_nulle_part() {
    let traces: [Vec<[i32; 2]>; 4] = [vec![], vec![[3, 4]], vec![[3, 4], [3, 4]], vec![[-7, 2]; 5]];
    for points in traces {
        for fermee in [false, true] {
            let d = Directrice::Polyligne {
                points: points.clone(),
                fermee,
            };
            assert!(d.clone().normaliser().is_err(), "{d}");
            let champ = d.champ();
            for z in -12..=12 {
                for x in -12..=12 {
                    assert_eq!(champ.ecart(x, z), None, "{d} ({x}, {z})");
                }
            }
            assert_eq!(champ.tuiles(-5, 5, u64::MAX), Ok(BTreeMap::new()), "{d}");
        }
    }
}

// ── la directrice : lire, normaliser, refléter ──────────────────────────────

/// **Tout ce qu'une directrice affiche se relit à l'identique**, et le
/// normaliseur est IDEMPOTENT — le catalogue le rappelle à chaque passage.
#[test]
fn une_directrice_se_relit_et_se_normalise_une_fois_pour_toutes() {
    let mut t = Tirage(11);
    for _ in 0..500 {
        let d = directrice_au_hasard(&mut t).normaliser().unwrap();
        assert_eq!(Directrice::lire(&d.to_string()), Ok(d.clone()), "{d}");
        assert_eq!(d.clone().normaliser(), Ok(d.clone()), "{d}");
    }
    for (texte, voulu) in [
        (
            "0,0 10,0 10,10 fermé",
            Directrice::Polyligne {
                points: vec![[0, 0], [10, 0], [10, 10]],
                fermee: true,
            },
        ),
        (
            "-5,3 7,-2 FERME",
            Directrice::Polyligne {
                points: vec![[-5, 3], [7, -2]],
                fermee: true,
            },
        ),
        (
            "cercle 5,5 10",
            Directrice::Cercle {
                centre: [5, 5],
                rayon: 10,
            },
        ),
        (
            "Arc 5,5 10 120 Sud-Est",
            Directrice::Arc {
                centre: [5, 5],
                rayon: 10,
                huitieme: 1,
                angle: 120,
            },
        ),
        (
            "ellipse 20,10 0,0",
            Directrice::Ellipse {
                a: [20, 10],
                b: [0, 0],
            },
        ),
    ] {
        assert_eq!(Directrice::lire(texte), Ok(voulu), "« {texte} »");
    }
    // Ce que Display écrit, mot pour mot.
    let arc = Directrice::Arc {
        centre: [5, -5],
        rayon: 10,
        huitieme: 6,
        angle: 90,
    };
    assert_eq!(arc.to_string(), "arc 5,-5 10 90 nord");
    let poly = Directrice::Polyligne {
        points: vec![[0, 0], [4, 0], [4, 4]],
        fermee: true,
    };
    assert_eq!(poly.to_string(), "0,0 4,0 4,4 fermé");
}

/// **Ce qui ne se lit pas est refusé en disant la syntaxe** — jamais ramené
/// à un tracé voisin.
#[test]
fn un_trace_illisible_dit_la_syntaxe_attendue() {
    for (texte, attendu) in [
        ("", "un tracé"),
        ("cercle 5,5", "« cercle x,z rayon »"),
        ("arc 5,5 10 120", "« arc x,z rayon angle direction »"),
        ("arc 5,5 10 120 sudouest", "n'est pas une direction d'arc"),
        ("ellipse 0,0", "deux coins opposés"),
        ("0,0 abc", "« abc » n'est pas un point"),
        ("0,0 1,2,3", "« 1,2,3 » n'est pas un point"),
        ("cercle 5,5 -3", "« -3 » n'est pas un rayon"),
    ] {
        let e = Directrice::lire(texte).expect_err(texte);
        assert!(e.contains(attendu), "« {texte} » : {e}");
    }
}

/// **Le normaliseur refuse ce qui n'a pas de sens, en le nommant** — et
/// range ce qui en a sous UNE écriture.
#[test]
fn le_normaliseur_refuse_ce_qui_n_a_pas_de_sens() {
    let poly = |points: Vec<[i32; 2]>, fermee| Directrice::Polyligne { points, fermee };
    for (d, attendu) in [
        (poly(vec![[0, 0], [0, 0]], false), "au moins 2 points"),
        (
            poly(vec![[0, 0], [5, 0], [0, 0]], true),
            "au moins 3 points",
        ),
        (
            poly(vec![[0, 0], [10, 0], [5, 0]], false),
            "revient sur ses pas en 10,0",
        ),
        (
            poly(vec![[0, 0], [10, 0], [20, 0]], true),
            "revient sur ses pas en 0,0",
        ),
        (poly(vec![[BORD + 1, 0], [0, 0]], false), "bordure du monde"),
        (
            Directrice::Cercle {
                centre: [0, 0],
                rayon: 0,
            },
            "un rayon va de 1",
        ),
        (
            Directrice::Cercle {
                centre: [0, 0],
                rayon: RAYON_MAX + 1,
            },
            "un rayon va de 1",
        ),
        (
            Directrice::Arc {
                centre: [0, 0],
                rayon: 5,
                huitieme: 0,
                angle: 360,
            },
            "un tour entier, c'est le cercle",
        ),
        (
            Directrice::Arc {
                centre: [0, 0],
                rayon: 5,
                huitieme: 0,
                angle: 0,
            },
            "un arc va de 1",
        ),
        (
            Directrice::Ellipse {
                a: [0, 0],
                b: [COTE_MAX as i32, 3],
            },
            "au plus 1001 blocs de côté",
        ),
    ] {
        let e = d.clone().normaliser().expect_err(&d.to_string());
        assert!(e.contains(attendu), "{d} : {e}");
    }
    // Trop de points : un zigzag, sans demi-tour.
    let zigzag: Vec<[i32; 2]> = (0..=POINTS_MAX as i32).map(|i| [i, i % 2]).collect();
    let e = poly(zigzag, false).normaliser().unwrap_err();
    assert!(e.contains("au plus 4096 points"), "{e}");

    // Une seule écriture.
    assert_eq!(
        poly(vec![[0, 0], [0, 0], [5, 0], [5, 0], [5, 5], [0, 0]], true).normaliser(),
        Ok(poly(vec![[0, 0], [5, 0], [5, 5]], true))
    );
    assert_eq!(
        Directrice::Ellipse {
            a: [10, 0],
            b: [0, 5]
        }
        .normaliser(),
        Ok(Directrice::Ellipse {
            a: [0, 0],
            b: [10, 5]
        })
    );
    assert_eq!(
        Directrice::Arc {
            centre: [0, 0],
            rayon: 5,
            huitieme: 9,
            angle: 90
        }
        .normaliser(),
        Ok(Directrice::Arc {
            centre: [0, 0],
            rayon: 5,
            huitieme: 1,
            angle: 90
        })
    );
    // Les plafonds eux-mêmes passent.
    assert!(Directrice::Ellipse {
        a: [0, 0],
        b: [COTE_MAX as i32 - 1, 0]
    }
    .normaliser()
    .is_ok());
    assert!(Directrice::Cercle {
        centre: [BORD, -BORD],
        rayon: RAYON_MAX
    }
    .normaliser()
    .is_ok());
}

/// **Le catalogue passe le tracé par le normaliseur** : un demi-tour se
/// refuse avec les mots du moteur, et le tracé est obligatoire.
#[test]
fn le_catalogue_refuse_un_trace_sans_cote() {
    let mut i = Interner::new();
    let mut p = Params::new();
    p.poser(
        "trace",
        Valeur::Directrice(Directrice::Polyligne {
            points: vec![[0, 0], [10, 0], [5, 0]],
            fermee: false,
        }),
    );
    let e = construire("suivre", &p, &mut i).unwrap_err().to_string();
    assert!(e.contains("trace") && e.contains("demi-tour"), "{e}");
    let e = construire("//follow", &Params::new(), &mut i).unwrap_err();
    assert!(matches!(e, catalogue::Erreur::ParamManquant { .. }), "{e}");
}

/// **Une symétrie reflète un tracé comme des CASES** : un point de part et
/// d'autre du plan, la direction d'un arc par la partie linéaire — le
/// sud-est devient le sud-ouest —, le rayon et l'angle tels quels.
#[test]
fn une_symetrie_reflete_le_trace() {
    // Le miroir est-ouest par le milieu du bloc x = 10 : x devient 20 − x.
    let s = Symetrie::nouvelle([21, 0, 1], true, false, 1).unwrap();
    let d = descripteur("suivre").unwrap();
    let image = |t: Directrice| {
        let mut p = Params::new();
        p.poser("trace", Valeur::Directrice(t));
        let r = s.params(Image::MIROIR_X, d, &p, None, &mut Manques::default());
        match r.get("trace") {
            Some(Valeur::Directrice(t)) => t.clone(),
            v => panic!("{v:?}"),
        }
    };
    assert_eq!(
        image(Directrice::Arc {
            centre: [12, 5],
            rayon: 4,
            huitieme: 1,
            angle: 90
        }),
        Directrice::Arc {
            centre: [8, 5],
            rayon: 4,
            huitieme: 3,
            angle: 90
        }
    );
    assert_eq!(
        image(Directrice::Polyligne {
            points: vec![[12, 5], [15, 9]],
            fermee: false
        }),
        Directrice::Polyligne {
            points: vec![[8, 5], [5, 9]],
            fermee: false
        }
    );
    assert_eq!(
        image(Directrice::Cercle {
            centre: [30, -4],
            rayon: 7
        }),
        Directrice::Cercle {
            centre: [-10, -4],
            rayon: 7
        }
    );
    assert_eq!(
        image(Directrice::Ellipse {
            a: [11, 0],
            b: [14, 6]
        }),
        Directrice::Ellipse {
            a: [9, 0],
            b: [6, 6]
        }
    );
}

// ── l'opération, sur un monde ───────────────────────────────────────────────

/// Un terrain bas : y ∈ [−64, 0), et `coffres` block entities par chunk.
fn bas(coffres: u32) -> Terrain {
    Terrain {
        side: 32,
        sections: 4,
        coffres,
        ..Terrain::default()
    }
}

/// `n` régions CONTIGUËS de `t`, d'ouest en est : x ∈ [0, 512 n).
fn regions(t: &Terrain, n: i32) -> St {
    let src = MemorySource::new();
    for x in 0..n {
        src.put_region(
            SURFACE,
            Folder::Region,
            RegionPos { x, z: 0 },
            region_en(t, x, 0),
        );
    }
    Staging::new(src, MemorySource::new())
}

/// Deux régions de terrain bas : x ∈ [0, 1024).
fn monde() -> St {
    regions(&bas(0), 2)
}

/// Un monde peuplé : trois coffres par chunk, chacun NOMMÉ par son chunk.
fn monde_peuple() -> St {
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::peuplee(3)));
    Staging::new(src, MemorySource::new())
}

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

fn cases_de(b: &BBox) -> Vec<BlockPos> {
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
    cases_de(b)
        .into_iter()
        .zip(&p.blocs)
        .map(|(c, s)| (c, i.resolve(*s).unwrap().to_string()))
        .collect()
}

fn faire(
    st: &St,
    sel: &BBox,
    op: &str,
    p: &[(&str, Valeur)],
    o: &Options,
) -> Result<CompteRendu, Erreur> {
    let mut i = Interner::new();
    let mut params = Params::new();
    for (n, v) in p {
        params.poser(n, v.clone());
    }
    let travail = construire(op, &params, &mut i).unwrap();
    executer(&travail, st, &SURFACE, Folder::Region, sel, &mut i, o)
}

fn suivre(st: &St, sel: &BBox, trace: Directrice, o: &Options) -> Result<CompteRendu, Erreur> {
    faire(
        st,
        sel,
        "suivre",
        &[("trace", Valeur::Directrice(trace))],
        o,
    )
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

fn escalier(face: &str) -> String {
    format!("minecraft:oak_stairs|facing={face}")
}

/// **Suivre un cercle autour de son centre EST une révolution** — les mêmes
/// octets dans la région, escaliers tournés et coffres répétés compris : la
/// distance au cercle est la règle de la révolution, décalée du rayon.
#[test]
fn suivre_un_cercle_est_une_revolution() {
    let regle = regle_escalier;
    let o = Options {
        regle: Some(&regle),
        ..Options::default()
    };
    // Un profil de côté, sur un terrain : briques, or, un escalier.
    let preparer = || {
        let st = monde();
        poser(&st, boite((290, -61, 90), (312, -57, 110)), AIR);
        poser_en(&st, (302, -60, 100), "minecraft:gold_block");
        poser_en(&st, (306, -60, 100), BRIQUES);
        poser_en(&st, (304, -59, 100), &escalier("east"));
        st
    };
    let sel = boite((302, -60, 100), (306, -58, 100));
    let (a, b) = (preparer(), preparer());
    let ra = faire(
        &a,
        &sel,
        "revolution",
        &[("axe", Valeur::Vecteur([300, 0, 100]))],
        &o,
    )
    .unwrap();
    let rb = suivre(
        &b,
        &sel,
        Directrice::Cercle {
            centre: [300, 100],
            rayon: 3,
        },
        &o,
    )
    .unwrap();
    assert_eq!(ra.rapport.bornes, rb.rapport.bornes);
    assert_eq!(
        a.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        b.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        "la région diffère"
    );

    // Et les coffres : le premier du chunk (5, 5), l'axe à quatre blocs.
    let [x, y, z] = Terrain::case_coffre(5, 5, 0);
    let sel = boite((x, y, z), (x, y, z));
    let (a, b) = (monde_peuple(), monde_peuple());
    let ra = faire(
        &a,
        &sel,
        "revolution",
        &[("axe", Valeur::Vecteur([x - 4, 0, z]))],
        &o,
    )
    .unwrap();
    let rb = suivre(
        &b,
        &sel,
        Directrice::Cercle {
            centre: [x - 4, z],
            rayon: 1,
        },
        &o,
    )
    .unwrap();
    assert!(ra.entites_copiees > 20, "{} coffres", ra.entites_copiees);
    assert_eq!(ra.entites_copiees, rb.entites_copiees);
    assert_eq!(
        a.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        b.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        "la région diffère"
    );
}

/// Un profil de rempart en travers du bord NORD d'un rectangle (z = 100) :
/// trois briques d'épaisseur sur trois de haut, et un escalier qui regarde
/// DEHORS, au nord, en haut du parement extérieur.
fn rempart(st: &St) -> BBox {
    poser(st, boite((95, -61, 95), (145, -56, 135)), AIR);
    poser(st, boite((120, -60, 99), (120, -58, 101)), BRIQUES);
    poser_en(st, (120, -57, 99), &escalier("north"));
    boite((120, -60, 98), (120, -57, 102))
}

/// **Un rempart suit un rectangle, coins CARRÉS** : le corps fait le tour
/// d'une case de part et d'autre du tracé, les coins pleins ; l'escalier du
/// parement regarde dehors sur chaque face — tourné d'un quart à chaque
/// coin —, et le coin lui-même prend la face du tronçon qui y ARRIVE.
#[test]
fn un_rempart_suit_un_rectangle_avec_des_coins_carres() {
    let st = monde();
    let sel = rempart(&st);
    let zone = boite((95, -61, 95), (145, -56, 135));
    let regle = regle_escalier;
    let o = Options {
        regle: Some(&regle),
        ..Options::default()
    };
    let cr = suivre(
        &st,
        &sel,
        Directrice::Polyligne {
            points: vec![[100, 100], [140, 100], [140, 130], [100, 130]],
            fermee: true,
        },
        &o,
    )
    .unwrap();
    let dans = |x: i32, z: i32, (x0, x1, z0, z1): (i32, i32, i32, i32)| {
        (x0..=x1).contains(&x) && (z0..=z1).contains(&z)
    };
    let mut voulu = BTreeMap::new();
    for c in cases_de(&zone) {
        let (x, z) = (c.x, c.z);
        let bloc = if (-60..=-58).contains(&c.y)
            && dans(x, z, (99, 141, 99, 131))
            && !dans(x, z, (102, 138, 102, 128))
        {
            BRIQUES.to_string()
        } else if c.y == -57 && dans(x, z, (99, 141, 99, 131)) && !dans(x, z, (100, 140, 100, 130))
        {
            escalier(if z == 99 && x >= 100 {
                "north"
            } else if x == 141 {
                "east"
            } else if z == 131 {
                "south"
            } else {
                "west"
            })
        } else {
            AIR.to_string()
        };
        voulu.insert(c, bloc);
    }
    assert_eq!(noms(&st, &zone), voulu);
    assert_eq!(cr.extrait, Some([1, 4, 5]));
    let b = cr.rapport.bornes.expect("le rempart a été écrit");
    assert_eq!((b.min.x, b.max.x, b.min.z, b.max.z), (99, 141, 99, 131));
    assert_eq!((b.min.y, b.max.y), (-60, -57));
}

/// **Un tracé ouvert s'arrête net à ses deux bouts** : rien au-delà, même
/// d'une case.
#[test]
fn les_bouts_d_un_trace_ouvert_sont_francs() {
    let st = monde();
    let sel = rempart(&st);
    let zone = boite((95, -61, 95), (145, -56, 135));
    let avant = noms(&st, &zone);
    suivre(
        &st,
        &sel,
        Directrice::Polyligne {
            points: vec![[100, 100], [140, 100]],
            fermee: false,
        },
        &Options::default(),
    )
    .unwrap();
    let mut voulu = avant;
    for x in 100..=140 {
        for y in -60..=-58 {
            for z in 99..=101 {
                voulu.insert(BlockPos::new(x, y, z), BRIQUES.to_string());
            }
        }
        voulu.insert(BlockPos::new(x, -57, 99), escalier("north"));
    }
    assert_eq!(noms(&st, &zone), voulu);
}

/// **Un profil que le tracé ne longe pas se REFUSE** — au-delà du bout d'un
/// tracé ouvert, aucune case n'a de distance : ne rien faire en silence
/// laisserait croire que l'opération a eu lieu. Rien n'est écrit.
#[test]
fn un_profil_que_le_trace_ne_longe_pas_se_refuse() {
    let st = monde();
    let sel = rempart(&st);
    let avant = st.read_region(&SURFACE, Folder::Region, ZERO).unwrap();
    let r = suivre(
        &st,
        &sel,
        Directrice::Polyligne {
            points: vec![[60, 100], [110, 100]],
            fermee: false,
        },
        &Options::default(),
    );
    match r {
        Err(Erreur::Refus {
            operation,
            pourquoi,
        }) => {
            assert_eq!(operation, "Suivre");
            assert!(pourquoi.contains("le long du tracé"), "{pourquoi}");
        }
        r => panic!("{r:?}"),
    }
    assert_eq!(
        st.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        avant
    );
}

/// **Un profil vide ne fait rien**, sans erreur : il n'y avait rien à
/// suivre.
#[test]
fn un_profil_vide_ne_fait_rien() {
    let st = monde();
    let sel = boite((120, -60, 98), (120, -57, 102));
    poser(&st, sel, AIR);
    let cr = suivre(
        &st,
        &sel,
        Directrice::Cercle {
            centre: [0, 0],
            rayon: 9,
        },
        &Options::default(),
    )
    .unwrap();
    assert!(cr.rapport.patches.is_empty());
    assert_eq!(cr.rapport.bornes, None);
}

/// **Un tracé démesuré se refuse AVANT de parcourir sa bande** : un rempart
/// de cinq cases de large sur vingt-neuf millions de blocs ferait parcourir
/// cent quarante-cinq millions de colonnes. Refusé après en avoir COMPTÉ trois
/// rangées — la troisième passe le plafond —, sans en regarder une ; rien
/// n'est écrit.
#[test]
fn un_trace_demesure_se_refuse_avant_de_parcourir_sa_bande() {
    let st = monde();
    let sel = rempart(&st);
    let avant = st.read_region(&SURFACE, Folder::Region, ZERO).unwrap();
    let touchees = st.touched();
    let r = suivre(
        &st,
        &sel,
        Directrice::Polyligne {
            points: vec![[100, 100], [29_000_000, 100]],
            fermee: false,
        },
        &Options::default(),
    );
    match r {
        Err(Erreur::TropDeColonnes {
            operation,
            colonnes,
            plafond,
        }) => {
            assert_eq!((operation, plafond), ("Suivre", COLONNES_MAX));
            assert_eq!(colonnes, 3 * 28_999_901);
        }
        r => panic!("attendu TropDeColonnes, obtenu {r:?}"),
    }
    assert_eq!(
        st.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        avant
    );
    assert_eq!(st.touched(), touchees);
}

/// **La bande se pose RÉGION par région, et une région qui refuse défait
/// TOUTES celles d'avant.** Le rempart court de r.0.0 à r.2.0 : r.2.0 refuse
/// ses écritures, et r.0.0 comme r.1.0 reviennent à ce qu'elles étaient —
/// rien hors journal. Sans panne, chacune reçoit sa part.
#[test]
fn une_region_qui_refuse_defait_celles_d_avant() {
    let st = regions(&bas(0), 3);
    let sel = rempart(&st);
    let zone = boite((95, -61, 97), (1110, -56, 103));
    let avant = noms(&st, &zone);
    let touchees = st.touched();
    let trace = Directrice::Polyligne {
        points: vec![[100, 100], [1100, 100]],
        fermee: false,
    };
    st.overlay().tomber_en_panne(Panne {
        region: Some(R2),
        ..Default::default()
    });
    let r = suivre(&st, &sel, trace.clone(), &Options::default());
    assert!(matches!(r, Err(Erreur::Source(_))), "{r:?}");
    st.overlay().tomber_en_panne(Panne::default());
    assert_eq!(noms(&st, &zone), avant, "une région est restée écrite");
    assert_eq!(st.touched(), touchees);

    suivre(&st, &sel, trace, &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    for x in [100, 300, 511, 512, 1023, 1024, 1100] {
        for z in 99..=101 {
            let c = BlockPos::new(x, -60, z);
            assert_eq!(apres[&c], BRIQUES, "{c:?}");
        }
        let c = BlockPos::new(x, -57, 99);
        assert_eq!(apres[&c], escalier("north"), "{c:?}");
    }
}

/// **Un profil si haut qu'une région ne se matérialiserait pas se refuse
/// avant d'écrire** : 1 908 blocs de haut sur 512 × 512 colonnes, quatre
/// octets par case — 2 000 683 008, le premier au-dessus du plafond de deux
/// milliards. Juste au SEUIL : c'est la région entière qui se mesure.
#[test]
fn un_profil_trop_haut_se_refuse_avant_d_ecrire() {
    let st = monde();
    rempart(&st);
    let sel = boite((120, -64, 98), (120, 1843, 102));
    let avant = st.read_region(&SURFACE, Folder::Region, ZERO).unwrap();
    let touchees = st.touched();
    let r = suivre(
        &st,
        &sel,
        Directrice::Polyligne {
            points: vec![[100, 100], [140, 100]],
            fermee: false,
        },
        &Options::default(),
    );
    assert!(matches!(r, Err(Erreur::TropGros { .. })), "{r:?}");
    assert_eq!(
        st.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        avant
    );
    assert_eq!(st.touched(), touchees);
}

/// **Une région que la bande ne fait que FRÔLER ne s'ouvre pas.** Le tracé
/// longe x = 511, le dernier bloc de r.0.0, vers le sud ; le profil est tout
/// à sa droite — à l'ouest, de 1 à 3 blocs. Les rangées du tronçon débordent
/// sur r.1.0 de trois colonnes, toutes de l'autre côté : rien à y poser, et
/// r.1.0 n'est ni lue pour écrire ni réécrite.
#[test]
fn une_region_que_la_bande_frole_ne_s_ouvre_pas() {
    let st = monde();
    let zone = boite((500, -61, 90), (511, -56, 310));
    poser(&st, zone, AIR);
    poser_en(&st, (508, -60, 200), "minecraft:gold_block");
    poser(&st, boite((509, -60, 200), (510, -60, 200)), BRIQUES);
    let touchees = st.touched();
    let cr = suivre(
        &st,
        &boite((508, -60, 200), (510, -60, 200)),
        Directrice::Polyligne {
            points: vec![[511, 100], [511, 300]],
            fermee: false,
        },
        &Options::default(),
    )
    .unwrap();
    assert_eq!(st.touched(), touchees, "r.1.0 n'a pas été réécrite");
    let apres = noms(&st, &zone);
    for (c, s) in apres {
        let voulu = match (c.x, c.y, c.z) {
            (508, -60, 100..=300) => "minecraft:gold_block",
            (509..=510, -60, 100..=300) => BRIQUES,
            _ => AIR,
        };
        assert_eq!(s, voulu, "{c:?}");
    }
    assert_eq!(cr.rapport.chunks_absents, 0);
}

/// **Les coffres du profil se répètent** sur chaque colonne qui prend leur
/// case — ici une rangée de vingt-six le long d'un tracé droit.
#[test]
fn les_coffres_du_profil_suivent_le_trace() {
    let st = monde_peuple();
    let [x, y, z] = Terrain::case_coffre(5, 5, 0);
    let sel = boite((x, y, z), (x, y, z));
    let cr = suivre(
        &st,
        &sel,
        Directrice::Polyligne {
            points: vec![[70, z], [95, z]],
            fermee: false,
        },
        &Options::default(),
    )
    .unwrap();
    assert_eq!(cr.entites_copiees, 26);
    let mut i = Interner::new();
    let rangee = boite((65, y, z), (100, y, z));
    let p = copier(&st, &SURFACE, Folder::Region, &rangee, &mut i).unwrap();
    // La case d'une entité d'extrait se compte depuis le coin de l'extrait.
    let mut coffres: Vec<i32> = p
        .entites
        .iter()
        .filter(|e| String::from_utf8_lossy(&e.nbt).contains("Coffre 5/5#"))
        .map(|e| rangee.min.x + e.case[0])
        .collect();
    coffres.sort();
    assert_eq!(coffres, (70..=95).collect::<Vec<_>>());
}

/// **Un tracé qui passe d'une région à l'autre y répète les coffres, et le
/// compte rendu les compte TOUS** : chaque région se pose à part, et ses
/// coffres s'ajoutent à ceux d'avant.
#[test]
fn les_coffres_se_comptent_sur_toutes_les_regions() {
    let st = regions(&bas(3), 2);
    let [x, y, z] = Terrain::case_coffre(31, 5, 0);
    let sel = boite((x, y, z), (x, y, z));
    let cr = suivre(
        &st,
        &sel,
        Directrice::Polyligne {
            points: vec![[490, z], [530, z]],
            fermee: false,
        },
        &Options::default(),
    )
    .unwrap();
    assert_eq!(cr.entites_copiees, 41);
    let mut i = Interner::new();
    let rangee = boite((485, y, z), (535, y, z));
    let p = copier(&st, &SURFACE, Folder::Region, &rangee, &mut i).unwrap();
    let mut coffres: Vec<i32> = p
        .entites
        .iter()
        .filter(|e| String::from_utf8_lossy(&e.nbt).contains("Coffre 31/5#"))
        .map(|e| rangee.min.x + e.case[0])
        .collect();
    coffres.sort();
    assert_eq!(coffres, (490..=530).collect::<Vec<_>>());
}

/// **Les gradins d'une arène elliptique** : la couche zéro du tracé — le bord
/// de la figure — prend le bloc du profil posé sur le tracé, la couche
/// suivante celui d'à côté.
#[test]
fn suivre_une_ellipse_pose_les_gradins_d_une_arene() {
    let st = monde();
    let zone = boite((395, -61, 195), (445, -58, 230));
    poser(&st, zone, AIR);
    // Le profil en travers du bord sud, au milieu : la boîte (400, 200) –
    // (440, 224) a son bord sud en z = 224, et la case (420, 224) y est.
    let sel = boite((420, -60, 224), (420, -60, 225));
    poser_en(&st, (420, -60, 224), "minecraft:gold_block");
    poser_en(&st, (420, -60, 225), BRIQUES);
    let (a, b) = ([400, 200], [440, 224]);
    suivre(&st, &sel, Directrice::Ellipse { a, b }, &Options::default()).unwrap();
    let apres = noms(&st, &zone);
    for (c, s) in apres {
        let (x, z) = (i64::from(c.x), i64::from(c.z));
        let voulu = if c.y != -60 {
            AIR
        } else if dans_la_couche(a, b, 0, x, z) && !dans_la_couche(a, b, -1, x, z) {
            "minecraft:gold_block"
        } else if dans_la_couche(a, b, 1, x, z) && !dans_la_couche(a, b, 0, x, z) {
            BRIQUES
        } else {
            AIR
        };
        assert_eq!(s, voulu, "{c:?}");
    }
}
