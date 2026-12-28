//! Les FIGURES du tracé : ce que leurs points VEULENT DIRE pour les
//! générateurs — la face d'une dalle est la figure, case pour case, et le
//! contour d'un mur d'une case est son bord, case pour case —, croisé à une
//! définition recalculée autrement, jamais à une liste recopiée.

use std::collections::HashSet;

use tf_ops::elements::POINTS_MAX;
use tf_ops::figure::{
    arc, cercle, ellipse, huitieme_le_plus_proche, pas_le_plus_proche, polygone, secteur,
    sommets_du_polygone, ANGLE_MAX, ANGLE_MIN, COTES_MAX, COTES_MIN, COTE_MAX, RAYON_MAX,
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

/// **Les SOMMETS d'un polygone** — ce que Suivre parcourt — sont ceux de la
/// géométrie, dans l'ordre du tour, chacun sur une case à un demi-bloc au
/// plus par axe : celle qui en contient le sommet exact, recalculé ici en
/// flottants.
#[test]
fn les_sommets_d_un_polygone_sont_ceux_de_la_geometrie() {
    for cotes in COTES_MIN..=12 {
        let n = f64::from(cotes);
        for rayon in 0..=14 {
            for pas in 0..4 * i64::from(cotes) {
                let s = sommets_du_polygone([3, -7], rayon, cotes, pas).unwrap();
                assert_eq!(s.len(), cotes as usize);
                for (j, v) in s.iter().enumerate() {
                    let a = (pas as f64 * 90.0 / n + 360.0 * j as f64 / n).to_radians();
                    let r = f64::from(rayon);
                    let (x, z) = (3.0 + r * a.cos(), -7.0 + r * a.sin());
                    assert!(
                        (f64::from(v[0]) - x).abs() <= 0.5 + 1e-9
                            && (f64::from(v[1]) - z).abs() <= 0.5 + 1e-9,
                        "{cotes} côtés, rayon {rayon}, pas {pas} : sommet {j} en {v:?}, pas \
                         ({x:.2}, {z:.2})"
                    );
                }
            }
        }
    }
    // Comme la figure : les côtés ramenés dans leurs bornes, un tour de plus
    // qui ne change rien, et ce qui serait trop large refusé en le disant.
    assert_eq!(
        sommets_du_polygone([0, 0], 9, 1, 0).unwrap().len(),
        COTES_MIN as usize
    );
    assert_eq!(
        sommets_du_polygone([0, 0], 9, 1000, 0).unwrap().len(),
        COTES_MAX as usize
    );
    assert_eq!(
        sommets_du_polygone([0, 0], 9, 7, 3).unwrap(),
        sommets_du_polygone([0, 0], 9, 7, 3 + 28).unwrap()
    );
    assert!(sommets_du_polygone([0, 0], 9, 5, i64::MIN).is_ok());
    let plafond = u64::from(COTE_MAX);
    assert_eq!(
        sommets_du_polygone([0, 0], RAYON_MAX + 1, 6, 0),
        Err(Refus::FigureTropGrande {
            largeur: plafond + 2,
            plafond
        })
    );
    // Au bord des entiers, un sommet reste sur le bord plutôt que de passer
    // de l'autre côté : l'est et le nord du carré y sont ramenés.
    let (m, n, r) = (i32::MAX, i32::MIN, RAYON_MAX as i32);
    assert_eq!(
        sommets_du_polygone([m, n], RAYON_MAX, 4, 0).unwrap(),
        vec![[m, n], [m, n + r], [m - r, n], [m, n]]
    );
}

/// **Un polygone tourné vers un axe garde le miroir de cet axe, au bloc
/// près** : la moitié s'arrondit LOIN du centre, et un sommet et son reflet
/// sont en virgule fixe le reflet l'un de l'autre — une tour à pans ne
/// penche pas d'un côté.
#[test]
fn les_sommets_d_un_polygone_gardent_ses_symetries() {
    for cotes in COTES_MIN..=COTES_MAX {
        let n = i64::from(cotes);
        for rayon in 1..=30 {
            // Un sommet à l'est : le miroir nord-sud.
            let est: HashSet<[i32; 2]> = sommets_du_polygone([0, 0], rayon, cotes, 0)
                .unwrap()
                .into_iter()
                .collect();
            let reflet: HashSet<[i32; 2]> = est.iter().map(|v| [v[0], -v[1]]).collect();
            assert_eq!(est, reflet, "{cotes} côtés, rayon {rayon}, sommet à l'est");
            // Un sommet au sud : le miroir est-ouest.
            let sud: HashSet<[i32; 2]> = sommets_du_polygone([0, 0], rayon, cotes, n)
                .unwrap()
                .into_iter()
                .collect();
            let reflet: HashSet<[i32; 2]> = sud.iter().map(|v| [-v[0], v[1]]).collect();
            assert_eq!(sud, reflet, "{cotes} côtés, rayon {rayon}, sommet au sud");
        }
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

/// Ce qu'un MUR d'une case, OUVERT, couvre : un arc se pose ainsi.
fn trait_ouvert(points: &[[i32; 2]]) -> Cases {
    cases(
        mur(points, false, 0, 1, 1)
            .expect("un arc se pose")
            .rangees(),
    )
}

/// L'écart d'angle entre la direction d'une case et `milieu` degrés, en
/// FLOTTANTS — la définition, recalculée sans rien de la virgule fixe du
/// moteur. Le sens est celui de `Rot90` : l'est, puis le sud.
fn ecart(c: (i32, i32), milieu: f64) -> f64 {
    let a = f64::from(c.1).atan2(f64::from(c.0)).to_degrees();
    let d = (a - milieu).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Les cases de l'anneau du cercle à au plus `angle / 2` de la direction
/// `huitieme` — la définition de l'arc. La marge d'un milliardième de degré
/// tient les bords qui tombent pile sur une case (45° sur la diagonale) :
/// l'arrondi d'`atan2` ne doit pas les faire sortir.
fn arc_attendu(r: u32, huitieme: u32, angle: u32) -> Cases {
    let milieu = 45.0 * f64::from(huitieme % 8);
    bord(&disque([0, 0], r))
        .into_iter()
        .filter(|&c| c == (0, 0) || ecart(c, milieu) <= f64::from(angle) / 2.0 + 1e-9)
        .collect()
}

/// Aucun sommet de trop dans un polygone FERMÉ : ni deux sommets confondus
/// qui se suivent, ni un sommet qui prolonge le côté d'avant dans le même
/// sens — en faisant le tour. Une pointe, qui revient sur ses pas, en est un.
fn sans_sommet_inutile(points: &[[i32; 2]], quoi: &str) {
    let n = points.len();
    if n < 3 {
        return;
    }
    for i in 0..n {
        let (a, b, c) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        assert_ne!(a, b, "{quoi} : {b:?} répété");
        let (u, v) = (
            [i64::from(b[0] - a[0]), i64::from(b[1] - a[1])],
            [i64::from(c[0] - b[0]), i64::from(c[1] - b[1])],
        );
        let prolonge = u[0] * v[1] == u[1] * v[0] && u[0] * v[0] + u[1] * v[1] > 0;
        assert!(!prolonge, "{quoi} : {b:?} prolonge le côté d'avant");
    }
}

/// Ce qu'un arc POSE : ses cases, chacune une fois — la longueur de la
/// polyligne, bouts compris, est son nombre de cases — et des arêtes
/// horizontales ou verticales, sans point répété ; un sommet seulement là où
/// le trait TOURNE.
fn verifier_arc(points: &[[i32; 2]], attendu: &Cases, quoi: &str) {
    assert_eq!(&trait_ouvert(points), attendu, "{quoi} : les cases");
    let sens = |a: [i32; 2], b: [i32; 2]| [(b[0] - a[0]).signum(), (b[1] - a[1]).signum()];
    for w in points.windows(3) {
        assert_ne!(
            sens(w[0], w[1]),
            sens(w[1], w[2]),
            "{quoi} : {w:?} ne tourne pas"
        );
    }
    let longueur: i64 = points
        .windows(2)
        .map(|w| {
            assert!(w[0][0] == w[1][0] || w[0][1] == w[1][1], "{quoi} : {w:?}");
            assert_ne!(w[0], w[1], "{quoi} : point répété");
            i64::from(w[0][0].abs_diff(w[1][0]) + w[0][1].abs_diff(w[1][1]))
        })
        .sum();
    assert_eq!(
        longueur + 1,
        attendu.len() as i64,
        "{quoi} : une case passée deux fois"
    );
}

#[test]
fn un_arc_est_l_anneau_du_cercle_dans_l_angle() {
    for r in [1, 2, 3, 5, 8, 13, 24, 40] {
        for huitieme in 0..8 {
            for angle in [1, 2, 30, 45, 89, 90, 91, 135, 179, 180, 181, 270, 300, 359] {
                let quoi = format!("rayon {r}, huitième {huitieme}, {angle}°");
                let points = arc([0, 0], r, huitieme, angle).unwrap();
                let attendu = arc_attendu(r, huitieme, angle);
                // Jamais vide, même d'un degré : le milieu tombe sur une case.
                assert!(!attendu.is_empty(), "{quoi}");
                verifier_arc(&points, &attendu, &quoi);
            }
        }
    }
}

#[test]
fn deux_arcs_complementaires_font_l_anneau() {
    // L'arc et celui d'en face, de l'angle qui reste : tout l'anneau, et
    // seulement leurs deux bords en commun.
    for r in [3, 7, 16, 31] {
        let anneau_entier = bord(&disque([0, 0], r));
        for huitieme in 0..8 {
            for angle in [1, 60, 90, 135, 180, 225, 300, 359] {
                let a = trait_ouvert(&arc([0, 0], r, huitieme, angle).unwrap());
                let b = trait_ouvert(&arc([0, 0], r, huitieme + 4, 360 - angle).unwrap());
                let union: Cases = a.union(&b).copied().collect();
                assert_eq!(union, anneau_entier, "rayon {r}, {huitieme}, {angle}°");
                assert!(
                    a.intersection(&b).count() <= 2,
                    "rayon {r}, {huitieme}, {angle}°"
                );
            }
        }
    }
}

#[test]
fn un_arc_est_symetrique_par_son_milieu_et_tourne_avec_lui() {
    // Le reflet par la droite du milieu, et le quart de tour qui passe d'un
    // huitième au huitième + 2 : au bloc près, bords compris — la virgule
    // fixe des sinus rend le reflet d'un angle au bit près.
    let reflets: [Symetrie; 8] = [
        |(x, z)| (x, -z),  // l'est
        |(x, z)| (z, x),   // le sud-est
        |(x, z)| (-x, z),  // le sud
        |(x, z)| (-z, -x), // le sud-ouest
        |(x, z)| (x, -z),  // l'ouest
        |(x, z)| (z, x),   // le nord-ouest
        |(x, z)| (-x, z),  // le nord
        |(x, z)| (-z, -x), // le nord-est
    ];
    for r in [1, 4, 9, 17, 30] {
        for angle in [1, 7, 45, 90, 100, 180, 200, 270, 333, 359] {
            for huitieme in 0..8u32 {
                let quoi = format!("rayon {r}, huitième {huitieme}, {angle}°");
                let a = trait_ouvert(&arc([0, 0], r, huitieme, angle).unwrap());
                let reflet: Cases = a.iter().map(|&c| reflets[huitieme as usize](c)).collect();
                assert_eq!(reflet, a, "{quoi} : le reflet");
                let quart: Cases = a.iter().map(|&(x, z)| (-z, x)).collect();
                let suivant = trait_ouvert(&arc([0, 0], r, huitieme + 2, angle).unwrap());
                assert_eq!(quart, suivant, "{quoi} : le quart de tour");
                // Un tour de plus ne change rien, au sommet près.
                assert_eq!(
                    arc([0, 0], r, huitieme + 8, angle).unwrap(),
                    arc([0, 0], r, huitieme, angle).unwrap()
                );
                assert_eq!(
                    secteur([0, 0], r, huitieme + 8, angle).unwrap(),
                    secteur([0, 0], r, huitieme, angle).unwrap(),
                    "{quoi} : un tour de plus"
                );
                // Le secteur, pareil.
                let s = face(&secteur([0, 0], r, huitieme, angle).unwrap());
                let reflet: Cases = s.iter().map(|&c| reflets[huitieme as usize](c)).collect();
                assert_eq!(reflet, s, "{quoi} : le reflet du secteur");
                let quart: Cases = s.iter().map(|&(x, z)| (-z, x)).collect();
                let suivant = face(&secteur([0, 0], r, huitieme + 2, angle).unwrap());
                assert_eq!(quart, suivant, "{quoi} : le quart de tour du secteur");
            }
        }
    }
}

#[test]
fn tourne_vers_un_axe_le_secteur_est_exact() {
    // Les cases du disque dont la direction est dans l'angle, bords
    // compris — le centre aussi —, recalculées en flottants.
    for r in [1, 2, 5, 11, 20, 37] {
        for angle in [
            1, 10, 45, 89, 90, 120, 179, 180, 181, 240, 270, 300, 358, 359,
        ] {
            for huitieme in [0, 2, 4, 6] {
                let quoi = format!("rayon {r}, huitième {huitieme}, {angle}°");
                let milieu = 45.0 * f64::from(huitieme);
                let attendu: Cases = disque([0, 0], r)
                    .into_iter()
                    .filter(|&c| c == (0, 0) || ecart(c, milieu) <= f64::from(angle) / 2.0 + 1e-9)
                    .collect();
                let points = secteur([0, 0], r, huitieme, angle).unwrap();
                assert_eq!(face(&points), attendu, "{quoi}");
                sans_sommet_inutile(&points, &quoi);
                // Le bord du secteur sur l'anneau est l'arc.
                let arc_seul = trait_ouvert(&arc([0, 0], r, huitieme, angle).unwrap());
                let anneau_entier = bord(&disque([0, 0], r));
                let sur_l_anneau: Cases = attendu.intersection(&anneau_entier).copied().collect();
                assert_eq!(sur_l_anneau, arc_seul, "{quoi} : l'arc du secteur");
            }
        }
    }
}

#[test]
fn le_demi_cercle_et_le_quart_sont_exacts_dans_toutes_les_directions() {
    for r in [1, 3, 8, 15, 26] {
        let d = disque([0, 0], r);
        // Le demi-disque nord, diamètre compris ; le sud-est en diagonale.
        let demi = |huitieme, garder: fn((i32, i32)) -> bool| {
            let attendu: Cases = d.iter().copied().filter(|&c| garder(c)).collect();
            assert_eq!(
                face(&secteur([0, 0], r, huitieme, 180).unwrap()),
                attendu,
                "rayon {r}, huitième {huitieme}"
            );
        };
        demi(6, |(_, z)| z <= 0);
        demi(0, |(x, _)| x >= 0);
        demi(1, |(x, z)| x + z >= 0);
        demi(7, |(x, z)| x >= z);
        // Le quart de disque d'un coin, tourné vers sa diagonale.
        let quart = |huitieme, garder: fn((i32, i32)) -> bool| {
            let attendu: Cases = d.iter().copied().filter(|&c| garder(c)).collect();
            assert_eq!(
                face(&secteur([0, 0], r, huitieme, 90).unwrap()),
                attendu,
                "rayon {r}, huitième {huitieme}"
            );
        };
        quart(1, |(x, z)| x >= 0 && z >= 0);
        quart(3, |(x, z)| x <= 0 && z >= 0);
        quart(5, |(x, z)| x <= 0 && z <= 0);
        quart(7, |(x, z)| x >= 0 && z <= 0);
        // Les trois quarts — la tour qui embrasse un angle de murs : le
        // disque moins le quart d'en face, ses deux bords gardés.
        let trois_quarts = |huitieme, garder: fn((i32, i32)) -> bool| {
            let attendu: Cases = d.iter().copied().filter(|&c| garder(c)).collect();
            assert_eq!(
                face(&secteur([0, 0], r, huitieme, 270).unwrap()),
                attendu,
                "rayon {r}, huitième {huitieme}"
            );
        };
        trois_quarts(1, |(x, z)| x >= 0 || z >= 0);
        trois_quarts(3, |(x, z)| x <= 0 || z >= 0);
        trois_quarts(5, |(x, z)| x <= 0 || z <= 0);
        trois_quarts(7, |(x, z)| x >= 0 || z <= 0);
        // Et la moitié des deux autres diagonales.
        demi(3, |(x, z)| z >= x);
        demi(5, |(x, z)| x + z <= 0);
    }
}

#[test]
fn trop_fin_pour_deux_rayons_le_secteur_est_son_rayon_des_deux_cotes() {
    // Rayon 5, dix degrés vers le sud-est : la seule case de l'anneau dans
    // l'angle est (3, 3). Un segment seul se départagerait d'un côté ; ses
    // deux marches font la diagonale et ses deux voisines, reflet compris.
    let attendu: Cases = (0..=3)
        .flat_map(|x| (0..=3).map(move |z| (x, z)))
        .filter(|&(x, z): &(i32, i32)| x.abs_diff(z) <= 1)
        .collect();
    assert_eq!(face(&secteur([0, 0], 5, 1, 10).unwrap()), attendu);
    assert_eq!(trait_ouvert(&arc([0, 0], 5, 1, 10).unwrap()).len(), 1);
    // Le plus petit : rayon 1, le carré du coin.
    let carre: Cases = [(0, 0), (1, 0), (0, 1), (1, 1)].into();
    assert_eq!(face(&secteur([0, 0], 1, 1, 30).unwrap()), carre);
}

#[test]
fn tourne_vers_une_diagonale_le_secteur_tient_dans_le_disque_et_porte_son_arc() {
    for r in [1, 2, 6, 13, 29] {
        let d = disque([0, 0], r);
        for huitieme in [1, 3, 5, 7] {
            for angle in [1, 20, 45, 60, 89, 91, 135, 179, 181, 250, 271, 300, 359] {
                let quoi = format!("rayon {r}, huitième {huitieme}, {angle}°");
                let points = secteur([0, 0], r, huitieme, angle).unwrap();
                sans_sommet_inutile(&points, &quoi);
                let s = face(&points);
                assert!(s.is_subset(&d), "{quoi} : hors du disque");
                let a = trait_ouvert(&arc([0, 0], r, huitieme, angle).unwrap());
                assert!(a.is_subset(&s), "{quoi} : l'arc n'y est pas");
                assert!(s.contains(&(0, 0)), "{quoi} : le centre");
                // Rien qui soit loin de l'angle : un rayon est un segment
                // cliqué, il ne s'écarte que d'une demi-case.
                let milieu = 45.0 * f64::from(huitieme);
                for &c in &s {
                    let n = f64::from(c.0).hypot(f64::from(c.1));
                    if n > 0.0 {
                        let hors = (ecart(c, milieu) - f64::from(angle) / 2.0).max(0.0);
                        assert!(
                            n * hors.to_radians().sin() <= 1.0,
                            "{quoi} : {c:?} à {hors}° de l'angle"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn la_souris_choisit_la_direction_la_plus_proche() {
    for ((dx, dz), h) in [
        ((0, 0), 6),
        ((1, 0), 0),
        ((0, 1), 2),
        ((-1, 0), 4),
        ((0, -1), 6),
        ((1, 1), 1),
        ((-1, 1), 3),
        ((-1, -1), 5),
        ((1, -1), 7),
        ((2, 1), 1),
        ((3, 1), 0),
        // atan(5/12) = 22,62° : la diagonale, de peu ; atan(5/13) = 21,04°.
        ((-12, 5), 3),
        ((-13, 5), 4),
        ((-12, -5), 5),
        ((12, -5), 7),
        ((13, -5), 0),
    ] {
        assert_eq!(huitieme_le_plus_proche(dx, dz), h, "({dx}, {dz})");
    }
    // Recalculé par l'angle, en flottants, sur tout un carré : la plus
    // proche des huit directions — aucune n'est à égalité.
    for dx in -40..=40i64 {
        for dz in -40..=40i64 {
            if (dx, dz) == (0, 0) {
                continue;
            }
            let a = (dz as f64).atan2(dx as f64).to_degrees();
            let attendu = ((a / 45.0).round() as i64).rem_euclid(8) as u32;
            assert_eq!(huitieme_le_plus_proche(dx, dz), attendu, "({dx}, {dz})");
        }
    }
    // Aux bords des entiers, rien ne déborde.
    for (dx, dz) in [
        (i64::MAX, i64::MAX),
        (i64::MIN, i64::MIN),
        (i64::MIN, 1),
        (1, i64::MIN),
        (i64::MAX, i64::MIN),
    ] {
        assert!(huitieme_le_plus_proche(dx, dz) < 8);
    }
    assert_eq!(huitieme_le_plus_proche(i64::MIN, i64::MIN), 5);
    assert_eq!(huitieme_le_plus_proche(i64::MAX, 0), 0);
}

#[test]
fn l_angle_d_un_arc_est_ramene_dans_ses_bornes() {
    for huitieme in [0, 1] {
        assert_eq!(
            arc([0, 0], 9, huitieme, 0),
            arc([0, 0], 9, huitieme, ANGLE_MIN)
        );
        assert_eq!(
            arc([0, 0], 9, huitieme, 1000),
            arc([0, 0], 9, huitieme, ANGLE_MAX)
        );
        assert_eq!(
            secteur([0, 0], 9, huitieme, 0),
            secteur([0, 0], 9, huitieme, ANGLE_MIN)
        );
        assert_eq!(
            secteur([0, 0], 9, huitieme, u32::MAX),
            secteur([0, 0], 9, huitieme, ANGLE_MAX)
        );
    }
    // Zéro degré n'est pas la seule case du milieu : c'est un degré. Au rayon
    // 200, un degré prend trois cases vers l'est — l'axe et une de chaque
    // côté, tan(0,5°) × 200 = 1,7 —, et la diagonale a des voisines à moins
    // d'un demi-degré.
    let a = trait_ouvert(&arc([0, 0], 200, 0, ANGLE_MIN).unwrap());
    assert_eq!(a, Cases::from([(200, -1), (200, 0), (200, 1)]));
    for huitieme in [0, 1] {
        assert_eq!(
            arc([0, 0], 200, huitieme, 0),
            arc([0, 0], 200, huitieme, ANGLE_MIN)
        );
        assert_eq!(
            secteur([0, 0], 200, huitieme, 0),
            secteur([0, 0], 200, huitieme, ANGLE_MIN)
        );
    }
    // Un degré de plus se voit dès que l'anneau a des cases à moins d'un
    // degré l'une de l'autre : au-delà de 57 blocs de rayon.
    assert_ne!(arc([0, 0], 100, 0, 359), arc([0, 0], 100, 0, 358));
    assert_ne!(arc([0, 0], 300, 0, 1), arc([0, 0], 300, 0, 2));
    // Un rayon nul : le centre seul, arc comme secteur.
    for huitieme in 0..8 {
        assert_eq!(arc([4, -7], 0, huitieme, 90).unwrap(), vec![[4, -7]]);
        assert_eq!(secteur([4, -7], 0, huitieme, 90).unwrap(), vec![[4, -7]]);
    }
}

#[test]
fn la_direction_se_compte_modulo_un_tour() {
    // Aussi loin qu'on compte : le reste de la division par huit, ni boucle
    // ni débordement.
    for (loin, h) in [
        (u32::MAX, 7),
        (u32::MAX - 1, 6),
        (u32::MAX - 6, 1),
        (8 * 1000 + 4, 4),
    ] {
        for angle in [30, 90, 200, 359] {
            assert_eq!(arc([3, 4], 12, loin, angle), arc([3, 4], 12, h, angle));
            assert_eq!(
                secteur([3, 4], 12, loin, angle),
                secteur([3, 4], 12, h, angle),
                "{loin} contre {h}, {angle}°"
            );
        }
    }
}

#[test]
fn un_arc_ne_depend_pas_de_l_endroit_et_tient_dans_un_element() {
    let decaler = |p: Vec<[i32; 2]>, d: [i32; 2]| -> Vec<[i32; 2]> {
        p.into_iter().map(|[x, z]| [x + d[0], z + d[1]]).collect()
    };
    for d in [[1000, -2000], [-29_999_000, 29_999_000]] {
        for huitieme in [0, 3] {
            assert_eq!(
                arc(d, 21, huitieme, 140).unwrap(),
                decaler(arc([0, 0], 21, huitieme, 140).unwrap(), d)
            );
            assert_eq!(
                secteur(d, 21, huitieme, 250).unwrap(),
                decaler(secteur([0, 0], 21, huitieme, 250).unwrap(), d)
            );
        }
    }
    // Au bord des entiers, la figure s'écrase sur place.
    for p in arc([i32::MAX, i32::MIN], 3, 1, 270).unwrap() {
        assert!(i64::from(p[0]) >= i64::from(i32::MAX) - 3, "{p:?}");
        assert!(i64::from(p[1]) <= i64::from(i32::MIN) + 3, "{p:?}");
    }
    // Le plus grand arc et le plus grand secteur, dans les huit directions.
    for huitieme in 0..8 {
        for angle in [180, 270, ANGLE_MAX] {
            let a = arc([0, 0], RAYON_MAX, huitieme, angle).unwrap();
            let s = secteur([0, 0], RAYON_MAX, huitieme, angle).unwrap();
            assert!(
                a.len() <= POINTS_MAX,
                "arc {huitieme} {angle} : {}",
                a.len()
            );
            assert!(
                s.len() <= POINTS_MAX,
                "secteur {huitieme} {angle} : {}",
                s.len()
            );
        }
    }
    let plafond = u64::from(COTE_MAX);
    for f in [arc, secteur] {
        assert_eq!(
            f([0, 0], RAYON_MAX + 1, 0, 90),
            Err(Refus::FigureTropGrande {
                largeur: plafond + 2,
                plafond
            })
        );
        assert!(f([0, 0], u32::MAX, 5, 90).is_err());
    }
}
