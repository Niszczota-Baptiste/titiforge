//! **La vue en plan, vérifiée sans écran** : ce qu'elle cadre, ce qu'elle
//! coupe, ce que la souris y fait, et ce qu'un clic y vise.
//!
//! Le rendu au pixel est dans `tf-render/tests/plan.rs` ; ici, c'est la
//! JONCTION — l'état qui fabrique la caméra, et la visée qui doit tomber sur
//! ce que cette caméra montre.

use std::f32::consts::FRAC_PI_4;

use tf_app::etat::{Etat, VuePlan, CAP_NORD, COUPE_AU_DESSUS_DU_NIVEAU, DEMI_PLAN};
use tf_app::gestes::{self, Action, Touche};
use tf_render::controles::Vue;
use tf_render::{Camera, Coupe};
use tf_world::coords::BlockPos;

const EPS: f32 = 1e-3;

fn proche(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS * (1.0 + a.abs().max(b.abs()))
}

fn proches(a: [f32; 2], b: [f32; 2]) -> bool {
    proche(a[0], b[0]) && proche(a[1], b[1])
}

/// Le modèle de caméra du vol, celui de la fenêtre.
fn modele() -> Camera {
    Camera {
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Camera::default()
    }
}

/// Un état avec un NIVEAU à y = 64, et l'œil à y = 80 regardant l'est à 45°
/// vers le bas : son regard coupe le niveau seize blocs plus loin, en
/// x = 16,5.
fn etat_au_niveau() -> Etat {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.plan.actif = true;
    e.plan.y = 64;
    e.vue = Vue::nouvelle([0.5, 80.0, 0.5], 0.0, -FRAC_PI_4);
    e
}

/// Le point d'écran (en NDC) qui montre `(x, z)` dans ce plan — l'inverse de
/// `VuePlan::au_sol`, écrit à part pour le croiser.
fn ndc_de(p: &VuePlan, cible: [f32; 2], aspect: f32) -> [f32; 2] {
    let (h, d) = p.axes();
    let o = [cible[0] - p.centre[0], cible[1] - p.centre[1]];
    [
        (o[0] * d[0] + o[1] * d[1]) / (p.demi * aspect),
        (o[0] * h[0] + o[1] * h[1]) / p.demi,
    ]
}

/// **F5 entre dans le plan, et en ressort sans avoir touché au vol.** On y
/// entre centré sur ce qu'on regardait, au zoom qui montre ce que le vol
/// montrait à cette distance, le nord en haut.
#[test]
fn f5_entre_en_plan_et_en_ressort_sans_toucher_au_vol() {
    assert_eq!(
        gestes::action(Touche::Fonction(5), false),
        Some(Action::VueEnPlan),
        "F5 : la touche de vue du jeu"
    );
    assert_eq!(Touche::Fonction(5).nom(), "F5");
    let mut e = etat_au_niveau();
    let vol = e.vue;
    e.agir(Action::VueEnPlan);
    let p = e.en_plan.expect("F5 doit entrer en plan");
    // Le regard coupe le niveau en x = 16,5 : la case (16, 64, 0), centrée.
    assert!(proches(p.centre, [16.5, 0.5]), "centre {:?}", p.centre);
    // Seize blocs en x et en y : 16 √2 de distance, vue sous 25°.
    let attendu = 16.0 * 2f32.sqrt() * 25f32.to_radians().tan();
    assert!(proche(p.demi, attendu), "zoom {} contre {attendu}", p.demi);
    assert_eq!(p.cap, CAP_NORD, "le nord en haut");
    assert_eq!(e.vue, vol, "entrer en plan ne bouge pas le vol");
    // On fait des choses en plan : le vol n'en sait rien.
    e.molette(3.0, 2.0, Some([0.3, 0.2]), 1.5);
    e.glisser_vue(40.0, -25.0, 800.0);
    e.tourner_vue(0.4, 0.2);
    e.voler(1.0, 1.0, 1.0);
    assert_eq!(e.vue, vol, "le plan a son propre cadrage");
    e.agir(Action::VueEnPlan);
    assert!(e.en_plan.is_none(), "F5 encore : retour au vol");
    assert_eq!(e.vue, vol, "le vol reprend exactement où on l'avait laissé");
}

/// **Sans niveau, on entre sous l'œil, en vue de dessus sans coupe** — et le
/// message le dit, sinon on chercherait la coupe qui ne vient pas.
#[test]
fn sans_niveau_le_plan_se_centre_sous_l_oeil_et_ne_coupe_rien() {
    let mut e = etat_au_niveau();
    e.plan.actif = false;
    e.basculer_plan();
    let p = e.en_plan.unwrap();
    assert!(proches(p.centre, [0.5, 0.5]), "sous l'œil : {:?}", p.centre);
    let cam = e.camera(&modele());
    assert_eq!(cam.coupe, None);
    assert!(cam.oeil[1] > 319.0, "au-dessus de tout ce qui se construit");
    assert!(e.message.contains("sans coupe"), "{}", e.message);
}

/// **Sans niveau, un bloc sous la souris : le plan se centre sur LUI** —
/// comme l'élévation. Sous l'œil, le plan d'un bâtiment regardé de loin
/// était une image vide. Le zoom montre ce que le vol montrait à cette
/// distance.
#[test]
fn sans_niveau_le_plan_se_centre_sur_ce_que_la_souris_designe() {
    let mut e = etat_au_niveau();
    e.plan.actif = false;
    e.vise.case = Some(tf_world::coords::BlockPos::new(20, 64, -7));
    e.vise.sur_le_plan = false;
    e.basculer_plan();
    let p = e.en_plan.unwrap();
    assert!(
        proches(p.centre, [20.5, -6.5]),
        "sur le bloc visé : {:?}",
        p.centre
    );
    // Le zoom : ce que le vol montrait à la distance du bloc.
    let cam = e.vue.camera(&tf_render::Camera::default());
    let d = ((20.5 - cam.oeil[0]).powi(2)
        + (64.5 - cam.oeil[1]).powi(2)
        + (-6.5 - cam.oeil[2]).powi(2))
    .sqrt();
    let attendu =
        (d * (cam.fov * 0.5).tan()).clamp(tf_app::etat::DEMI_PLAN.0, tf_app::etat::DEMI_PLAN.1);
    assert!(
        (p.demi - attendu).abs() < 1e-3,
        "demi {} pour {attendu}",
        p.demi
    );
    assert!(
        (attendu - 32.0).abs() > 1.0,
        "témoin : pas le zoom sous l'œil"
    );
    // Le plan de référence n'est pas un bloc : le viser ne centre rien.
    let mut e = etat_au_niveau();
    e.plan.actif = false;
    e.vise.case = Some(tf_world::coords::BlockPos::new(20, 64, -7));
    e.vise.sur_le_plan = true;
    e.basculer_plan();
    assert!(proches(e.en_plan.unwrap().centre, [0.5, 0.5]), "sous l'œil");
}

/// **La caméra du plan** : orthogonale, regard vertical, le NORD en haut et
/// l'EST à droite — la carte, pas son miroir —, coupée un bloc et demi
/// au-dessus du niveau, l'œil À la coupe.
#[test]
fn la_camera_du_plan_regarde_d_en_haut_nord_en_haut_coupee_au_niveau() {
    let mut e = etat_au_niveau();
    e.basculer_plan();
    let p = e.en_plan.unwrap();
    let cam = e.camera(&modele());
    assert_eq!(cam.ortho, Some(p.demi));
    let (avant, droite, haut) = cam.base();
    let egal = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < EPS);
    assert!(egal(avant, [0.0, -1.0, 0.0]), "regard vertical : {avant:?}");
    assert!(
        egal(haut, [0.0, 0.0, -1.0]),
        "le nord (−Z) en haut : {haut:?}"
    );
    assert!(
        egal(droite, [1.0, 0.0, 0.0]),
        "l'est (+X) à droite : {droite:?}"
    );
    let coupe = 64.0 + COUPE_AU_DESSUS_DU_NIVEAU;
    assert_eq!(cam.coupe, Some(Coupe::horizontale(coupe)));
    assert_eq!(e.hauteur_de_coupe(), Some(coupe));
    assert_eq!(
        cam.oeil[1], coupe,
        "l'œil à la coupe : il ne vise que ce qu'on voit"
    );
    // Le plan proche est AU-DESSUS de tout ce qui se construit : un contour
    // de sélection plus haut que la coupe reste à l'écran.
    assert!(
        cam.oeil[1] - cam.proche > 319.0,
        "plan proche à y = {}",
        cam.oeil[1] - cam.proche
    );
    assert!(
        cam.oeil[1] - cam.loin < -64.0,
        "le plan voit jusqu'au fond du monde"
    );
}

/// **La coupe 3D ne vaut que cochée** — et ne change rien d'autre au vol.
#[test]
fn la_coupe_3d_ne_vaut_que_cochee() {
    let mut e = etat_au_niveau();
    let sans = e.camera(&modele());
    assert_eq!(sans.coupe, None, "décochée : rien n'est coupé");
    assert_eq!(sans.ortho, None);
    e.coupe_3d = true;
    let avec = e.camera(&modele());
    assert_eq!(
        avec.coupe,
        Some(Coupe::horizontale(64.0 + COUPE_AU_DESSUS_DU_NIVEAU))
    );
    assert_eq!(
        Camera {
            coupe: None,
            ..avec
        },
        sans,
        "seule la coupe change"
    );
    // Sans niveau, cochée ou non, rien ne dit où couper.
    e.plan.actif = false;
    assert_eq!(e.camera(&modele()).coupe, None);
}

/// **Zoomer garde le point sous le curseur** — à tous les caps, et borné
/// aux deux bouts.
#[test]
fn zoomer_garde_le_point_sous_le_curseur() {
    for cap in [CAP_NORD, 0.0, 0.7, 2.9] {
        let mut p = VuePlan {
            centre: [10.0, -20.0],
            demi: 16.0,
            cap,
        };
        let (ndc, aspect) = ([0.5, -0.25], 1.6);
        let avant = p.au_sol(ndc, aspect);
        p.zoomer(2.0, ndc, aspect);
        assert!(
            proche(p.demi, 16.0 * 0.85f32.powi(2)),
            "deux crans : {}",
            p.demi
        );
        assert!(
            proches(p.au_sol(ndc, aspect), avant),
            "cap {cap} : le point a bougé"
        );
        p.zoomer(-5.0, ndc, aspect);
        assert!(
            proches(p.au_sol(ndc, aspect), avant),
            "cap {cap}, en reculant"
        );
    }
    let mut p = VuePlan {
        centre: [0.0; 2],
        demi: 16.0,
        cap: CAP_NORD,
    };
    p.zoomer(100.0, [0.0; 2], 1.0);
    assert_eq!(p.demi, DEMI_PLAN.0);
    p.zoomer(-100.0, [0.0; 2], 1.0);
    assert_eq!(p.demi, DEMI_PLAN.1);
}

/// **Glisser : le sol suit la main au pixel près**, à tous les zooms et à
/// tous les caps. Le point qui était sous la souris est sous la souris
/// déplacée.
#[test]
fn glisser_suit_la_main_au_pixel_pres() {
    let (larg, haut) = (1280.0f32, 800.0f32);
    let aspect = larg / haut;
    for (cap, demi) in [(CAP_NORD, 16.0), (0.4, 100.0), (-2.2, 5.0)] {
        let mut p = VuePlan {
            centre: [3.0, 7.0],
            demi,
            cap,
        };
        let ndc = [-0.3, 0.45];
        let avant = p.au_sol(ndc, aspect);
        let (dx, dy) = (64.0, -40.0);
        p.glisser(dx, dy, haut);
        // La souris a bougé de (dx, dy) pixels ; y d'écran vers le BAS.
        let ndc2 = [ndc[0] + 2.0 * dx / larg, ndc[1] - 2.0 * dy / haut];
        assert!(
            proches(p.au_sol(ndc2, aspect), avant),
            "cap {cap}, zoom {demi} : le sol a glissé sous la main"
        );
    }
}

/// **Les axes du plan sont ceux de l'IMAGE.** `VuePlan::axes` et
/// `Camera::base` décident chacun de leur côté ; le point du sol que l'un
/// annonce sous un pixel doit être celui où le rayon de l'autre touche le
/// niveau. S'ils divergeaient d'un signe, le zoom vers le curseur zoomerait
/// vers son miroir.
#[test]
fn les_axes_du_plan_sont_ceux_de_l_image() {
    let mut e = etat_au_niveau();
    e.basculer_plan();
    for cap in [CAP_NORD, 0.0, 1.1, -2.5] {
        e.en_plan.as_mut().unwrap().cap = cap;
        let p = e.en_plan.unwrap();
        let cam = e.camera(&modele());
        let aspect = 1.6;
        for ndc in [[0.0, 0.0], [0.9, -0.4], [-0.6, 0.8], [1.0, 1.0]] {
            let (o, d) = cam.rayon(ndc, aspect);
            let t = (64.0 - o[1]) / d[1];
            let touche = [o[0] + d[0] * t, o[2] + d[2] * t];
            assert!(
                proches(touche, p.au_sol(ndc, aspect)),
                "cap {cap}, ndc {ndc:?} : rayon {touche:?} contre {:?}",
                p.au_sol(ndc, aspect)
            );
        }
    }
}

/// **Un clic en plan vise le bloc sous le curseur — et jamais ce que la
/// coupe a ôté.** Un « toit » au-dessus d'un bloc : en plan, la coupe le
/// retire de l'image, donc de la visée. TÉMOIN : le même clic en vol, de
/// haut, touche le toit ; coupé en 3D, plus.
#[test]
fn un_clic_en_plan_vise_sous_la_coupe() {
    let sol = [20, 64, 5];
    let toit = [20, 70, 5];
    let solide = |q: [i32; 3]| q == sol || q == toit;
    let mut e = etat_au_niveau();
    e.basculer_plan();
    let p = e.en_plan.unwrap();
    let aspect = 1.5;
    let cam = e.camera(&modele());
    let ndc = ndc_de(&p, [20.5, 5.5], aspect);
    e.relever_vise(&cam, aspect, Some(ndc), 64.0, &solide);
    assert_eq!(
        e.vise.case,
        Some(BlockPos::new(20, 64, 5)),
        "le bloc sous la coupe, pas le toit"
    );
    assert_eq!(
        e.vise.pose,
        Some(BlockPos::new(20, 65, 5)),
        "on pose dessus"
    );
    // À côté du bloc : le niveau, pas une case voisine prise par erreur.
    let ndc = ndc_de(&p, [23.5, 5.5], aspect);
    e.relever_vise(&cam, aspect, Some(ndc), 64.0, &solide);
    assert_eq!(e.vise.case, Some(BlockPos::new(23, 63, 5)), "le niveau");

    // TÉMOIN : en vol, de haut, le même endroit montre le toit.
    e.basculer_plan();
    // La pente se borne juste avant la verticale : on regarde à pic.
    e.vue = Vue::nouvelle([20.5, 100.0, 5.5], 0.0, -std::f32::consts::FRAC_PI_2);
    let vol = e.camera(&modele());
    e.relever_vise(&vol, aspect, Some([0.0, 0.0]), 64.0, &solide);
    assert_eq!(
        e.vise.case,
        Some(BlockPos::new(20, 70, 5)),
        "témoin : le toit"
    );
    // Et la coupe 3D le retire de la visée comme de l'image.
    e.coupe_3d = true;
    let coupee = e.camera(&modele());
    e.relever_vise(&coupee, aspect, Some([0.0, 0.0]), 64.0, &solide);
    assert_eq!(
        e.vise.case,
        Some(BlockPos::new(20, 64, 5)),
        "coupé en 3D aussi"
    );
}

/// **Les touches du vol glissent le plan dans le sens de l'ÉCRAN**, à une
/// vitesse qui suit le zoom ; monter n'y veut rien dire.
#[test]
fn voler_en_plan_glisse_dans_le_sens_de_l_ecran() {
    let mut e = etat_au_niveau();
    e.basculer_plan();
    let p = e.en_plan.as_mut().unwrap();
    p.centre = [0.0, 0.0];
    p.demi = 32.0;
    e.voler(1.0, 0.0, 5.0);
    assert!(
        proches(e.en_plan.unwrap().centre, [0.0, -1.0]),
        "avant : vers le nord"
    );
    e.voler(0.0, 1.0, 0.0);
    assert!(
        proches(e.en_plan.unwrap().centre, [1.0, -1.0]),
        "droite : vers l'est"
    );
    e.en_plan.as_mut().unwrap().demi = 64.0;
    e.voler(-1.0, 0.0, 0.0);
    assert!(
        proches(e.en_plan.unwrap().centre, [1.0, 1.0]),
        "deux fois plus loin, deux fois plus vite"
    );
}

/// **Pivoter en plan ne tourne que le cap** ; en vol, la molette avance
/// toujours.
#[test]
fn pivoter_en_plan_ne_tourne_que_le_cap_et_la_molette_du_vol_avance() {
    let mut e = etat_au_niveau();
    let vol = e.vue;
    e.molette(1.0, 2.0, None, 1.0);
    assert!(e.en_plan.is_none(), "la molette n'entre pas en plan");
    let d = tf_render::controles::direction(vol.cap, vol.pente);
    for (k, dk) in d.iter().enumerate() {
        assert!((e.vue.position[k] - (vol.position[k] + 2.0 * dk)).abs() < EPS);
    }
    e.basculer_plan();
    let avant = e.en_plan.unwrap();
    e.tourner_vue(0.3, 0.9);
    let apres = e.en_plan.unwrap();
    assert!(proche(apres.cap, avant.cap + 0.3));
    assert_eq!((apres.centre, apres.demi), (avant.centre, avant.demi));
}

/// **Un autre monde fait sortir du plan** : son centre désignait des
/// coordonnées de l'ancien.
#[test]
fn changer_de_monde_ressort_du_plan() {
    let mut e = etat_au_niveau();
    e.basculer_plan();
    e.recadrer([0.0; 3], [16.0; 3], 1.0);
    assert!(e.en_plan.is_none());
}

/// **Sans coupe, l'œil est au-dessus du monde, et la visée porte jusqu'en
/// bas** : la portée du vol (64 blocs ici) ne suffirait pas à descendre de
/// y = 322 jusqu'au bloc posé en 64.
#[test]
fn sans_coupe_la_visee_descend_jusqu_au_sol() {
    let bloc = [20, 64, 5];
    let solide = |q: [i32; 3]| q == bloc;
    let mut e = etat_au_niveau();
    e.plan.actif = false;
    e.basculer_plan();
    let p = e.en_plan.unwrap();
    let cam = e.camera(&modele());
    let ndc = ndc_de(&p, [20.5, 5.5], 1.0);
    e.relever_vise(&cam, 1.0, Some(ndc), 64.0, &solide);
    assert_eq!(e.vise.case, Some(BlockPos::new(20, 64, 5)));
}

/// **La molette zoome vers le curseur en plan** — rouler vers l'avant
/// rapproche, comme en vol.
#[test]
fn la_molette_en_plan_zoome_vers_le_curseur() {
    let mut e = etat_au_niveau();
    e.basculer_plan();
    let avant = e.en_plan.unwrap();
    let (ndc, aspect) = ([0.4, -0.7], 1.25);
    e.molette(2.0, 2.0, Some(ndc), aspect);
    let apres = e.en_plan.unwrap();
    assert!(apres.demi < avant.demi, "vers l'avant : on se rapproche");
    assert!(proches(
        apres.au_sol(ndc, aspect),
        avant.au_sol(ndc, aspect)
    ));
}

/// **Le panoramique passe par le bon chemin** : au pixel près en plan, et
/// en vol l'œil part à GAUCHE quand la main va à droite — le monde suit la
/// main dans les deux vues.
#[test]
fn le_panoramique_suit_la_main_dans_les_deux_vues() {
    let mut e = etat_au_niveau();
    let vol = e.vue;
    e.glisser_vue(30.0, 0.0, 800.0);
    let droite = [-vol.cap.sin(), 0.0, vol.cap.cos()];
    let bouge: f32 = (0..3)
        .map(|k| (e.vue.position[k] - vol.position[k]) * droite[k])
        .sum();
    assert!(bouge < 0.0, "l'œil part à gauche : {bouge}");
    e.basculer_plan();
    let mut attendu = e.en_plan.unwrap();
    attendu.glisser(30.0, -12.0, 800.0);
    e.glisser_vue(30.0, -12.0, 800.0);
    assert_eq!(e.en_plan.unwrap(), attendu);
}

/// **Attraper une face en plan, hors du centre** : le rayon part du pixel,
/// pas de l'œil. Parti de l'œil, il passerait au centre de l'image — loin
/// de la sélection qu'on clique.
#[test]
fn attraper_en_plan_part_du_pixel() {
    let mut e = etat_au_niveau();
    e.selection.poser_coin1(BlockPos::new(40, 60, 30));
    e.selection.poser_coin2(BlockPos::new(44, 62, 34));
    e.basculer_plan();
    let p = e.en_plan.unwrap();
    let cam = e.camera(&modele());
    assert!(
        e.selection.face_visee(cam.oeil, [0.0, -1.0, 0.0]).is_none(),
        "prémisse : la sélection n'est pas sous le centre"
    );
    let ndc = ndc_de(&p, [42.5, 32.5], 1.0);
    assert!(
        e.attraper(&cam, 1.0, ndc),
        "le dessus de la sélection, sous le pixel"
    );
    assert_eq!(
        e.tirage.unwrap().face,
        tf_world::selection::Direction::PlusY
    );
}

/// **Le zoom d'entrée est borné** : l'œil à deux blocs du niveau donnerait
/// une image d'un bloc de haut, illisible et impossible à quitter au zoom.
#[test]
fn le_zoom_d_entree_est_borne() {
    let mut e = etat_au_niveau();
    e.vue = Vue::nouvelle([0.5, 66.0, 0.5], 0.0, -1.5);
    e.basculer_plan();
    assert_eq!(e.en_plan.unwrap().demi, DEMI_PLAN.0);
}
