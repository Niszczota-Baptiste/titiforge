//! **L'outil Chemin, sans écran** : la courbe, ses cases, ses plafonds.
//!
//! Chaque propriété se croise à un calcul INDÉPENDANT écrit ici — la capsule
//! en entiers, la flèche d'une chaînette résolue sur une autre variable, le
//! point de Bézier en t = ½ — jamais à une relecture du module.

use std::collections::{HashMap, HashSet};

use tf_app::chemin::{
    apercu, cases, cases_plafonnees, echantillonner, segment_discret, simplifier, Courbe,
    ReglageChemin, Section, LONGUEUR_MAX, NOEUDS_MAX, PAS, POINTS_APERCU_MAX,
};
use tf_world::coords::{BlockPos, Height};

fn bp(c: [i32; 3]) -> BlockPos {
    BlockPos::new(c[0], c[1], c[2])
}

fn noeuds(c: &[[i32; 3]]) -> Vec<BlockPos> {
    c.iter().map(|&c| bp(c)).collect()
}

fn reglage(courbe: Courbe) -> ReglageChemin {
    ReglageChemin {
        courbe,
        ..ReglageChemin::default()
    }
}

fn epais(courbe: Courbe, rayon: u32, section: Section) -> ReglageChemin {
    ReglageChemin {
        courbe,
        rayon,
        section,
        ..ReglageChemin::default()
    }
}

/// Les cases posées — et leurs bornes, qui doivent être EXACTES.
fn poser(c: &[[i32; 3]], r: &ReglageChemin) -> HashSet<[i32; 3]> {
    let (bornes, e) = cases(&noeuds(c), r, Height::MODERNE).unwrap();
    assert_eq!(
        Some(bornes),
        e.bornes(),
        "des bornes qui ne sont pas celles des cases"
    );
    e.cases().map(|p| [p.x, p.y, p.z]).collect()
}

fn erreur(c: &[[i32; 3]], r: &ReglageChemin) -> String {
    match cases(&noeuds(c), r, Height::MODERNE) {
        Ok((_, e)) => panic!("{} case(s) là où un refus était attendu", e.len()),
        Err(m) => m,
    }
}

fn cheb(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|k| (a[k] - b[k]).abs()).max().unwrap()
}

fn centre(c: [i32; 3]) -> [f64; 3] {
    c.map(|v| f64::from(v) + 0.5)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// La distance d'un point à un segment, écrite ici à part.
fn dist_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let u: Vec<f64> = (0..3).map(|k| b[k] - a[k]).collect();
    let w: Vec<f64> = (0..3).map(|k| p[k] - a[k]).collect();
    let uu: f64 = u.iter().map(|v| v * v).sum();
    let t = (w.iter().zip(&u).map(|(x, y)| x * y).sum::<f64>() / uu).clamp(0.0, 1.0);
    let q = [a[0] + u[0] * t, a[1] + u[1] * t, a[2] + u[2] * t];
    dist(p, q)
}

/// Un ensemble de cases d'UN seul tenant, à vingt-six voisins.
fn d_un_tenant(v: &HashSet<[i32; 3]>) -> bool {
    let Some(&depart) = v.iter().next() else {
        return true;
    };
    let mut vu = HashSet::from([depart]);
    let mut pile = vec![depart];
    while let Some(c) = pile.pop() {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                    if v.contains(&n) && vu.insert(n) {
                        pile.push(n);
                    }
                }
            }
        }
    }
    vu.len() == v.len()
}

/// **La capsule en ENTIERS** : coordonnées doublées, les centres de case
/// tombent sur des entiers et la comparaison au rayon est exacte.
fn dans_la_capsule(c: [i32; 3], a: [i32; 3], b: [i32; 3], rayon: u32) -> bool {
    let d = |v: [i32; 3]| v.map(|x| 2 * i128::from(x) + 1);
    let (c, a, b) = (d(c), d(a), d(b));
    let u: [i128; 3] = std::array::from_fn(|k| b[k] - a[k]);
    let w: [i128; 3] = std::array::from_fn(|k| c[k] - a[k]);
    let r2 = (2 * i128::from(rayon) + 1).pow(2);
    let uu: i128 = (0..3).map(|k| u[k] * u[k]).sum();
    let wu: i128 = (0..3).map(|k| w[k] * u[k]).sum();
    let ww: i128 = (0..3).map(|k| w[k] * w[k]).sum();
    if wu <= 0 {
        ww <= r2
    } else if wu >= uu {
        (0..3).map(|k| (c[k] - b[k]).pow(2)).sum::<i128>() <= r2
    } else {
        ww * uu - wu * wu <= r2 * uu
    }
}

#[test]
fn un_segment_discret_avance_d_une_case_par_pas() {
    let paires: [([i64; 3], [i64; 3]); 8] = [
        ([0, 0, 0], [10, 3, -2]),
        ([5, 5, 5], [5, 5, 5]),
        ([-7, 64, 3], [4, 60, -20]),
        ([0, 0, 0], [0, -9, 0]),
        ([1, 2, 3], [4, 5, 6]),
        ([0, 0, 0], [3, 7, 7]),
        ([-1, -1, -1], [-12, -1, 5]),
        ([0, 0, 0], [7, 2, 0]),
    ];
    for (a, b) in paires {
        let s = segment_discret(a, b);
        let d: [i64; 3] = std::array::from_fn(|k| b[k] - a[k]);
        let n = d.iter().map(|v| v.abs()).max().unwrap();
        let dominant = (0..3).max_by_key(|&k| d[k].abs()).unwrap();
        assert_eq!(s.len() as i64, n + 1, "{a:?} → {b:?}");
        assert_eq!((s[0], *s.last().unwrap()), (a, b));
        for w in s.windows(2) {
            assert!((0..3).all(|k| (w[1][k] - w[0][k]).abs() <= 1), "{w:?}");
            assert_eq!((w[1][dominant] - w[0][dominant]).abs(), 1, "{w:?}");
        }
        // Chaque case est la plus proche de la droite idéale, axe par axe.
        for (i, c) in s.iter().enumerate() {
            for k in 0..3 {
                let ideal = a[k] as f64 + d[k] as f64 * i as f64 / n.max(1) as f64;
                assert!((c[k] as f64 - ideal).abs() <= 0.5, "{c:?} loin de {ideal}");
            }
        }
    }
}

#[test]
fn la_droite_relie_les_noeuds_case_a_case() {
    let c = [[0, 64, 0], [12, 64, 5], [12, 70, -3], [-4, 66, -3]];
    let v = poser(&c, &reglage(Courbe::Droite));
    for n in c {
        assert!(v.contains(&n), "le nœud {n:?} manque");
    }
    // Trois segments qui ne se touchent qu'à leurs bouts : une case par pas.
    let attendu: i32 = c.windows(2).map(|w| cheb(w[0], w[1])).sum::<i32>() + 1;
    assert_eq!(v.len() as i32, attendu);
    assert!(d_un_tenant(&v));
}

#[test]
fn une_boucle_se_referme() {
    let carre = [[0, 64, 0], [10, 64, 0], [10, 64, 10], [0, 64, 10]];
    let ouvert = poser(&carre, &reglage(Courbe::Droite));
    let ferme = poser(
        &carre,
        &ReglageChemin {
            boucle: true,
            ..reglage(Courbe::Droite)
        },
    );
    assert_eq!(ouvert.len(), 31);
    assert_eq!(ferme.len(), 40, "le périmètre du carré");
    assert!(ferme.is_superset(&ouvert));
    // Revenir cliquer le premier nœud ne double pas le côté de retour.
    let mut revenu = carre.to_vec();
    revenu.push(carre[0]);
    let r = ReglageChemin {
        boucle: true,
        ..reglage(Courbe::Droite)
    };
    assert_eq!(poser(&revenu, &r), ferme);

    // Une courbe bouclée finit là où elle commence, en atteignant chaque
    // nœud — le premier deux fois.
    let r = ReglageChemin {
        boucle: true,
        ..reglage(Courbe::CatmullRom)
    };
    let e = echantillonner(&noeuds(&carre), &r).unwrap();
    assert_eq!(e.points.first(), e.points.last());
    assert_eq!(e.atteints.len(), carre.len() + 1);
    let ouverte = echantillonner(&noeuds(&carre), &reglage(Courbe::CatmullRom)).unwrap();
    assert!(e.longueur() > ouverte.longueur() + 9.0);
}

#[test]
fn catmull_rom_passe_par_chaque_noeud() {
    let c = [
        [0, 64, 0],
        [10, 70, 4],
        [20, 64, -6],
        [32, 75, 0],
        [40, 64, 12],
    ];
    let r = reglage(Courbe::CatmullRom);
    let e = echantillonner(&noeuds(&c), &r).unwrap();
    assert_eq!(e.atteints.len(), c.len());
    for (i, &k) in e.atteints.iter().enumerate() {
        assert_eq!(e.points[k], centre(c[i]), "le nœud {i} n'est pas atteint");
    }
    for w in e.points.windows(2) {
        assert!(dist(w[0], w[1]) <= PAS + 1e-12, "{:?}", w);
    }
    let v = poser(&c, &r);
    for n in c {
        assert!(v.contains(&n), "le nœud {n:?} manque");
    }
    assert!(d_un_tenant(&v));
    // Mince : à peu près une case par pas de l'axe dominant, comme un
    // segment discret — un trait à six voisins en compterait jusqu'à
    // deux fois plus.
    let pas_dominant: f64 = e
        .points
        .windows(2)
        .map(|w| {
            (0..3)
                .map(|k| (w[1][k] - w[0][k]).abs())
                .fold(0.0, f64::max)
        })
        .sum();
    assert!(
        (v.len() as f64) <= pas_dominant * 1.1 + c.len() as f64,
        "{} cases pour {pas_dominant:.1} pas",
        v.len()
    );
}

#[test]
fn deux_noeuds_en_catmull_rom_font_un_segment_discret() {
    // Deux nœuds : les voisins fantômes sont alignés, la courbe est droite —
    // et le trait aminci doit avoir le compte d'un segment discret.
    for (a, b) in [
        ([0, 64, 0], [17, 70, -9]),
        ([3, 64, 3], [-8, 64, 30]),
        ([0, 64, 0], [9, 73, 9]),
        ([0, 60, 0], [5, 80, 2]),
    ] {
        let v = poser(&[a, b], &reglage(Courbe::CatmullRom));
        assert_eq!(v.len() as i32, cheb(a, b) + 1, "{a:?} → {b:?}");
        assert!(v.contains(&a) && v.contains(&b) && d_un_tenant(&v));
    }
}

#[test]
fn une_bezier_n_atteint_que_ses_bouts() {
    let c = [[0, 64, 0], [20, 64, 40], [40, 64, 0]];
    let r = reglage(Courbe::Bezier);
    let e = echantillonner(&noeuds(&c), &r).unwrap();
    assert_eq!(e.atteints, vec![0, e.points.len() - 1]);
    assert_eq!(e.points[0], centre(c[0]));
    assert_eq!(*e.points.last().unwrap(), centre(c[2]));
    // En t = ½, une Bézier de degré deux passe par (P0 + 2 P1 + P2) / 4.
    let milieu = [20.5, 64.5, 20.5];
    let proche = e
        .points
        .iter()
        .map(|&p| dist(p, milieu))
        .fold(f64::INFINITY, f64::min);
    assert!(proche < 1e-9, "à {proche} du point en t = ½");
    let v = poser(&c, &r);
    assert!(v.contains(&c[0]) && v.contains(&c[2]));
    assert!(!v.contains(&c[1]), "le nœud du milieu TIRE la courbe");
    assert!(d_un_tenant(&v));
}

#[test]
fn une_bezier_reste_dans_l_enveloppe_de_ses_noeuds() {
    // Soixante-quatre points de contrôle : un degré où une évaluation naïve
    // perdrait ses chiffres. La courbe reste dans leur enveloppe convexe,
    // donc dans leur boîte.
    let c: Vec<[i32; 3]> = (0..64)
        .map(|i: i32| [i * 3, 64 + (i * 37 % 23), (i * i * 11) % 41 - 20])
        .collect();
    let r = reglage(Courbe::Bezier);
    let e = echantillonner(&noeuds(&c), &r).unwrap();
    for k in 0..3 {
        let lo = c
            .iter()
            .map(|n| f64::from(n[k]) + 0.5)
            .fold(f64::INFINITY, f64::min);
        let hi = c
            .iter()
            .map(|n| f64::from(n[k]) + 0.5)
            .fold(f64::NEG_INFINITY, f64::max);
        for p in &e.points {
            assert!(
                p[k].is_finite() && p[k] >= lo - 1e-9 && p[k] <= hi + 1e-9,
                "{p:?}"
            );
        }
    }
    assert!(d_un_tenant(&poser(&c, &r)));
}

/// La flèche d'un câble de longueur `l` pendu entre deux points à la même
/// hauteur, écartés de `d` : `l = 2a sh(d / 2a)`, résolu en `a` par
/// dichotomie — le module, lui, résout en `u = d / 2a`.
fn fleche(d: f64, l: f64) -> f64 {
    let (mut lo, mut hi) = (0.01f64, 1e6f64);
    for _ in 0..300 {
        let a = 0.5 * (lo + hi);
        if 2.0 * a * (d / (2.0 * a)).sinh() > l {
            lo = a;
        } else {
            hi = a;
        }
    }
    let a = 0.5 * (lo + hi);
    a * ((d / (2.0 * a)).cosh() - 1.0)
}

#[test]
fn une_chainette_pend_de_sa_longueur() {
    let c = [[0, 100, 0], [40, 100, 0]];
    let r = ReglageChemin {
        mou: 20,
        ..reglage(Courbe::Chainette)
    };
    let e = echantillonner(&noeuds(&c), &r).unwrap();
    assert!((e.longueur() - 48.0).abs() < 0.48, "{}", e.longueur());
    let f = fleche(40.0, 48.0);
    let bas = e
        .points
        .iter()
        .min_by(|p, q| p[1].total_cmp(&q[1]))
        .unwrap();
    assert!(
        ((100.5 - bas[1]) - f).abs() < 0.01,
        "flèche {} contre {f}",
        100.5 - bas[1]
    );
    assert!((bas[0] - 20.5).abs() < 0.2, "elle pend au MILIEU : {bas:?}");

    // Retournée, c'est une arche : la même courbe, vers le haut.
    let r = ReglageChemin { arche: true, ..r };
    let e = echantillonner(&noeuds(&c), &r).unwrap();
    let haut = e
        .points
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        ((haut - 100.5) - f).abs() < 0.01,
        "arche de {}",
        haut - 100.5
    );
    assert!((e.longueur() - 48.0).abs() < 0.48);
}

#[test]
fn une_chainette_reste_sous_sa_corde() {
    // Entre deux hauteurs différentes : la longueur demandée, les deux bouts
    // atteints, et tout le câble SOUS la corde — l'arche, dessus.
    let c = [[0, 100, 0], [30, 120, 10]];
    let (a, b) = (centre(c[0]), centre(c[1]));
    let d = ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
    let corde = dist(a, b);
    for arche in [false, true] {
        let r = ReglageChemin {
            mou: 30,
            arche,
            ..reglage(Courbe::Chainette)
        };
        let e = echantillonner(&noeuds(&c), &r).unwrap();
        assert!(
            (e.longueur() - corde * 1.3).abs() < corde * 1.3 * 0.01,
            "{} contre {}",
            e.longueur(),
            corde * 1.3
        );
        assert_eq!(e.points[0], a);
        assert_eq!(*e.points.last().unwrap(), b);
        let mut ecart_max = 0.0f64;
        for p in &e.points {
            let t = ((p[0] - a[0]).powi(2) + (p[2] - a[2]).powi(2)).sqrt() / d;
            let sur_la_corde = a[1] + (b[1] - a[1]) * t;
            let ecart = if arche {
                p[1] - sur_la_corde
            } else {
                sur_la_corde - p[1]
            };
            assert!(ecart > -1e-6, "arche {arche} : {p:?} du mauvais côté");
            ecart_max = ecart_max.max(ecart);
        }
        assert!(ecart_max > 2.0, "un câble à 30 % de mou qui ne pend pas");
    }
}

#[test]
fn une_chainette_tendue_ou_verticale_est_droite() {
    // Sans mou : tendue, donc droite.
    let c = [[0, 100, 0], [40, 110, 7]];
    let r = ReglageChemin {
        mou: 0,
        ..reglage(Courbe::Chainette)
    };
    let e = echantillonner(&noeuds(&c), &r).unwrap();
    let (a, b) = (centre(c[0]), centre(c[1]));
    for p in &e.points {
        assert!(dist_segment(*p, a, b) < 1e-9, "{p:?}");
    }
    // À la verticale, un câble n'a nulle part où pendre.
    let v = poser(
        &[[0, 64, 0], [0, 80, 0]],
        &ReglageChemin {
            mou: 50,
            ..reglage(Courbe::Chainette)
        },
    );
    assert_eq!(v, (64..=80).map(|y| [0, y, 0]).collect());
}

#[test]
fn le_tube_rond_est_la_capsule() {
    let c = [[0, 64, 0], [14, 68, 6], [14, 64, 18]];
    for rayon in [1, 2, 4] {
        let v = poser(&c, &epais(Courbe::Droite, rayon, Section::Ronde));
        let mut attendu = HashSet::new();
        for x in -10..=30 {
            for y in 50..=80 {
                for z in -10..=30 {
                    if c.windows(2)
                        .any(|w| dans_la_capsule([x, y, z], w[0], w[1], rayon))
                    {
                        attendu.insert([x, y, z]);
                    }
                }
            }
        }
        assert_eq!(v.len(), attendu.len(), "rayon {rayon}");
        assert_eq!(v, attendu, "rayon {rayon}");
    }
}

#[test]
fn le_tube_d_une_courbe_contient_son_trait_et_n_en_deborde_pas() {
    let c = [[0, 64, 0], [12, 72, 9], [26, 64, -4], [34, 70, 8]];
    for courbe in [Courbe::CatmullRom, Courbe::Bezier, Courbe::Chainette] {
        let fin = poser(&c, &reglage(courbe));
        let e = echantillonner(&noeuds(&c), &reglage(courbe)).unwrap();
        for rayon in [1, 3] {
            let v = poser(&c, &epais(courbe, rayon, Section::Ronde));
            assert!(
                v.is_superset(&fin),
                "{courbe:?} rayon {rayon} : le trait déborde"
            );
            let r = f64::from(rayon) + 0.5;
            for &cel in &v {
                let p = centre(cel);
                let d = e
                    .points
                    .windows(2)
                    .map(|w| dist_segment(p, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min);
                assert!(d <= r + 0.06, "{courbe:?} : {cel:?} à {d} de la courbe");
            }
            assert!(d_un_tenant(&v));
        }
    }
}

#[test]
fn a_plat_sur_le_plat_est_le_stade() {
    // Sur un niveau, le ruban est le stade horizontal, sur UNE couche.
    let c = [[0, 64, 0], [16, 64, 6], [4, 64, 14]];
    let v = poser(&c, &epais(Courbe::Droite, 2, Section::APlat));
    let mut attendu = HashSet::new();
    for x in -10..=30 {
        for z in -10..=30 {
            if c.windows(2)
                .any(|w| dans_la_capsule([x, 64, z], w[0], w[1], 2))
            {
                attendu.insert([x, 64, z]);
            }
        }
    }
    assert_eq!(v, attendu);
}

#[test]
fn a_plat_sur_une_pente_douce_pose_un_bloc_par_colonne() {
    // Une pente de ½ : une ROUTE — un seul bloc par colonne, à la hauteur
    // de la pente. Un disque balayé en empilerait trois.
    let c = [[0, 64, 0], [24, 76, 0]];
    let v = poser(&c, &epais(Courbe::Droite, 2, Section::APlat));
    let mut colonnes: HashMap<[i32; 2], Vec<i32>> = HashMap::new();
    for &[x, y, z] in &v {
        colonnes.entry([x, z]).or_default().push(y);
    }
    for (col, ys) in &colonnes {
        assert_eq!(ys.len(), 1, "la colonne {col:?} porte {ys:?}");
    }
    for x in 0..=24 {
        let pente = 64.5 + f64::from(x) / 2.0;
        for z in -2..=2 {
            let y = colonnes
                .get(&[x, z])
                .unwrap_or_else(|| panic!("la colonne {x}, {z} est vide"))[0];
            assert!(
                (f64::from(y) + 0.5 - pente).abs() <= 0.5,
                "{x}, {z} : {y} pour une pente à {pente}"
            );
        }
        for z in [-3, 3] {
            assert!(!colonnes.contains_key(&[x, z]), "trop large en {x}, {z}");
        }
    }
    assert!(d_un_tenant(&v));
}

#[test]
fn a_plat_sur_une_pente_raide_reste_d_un_tenant() {
    // Plus raide qu'un bloc par bloc : un bloc par RANGÉE horizontale, sans
    // trou entre deux rangées.
    let c = [[0, 64, 0], [4, 84, 0]];
    let v = poser(&c, &epais(Courbe::Droite, 1, Section::APlat));
    assert!(d_un_tenant(&v));
    for y in 66..=82 {
        for z in -1..=1 {
            let n = v.iter().filter(|c| c[1] == y && c[2] == z).count();
            assert_eq!(n, 1, "la rangée y = {y}, z = {z} porte {n} bloc(s)");
        }
    }
}

#[test]
fn a_plat_a_la_verticale_est_un_puits() {
    let v = poser(
        &[[0, 64, 0], [0, 80, 0]],
        &epais(Courbe::Droite, 2, Section::APlat),
    );
    // Dix-sept couches d'un disque de rayon 2,5 : vingt et une cases.
    assert_eq!(v.len(), 17 * 21);
    assert!(v.iter().all(|c| (64..=80).contains(&c[1])));
}

#[test]
fn le_monde_coupe_ce_qui_en_sort() {
    let v = poser(&[[0, 300, 0], [0, 340, 0]], &reglage(Courbe::Droite));
    assert_eq!(v.len(), 20, "de y = 300 à 319");
    assert!(v.iter().all(|c| c[1] <= 319));
    let m = erreur(&[[0, 330, 0], [10, 340, 0]], &reglage(Courbe::Droite));
    assert!(m.contains("hors de la hauteur"), "{m}");
    // Au bord du domaine : un trait y tient, un tube en sort.
    let bord = [[i32::MAX - 5, 64, 0], [i32::MAX, 64, 0]];
    assert_eq!(poser(&bord, &reglage(Courbe::Droite)).len(), 6);
    let m = erreur(&bord, &epais(Courbe::Droite, 2, Section::Ronde));
    assert!(m.contains("domaine"), "{m}");
}

#[test]
fn les_plafonds_se_disent() {
    let trop: Vec<[i32; 3]> = (0..=NOEUDS_MAX as i32).map(|i| [i, 64, 0]).collect();
    let m = erreur(&trop, &reglage(Courbe::Droite));
    assert!(m.contains("nœuds"), "{m}");
    assert!(poser(&trop[..NOEUDS_MAX], &reglage(Courbe::Droite)).len() == NOEUDS_MAX);
    for c in [vec![[0, 64, 0]], vec![[3, 64, 3], [3, 64, 3]]] {
        let m = erreur(&c, &reglage(Courbe::CatmullRom));
        assert!(m.contains("au moins deux"), "{m}");
    }
    // La longueur est celle de la COURBE : une chaînette à 20 % de mou
    // mesure 1,2 fois sa corde.
    let loin = LONGUEUR_MAX as i32;
    for courbe in Courbe::TOUTES {
        let (oui, non) = match courbe {
            Courbe::Chainette => (13_500, 13_800),
            _ => (loin - 10, loin + 10),
        };
        let m = erreur(&[[0, 64, 0], [non, 64, 0]], &reglage(courbe));
        assert!(m.contains("trop long"), "{courbe:?} : {m}");
        // Sur treize mille blocs, ce câble pend de près de quatre mille : un
        // monde assez haut pour le contenir.
        let haut = Height {
            min_y: -10_000,
            max_y: 10_000,
        };
        let n = noeuds(&[[0, 64, 0], [oui, 64, 0]]);
        let (_, e) = cases(&n, &reglage(courbe), haut).unwrap();
        assert!(e.len() > oui as u64, "{courbe:?} : {} case(s)", e.len());
    }
    // Le poids : jugé AVANT de balayer pour un tube, compté pour un trait.
    let n = noeuds(&[[0, 64, 0], [100, 64, 0]]);
    let tube = epais(Courbe::Droite, 3, Section::Ronde);
    let m = cases_plafonnees(&n, &tube, Height::MODERNE, 1000).unwrap_err();
    assert!(m.contains("trop lourd") && m.contains("environ"), "{m}");
    assert!(cases_plafonnees(&n, &tube, Height::MODERNE, 10_000).is_ok());
    let trait_fin = reglage(Courbe::Droite);
    let m = cases_plafonnees(&n, &trait_fin, Height::MODERNE, 100).unwrap_err();
    assert!(m.contains("trop lourd"), "{m}");
    assert_eq!(
        cases_plafonnees(&n, &trait_fin, Height::MODERNE, 101)
            .unwrap()
            .1
            .len(),
        101
    );
}

#[test]
fn l_apercu_tient_son_plafond_et_ses_noeuds() {
    // Soixante-quatre nœuds en zigzag, des milliers de blocs : l'aperçu se
    // refait à chaque image, il ne doit pas suivre la longueur.
    let c: Vec<[i32; 3]> = (0..64)
        .map(|i: i32| [i * 90, 64 + (i % 2) * 40, (i % 3) * 70])
        .collect();
    for courbe in Courbe::TOUTES {
        let r = reglage(courbe);
        let a = apercu(&noeuds(&c), &r).unwrap();
        assert!(
            a.points.len() <= POINTS_APERCU_MAX,
            "{courbe:?} : {} points",
            a.points.len()
        );
        let e = echantillonner(&noeuds(&c), &r).unwrap();
        assert_eq!(a.atteints.len(), e.atteints.len(), "{courbe:?}");
        for (&i, &j) in a.atteints.iter().zip(&e.atteints) {
            assert_eq!(a.points[i], e.points[j], "{courbe:?}");
        }
        assert_eq!(a.points.last(), e.points.last());
        assert!(
            (a.longueur() - e.longueur()).abs() < e.longueur() * 0.05,
            "{courbe:?} : {} contre {}",
            a.longueur(),
            e.longueur()
        );
    }
}

#[test]
fn simplifier_garde_ce_qui_s_ecarte() {
    let arc: Vec<[f64; 3]> = (0..=400)
        .map(|i| {
            let t = f64::from(i) / 400.0 * std::f64::consts::PI;
            [20.0 * t.cos(), 64.0, 20.0 * t.sin()]
        })
        .collect();
    for tol in [0.05, 0.5] {
        let s = simplifier(&arc, tol);
        assert_eq!((s.first(), s.last()), (arc.first(), arc.last()));
        assert!(s.len() < arc.len() / 4, "{} points gardés", s.len());
        for p in &arc {
            let d = s
                .windows(2)
                .map(|w| dist_segment(*p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min);
            assert!(d <= tol + 1e-12, "{p:?} à {d}");
        }
    }
}

#[test]
fn une_courbe_se_retrouve_par_son_nom() {
    for c in Courbe::TOUTES {
        assert_eq!(Courbe::depuis_nom(c.nom()), Some(c), "{}", c.nom());
    }
    for (tape, voulue) in [
        ("BEZIER", Courbe::Bezier),
        ("Bézier", Courbe::Bezier),
        ("droit", Courbe::Droite),
        ("ligne", Courbe::Droite),
        ("catmull-rom", Courbe::CatmullRom),
        ("catmull", Courbe::CatmullRom),
        ("courbe", Courbe::CatmullRom),
        ("chainette", Courbe::Chainette),
        ("caténaire", Courbe::Chainette),
        ("câble", Courbe::Chainette),
    ] {
        assert_eq!(Courbe::depuis_nom(tape), Some(voulue), "« {tape} »");
    }
    assert_eq!(Courbe::depuis_nom("spline"), None);
    assert!(Courbe::TOUTES
        .iter()
        .all(|c| c.passe_par_les_noeuds() != (*c == Courbe::Bezier)));
}

/// **La Catmull-Rom est CENTRIPÈTE** — croisée à une écriture
/// INDÉPENDANTE : la forme d'Hermite à tangentes non uniformes (Yuksel,
/// Schaefer et Keyser), là où le module évalue la pyramide de Barry et
/// Goldman. Mêmes nœuds, même voisin fantôme aux bouts — le reflet du
/// voisin réel —, et chaque échantillon doit tomber sur la courbe de
/// référence. Des nœuds inégalement espacés : sur des écarts égaux, les
/// paramétrages uniforme, centripète et cordal coïncident, et le test ne
/// trancherait rien.
#[test]
fn catmull_rom_est_centripete() {
    let c = [[0, 64, 0], [3, 64, 1], [20, 70, 4], [22, 64, 30]];
    let e = echantillonner(&noeuds(&c), &reglage(Courbe::CatmullRom)).unwrap();
    let p: Vec<[f64; 3]> = c
        .iter()
        .map(|q| [q[0] as f64 + 0.5, q[1] as f64 + 0.5, q[2] as f64 + 0.5])
        .collect();
    let reflet =
        |a: [f64; 3], b: [f64; 3]| [2.0 * b[0] - a[0], 2.0 * b[1] - a[1], 2.0 * b[2] - a[2]];
    let q = [
        reflet(p[1], p[0]),
        p[0],
        p[1],
        p[2],
        p[3],
        reflet(p[2], p[3]),
    ];
    let hermite = |p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3], s: f64| {
        let d = |a: [f64; 3], b: [f64; 3]| dist(a, b).sqrt();
        let (d0, d1, d2) = (d(p0, p1), d(p1, p2), d(p2, p3));
        let m1: [f64; 3] = std::array::from_fn(|k| {
            d1 * ((p1[k] - p0[k]) / d0 - (p2[k] - p0[k]) / (d0 + d1) + (p2[k] - p1[k]) / d1)
        });
        let m2: [f64; 3] = std::array::from_fn(|k| {
            d1 * ((p2[k] - p1[k]) / d1 - (p3[k] - p1[k]) / (d1 + d2) + (p3[k] - p2[k]) / d2)
        });
        let (s2, s3) = (s * s, s * s * s);
        let (h00, h10, h01, h11) = (
            2.0 * s3 - 3.0 * s2 + 1.0,
            s3 - 2.0 * s2 + s,
            -2.0 * s3 + 3.0 * s2,
            s3 - s2,
        );
        std::array::from_fn(|k| h00 * p1[k] + h10 * m1[k] + h01 * p2[k] + h11 * m2[k])
    };
    for seg in 0..3 {
        const N: usize = 20_000;
        let reference: Vec<[f64; 3]> = (0..=N)
            .map(|i| {
                hermite(
                    q[seg],
                    q[seg + 1],
                    q[seg + 2],
                    q[seg + 3],
                    i as f64 / N as f64,
                )
            })
            .collect();
        let (de, a) = (e.atteints[seg], e.atteints[seg + 1]);
        assert!(a > de + 10, "segment {seg} : {de}..{a}");
        for &pt in &e.points[de..=a] {
            let ecart = reference
                .windows(2)
                .map(|w| dist_segment(pt, w[0], w[1]))
                .fold(f64::MAX, f64::min);
            assert!(
                ecart < 1e-4,
                "segment {seg} : {pt:?} à {ecart} de la référence"
            );
        }
    }
}

/// **Une courbe ne dépend pas du sens où on l'a tracée** : les nœuds pris
/// à l'envers donnent les mêmes échantillons, à l'envers. Des segments
/// obliques, de longueurs irrationnelles : une longueur qui tomberait PILE
/// sur un multiple du pas laisserait l'arrondi décider d'une subdivision
/// de plus d'un côté que de l'autre.
#[test]
fn une_courbe_ne_depend_pas_du_sens_du_trace() {
    let c = [
        [0, 64, 0],
        [3, 65, 2],
        [11, 69, 5],
        [13, 64, 17],
        [2, 61, 23],
    ];
    let mut envers = c;
    envers.reverse();
    for courbe in Courbe::TOUTES {
        let r = reglage(courbe);
        let a = echantillonner(&noeuds(&c), &r).unwrap();
        let b = echantillonner(&noeuds(&envers), &r).unwrap();
        assert_eq!(a.points.len(), b.points.len(), "{}", courbe.nom());
        for (i, (p, q)) in a.points.iter().zip(b.points.iter().rev()).enumerate() {
            assert!(
                dist(*p, *q) < 1e-6,
                "{} point {i} : {p:?} contre {q:?}",
                courbe.nom()
            );
        }
        let n = a.points.len() - 1;
        let mut retournes: Vec<usize> = b.atteints.iter().map(|&i| n - i).collect();
        retournes.reverse();
        assert_eq!(a.atteints, retournes, "{}", courbe.nom());
    }
}

/// **L'aperçu dans la vue** : la courbe passe par le centre de chaque
/// nœud, chaque nœud posé porte sa boîte, le curseur prolonge la courbe ;
/// rouge pour creuser ; rien hors de l'outil.
#[test]
fn l_apercu_du_chemin_dans_la_vue() {
    use tf_app::etat::{Etat, Outil};
    use tf_app::gestes::Action;
    use tf_app::scene::apercu_du_chemin;
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let rouge = tf_render::rgba(255, 120, 120, 255);
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.agir(Action::Outil(Outil::Chemin));
    e.vise = Default::default();
    assert!(
        apercu_du_chemin(&e).sommets.is_empty(),
        "ni nœud ni curseur"
    );
    let c = [[0, 64, 0], [9, 64, 3], [14, 66, 12]];
    e.noeuds_chemin = noeuds(&c);
    let l = apercu_du_chemin(&e);
    let courbe = e.courbe_du_chemin();
    let courbe = courbe.as_ref().as_ref().unwrap();
    // Un segment par paire de points, puis douze arêtes par nœud.
    assert_eq!(l.sommets.len(), 2 * (courbe.points.len() - 1) + 3 * 24);
    assert!(l.sommets.iter().all(|s| s.couleur == ambre));
    for n in c {
        let centre = [n[0] as f32 + 0.5, n[1] as f32 + 0.5, n[2] as f32 + 0.5];
        assert!(
            l.sommets
                .iter()
                .any(|s| (0..3).all(|k| (s.position[k] - centre[k]).abs() < 1e-4)),
            "la courbe passe par {n:?}"
        );
    }
    // Le curseur : un nœud de plus au bout de la courbe, sans boîte.
    e.vise.case = Some(BlockPos::new(30, 63, 12));
    e.vise.pose = Some(BlockPos::new(30, 64, 12));
    e.vise.sur_le_plan = false;
    let l = apercu_du_chemin(&e);
    let courbe = e.courbe_du_chemin();
    let courbe = courbe.as_ref().as_ref().unwrap();
    assert_eq!(*courbe.points.last().unwrap(), [30.5, 64.5, 12.5]);
    assert_eq!(l.sommets.len(), 2 * (courbe.points.len() - 1) + 3 * 24);
    // Le curseur SUR le dernier nœud n'en ajoute pas un.
    e.vise.pose = Some(BlockPos::new(14, 66, 12));
    assert_eq!(e.noeuds_de_l_apercu().len(), 3);
    // Creuser : tout en rouge.
    e.reglage_chemin.creuser = true;
    assert!(apercu_du_chemin(&e)
        .sommets
        .iter()
        .all(|s| s.couleur == rouge));
    e.agir(Action::Outil(Outil::Poser));
    assert!(apercu_du_chemin(&e).sommets.is_empty(), "un autre outil");
}

/// **Chaque nœud atteint l'est EXACTEMENT** — le point d'arrivée d'un
/// morceau est son nœud, jamais `f(1)`, qu'un arrondi décalerait — et sa
/// case est dans le trait : l'amincissement ne retire jamais un nœud, même
/// pris dans un coin d'escalier, là où ses deux voisines se touchent. Un
/// escalier à angles droits met chaque nœud dans ce coin ; une rampe donne
/// à la chaînette des segments en pente, ceux où son `f(1)` n'est pas exact.
#[test]
fn chaque_noeud_atteint_l_est_exactement_et_reste_dans_le_trait() {
    let escalier = [
        [0, 64, 0],
        [10, 64, 0],
        [10, 64, 10],
        [20, 64, 10],
        [20, 64, 20],
    ];
    let rampe = [[0, 64, 0], [12, 70, 0], [12, 64, 12], [24, 75, 12]];
    for c in [&escalier[..], &rampe[..]] {
        for courbe in Courbe::TOUTES {
            for arche in [false, true] {
                if arche && courbe != Courbe::Chainette {
                    continue;
                }
                let r = ReglageChemin {
                    arche,
                    ..reglage(courbe)
                };
                let e = echantillonner(&noeuds(c), &r).unwrap();
                let atteints: Vec<usize> = if courbe.passe_par_les_noeuds() {
                    (0..c.len()).collect()
                } else {
                    vec![0, c.len() - 1]
                };
                assert_eq!(e.atteints.len(), atteints.len(), "{}", courbe.nom());
                let v = poser(c, &r);
                for (j, &i) in atteints.iter().enumerate() {
                    assert_eq!(
                        e.points[e.atteints[j]],
                        centre(c[i]),
                        "{} (arche {arche}) : nœud {i}",
                        courbe.nom()
                    );
                    assert!(
                        v.contains(&c[i]),
                        "{} (arche {arche}) : la case du nœud {i} manque",
                        courbe.nom()
                    );
                }
            }
        }
    }
    // Un câble de deux mille blocs de dénivelé : là, l'erreur d'arrondi de
    // `f(1)` dépasse le demi-pas des flottants autour du nœud.
    let haut = [[0, 0, 0], [40, 2000, 0], [80, 0, 30]];
    let e = echantillonner(&noeuds(&haut), &reglage(Courbe::Chainette)).unwrap();
    for (j, &k) in e.atteints.iter().enumerate() {
        assert_eq!(e.points[k], centre(haut[j]), "chaînette haute : nœud {j}");
    }
}

/// **Une boucle se referme sur son premier nœud, quelle que soit la
/// courbe** — la Bézier comprise, dont le premier point de contrôle
/// devient aussi le dernier — et recliquer le premier nœud pour la fermer
/// ne change RIEN, pas même la tangente de la Catmull-Rom.
#[test]
fn toute_boucle_se_referme_et_recliquer_le_premier_ne_change_rien() {
    let c = [[0, 64, 0], [14, 66, 3], [20, 64, 17], [4, 70, 21]];
    let mut referme = c.to_vec();
    referme.push(c[0]);
    for courbe in Courbe::TOUTES {
        let r = ReglageChemin {
            boucle: true,
            ..reglage(courbe)
        };
        let e = echantillonner(&noeuds(&c), &r).unwrap();
        assert_eq!(e.points.first(), e.points.last(), "{}", courbe.nom());
        // Pas réduite à un point : la Bézier, tirée vers l'intérieur de ses
        // points de contrôle, fait 40 blocs là où leur tour en fait 67.
        assert!(e.longueur() > 20.0, "{} : {}", courbe.nom(), e.longueur());
        let f = echantillonner(&noeuds(&referme), &r).unwrap();
        assert_eq!(e.points, f.points, "{}", courbe.nom());
    }
}

/// **Le filet de l'aperçu** : au-delà de `max` points, un sur `k` — et
/// chaque nœud atteint reste, désigné au même point, avec le dernier ;
/// en deçà, rien ne change.
#[test]
fn decimer_garde_les_noeuds_et_le_dernier() {
    use tf_app::chemin::{decimer, Echantillons};
    let points: Vec<[f64; 3]> = (0..10_000).map(|i| [i as f64, 0.0, 0.0]).collect();
    // Le dernier point n'est PAS parmi les nœuds : il doit rester pour
    // lui-même.
    let atteints = vec![0, 1, 2, 3, 4999, 5001, 7777, 9998];
    let e = Echantillons {
        points: points.clone(),
        atteints: atteints.clone(),
    };
    for max in [64usize, 100, 2048] {
        let d = decimer(e.clone(), max);
        assert!(
            d.points.len() <= max,
            "{} points pour {max}",
            d.points.len()
        );
        assert!(
            d.points.len() >= max / 2,
            "{} points pour {max}",
            d.points.len()
        );
        assert_eq!(d.atteints.len(), atteints.len());
        for (&avant, &apres) in atteints.iter().zip(&d.atteints) {
            assert_eq!(d.points[apres], points[avant], "max {max}");
        }
        assert_eq!(d.points.last(), points.last());
        assert!(
            d.points.windows(2).all(|w| w[0][0] < w[1][0]),
            "dans l'ordre"
        );
    }
    let peu = Echantillons {
        points: points[..50].to_vec(),
        atteints: vec![0, 49],
    };
    assert_eq!(decimer(peu.clone(), 50).points, peu.points);
}

/// Le tube de `c` contre le balayage de sa boîte englobante, case par
/// case, chaque case jugée contre chaque segment de la ligne qu'il suit.
fn croiser_au_balayage(c: &[[i32; 3]], r: &ReglageChemin) {
    use tf_app::chemin::{dans_la_coupe, ligne_du_tube};
    let monde = Height {
        min_y: -10_000,
        max_y: 10_000,
    };
    let ligne = ligne_du_tube(&noeuds(c), r).unwrap();
    let rr = f64::from(r.rayon) + 0.5;
    let bord =
        |k: usize, f: fn(f64, f64) -> f64, depart: f64| ligne.iter().map(|p| p[k]).fold(depart, f);
    let lo: [i32; 3] =
        std::array::from_fn(|k| (bord(k, f64::min, f64::INFINITY) - rr).floor() as i32 - 2);
    let hi: [i32; 3] =
        std::array::from_fn(|k| (bord(k, f64::max, f64::NEG_INFINITY) + rr).ceil() as i32 + 2);
    let mut attendu = HashSet::new();
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let p = centre([x, y, z]);
                if ligne
                    .windows(2)
                    .any(|w| dans_la_coupe(p, w[0], w[1], rr, r.section))
                {
                    attendu.insert([x, y, z]);
                }
            }
        }
    }
    let (_, e) = cases(&noeuds(c), r, monde).unwrap();
    let v: HashSet<[i32; 3]> = e.cases().map(|p| [p.x, p.y, p.z]).collect();
    let nom = format!(
        "{} {:?} rayon {} par {c:?}",
        r.courbe.nom(),
        r.section,
        r.rayon
    );
    assert_eq!(e.len() as usize, attendu.len(), "{nom}");
    assert_eq!(v, attendu, "{nom}");
}

/// **Le tube rangé par morceaux et par rangées est EXACTEMENT le tube jugé
/// case par case.** Des segments plus longs que leurs morceaux, pour que
/// chaque case ait à choisir le sien — c'est là qu'une case tomberait
/// entre deux morceaux, ou dans aucun —, et les quatre courbes, les deux
/// coupes, deux rayons.
#[test]
fn le_tube_par_rangees_est_le_tube_case_par_case() {
    let c = [[0, 64, 0], [37, 71, 5], [41, 64, 33], [3, 80, 29]];
    for courbe in Courbe::TOUTES {
        // Un morceau fait le rayon, deux blocs au moins : une courbe
        // simplifiée a des segments de trois blocs à peine, qu'un rayon de
        // quatre ne découpe pas — mais celui d'un, si.
        let mut decoupee = false;
        for section in [Section::Ronde, Section::APlat] {
            for rayon in [1u32, 4] {
                let r = epais(courbe, rayon, section);
                let ligne = tf_app::chemin::ligne_du_tube(&noeuds(&c), &r).unwrap();
                let rr = f64::from(rayon) + 0.5;
                decoupee |= ligne.windows(2).any(|w| dist(w[0], w[1]) > rr.max(2.0));
                croiser_au_balayage(&c, &r);
            }
        }
        assert!(decoupee, "{} : aucun segment à découper", courbe.nom());
    }
}

/// **Au GRAND rayon, la case appartient au morceau où TOMBE sa
/// projection**, pas au plus proche de ses débuts. La boîte d'un morceau
/// déborde de `rayon + 1` ; arrondir l'appartenance au lieu de la prendre
/// par le plancher décale une case jusqu'à √(r² + (r/2)²) ≈ 1,12 r de son
/// morceau — hors de la boîte, passé r ≈ 8, mais seulement sous un angle
/// précis : ces deux segments ont été TROUVÉS par le calcul (une case
/// perdue chacun), et ils sont seuls pour qu'aucun voisin ne la recouvre.
#[test]
fn au_grand_rayon_chaque_case_reste_dans_la_boite_de_son_morceau() {
    for c in [[[0, 64, 0], [20, 74, 20]], [[0, 64, 0], [28, 78, 3]]] {
        for section in [Section::Ronde, Section::APlat] {
            croiser_au_balayage(&c, &epais(Courbe::Droite, 16, section));
        }
    }
    croiser_au_balayage(
        &[[0, 64, 0], [37, 71, 5], [41, 64, 33], [3, 80, 29]],
        &epais(Courbe::Droite, 16, Section::Ronde),
    );
}

/// **Une case du tube ne passe qu'UNE fois par segment** : elle appartient
/// au morceau où tombe sa projection. Les boîtes de deux morceaux voisins
/// se chevauchent de deux rayons ; sans cette règle, chaque case passait
/// trois fois — et c'était l'essentiel du temps du tube, que le résultat
/// ne montre pas : l'ensemble absorbe les doublons.
#[test]
fn chaque_case_du_tube_ne_passe_qu_une_fois_par_segment() {
    use tf_app::chemin::insertions_du_tube;
    let monde = Height {
        min_y: -10_000,
        max_y: 10_000,
    };
    for (b, rayon) in [
        ([200, 70, 13], 1u32),
        ([200, 70, 13], 4),
        ([37, 90, -150], 16),
        ([0, 140, 0], 3),
    ] {
        let n = noeuds(&[[0, 64, 0], b]);
        for section in [Section::Ronde, Section::APlat] {
            let r = epais(Courbe::Droite, rayon, section);
            let (_, e) = cases(&n, &r, monde).unwrap();
            assert_eq!(
                insertions_du_tube(&n, &r).unwrap(),
                e.len(),
                "vers {b:?}, rayon {rayon}, {section:?}"
            );
        }
    }
}

/// **Un segment NUL est une boule** — ronde : à moins du rayon de son
/// point ; à plat : le disque horizontal d'un bloc d'épaisseur.
#[test]
fn une_coupe_sur_un_segment_nul_est_une_boule() {
    use tf_app::chemin::dans_la_coupe;
    let a = centre([0, 64, 0]);
    for x in -5..=5 {
        for y in 59..=69 {
            for z in -5..=5 {
                let c = centre([x, y, z]);
                let d2 = x * x + (y - 64) * (y - 64) + z * z;
                assert_eq!(
                    dans_la_coupe(c, a, a, 3.5, Section::Ronde),
                    d2 <= 12,
                    "ronde {x} {y} {z}"
                );
                assert_eq!(
                    dans_la_coupe(c, a, a, 3.5, Section::APlat),
                    y == 64 && x * x + z * z <= 12,
                    "à plat {x} {y} {z}"
                );
            }
        }
    }
}

/// **Un tube au huitième près** : ses cases pleines sont des cases du tube,
/// son bord est aussi symétrique que lui — de part et d'autre de son axe, en
/// haut et en bas —, et un trait d'une case n'a pas de bord à juger.
#[test]
fn un_tube_au_huitieme_est_symetrique_autour_de_son_axe() {
    use tf_ops::huitiemes::{bit, PLEINE};
    let r = epais(Courbe::Droite, 3, Section::Ronde);
    let n = noeuds(&[[0, 64, 0], [30, 64, 0]]);
    let (_, e) = cases(&n, &r, Height::MODERNE).unwrap();
    let (_, h) = tf_app::chemin::huitiemes(&n, &r, Height::MODERNE).unwrap();
    let inverse = |m: u8, axe: usize| {
        let mut out = 0u8;
        for y in 0..2u8 {
            for z in 0..2u8 {
                for x in 0..2u8 {
                    if m & bit(x, y, z) != 0 {
                        let mut o = [x, y, z];
                        o[axe] = 1 - o[axe];
                        out |= bit(o[0], o[1], o[2]);
                    }
                }
            }
        }
        out
    };
    let mut bord = 0;
    for x in 5..=25 {
        for y in 58..=70 {
            for z in -6..=6 {
                let p = bp([x, y, z]);
                let m = h.masque(p);
                if m == PLEINE {
                    assert!(e.contient(p), "{p:?}");
                }
                if m != 0 && m != PLEINE {
                    bord += 1;
                }
                // L'axe passe au centre des cases (x, 64, 0) : en z, la case
                // −z est l'image de z ; en y, 128 − y.
                assert_eq!(h.masque(bp([x, y, -z])), inverse(m, 2), "{p:?}");
                assert_eq!(h.masque(bp([x, 128 - y, z])), inverse(m, 1), "{p:?}");
            }
        }
    }
    assert!(bord > 100, "{bord}");
    let fin = epais(Courbe::Droite, 0, Section::Ronde);
    let (_, h) = tf_app::chemin::huitiemes(&n, &fin, Height::MODERNE).unwrap();
    assert_eq!(h.bord().count(), 0, "un trait d'une case reste plein");
    // Même en diagonale et en pente : ses cases sont celles du trait.
    let biais = noeuds(&[[0, 64, 0], [17, 70, 11]]);
    let (_, e) = cases(&biais, &fin, Height::MODERNE).unwrap();
    let (_, h) = tf_app::chemin::huitiemes(&biais, &fin, Height::MODERNE).unwrap();
    assert_eq!(h.bord().count(), 0, "un trait en biais reste plein");
    assert_eq!(h.cases(), &e);
    // Au plafond du monde : rien ne se juge au-dessus.
    let haut = Height::MODERNE.max_y;
    let plafond = noeuds(&[[0, haut - 1, 0], [20, haut - 1, 0]]);
    let (_, h) = tf_app::chemin::huitiemes(&plafond, &r, Height::MODERNE).unwrap();
    assert!(
        h.cases().cases().all(|p| p.y <= haut),
        "une case au-dessus du monde"
    );
}
