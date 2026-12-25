//! **L'élévation, vérifiée sans écran** : ce qu'elle cadre, où elle coupe,
//! ce que la souris et le clavier y font, et ce qu'un clic ou un lasso y
//! prennent.
//!
//! Le rendu au pixel de la coupe VERTICALE est dans `tf-render/tests/plan.rs` ;
//! ici, c'est la JONCTION — l'état qui fabrique la caméra, et tout ce qui
//! s'en sert. Les sens se croisent à `Camera::base`, jamais à une constante.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use tf_app::etat::{cap_de, cardinal_de, Etat, VueElevation, CAP_NORD, DEMI_PLAN, PLAN_Y};
use tf_app::gestes::{Action, Combinaison, Niveaux, Touche};
use tf_render::controles::Vue;
use tf_render::Camera;
use tf_world::coords::{BBox, BlockPos};
use tf_world::selection::Direction;

const EPS: f32 = 1e-3;

fn proche(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS * (1.0 + a.abs().max(b.abs()))
}

fn proches(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|k| proche(a[k], b[k]))
}

fn moins(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn fois(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn vecteur(d: Direction) -> [f32; 3] {
    d.pas().map(|p| p as f32)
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

/// Les quatre regards d'une élévation.
const CARDINAUX: [Direction; 4] = [
    Direction::MoinsZ,
    Direction::PlusX,
    Direction::PlusZ,
    Direction::MoinsX,
];

/// Un état en élévation, regard `regard`, centrée sur `centre`.
fn en_elevation(centre: [f32; 3], demi: f32, regard: Direction) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.en_elevation = VueElevation::nouvelle(centre, demi, regard);
    assert!(e.en_elevation.is_some());
    e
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

/// **La caméra d'une élévation** : orthogonale, le regard horizontal vers
/// son point cardinal, le HAUT du monde en haut de l'image, et à droite le
/// regard tourné d'un quart vers la droite — face au nord, l'est. L'œil est
/// À la coupe, au milieu d'une couche de blocs, le plan proche derrière
/// lui ; la coupe ôte ce qui est derrière l'œil et garde ce qu'il regarde.
#[test]
fn la_camera_d_une_elevation() {
    for (regard, droite) in [
        (Direction::MoinsZ, Direction::PlusX),
        (Direction::PlusX, Direction::PlusZ),
        (Direction::PlusZ, Direction::MoinsX),
        (Direction::MoinsX, Direction::MoinsZ),
    ] {
        let centre = [10.3, 70.6, -4.2];
        let e = en_elevation(centre, 24.0, regard);
        let v = e.en_elevation.unwrap();
        let cam = e.camera(&modele());
        assert_eq!(cam.ortho, Some(24.0));
        let (a, d, h) = cam.base();
        assert!(proches(a, vecteur(regard)), "{regard:?} : regard {a:?}");
        assert!(proches(h, [0.0, 1.0, 0.0]), "{regard:?} : haut {h:?}");
        assert!(proches(d, vecteur(droite)), "{regard:?} : droite {d:?}");
        // Le regard horizontal que l'état annonce est celui de l'image.
        assert_eq!(cardinal_de(e.regard_horizontal()), regard);
        // Les axes que l'état annonce sont ceux de l'image.
        let (vh, vd) = v.axes();
        assert!(proches(vh, h) && proches(vd, d), "{regard:?}");
        // L'œil à la coupe, au milieu de la couche — rien d'autre ne bouge.
        let k = regard.axe();
        assert_eq!(v.profondeur(), centre[k].floor() + 0.5);
        for (j, &c) in centre.iter().enumerate() {
            let attendu = if j == k { v.profondeur() } else { c };
            assert_eq!(cam.oeil[j], attendu, "{regard:?}, axe {j}");
        }
        assert!(cam.proche < 0.0 && cam.loin > 0.0);
        let c = cam.coupe.expect("une élévation est coupée");
        let devant = [
            cam.oeil[0] + a[0] * 0.25,
            cam.oeil[1],
            cam.oeil[2] + a[2] * 0.25,
        ];
        let derriere = [
            cam.oeil[0] - a[0] * 0.25,
            cam.oeil[1],
            cam.oeil[2] - a[2] * 0.25,
        ];
        assert!(!c.ote(devant) && c.ote(derriere), "{regard:?}");
        assert_eq!(c.hauteur(), None, "une coupe verticale n'a pas de hauteur");
        // La façade vue est celle qui regarde vers nous.
        assert_eq!(v.facade(), regard.opposee());
    }
    // Ni le haut ni le bas : ce ne serait plus une élévation.
    for d in [Direction::PlusY, Direction::MoinsY] {
        assert!(VueElevation::nouvelle([0.0; 3], 16.0, d).is_none());
    }
    // Le zoom se borne.
    let v = VueElevation::nouvelle([0.0; 3], 1.0e6, Direction::PlusX).unwrap();
    assert_eq!(v.demi, DEMI_PLAN.1);
}

/// **Les axes de l'élévation sont ceux de l'IMAGE** : le point que
/// `au_mur` annonce sous un pixel est l'origine du rayon que
/// `Camera::rayon` tire de ce pixel — à la profondeur de la coupe —, le
/// rayon file droit devant, et `projeter` ramène le point sur son pixel.
/// S'ils divergeaient d'un signe, le zoom vers le curseur zoomerait vers son
/// miroir.
#[test]
fn les_axes_de_l_elevation_sont_ceux_de_l_image() {
    for regard in CARDINAUX {
        let e = en_elevation([3.0, 65.0, -7.0], 20.0, regard);
        let v = e.en_elevation.unwrap();
        let cam = e.camera(&modele());
        let k = regard.axe();
        let aspect = 1.6;
        for ndc in [[0.0, 0.0], [0.9, -0.4], [-0.6, 0.8], [1.0, 1.0]] {
            let (o, d) = cam.rayon(ndc, aspect);
            let mut m = v.au_mur(ndc, aspect);
            m[k] = v.profondeur();
            assert!(proches(o, m), "{regard:?}, {ndc:?} : {o:?} contre {m:?}");
            assert!(proches(d, vecteur(regard)), "{regard:?} : {d:?}");
            let p = cam.projeter(m, aspect).unwrap();
            assert!(
                proche(p[0], ndc[0]) && proche(p[1], ndc[1]),
                "{regard:?} : {p:?} contre {ndc:?}"
            );
        }
    }
}

/// **Zoomer garde le point sous le curseur**, à tous les regards, borné aux
/// deux bouts — et ne déplace pas la coupe.
#[test]
fn zoomer_garde_le_point_sous_le_curseur() {
    for regard in CARDINAUX {
        let mut v = VueElevation::nouvelle([10.0, 70.0, -20.0], 16.0, regard).unwrap();
        let coupe = v.profondeur();
        let (ndc, aspect) = ([0.5, -0.25], 1.6);
        let avant = v.au_mur(ndc, aspect);
        v.zoomer(2.0, ndc, aspect);
        assert!(proche(v.demi, 16.0 * 0.85f32.powi(2)), "{}", v.demi);
        assert!(proches(v.au_mur(ndc, aspect), avant), "{regard:?}");
        v.zoomer(-5.0, ndc, aspect);
        assert!(
            proches(v.au_mur(ndc, aspect), avant),
            "{regard:?}, en reculant"
        );
        assert_eq!(v.profondeur(), coupe, "un zoom ne pousse pas la coupe");
        v.zoomer(100.0, [0.0; 2], 1.0);
        assert_eq!(v.demi, DEMI_PLAN.0);
        v.zoomer(-100.0, [0.0; 2], 1.0);
        assert_eq!(v.demi, DEMI_PLAN.1);
    }
    // Par l'état, la molette roulée : le sens du PLAN — vers l'avant, on
    // s'approche, du même facteur. Croisé au plan, pas à une constante.
    let mut e = en_elevation([10.0, 70.0, -20.0], 16.0, Direction::MoinsZ);
    e.molette(1.0, 2.0, Some([0.2, 0.1]), 1.5);
    let mut p = etat_au_niveau();
    p.agir(Action::VueEnPlan);
    let avant = p.en_plan.unwrap().demi;
    p.molette(1.0, 2.0, Some([0.2, 0.1]), 1.5);
    let rapport = p.en_plan.unwrap().demi / avant;
    assert!(rapport < 1.0, "témoin : le plan s'approche");
    assert!(proche(e.en_elevation.unwrap().demi / 16.0, rapport));
}

/// **Glisser : la façade suit la main au pixel près**, à tous les zooms et
/// à tous les regards — et par l'état, sur la caméra qu'on dessine.
#[test]
fn glisser_suit_la_main_au_pixel_pres() {
    let (larg, haut) = (1280.0f32, 800.0f32);
    let aspect = larg / haut;
    for regard in CARDINAUX {
        for demi in [5.0, 16.0, 100.0] {
            let mut v = VueElevation::nouvelle([3.0, 70.0, 7.0], demi, regard).unwrap();
            let ndc = [-0.3, 0.45];
            let avant = v.au_mur(ndc, aspect);
            let (dx, dy) = (64.0, -40.0);
            v.glisser(dx, dy, haut);
            // La souris a bougé de (dx, dy) pixels ; y d'écran vers le BAS.
            let ndc2 = [ndc[0] + 2.0 * dx / larg, ndc[1] - 2.0 * dy / haut];
            assert!(
                proches(v.au_mur(ndc2, aspect), avant),
                "{regard:?}, zoom {demi} : la façade a glissé sous la main"
            );
        }
    }
    // Par l'état — molette enfoncée + Maj, le geste de la coque : le point
    // sous la souris est sous elle après le geste, lu sur la CAMÉRA.
    for regard in CARDINAUX {
        let mut e = en_elevation([3.0, 70.0, 7.0], 16.0, regard);
        let ndc = [-0.3, 0.45];
        let point = e.en_elevation.unwrap().au_mur(ndc, aspect);
        e.glisser_vue(64.0, -40.0, haut);
        let p = e.camera(&modele()).projeter(point, aspect).unwrap();
        let attendu = [ndc[0] + 2.0 * 64.0 / larg, ndc[1] + 2.0 * 40.0 / haut];
        assert!(
            proche(p[0], attendu[0]) && proche(p[1], attendu[1]),
            "{regard:?} : {p:?} contre {attendu:?}"
        );
    }
}

/// **Au clavier** : les touches de côté glissent la façade dans le sens de
/// l'ÉCRAN, monter et descendre la montent et la descendent, avancer pousse
/// la COUPE dans ce qu'on regarde — quatre fois moins vite, pour s'arrêter
/// sur la couche qu'on cherche. Le vol, lui, ne bouge pas.
#[test]
fn voler_glisse_la_facade_et_pousse_la_coupe() {
    for regard in CARDINAUX {
        // Un demi de 32 : un pas de clavier vaut un bloc.
        let mut e = en_elevation([0.25, 64.0, 0.25], 32.0, regard);
        let vol = e.vue;
        let (a, d, h) = e.camera(&modele()).base();
        let centre = |e: &Etat| e.en_elevation.unwrap().centre;
        let c0 = centre(&e);
        e.voler(0.0, 1.0, 0.0);
        let c1 = centre(&e);
        assert!(proches(moins(c1, c0), d), "{regard:?} : à droite");
        e.voler(0.0, 0.0, 1.0);
        let c2 = centre(&e);
        assert!(proches(moins(c2, c1), h), "{regard:?} : en haut");
        e.voler(1.0, 0.0, 0.0);
        let c3 = centre(&e);
        assert!(
            proches(moins(c3, c2), fois(a, 0.25)),
            "{regard:?} : la coupe"
        );
        assert_eq!(e.vue, vol, "le vol reste où on l'a laissé");
    }
}

/// **Pousser la coupe** (Ctrl + molette) : d'une couche par cran, dans ce
/// qu'on regarde — et l'image ne glisse pas d'un pixel. Un `NaN` ne bouge
/// rien ; sans élévation, rien non plus.
#[test]
fn pousser_la_coupe_d_une_couche_par_cran() {
    for regard in CARDINAUX {
        let mut e = en_elevation([0.5, 64.5, 0.5], 16.0, regard);
        let cam0 = e.camera(&modele());
        e.pousser_coupe(3.0);
        let cam1 = e.camera(&modele());
        let ecart = moins(cam1.oeil, cam0.oeil);
        assert!(
            proches(ecart, fois(vecteur(regard), 3.0)),
            "{regard:?} : {ecart:?}"
        );
        let p = [20.0, 70.0, -30.0];
        assert_eq!(
            cam0.projeter(p, 1.5),
            cam1.projeter(p, 1.5),
            "{regard:?} : l'image a glissé"
        );
        e.pousser_coupe(f32::NAN);
        assert_eq!(e.camera(&modele()), cam1);
        e.pousser_coupe(-3.0);
        assert_eq!(e.camera(&modele()).oeil, cam0.oeil);
    }
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    let avant = e.camera(&modele());
    e.pousser_coupe(5.0);
    assert_eq!(e.camera(&modele()), avant, "sans élévation, rien");
}

/// **La molette enfoncée tourne par QUARTS de tour**, dans le sens du vol —
/// glisser à droite tourne le regard à droite : du nord vers l'est. Sous le
/// seuil, rien ; le reste attend le prochain geste ; quatre quarts d'un coup
/// ne changent rien, cinq en font un ; un `NaN` est ignoré sans fausser la
/// suite ; un quart à
/// moitié fait ne survit pas à la sortie. Et la coupe passe toujours par la
/// couche du centre de l'image.
#[test]
fn la_molette_enfoncee_tourne_par_quarts() {
    let mut e = en_elevation([3.5, 64.0, -7.25], 16.0, Direction::MoinsZ);
    let regard = |e: &Etat| e.en_elevation.unwrap().regard();
    e.tourner_vue(0.25, 0.0);
    assert_eq!(regard(&e), Direction::MoinsZ, "sous le seuil");
    e.tourner_vue(0.25, 0.3);
    assert_eq!(regard(&e), Direction::PlusX, "à droite : du nord à l'est");
    // Le même sens que le vol : un cap qui croît tourne à droite.
    let mut vol = Vue::nouvelle([0.0; 3], cap_de(Direction::MoinsZ), 0.0);
    vol.tourner(FRAC_PI_2, 0.0);
    let (s, c) = vol.cap.sin_cos();
    assert_eq!(cardinal_de([c, s]), Direction::PlusX, "témoin : le vol");

    // Le reste : 0,375 puis 0,125 font un quart.
    e.tourner_vue(0.375, 0.0);
    assert_eq!(regard(&e), Direction::PlusX);
    e.tourner_vue(0.125, 0.0);
    assert_eq!(regard(&e), Direction::PlusZ, "le reste a attendu");
    // Quatre quarts d'un coup : rien à voir de plus. Cinq : un seul — et
    // cinq à gauche le défont.
    e.tourner_vue(2.0, 0.0);
    assert_eq!(regard(&e), Direction::PlusZ);
    e.tourner_vue(2.5, 0.0);
    assert_eq!(regard(&e), Direction::MoinsX, "cinq quarts : un");
    e.tourner_vue(-2.5, 0.0);
    assert_eq!(regard(&e), Direction::PlusZ);
    // À gauche.
    e.tourner_vue(-0.5, 0.0);
    assert_eq!(regard(&e), Direction::PlusX);
    // Un NaN, un infini : ignorés, et la suite compte juste.
    e.tourner_vue(f32::NAN, 0.0);
    e.tourner_vue(f32::INFINITY, 0.0);
    assert_eq!(regard(&e), Direction::PlusX);
    e.tourner_vue(0.5, 0.0);
    assert_eq!(regard(&e), Direction::PlusZ, "un NaN n'a rien faussé");
    // Le centre de l'image n'a pas bougé : la coupe passe par sa couche.
    let v = e.en_elevation.unwrap();
    assert_eq!(v.centre, [3.5, 64.0, -7.25]);
    assert_eq!(v.profondeur(), -7.5);
    // Et le message dit la nouvelle façade.
    assert!(e.message.starts_with("élévation nord"), "{}", e.message);
    // Un quart à moitié fait ne survit pas à la sortie : rentré, le premier
    // petit glissement ne tourne rien.
    e.tourner_vue(0.3, 0.0);
    e.agir(Action::VueEnElevation);
    e.agir(Action::VueEnElevation);
    let r = regard(&e);
    e.tourner_vue(0.3, 0.0);
    assert_eq!(regard(&e), r, "le reste d'avant est oublié");
}

/// **F6 depuis le vol** : face au point cardinal le plus proche du regard,
/// la coupe À L'ŒIL, centrée sur là où le regard touche le niveau, le
/// niveau au quart bas de l'image. F6 encore : le vol, intact, quoi qu'on
/// ait fait entre-temps.
#[test]
fn f6_entre_depuis_le_vol_et_en_ressort_intact() {
    use tf_app::etat::Reaction;
    let mut e = etat_au_niveau();
    let vol = e.vue;
    assert_eq!(e.touche(Touche::Fonction(6), false, false), Reaction::Prise);
    let v = e.en_elevation.expect("F6 entre dans l'élévation");
    assert_eq!(v.regard(), Direction::PlusX, "le regard vers l'est");
    assert_eq!(v.profondeur(), 0.5, "la coupe à l'œil");
    let cam = e.camera(&modele());
    // Le regard touchait le niveau en (16,5 ; 64 ; 0,5) : sa colonne au
    // centre de l'image, le niveau au quart bas.
    let niveau = cam.projeter([16.5, 64.0, 0.5], 1.0).unwrap();
    assert!(proche(niveau[0], 0.0), "{niveau:?}");
    assert!(proche(niveau[1], -0.5), "{niveau:?}");
    assert_eq!(
        e.message,
        "élévation ouest — la façade ouest, vue depuis l'ouest ; coupe en x = 0.5 (Z/W et S la \
         poussent, F6 : retour au vol)"
    );

    // Tout ce que la souris et le clavier font en élévation…
    e.molette(2.0, 2.0, Some([0.3, 0.1]), 1.5);
    e.tourner_vue(0.6, 0.2);
    e.glisser_vue(30.0, -12.0, 800.0);
    e.voler(1.0, -1.0, 0.5);
    e.pousser_coupe(4.0);
    // … et le vol est là où on l'a laissé.
    e.agir(Action::VueEnElevation);
    assert!(e.en_elevation.is_none());
    assert_eq!(e.vue, vol);
    assert_eq!(e.message, "vue 3D");

    // Sans niveau : à trente-deux blocs devant soi, sans rien remonter.
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 80.0, 0.5], CAP_NORD + 0.3, -FRAC_PI_4);
    e.agir(Action::VueEnElevation);
    let v = e.en_elevation.unwrap();
    assert_eq!(v.regard(), Direction::MoinsZ, "le cardinal le plus proche");
    assert_eq!(v.profondeur(), 0.5);
    let (o, d) = e.vue.camera(&Camera::default()).rayon([0.0, 0.0], 1.0);
    assert!(proche(v.centre[1], o[1] + d[1] * 32.0), "{:?}", v.centre);

    // De TOUT PRÈS — le regard touche le niveau en (2,5 ; 64 ; 0,5), à moins
    // de trois blocs : le zoom se borne, et c'est le zoom BORNÉ qui pose le
    // niveau au quart bas. Un décalage pris sur le zoom demandé le laisserait
    // presque au milieu de l'image.
    let mut e = etat_au_niveau();
    e.vue = Vue::nouvelle([0.5, 66.0, 0.5], 0.0, -FRAC_PI_4);
    e.agir(Action::VueEnElevation);
    assert_eq!(e.en_elevation.unwrap().demi, DEMI_PLAN.0, "le zoom borné");
    let niveau = e.camera(&modele()).projeter([2.5, 64.0, 0.5], 1.0).unwrap();
    assert!(
        proche(niveau[0], 0.0) && proche(niveau[1], -0.5),
        "{niveau:?}"
    );
}

/// **F6 se cadre sur ce que la souris DÉSIGNE** — la coque vise sous la
/// souris, pas au centre de l'écran. Un MUR touché vient au centre de
/// l'image, au zoom de sa distance ; un SOL touché par le dessus se pose au
/// quart bas, comme un niveau. Et la souris sur le PLAN de référence ne
/// désigne aucun bloc : c'est le niveau sous le regard qui cadre, comme
/// sans souris.
#[test]
fn f6_se_cadre_sur_ce_que_la_souris_designe() {
    let aspect = 1.5;
    // Un mur nord-sud en x = 20, de y 60 à 79 et de z −10 à 9 ; l'œil à
    // vingt blocs, à hauteur, le regard vers l'est.
    let mur = |q: [i32; 3]| q[0] == 20 && (60..80).contains(&q[1]) && (-10..10).contains(&q[2]);
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 70.5, 0.5], 0.0, 0.0);
    let vol = e.camera(&modele());
    e.relever_vise(&vol, aspect, Some([0.0, 0.0]), 256.0, &mur);
    assert_eq!(
        e.vise.case,
        Some(BlockPos::new(20, 70, 0)),
        "témoin : le mur visé"
    );
    e.agir(Action::VueEnElevation);
    let v = e.en_elevation.unwrap();
    assert_eq!(v.regard(), Direction::PlusX);
    assert_eq!(v.profondeur(), 0.5, "la coupe toujours à l'œil");
    let attendu = 20.0 * (Camera::default().fov * 0.5).tan();
    assert!(
        proche(v.demi, attendu),
        "le zoom de la distance : {}",
        v.demi
    );
    let p = e
        .camera(&modele())
        .projeter([20.5, 70.5, 0.5], aspect)
        .unwrap();
    assert!(
        proche(p[0], 0.0) && proche(p[1], 0.0),
        "le mur au centre : {p:?}"
    );

    // Un sol en y = 63, touché par le dessus à seize blocs : au quart bas.
    let sol = |q: [i32; 3]| q[1] == 63;
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 80.0, 0.5], 0.0, -FRAC_PI_4);
    let vol = e.camera(&modele());
    e.relever_vise(&vol, aspect, Some([0.0, 0.0]), 256.0, &sol);
    assert_eq!(
        e.vise.case,
        Some(BlockPos::new(16, 63, 0)),
        "témoin : le sol visé"
    );
    e.agir(Action::VueEnElevation);
    let p = e
        .camera(&modele())
        .projeter([16.5, 64.0, 0.5], aspect)
        .unwrap();
    assert!(
        proche(p[0], 0.0) && proche(p[1], -0.5),
        "le sol au quart bas : {p:?}"
    );

    // La souris sur le plan de référence, à côté du centre : pas un bloc.
    // Le niveau sous le REGARD cadre — (16,5 ; 64 ; 0,5), au quart bas —, pas
    // la case du plan sous la souris.
    let mut e = etat_au_niveau();
    let vol = e.camera(&modele());
    e.relever_vise(&vol, aspect, Some([0.5, 0.3]), 256.0, &|_: [i32; 3]| false);
    assert!(
        e.vise.sur_le_plan && e.vise.case.is_some(),
        "témoin : sur le plan"
    );
    e.agir(Action::VueEnElevation);
    let p = e
        .camera(&modele())
        .projeter([16.5, 64.0, 0.5], aspect)
        .unwrap();
    assert!(
        proche(p[0], 0.0) && proche(p[1], -0.5),
        "le niveau du regard : {p:?}"
    );
}

/// Le cardinal le plus proche d'un regard — pile en diagonale, l'est-ouest,
/// toujours le même.
#[test]
fn le_cardinal_le_plus_proche() {
    assert_eq!(cardinal_de([1.0, -1.0]), Direction::PlusX);
    assert_eq!(cardinal_de([-1.0, 1.0]), Direction::MoinsX);
    assert_eq!(cardinal_de([0.2, -0.9]), Direction::MoinsZ);
    assert_eq!(cardinal_de([-0.2, 0.9]), Direction::PlusZ);
    for d in CARDINAUX {
        let (s, c) = cap_de(d).sin_cos();
        assert_eq!(cardinal_de([c, s]), d, "le cap d'un cardinal y ramène");
    }
}

/// **Le plan et l'élévation se relaient.** F6 depuis le plan : une coupe
/// par le centre du plan, le regard vers le haut de l'image — la ligne de
/// coupe que Revit trace sur un plan. F5 depuis l'élévation : le plan qui la
/// porte, la ligne de coupe au milieu de l'image, le regard vers son haut.
#[test]
fn le_plan_et_l_elevation_se_relaient() {
    let mut e = etat_au_niveau();
    e.agir(Action::VueEnPlan);
    // Un plan un peu tourné : le haut de l'image regarde encore le nord.
    e.en_plan.as_mut().unwrap().cap = CAP_NORD + 0.2;
    let p = e.en_plan.unwrap();
    e.agir(Action::VueEnElevation);
    assert!(e.en_plan.is_none());
    let v = e.en_elevation.unwrap();
    assert_eq!(
        v.regard(),
        Direction::MoinsZ,
        "vers le haut de l'image du plan"
    );
    assert_eq!(v.demi, p.demi);
    assert_eq!([v.centre[0], v.centre[2]], p.centre);
    assert_eq!(v.centre[1], 64.0 + 0.5 * p.demi, "le niveau au quart bas");

    // Une élévation tournée vers l'est, la coupe poussée hors de la couche
    // de son centre : F5 rend le plan qui porte CETTE coupe, son regard vers
    // le haut de l'image.
    e.tourner_vue(0.5, 0.0);
    e.pousser_coupe(2.3);
    let v = e.en_elevation.unwrap();
    assert_eq!(v.regard(), Direction::PlusX);
    assert_ne!(
        v.centre[0],
        v.profondeur(),
        "le centre n'est pas sur la coupe"
    );
    e.agir(Action::VueEnPlan);
    assert!(e.en_elevation.is_none());
    let q = e.en_plan.unwrap();
    assert_eq!(q.cap, cap_de(Direction::PlusX), "le regard en haut du plan");
    assert_eq!(
        q.centre,
        [v.profondeur(), v.centre[2]],
        "la ligne de coupe au milieu"
    );
    assert_eq!(q.demi, v.demi);
}

/// **Jamais en plan ET en élévation** — quelle que soit la suite de F5, F6,
/// Ctrl+T et Ctrl+chiffre. Une suite tirée d'un générateur figé, pour que
/// l'échec se rejoue.
#[test]
fn jamais_en_plan_et_en_elevation() {
    let mut e = etat_au_niveau();
    let mut graine: u32 = 0x2545_f491;
    let mut vus = [false; 2];
    for i in 0..400 {
        graine ^= graine << 13;
        graine ^= graine >> 17;
        graine ^= graine << 5;
        match graine % 5 {
            0 => {
                e.touche(Touche::Fonction(5), false, false);
            }
            1 => {
                e.touche(Touche::Fonction(6), false, false);
            }
            2 => {
                e.touche(Touche::Lettre('t'), true, false);
            }
            3 => {
                let n = (graine >> 8) % 4;
                e.touche(Touche::Chiffre(n as u8 + 1), true, false);
            }
            _ => e.tourner_vue(0.3, 0.0),
        }
        assert!(
            !(e.en_plan.is_some() && e.en_elevation.is_some()),
            "pas {i} : les deux à la fois"
        );
        vus[0] |= e.en_plan.is_some();
        vus[1] |= e.en_elevation.is_some();
    }
    assert_eq!(vus, [true, true], "la suite a visité les deux vues");
}

/// **Un clic en élévation vise ce que l'image montre — jamais ce que la
/// coupe a ôté.** Regard vers le nord, la coupe en z = 10,5 : un bloc en
/// z = 12 est DERRIÈRE elle, un autre en z = 4 devant. Le clic sur leur
/// colonne commune tombe sur le second. Un bloc que la coupe TRANCHE (en
/// z = 10) se vise lui-même : on clique son poché. TÉMOIN : le même clic en
/// vol, depuis le sud, touche le premier.
#[test]
fn un_clic_en_elevation_vise_derriere_la_coupe() {
    let ote = [5, 64, 12];
    let garde = [5, 64, 4];
    let tranche = [8, 64, 10];
    let solide = |q: [i32; 3]| q == ote || q == garde || q == tranche;
    let mut e = en_elevation([5.5, 64.5, 10.7], 16.0, Direction::MoinsZ);
    let cam = e.camera(&modele());
    let aspect = 1.5;
    let ndc = cam.projeter([5.5, 64.5, 0.0], aspect).unwrap();
    e.relever_vise(&cam, aspect, Some(ndc), 64.0, &solide);
    assert_eq!(
        e.vise.case,
        Some(BlockPos::new(5, 64, 4)),
        "devant la coupe"
    );
    assert_eq!(
        e.vise.pose,
        Some(BlockPos::new(5, 64, 5)),
        "on pose sur sa face qui regarde la coupe"
    );
    let ndc = cam.projeter([8.5, 64.5, 0.0], aspect).unwrap();
    e.relever_vise(&cam, aspect, Some(ndc), 64.0, &solide);
    assert_eq!(
        e.vise.case,
        Some(BlockPos::new(8, 64, 10)),
        "le bloc tranché"
    );

    // TÉMOIN : en vol, depuis le sud, le premier bloc de la colonne.
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.vue = Vue::nouvelle([5.5, 64.5, 30.0], CAP_NORD, 0.0);
    let vol = e.camera(&modele());
    e.relever_vise(&vol, aspect, Some([0.0, 0.0]), 64.0, &solide);
    assert_eq!(e.vise.case, Some(BlockPos::new(5, 64, 12)), "témoin");
}

/// Ce que la sélection compte — une forme libre par ses cases, une boîte par
/// son volume.
fn compte(e: &Etat) -> u128 {
    match &e.cases {
        Some(c) => c.len() as u128,
        None => e.selection.boite().map_or(0, |b| b.volume()),
    }
}

fn tracer(e: &mut Etat, points: &[[f32; 2]]) {
    e.commencer_lasso(points[0], Combinaison::Remplacer);
    for p in &points[1..] {
        e.prolonger_lasso(*p);
    }
}

/// **Le lasso d'une élévation prend la couche que la coupe TRANCHE** — celle
/// qui n'a aucune face vers l'œil. TÉMOIN : la coupe devant le mur, il prend
/// la façade. Avec ou sans emprise : c'est le prédicat qui coupe, l'emprise
/// n'en est qu'une économie.
#[test]
fn le_lasso_d_une_elevation_prend_la_couche_tranchee() {
    // Un mur de trois couches, z = 8, 9 et 10.
    let mur = |q: [i32; 3]| {
        (8..=10).contains(&q[2]) && (0..64).contains(&q[0]) && (0..64).contains(&q[1])
    };
    let contour = [[10.0, 8.0], [20.0, 8.0], [20.0, 18.0], [10.0, 18.0]];
    let mut e = en_elevation([32.0, 32.0, 12.7], 32.0, Direction::MoinsZ);
    for emprise in [Some(([0, 0, 8], [64, 64, 11])), None] {
        e.en_elevation = VueElevation::nouvelle([32.0, 32.0, 12.7], 32.0, Direction::MoinsZ);
        let cam = e.camera(&modele());
        tracer(&mut e, &contour);
        assert!(e.finir_lasso(&cam, [64, 64], &mur, emprise));
        let b = e.selection.boite().unwrap();
        assert_eq!(
            (b.min.z, b.max.z, compte(&e)),
            (10, 10, 100),
            "{emprise:?} : la coupe devant le mur, la façade"
        );
        e.pousser_coupe(3.0);
        let cam = e.camera(&modele());
        tracer(&mut e, &contour);
        assert!(e.finir_lasso(&cam, [64, 64], &mur, emprise));
        let b = e.selection.boite().unwrap();
        assert_eq!(
            (b.min.z, b.max.z, compte(&e)),
            (9, 9, 100),
            "{emprise:?} : la couche tranchée"
        );
    }
}

/// **De loin, le lasso prend TOUTE la couche tranchée.** Le relevé en vue
/// sème des rayons dans un BUDGET : quand le contour couvre plus de pixels
/// que le budget n'a de rayons, ils tombent plus lâches que les blocs, et
/// la diffusion comble les trous — mais elle n'ajoute qu'une case dont une
/// face VOIT l'œil. La couche tranchée n'en a aucune : sa face avant est
/// ôtée par la coupe. Semée, elle sortirait trouée ; prise par COLONNES,
/// une par bloc depuis la coupe, elle sort entière. TÉMOIN : la même
/// rangée de façade, devant la coupe, au même zoom.
#[test]
fn de_loin_le_lasso_prend_toute_la_couche_tranchee() {
    let mur = |q: [i32; 3]| {
        (8..=10).contains(&q[2]) && (0..512).contains(&q[0]) && (0..512).contains(&q[1])
    };
    // Un pixel par bloc, et un contour de 500 × 500 pixels : plus de cases
    // que le budget n'a de rayons.
    let contour = [[6.0, 6.0], [506.0, 6.0], [506.0, 506.0], [6.0, 506.0]];
    const { assert!(500 * 500 > tf_app::lasso::RAYONS_MAX) };
    let mut e = en_elevation([256.0, 256.0, 12.7], 256.0, Direction::MoinsZ);
    let cam = e.camera(&modele());
    tracer(&mut e, &contour);
    assert!(e.finir_lasso(&cam, [512, 512], &mur, None));
    let facade = compte(&e);
    assert_eq!(
        e.selection.boite().map(|b| (b.min.z, b.max.z)),
        Some((10, 10))
    );
    assert!(facade > 200_000, "témoin : {facade} cases de façade");
    e.pousser_coupe(3.0);
    let cam = e.camera(&modele());
    tracer(&mut e, &contour);
    assert!(e.finir_lasso(&cam, [512, 512], &mur, None));
    assert_eq!(
        e.selection.boite().map(|b| (b.min.z, b.max.z)),
        Some((9, 9))
    );
    assert_eq!(compte(&e), facade, "la couche tranchée, entière");
}

/// **En élévation, les gestes de placement lisent la DROITE de l'image** —
/// le regard traverse l'écran : une copie posée derrière l'original serait
/// cachée par lui, un miroir avant-arrière ne changerait rien à ce qu'on
/// voit. Croisé à `Camera::base` et à `projeter`, pas à une table.
#[test]
fn les_gestes_de_placement_lisent_la_droite_de_l_image() {
    use tf_blocks::Transfo;
    let sel = BBox::new(BlockPos::new(0, 0, 0), BlockPos::new(4, 2, 6));
    let (sx, sz) = (5, 7);
    for regard in CARDINAUX {
        let e = en_elevation([0.5, 64.0, 0.5], 16.0, regard);
        let cam = e.camera(&modele());
        let (_, d, _) = cam.base();
        let a = e.axe_des_gestes();
        assert_eq!(vecteur(a), d.map(f32::round), "{regard:?}");
        let miroir = if a.axe() == 0 {
            Transfo::MiroirX
        } else {
            Transfo::MiroirZ
        };
        assert_eq!(e.miroir_vu(), miroir, "{regard:?}");
        let n = if a.axe() == 0 { sx } else { sz };
        let n = if a.positif() { n } else { -n };
        let pas = e.pas_de_duplication(&sel);
        let attendu = if a.axe() == 0 { [n, 0, 0] } else { [0, 0, n] };
        assert_eq!(pas, attendu, "{regard:?}");
        // La copie se pose À DROITE de l'original, à l'écran.
        let c = [2.5, 1.5, 3.5];
        let x0 = cam.projeter(c, 1.0).unwrap()[0];
        let x1 = cam
            .projeter([c[0] + pas[0] as f32, c[1], c[2] + pas[2] as f32], 1.0)
            .unwrap()[0];
        assert!(x1 > x0, "{regard:?} : la copie à {x1} contre {x0}");
    }
}

/// **L'annonce nomme la façade comme Revit** — celle qu'on voit, d'où on la
/// voit — et dit où passe la coupe.
#[test]
fn l_annonce_nomme_la_facade_et_la_coupe() {
    let mut e = etat_au_niveau();
    // Le regard vers le sud : on voit la façade NORD, depuis le nord.
    e.vue = Vue::nouvelle([0.5, 80.0, 3.25], FRAC_PI_2, -FRAC_PI_4);
    e.agir(Action::VueEnElevation);
    assert_eq!(
        e.message,
        "élévation nord — la façade nord, vue depuis le nord ; coupe en z = 3.5 (Z/W et S la \
         poussent, F6 : retour au vol)"
    );
    // Vers l'ouest : la façade EST, et l'article s'élide.
    let mut e = etat_au_niveau();
    e.vue = Vue::nouvelle([5.75, 80.0, 0.5], PI, -FRAC_PI_4);
    e.agir(Action::VueEnElevation);
    assert_eq!(
        e.message,
        "élévation est — la façade est, vue depuis l'est ; coupe en x = 5.5 (Z/W et S la \
         poussent, F6 : retour au vol)"
    );
}

/// **Les lignes de niveau de l'élévation** — un trait par niveau DANS
/// l'image, du bas vers le haut, à la hauteur où la caméra DESSINÉE met les
/// blocs de cette hauteur : un point du niveau pris ailleurs sur la façade
/// tombe à la même hauteur d'écran. Seul le niveau qui porte le plan ALLUMÉ
/// est marqué. En vol et en plan, aucune ligne. Les niveaux sont donnés dans
/// le désordre : l'ordre de la liste n'est pas celui des hauteurs.
#[test]
fn les_lignes_de_niveau_tombent_a_leur_hauteur() {
    let aspect = 1.5;
    let rien = |_: [i32; 3]| false;
    let (niveaux, actif) = Niveaux::depuis_texte("Étage 2:70;Sol:60;Ciel:300;Étage 1:65*").unwrap();
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.niveaux = niveaux;
    e.activer_niveau(actif.unwrap());
    let cam = e.camera(&modele());
    e.relever_vise(&cam, aspect, None, 256.0, &rien);
    assert!(e.lignes_de_niveau.is_empty(), "en vol, aucune ligne");

    // De y = 50 à 82, sous les quatre regards.
    for regard in CARDINAUX {
        e.en_elevation = VueElevation::nouvelle([3.25, 66.0, -2.75], 16.0, regard);
        let cam = e.camera(&modele());
        e.relever_vise(&cam, aspect, None, 256.0, &rien);
        let noms: Vec<&str> = e.lignes_de_niveau.iter().map(|l| l.nom.as_str()).collect();
        assert_eq!(
            noms,
            ["Sol", "Étage 1", "Étage 2"],
            "{regard:?} : du bas vers le haut, le ciel hors de l'image"
        );
        let v = e.en_elevation.unwrap();
        for l in &e.lignes_de_niveau {
            let mut q = v.au_mur([0.8, 0.3], aspect);
            q[1] = l.y as f32;
            let ndc = cam.projeter(q, aspect).unwrap();
            assert!(
                proche(ndc[1], l.ndc_y),
                "{regard:?} {} : {} contre {}",
                l.nom,
                ndc[1],
                l.ndc_y
            );
            assert_eq!(l.porte_le_plan, l.nom == "Étage 1", "{}", l.nom);
            assert_eq!(
                e.niveaux.liste[l.niveau].nom, l.nom,
                "le rang rend le niveau"
            );
        }
    }

    // Le plan éteint : la même hauteur ne porte plus rien.
    e.plan.actif = false;
    let cam = e.camera(&modele());
    e.relever_vise(&cam, aspect, None, 256.0, &rien);
    assert_eq!(e.lignes_de_niveau.len(), 3);
    assert!(e.lignes_de_niveau.iter().all(|l| !l.porte_le_plan));

    // En plan : aucune ligne — un niveau y est le plan lui-même.
    e.agir(Action::VueEnPlan);
    assert!(e.en_plan.is_some() && e.en_elevation.is_none());
    let cam = e.camera(&modele());
    e.relever_vise(&cam, aspect, None, 256.0, &rien);
    assert!(e.lignes_de_niveau.is_empty(), "en plan, aucune ligne");
}

/// **Glisser la tête d'un niveau change sa hauteur** — jusqu'à la frontière
/// de cases la plus PROCHE du pixel, lue sur la caméra dessinée : 72,4 donne
/// 72 et 72,6 donne 73. Le plan suit le niveau qui le porte, et lui seul ;
/// la hauteur se borne comme le plan. Hors de l'élévation, ou sur un pixel
/// qui n'en est pas un, rien ne bouge.
#[test]
fn glisser_une_tete_de_niveau_change_sa_hauteur() {
    let aspect = 1.5;
    let (niveaux, actif) = Niveaux::depuis_texte("Sol:60;Étage 1:65*;Étage 2:70").unwrap();
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.niveaux = niveaux;
    e.activer_niveau(actif.unwrap());
    assert_eq!(
        e.hauteur_au_pixel(0.0, aspect),
        None,
        "en vol, un pixel n'a pas de hauteur"
    );
    e.glisser_niveau(2, 0.0, aspect);
    assert_eq!(e.niveaux.liste[2].y, 70, "en vol, rien ne bouge");

    e.en_elevation = VueElevation::nouvelle([3.25, 66.0, -2.75], 16.0, Direction::PlusX);
    let cam = e.camera(&modele());
    let v = e.en_elevation.unwrap();
    let ndc_de = |y: f32| {
        let mut q = v.au_mur([-0.4, 0.0], aspect);
        q[1] = y;
        cam.projeter(q, aspect).unwrap()[1]
    };
    e.glisser_niveau(2, ndc_de(72.4), aspect);
    assert_eq!(e.niveaux.liste[2].y, 72);
    e.glisser_niveau(2, ndc_de(72.6), aspect);
    assert_eq!(e.niveaux.liste[2].y, 73);
    assert_eq!(e.plan.y, 65, "le plan reste sur le niveau qui le porte");
    assert_eq!(e.message, "Étage 2 : y = 73");

    e.glisser_niveau(1, ndc_de(61.8), aspect);
    assert_eq!(e.niveaux.liste[1].y, 62);
    assert_eq!(
        (e.plan.actif, e.plan.y),
        (true, 62),
        "le plan suit son niveau"
    );

    e.glisser_niveau(0, 1.0e3, aspect);
    assert_eq!(e.niveaux.liste[0].y, PLAN_Y.1, "borné comme le plan");
    assert_eq!(e.hauteur_au_pixel(f32::NAN, aspect), None);
    e.glisser_niveau(1, f32::NAN, aspect);
    assert_eq!(
        e.niveaux.liste[1].y, 62,
        "un pixel qui n'en est pas un ne bouge rien"
    );
    e.glisser_niveau(9, ndc_de(70.0), aspect);
    assert_eq!(
        e.niveaux.liste.len(),
        3,
        "un niveau qui n'existe pas ne naît pas"
    );
}
