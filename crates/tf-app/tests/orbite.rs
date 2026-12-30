//! **L'orbite, vérifiée sans écran** : un point CHOISI devient le point fixe
//! — celui que la souris désigne, à F7 ou au double-clic de molette —, la
//! souris seule tourne, glisse et approche, le clavier ne vole plus, et
//! revenir au vol laisse l'œil où l'orbite l'a mené.
//!
//! La géométrie pure est dans `tf-render/tests/controles.rs` ; ici, c'est la
//! JONCTION — l'état qui choisit le pivot, aiguille les gestes et fabrique la
//! caméra.

use tf_app::etat::{Etat, Reaction, VueElevation, VuePlan, CAP_NORD};
use tf_app::gestes::{Action, DoubleClic, Touche, DOUBLE_CLIC_MS, DOUBLE_CLIC_PX};
use tf_render::controles::{Orbite, Vue, FACTEUR_ORBITE};
use tf_render::Camera;
use tf_world::coords::BlockPos;
use tf_world::selection::Direction;

/// Le modèle de caméra du vol, celui de la fenêtre.
fn modele() -> Camera {
    Camera {
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Camera::default()
    }
}

/// Un état qui vole au-dessus du sol en regardant vers le sud-est, la souris
/// sur le bloc `c`.
fn etat_qui_vise(c: BlockPos) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 80.0, 0.5], 0.3, -0.6);
    e.vise.case = Some(c);
    e
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

/// **Ce que l'orbite tient après chaque geste** : la vue est EXACTEMENT
/// celle de l'orbite — au bit près, c'est ce qu'une vue enregistrée exige —,
/// et l'image montre le pivot en son centre.
fn tient(e: &Etat) -> Orbite {
    let o = e.orbite.expect("en orbite");
    assert_eq!(e.vue, o.vue(e.vue.cap, e.vue.pente), "la vue suit l'orbite");
    let p = e
        .camera(&modele())
        .projeter(o.pivot, 1.5)
        .expect("le pivot devant l'œil");
    assert!(p[0].abs() < 1e-3 && p[1].abs() < 1e-3, "pivot en {p:?}");
    o
}

/// **F7 tourne autour du bloc que la souris désigne, puis rend le vol LÀ OÙ
/// IL EST** : le regard ne tourne pas en entrant (l'œil glisse jusqu'à
/// centrer le bloc, à la distance qui l'en séparait), et en sortant l'œil
/// reste où l'orbite l'a mené.
#[test]
fn f7_tourne_autour_du_bloc_vise_puis_rend_le_vol_la_ou_il_est() {
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    let (oeil, cap, pente) = (e.vue.position, e.vue.cap, e.vue.pente);
    assert_eq!(e.touche(Touche::Fonction(7), false, false), Reaction::Prise);
    let o = tient(&e);
    assert_eq!(o.pivot, [12.5, 63.5, -3.5], "le centre du bloc visé");
    assert!((o.distance - distance(oeil, o.pivot)).abs() < 1e-4);
    assert_eq!(
        (e.vue.cap, e.vue.pente),
        (cap, pente),
        "le regard n'a pas tourné"
    );
    assert!(
        e.message.contains("orbite autour du bloc 12 63 -4"),
        "{}",
        e.message
    );
    // La souris tourne : l'œil suit sur sa sphère.
    let avant = e.vue.position;
    e.tourner_vue(0.4, 0.1);
    tient(&e);
    assert!(
        distance(avant, e.vue.position) > 1.0,
        "l'œil a tourné autour"
    );
    // Retour au vol : l'œil ne bouge pas, et le clavier revole.
    let ici = e.vue;
    e.agir(Action::Orbite);
    assert_eq!(e.orbite, None);
    assert_eq!(e.vue, ici, "le vol repart d'où l'orbite a mené l'œil");
    assert!(e.message.starts_with("vol libre"), "{}", e.message);
    e.voler(1.0, 0.0, 0.0);
    assert_ne!(e.vue.position, ici.position, "le clavier revole");
}

/// **Sur le plan de référence, le pivot est SUR le plan** : la case visée
/// est alors celle de dessous, de l'air.
#[test]
fn sur_le_plan_le_pivot_est_sur_le_plan() {
    let mut e = etat_qui_vise(BlockPos::new(3, 63, 7));
    e.vise.sur_le_plan = true;
    e.agir(Action::Orbite);
    let o = tient(&e);
    assert_eq!(o.pivot, [3.5, 64.0, 7.5]);
    assert!(
        e.message.contains("du plan en 3 7 (y = 64)"),
        "{}",
        e.message
    );
}

/// **Rien sous la souris, rien ne bascule** : une orbite autour du vide
/// n'aurait pas de point fixe qu'on puisse voir. La phrase dit quoi viser.
#[test]
fn rien_sous_la_souris_rien_ne_bascule() {
    let mut e = etat_qui_vise(BlockPos::new(0, 0, 0));
    e.vise.case = None;
    let vue = e.vue;
    e.agir(Action::Orbite);
    assert_eq!(e.orbite, None);
    assert_eq!(e.vue, vue);
    assert!(e.message.contains("rien sous la souris"), "{}", e.message);
    assert!(!e.orbiter_autour_du_vise());
}

/// **L'orbite attend la vue 3D** : le plan et l'élévation ont leur propre
/// caméra, F7 y est refusé en le disant, et le double-clic n'y fait rien.
/// Une orbite déjà prise traverse le plan intacte : on la retrouve en
/// sortant, et ce que la souris fait en plan ne la touche pas.
#[test]
fn l_orbite_attend_la_vue_3d() {
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    e.en_plan = Some(VuePlan {
        centre: [0.0, 0.0],
        demi: 32.0,
        cap: CAP_NORD,
    });
    e.agir(Action::Orbite);
    assert_eq!(e.orbite, None);
    assert!(e.message.contains("vue 3D"), "{}", e.message);
    assert!(!e.orbiter_autour_du_vise());
    e.en_plan = None;
    e.en_elevation = VueElevation::nouvelle([0.0, 64.0, 0.0], 16.0, Direction::PlusZ);
    e.agir(Action::Orbite);
    assert_eq!(e.orbite, None);
    assert!(!e.orbiter_autour_du_vise());
    e.en_elevation = None;

    assert!(e.orbiter_autour_du_vise());
    let (vue, orbite) = (e.vue, e.orbite);
    e.agir(Action::VueEnPlan);
    e.tourner_vue(0.5, 0.2);
    e.molette(2.0, 4.0, None, 1.5);
    e.glisser_vue(30.0, 10.0, 900.0);
    e.agir(Action::VueEnPlan);
    assert_eq!((e.vue, e.orbite), (vue, orbite), "le plan n'a rien touché");
    tient(&e);
}

/// **En orbite, le clavier ne vole pas** — la souris seule —, et le dit ;
/// en vol, les mêmes touches volent.
#[test]
fn en_orbite_le_clavier_ne_vole_pas() {
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    e.agir(Action::Orbite);
    let (vue, orbite) = (e.vue, e.orbite);
    e.voler(1.0, 1.0, 1.0);
    assert_eq!((e.vue, e.orbite), (vue, orbite));
    assert!(
        e.message.contains("le clavier ne vole pas"),
        "{}",
        e.message
    );
}

/// **Rouler approche du pivot, glisser l'emmène sous la main** : le pivot
/// reste au centre, sa distance se multiplie par le facteur d'un cran, et un
/// glisser de la souris emmène le point qu'on regardait exactement aux
/// pixels où elle est allée.
#[test]
fn rouler_approche_et_glisser_emmene_le_pivot() {
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    e.agir(Action::Orbite);
    let o = tient(&e);
    e.molette(1.0, 4.0, None, 1.5);
    let p = tient(&e);
    assert_eq!(p.pivot, o.pivot);
    assert!((p.distance - o.distance * FACTEUR_ORBITE).abs() < 1e-4);
    let (hauteur, aspect) = (900.0f32, 1.5f32);
    let (dx, dy) = (30.0f32, -20.0f32);
    e.glisser_vue(dx, dy, hauteur);
    let q = tient(&e);
    assert!(
        (q.distance - p.distance).abs() < 1e-4,
        "glisser ne rapproche pas"
    );
    let vu = e.camera(&modele()).projeter(p.pivot, aspect).unwrap();
    let attendu = [2.0 * dx / (hauteur * aspect), -2.0 * dy / hauteur];
    assert!(
        (vu[0] - attendu[0]).abs() < 1e-3 && (vu[1] - attendu[1]).abs() < 1e-3,
        "{vu:?} contre {attendu:?}"
    );
}

/// **Le double-clic de molette choisit un AUTRE point** : déjà en orbite, le
/// pivot change, sans tourner le regard ; depuis le vol, il y entre.
#[test]
fn le_double_clic_choisit_un_autre_point() {
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    assert!(e.orbiter_autour_du_vise(), "depuis le vol");
    e.tourner_vue(0.3, 0.0);
    let regard = (e.vue.cap, e.vue.pente);
    e.vise.case = Some(BlockPos::new(-6, 70, 9));
    assert!(e.orbiter_autour_du_vise());
    let o = tient(&e);
    assert_eq!(o.pivot, [-5.5, 70.5, 9.5]);
    assert_eq!((e.vue.cap, e.vue.pente), regard);
}

/// **Le double-clic se reconnaît à son temps et à sa place**, bornes
/// comprises ; trop lent ou trop loin, la seconde pression devient la
/// première d'un autre ; et trois pressions rapides n'en font qu'UN.
#[test]
fn le_double_clic_se_reconnait_a_son_temps_et_a_sa_place() {
    let p = [100.0, 50.0];
    let mut d = DoubleClic::default();
    assert!(!d.presser(1_000, p), "une pression seule");
    assert!(
        d.presser(1_000 + DOUBLE_CLIC_MS, [p[0] + DOUBLE_CLIC_PX, p[1]]),
        "au temps et à la distance limites"
    );
    assert!(
        !d.presser(1_000 + DOUBLE_CLIC_MS + 10, p),
        "la troisième ne rejoue pas"
    );
    let mut d = DoubleClic::default();
    d.presser(0, p);
    assert!(!d.presser(DOUBLE_CLIC_MS + 1, p), "trop lent");
    assert!(
        d.presser(DOUBLE_CLIC_MS + 2, p),
        "elle devient la première d'un autre"
    );
    let mut d = DoubleClic::default();
    d.presser(0, p);
    assert!(
        !d.presser(10, [p[0], p[1] + DOUBLE_CLIC_PX + 0.01]),
        "trop loin"
    );
}

/// **Une vue enregistrée rend l'orbite qu'on avait** : on y revient avec la
/// même caméra — le même pivot, la même distance —, et une vue prise en vol
/// rend le vol.
#[test]
fn une_vue_enregistree_rend_l_orbite() {
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    e.agir(Action::Orbite);
    e.tourner_vue(0.7, -0.1);
    let (vue, orbite) = (e.vue, e.orbite);
    e.agir(Action::NouvelleVue);
    e.agir(Action::Orbite);
    e.voler(5.0, 0.0, 2.0);
    let vol = e.vue;
    e.agir(Action::Vue(0));
    assert_eq!(
        (e.vue, e.orbite),
        (vue, orbite),
        "la principale rend l'orbite"
    );
    tient(&e);
    e.agir(Action::Vue(1));
    assert_eq!((e.vue, e.orbite), (vol, None), "l'autre rend le vol");
}

/// **Cadrer, en orbite, tourne autour de ce qu'on cadre** — l'ouverture d'un
/// monde, le navigateur : son centre devient le pivot. En vol, la vue cadrée
/// est la vue, et le vol reste un vol.
#[test]
fn cadrer_en_orbite_tourne_autour_de_ce_qu_on_cadre() {
    let (min, max) = ([10.0, 60.0, -20.0], [30.0, 75.0, 4.0]);
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    e.cadrer(min, max, 1.5);
    assert_eq!(e.orbite, None);
    assert_eq!(e.vue, Vue::cadrer(min, max, 1.5));
    e.agir(Action::Orbite);
    e.cadrer(min, max, 1.5);
    let o = tient(&e);
    assert_eq!(o.pivot, [20.0, 67.5, -8.0], "le centre de la boîte");
    let v = Vue::cadrer(min, max, 1.5);
    assert!((o.distance - distance(v.position, o.pivot)).abs() < 1e-3);
    let vu = e.camera(&modele()).projeter(o.pivot, 1.5).unwrap();
    assert!(vu[0].abs() < 1e-3 && vu[1].abs() < 1e-3);
}

/// **La croix du pivot** : trois branches sur les axes, centrées sur lui, de
/// taille qui suit la distance — bornée pour se lire de près comme de loin —,
/// et seulement dans la vue 3D en orbite.
#[test]
fn la_croix_du_pivot_suit_la_distance_et_la_vue_3d() {
    use tf_app::scene::{pivot_de_l_orbite, TAILLE_DU_PIVOT};
    let mut e = etat_qui_vise(BlockPos::new(12, 63, -4));
    assert_eq!(pivot_de_l_orbite(&e).len(), 0, "pas en vol");
    e.agir(Action::Orbite);
    for (distance, demi) in [(50.0f32, 50.0 * TAILLE_DU_PIVOT), (2.0, 0.3), (1000.0, 8.0)] {
        let o = e.orbite.as_mut().unwrap();
        o.distance = distance;
        let l = pivot_de_l_orbite(&e);
        assert_eq!(l.len(), 3, "trois branches");
        let p = e.orbite.unwrap().pivot;
        for (k, s) in l.sommets.chunks(2).enumerate() {
            let a = s[0].position;
            let b = s[1].position;
            for j in 0..3 {
                let attendu = if j == k { demi } else { 0.0 };
                assert!(
                    (a[j] - (p[j] - attendu)).abs() < 1e-4,
                    "{distance} : axe {k}"
                );
                assert!(
                    (b[j] - (p[j] + attendu)).abs() < 1e-4,
                    "{distance} : axe {k}"
                );
            }
        }
    }
    e.en_plan = Some(VuePlan {
        centre: [0.0, 0.0],
        demi: 32.0,
        cap: CAP_NORD,
    });
    assert_eq!(pivot_de_l_orbite(&e).len(), 0, "pas en plan");
    e.en_plan = None;
    e.en_elevation = VueElevation::nouvelle([0.0, 64.0, 0.0], 16.0, Direction::PlusZ);
    assert_eq!(pivot_de_l_orbite(&e).len(), 0, "pas en élévation");
}
