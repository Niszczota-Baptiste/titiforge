//! Le dégradé : ce qu'il doit VOULOIR DIRE, puis sa jonction avec le reste.
//!
//! Un tramage se trompe sans rien casser : une bande décalée d'un bloc, un
//! passage qui monte trop vite, une sphère qui dépend de l'axe — chaque image
//! reste plausible. Les propriétés se disent donc contre une RÉFÉRENCE écrite
//! autrement (des fractions, pas des seuils précalculés), et les proportions
//! se MESURENT tranche par tranche, jamais en moyenne globale.

use std::collections::BTreeMap;

use tf_anvil::{bits_for, Interner, Packing, Section, StateId, VOL};
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{construire, Erreur, Params, Valeur};
use tf_ops::degrade::{douce, Degrade, FormeDegrade, Passage, AXE_MAX, BANDES_MAX, LARGEUR_MAX};
use tf_ops::edition::copier;
use tf_ops::executer::{executer, Options};
use tf_ops::plan::{Etage, Plan};
use tf_ops::{Masque, Motif, Travail};
use tf_world::coords::{BBox, BlockPos, RegionPos, SectionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const A: StateId = 11;
const B: StateId = 12;
const C: StateId = 13;
const D: StateId = 14;

fn degrade(
    bandes: &[(u32, StateId)],
    depuis: [i32; 3],
    vers: [i32; 3],
    forme: FormeDegrade,
    passage: Passage,
    borne: bool,
) -> Degrade {
    Degrade::nouveau(bandes.to_vec(), depuis, vers, forme, passage, borne).unwrap()
}

/// **La bande de référence**, écrite sans les centres doublés ni les seuils
/// du code : la case est dans la bande k quand la part du dégradé qu'elle a
/// parcourue, `t = num / d2`, a passé `C_k / W` — comparé par produit croisé,
/// `C_k · d2 ≤ num · W`.
fn bande_reference(d: &Degrade, p: [i32; 3]) -> Option<usize> {
    let a: Vec<i64> = (0..3)
        .map(|k| d.vers()[k] as i64 - d.depuis()[k] as i64)
        .collect();
    let e: Vec<i64> = (0..3).map(|k| p[k] as i64 - d.depuis()[k] as i64).collect();
    let d2: i64 = a.iter().map(|v| v * v).sum();
    let w: i64 = d.bandes().iter().map(|(l, _)| *l as i64).sum();
    // Le long d'une sphère, « a parcouru C/W » s'écrit au carré :
    // r² · W² ≥ C² · R².
    let (num, den) = match d.forme() {
        FormeDegrade::Plan => (e.iter().zip(&a).map(|(x, y)| x * y).sum::<i64>(), d2),
        FormeDegrade::Sphere => (e.iter().map(|v| v * v).sum::<i64>(), d2),
    };
    if d.borne() && !(0..=den).contains(&num) {
        return None;
    }
    let num = num.clamp(0, den) as i128;
    let mut c = 0i64;
    let mut k = 0;
    for (i, (l, _)) in d.bandes().iter().enumerate() {
        if i > 0 {
            let passe = match d.forme() {
                FormeDegrade::Plan => c as i128 * den as i128 <= num * w as i128,
                FormeDegrade::Sphere => {
                    (c as i128).pow(2) * den as i128 <= num * (w as i128).pow(2)
                }
            };
            if passe {
                k = i;
            }
        }
        c += *l as i64;
    }
    Some(k)
}

/// La part `t` d'une case le long d'un dégradé, en flottant — pour les
/// proportions, qui se mesurent à quelques pour cent près.
fn part(d: &Degrade, p: [i32; 3]) -> f64 {
    let a: Vec<f64> = (0..3)
        .map(|k| (d.vers()[k] - d.depuis()[k]) as f64)
        .collect();
    let e: Vec<f64> = (0..3).map(|k| (p[k] - d.depuis()[k]) as f64).collect();
    let d2: f64 = a.iter().map(|v| v * v).sum();
    match d.forme() {
        FormeDegrade::Plan => e.iter().zip(&a).map(|(x, y)| x * y).sum::<f64>() / d2,
        FormeDegrade::Sphere => (e.iter().map(|v| v * v).sum::<f64>() / d2).sqrt(),
    }
}

/// Des bandes, un départ, une arrivée.
type Cas = (Vec<(u32, StateId)>, [i32; 3], [i32; 3]);

#[test]
fn net_coupe_au_bord_de_chaque_bande() {
    // Des axes droits et un axe de travers, des largeurs égales et inégales,
    // des cases de part et d'autre des deux bouts.
    let cas: Vec<Cas> = vec![
        (vec![(1, A), (1, B), (1, C), (1, D)], [0, 0, 0], [40, 0, 0]),
        (vec![(3, A), (1, B), (2, C)], [0, 0, 0], [0, 30, 0]),
        (vec![(2, A), (5, B), (1, C)], [2, -5, 7], [17, 3, -4]),
        (vec![(1, A), (1, B)], [-3, 64, -3], [-3, 64, -40]),
    ];
    for (bandes, depuis, vers) in cas {
        for forme in FormeDegrade::TOUTES {
            for borne in [false, true] {
                let d = degrade(&bandes, depuis, vers, forme, Passage::Net, borne);
                let t = d.compiler();
                let mut vus = 0;
                for x in -8..48 {
                    for y in [-8, 0, 3, 31, 40] {
                        for z in [-45, -9, 0, 5, 11] {
                            let p = [depuis[0] + x, depuis[1] + y, depuis[2] + z];
                            let attendu = bande_reference(&d, p);
                            assert_eq!(
                                t.indice(p[0], p[1], p[2], 7),
                                attendu,
                                "{forme:?} borne={borne} {bandes:?} {depuis:?}→{vers:?} en {p:?}"
                            );
                            assert_eq!(t.bande_nette(p[0], p[1], p[2]), attendu);
                            vus += attendu.is_some() as usize;
                        }
                    }
                }
                assert!(vus > 100, "le balayage doit traverser le dégradé");
            }
        }
    }
}

#[test]
fn chaque_bloc_couvre_sa_part_a_poids_egaux() {
    // Le modèle des bandes : à poids égaux, quatre blocs couvrent un quart
    // chacun — en « net » comme en « linéaire ». Des arrêts posés aux deux
    // bouts n'en donneraient qu'un huitième aux blocs extrêmes.
    for passage in Passage::TOUS {
        let d = degrade(
            &[(1, A), (1, B), (1, C), (1, D)],
            [0, 0, 0],
            [400, 0, 0],
            FormeDegrade::Plan,
            passage,
            true,
        );
        let t = d.compiler();
        let mut compte = BTreeMap::new();
        for x in 0..400 {
            for y in 0..16 {
                for z in 0..16 {
                    *compte
                        .entry(t.indice(x, y, z, 3).unwrap())
                        .or_insert(0usize) += 1;
                }
            }
        }
        for k in 0..4 {
            let p = compte[&k] as f64 / (400 * 256) as f64;
            assert!((p - 0.25).abs() < 0.01, "{passage:?} : bande {k} → {p:.3}");
        }
    }
}

/// La part MESURÉE du bloc suivant, tranche par tranche le long de X, contre
/// la courbe voulue.
fn mesurer(passage: Passage, voulu: impl Fn(f64) -> f64) {
    // Deux bandes égales de 0 à 100 : les centres sont à 25 et 75.
    let d = degrade(
        &[(1, A), (1, B)],
        [0, 0, 0],
        [100, 0, 0],
        FormeDegrade::Plan,
        passage,
        false,
    );
    let t = d.compiler();
    for x in 0..=100 {
        let mut b = 0usize;
        for y in 0..64 {
            for z in 0..64 {
                b += (t.indice(x, y, z, 0xC0FFEE) == Some(1)) as usize;
            }
        }
        let mesure = b as f64 / 4096.0;
        let f = ((x as f64 - 25.0) / 50.0).clamp(0.0, 1.0);
        let attendu = voulu(f);
        // 4 096 tirages : l'écart-type est sous 0,008 ; 0,03 est à près de
        // quatre écarts-types.
        assert!(
            (mesure - attendu).abs() < 0.03,
            "{passage:?} en x = {x} : {mesure:.3} au lieu de {attendu:.3}"
        );
    }
}

#[test]
fn le_lineaire_monte_en_ligne_droite_d_un_centre_a_l_autre() {
    mesurer(Passage::Lineaire, |f| f);
}

#[test]
fn le_doux_suit_la_courbe_en_s() {
    mesurer(Passage::Doux, |f| f * f * (3.0 - 2.0 * f));
}

/// **À largeurs inégales, chaque bloc garde sa PART** — tramé comme net.
/// Le passage se centre sur le BORD, sur la moitié de la plus étroite des
/// deux bandes de chaque côté : d'un centre à l'autre, le bloc étroit
/// déborderait de la moitié de son voisin, et « 1 de mousse pour 9 de
/// pierre » donnerait 30 % de mousse. Les tests à poids égaux ne pouvaient
/// pas le voir : c'est le seul cas où les deux règles coïncident.
#[test]
fn a_largeurs_inegales_chaque_bloc_garde_sa_part() {
    for passage in Passage::TOUS {
        for bandes in [&[(1, A), (9, B)][..], &[(1, A), (3, B), (2, C)][..]] {
            let w: u32 = bandes.iter().map(|(l, _)| l).sum();
            let t = degrade(
                bandes,
                [0, 0, 0],
                [600, 0, 0],
                FormeDegrade::Plan,
                passage,
                true,
            )
            .compiler();
            let mut compte = vec![0usize; bandes.len()];
            for x in 0..600 {
                for y in 0..16 {
                    for z in 0..16 {
                        compte[t.indice(x, y, z, 5).unwrap()] += 1;
                    }
                }
            }
            for (k, &(l, _)) in bandes.iter().enumerate() {
                let part = compte[k] as f64 / (600 * 256) as f64;
                let voulu = l as f64 / w as f64;
                assert!(
                    (part - voulu).abs() < 0.01,
                    "{passage:?} {bandes:?} : bande {k} → {part:.3}, voulu {voulu:.3}"
                );
            }
        }
    }
    // Le profil, tranche par tranche : 1 puis 3 sur 400 blocs, le bord à
    // 100 ; la plus étroite fait 100 blocs, donc le passage va de 50 à 150
    // — du centre de la bande étroite à mi-chemin dans la large. Et la même
    // géométrie à trois ÉCHELLES de largeurs : multiplier toutes les
    // largeurs par un même nombre ne change rien. À largeur 1, une demi-
    // largeur entière vaut zéro — un passage mal calculé n'y laisse aucune
    // trace, il faut des largeurs plus grandes pour le voir.
    type Profil = fn(f64) -> f64;
    let profils: [(Passage, Profil); 2] = [
        (Passage::Lineaire, |f| f),
        (Passage::Doux, |f| f * f * (3.0 - 2.0 * f)),
    ];
    for (passage, voulu) in profils {
        for k in [1u32, 2, 5] {
            let t = degrade(
                &[(k, A), (3 * k, B)],
                [0, 0, 0],
                [400, 0, 0],
                FormeDegrade::Plan,
                passage,
                false,
            )
            .compiler();
            for x in (0..=400).step_by(5) {
                let mut b = 0usize;
                for y in 0..64 {
                    for z in 0..64 {
                        b += (t.indice(x, y, z, 0xC0FFEE) == Some(1)) as usize;
                    }
                }
                let mesure = b as f64 / 4096.0;
                let attendu = voulu(((x as f64 - 50.0) / 100.0).clamp(0.0, 1.0));
                assert!(
                    (mesure - attendu).abs() < 0.03,
                    "{passage:?}, largeurs {k} et {} : en x = {x}, {mesure:.3} au lieu de \
                     {attendu:.3}",
                    3 * k
                );
            }
        }
    }
}

#[test]
fn la_courbe_en_s_est_exacte_aux_points_qui_comptent() {
    assert_eq!(douce(0), 0);
    assert_eq!(douce(1 << 31), 1 << 31, "f = 1/2 rend exactement 1/2");
    assert!(douce(u32::MAX as u64) < 1 << 32);
    // Symétrique : s(1 − f) = 1 − s(f), à l'arrondi du plancher près.
    for f in [1u64 << 20, 1 << 28, 3 << 29, 1 << 31 | 12345] {
        let s = douce(f) as i64;
        let miroir = douce((1u64 << 32) - f) as i64;
        assert!((s + miroir - (1i64 << 32)).abs() <= 1, "f = {f}");
    }
    // Monotone.
    let mut avant = 0;
    for k in 0..=1024u64 {
        let s = douce((k << 22).min(u32::MAX as u64));
        assert!(s >= avant);
        avant = s;
    }
}

#[test]
fn la_sphere_ne_depend_que_de_la_distance() {
    for passage in Passage::TOUS {
        let d = degrade(
            &[(1, A), (2, B), (1, C)],
            [5, 70, -5],
            [5, 70, 25],
            FormeDegrade::Sphere,
            passage,
            false,
        );
        let t = d.compiler();
        // Des cases à la même distance du centre, sur des coquilles prises
        // à toutes les parts du rayon : par permutation et réflexion des
        // axes, toutes ont le même r².
        let mut par_r2: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
        for x in -32i32..=32 {
            for y in -32i32..=32 {
                for z in -32i32..=32 {
                    let r2 = (x * x + y * y + z * z) as i64;
                    let k = t.indice(5 + x, 70 + y, -5 + z, 9).unwrap();
                    if passage == Passage::Net {
                        // Sans tramage, la bande ne dépend QUE de r².
                        let deja = par_r2.entry(r2).or_insert((k, 0));
                        assert_eq!(deja.0, k, "r² = {r2}");
                    } else {
                        let e = par_r2.entry(r2).or_insert((0, 0));
                        e.0 += k;
                        e.1 += 1;
                    }
                }
            }
        }
        if passage != Passage::Net {
            // Le rang moyen MONTE avec la distance, coquille après coquille
            // (regroupées par rayon entier pour avoir des centaines de cases).
            let mut par_rayon: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
            for (r2, (s, n)) in par_r2 {
                let r = (r2 as f64).sqrt().round() as i64;
                let e = par_rayon.entry(r).or_insert((0, 0));
                e.0 += s;
                e.1 += n;
            }
            let moyennes: Vec<f64> = par_rayon
                .values()
                .take(31)
                .map(|(s, n)| *s as f64 / *n as f64)
                .collect();
            for w in moyennes.windows(3) {
                assert!(w[2] + 0.05 >= w[0], "{passage:?} : {moyennes:?}");
            }
            assert!(moyennes[0] < 0.05 && *moyennes.last().unwrap() > 1.95);
        }
    }
}

/// **La racine entière de la sphère, mesurée** : coquille par coquille, la
/// part du bloc suivant doit suivre la distance — en ligne droite pour le
/// linéaire, en S pour le doux. Le chemin le plus délicat du dégradé : une
/// position prise sans la diviser par le rayon, ou décalée d'un centre,
/// passerait les tests de rang et sortirait ici.
#[test]
fn le_long_d_une_sphere_le_passage_suit_la_distance() {
    for (passage, voulu) in [
        (Passage::Lineaire, (|f: f64| f) as fn(f64) -> f64),
        (Passage::Doux, |f: f64| f * f * (3.0 - 2.0 * f)),
    ] {
        // Deux bandes égales sur un rayon de 100 : les centres sont à 25 et
        // à 75 blocs du départ.
        let d = degrade(
            &[(1, A), (1, B)],
            [0, 0, 0],
            [100, 0, 0],
            FormeDegrade::Sphere,
            passage,
            false,
        );
        let t = d.compiler();
        // Un octant suffit : la sphère ne dépend que de la distance.
        let mut coquilles: BTreeMap<i64, (f64, usize, usize)> = BTreeMap::new();
        for x in 0..=100 {
            for y in 0..=100 {
                for z in 0..=100 {
                    let rho = part(&d, [x, y, z]) * 100.0;
                    if rho > 100.0 {
                        continue;
                    }
                    let f = ((rho - 25.0) / 50.0).clamp(0.0, 1.0);
                    let e = coquilles.entry(rho.round() as i64).or_insert((0.0, 0, 0));
                    e.0 += voulu(f);
                    e.1 += (t.indice(x, y, z, 0xBEEF) == Some(1)) as usize;
                    e.2 += 1;
                }
            }
        }
        for (r, (attendu, mesure, n)) in coquilles.range(10..) {
            let (attendu, mesure) = (attendu / *n as f64, *mesure as f64 / *n as f64);
            // Quatre écarts-types, au pire d'une chance de 1/2.
            let tol = 4.0 * 0.5 / (*n as f64).sqrt();
            assert!(
                (mesure - attendu).abs() < tol.max(0.02),
                "{passage:?} à r = {r} : {mesure:.3} au lieu de {attendu:.3} ({n} cases)"
            );
        }
    }
}

#[test]
fn le_depart_et_l_arrivee_tiennent_leurs_blocs() {
    for forme in FormeDegrade::TOUTES {
        for passage in Passage::TOUS {
            for borne in [false, true] {
                let d = degrade(
                    &[(1, A), (1, B), (1, C)],
                    [0, 0, 0],
                    [0, 0, 30],
                    forme,
                    passage,
                    borne,
                );
                let t = d.compiler();
                for seed in 0..64 {
                    assert_eq!(t.indice(0, 0, 0, seed), Some(0));
                    assert_eq!(t.indice(0, 0, 30, seed), Some(2));
                }
                // Au-delà : le dernier bloc, ou rien.
                let au_dela = if borne { None } else { Some(2) };
                assert_eq!(t.indice(0, 0, 31, 0), au_dela);
                assert_eq!(t.indice(0, 0, 90, 0), au_dela);
                if forme == FormeDegrade::Plan {
                    let avant = if borne { None } else { Some(0) };
                    assert_eq!(t.indice(0, 0, -1, 0), avant);
                    // Le plan ne regarde que l'axe : à côté, c'est pareil.
                    assert_eq!(t.indice(400, -300, 0, 0), Some(0));
                    assert_eq!(t.indice(-77, 12, 30, 0), Some(2));
                } else {
                    // La sphère regarde la distance, dans tous les sens.
                    assert_eq!(t.indice(0, 0, -31, 0), au_dela);
                    assert_eq!(t.indice(30, 0, 0, 0), Some(2));
                }
            }
        }
    }
}

#[test]
fn le_tirage_est_rejouable_et_ne_bouge_que_le_tramage() {
    let mk = |passage| {
        degrade(
            &[(1, A), (1, B), (1, C)],
            [0, 0, 0],
            [60, 20, 0],
            FormeDegrade::Plan,
            passage,
            false,
        )
        .compiler()
    };
    let (net, lin) = (mk(Passage::Net), mk(Passage::Lineaire));
    let mut differents = 0;
    let mut tires = 0;
    for x in -5..70 {
        for y in -5..30 {
            for z in 0..4 {
                // Une fonction de la position, rien d'autre : la même case
                // rend la même chose, quel que soit l'ordre de visite.
                assert_eq!(lin.indice(x, y, z, 1), lin.indice(x, y, z, 1));
                // « Net » ignore la graine.
                assert_eq!(net.indice(x, y, z, 1), net.indice(x, y, z, 2));
                let (a, b) = (lin.indice(x, y, z, 1), lin.indice(x, y, z, 2));
                differents += (a != b) as usize;
                tires += 1;
                // Le tramage ne saute jamais une bande : il hésite entre la
                // bande nette et sa voisine.
                let k = net.indice(x, y, z, 0).unwrap() as i64;
                assert!((a.unwrap() as i64 - k).abs() <= 1);
            }
        }
    }
    assert!(
        differents > tires / 20,
        "une autre graine, un autre tramage"
    );
}

#[test]
fn le_tramage_ne_recopie_pas_un_melange_de_la_meme_graine() {
    // Un mélange 1:1 puis un dégradé de la même graine : sans sel propre, le
    // dégradé tirerait « suivant » exactement sur les cases où le mélange a
    // tiré son premier bloc.
    let m = Motif::melange(vec![(1, A), (1, B)]);
    let tm = m.tirage().unwrap();
    let d = degrade(
        &[(1, A), (1, B)],
        [0, 0, 0],
        [0, 0, 4000],
        FormeDegrade::Plan,
        Passage::Lineaire,
        false,
    );
    let td = d.compiler();
    // Au milieu du dégradé, la chance du suivant est 1/2 : si les deux
    // tirages étaient le même, ils seraient d'accord partout.
    let mut accord = 0;
    let n = 64 * 64;
    for x in 0..64 {
        for y in 0..64 {
            accord += (tm.indice(x, y, 2000, 5) == td.indice(x, y, 2000, 5)) as usize;
        }
    }
    let p = accord as f64 / n as f64;
    assert!((p - 0.5).abs() < 0.05, "accord {p:.3}");
}

#[test]
fn une_largeur_nulle_disparait() {
    let avec = degrade(
        &[(0, D), (1, A), (0, D), (1, B)],
        [0, 0, 0],
        [20, 0, 0],
        FormeDegrade::Plan,
        Passage::Lineaire,
        false,
    );
    let sans = degrade(
        &[(1, A), (1, B)],
        [0, 0, 0],
        [20, 0, 0],
        FormeDegrade::Plan,
        Passage::Lineaire,
        false,
    );
    assert_eq!(avec, sans);
}

#[test]
fn ce_que_l_arithmetique_ne_tiendrait_pas_est_refuse_et_nomme() {
    let ok = |b: Vec<(u32, StateId)>, v: [i32; 3]| {
        Degrade::nouveau(b, [0, 0, 0], v, FormeDegrade::Plan, Passage::Net, false)
    };
    let r = ok(vec![(1, A)], [0, 0, 0]).unwrap_err();
    assert_eq!(r.champ, "vers");
    assert!(r.raison.contains("même case"), "{}", r.raison);
    let r = ok(vec![(1, A)], [AXE_MAX as i32 + 1, 0, 0]).unwrap_err();
    assert_eq!(r.champ, "vers");
    assert!(r.raison.contains("sur x"), "{}", r.raison);
    assert!(ok(
        vec![(1, A)],
        [AXE_MAX as i32, -(AXE_MAX as i32), AXE_MAX as i32]
    )
    .is_ok());
    let r = ok(vec![(1, A); BANDES_MAX + 1], [1, 0, 0]).unwrap_err();
    assert_eq!(r.champ, "blocs");
    let r = ok(vec![(LARGEUR_MAX as u32, A), (1, B)], [1, 0, 0]).unwrap_err();
    assert_eq!(r.champ, "blocs");
    assert!(ok(vec![(LARGEUR_MAX as u32 - 1, A), (1, B)], [1, 0, 0]).is_ok());
}

#[test]
fn aux_plafonds_rien_ne_deborde() {
    // Le profil de test VÉRIFIE les débordements : un calcul qui sort de son
    // type panique ici au lieu de rendre une bande fausse en silence. Les
    // pires cas : l'axe le plus long sur les trois axes, la largeur totale
    // maximale sur le plus de bandes, et des cases au bout du monde — et au
    // bout d'un `i32`, qu'un fichier de région forgé peut nommer.
    let mut bandes = vec![(1u32, A); BANDES_MAX - 1];
    bandes.push((LARGEUR_MAX as u32 - (BANDES_MAX as u32 - 1), B));
    let m = AXE_MAX as i32;
    let loin = [
        i32::MIN,
        -30_000_000,
        -2048,
        0,
        1,
        2047,
        30_000_000,
        i32::MAX,
    ];
    let departs = [
        (
            [-29_999_999, -64, 29_999_999],
            [-29_999_999 + m, -64 + m, 29_999_999 - m],
        ),
        ([i32::MIN, i32::MAX - m, 0], [i32::MIN + m, i32::MAX, -m]),
    ];
    for (depuis, vers) in departs {
        for forme in FormeDegrade::TOUTES {
            for passage in Passage::TOUS {
                for borne in [false, true] {
                    let d = Degrade::nouveau(bandes.clone(), depuis, vers, forme, passage, borne)
                        .unwrap();
                    let t = d.compiler();
                    for &x in &loin {
                        for &y in &loin {
                            for &z in &loin {
                                if let Some(k) = t.indice(x, y, z, u64::MAX) {
                                    assert!(k < BANDES_MAX);
                                }
                                let _ = t.bande_nette(x, y, z);
                            }
                        }
                    }
                    // Et le long de l'axe, là où le tramage travaille.
                    for k in 0..=256i64 {
                        let p = |a: usize| {
                            (depuis[a] as i64 + (vers[a] as i64 - depuis[a] as i64) * k / 256)
                                as i32
                        };
                        let _ = t.indice(p(0), p(1), p(2), k as u64);
                    }
                }
            }
        }
    }
}

#[test]
fn un_degrade_sans_bloc_ne_touche_a_rien() {
    for forme in FormeDegrade::TOUTES {
        let t = degrade(&[], [0, 0, 0], [5, 0, 0], forme, Passage::Lineaire, false).compiler();
        assert_eq!(t.bandes(), 0);
        for x in -3..9 {
            assert_eq!(t.indice(x, 0, 0, 1), None);
            assert_eq!(t.bande_nette(x, 0, 0), None);
        }
    }
}

/// Les graduations d'un aperçu tombent là où le dégradé NET change de bloc :
/// lues sur le dessin, mesurées sur les cases.
#[test]
fn les_graduations_tombent_sur_les_changements_de_bloc() {
    for bandes in [
        vec![(1, A), (1, B), (1, C), (1, D)],
        vec![(3, A), (1, B)],
        vec![(2, A), (5, B), (1, C)],
    ] {
        let w: u32 = bandes.iter().map(|(l, _)| l).sum();
        let long = 10 * w as i32;
        let d = degrade(
            &bandes,
            [0, 0, 0],
            [long, 0, 0],
            FormeDegrade::Plan,
            Passage::Net,
            false,
        );
        let t = d.compiler();
        let debuts = t.debuts_de_bande();
        assert_eq!(debuts.len(), bandes.len());
        assert_eq!(debuts[0], 0.0);
        for (k, f) in debuts.iter().enumerate().skip(1) {
            let x = (f * long as f32).round() as i32;
            assert_eq!(
                t.bande_nette(x, 0, 0),
                Some(k),
                "{bandes:?} : graduation {k} en {x}"
            );
            assert_eq!(
                t.bande_nette(x - 1, 0, 0),
                Some(k - 1),
                "{bandes:?} : juste avant {k}"
            );
        }
    }
}

#[test]
fn un_degrade_se_simplifie_comme_un_melange() {
    let d = |b: &[(u32, StateId)], borne| {
        Motif::degrade(degrade(
            b,
            [0, 0, 0],
            [9, 0, 0],
            FormeDegrade::Plan,
            Passage::Net,
            borne,
        ))
    };
    assert_eq!(d(&[], false), Motif::Garder);
    assert_eq!(d(&[(0, A)], false), Motif::Garder);
    assert_eq!(d(&[(3, A)], false), Motif::Bloc(A));
    // Borné, un seul bloc découpe encore l'espace : il reste un dégradé.
    assert!(matches!(d(&[(3, A)], true), Motif::Degrade(_)));
    assert!(matches!(d(&[(1, A), (1, B)], false), Motif::Degrade(_)));
    // Ses états, dans l'ORDRE — le rang que l'étage bloc indexe.
    assert_eq!(d(&[(1, C), (2, A), (1, C)], false).etats(), vec![C, A, C]);
}

// ── la jonction avec l'étage bloc ───────────────────────────────────────────

fn section(indices: &[u16], palette: &[StateId]) -> Section {
    let mut s = Section {
        y: 0,
        palette: palette.to_vec(),
        bits: bits_for(palette.len()),
        data: Box::new([]),
        packing: Packing::NoStraddle,
    };
    s.repack(indices);
    s
}

fn etats(s: &Section) -> Vec<StateId> {
    s.unpack().iter().map(|&i| s.palette[i as usize]).collect()
}

/// **Le chemin rapide contre le chemin lent**, au bloc près : l'étage bloc
/// générique sur son tireur contre `Motif::choisir`, case par case.
#[test]
fn l_etage_bloc_rend_ce_que_le_chemin_lent_rend() {
    const AIR: StateId = 0;
    const PIERRE: StateId = 1;
    // De l'air et de la pierre en damier irrégulier : le masque « bâti » doit
    // laisser l'air.
    let mut n = 0x9E37_79B9u32;
    let idx: Vec<u16> = (0..VOL)
        .map(|_| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 16).is_multiple_of(3) as u16
        })
        .collect();
    let pos = SectionPos { x: -2, y: 4, z: 1 };
    let base = [pos.x * 16, pos.y * 16, pos.z * 16];
    for forme in FormeDegrade::TOUTES {
        for passage in Passage::TOUS {
            for borne in [false, true] {
                let d = degrade(
                    &[(2, A), (1, B), (3, C), (1, PIERRE)],
                    [base[0] + 2, base[1] - 3, base[2] + 5],
                    [base[0] + 13, base[1] + 19, base[2] + 9],
                    forme,
                    passage,
                    borne,
                );
                let plan = Plan::nouveau(
                    Masque::Non(Box::new(Masque::parmi(vec![AIR]))),
                    Motif::degrade(d),
                )
                .avec_seed(42)
                .en_comptant();
                // Une sélection qui BORDE la section : l'étage bloc, avec et
                // sans test par case.
                for sel in [
                    BBox::new(
                        BlockPos::new(base[0] + 1, base[1] + 2, base[2]),
                        BlockPos::new(base[0] + 14, base[1] + 15, base[2] + 11),
                    ),
                    BBox::new(
                        BlockPos::new(base[0], base[1], base[2]),
                        BlockPos::new(base[0] + 15, base[1] + 15, base[2] + 15),
                    ),
                ] {
                    let mut s = section(&idx, &[AIR, PIERRE]);
                    let avant = etats(&s);
                    let r = plan.appliquer(&mut s, &sel, pos);
                    // Ce dégradé-ci est plus court que la section : elle
                    // traverse ses bandes, donc chaque case se tire.
                    assert_eq!(r.etage, Etage::Bloc, "ce dégradé traverse la section");
                    let apres = etats(&s);
                    let mut changes = 0u64;
                    for y in 0..16 {
                        for z in 0..16 {
                            for x in 0..16 {
                                let i = (y << 8) | (z << 4) | x;
                                let p = BlockPos::new(
                                    base[0] + x as i32,
                                    base[1] + y as i32,
                                    base[2] + z as i32,
                                );
                                let voulu = if sel.contains(p) && avant[i] != AIR {
                                    plan.motif.choisir(p.x, p.y, p.z, 42, avant[i])
                                } else {
                                    avant[i]
                                };
                                assert_eq!(
                                    apres[i], voulu,
                                    "{forme:?} {passage:?} {borne} en {p:?}"
                                );
                                changes += (voulu != avant[i]) as u64;
                            }
                        }
                    }
                    assert_eq!(r.blocs, Some(changes), "le compte est exact au bloc près");
                }
            }
        }
    }
}

/// **Une section qui tient dans une bande pure prend l'étage palette, et rend
/// ce que le chemin lent rend** — case par case, compte compris. Des dégradés
/// tirés au hasard : plans et sphères, les trois passages, bornés ou non, des
/// bandes de largeurs inégales ; des sections posées un peu partout le long
/// de leur axe — dans une bande, à cheval sur un passage, au-delà d'un bout
/// borné —, pleines de pierre ou mêlées d'air, couvertes entières ou
/// bordées. Le verdict annonce l'étage pris, et chaque étage doit servir :
/// un croisement où le raccourci ne se prendrait jamais ne prouverait rien.
#[test]
fn une_section_dans_une_bande_pure_rend_le_chemin_lent() {
    const AIR: StateId = 0;
    const PIERRE: StateId = 1;
    let mut graine = 0x1234_5678u32;
    let mut tirer = |n: u32| -> u32 {
        graine = graine.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (graine >> 8) % n.max(1)
    };
    let mut n = 0x9E37_79B9u32;
    let mele: Vec<u16> = (0..VOL)
        .map(|_| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 16).is_multiple_of(3) as u16
        })
        .collect();
    let mut vus: BTreeMap<String, usize> = BTreeMap::new();
    for cas in 0..1200 {
        let mut forme = FormeDegrade::TOUTES[tirer(2) as usize];
        let passage = Passage::TOUS[tirer(3) as usize];
        let mut borne = tirer(3) == 0;
        let mut bandes: Vec<(u32, StateId)> = (0..1 + tirer(4))
            .map(|k| (1 + tirer(60), [A, B, C, D][k as usize % 4]))
            .collect();
        let mut depuis = [
            tirer(160) as i32 - 80,
            tirer(160) as i32 - 80,
            tirer(160) as i32 - 80,
        ];
        let mut vers = depuis;
        vers[tirer(3) as usize] += 20 + tirer(300) as i32;
        if tirer(2) == 0 {
            vers[tirer(3) as usize] -= tirer(200) as i32;
        }
        if vers == depuis {
            vers[0] += 1;
        }
        // Le premier cas est écrit à la main : une sphère COURTE centrée au
        // milieu de la section 0. Sa première bande finit à r² ≈ 139, et la
        // section s'étend du centre à r² = 192 — le plus petit écart y est
        // NUL, pas celui du bout le plus proche (49 par axe, soit 147), qui
        // la croirait toute dans la dernière bande.
        if cas == 0 {
            (forme, borne, depuis, vers) = (FormeDegrade::Sphere, false, [8, 8, 8], [63, 8, 8]);
            bandes = vec![(1, A), (6, B)];
        }
        let d = degrade(&bandes, depuis, vers, forme, passage, borne);
        let plan = Plan::nouveau(
            Masque::Non(Box::new(Masque::parmi(vec![AIR]))),
            Motif::degrade(d),
        )
        .avec_seed(42)
        .en_comptant();
        // La moitié des sections le long de l'AXE, de −20 % à 120 % de sa
        // longueur : c'est là que les frontières de bande traversent les
        // sections, à toutes les cases près — et le départ, centre d'une
        // sphère, tombe dans l'une d'elles. L'autre moitié, n'importe où.
        let pos = if cas == 0 {
            SectionPos { x: 0, y: 0, z: 0 }
        } else if cas % 2 == 0 {
            let t = tirer(1400) as i64 - 200;
            let p: Vec<i32> = (0..3)
                .map(|a| {
                    let le_long = (vers[a] - depuis[a]) as i64 * t / 1000;
                    (depuis[a] as i64 + le_long) as i32 + tirer(17) as i32 - 8
                })
                .collect();
            SectionPos {
                x: p[0].div_euclid(16),
                y: p[1].div_euclid(16),
                z: p[2].div_euclid(16),
            }
        } else {
            SectionPos {
                x: tirer(40) as i32 - 20,
                y: tirer(40) as i32 - 20,
                z: tirer(40) as i32 - 20,
            }
        };
        let base = [pos.x * 16, pos.y * 16, pos.z * 16];
        let entiere = BBox::new(
            BlockPos::new(base[0], base[1], base[2]),
            BlockPos::new(base[0] + 15, base[1] + 15, base[2] + 15),
        );
        let bordee = BBox::new(
            BlockPos::new(base[0] + 1, base[1], base[2]),
            BlockPos::new(base[0] + 15, base[1] + 15, base[2] + 14),
        );
        for sel in [entiere, bordee] {
            for pleine in [true, false] {
                let mut s = if pleine {
                    Section::uniform(0, PIERRE)
                } else {
                    section(&mele, &[AIR, PIERRE])
                };
                let avant = etats(&s);
                let verdict = plan.etage(&s, &sel, pos);
                let r = plan.appliquer(&mut s, &sel, pos);
                assert_eq!(
                    r.etage, verdict,
                    "cas {cas} : le verdict annonce l'étage pris"
                );
                *vus.entry(format!("{:?}", r.etage)).or_default() += 1;
                let apres = etats(&s);
                let mut changes = 0u64;
                for (i, (&a, &b)) in avant.iter().zip(&apres).enumerate() {
                    let p = BlockPos::new(
                        base[0] + (i & 15) as i32,
                        base[1] + (i >> 8) as i32,
                        base[2] + ((i >> 4) & 15) as i32,
                    );
                    let voulu = if sel.contains(p) && a != AIR {
                        plan.motif.choisir(p.x, p.y, p.z, 42, a)
                    } else {
                        a
                    };
                    assert_eq!(b, voulu, "cas {cas}, {:?}, en {p:?}", r.etage);
                    changes += u64::from(voulu != a);
                }
                assert_eq!(
                    r.blocs,
                    Some(changes),
                    "cas {cas}, {:?} : le compte",
                    r.etage
                );
            }
        }
    }
    for etage in ["Section", "Palette", "Complement", "Bloc"] {
        assert!(
            vus.get(etage).copied().unwrap_or(0) >= 20,
            "l'étage {etage} doit servir : {vus:?}"
        );
    }
    // Et là où il DOIT se prendre : avant le départ et au-delà de l'arrivée
    // d'un dégradé qui n'est pas borné, la première et la dernière bande
    // couvrent tout — mais pas au milieu d'un passage.
    let d = degrade(
        &[(1, A), (1, B), (1, C)],
        [0, 0, 0],
        [96, 0, 0],
        FormeDegrade::Plan,
        Passage::Lineaire,
        false,
    );
    let plan = Plan::nouveau(Masque::Tout, Motif::degrade(d));
    let s = section(&mele, &[AIR, PIERRE]);
    let tout = BBox::new(
        BlockPos::new(-100_000, -64, -100_000),
        BlockPos::new(100_000, 319, 100_000),
    );
    // Le masque accepte tout : la section entière prend la bande, d'un coup.
    for (x, voulu) in [
        (-40, Etage::Section),
        (40, Etage::Section),
        (2, Etage::Bloc),
    ] {
        let pos = SectionPos { x, y: 0, z: 0 };
        assert_eq!(plan.etage(&s, &tout, pos), voulu, "la section {x}");
    }
}

// ── la jonction avec le catalogue et l'exécuteur ────────────────────────────

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

fn params(blocs: &str, depuis: [i32; 3], vers: [i32; 3], choix: &[(&str, &str)]) -> Params {
    let mut p = Params::new();
    p.poser(
        "blocs",
        Valeur::Melange(tf_ops::catalogue::lire_melange(blocs).unwrap()),
    );
    p.poser("depuis", Valeur::Vecteur(depuis));
    p.poser("vers", Valeur::Vecteur(vers));
    for (nom, mot) in choix {
        p.poser(nom, Valeur::texte(mot));
    }
    p
}

/// **Chaque forme et chaque passage ont leur mot**, et le mot mène à eux :
/// les listes du catalogue DÉRIVENT des `nom`, index par index — une
/// variante ajoutée sans allonger la liste serait inatteignable, et rien
/// d'autre ne le dirait.
#[test]
fn chaque_forme_et_chaque_passage_ont_leur_mot() {
    use tf_ops::catalogue::{degrade_de, FORMES_DE_DEGRADE, PASSAGES};
    assert_eq!(FORMES_DE_DEGRADE.len(), FormeDegrade::TOUTES.len());
    assert_eq!(PASSAGES.len(), Passage::TOUS.len());
    let mut i = Interner::new();
    for forme in FormeDegrade::TOUTES {
        assert!(FORMES_DE_DEGRADE.contains(&forme.nom()), "{forme:?}");
        for passage in Passage::TOUS {
            assert!(PASSAGES.contains(&passage.nom()), "{passage:?}");
            let p = params(
                "1:stone,1:andesite",
                [0, 0, 0],
                [0, 9, 0],
                &[("forme", forme.nom()), ("passage", passage.nom())],
            );
            let d = degrade_de(&p, &mut i).unwrap();
            assert_eq!((d.forme(), d.passage()), (forme, passage));
        }
    }
}

#[test]
fn les_choix_se_tapent_sans_accent_et_un_mot_inconnu_est_refuse() {
    let mut i = Interner::new();
    let p = params(
        "1:stone,1:andesite",
        [0, 0, 0],
        [0, 9, 0],
        &[("forme", "SPHERE"), ("passage", "lineaire")],
    );
    let t = construire("degrade", &p, &mut i).unwrap();
    let Travail::Direct { plan, .. } = t else {
        panic!("un dégradé est un plan")
    };
    let Motif::Degrade(d) = &plan.motif else {
        panic!("deux blocs font un dégradé")
    };
    assert_eq!(d.forme(), FormeDegrade::Sphere);
    assert_eq!(d.passage(), Passage::Lineaire);
    // Les défauts du descripteur, et « bouts » qui se lit en « borné ».
    for (choix, borne) in [(&[][..], false), (&[("bouts", "rien")][..], true)] {
        let p = params("1:stone,1:andesite", [0, 0, 0], [0, 9, 0], choix);
        let Travail::Direct { plan, .. } = construire("degrade", &p, &mut i).unwrap() else {
            panic!("un dégradé est un plan")
        };
        let Motif::Degrade(d) = &plan.motif else {
            panic!("deux blocs font un dégradé")
        };
        assert_eq!(d.forme(), FormeDegrade::Plan);
        assert_eq!(d.passage(), Passage::Lineaire);
        assert_eq!(d.borne(), borne, "{choix:?}");
        assert!(
            !plan.masque.accepte(i.intern("minecraft:air")),
            "« bâti » par défaut"
        );
    }
    let p = params("1:stone,1:dirt", [0, 0, 0], [0, 9, 0], &[("forme", "cube")]);
    match construire("degrade", &p, &mut i) {
        Err(Erreur::BlocInvalide { nom, raison, .. }) => {
            assert_eq!(nom, "forme");
            assert!(
                raison.contains("plan") && raison.contains("sphère"),
                "{raison}"
            );
        }
        r => panic!("un mot inconnu doit être refusé : {r:?}"),
    }
    let p = params("1:stone", [3, 3, 3], [3, 3, 3], &[]);
    match construire("degrade", &p, &mut i) {
        Err(Erreur::BlocInvalide { nom, .. }) => assert_eq!(nom, "vers"),
        r => panic!("deux fois la même case doit être refusé : {r:?}"),
    }
}

fn noms(st: &Staging<MemorySource, MemorySource>, b: &BBox) -> Vec<(BlockPos, String)> {
    let mut i = Interner::new();
    let p = copier(st, &SURFACE, Folder::Region, b, &mut i).unwrap();
    let mut out = Vec::new();
    let mut k = 0;
    for y in b.min.y..=b.max.y {
        for z in b.min.z..=b.max.z {
            for x in b.min.x..=b.max.x {
                out.push((
                    BlockPos::new(x, y, z),
                    i.resolve(p.blocs[k]).unwrap().to_string(),
                ));
                k += 1;
            }
        }
    }
    out
}

/// **Sur un vrai monde, par le chemin d'un hôte** : le bâti prend les blocs
/// du dégradé dans l'ORDRE de la hauteur, l'air reste de l'air — ou se
/// remplit aussi quand on le demande.
#[test]
fn sur_un_monde_le_bati_prend_le_degrade_et_l_air_reste() {
    let t = Terrain {
        side: 2,
        sections: 6,
        ..Terrain::default()
    };
    let sel = BBox::new(BlockPos::new(0, -64, 0), BlockPos::new(31, 31, 31));
    for cible in ["bâti", "tout"] {
        let src = MemorySource::new();
        src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
        let st = Staging::new(src, MemorySource::new());
        let avant = noms(&st, &sel);
        let mut i = Interner::new();
        let p = params(
            "1:minecraft:white_wool,1:minecraft:gray_wool,1:minecraft:black_wool",
            [0, -64, 0],
            [0, 31, 0],
            &[("passage", "net"), ("cible", cible)],
        );
        let travail = construire("degrade", &p, &mut i).unwrap();
        executer(
            &travail,
            &st,
            &SURFACE,
            Folder::Region,
            &sel,
            &mut i,
            &Options::default(),
        )
        .unwrap();
        let apres = noms(&st, &sel);
        let mut vus = [0usize; 3];
        for ((c, a), (_, b)) in avant.iter().zip(&apres) {
            let air = a.ends_with("air");
            if air && cible == "bâti" {
                assert_eq!(a, b, "l'air reste de l'air en {c:?}");
                continue;
            }
            // Trois bandes égales sur 96 blocs de haut : 32 chacune.
            let k = ((c.y + 64) / 32) as usize;
            let voulu = [
                "minecraft:white_wool",
                "minecraft:gray_wool",
                "minecraft:black_wool",
            ][k];
            assert_eq!(b, voulu, "en {c:?} ({cible})");
            vus[k] += 1;
        }
        assert!(vus.iter().all(|&n| n > 0), "{cible} : {vus:?}");
    }
}
