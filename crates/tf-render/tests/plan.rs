//! La VUE EN PLAN et l'ÉLÉVATION, vérifiées au pixel : une projection
//! orthogonale vue de dessus ou de face, coupée à une hauteur ou à une
//! profondeur, et ce que la coupe tranche rempli d'un aplat hachuré DANS le
//! plan de coupe.
//!
//! Chaque propriété a son TÉMOIN — la même scène sans la chose qu'on teste —,
//! sinon un test vert ne dirait pas qu'il a mesuré quoi que ce soit : une
//! image ne prouve que ce qu'elle montre.

use tf_anvil::{bits_for, pack, Packing, Section, StateId};
use tf_mesh::forme::{Cuboide, Formes};
use tf_mesh::{Grille, TableFormes};
use tf_render::{
    faces_de, ndc_du_pixel, viser, Appareil, Arene, AreneModeles, AtlasGpu, Camera, Cible, Coupe,
    HabillageFaces, Scene,
};

const AIR: StateId = 0;
const CUBE: StateId = 1;
const DALLE: StateId = 2;
const PLAT: StateId = 3;

/// L'image : 256 × 256, et une demi-hauteur de 8 blocs — un bloc fait donc
/// exactement seize pixels, et ses bords tombent sur des bords de pixel.
const COTE: u32 = 256;
const DEMI: f32 = 8.0;

fn app() -> Option<Appareil> {
    match Appareil::ouvrir() {
        Ok(a) => Some(a),
        Err(e) => {
            eprintln!("pas d'adaptateur graphique ici ({e}) : test sauté");
            None
        }
    }
}

fn table() -> TableFormes {
    let mut t = TableFormes::new();
    t.pousser(true, false, Vec::new());
    t.pousser(false, true, Vec::new());
    t.pousser(
        false,
        false,
        vec![Cuboide {
            min: [0.0, 0.0, 0.0],
            max: [16.0, 8.0, 16.0],
            faces: 0x3F,
            cull: 0x3F,
        }],
    );
    // Un bloc PLAT — un rail, un tapis de lierre : un plan sans épaisseur
    // dont les deux faces se superposent.
    t.pousser(
        false,
        false,
        vec![Cuboide {
            min: [0.0, 1.0, 0.0],
            max: [16.0, 1.0, 16.0],
            faces: 0x3F,
            cull: 0,
        }],
    );
    t
}

fn section(mut f: impl FnMut(i32, i32, i32) -> StateId) -> Section {
    let mut palette: Vec<StateId> = Vec::new();
    let mut idx = vec![0u16; 4096];
    for by in 0..16i32 {
        for bz in 0..16i32 {
            for bx in 0..16i32 {
                let id = f(bx, by, bz);
                let k = match palette.iter().position(|p| *p == id) {
                    Some(k) => k,
                    None => {
                        palette.push(id);
                        palette.len() - 1
                    }
                };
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

/// Une texture blanche : l'ombrage seul décide de la couleur — le dessus
/// d'un bloc sort à 255, et rien de ce que la scène dessine n'est sombre.
/// Un pixel sombre ne peut donc venir que du poché.
fn atlas_blanc(app: &Appareil) -> AtlasGpu {
    AtlasGpu::nouveau(app, 4, 1, &[255u8; 4 * 4 * 4])
}

fn blanc(n: usize) -> Vec<HabillageFaces> {
    vec![std::array::from_fn(|_| (0u32, [1.0f32; 3], [0.0, 0.0, 16.0, 16.0], false)); n]
}

/// La scène des blocs que `f` pose dans la section (0, 0, 0).
fn scene(app: &Appareil, f: impl FnMut(i32, i32, i32) -> StateId) -> Scene {
    let t = table();
    let mut g = Grille::new();
    g.poser(0, 0, section(f));
    let ch = g.mailler(&t);
    let arene = Arene::depuis(&ch, &|_, _, _| (0, [1.0; 3], tf_render::Sens::DROIT));
    let modeles = AreneModeles::sans_biome(&ch, &|s| {
        let c = t.cuboides(s);
        faces_de(c, &blanc(c.len()))
    });
    Scene::avec_modeles(app, &arene, &modeles, &atlas_blanc(app))
}

/// Vue de DESSUS, le nord en haut de l'image, centrée sur `(x, z)`.
fn plan(x: f32, z: f32, coupe: Option<f32>) -> Camera {
    Camera {
        oeil: [x, 40.0, z],
        cible: [x, 39.0, z],
        haut: [0.0, 0.0, -1.0],
        ortho: Some(DEMI),
        proche: 0.0,
        loin: 80.0,
        coupe: coupe.map(Coupe::horizontale),
        ..Camera::default()
    }
}

fn rendre(app: &Appareil, s: &Scene, cam: &Camera) -> Vec<u8> {
    s.rendre(&Cible::nouvelle(app, COTE, COTE), cam).0
}

fn pixel(p: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * COTE + x) * 4) as usize;
    [p[i], p[i + 1], p[i + 2]]
}

/// Les pixels qui ne sont pas le fond, dans la colonne de pixels `x0..x1`.
/// Le fond se MESURE dans un coin, il ne se recopie pas : la couleur
/// d'effacement est linéaire, la cible sRGB.
fn dessines(p: &[u8], x0: u32, x1: u32) -> u32 {
    let fond = pixel(p, 0, 0);
    let mut n = 0;
    for y in 0..COTE {
        for x in x0..x1 {
            if pixel(p, x, y) != fond {
                n += 1;
            }
        }
    }
    n
}

/// Les cases pleines d'une scène de test, par leurs coordonnées.
type Pleine = fn(i32, i32, i32) -> bool;

/// La caméra qui tranche la couche `k`.
type CoupeA = fn(i32) -> Camera;

/// Un aplat de coupe : gris, sombre — rien d'autre dans ces scènes ne l'est.
fn est_poche(c: [u8; 3]) -> bool {
    c[0] == c[1] && c[1] == c[2] && (20..130).contains(&c[0])
}

/// **En plan, ce qui est haut n'est pas plus gros.** Deux blocs de même
/// emprise, l'un au sol et l'autre douze blocs plus haut : seize pixels sur
/// seize chacun. Le témoin — la même scène en perspective, depuis le même
/// œil — montre le haut plus de deux fois plus gros (mesuré : 120 pixels
/// contre 49), donc que le test sait voir la différence.
#[test]
fn en_plan_ce_qui_est_haut_n_est_pas_plus_gros() {
    let Some(app) = app() else { return };
    let s = scene(&app, |x, y, z| match (x, y, z) {
        (4, 0, 8) | (11, 12, 8) => CUBE,
        _ => AIR,
    });
    let cam = plan(8.0, 8.0, None);
    let p = rendre(&app, &s, &cam);
    let (bas, haut) = (dessines(&p, 0, COTE / 2), dessines(&p, COTE / 2, COTE));
    assert_eq!(bas, 256, "le bloc du sol : 16 × 16 pixels");
    assert_eq!(haut, 256, "le bloc du haut : 16 × 16 pixels, comme l'autre");
    // Exactement là où la géométrie dit : x de 4 à 5 → pixels 64 à 80.
    assert_ne!(pixel(&p, 72, 136), pixel(&p, 0, 0));
    assert_eq!(pixel(&p, 60, 136), pixel(&p, 0, 0));

    let perspective = Camera {
        ortho: None,
        proche: 0.1,
        ..cam
    };
    let p = rendre(&app, &s, &perspective);
    let (bas, haut) = (dessines(&p, 0, COTE / 2), dessines(&p, COTE / 2, COTE));
    assert!(
        haut > bas * 2,
        "témoin : en perspective le haut est plus gros ({haut} contre {bas})"
    );
}

/// **La coupe retire ce qui est au-dessus, et remplit ce qu'elle tranche.**
/// Un pilier de seize blocs coupé à mi-hauteur : son emprise devient un
/// aplat sombre, de la même taille exactement ; un bloc entièrement sous la
/// coupe ne change pas d'un pixel. Sans coupe — le témoin —, le dessus du
/// pilier est blanc.
#[test]
fn la_coupe_retire_le_dessus_et_remplit_ce_qu_elle_tranche() {
    let Some(app) = app() else { return };
    let s = scene(&app, |x, y, z| match (x, y, z) {
        (8, _, 8) => CUBE,
        (3, 2, 3) => CUBE,
        _ => AIR,
    });
    let entier = rendre(&app, &s, &plan(8.0, 8.0, None));
    let coupe = rendre(&app, &s, &plan(8.0, 8.0, Some(7.5)));

    // Le pilier : x de 8 à 9, z de 8 à 9 → pixels 128 à 144.
    assert_eq!(
        pixel(&entier, 136, 136),
        [255; 3],
        "témoin : le dessus du pilier"
    );
    let mut tranche = 0;
    for y in 128..144 {
        for x in 128..144 {
            let c = pixel(&coupe, x, y);
            assert!(
                est_poche(c),
                "en ({x}, {y}) : {c:?} n'est pas un aplat de coupe"
            );
            tranche += 1;
        }
    }
    assert_eq!(tranche, 256);
    // Et RIEN hors de l'emprise du pilier n'est devenu un aplat.
    let fond = pixel(&coupe, 0, 0);
    for y in 0..COTE {
        for x in 0..COTE {
            let dedans = (128..144).contains(&x) && (128..144).contains(&y);
            if !dedans {
                assert!(
                    !est_poche(pixel(&coupe, x, y)),
                    "aplat hors du pilier en ({x}, {y})"
                );
            }
        }
    }
    // Le bloc bas : x de 3 à 4, z de 3 à 4 → pixels 48 à 64. Identique.
    for y in 48..64 {
        for x in 48..64 {
            assert_eq!(pixel(&coupe, x, y), pixel(&entier, x, y), "en ({x}, {y})");
            assert_ne!(pixel(&coupe, x, y), fond);
        }
    }
}

/// **La coupe vaut aussi en perspective** — la coupe au niveau d'une vue 3D.
/// Un pilier vu de côté : au-dessus de la coupe, plus rien ; en dessous, la
/// même image qu'avant.
#[test]
fn la_coupe_vaut_aussi_en_perspective() {
    let Some(app) = app() else { return };
    let s = scene(&app, |x, _, z| if (x, z) == (8, 8) { CUBE } else { AIR });
    let cam = Camera {
        oeil: [8.5, 4.0, -12.0],
        cible: [8.5, 4.0, 8.5],
        ..Camera::default()
    };
    let entier = rendre(&app, &s, &cam);
    let coupe = rendre(
        &app,
        &s,
        &Camera {
            coupe: Some(Coupe::horizontale(4.0)),
            ..cam
        },
    );
    // L'œil est à la hauteur de la coupe : elle passe au milieu de l'image.
    let haut = |p: &[u8]| {
        let fond = pixel(p, 0, 0);
        (0..COTE / 2 - 4)
            .flat_map(|y| (0..COTE).map(move |x| (x, y)))
            .filter(|&(x, y)| pixel(p, x, y) != fond)
            .count()
    };
    assert!(
        haut(&entier) > 200,
        "témoin : le pilier monte au-dessus du milieu"
    );
    assert_eq!(haut(&coupe), 0, "au-dessus de la coupe, rien");
    for y in COTE / 2 + 4..COTE {
        for x in 0..COTE {
            assert_eq!(pixel(&coupe, x, y), pixel(&entier, x, y), "en ({x}, {y})");
        }
    }
}

/// **Un bloc-MODÈLE se coupe aussi** — une dalle au-dessus de la coupe
/// disparaît, celle d'en dessous reste.
#[test]
fn un_bloc_modele_se_coupe_aussi() {
    let Some(app) = app() else { return };
    let s = scene(&app, |x, y, z| match (x, y, z) {
        (4, 10, 8) => DALLE,
        (11, 2, 8) => DALLE,
        _ => AIR,
    });
    let entier = rendre(&app, &s, &plan(8.0, 8.0, None));
    let coupe = rendre(&app, &s, &plan(8.0, 8.0, Some(7.5)));
    assert_eq!(
        dessines(&entier, 0, COTE / 2),
        256,
        "témoin : la dalle haute"
    );
    assert_eq!(
        dessines(&coupe, 0, COTE / 2),
        0,
        "la dalle haute est coupée"
    );
    assert_eq!(
        dessines(&coupe, COTE / 2, COTE),
        256,
        "la dalle basse reste"
    );
}

/// **Un clic tombe sur ce que l'image montre sous lui.** En plan, les rayons
/// sont parallèles et partent de points différents : un rayon parti de l'œil
/// viserait le centre de l'image quel que soit le curseur. Croisé à l'IMAGE :
/// chaque pixel où un bloc est dessiné vise ce bloc, chaque pixel de fond ne
/// vise rien.
#[test]
fn un_clic_en_plan_vise_ce_que_l_image_montre() {
    let Some(app) = app() else { return };
    let blocs = [[4, 0, 8], [11, 12, 8], [8, 5, 2]];
    let s = scene(&app, |x, y, z| {
        if blocs.contains(&[x, y, z]) {
            CUBE
        } else {
            AIR
        }
    });
    let cam = plan(8.0, 8.0, None);
    let p = rendre(&app, &s, &cam);
    let fond = pixel(&p, 0, 0);
    let solide = |q: [i32; 3]| blocs.contains(&q);
    let mut vises = 0;
    // Un pixel sur quatre dans chaque sens, en son CENTRE.
    for y in (2..COTE).step_by(4) {
        for x in (2..COTE).step_by(4) {
            let ndc = ndc_du_pixel([x as f32 + 0.5, y as f32 + 0.5], [COTE, COTE]);
            let (o, d) = cam.rayon(ndc, 1.0);
            let touche = viser(o, d, 80.0, &solide);
            let montre = pixel(&p, x, y) != fond;
            assert_eq!(touche.is_some(), montre, "pixel ({x}, {y})");
            if touche.is_some() {
                vises += 1;
            }
        }
    }
    assert_eq!(vises, 3 * 16, "trois blocs de 4 × 4 échantillons");
}

/// Le point à la distance `d` le long du regard, en profondeur d'image.
fn profondeur(cam: &Camera, d: f32) -> f32 {
    let (avant, _, _) = cam.base();
    let p = [
        cam.oeil[0] + avant[0] * d,
        cam.oeil[1] + avant[1] * d,
        cam.oeil[2] + avant[2] * d,
        1.0,
    ];
    let vp = cam.gpu(1.0).vue_projection;
    let c: Vec<f32> = (0..4)
        .map(|j| (0..4).map(|i| p[i] * vp[i][j]).sum())
        .collect();
    c[2] / c[3]
}

fn bornes_de_profondeur(cam: &Camera) {
    if cam.ortho.is_none() && cam.proche <= 0.0 {
        return; // une perspective n'a pas de plan proche derrière l'œil
    }
    let (z0, z1) = (profondeur(cam, cam.proche), profondeur(cam, cam.loin));
    assert!(z0.abs() < 1e-4, "{:?} : le plan proche en {z0}", cam.ortho);
    assert!(
        (z1 - 1.0).abs() < 1e-4,
        "{:?} : le plan lointain en {z1}",
        cam.ortho
    );
}

/// **La matrice et le rayon disent la même chose** — sans GPU. Un point pris
/// sur le rayon d'un pixel, projeté par la matrice, retombe sur ce pixel :
/// en perspective comme en plan, à tout format d'image, à tout « haut ».
/// Une image carrée ne verrait pas un rapport d'aspect oublié ; ici on en
/// essaie trois.
#[test]
fn la_matrice_et_le_rayon_s_accordent() {
    let cams = [
        Camera {
            oeil: [3.0, 12.0, -4.0],
            cible: [7.0, 9.0, 2.0],
            ..Camera::default()
        },
        plan(5.0, -3.0, Some(2.5)),
        Camera {
            haut: [0.6, 0.0, 0.8],
            ..plan(-1.0, 4.0, None)
        },
    ];
    for cam in cams {
        // Les deux plans tombent sur 0 et 1 — y compris un plan proche
        // AU-DESSUS de l'œil, celui de la vue en plan de la coque.
        bornes_de_profondeur(&cam);
        bornes_de_profondeur(&Camera {
            proche: -30.0,
            ..cam
        });
        for aspect in [0.6f32, 1.0, 1.77] {
            let vp = cam.gpu(aspect).vue_projection;
            for ndc in [[0.0, 0.0], [0.8, -0.3], [-0.95, 0.9], [0.4, 0.66]] {
                let (o, d) = cam.rayon(ndc, aspect);
                let p = [o[0] + d[0] * 7.0, o[1] + d[1] * 7.0, o[2] + d[2] * 7.0, 1.0];
                // `vp[i][j]` envoie la composante i vers la sortie j.
                let clip: Vec<f32> = (0..4)
                    .map(|j| (0..4).map(|i| p[i] * vp[i][j]).sum())
                    .collect();
                let (x, y) = (clip[0] / clip[3], clip[1] / clip[3]);
                assert!(
                    (x - ndc[0]).abs() < 1e-4 && (y - ndc[1]).abs() < 1e-4,
                    "{:?}, aspect {aspect} : le rayon de {ndc:?} retombe en ({x}, {y})",
                    cam.ortho
                );
                let z = clip[2] / clip[3];
                assert!((0.0..=1.0).contains(&z), "profondeur hors de 0..1 : {z}");
            }
        }
    }
}

/// **Projeter est l'inverse du rayon** : un point pris sur le rayon d'un
/// pixel retombe sur ce pixel, à toute distance, dans les deux projections
/// et à tout format d'image — c'est ce qui fait que le lasso sélectionne ce
/// qu'on a entouré et pas son voisin. Et un point DERRIÈRE l'œil n'a pas de
/// projection : la lui inventer le ferait apparaître retourné à l'écran.
#[test]
fn projeter_est_l_inverse_du_rayon() {
    let cams = [
        Camera {
            oeil: [3.0, 12.0, -4.0],
            cible: [7.0, 9.0, 2.0],
            ..Camera::default()
        },
        plan(5.0, -3.0, Some(2.5)),
        Camera {
            haut: [0.6, 0.0, 0.8],
            ..plan(-1.0, 4.0, None)
        },
    ];
    for cam in cams {
        for aspect in [0.6f32, 1.0, 1.77] {
            for ndc in [[0.0, 0.0], [0.8, -0.3], [-0.95, 0.9], [0.4, 0.66]] {
                let (o, d) = cam.rayon(ndc, aspect);
                for t in [0.5f32, 7.0, 300.0] {
                    let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
                    let q = cam.projeter(p, aspect).expect("devant l'œil");
                    assert!(
                        (q[0] - ndc[0]).abs() < 1e-3 && (q[1] - ndc[1]).abs() < 1e-3,
                        "{:?}, aspect {aspect}, t {t} : {ndc:?} revient en {q:?}",
                        cam.ortho
                    );
                }
            }
        }
    }
    let cam = Camera {
        oeil: [0.0, 0.0, 0.0],
        cible: [0.0, 0.0, 1.0],
        ..Camera::default()
    };
    assert!(cam.projeter([0.0, 0.0, -5.0], 1.0).is_none(), "derrière");
    assert!(
        cam.projeter([1.0, 0.0, 0.0], 1.0).is_none(),
        "dans le plan de l'œil"
    );
}

/// **Un bloc-modèle TRANCHÉ se remplit d'un aplat**, comme un cube : une
/// dalle à cheval sur la coupe montre son dessous vu de dos. Et un bloc
/// PLAT n'en a jamais — il n'a pas d'intérieur, et la face qu'on voit de dos
/// est la même que celle qu'on voit de face.
#[test]
fn un_bloc_modele_tranche_se_remplit_et_un_plat_jamais() {
    let Some(app) = app() else { return };
    // La dalle (4, 7, 8) va de y = 7 à 7,5 ; la coupe passe à 7,25.
    let s = scene(&app, |x, y, z| match (x, y, z) {
        (4, 7, 8) => DALLE,
        (11, 2, 8) => PLAT,
        _ => AIR,
    });
    let p = rendre(&app, &s, &plan(8.0, 8.0, Some(7.25)));
    // La dalle : x de 4 à 5, z de 8 à 9 → pixels 64..80 × 128..144.
    for y in 128..144 {
        for x in 64..80 {
            let c = pixel(&p, x, y);
            assert!(est_poche(c), "dalle tranchée en ({x}, {y}) : {c:?}");
        }
    }
    // Le plat : x de 11 à 12 → pixels 176..192. Entièrement sous la coupe,
    // dessiné, et pas un pixel d'aplat.
    let fond = pixel(&p, 0, 0);
    for y in 128..144 {
        for x in 176..192 {
            let c = pixel(&p, x, y);
            assert_ne!(c, fond, "le plat se dessine en ({x}, {y})");
            assert!(
                !est_poche(c),
                "un plat n'a pas d'intérieur : {c:?} en ({x}, {y})"
            );
        }
    }
}

/// L'ÉLÉVATION de la coque : orthogonale, le regard vers le NORD (−Z), le
/// haut du monde en haut de l'image, l'œil À la coupe en `z` et le plan
/// proche loin derrière lui — ce qui dépasse de la coupe vers l'œil serait
/// dessiné, sans la coupe.
fn elevation(x: f32, y: f32, z: f32, coupe: bool) -> Camera {
    let oeil = [x, y, z];
    let regard = [0.0, 0.0, -1.0];
    Camera {
        oeil,
        cible: [x, y, z - 1.0],
        haut: [0.0, 1.0, 0.0],
        ortho: Some(DEMI),
        proche: -80.0,
        loin: 80.0,
        coupe: coupe.then(|| Coupe::verticale(oeil, regard)),
        ..Camera::default()
    }
}

/// **Une coupe VERTICALE retire ce qui est entre l'œil et elle, et remplit
/// ce qu'elle tranche** — d'un aplat hachuré dans SON plan. Un mur d'une
/// couche (z = 8, de x 4 à 12 et de y 4 à 12) coupé en son milieu : son
/// emprise devient un aplat, de la même taille exactement ; un bloc DEVANT
/// la coupe disparaît ; un bloc derrière ne change pas d'un pixel. Sans la
/// coupe — le témoin —, la face du mur est claire et le bloc de devant est
/// là.
///
/// Les hachures suivent `x + y` : elles changent le long d'une LIGNE et
/// d'une COLONNE de pixels. Des hachures de plan (`x + z`, la normale prise
/// pour verticale) seraient constantes le long d'une colonne, puisque `z`
/// ne varie pas sur le mur.
#[test]
fn une_coupe_verticale_remplit_ce_qu_elle_tranche_dans_son_plan() {
    let Some(app) = app() else { return };
    let s = scene(&app, |x, y, z| match (x, y, z) {
        (4..=11, 4..=11, 8) => CUBE,
        (2, 2, 10) => CUBE,
        (13, 13, 5) => CUBE,
        _ => AIR,
    });
    let entier = rendre(&app, &s, &elevation(8.0, 8.0, 8.5, false));
    let coupe = rendre(&app, &s, &elevation(8.0, 8.0, 8.5, true));
    let fond = pixel(&coupe, 0, 0);

    // Le mur : x de 4 à 12 → pixels 64 à 192 ; y de 4 à 12 → pixels 192
    // (en bas) à 64 (en haut).
    let c = pixel(&entier, 128, 128);
    assert!(
        c != fond && !est_poche(c),
        "témoin : la face du mur est claire ({c:?})"
    );
    let mut tranche = 0;
    for y in 64..192 {
        for x in 64..192 {
            let c = pixel(&coupe, x, y);
            assert!(
                est_poche(c),
                "en ({x}, {y}) : {c:?} n'est pas un aplat de coupe"
            );
            tranche += 1;
        }
    }
    assert_eq!(tranche, 128 * 128);
    // Rien hors de l'emprise du mur n'est un aplat.
    for y in 0..COTE {
        for x in 0..COTE {
            let dedans = (64..192).contains(&x) && (64..192).contains(&y);
            if !dedans {
                assert!(
                    !est_poche(pixel(&coupe, x, y)),
                    "aplat hors du mur en ({x}, {y})"
                );
            }
        }
    }
    // Les hachures DANS le plan de coupe : deux teintes le long d'une
    // colonne, et deux le long d'une ligne.
    let teintes = |px: &mut dyn Iterator<Item = (u32, u32)>| {
        let mut t: Vec<[u8; 3]> = px.map(|(x, y)| pixel(&coupe, x, y)).collect();
        t.sort();
        t.dedup();
        t.len()
    };
    assert!(
        teintes(&mut (64..192).map(|y| (100, y))) >= 2,
        "une colonne traverse des hachures"
    );
    assert!(
        teintes(&mut (64..192).map(|x| (x, 100))) >= 2,
        "une ligne traverse des hachures"
    );

    // Le bloc DEVANT la coupe (z = 10) : x de 2 à 3 → pixels 32 à 48 ;
    // y de 2 à 3 → pixels 208 à 224. Là dans le témoin, parti avec la coupe.
    for y in 208..224 {
        for x in 32..48 {
            assert_ne!(pixel(&entier, x, y), fond, "témoin : le bloc de devant");
            assert_eq!(pixel(&coupe, x, y), fond, "le bloc de devant est ôté");
        }
    }
    // Le bloc DERRIÈRE (z = 5) : x de 13 à 14 → pixels 208 à 224 ; y de 13
    // à 14 → pixels 32 à 48. Identique.
    for y in 32..48 {
        for x in 208..224 {
            assert_ne!(pixel(&coupe, x, y), fond);
            assert_eq!(pixel(&coupe, x, y), pixel(&entier, x, y), "en ({x}, {y})");
        }
    }
}

/// **Une coupe verticale tranche aussi les blocs-MODÈLES** — la même règle
/// que les cubes, dans l'autre passe. Une dalle devant la coupe disparaît,
/// une dalle derrière ne change pas d'un pixel, et une dalle que la coupe
/// traverse se remplit d'aplat. Le témoin, sans coupe, les montre toutes
/// les trois, claires.
#[test]
fn une_coupe_verticale_tranche_aussi_les_modeles() {
    let Some(app) = app() else { return };
    let s = scene(&app, |x, y, z| match (x, y, z) {
        (2, 2, 10) => DALLE,
        (13, 2, 5) => DALLE,
        (6, 6, 8) => DALLE,
        _ => AIR,
    });
    let entier = rendre(&app, &s, &elevation(8.0, 8.0, 8.5, false));
    let coupe = rendre(&app, &s, &elevation(8.0, 8.0, 8.5, true));
    let fond = pixel(&coupe, 0, 0);
    // Une dalle fait un demi-bloc de haut : huit pixels. Celle de devant :
    // x de 2 à 3 → pixels 32 à 48 ; y de 2 à 2,5 → pixels 216 à 224.
    for y in 216..224 {
        for x in 32..48 {
            assert_ne!(pixel(&entier, x, y), fond, "témoin : la dalle de devant");
            assert_eq!(pixel(&coupe, x, y), fond, "la dalle de devant est ôtée");
        }
    }
    // Celle de derrière : x de 13 à 14 → pixels 208 à 224. Identique.
    for y in 216..224 {
        for x in 208..224 {
            assert_ne!(pixel(&coupe, x, y), fond);
            assert_eq!(pixel(&coupe, x, y), pixel(&entier, x, y), "en ({x}, {y})");
        }
    }
    // Celle que la coupe traverse (z de 8 à 9, coupée à 8,5) : x de 6 à 7 →
    // pixels 96 à 112 ; y de 6 à 6,5 → pixels 152 à 160.
    for y in 152..160 {
        for x in 96..112 {
            let (t, c) = (pixel(&entier, x, y), pixel(&coupe, x, y));
            assert!(
                t != fond && !est_poche(t),
                "témoin clair en ({x}, {y}) : {t:?}"
            );
            assert!(est_poche(c), "dalle tranchée en ({x}, {y}) : {c:?}");
        }
    }
}

/// **Le poché ne dépend pas de l'ÉPAISSEUR tranchée.** Il se dessine sur
/// la face du FOND de ce qu'on coupe, vue de dos : un mur d'une couche le
/// porte à sa propre profondeur, un mur de deux une couche plus loin. Des
/// hachures qui liraient la profondeur décaleraient leur motif d'un mur à
/// l'autre — un raccord visible à chaque changement d'épaisseur. Elles sont
/// dans le PLAN de coupe : deux murs d'épaisseurs différentes, tranchés par
/// la même coupe, donnent le même aplat au pixel près. En élévation comme
/// en plan, et le motif n'est pas uni (sinon l'égalité ne prouverait rien).
#[test]
fn le_poche_ne_depend_pas_de_l_epaisseur_tranchee() {
    let Some(app) = app() else { return };
    // Une épaisseur IMPAIRE d'écart : une hachure de pas 2 qui lirait la
    // profondeur se décalerait d'un demi-motif.
    let vues: [(&str, Camera, Pleine, Pleine); 2] = [
        (
            "élévation",
            elevation(8.0, 8.0, 8.5, true),
            |x, y, z| (4..=11).contains(&x) && (4..=11).contains(&y) && z == 8,
            |x, y, z| (4..=11).contains(&x) && (4..=11).contains(&y) && (7..=8).contains(&z),
        ),
        (
            "plan",
            plan(8.0, 8.0, Some(8.5)),
            |x, y, z| (4..=11).contains(&x) && y == 8 && (4..=11).contains(&z),
            |x, y, z| (4..=11).contains(&x) && (7..=8).contains(&y) && (4..=11).contains(&z),
        ),
    ];
    for (nom, cam, mince, epais) in vues {
        let bloc =
            |f: fn(i32, i32, i32) -> bool| move |x, y, z| if f(x, y, z) { CUBE } else { AIR };
        let a = rendre(&app, &scene(&app, bloc(mince)), &cam);
        let b = rendre(&app, &scene(&app, bloc(epais)), &cam);
        // Les deux murs couvrent x de 4 à 12 et l'autre axe de 4 à 12 :
        // pixels 64 à 192 dans les deux sens.
        let mut teintes = Vec::new();
        for y in 64..192 {
            for x in 64..192 {
                let (ca, cb) = (pixel(&a, x, y), pixel(&b, x, y));
                assert!(
                    est_poche(ca) && est_poche(cb),
                    "{nom} ({x}, {y}) : {ca:?} {cb:?}"
                );
                assert_eq!(
                    ca, cb,
                    "{nom} : le motif change avec l'épaisseur en ({x}, {y})"
                );
                teintes.push(ca);
            }
        }
        teintes.sort();
        teintes.dedup();
        assert!(teintes.len() >= 2, "{nom} : un aplat uni ne prouve rien");
    }
}

/// **Le poché est DANS le plan de coupe**, pour les cubes comme pour les
/// blocs-modèles : décaler la scène ET la coupe d'un bloc le long de la
/// normale ne change pas un pixel. Une hachure qui lirait la profondeur se
/// décalerait d'un demi-motif par bloc. Le témoin d'épaisseur ci-dessus ne
/// le voit que sur les cubes : la face de dos d'un bloc-modèle tranché est
/// toujours la sienne, à la même profondeur quelle que soit l'épaisseur.
#[test]
fn le_poche_ne_depend_pas_de_la_profondeur() {
    let Some(app) = app() else { return };
    // L'élévation : une couche en z = 8 coupée à 8,5, puis en z = 7 coupée
    // à 7,5. Le plan : une couche en y = 8 coupée au quart, puis en y = 7.
    let vues: [(&str, usize, CoupeA); 2] = [
        ("élévation", 2, |k| {
            elevation(8.0, 8.0, k as f32 + 0.5, true)
        }),
        ("plan", 1, |k| plan(8.0, 8.0, Some(k as f32 + 0.25))),
    ];
    for bloc in [CUBE, DALLE] {
        for (nom, axe, cam) in vues {
            let couche = |k: i32| {
                move |x: i32, y: i32, z: i32| {
                    let p = [x, y, z];
                    let dedans = (0..3).all(|a| {
                        if a == axe {
                            p[a] == k
                        } else {
                            (4..=11).contains(&p[a])
                        }
                    });
                    if dedans {
                        bloc
                    } else {
                        AIR
                    }
                }
            };
            let a = rendre(&app, &scene(&app, couche(8)), &cam(8));
            let b = rendre(&app, &scene(&app, couche(7)), &cam(7));
            let poche = (0..COTE * COTE)
                .filter(|&i| est_poche(pixel(&a, i % COTE, i / COTE)))
                .count();
            assert!(
                poche >= 8192,
                "{nom}, bloc {bloc} : témoin, {poche} pixels d'aplat"
            );
            let ecart = (0..COTE * COTE)
                .find(|&i| pixel(&a, i % COTE, i / COTE) != pixel(&b, i % COTE, i / COTE))
                .map(|i| (i % COTE, i / COTE));
            assert_eq!(
                ecart, None,
                "{nom}, bloc {bloc} : le motif suit la profondeur"
            );
        }
    }
}

/// **Pile sur la coupe, l'image et `Coupe::ote` gardent la face.** La règle
/// du shader est STRICTE — ôté si `n · p > d` — et `ote` est la même règle :
/// le dessus d'un bloc qui affleure la coupe se dessine, clair, et `ote` ne
/// l'ôte pas davantage. Si l'un des deux devenait large, la souris et
/// l'image divergeraient exactement sur ce dessus. La coque ne coupe jamais
/// sur une face — toujours au milieu d'une couche —, mais une règle se dit
/// à son bord.
#[test]
fn pile_sur_la_coupe_l_image_et_ote_gardent_la_face() {
    let Some(app) = app() else { return };
    let s = scene(&app, |x, y, z| match (x, y, z) {
        (4, 7, 8) => CUBE,
        _ => AIR,
    });
    let cam = plan(8.0, 8.0, Some(8.0));
    let p = rendre(&app, &s, &cam);
    let fond = pixel(&p, 0, 0);
    // Le dessus, en y = 8 : x de 4 à 5 → pixels 64 à 80 ; z de 8 à 9 →
    // pixels 128 à 144. Ôté, on verrait le dessous du bloc, de dos : un
    // aplat.
    for y in 128..144 {
        for x in 64..80 {
            let c = pixel(&p, x, y);
            assert!(
                c != fond && !est_poche(c),
                "le dessus affleurant se dessine en ({x}, {y}) : {c:?}"
            );
        }
    }
    let c = cam.coupe.unwrap();
    assert!(!c.ote([4.5, 8.0, 8.5]), "`ote` garde ce que l'image montre");
    assert!(c.ote([4.5, 8.01, 8.5]), "et ôte ce qui dépasse");
}
