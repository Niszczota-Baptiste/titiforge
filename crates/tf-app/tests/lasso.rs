//! **Le lasso** : un contour d'écran, projeté sur ce qu'on VOIT.
//!
//! La géométrie plane d'abord (pair-impair, lacet, balayage par lignes), puis
//! le relevé sur des mondes faits d'un prédicat : un sol vu d'en haut, un mur
//! vu de face, un pilier qui en cache une partie, un flanc lointain où un bloc
//! fait moins d'un pixel. Ni fenêtre ni GPU.

use tf_app::gestes::Combinaison;
use tf_app::lasso::{aire, compter, contient, parcourir, relever, Lasso, Masque, ECART_MIN};
use tf_render::Camera;
use tf_world::coords::BlockPos;

fn carre(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

// ── la géométrie du contour ─────────────────────────────────────────────────

#[test]
fn pair_impair_sur_un_carre_un_creux_et_une_boucle() {
    let c = carre(0.0, 0.0, 10.0, 10.0);
    assert!(contient(&c, [5.0, 5.0]));
    assert!(!contient(&c, [15.0, 5.0]));
    assert!(!contient(&c, [-1.0, 5.0]));
    assert_eq!(aire(&c), 100.0);

    // Un U : le creux du milieu n'est pas dedans.
    let u = vec![
        [0.0, 0.0],
        [9.0, 0.0],
        [9.0, 9.0],
        [6.0, 9.0],
        [6.0, 3.0],
        [3.0, 3.0],
        [3.0, 9.0],
        [0.0, 9.0],
    ];
    assert!(contient(&u, [1.5, 6.0]));
    assert!(!contient(&u, [4.5, 6.0]), "le creux du U");
    assert!(contient(&u, [4.5, 1.5]), "le fond du U");

    // Un nœud papillon qui se croise en (5, 5) : ses deux ailes, à gauche et
    // à droite, sont dedans ; ce qu'elles laissent en haut et en bas, non.
    let huit = vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]];
    assert!(contient(&huit, [1.0, 5.0]));
    assert!(contient(&huit, [9.0, 5.0]));
    assert!(!contient(&huit, [5.0, 1.0]));
    assert!(!contient(&huit, [5.0, 9.0]));

    // Moins de trois points n'entourent rien.
    assert!(!contient(&[[0.0, 0.0], [5.0, 5.0]], [1.0, 1.0]));
    assert_eq!(aire(&[[0.0, 0.0], [5.0, 5.0]]), 0.0);
}

/// Le balayage par lignes rend EXACTEMENT les points de la grille que le
/// test point par point accepte, et `compter` le même nombre — sur un
/// contour tiré d'une graine, concave et qui se croise.
#[test]
fn le_balayage_rend_ce_que_le_test_point_par_point_accepte() {
    let mut h: u32 = 0x1234_5678;
    let mut poly = Vec::new();
    for _ in 0..40 {
        h ^= h << 13;
        h ^= h >> 17;
        h ^= h << 5;
        poly.push([(h % 900) as f32 / 9.0, ((h >> 12) % 900) as f32 / 9.0]);
    }
    for (decalage, pas) in [(0.5f32, 1.0f32), (0.25, 3.0), (1.0, 2.5)] {
        let mut balayes = Vec::new();
        parcourir(&poly, decalage, pas, |p| {
            balayes.push(p);
            true
        });
        let mut attendus = Vec::new();
        let mut j = 0.0f32;
        while decalage + j * pas <= 101.0 {
            let mut i = 0.0f32;
            while decalage + i * pas <= 101.0 {
                let p = [decalage + i * pas, decalage + j * pas];
                if contient(&poly, p) {
                    attendus.push(p);
                }
                i += 1.0;
            }
            j += 1.0;
        }
        balayes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        attendus.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(balayes, attendus, "pas {pas}");
        assert_eq!(compter(&poly, decalage, pas), attendus.len(), "pas {pas}");
    }
}

/// Le masque de pixels dit la même chose que le contour, pixel par pixel.
#[test]
fn le_masque_dit_ce_que_dit_le_contour() {
    let poly = vec![
        [3.0, 2.0],
        [60.0, 10.0],
        [30.0, 40.0],
        [20.0, 15.0],
        [5.0, 35.0],
    ];
    let m = Masque::new(&poly, [64, 48]);
    let mut n = 0;
    for y in 0..48 {
        for x in 0..64 {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            assert_eq!(m.contient(p), contient(&poly, p), "({x}, {y})");
            n += contient(&poly, p) as usize;
        }
    }
    assert_eq!(m.pleins(), n);
    assert!(!m.contient([-1.0, 5.0]) && !m.contient([70.0, 5.0]));
}

/// La souris envoie trop de points : ce qui est à moins d'ECART_MIN du
/// dernier est ignoré, et au-delà du plafond le contour se décime en
/// gardant son DÉPART.
#[test]
fn le_contour_ignore_les_points_trop_proches_et_se_decime() {
    let mut l = Lasso::new([0.0, 0.0], Combinaison::Remplacer);
    assert!(!l.ajouter([ECART_MIN * 0.5, 0.0]));
    assert!(l.ajouter([ECART_MIN * 2.0, 0.0]));
    assert!(
        !l.ajouter([f32::NAN, 3.0]),
        "un point non fini ne compte pas"
    );
    assert_eq!(l.points.len(), 2);
    for k in 0..10_000 {
        l.ajouter([(k as f32) * ECART_MIN * 2.0, (k % 7) as f32 * 10.0]);
    }
    assert!(l.points.len() <= tf_app::lasso::POINTS_MAX);
    assert_eq!(l.points[0], [0.0, 0.0], "le départ reste");
}

// ── le relevé ───────────────────────────────────────────────────────────────

/// La vue en plan de la coque : orthogonale, regard vertical, nord en haut.
fn plan(centre: [f32; 2], demi: f32) -> Camera {
    Camera {
        oeil: [centre[0], 100.0, centre[1]],
        cible: [centre[0], 0.0, centre[1]],
        haut: [0.0, 0.0, -1.0],
        ortho: Some(demi),
        proche: 0.1,
        loin: 400.0,
        ..Default::default()
    }
}

/// **En plan, le contour se pose au SOL** : une colonne par bloc dont le
/// centre est dedans, et sa première case pleine — même quand un bloc fait
/// moins d'un pixel. La profondeur épaissit vers le bas, sans traverser un
/// vide.
#[test]
fn en_plan_le_lasso_prend_les_colonnes_entourees() {
    // Un sol à y = 0, une marche à y = 1 sur x ≥ 20, et rien d'autre.
    // … et sous x = 10..14, z = 30..34, une case pleine à y = −2, SOUS un
    // vide.
    let sol = |c: [i32; 3]| {
        c[1] == 0
            || (c[1] == 1 && c[0] >= 20)
            || (c[1] == -1 && c[0] < 5)
            || (c[1] == -2 && (10..15).contains(&c[0]) && (30..35).contains(&c[2]))
    };
    // 64 × 64 pixels pour 64 × 64 blocs : un bloc par pixel.
    let cam = plan([32.0, 32.0], 32.0);
    // Les pixels 10..20 × 8..18 : les colonnes x 10..19, z 8..17.
    let r = relever(&carre(10.0, 8.0, 20.0, 18.0), &cam, [64, 64], 1, &sol, None);
    assert!(r.par_colonnes && !r.tronque);
    assert_eq!(r.cases.len(), 100);
    for x in 10..20 {
        for z in 8..18 {
            assert!(r.cases.contient(BlockPos::new(x, 0, z)), "({x}, {z})");
        }
    }

    // Sur la marche, c'est la MARCHE qu'on prend — la première case vue.
    let r = relever(&carre(22.0, 8.0, 24.0, 10.0), &cam, [64, 64], 1, &sol, None);
    assert_eq!(r.cases.len(), 4);
    assert!(r.cases.contient(BlockPos::new(22, 1, 8)));

    // Trois de profondeur : la marche et le sol dessous, et pas plus bas —
    // il n'y a que du vide sous le sol.
    let r = relever(&carre(22.0, 8.0, 24.0, 10.0), &cam, [64, 64], 3, &sol, None);
    assert_eq!(r.cases.len(), 8, "deux couches, le vide arrête");
    assert!(r.cases.contient(BlockPos::new(22, 0, 8)));
    // Là où il y a trois couches pleines, on en prend trois.
    let r = relever(&carre(1.0, 8.0, 3.0, 10.0), &cam, [64, 64], 3, &sol, None);
    assert_eq!(r.cases.len(), 4 * 2, "y = 0 puis −1, et rien sous −1");
    // La profondeur ne SAUTE pas un vide : la case de −2 reste.
    let r = relever(
        &carre(11.0, 30.0, 13.0, 32.0),
        &cam,
        [64, 64],
        3,
        &sol,
        None,
    );
    let vus: Vec<_> = r.cases.cases().collect();
    assert_eq!(
        r.cases.len(),
        4,
        "le vide de −1 arrête la profondeur : {vus:?}"
    );

    // Dézoomé : quatre blocs par pixel. Le lasso entoure des COLONNES, pas
    // des pixels — aucune n'est sautée.
    let loin = plan([128.0, 128.0], 128.0);
    let r = relever(
        &carre(16.0, 16.0, 32.0, 32.0),
        &loin,
        [64, 64],
        1,
        &sol,
        None,
    );
    assert_eq!(r.cases.len(), 64 * 64, "16 pixels de côté = 64 blocs");
}

/// Une caméra en perspective devant un mur plein (x ≥ 10), le regard vers
/// l'est.
fn devant_le_mur() -> Camera {
    Camera {
        oeil: [0.0, 8.0, 8.0],
        cible: [1.0, 8.0, 8.0],
        fov: 1.2,
        proche: 0.1,
        loin: 500.0,
        ..Default::default()
    }
}

/// **On prend ce qu'on VOIT** : la face du mur, pas son épaisseur — et la
/// profondeur l'épaissit vers l'intérieur. Chaque case prise est sous le
/// contour.
#[test]
fn en_vue_le_lasso_prend_la_surface_vue() {
    let mur = |c: [i32; 3]| c[0] >= 10 && c[0] < 14;
    let cam = devant_le_mur();
    let taille = [200, 200];
    let contour = carre(60.0, 60.0, 140.0, 140.0);
    let r = relever(&contour, &cam, taille, 1, &mur, None);
    assert!(!r.par_colonnes && !r.tronque);
    assert!(r.cases.len() > 20, "{}", r.cases.len());
    let aspect = 1.0;
    for p in r.cases.cases() {
        assert_eq!(p.x, 10, "seule la face vue : {p:?}");
        let ndc = cam
            .projeter(
                [p.x as f32 + 0.5, p.y as f32 + 0.5, p.z as f32 + 0.5],
                aspect,
            )
            .unwrap();
        let px = [(ndc[0] + 1.0) * 100.0, (1.0 - ndc[1]) * 100.0];
        // Un demi-bloc de marge : un rayon de semis entre par une face, la
        // case qu'il touche peut avoir son centre juste au-delà du contour.
        assert!(
            px[0] > 50.0 && px[0] < 150.0 && px[1] > 50.0 && px[1] < 150.0,
            "{p:?} tombe en {px:?}"
        );
    }
    let peau = r.cases.len();
    let r = relever(&contour, &cam, taille, 3, &mur, None);
    assert_eq!(
        r.cases.len(),
        peau * 3,
        "trois couches derrière chaque case vue"
    );
    assert!(r.cases.cases().all(|p| (10..13).contains(&p.x)));
}

/// **Un pilier devant le mur CACHE ce qui est derrière lui** — la diffusion
/// ne doit pas le contourner pour prendre le mur caché.
#[test]
fn ce_qui_est_cache_n_est_pas_pris() {
    // Le mur à x = 10, un pilier à x = 5 sur z 7..9, y 0..20.
    let monde = |c: [i32; 3]| {
        c[0] == 10 || (c[0] == 5 && (7..=9).contains(&c[2]) && (0..20).contains(&c[1]))
    };
    let cam = devant_le_mur();
    let r = relever(
        &carre(20.0, 20.0, 180.0, 180.0),
        &cam,
        [200, 200],
        1,
        &monde,
        None,
    );
    assert!(r.cases.cases().any(|p| p.x == 5), "le pilier est vu");
    // Juste derrière le pilier, dans l'axe du regard : caché.
    for y in 6..11 {
        assert!(
            !r.cases.contient(BlockPos::new(10, y, 8)),
            "le mur derrière le pilier, en y = {y}"
        );
    }
    // Mais le mur à côté est pris.
    assert!(r.cases.contient(BlockPos::new(10, 8, 2)));
}

/// **Loin, un bloc fait moins d'un pixel** : un rayon par pixel n'en
/// toucherait qu'une fraction, et le flanc sortirait en pointillés. La
/// diffusion rattrape tout ce qui est vu sous le contour.
#[test]
fn loin_la_diffusion_rattrape_ce_que_le_semis_saute() {
    // Un mur à 300 blocs, de 0 à 40 en y et en z.
    let mur = |c: [i32; 3]| c[0] == 300 && (0..40).contains(&c[1]) && (0..40).contains(&c[2]);
    let cam = Camera {
        oeil: [0.0, 20.0, 20.0],
        cible: [1.0, 20.0, 20.0],
        fov: 1.2,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    };
    // Tout l'écran : le mur entier est dedans, et il tient dans quelques
    // dizaines de pixels.
    let r = relever(
        &carre(0.0, 0.0, 200.0, 200.0),
        &cam,
        [200, 200],
        1,
        &mur,
        None,
    );
    assert_eq!(r.cases.len(), 40 * 40, "chaque bloc vu est pris");
    assert!(
        r.rayons < 200 * 200 + 40 * 40 * 7,
        "le coût suit ce qu'on prend : {}",
        r.rayons
    );
}

/// Un contour qui n'entoure rien de plein ne prend rien, et un contour
/// dégénéré ne coûte rien.
#[test]
fn un_contour_vide_ou_degenere_ne_prend_rien() {
    let rien = |_: [i32; 3]| false;
    let cam = devant_le_mur();
    let r = relever(
        &carre(0.0, 0.0, 200.0, 200.0),
        &cam,
        [200, 200],
        1,
        &rien,
        None,
    );
    assert!(r.cases.is_empty());
    let plein = |_: [i32; 3]| true;
    let r = relever(&[[1.0, 1.0], [2.0, 2.0]], &cam, [200, 200], 1, &plein, None);
    assert!(r.cases.is_empty() && r.rayons == 0);
}

/// **Un sol vu en BIAIS** — le cas ordinaire : on survole un terrain et on
/// entoure une parcelle. Chaque case du sol dont le centre tombe dans le
/// contour doit être prise, même là où le regard rase le sol à 70° de sa
/// normale. Une vérification d'occultation partie du CENTRE de la case
/// trouverait sa voisine du même sol entre elle et l'œil, et le lasso
/// sortirait en pointillés.
#[test]
fn un_sol_vu_en_biais_se_prend_en_entier() {
    let sol = |c: [i32; 3]| c[1] <= 0 && c[1] > -4;
    let cam = Camera {
        oeil: [0.5, 20.0, 0.5],
        cible: [40.5, 0.0, 0.5],
        fov: 1.0,
        proche: 0.1,
        loin: 400.0,
        ..Default::default()
    };
    let taille = [320, 200];
    let contour = carre(40.0, 60.0, 280.0, 190.0);
    let r = relever(&contour, &cam, taille, 1, &sol, None);
    assert!(!r.tronque);
    let aspect = 320.0 / 200.0;
    let mut attendues = 0;
    for x in -10..200 {
        for z in -120..120 {
            let Some(ndc) = cam.projeter([x as f32 + 0.5, 0.5, z as f32 + 0.5], aspect) else {
                continue;
            };
            let px = [(ndc[0] + 1.0) * 160.0, (1.0 - ndc[1]) * 100.0];
            if contient(&contour, px) {
                attendues += 1;
                assert!(
                    r.cases.contient(BlockPos::new(x, 0, z)),
                    "({x}, 0, {z}) est sous le contour, en {px:?}, et n'a pas été prise"
                );
            }
        }
    }
    assert!(attendues > 500, "{attendues}");
    // Rien sous la surface : la profondeur vaut 1.
    assert!(r.cases.cases().all(|p| p.y == 0), "seule la peau");
    // Et ce qui est ENFOUI ne coûte aucun rayon : une case dont toutes les
    // faces touchent du plein ne se voit par aucune, inutile de vérifier.
    let semis = tf_app::lasso::compter(&contour, r.pas * 0.5, r.pas);
    assert!(
        r.rayons as u64 <= semis as u64 + r.cases.len() + r.cases.len() / 10,
        "{} rayons pour {semis} semés et {} cases",
        r.rayons,
        r.cases.len()
    );
}

/// **Dans une pièce, le mur du dos ne cache rien.** La vérification remonte
/// vers l'œil et doit s'y ARRÊTER : au-delà, ce qu'elle trouverait est
/// derrière la caméra. La vue est minuscule exprès — un bloc y fait moins
/// d'un pixel —, pour que ce soit la diffusion, et pas le semis, qui prenne
/// le mur.
#[test]
fn dans_une_piece_le_mur_du_dos_ne_cache_rien() {
    let piece = |c: [i32; 3]| c[0] == 0 || c[0] == 20;
    let cam = Camera {
        oeil: [10.0, 8.5, 8.5],
        cible: [11.0, 8.5, 8.5],
        fov: 1.2,
        proche: 0.1,
        loin: 400.0,
        ..Default::default()
    };
    let taille = [8, 8];
    let contour = carre(0.0, 0.0, 8.0, 8.0);
    let r = relever(&contour, &cam, taille, 1, &piece, None);
    let mut attendues = 0;
    for y in -20..40 {
        for z in -20..40 {
            let Some(ndc) = cam.projeter([20.5, y as f32 + 0.5, z as f32 + 0.5], 1.0) else {
                continue;
            };
            let px = [(ndc[0] + 1.0) * 4.0, (1.0 - ndc[1]) * 4.0];
            if contient(&contour, px) {
                attendues += 1;
                assert!(r.cases.contient(BlockPos::new(20, y, z)), "(20, {y}, {z})");
            }
        }
    }
    assert!(attendues > 100, "{attendues}");
    assert!(r.cases.cases().all(|p| p.x == 20), "rien du mur du dos");
}

/// **L'emprise ne change que le COÛT.** Chaque scène de ce fichier, relevée
/// avec l'emprise exacte de son monde et sans : les mêmes cases, à la case
/// près — et, là où le contour voit du vide, beaucoup moins de lectures du
/// monde. C'est la règle du dépôt : une stratégie rapide se croise au
/// résultat de la lente.
#[test]
fn l_emprise_rend_les_memes_cases_pour_moins_de_lectures() {
    use std::cell::Cell;
    type Scene = (
        Box<dyn Fn([i32; 3]) -> bool>,
        tf_app::lasso::Emprise,
        Camera,
        [u32; 2],
        Vec<[f32; 2]>,
        u32,
    );
    let scenes: Vec<Scene> = vec![
        (
            Box::new(|c: [i32; 3]| c[1] == 0 && (0..64).contains(&c[0]) && (0..64).contains(&c[2])),
            ([0, 0, 0], [64, 1, 64]),
            plan([32.0, 32.0], 48.0),
            [64, 64],
            carre(2.0, 2.0, 62.0, 62.0),
            1,
        ),
        (
            Box::new(|c: [i32; 3]| {
                c[0] >= 10 && c[0] < 14 && (0..16).contains(&c[1]) && (0..16).contains(&c[2])
            }),
            ([10, 0, 0], [14, 16, 16]),
            devant_le_mur(),
            [200, 200],
            carre(10.0, 10.0, 190.0, 190.0),
            3,
        ),
        (
            Box::new(|c: [i32; 3]| {
                c[0] == 300 && (0..40).contains(&c[1]) && (0..40).contains(&c[2])
            }),
            ([300, 0, 0], [301, 40, 40]),
            Camera {
                oeil: [0.0, 20.0, 20.0],
                cible: [1.0, 20.0, 20.0],
                fov: 1.2,
                proche: 0.1,
                loin: 1000.0,
                ..Default::default()
            },
            [200, 200],
            carre(0.0, 0.0, 200.0, 200.0),
            1,
        ),
        (
            Box::new(|c: [i32; 3]| {
                c[1] <= 0 && c[1] > -4 && (-10..200).contains(&c[0]) && (-120..120).contains(&c[2])
            }),
            ([-10, -3, -120], [200, 1, 120]),
            Camera {
                oeil: [0.5, 20.0, 0.5],
                cible: [40.5, 0.0, 0.5],
                fov: 1.0,
                proche: 0.1,
                loin: 400.0,
                ..Default::default()
            },
            [320, 200],
            carre(0.0, 0.0, 320.0, 200.0),
            2,
        ),
    ];
    for (k, (monde, emprise, cam, taille, contour, profondeur)) in scenes.iter().enumerate() {
        let lectures = Cell::new(0usize);
        let compte = |c: [i32; 3]| {
            lectures.set(lectures.get() + 1);
            monde(c)
        };
        let lent = relever(contour, cam, *taille, *profondeur, &compte, None);
        let sans = lectures.replace(0);
        let vite = relever(contour, cam, *taille, *profondeur, &compte, Some(*emprise));
        let avec = lectures.get();
        assert!(!lent.cases.is_empty(), "scène {k} : rien de pris");
        assert!(
            vite.cases == lent.cases,
            "scène {k} : {} cases bornées contre {} sans",
            vite.cases.len(),
            lent.cases.len()
        );
        assert!(avec <= sans, "scène {k} : {avec} lectures contre {sans}");
    }
    // Le mur lointain : presque tous les rayons partent dans le vide, et
    // c'est là que l'emprise paie.
    let (monde, emprise, cam, taille, contour, _) = &scenes[2];
    let lectures = Cell::new(0usize);
    let compte = |c: [i32; 3]| {
        lectures.set(lectures.get() + 1);
        monde(c)
    };
    relever(contour, cam, *taille, 1, &compte, None);
    let sans = lectures.replace(0);
    relever(contour, cam, *taille, 1, &compte, Some(*emprise));
    assert!(
        lectures.get() * 20 < sans,
        "{} lectures bornées contre {sans}",
        lectures.get()
    );
}

// ── le lasso dans l'état ────────────────────────────────────────────────────

/// Ce que la sélection compte — une forme libre par ses cases, une boîte par
/// son volume : des cases qui forment EXACTEMENT une boîte redeviennent une
/// boîte (`Etat::poser_cases`).
fn compte(e: &tf_app::etat::Etat) -> u128 {
    match &e.cases {
        Some(c) => c.len() as u128,
        None => e.selection.boite().map_or(0, |b| b.volume()),
    }
}

fn tracer(e: &mut tf_app::etat::Etat, c: Combinaison, points: &[[f32; 2]]) {
    e.commencer_lasso(points[0], c);
    for p in &points[1..] {
        e.prolonger_lasso(*p);
    }
}

/// **Le lasso de l'état** : il remplace, Ctrl ajoute, le droit retire — et
/// le message dit combien il a pris et ce que la sélection est devenue.
#[test]
fn le_lasso_de_l_etat_remplace_ajoute_retire_et_le_dit() {
    let mut e = tf_app::etat::Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    let sol = |c: [i32; 3]| c[1] == 0;
    let cam = plan([32.0, 32.0], 32.0);
    let taille = [64, 64];

    tracer(
        &mut e,
        Combinaison::Remplacer,
        &[[10.0, 8.0], [20.0, 8.0], [20.0, 18.0], [10.0, 18.0]],
    );
    assert!(e.lasso.is_some());
    assert!(e.finir_lasso(&cam, taille, &sol, None));
    assert!(e.lasso.is_none(), "le contour est refermé");
    assert_eq!(compte(&e), 100);
    assert!(e.cases.is_none(), "un carré plein redevient une boîte");
    assert!(e.message.contains("100 case(s) vue(s)"), "{}", e.message);

    // Ctrl : un second carré, à côté.
    tracer(
        &mut e,
        Combinaison::Ajouter,
        &[[30.0, 8.0], [35.0, 8.0], [35.0, 13.0], [30.0, 13.0]],
    );
    assert!(e.finir_lasso(&cam, taille, &sol, None));
    assert_eq!(
        e.cases
            .as_ref()
            .expect("deux carrés : une forme libre")
            .len(),
        125
    );

    // Le droit retire un morceau du premier.
    tracer(
        &mut e,
        Combinaison::Retirer,
        &[[10.0, 8.0], [15.0, 8.0], [15.0, 18.0], [10.0, 18.0]],
    );
    assert!(e.finir_lasso(&cam, taille, &sol, None));
    let cases = e.cases.as_ref().unwrap();
    assert_eq!(cases.len(), 75);
    assert!(!cases.contient(BlockPos::new(12, 0, 10)));
    assert!(cases.contient(BlockPos::new(17, 0, 10)));
}

/// Un contour qui n'entoure rien, ou rien de plein, ne touche pas à la
/// sélection — et le DIT, avec la bonne raison.
#[test]
fn un_lasso_vide_ne_touche_pas_a_la_selection() {
    let mut e = tf_app::etat::Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    let sol = |c: [i32; 3]| c[1] == 0;
    let cam = plan([32.0, 32.0], 32.0);
    tracer(
        &mut e,
        Combinaison::Remplacer,
        &[[10.0, 8.0], [20.0, 8.0], [20.0, 18.0], [10.0, 18.0]],
    );
    assert!(e.finir_lasso(&cam, [64, 64], &sol, None));
    let avant = e.cases.clone();

    // Un clic sans bouger : trois points ne sont même pas posés.
    tracer(
        &mut e,
        Combinaison::Remplacer,
        &[[40.0, 40.0], [41.0, 40.0]],
    );
    assert!(!e.finir_lasso(&cam, [64, 64], &sol, None));
    assert!(e.message.contains("trop petit"), "{}", e.message);
    assert_eq!(e.cases, avant);

    // Un vrai contour, au-dessus du vide.
    let rien = |_: [i32; 3]| false;
    tracer(
        &mut e,
        Combinaison::Remplacer,
        &[[30.0, 30.0], [50.0, 30.0], [50.0, 50.0], [30.0, 50.0]],
    );
    assert!(!e.finir_lasso(&cam, [64, 64], &rien, None));
    assert!(e.message.contains("rien de plein"), "{}", e.message);
    assert_eq!(e.cases, avant);
}

/// **En plan, le lasso prend ce que la COUPE montre**, pas le plafond
/// qu'elle a retiré.
#[test]
fn en_plan_le_lasso_passe_sous_la_coupe() {
    let mut e = tf_app::etat::Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    // Un sol à 0, un plafond à 5.
    let piece = |c: [i32; 3]| c[1] == 0 || c[1] == 5;
    let mut cam = plan([32.0, 32.0], 32.0);
    let contour = [[10.0, 8.0], [20.0, 8.0], [20.0, 18.0], [10.0, 18.0]];
    tracer(&mut e, Combinaison::Remplacer, &contour);
    assert!(e.finir_lasso(&cam, [64, 64], &piece, Some(([0, 0, 0], [64, 6, 64]))));
    let b = e.selection.boite().unwrap();
    assert_eq!(
        (b.min.y, b.max.y, compte(&e)),
        (5, 5, 100),
        "sans coupe : le plafond"
    );
    cam.coupe = Some(tf_render::Coupe::horizontale(2.5));
    tracer(&mut e, Combinaison::Remplacer, &contour);
    assert!(e.finir_lasso(&cam, [64, 64], &piece, Some(([0, 0, 0], [64, 6, 64]))));
    let b = e.selection.boite().unwrap();
    assert_eq!(
        (b.min.y, b.max.y, compte(&e)),
        (0, 0, 100),
        "sous la coupe : le sol"
    );
    // Sans emprise, rien ne plafonne la marche : c'est le PRÉDICAT qui coupe,
    // et l'emprise rognée n'en est qu'une économie — elle garde exactement ce
    // que la coupe laisse voir, la couche tranchée comprise, croisé à
    // `Coupe::laisse_voir` dans `tf-render/tests/coupe.rs`.
    tracer(&mut e, Combinaison::Remplacer, &contour);
    assert!(e.finir_lasso(&cam, [64, 64], &piece, None));
    let b = e.selection.boite().unwrap();
    assert_eq!(
        (b.min.y, b.max.y),
        (0, 0),
        "sans emprise, toujours sous la coupe"
    );
    cam.coupe = Some(tf_render::Coupe::horizontale(4.5));
    tracer(&mut e, Combinaison::Remplacer, &contour);
    assert!(e.finir_lasso(&cam, [64, 64], &piece, Some(([0, 0, 0], [64, 6, 64]))));
    let b = e.selection.boite().unwrap();
    assert_eq!(
        (b.min.y, b.max.y),
        (0, 0),
        "un plafond juste au-dessus de la coupe"
    );
}
