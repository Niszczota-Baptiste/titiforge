//! **Une vue dans une ZONE de la cible** — ce que la fenêtre dessine quand
//! la disposition porte plusieurs vues, ou des fenêtres autour de la vue.
//!
//! La propriété qui compte se vérifie AU PIXEL : une vue rendue dans une
//! zone est exactement la vue rendue seule dans une cible de la taille de la
//! zone. Pas « à peu près » : le viewport ne fait que déplacer l'image, et un
//! écart d'un pixel voudrait dire que la visée — qui lit la zone — viserait à
//! côté de ce qu'on voit. Et une seconde vue n'efface pas la première.

use tf_anvil::{bits_for, pack, Packing, Section, StateId};
use tf_mesh::{Grille, TableFormes};
use tf_render::{Appareil, Arene, AtlasGpu, Camera, Cible, Scene, Zone};

fn app() -> Option<Appareil> {
    match Appareil::ouvrir() {
        Ok(a) => Some(a),
        Err(e) => {
            eprintln!("pas d'adaptateur graphique ici ({e}) : test sauté");
            None
        }
    }
}

fn section(mut f: impl FnMut(i32, i32, i32) -> StateId) -> Section {
    let mut palette: Vec<StateId> = Vec::new();
    let mut idx = vec![0u16; 4096];
    for by in 0..16i32 {
        for bz in 0..16i32 {
            for bx in 0..16i32 {
                let id = f(bx, by, bz);
                let k = palette.iter().position(|p| *p == id).unwrap_or_else(|| {
                    palette.push(id);
                    palette.len() - 1
                });
                idx[(by * 256 + bz * 16 + bx) as usize] = k as u16;
            }
        }
    }
    let bits = bits_for(palette.len());
    let data = if palette.len() == 1 {
        Vec::new()
    } else {
        pack(&idx, bits as usize, Packing::NoStraddle)
    };
    Section {
        y: 0,
        palette,
        bits,
        data: data.into_boxed_slice(),
        packing: Packing::NoStraddle,
    }
}

/// Un petit escalier de cubes : assez de relief pour que deux caméras
/// différentes donnent deux images différentes.
fn scene(app: &Appareil) -> (Scene, [f32; 3], [f32; 3]) {
    let mut t = TableFormes::new();
    t.pousser(true, false, Vec::new());
    t.pousser(false, true, Vec::new());
    let mut g = Grille::new();
    g.poser(
        0,
        0,
        section(|x, y, z| {
            StateId::from((4..12).contains(&x) && (4..12).contains(&z) && y <= (x - 4) / 2)
        }),
    );
    let chantier = g.mailler(&t);
    let arene = Arene::depuis(&chantier, &|_, _, _| (0, [1.0; 3], tf_render::Sens::DROIT));
    let atlas = AtlasGpu::nouveau(app, 4, 1, &[255u8; 4 * 4 * 4]);
    let (min, max) = arene.bornes().unwrap();
    (Scene::nouvelle(app, &arene, &atlas), min, max)
}

/// La tranche `zone` d'une image de `largeur` pixels de large.
fn tranche(image: &[u8], largeur: u32, z: Zone) -> Vec<u8> {
    let mut v = Vec::new();
    for y in z.y..z.y + z.hauteur {
        let debut = ((y * largeur + z.x) * 4) as usize;
        v.extend_from_slice(&image[debut..debut + (z.largeur * 4) as usize]);
    }
    v
}

#[test]
fn une_vue_dans_une_zone_est_la_vue_seule_au_pixel_pres() {
    let Some(app) = app() else { return };
    let (s, min, max) = scene(&app);
    let zone = Zone {
        x: 37,
        y: 21,
        largeur: 96,
        hauteur: 64,
    };
    let cam = Camera::cadrer(min, max, zone.largeur as f32 / zone.hauteur as f32);
    let (seule, _) = s.rendre(&Cible::nouvelle(&app, zone.largeur, zone.hauteur), &cam);
    let (grande, compte) = s.rendre_zones(&Cible::nouvelle(&app, 200, 120), &[(zone, cam)]);
    assert!(compte.appels_de_dessin >= 1);
    assert_eq!(
        tranche(&grande, 200, zone),
        seule,
        "la zone doit être l'image de la vue seule"
    );
    // L'image a bien du relief : sinon l'égalité ne prouverait rien.
    let fond = &seule[..4];
    assert!(
        seule.chunks_exact(4).any(|p| p != fond),
        "la vue doit montrer l'escalier"
    );
    // Hors de la zone, le fond de la scène : rien n'a débordé.
    for (i, p) in grande.chunks_exact(4).enumerate() {
        let (x, y) = ((i % 200) as u32, (i / 200) as u32);
        let dedans =
            x >= zone.x && x < zone.x + zone.largeur && y >= zone.y && y < zone.y + zone.hauteur;
        if !dedans {
            assert_eq!(p, fond, "({x}, {y}) hors de la zone");
        }
    }
}

/// **Deux vues côte à côte** : la seconde n'efface pas la première, et
/// chacune est l'image de SA caméra — pas celle de la dernière écrite, qui
/// gagnerait si les deux partaient dans la même soumission.
#[test]
fn deux_vues_gardent_chacune_sa_camera() {
    let Some(app) = app() else { return };
    let (s, min, max) = scene(&app);
    let gauche = Zone {
        x: 0,
        y: 0,
        largeur: 80,
        hauteur: 90,
    };
    let droite = Zone {
        x: 80,
        y: 0,
        largeur: 80,
        hauteur: 90,
    };
    let aspect = 80.0 / 90.0;
    let a = Camera::cadrer(min, max, aspect);
    let mut b = a;
    b.oeil = [b.oeil[0] + 14.0, b.oeil[1] + 6.0, b.oeil[2] - 9.0];
    let (img_a, _) = s.rendre(&Cible::nouvelle(&app, 80, 90), &a);
    let (img_b, _) = s.rendre(&Cible::nouvelle(&app, 80, 90), &b);
    assert_ne!(img_a, img_b, "deux caméras, deux images");
    let (les_deux, _) =
        s.rendre_zones(&Cible::nouvelle(&app, 160, 90), &[(gauche, a), (droite, b)]);
    assert_eq!(tranche(&les_deux, 160, gauche), img_a, "la vue de gauche");
    assert_eq!(tranche(&les_deux, 160, droite), img_b, "la vue de droite");
}

/// Une zone qui déborde est ROGNÉE à la cible ; une zone vide ne dessine
/// rien — et ne fait pas échouer la passe : sans vue, la cible est effacée.
#[test]
fn une_zone_se_rogne_a_sa_cible() {
    let z = Zone {
        x: 150,
        y: 80,
        largeur: 100,
        hauteur: 100,
    };
    assert_eq!(
        z.dans(200, 120),
        Some(Zone {
            x: 150,
            y: 80,
            largeur: 50,
            hauteur: 40,
        })
    );
    assert_eq!(z.dans(150, 120), None, "rien ne reste à droite du bord");
    assert_eq!(Zone::entiere(0, 10).dans(0, 10), None);
    assert_eq!(Zone::entiere(7, 5).dans(7, 5), Some(Zone::entiere(7, 5)));
    let Some(app) = app() else { return };
    let (s, min, max) = scene(&app);
    let cam = Camera::cadrer(min, max, 1.0);
    let (vide, compte) = s.rendre_zones(&Cible::nouvelle(&app, 32, 32), &[]);
    assert_eq!(compte, tf_render::Compte::default());
    let (une, _) = s.rendre(&Cible::nouvelle(&app, 32, 32), &cam);
    let fond = &une[..4];
    assert!(
        vide.chunks_exact(4).all(|p| p == fond),
        "sans vue : le fond"
    );
    let (hors, _) = s.rendre_zones(
        &Cible::nouvelle(&app, 32, 32),
        &[(
            Zone {
                x: 40,
                y: 0,
                largeur: 8,
                hauteur: 8,
            },
            cam,
        )],
    );
    assert!(
        hors.chunks_exact(4).all(|p| p == fond),
        "une zone hors cible : le fond"
    );
}

/// **Une zone étroite n'est pas une vue écrasée** : son rapport d'image est
/// le SIEN. Une face carrée vue de face, dans une zone deux fois plus large
/// que haute, reste carrée à l'écran — l'étirer de la largeur de la zone
/// serait ce qu'un rapport d'image faux donne, sans la moindre erreur.
#[test]
fn une_zone_garde_son_rapport_d_image() {
    let Some(app) = app() else { return };
    let mut t = TableFormes::new();
    t.pousser(true, false, Vec::new());
    t.pousser(false, true, Vec::new());
    let mut g = Grille::new();
    g.poser(
        0,
        0,
        section(|x, y, z| StateId::from((x, y, z) == (8, 8, 8))),
    );
    let chantier = g.mailler(&t);
    let arene = Arene::depuis(&chantier, &|_, _, _| (0, [1.0; 3], tf_render::Sens::DROIT));
    let atlas = AtlasGpu::nouveau(&app, 4, 1, &[255u8; 4 * 4 * 4]);
    let s = Scene::nouvelle(&app, &arene, &atlas);
    // De face, droit sur la face nord du cube.
    let cam = Camera {
        oeil: [8.5, 8.5, 2.0],
        cible: [8.5, 8.5, 8.5],
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 100.0,
        ..Default::default()
    };
    let zone = Zone {
        x: 10,
        y: 6,
        largeur: 160,
        hauteur: 80,
    };
    let (img, _) = s.rendre_zones(&Cible::nouvelle(&app, 200, 100), &[(zone, cam)]);
    let fond = img[..4].to_vec();
    let (mut x0, mut x1, mut y0, mut y1) = (u32::MAX, 0, u32::MAX, 0);
    for (i, p) in img.chunks_exact(4).enumerate() {
        if p != fond.as_slice() {
            let (x, y) = ((i % 200) as u32, (i / 200) as u32);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
    }
    let (l, h) = ((x1 + 1 - x0) as i32, (y1 + 1 - y0) as i32);
    assert!(h >= 8, "témoin : la face se voit ({l} × {h})");
    assert!(
        (l - h).abs() <= 1,
        "une face carrée reste carrée : {l} × {h}"
    );
}
