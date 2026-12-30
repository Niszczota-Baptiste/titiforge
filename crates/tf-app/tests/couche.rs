//! **La COUCHE, au clavier** : Page ↑ et Page ↓ montent et descendent le
//! plan de référence d'un bloc — la couche de Litematica —, et la coupe qu'il
//! porte ; F8 coupe la vue 3D au-dessus d'elle, ou la découvre.

use tf_app::etat::{
    Etat, PlanDeReference, Reaction, VuePlan, CAP_NORD, COUPE_AU_DESSUS_DU_NIVEAU, PLAN_Y,
};
use tf_app::gestes::{self, Action, Niveau, Touche};
use tf_render::{Camera, Coupe};

fn modele() -> Camera {
    Camera {
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Camera::default()
    }
}

fn etat() -> Etat {
    Etat::cadre([0.0; 3], [8.0; 3], 1.0)
}

/// **Page ↑ monte la couche d'un bloc, Page ↓ la descend** : le plan
/// s'allume s'il dormait, et la vue 3D se COUPE au-dessus — c'est ce qu'on
/// veut voir en changeant de couche. La caméra le montre, pas seulement un
/// drapeau.
#[test]
fn page_haut_et_page_bas_montent_et_descendent_la_couche() {
    let mut e = etat();
    assert!(!e.plan.actif && !e.coupe_3d);
    let y = e.plan.y;
    assert_eq!(e.touche(Touche::PageHaut, false, false), Reaction::Prise);
    assert_eq!(
        e.plan,
        PlanDeReference {
            actif: true,
            y: y + 1
        }
    );
    assert!(e.coupe_3d);
    let attendue = (y + 1) as f32 + COUPE_AU_DESSUS_DU_NIVEAU;
    assert_eq!(
        e.camera(&modele()).coupe,
        Some(Coupe::horizontale(attendue)),
        "la vue 3D est coupée au-dessus de la couche"
    );
    assert!(
        e.message.contains(&format!("couche y = {}", y + 1)),
        "{}",
        e.message
    );
    e.touche(Touche::PageBas, false, false);
    e.touche(Touche::PageBas, false, false);
    assert_eq!(e.plan.y, y - 1);
    // Touche TENUE : la couche défile — c'est un geste qu'on répète.
    assert_eq!(e.touche(Touche::PageBas, false, true), Reaction::Prise);
    assert_eq!(e.plan.y, y - 2, "la répétition descend encore");
}

/// **La couche s'arrête aux bornes du monde**, et le dit.
#[test]
fn la_couche_s_arrete_aux_bornes_du_monde() {
    let mut e = etat();
    e.plan = PlanDeReference {
        actif: true,
        y: PLAN_Y.1,
    };
    e.agir(Action::MonterCouche);
    assert_eq!(e.plan.y, PLAN_Y.1);
    assert!(e.message.contains("borne"), "{}", e.message);
    e.plan.y = PLAN_Y.0;
    e.agir(Action::DescendreCouche);
    assert_eq!(e.plan.y, PLAN_Y.0);
    assert!(e.message.contains("borne"), "{}", e.message);
    // Un plan éteint à la borne s'allume là : ce n'est pas un refus.
    e.plan.actif = false;
    e.agir(Action::DescendreCouche);
    assert_eq!(
        e.plan,
        PlanDeReference {
            actif: true,
            y: PLAN_Y.0
        }
    );
    assert!(!e.message.contains("borne"), "{}", e.message);
}

/// **Un niveau qui porte la nouvelle hauteur redevient l'actif**, et la
/// phrase le nomme — comme si on l'avait choisi.
#[test]
fn une_couche_qui_tombe_sur_un_niveau_le_reprend() {
    let mut e = etat();
    e.niveaux.liste = vec![
        Niveau {
            nom: "Sol".into(),
            y: 64,
        },
        Niveau {
            nom: "Étage".into(),
            y: 70,
        },
    ];
    e.activer_niveau(0);
    e.plan.y = 69;
    e.agir(Action::MonterCouche);
    assert_eq!(e.niveaux.actif, 1);
    assert!(e.message.contains("Étage"), "{}", e.message);
}

/// **En plan, la couche change l'image, sans toucher à la coupe de la vue
/// 3D** : le plan a la sienne, celle du niveau.
#[test]
fn en_plan_la_couche_change_la_coupe_du_plan() {
    let mut e = etat();
    e.plan.actif = true;
    e.en_plan = Some(VuePlan {
        centre: [0.0, 0.0],
        demi: 32.0,
        cap: CAP_NORD,
    });
    e.agir(Action::MonterCouche);
    assert!(!e.coupe_3d, "la vue 3D n'est pas en jeu");
    assert_eq!(
        e.camera(&modele()).coupe,
        Some(Coupe::horizontale(65.0 + COUPE_AU_DESSUS_DU_NIVEAU))
    );
}

/// **F8 coupe la vue 3D au-dessus de la couche, ou la découvre** — et allume
/// le plan qui la porte, là où on l'avait laissé ; en plan ou en élévation,
/// il dit que cette coupe se règle dans la vue 3D, et ne touche à rien.
#[test]
fn f8_coupe_la_vue_3d_ou_la_decouvre() {
    let mut e = etat();
    e.plan.y = 40;
    assert_eq!(e.touche(Touche::Fonction(8), false, false), Reaction::Prise);
    assert!(e.coupe_3d && e.plan.actif);
    assert_eq!(e.plan.y, 40, "la couche reste où on l'avait laissée");
    assert_eq!(
        e.camera(&modele()).coupe,
        Some(Coupe::horizontale(40.0 + COUPE_AU_DESSUS_DU_NIVEAU))
    );
    assert!(e.message.contains("coupée à y = 41.5"), "{}", e.message);
    e.agir(Action::CouperLaVue);
    assert!(!e.coupe_3d);
    assert_eq!(e.camera(&modele()).coupe, None);
    assert!(e.message.contains("sans coupe"), "{}", e.message);
    e.en_plan = Some(VuePlan {
        centre: [0.0, 0.0],
        demi: 32.0,
        cap: CAP_NORD,
    });
    e.agir(Action::CouperLaVue);
    assert!(!e.coupe_3d, "en plan, F8 ne touche à rien");
    assert!(e.message.contains("vue 3D"), "{}", e.message);
}

/// **Les touches sont celles de Litematica**, et la table le dit.
#[test]
fn les_touches_de_la_couche_sont_dans_la_table() {
    assert_eq!(
        gestes::action(Touche::PageHaut, false),
        Some(Action::MonterCouche)
    );
    assert_eq!(
        gestes::action(Touche::PageBas, false),
        Some(Action::DescendreCouche)
    );
    assert_eq!(
        gestes::action(Touche::Fonction(8), false),
        Some(Action::CouperLaVue)
    );
    assert_eq!(
        gestes::action(Touche::Fonction(7), false),
        Some(Action::Orbite)
    );
    assert!(Action::MonterCouche.se_repete() && Action::DescendreCouche.se_repete());
    assert!(!Action::CouperLaVue.se_repete() && !Action::Orbite.se_repete());
    assert_eq!(Touche::PageHaut.nom(), "Page ↑");
    assert_eq!(Touche::PageBas.nom(), "Page ↓");
}
