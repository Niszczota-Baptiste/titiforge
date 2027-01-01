//! **Plusieurs vues à la fois** — chacune son regard, un seul plan de
//! travail, et la vue ACTIVE qui passe de l'une à l'autre sans que les
//! gestes de caméra aient rien à apprendre. Et ce que les fenêtres Palette,
//! Catalogue et Bloc actif montrent.

use std::sync::Arc;
use tf_app::disposition::{Fenetre, VUE_PRINCIPALE};
use tf_app::etat::{Etat, VUES_MAX};
use tf_render::controles::Vue;

fn modele() -> tf_render::Camera {
    tf_render::Camera {
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Default::default()
    }
}

#[test]
fn une_vue_de_plus_part_de_ce_que_l_active_montre() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert_eq!(e.vues_rangees(), [VUE_PRINCIPALE]);
    e.vue = Vue::nouvelle([5.0, 80.0, -3.0], 0.7, -0.4);
    let id = e.ouvrir_une_vue(false).expect("une de plus");
    assert_eq!(e.nom_de_vue(id), "Vue 2");
    assert_eq!(e.regard_de(id), Some(e.regard()), "elle part d'ici");
    assert_eq!(
        e.vue_active, VUE_PRINCIPALE,
        "ouvrir ne change pas d'active"
    );
    let id3 = e.ouvrir_une_vue(false).unwrap();
    assert_eq!(e.nom_de_vue(id3), "Vue 3");
    assert_ne!(id, id3);
    assert_eq!(e.vues_rangees(), [VUE_PRINCIPALE, id, id3]);
    while e.vues_ouvertes.len() < VUES_MAX {
        e.ouvrir_une_vue(false).unwrap();
    }
    assert!(e.ouvrir_une_vue(false).is_none(), "au plafond");
    assert!(e.message.contains(&VUES_MAX.to_string()), "{}", e.message);
}

/// **Activer une vue échange les regards** : celle qu'on quitte retient où
/// elle était, celle qu'on prend rend le sien à l'état — et les deux caméras
/// sont celles de la MÊME fonction.
#[test]
fn activer_une_vue_echange_les_regards() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let id = e.ouvrir_une_vue(false).unwrap();
    e.vue = Vue::nouvelle([40.0, 90.0, 40.0], 2.0, -0.8);
    let la_principale = e.regard();
    let cam_principale = e.camera(&modele());
    assert_eq!(e.camera_de(VUE_PRINCIPALE, &modele()), Some(cam_principale));
    assert!(e.activer_vue(id));
    assert_eq!(e.vue_active, id);
    assert_ne!(
        e.regard(),
        la_principale,
        "l'état a pris le regard de la vue 2"
    );
    assert_eq!(e.regard_de(VUE_PRINCIPALE), Some(la_principale), "retenu");
    assert_eq!(
        e.camera_de(VUE_PRINCIPALE, &modele()),
        Some(cam_principale),
        "la caméra d'une vue inactive est celle qu'elle avait"
    );
    // Un geste de caméra ne touche que l'active.
    e.voler(3.0, 0.0, 0.0);
    assert_eq!(e.regard_de(VUE_PRINCIPALE), Some(la_principale));
    let vue2 = e.regard();
    assert!(!e.activer_vue(id), "déjà active : rien");
    assert!(!e.activer_vue(42), "une vue qui n'existe pas : rien");
    assert!(e.activer_vue(VUE_PRINCIPALE));
    assert_eq!(e.regard(), la_principale, "retour exact");
    assert_eq!(e.regard_de(id), Some(vue2), "la vue 2 a retenu son vol");
}

/// **Le plan de travail est PARTAGÉ** : une vue en plan coupe au niveau où
/// l'on bâtit, qu'elle soit active ou non.
#[test]
fn le_plan_de_travail_est_partage_par_les_vues() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.plan = tf_app::etat::PlanDeReference { actif: true, y: 64 };
    let id = e.ouvrir_une_vue(false).unwrap();
    e.activer_vue(id);
    e.basculer_plan();
    assert!(e.en_plan.is_some());
    e.activer_vue(VUE_PRINCIPALE);
    assert!(e.en_plan.is_none(), "la principale vole toujours");
    let avant = e.camera_de(id, &modele()).unwrap();
    e.plan.y = 80;
    let apres = e.camera_de(id, &modele()).unwrap();
    assert_ne!(
        avant.coupe, apres.coupe,
        "la vue en plan suit le niveau partagé"
    );
    assert!(
        avant.ortho.is_some() && apres.ortho.is_some(),
        "elle reste en plan"
    );
}

#[test]
fn fermer_une_vue_rend_la_main_a_la_principale() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let la_principale = e.regard();
    let id = e.ouvrir_une_vue(false).unwrap();
    e.activer_vue(id);
    e.voler(10.0, 0.0, 0.0);
    e.cadres_des_vues = vec![(VUE_PRINCIPALE, [0.0; 4]), (id, [1.0; 4])];
    e.fermer_vue(VUE_PRINCIPALE);
    assert_eq!(e.vues_ouvertes.len(), 2, "la principale ne se ferme pas");
    e.fermer_vue(id);
    assert_eq!(e.vues_rangees(), [VUE_PRINCIPALE]);
    assert_eq!(e.vue_active, VUE_PRINCIPALE);
    assert_eq!(e.regard(), la_principale, "son regard");
    assert_eq!(e.cadres_des_vues.len(), 1, "son cadre part avec elle");
}

/// **Une vue passe dans une fenêtre du système, et en revient** — la coque
/// lit la demande (`a_detacher`) ; la principale ne part pas.
#[test]
fn une_vue_se_detache_et_se_rattache() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let id = e.ouvrir_une_vue(true).unwrap();
    assert_eq!(e.a_detacher, [id]);
    assert_eq!(e.vues_rangees(), [VUE_PRINCIPALE]);
    assert_eq!(e.vues_detachees(), [id]);
    e.detacher_vue(id, false);
    assert!(e.a_detacher.is_empty());
    assert_eq!(e.vues_rangees(), [VUE_PRINCIPALE, id]);
    e.detacher_vue(id, true);
    assert_eq!(e.a_detacher, [id]);
    e.detacher_vue(id, true);
    assert_eq!(e.a_detacher, [id], "une seule demande");
    e.detacher_vue(VUE_PRINCIPALE, true);
    assert_eq!(e.vues_detachees(), [id], "la principale reste");
    assert!(
        e.noms_des_vues().iter().all(|(v, _)| *v != id),
        "une fenêtre du système ne survit pas à la fermeture : son nom ne se garde pas"
    );
}

#[test]
fn une_vue_se_renomme_par_les_regles_des_noms() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let id = e.ouvrir_une_vue(false).unwrap();
    assert!(e.renommer_vue_ouverte(id, "  Plan du donjon ").is_ok());
    assert_eq!(e.nom_de_vue(id), "Plan du donjon");
    assert!(
        e.renommer_vue_ouverte(id, "vue principale").is_err(),
        "pris, à la casse près"
    );
    assert!(e.renommer_vue_ouverte(id, "").is_err());
    assert!(e.renommer_vue_ouverte(id, "a\nb").is_err());
    assert!(e.renommer_vue_ouverte(99, "X").is_err());
    assert!(
        e.renommer_vue_ouverte(id, "PLAN DU DONJON").is_ok(),
        "son propre nom"
    );
}

/// **Pendant un geste qui suit la souris par SA caméra**, on ne change pas
/// de vue : le rayon de l'autre viserait ailleurs.
#[test]
fn un_geste_tenu_garde_sa_vue() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert!(e.peut_changer_de_vue());
    e.commencer_lasso([10.0, 10.0], tf_app::gestes::Combinaison::Remplacer);
    assert!(!e.peut_changer_de_vue(), "un lasso en cours");
}

#[test]
fn la_vue_sous_un_point_se_lit_dans_les_cadres() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let id = e.ouvrir_une_vue(false).unwrap();
    e.cadres_des_vues = vec![
        (VUE_PRINCIPALE, [0.0, 0.0, 100.0, 50.0]),
        (id, [100.0, 0.0, 60.0, 50.0]),
    ];
    assert_eq!(e.vue_sous(10.0, 10.0), Some(VUE_PRINCIPALE));
    assert_eq!(
        e.vue_sous(100.0, 10.0),
        Some(id),
        "le bord gauche est à elle"
    );
    assert_eq!(e.vue_sous(160.0, 10.0), None, "le bord droit n'y est plus");
    assert_eq!(e.vue_sous(10.0, 50.0), None);
    assert_eq!(e.cadre_de_l_active(), Some([0.0, 0.0, 100.0, 50.0]));
    e.activer_vue(id);
    assert_eq!(e.cadre_de_l_active(), Some([100.0, 0.0, 60.0, 50.0]));
}

/// **Une disposition reprise rouvre ses vues**, sous leurs noms, toutes sur
/// ce que la principale montre — leur regard était celui d'un autre monde.
#[test]
fn une_disposition_reprise_rouvre_ses_vues() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let d = tf_app::disposition::Disposition::par_defaut();
    let ici = e.regard();
    e.reprendre_disposition(
        d,
        vec![
            (0, "Perspective".into()),
            (4, "Plan".into()),
            (2, "Façade".into()),
        ],
    );
    assert_eq!(e.nom_de_vue(0), "Perspective");
    assert_eq!(e.vues_rangees(), [0, 4, 2]);
    assert!(e.vues_ouvertes.iter().all(|v| v.regard == ici));
    for m in [
        tf_render::controles::Mode::Edition,
        tf_render::controles::Mode::Conception,
    ] {
        let mut v = e.disposition.vues(m);
        v.sort();
        assert_eq!(v, [0, 2, 4], "{m:?} : l'arbre les range");
    }
}

#[test]
fn un_nouveau_monde_recadre_toutes_les_vues() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let id = e.ouvrir_une_vue(false).unwrap();
    e.activer_vue(id);
    e.voler(50.0, 0.0, 0.0);
    e.activer_vue(VUE_PRINCIPALE);
    e.recadrer([1000.0, 0.0, 1000.0], [1064.0, 64.0, 1064.0], 1.0);
    assert_eq!(
        e.regard_de(id),
        Some(e.regard()),
        "elle regarde le nouveau monde"
    );
}

// ── ce que les fenêtres montrent ────────────────────────────────────────────

fn textes(e: &mut Etat, haut: f32) -> String {
    fn recueillir(s: &egui::Shape, t: &mut String) {
        match s {
            egui::Shape::Text(x) => {
                t.push_str(x.galley.text());
                t.push('\n');
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| recueillir(s, t)),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    let entree = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, haut),
        )),
        ..Default::default()
    };
    let _ = ctx.run(entree(), |ctx| tf_app::interface::dessiner(ctx, e));
    let sortie = ctx.run(entree(), |ctx| tf_app::interface::dessiner(ctx, e));
    let mut t = String::new();
    for s in &sortie.shapes {
        recueillir(&s.shape, &mut t);
    }
    t
}

/// **Deux vues se rangent côte à côte**, chacune son onglet et son cadre —
/// des cadres qui ne se chevauchent pas, et la scène de chacune se rendra
/// dans le sien.
#[test]
fn deux_vues_se_rangent_cote_a_cote() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let id = e.ouvrir_une_vue(false).unwrap();
    e.renommer_vue_ouverte(id, "Plan du donjon").unwrap();
    let t = textes(&mut e, 900.0);
    assert!(t.lines().any(|l| l.ends_with("Vue principale")), "{t}");
    assert!(t.lines().any(|l| l.ends_with("Plan du donjon")), "{t}");
    assert_eq!(e.cadres_des_vues.len(), 2);
    let r: Vec<egui::Rect> = e
        .cadres_des_vues
        .iter()
        .map(|(_, c)| tf_app::interface::rect_de(*c))
        .collect();
    assert!(!r[0].intersects(r[1].shrink(1.0)), "{r:?}");
    assert!(
        (r[0].height() - r[1].height()).abs() < 1.0,
        "côte à côte : {r:?}"
    );
    e.fermer_vue(id);
    textes(&mut e, 900.0);
    assert_eq!(
        e.cadres_des_vues.len(),
        1,
        "fermée, elle quitte la disposition"
    );
}

/// **La palette montre ses favoris et ses palettes nommées**, le catalogue
/// compte le pack, le bloc actif nomme les propriétés que le pack déclare.
#[test]
fn les_fenetres_de_blocs_disent_ce_qu_elles_tiennent() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.nuancier = tf_app::nuancier::Nuancier::new(["minecraft:stone", "minecraft:oak_stairs"]);
    e.palettes.basculer_favori("minecraft:stone");
    let i = e.palettes.nouvelle("Sable").unwrap();
    e.palettes.ajouter(i, "minecraft:sand");
    e.palettes.ajouter(i, "minecraft:sandstone");
    e.palettes.nouvelle("Vide").unwrap();
    let t = textes(&mut e, 1400.0);
    assert!(t.contains("Sable\n2\n"), "le nom et le compte : {t}");
    assert!(t.contains("vide — clic droit sur un bloc"), "{t}");
    assert!(!t.contains("aucun — l'étoile"), "il y a un favori : {t}");

    let m = e.mode;
    e.disposition.montrer(m, Fenetre::Catalogue);
    let t = textes(&mut e, 1400.0);
    let n = e.nuancier.pack().len();
    assert!(n >= 2, "témoin : {:?}", e.nuancier.pack());
    assert!(t.contains(&format!("{n} blocs — clic")), "{t}");

    let mut props = tf_app::palettes::Proprietes::new();
    props.insert(
        "minecraft:oak_stairs".into(),
        [
            (
                "facing".to_string(),
                ["east", "north", "south", "west"].map(String::from).into(),
            ),
            (
                "half".to_string(),
                ["bottom", "top"].map(String::from).into(),
            ),
        ]
        .into(),
    );
    e.proprietes = Arc::new(props);
    e.bloc_tirage = "oak_stairs[facing=east]".into();
    let t = textes(&mut e, 1400.0);
    for a in [
        "Propriétés",
        "facing",
        "half",
        "east",
        "north",
        "bottom",
        "top",
    ] {
        assert!(t.lines().any(|l| l == a), "« {a} » : {t}");
    }
    // La propriété se règle sur la clé CANONIQUE, même tapée à la façon du jeu.
    e.regler_propriete_en_main("half", Some("top"));
    assert_eq!(e.bloc_tirage, "minecraft:oak_stairs|facing=east,half=top");
    e.regler_propriete_en_main("facing", None);
    assert_eq!(e.bloc_tirage, "minecraft:oak_stairs|half=top");
}

/// **Une palette se vide dans la barre**, depuis la case 1 ; le bloc pris
/// dans une fenêtre va en main et dans les récents ; l'étoile DIT ce qu'elle
/// a fait, et demande qu'on écrive.
#[test]
fn les_gestes_de_la_palette_passent_par_l_etat() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let i = e.palettes.nouvelle("Sable").unwrap();
    for b in [
        "minecraft:sand",
        "minecraft:sandstone",
        "minecraft:cut_sandstone",
    ] {
        e.palettes.ajouter(i, b);
    }
    let avant = e.barre.cases[3].clone();
    e.palette_dans_la_barre(i);
    assert_eq!(
        &e.barre.cases[..3],
        [
            "minecraft:sand",
            "minecraft:sandstone",
            "minecraft:cut_sandstone"
        ]
    );
    assert_eq!(e.barre.cases[3], avant, "le reste de la barre ne bouge pas");
    assert_eq!(
        (e.barre.active, e.bloc_tirage.as_str()),
        (0, "minecraft:sand")
    );
    let v = e.palettes.nouvelle("Vide").unwrap();
    e.palette_dans_la_barre(v);
    assert!(e.message.contains("vide"), "{}", e.message);
    e.mettre_dans_la_barre(5, "minecraft:glass");
    assert_eq!(
        (e.barre.active, e.bloc_tirage.as_str()),
        (5, "minecraft:glass")
    );
    e.prendre_en_main("minecraft:bricks");
    assert_eq!(e.bloc_tirage, "minecraft:bricks");
    assert_eq!(
        e.nuancier.recents().first().map(String::as_str),
        Some("minecraft:bricks")
    );
    assert!(!e.palettes_a_ecrire);
    e.basculer_favori("minecraft:bricks");
    assert!(
        e.palettes_a_ecrire && e.message.contains("favoris"),
        "{}",
        e.message
    );
}

/// **Un cadre en pixels entiers** : l'échelle appliquée, les COINS arrondis
/// — deux vues voisines se touchent sans trou ni recouvrement —, rien de
/// négatif.
#[test]
fn un_cadre_se_met_en_pixels_entiers() {
    use tf_app::interface::zone_de;
    use tf_render::Zone;
    let z = |x, y, largeur, hauteur| Zone {
        x,
        y,
        largeur,
        hauteur,
    };
    assert_eq!(zone_de([10.4, 20.6, 100.2, 50.5], 1.0), z(10, 21, 101, 50));
    assert_eq!(zone_de([10.4, 20.6, 100.2, 50.5], 2.0), z(21, 41, 200, 101));
    assert_eq!(
        zone_de([-3.0, -1.0, 10.0, 4.0], 1.0),
        z(0, 0, 7, 3),
        "rien de négatif"
    );
    let (a, b) = (
        zone_de([0.0, 0.0, 50.5, 10.0], 1.0),
        zone_de([50.5, 0.0, 49.5, 10.0], 1.0),
    );
    assert_eq!(a.x + a.largeur, b.x, "voisines, elles se touchent");
    assert_eq!(b.x + b.largeur, 100);
    assert_eq!(zone_de([5.0, 5.0, 0.0, 0.0], 1.0), z(5, 5, 0, 0));
}

/// **La vue sous la souris** : dans son cadre et rien d'egui au-dessus — pas
/// une fenêtre d'outils, pas la colonne de bascules posée sur elle.
#[test]
fn la_vue_sous_la_souris_est_celle_dont_on_voit_la_scene() {
    use tf_app::interface::vue_sous_la_souris;
    let ctx = egui::Context::default();
    let entree = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        ..Default::default()
    };
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let id = e.ouvrir_une_vue(false).unwrap();
    for _ in 0..2 {
        let _ = ctx.run(entree(), |ctx| tf_app::interface::dessiner(ctx, &mut e));
    }
    let r = |v: u32| {
        let c = e.cadres_des_vues.iter().find(|(x, _)| *x == v).unwrap().1;
        tf_app::interface::rect_de(c)
    };
    let (principale, seconde) = (r(VUE_PRINCIPALE), r(id));
    assert_eq!(
        vue_sous_la_souris(&ctx, &e, principale.center()),
        Some(VUE_PRINCIPALE)
    );
    assert_eq!(vue_sous_la_souris(&ctx, &e, seconde.center()), Some(id));
    assert_eq!(
        vue_sous_la_souris(&ctx, &e, egui::pos2(20.0, 100.0)),
        None,
        "la fenêtre des outils"
    );
    let colonne = egui::AreaState::load(&ctx, egui::Id::new("colonne de la vue"))
        .expect("la colonne de la vue active")
        .rect();
    assert!(principale.contains(colonne.center()), "témoin : sur la vue");
    assert_eq!(
        vue_sous_la_souris(&ctx, &e, colonne.center()),
        None,
        "la colonne de bascules couvre la scène"
    );
}

/// **Un reste de quart de tour appartient à SA vue** : glisser à mi-chemin
/// d'un quart en élévation, passer à une autre vue, glisser encore à
/// mi-chemin — rien ne tourne : le reste de la première ne pousse pas la
/// seconde.
#[test]
fn un_reste_de_quart_de_tour_ne_passe_pas_d_une_vue_a_l_autre() {
    use tf_app::etat::{VueElevation, SEUIL_QUART_DE_TOUR};
    use tf_world::selection::Direction;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.en_elevation = VueElevation::nouvelle([3.0, 66.0, -2.0], 16.0, Direction::MoinsZ);
    let id = e.ouvrir_une_vue(false).unwrap();
    let un_peu = SEUIL_QUART_DE_TOUR * 0.6;
    e.tourner_vue(un_peu, 0.0);
    let avant = e.regard();
    assert!(e.activer_vue(id));
    let la_seconde = e.regard();
    e.tourner_vue(un_peu, 0.0);
    assert_eq!(e.regard(), la_seconde, "la seconde n'a pas tourné");
    e.activer_vue(VUE_PRINCIPALE);
    assert_eq!(e.regard(), avant);
    // Témoin : deux fois un peu DANS la même vue font bien un quart.
    e.tourner_vue(un_peu, 0.0);
    e.tourner_vue(un_peu, 0.0);
    assert_ne!(e.regard(), avant, "témoin : le seuil est franchi");
}

/// **Un trait de pinceau en cours garde sa vue.**
#[test]
fn un_trait_en_cours_garde_sa_vue() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.vise.case = Some(tf_world::coords::BlockPos::new(3, 4, 5));
    e.vise.sur_le_plan = false;
    assert!(e.commencer_trait(
        tf_app::gestes::But::Peinture {
            bloc: "minecraft:stone".into()
        },
        false
    ));
    assert!(!e.peut_changer_de_vue());
}

/// Une étoile refusée au plafond ne demande pas d'écrire : rien n'a changé.
#[test]
fn une_etoile_refusee_n_ecrit_rien() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    for k in 0..tf_app::palettes::FAVORIS_MAX {
        e.palettes.basculer_favori(&format!("minefield:b{k}"));
    }
    e.basculer_favori("minecraft:stone");
    assert!(!e.palettes_a_ecrire, "{}", e.message);
    assert!(e.message.contains("au plus"), "{}", e.message);
}

/// **Un bloc du serveur se montre par son nom français**, celui du site : le
/// Bloc actif le titre et dit sa catégorie ; sa tuile du catalogue, sans
/// icône (aucun pack ici), porte ses initiales ; le choix du rayon le range,
/// et hors de son rayon il n'est plus montré. Le témoin : la pierre, sans
/// fiche, garde son nom court.
#[test]
fn un_bloc_du_serveur_se_montre_par_son_nom_francais() {
    use tf_app::nuancier::{Nuancier, Rayon};
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.nuancier = Nuancier::new(["minecraft:stone", "minefield:inkwell_with_feather"]);
    e.nuancier.decrire([(
        "minefield:inkwell_with_feather",
        "Encrier avec plume",
        "Alchimie",
    )]);
    let m = e.mode;
    e.disposition.montrer(m, Fenetre::Catalogue);
    e.disposition.montrer(m, Fenetre::BlocActif);
    e.bloc_tirage = "minefield:inkwell_with_feather".into();
    let t = textes(&mut e, 1400.0);
    let ligne = |t: &str, a: &str| t.lines().any(|l| l == a);
    let compte = |t: &str, a: &str| t.lines().filter(|l| *l == a).count();
    assert!(
        ligne(&t, "Encrier avec plume"),
        "le Bloc actif le nomme : {t}"
    );
    assert!(ligne(&t, "Alchimie"), "et dit sa catégorie : {t}");
    // Ses initiales DEUX fois : sa tuile du catalogue, et le carré du Bloc
    // actif — aucun pack ne le dessine ici.
    assert_eq!(compte(&t, "EP"), 2, "{t}");
    assert_eq!(
        compte(&t, "St"),
        1,
        "témoin : la pierre, par son nom court : {t}"
    );
    assert!(ligne(&t, "Tous les blocs"), "le rayon choisi : {t}");
    e.rayon_catalogue = Rayon::Minecraft;
    let t = textes(&mut e, 1400.0);
    assert_eq!(
        compte(&t, "EP"),
        1,
        "hors de son rayon, plus de tuile : {t}"
    );
    assert_eq!(compte(&t, "St"), 1, "{t}");
    e.rayon_catalogue = Rayon::Categorie("Alchimie".into());
    let t = textes(&mut e, 1400.0);
    assert_eq!((compte(&t, "EP"), compte(&t, "St")), (2, 0), "{t}");
    e.rayon_catalogue = Rayon::Categorie("Rien".into());
    let t = textes(&mut e, 1400.0);
    assert!(ligne(&t, "ce rayon est vide"), "{t}");
    e.bloc_tirage = "minecraft:stone".into();
    let t = textes(&mut e, 1400.0);
    assert!(ligne(&t, "stone"), "sans fiche, le nom court : {t}");
    assert_eq!(compte(&t, "Encrier avec plume"), 0, "{t}");
    // « Sous le curseur » le nomme aussi, et ne montre plus l'identifiant.
    e.vise.case = Some(tf_world::coords::BlockPos::new(0, 0, 0));
    e.bloc_vise = Some("minefield:inkwell_with_feather".into());
    let t = textes(&mut e, 1400.0);
    assert_eq!(compte(&t, "Encrier avec plume"), 1, "{t}");
    assert_eq!(compte(&t, "minefield:inkwell_with_feather"), 0, "{t}");
    // Le témoin : un bloc sans nom y montre son identifiant — une fois de
    // plus que le Bloc actif, qui tient déjà la pierre.
    let avant = compte(&t, "minecraft:stone");
    e.bloc_vise = Some("minecraft:stone".into());
    let t = textes(&mut e, 1400.0);
    assert_eq!(compte(&t, "minecraft:stone"), avant + 1, "{t}");
    // Avec son ICÔNE — le pack du serveur est là —, plus d'initiales : la
    // tuile et le Bloc actif montrent l'icône.
    e.vignettes = tf_app::vignettes::Vignettes::depuis(
        [(
            "minefield:inkwell_with_feather".to_string(),
            tf_assets::vignette::Vignette {
                cote: 32,
                rgba: vec![200; 32 * 32 * 4],
            },
        )]
        .into(),
    );
    e.rayon_catalogue = Rayon::Tout;
    e.bloc_tirage = "minefield:inkwell_with_feather".into();
    let t = textes(&mut e, 1400.0);
    assert_eq!(compte(&t, "EP"), 0, "{t}");
    assert_eq!(
        compte(&t, "St"),
        1,
        "témoin : la pierre n'a toujours pas d'icône : {t}"
    );
}
