//! Les FIGURES du tracé : ce que leurs points VEULENT DIRE pour les
//! générateurs — la face d'une dalle est la figure, case pour case, et le
//! contour d'un mur d'une case est son bord, case pour case —, croisé à une
//! définition recalculée autrement, jamais à une liste recopiée.

use std::collections::HashSet;

use tf_ops::elements::POINTS_MAX;
use tf_ops::figure::{
    cercle, ellipse, pas_le_plus_proche, polygone, COTES_MAX, COTES_MIN, COTE_MAX, RAYON_MAX,
};
use tf_ops::trace::{dalle, mur, Refus};

type Cases = HashSet<(i32, i32)>;

fn cases(rangees: &[(i32, i32, i32)]) -> Cases {
    rangees
        .iter()
        .flat_map(|&(z, a, b)| (a..=b).map(move |x| (x, z)))
        .collect()
}

/// Ce qu'une DALLE posée sur ces points couvre.
fn face(points: &[[i32; 2]]) -> Cases {
    cases(dalle(points, 0, 1).expect("une figure se pose").rangees())
}

/// Ce qu'un MUR d'une case, fermé, couvre.
fn anneau(points: &[[i32; 2]]) -> Cases {
    cases(
        mur(points, true, 0, 1, 1)
            .expect("une figure se pose")
            .rangees(),
    )
}

/// Les cases de la région qui touchent le dehors, même par un coin.
fn bord(region: &Cases) -> Cases {
    region
        .iter()
        .copied()
        .filter(|&(x, z)| (-1..=1).any(|dx| (-1..=1).any(|dz| !region.contains(&(x + dx, z + dz)))))
        .collect()
}

fn rangees_de(region: &Cases) -> usize {
    region.iter().map(|c| c.1).collect::<HashSet<_>>().len()
}

/// La figure dit-elle EXACTEMENT la région : sa face, son anneau, et au plus
/// quatre sommets par rangée ?
fn verifier(points: &[[i32; 2]], region: &Cases, quoi: &str) {
    assert!(!region.is_empty(), "{quoi} : région vide");
    assert_eq!(
        &face(points),
        region,
        "{quoi} : la face n'est pas la figure"
    );
    assert_eq!(
        anneau(points),
        bord(region),
        "{quoi} : le contour n'est pas le bord"
    );
    assert!(
        points.len() <= 4 * rangees_de(region),
        "{quoi} : {} sommets pour {} rangées",
        points.len(),
        rangees_de(region)
    );
    // Des arêtes horizontales ou verticales seulement : aucune ne passe
    // par un coin de case, aucune ne se départage. Un point seul n'en a pas.
    for i in 0..points.len() * usize::from(points.len() > 1) {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        assert!(a[0] == b[0] || a[1] == b[1], "{quoi} : arête {a:?} → {b:?}");
        assert_ne!(a, b, "{quoi} : point répété");
    }
}

fn disque(centre: [i32; 2], r: u32) -> Cases {
    let r = i64::from(r);
    let mut v = Cases::new();
    for dx in -r..=r {
        for dz in -r..=r {
            // (r + ½)², en quarts : 4·d² ≤ (2r + 1)².
            if 4 * (dx * dx + dz * dz) <= (2 * r + 1).pow(2) {
                v.insert((centre[0] + dx as i32, centre[1] + dz as i32));
            }
        }
    }
    v
}

/// La règle du cylindre de l'outil Forme, en entiers croisés : le centre de
/// la case entre −1 et 1, `(t/sx)² + (u/sz)² ≤ 1`.
fn boite_elliptique(a: [i32; 2], b: [i32; 2]) -> Cases {
    let (x0, z0) = (a[0].min(b[0]), a[1].min(b[1]));
    let (sx, sz) = (
        i64::from(a[0].abs_diff(b[0]) + 1),
        i64::from(a[1].abs_diff(b[1]) + 1),
    );
    let mut v = Cases::new();
    for i in 0..sx {
        for k in 0..sz {
            let (t, u) = (2 * i + 1 - sx, 2 * k + 1 - sz);
            if t * t * sz * sz + u * u * sx * sx <= sx * sx * sz * sz {
                v.insert((x0 + i as i32, z0 + k as i32));
            }
        }
    }
    v
}

#[test]
fn un_cercle_est_le_disque_de_worldedit() {
    for r in 0..=48 {
        for centre in [[0, 0], [-7, 13]] {
            let p = cercle(centre, r).unwrap();
            verifier(&p, &disque(centre, r), &format!("cercle {r} en {centre:?}"));
        }
    }
    // La case visée à `r` du centre, le long d'un axe, est SUR l'anneau.
    let a = anneau(&cercle([0, 0], 10).unwrap());
    for c in [(10, 0), (-10, 0), (0, 10), (0, -10)] {
        assert!(a.contains(&c), "{c:?}");
    }
    assert!(!face(&cercle([0, 0], 10).unwrap()).contains(&(11, 0)));
}

#[test]
fn une_ellipse_est_le_cylindre_de_l_outil_forme() {
    for sx in 1..=21 {
        for sz in 1..=21 {
            let (a, b) = ([3, -5], [3 + sx - 1, -5 + sz - 1]);
            verifier(
                &ellipse(a, b).unwrap(),
                &boite_elliptique(a, b),
                &format!("ellipse {sx} × {sz}"),
            );
        }
    }
    // Les coins se donnent dans n'importe quel ordre.
    assert_eq!(ellipse([10, 2], [0, 8]), ellipse([0, 8], [10, 2]));
    assert_eq!(ellipse([10, 2], [0, 8]), ellipse([0, 2], [10, 8]));
    // Une arène plate a des POINTES : les flancs de sa rangée du milieu.
    let plate = ellipse([0, 0], [20, 2]).unwrap();
    verifier(
        &plate,
        &boite_elliptique([0, 0], [20, 2]),
        "ellipse plate 21 × 3",
    );
    assert!(face(&plate).contains(&(0, 1)) && !face(&plate).contains(&(0, 0)));
}

#[test]
fn une_ellipse_carree_d_un_cote_impair_est_le_cercle() {
    for r in 0..=20 {
        let (c, ri) = ([4, 9], r as i32);
        assert_eq!(
            face(&ellipse([c[0] - ri, c[1] - ri], [c[0] + ri, c[1] + ri]).unwrap()),
            face(&cercle(c, r).unwrap()),
            "rayon {r}"
        );
    }
}

#[test]
fn un_point_un_segment() {
    assert_eq!(cercle([5, -3], 0).unwrap(), vec![[5, -3]]);
    assert_eq!(ellipse([5, -3], [5, -3]).unwrap(), vec![[5, -3]]);
    assert_eq!(polygone([5, -3], 0, 6, 0).unwrap(), vec![[5, -3]]);
    // Une boîte d'une case de large : un segment de deux points.
    assert_eq!(ellipse([2, 0], [2, 6]).unwrap().len(), 2);
    assert_eq!(ellipse([0, 4], [9, 4]).unwrap().len(), 2);
}

/// Le polygone régulier, par une voie INDÉPENDANTE : des sinus de la
/// bibliothèque, en flottants. Une case nettement dedans doit y être, une
/// case nettement dehors ne pas y être ; celles qui tombent sur le bord à un
/// millionième près — un sommet sur une case, un côté sur une rangée — ne
/// se jugent pas ainsi, et les cas exacts plus bas les tiennent.
fn verifier_polygone(rayon: u32, cotes: u32, pas: i64) {
    let quoi = format!("polygone {cotes} côtés, rayon {rayon}, pas {pas}");
    let p = polygone([0, 0], rayon, cotes, pas).unwrap();
    let region = face(&p);
    verifier(&p, &region, &quoi);
    let n = f64::from(cotes);
    let sommets: Vec<(f64, f64)> = (0..cotes)
        .map(|j| {
            let a = (pas as f64 * 90.0 / n + 360.0 * f64::from(j) / n).to_radians();
            (f64::from(rayon) * a.cos(), f64::from(rayon) * a.sin())
        })
        .collect();
    let r = rayon as i32 + 1;
    for x in -r..=r {
        for z in -r..=r {
            // La distance signée au bord : positive dedans.
            let d = (0..sommets.len())
                .map(|i| {
                    let (a, b) = (sommets[i], sommets[(i + 1) % sommets.len()]);
                    let (ex, ez) = (b.0 - a.0, b.1 - a.1);
                    (ex * (f64::from(z) - a.1) - ez * (f64::from(x) - a.0))
                        / (ex * ex + ez * ez).sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            if d > 1e-6 {
                assert!(region.contains(&(x, z)), "{quoi} : ({x}, {z}) manque");
            } else if d < -1e-6 {
                assert!(!region.contains(&(x, z)), "{quoi} : ({x}, {z}) déborde");
            }
        }
    }
}

#[test]
fn un_polygone_regulier_est_ce_que_la_geometrie_dit() {
    for cotes in COTES_MIN..=12 {
        for rayon in 1..=14 {
            for pas in 0..4 * i64::from(cotes) {
                verifier_polygone(rayon, cotes, pas);
            }
        }
    }
    for (rayon, cotes) in [(40, 7), (33, 24), (25, COTES_MAX)] {
        verifier_polygone(rayon, cotes, 1);
    }
}

#[test]
fn le_carre_et_le_losange_sont_exacts() {
    for r in 1..=30i32 {
        let losange = face(&polygone([0, 0], r as u32, 4, 0).unwrap());
        let carre = face(&polygone([0, 0], r as u32, 4, 2).unwrap());
        for x in -r..=r {
            for z in -r..=r {
                // Un sommet sur chaque axe : |x| + |z| ≤ r, bord compris.
                assert_eq!(
                    losange.contains(&(x, z)),
                    x.abs() + z.abs() <= r,
                    "losange {r} : ({x}, {z})"
                );
                // Un côté face à chaque axe : |x|, |z| ≤ r/√2, qu'aucun
                // entier n'atteint.
                assert_eq!(
                    carre.contains(&(x, z)),
                    2 * x * x <= r * r && 2 * z * z <= r * r,
                    "carré {r} : ({x}, {z})"
                );
            }
        }
    }
}

/// Une symétrie du carré, d'une case à son image.
type Symetrie = fn((i32, i32)) -> (i32, i32);

/// Les huit symétries du carré autour de l'origine.
fn symetries(region: &Cases) -> Vec<Cases> {
    let f: [Symetrie; 8] = [
        |(x, z)| (x, z),
        |(x, z)| (-x, z),
        |(x, z)| (x, -z),
        |(x, z)| (-x, -z),
        |(x, z)| (z, x),
        |(x, z)| (-z, x),
        |(x, z)| (z, -x),
        |(x, z)| (-z, -x),
    ];
    f.iter()
        .map(|g| region.iter().map(|&c| g(c)).collect())
        .collect()
}

#[test]
fn un_octogone_est_le_meme_de_tous_les_cotes() {
    // Un sommet sur chaque axe (pas 0), ou un côté face à chaque axe (pas
    // 2) : les huit symétries du carré, au bloc près, à tout rayon.
    for rayon in 1..=60 {
        for pas in [0, 2] {
            let region = face(&polygone([0, 0], rayon, 8, pas).unwrap());
            for (i, s) in symetries(&region).into_iter().enumerate() {
                assert_eq!(s, region, "octogone {rayon} pas {pas}, symétrie {i}");
            }
        }
    }
}

#[test]
fn l_orientation_par_defaut_est_symetrique_est_ouest() {
    // Un côté face au nord : le reflet est-ouest rend le même polygone,
    // quel que soit le nombre de côtés.
    for cotes in COTES_MIN..=16 {
        for rayon in 1..=24 {
            let pas = pas_le_plus_proche(cotes, 0, 0);
            let region = face(&polygone([0, 0], rayon, cotes, pas).unwrap());
            let reflet: Cases = region.iter().map(|&(x, z)| (-x, z)).collect();
            assert_eq!(reflet, region, "{cotes} côtés, rayon {rayon}");
            // Et le côté nord est PLAT : la rangée la plus au nord a plus
            // d'une case dès que le côté en couvre plus d'une.
            let zmin = region.iter().map(|c| c.1).min().unwrap();
            let haut = region.iter().filter(|c| c.1 == zmin).count();
            let cote = 2.0 * f64::from(rayon) * (std::f64::consts::PI / f64::from(cotes)).sin();
            if cote >= 3.0 {
                assert!(haut >= 2, "{cotes} côtés, rayon {rayon} : {haut}");
            }
        }
    }
}

#[test]
fn le_premier_sommet_est_ou_le_pas_le_met() {
    // Pas 0 : à l'est. Un quart de tour, `cotes` pas : au SUD — le sens de
    // `Rot90`, l'est vers le sud.
    for cotes in COTES_MIN..=12 {
        let n = i64::from(cotes);
        for (pas, sommet) in [(0, (9, 0)), (n, (0, 9)), (2 * n, (-9, 0)), (3 * n, (0, -9))] {
            let p = polygone([0, 0], 9, cotes, pas).unwrap();
            assert!(anneau(&p).contains(&sommet), "{cotes} côtés, pas {pas}");
            // Un tour de plus ne change rien, et aucun pas ne déborde.
            assert_eq!(polygone([0, 0], 9, cotes, pas + 4 * n).unwrap(), p);
        }
    }
    assert!(polygone([0, 0], 9, 5, i64::MAX).is_ok());
    assert!(polygone([0, 0], 9, 5, i64::MIN).is_ok());
}

#[test]
fn une_figure_ne_depend_pas_de_l_endroit() {
    let decaler = |p: Vec<[i32; 2]>, d: [i32; 2]| -> Vec<[i32; 2]> {
        p.into_iter().map(|[x, z]| [x + d[0], z + d[1]]).collect()
    };
    for d in [[1000, -2000], [-29_999_000, 29_999_000]] {
        assert_eq!(
            cercle(d, 17).unwrap(),
            decaler(cercle([0, 0], 17).unwrap(), d)
        );
        assert_eq!(
            polygone(d, 17, 7, 3).unwrap(),
            decaler(polygone([0, 0], 17, 7, 3).unwrap(), d)
        );
        assert_eq!(
            ellipse(d, [d[0] + 30, d[1] + 11]).unwrap(),
            decaler(ellipse([0, 0], [30, 11]).unwrap(), d)
        );
    }
}

#[test]
fn au_bord_des_entiers_une_figure_ne_passe_pas_de_l_autre_cote() {
    // Hors de tout monde — la bordure est à trente millions —, mais un point
    // qui déborderait d'un `i32` repasserait à l'opposé : un mur d'un bout à
    // l'autre de l'espace. La figure s'écrase contre le bord, sur place.
    for (c, f) in [
        ([i32::MAX, 0], cercle([i32::MAX, 0], 3).unwrap()),
        (
            [i32::MIN, i32::MAX],
            polygone([i32::MIN, i32::MAX], 3, 6, 0).unwrap(),
        ),
    ] {
        assert!(!f.is_empty());
        for p in &f {
            for k in 0..2 {
                let d = (i64::from(p[k]) - i64::from(c[k])).abs();
                assert!(d <= 3, "{p:?} est à {d} du centre {c:?}");
            }
        }
    }
}

#[test]
fn le_nombre_de_cotes_est_ramene_dans_ses_bornes() {
    assert_eq!(
        polygone([0, 0], 12, 0, 1),
        polygone([0, 0], 12, COTES_MIN, 1)
    );
    assert_eq!(
        polygone([0, 0], 12, 2, 1),
        polygone([0, 0], 12, COTES_MIN, 1)
    );
    assert_eq!(
        polygone([0, 0], 12, 1000, 1),
        polygone([0, 0], 12, COTES_MAX, 1)
    );
    assert_ne!(polygone([0, 0], 12, 4, 0), polygone([0, 0], 12, 5, 0));
    // Le pas se compte dans les unités du polygone qu'il oriente — des
    // 90 / côtés degrés —, donc avec le nombre de côtés ramené pareil :
    // sinon un polygone à « 1000 côtés » tournerait de quinze fois trop.
    for (dx, dz) in [(0, 0), (7, 1), (-3, 11)] {
        assert_eq!(
            pas_le_plus_proche(0, dx, dz),
            pas_le_plus_proche(COTES_MIN, dx, dz)
        );
        assert_eq!(
            pas_le_plus_proche(1000, dx, dz),
            pas_le_plus_proche(COTES_MAX, dx, dz)
        );
    }
}

#[test]
fn la_plus_grande_figure_tient_dans_un_element() {
    // Le losange est le pire cas : chaque rangée change de bord des DEUX
    // côtés, soit quatre sommets par rangée.
    let figures = [
        cercle([0, 0], RAYON_MAX).unwrap(),
        polygone([0, 0], RAYON_MAX, 4, 0).unwrap(),
        polygone([0, 0], RAYON_MAX, COTES_MAX, 1).unwrap(),
        ellipse([0, 0], [COTE_MAX as i32 - 1, COTE_MAX as i32 - 1]).unwrap(),
        ellipse([0, 0], [COTE_MAX as i32 - 1, 400]).unwrap(),
    ];
    for p in &figures {
        assert!(p.len() <= POINTS_MAX, "{} sommets", p.len());
    }
    assert!(
        figures[1].len() > 3_900,
        "le losange : {}",
        figures[1].len()
    );
}

#[test]
fn trop_grande_la_figure_se_refuse_en_le_disant() {
    let plafond = u64::from(COTE_MAX);
    assert_eq!(
        cercle([0, 0], RAYON_MAX + 1),
        Err(Refus::FigureTropGrande {
            largeur: plafond + 2,
            plafond
        })
    );
    assert_eq!(
        polygone([0, 0], RAYON_MAX + 1, 6, 0),
        Err(Refus::FigureTropGrande {
            largeur: plafond + 2,
            plafond
        })
    );
    assert_eq!(
        ellipse([0, 0], [COTE_MAX as i32, 3]),
        Err(Refus::FigureTropGrande {
            largeur: plafond + 1,
            plafond
        })
    );
    assert!(ellipse([0, 0], [3, COTE_MAX as i32]).is_err());
    assert!(ellipse([0, 0], [COTE_MAX as i32 - 1, 3]).is_ok());
    assert!(cercle([0, 0], u32::MAX).is_err());
    assert!(ellipse([i32::MIN, 0], [i32::MAX, 0]).is_err());
    let texte = cercle([0, 0], RAYON_MAX + 1).unwrap_err().to_string();
    assert!(texte.contains("1003") && texte.contains("1001"), "{texte}");
}

#[test]
fn la_souris_oriente_le_polygone_vers_une_orientation_symetrique() {
    for cotes in COTES_MIN..=12 {
        let n = i64::from(cotes);
        let pair = cotes % 2 == 0;
        for pas in 0..4 * n {
            if pair && pas % 2 == 1 {
                continue;
            }
            // La direction EXACTE d'un pas permis le redonne.
            let a = (pas as f64 * 90.0 / n as f64).to_radians();
            let (dx, dz) = ((1000.0 * a.cos()).round(), (1000.0 * a.sin()).round());
            assert_eq!(
                pas_le_plus_proche(cotes, dx as i64, dz as i64),
                pas,
                "{cotes} côtés, pas {pas}"
            );
        }
        // Un nombre pair de côtés ne prend que des pas pairs : un sommet ou
        // un côté face à l'axe, jamais entre les deux.
        for (dx, dz) in [(7, 1), (-3, 11), (5, -5), (1, 0), (0, -1)] {
            let p = pas_le_plus_proche(cotes, dx, dz);
            assert!((0..4 * n).contains(&p), "{cotes} : {p}");
            if pair {
                assert_eq!(p % 2, 0, "{cotes} côtés vers ({dx}, {dz})");
            }
        }
        // Sans direction : un côté face au nord.
        assert_eq!(pas_le_plus_proche(cotes, 0, 0), 2 - n);
    }
    // L'est exact : un sommet à l'est, pour tous.
    assert_eq!(pas_le_plus_proche(8, 100, 0), 0);
    // Un octogone visé un peu au-dessus de l'est : le côté face à l'est
    // (22,5°) dès qu'on passe le milieu, 11,25°.
    assert_eq!(pas_le_plus_proche(8, 100, 19), 0);
    assert_eq!(pas_le_plus_proche(8, 100, 21), 2);
    // Pile sur une diagonale, deux orientations sont souvent à ÉGALITÉ — le
    // reflet l'une de l'autre, au bit près : le plus petit pas gagne, pour
    // que le même geste rende toujours le même polygone. Recalculé par
    // l'ÉCART d'angle, en pas de 45 / n degrés, au lieu du produit scalaire.
    for cotes in COTES_MIN..=12 {
        let n = i64::from(cotes);
        for ((dx, dz), huitiemes) in [((1, 1), 1), ((5, -5), 7)] {
            let attendu = (0..4 * n)
                .filter(|k| cotes % 2 == 1 || k % 2 == 0)
                .min_by_key(|&k| ((2 * k - huitiemes * n).abs(), k))
                .unwrap();
            assert_eq!(
                pas_le_plus_proche(cotes, dx, dz),
                attendu,
                "{cotes} côtés vers ({dx}, {dz})"
            );
        }
    }
}
