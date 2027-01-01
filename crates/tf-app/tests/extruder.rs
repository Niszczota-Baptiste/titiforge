//! **L'outil Extruder : la face sous le curseur, le geste, la commande — et la
//! jonction jusqu'au monde.**
//!
//! Les premiers essais tiennent l'état seul, sur un monde écrit en une ligne
//! de prédicat ; le dernier fait tout le trajet : la face lue sur la SCÈNE,
//! la commande construite par l'état, écrite par le fil moteur, relue par la
//! scène.

mod commun;

use std::cell::Cell;
use std::time::{Duration, Instant};

use commun::Jetable;
use tf_app::etat::{Etat, ExtrusionEnCours, Outil, Reaction};
use tf_app::gestes::Touche;
use tf_app::moteur::{Commande, Moteur, Reponse};
use tf_app::scene::Ouvert;
use tf_ops::catalogue::{Params, Valeur};
use tf_ops::extrusion::{face, Face};
use tf_ops::Forme;
use tf_render::controles::Mode;
use tf_render::Camera;
use tf_world::coords::{BBox, BlockPos};
use tf_world::journal::Journal;
use tf_world::selection::Direction;

const CENTRE: [f32; 2] = [0.0, 0.0];

/// Un mur de 8 × 8 en x = 10, et rien d'autre.
fn mur(c: [i32; 3]) -> bool {
    c[0] == 10 && (0..8).contains(&c[1]) && (0..8).contains(&c[2])
}

/// La face d'un monde-prédicat, comme la scène la lirait.
fn lire(c: BlockPos, d: Direction, limite: u64) -> Face {
    let plein = |p: BlockPos| mur([p.x, p.y, p.z]);
    face(c, d, &plein, &|p| !plein(p), limite)
}

/// L'œil à l'ouest du mur, regardant plein est, au milieu de sa hauteur.
fn camera_face_au_mur() -> Camera {
    Camera {
        oeil: [0.5, 4.5, 4.5],
        cible: [1.5, 4.5, 4.5],
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    }
}

/// Une vue de CÔTÉ, depuis le sud loin dehors, qui regarde x = 7 : la droite
/// du geste (l'axe X, par le point attrapé) y est vue de travers, et le
/// point de cette droite le plus proche du rayon est à x = 7 — trois blocs à
/// l'ouest du plan de la face, qui est en x = 10.
fn vue_de_cote() -> Camera {
    Camera {
        oeil: [7.0, 4.5, -40.0],
        cible: [7.0, 4.5, 4.5],
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    }
}

fn etat_qui_survole() -> Etat {
    let mut e = Etat::cadre([0.0, 0.0, 0.0], [32.0, 32.0, 32.0], 1.0);
    e.choisir_outil(Outil::Extruder);
    e.relever_vise(&camera_face_au_mur(), 1.0, Some(CENTRE), 64.0, &mur);
    e.relever_face(1, |c, d, r| lire(c, d, r.limite));
    e
}

fn params_de(c: &Commande) -> (&'static str, Direction, i64, BBox, Forme) {
    let Commande::Appliquer {
        op,
        params,
        sel,
        forme,
        ..
    } = c
    else {
        panic!("une opération était attendue : {c:?}");
    };
    let Some(Valeur::Direction(d)) = params.get("direction") else {
        panic!("pas de direction");
    };
    let Some(Valeur::Entier(n)) = params.get("couches") else {
        panic!("pas de couches");
    };
    (op, *d, *n, *sel, forme.clone())
}

// ── la face survolée ────────────────────────────────────────────────────────

#[test]
fn la_face_visee_est_celle_qui_regarde_l_oeil() {
    let e = etat_qui_survole();
    assert_eq!(e.vise.case, Some(BlockPos::new(10, 4, 4)));
    assert_eq!(e.sortie_visee(), Some(Direction::MoinsX));
    let f = e.face_survolee.as_ref().expect("une face sous le curseur");
    assert_eq!(f.sortie, Direction::MoinsX);
    assert_eq!(f.cases.len(), 64, "le mur entier, vu de l'ouest");
    assert!(!f.tronquee);
    assert!(f.contour.is_some(), "un mur de 64 cases se dessine");
    assert_eq!(
        f.cases.bornes(),
        Some(BBox::new(BlockPos::new(10, 0, 0), BlockPos::new(10, 7, 7)))
    );
}

/// **Hors de l'outil, rien n'est relu** — et le plan de référence n'est pas
/// une face.
#[test]
fn hors_de_l_outil_ou_sur_le_plan_il_n_y_a_pas_de_face() {
    let mut e = etat_qui_survole();
    e.choisir_outil(Outil::Poser);
    let appels = Cell::new(0);
    e.relever_face(1, |c, d, r| {
        appels.set(appels.get() + 1);
        lire(c, d, r.limite)
    });
    assert!(e.face_survolee.is_none());
    assert_eq!(appels.get(), 0, "un autre outil ne paie pas la lecture");

    let mut e = Etat::cadre([0.0, 0.0, 0.0], [32.0, 32.0, 32.0], 1.0);
    e.choisir_mode(Mode::Conception);
    e.choisir_outil(Outil::Extruder);
    e.plan.actif = true;
    e.plan.y = 0;
    // Regarder vers le bas, dans le vide : c'est le plan qui arrête le rayon.
    let vers_le_bas = Camera {
        oeil: [30.5, 6.5, 30.5],
        cible: [30.5, 0.0, 31.0],
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    };
    e.relever_vise(&vers_le_bas, 1.0, Some(CENTRE), 64.0, &mur);
    assert!(e.vise.sur_le_plan, "la prémisse : le rayon touche le plan");
    e.relever_face(1, |c, d, r| lire(c, d, r.limite));
    assert!(e.face_survolee.is_none());
    assert_eq!(e.sortie_visee(), None);
}

/// **La face se garde tant qu'elle est vraie** : même version de la scène,
/// même réglage, le curseur dessus. Elle se relit dès que l'un des trois
/// change — et pas avant, sinon cent mille cases se reliraient à chaque
/// image.
#[test]
fn la_face_ne_se_relit_que_quand_elle_peut_avoir_change() {
    let mut e = etat_qui_survole();
    let appels = Cell::new(0);
    let relire = |e: &mut Etat, version: u64| {
        e.relever_face(version, |c, d, r| {
            appels.set(appels.get() + 1);
            lire(c, d, r.limite)
        })
    };
    relire(&mut e, 1);
    assert_eq!(appels.get(), 0, "même version, même case : rien à relire");

    // Le curseur glisse sur une AUTRE case du même mur.
    let ailleurs = Camera {
        oeil: [0.5, 2.5, 6.5],
        cible: [1.5, 2.5, 6.5],
        ..camera_face_au_mur()
    };
    e.relever_vise(&ailleurs, 1.0, Some(CENTRE), 64.0, &mur);
    assert_eq!(e.vise.case, Some(BlockPos::new(10, 2, 6)));
    relire(&mut e, 1);
    assert_eq!(appels.get(), 0, "toujours la même face");

    relire(&mut e, 2);
    assert_eq!(
        appels.get(),
        1,
        "la scène a changé : la face peut être fausse"
    );

    e.reglage_extrusion.limite = 10;
    relire(&mut e, 2);
    assert_eq!(appels.get(), 2, "un autre réglage, une autre face");
    let f = e.face_survolee.as_ref().unwrap();
    assert_eq!(f.cases.len(), 10);
    assert!(f.tronquee, "la limite a coupé, et la face le dit");

    // **Pendant le geste, la face ne suit pas la souris** : c'est elle qu'on
    // pousse, et la relire coûterait sa lecture à chaque image.
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    assert!(e.extrusion.is_some());
    relire(&mut e, 3);
    assert_eq!(appels.get(), 2, "une face en main ne se relit pas");
}

/// **La même case, une autre face** : le haut du mur après son flanc. La
/// face gardée contient encore la case — c'est sa SORTIE qui la rend fausse.
#[test]
fn la_meme_case_vue_d_un_autre_cote_relit_la_face() {
    let mut e = Etat::cadre([0.0, 0.0, 0.0], [32.0, 32.0, 32.0], 1.0);
    e.choisir_mode(Mode::Conception);
    e.choisir_outil(Outil::Extruder);
    let flanc = Camera {
        oeil: [0.5, 7.5, 4.5],
        cible: [1.5, 7.5, 4.5],
        ..camera_face_au_mur()
    };
    e.relever_vise(&flanc, 1.0, Some(CENTRE), 64.0, &mur);
    assert_eq!(e.vise.case, Some(BlockPos::new(10, 7, 4)));
    e.relever_face(1, |c, d, r| lire(c, d, r.limite));
    assert_eq!(e.face_survolee.as_ref().unwrap().cases.len(), 64);

    let dessus = Camera {
        oeil: [10.5, 20.0, 4.5],
        cible: [10.5, 0.0, 4.6],
        ..camera_face_au_mur()
    };
    e.relever_vise(&dessus, 1.0, Some(CENTRE), 64.0, &mur);
    assert_eq!(e.vise.case, Some(BlockPos::new(10, 7, 4)), "la même case");
    e.relever_face(1, |c, d, r| lire(c, d, r.limite));
    let f = e.face_survolee.as_ref().unwrap();
    assert_eq!(f.sortie, Direction::PlusY);
    assert_eq!(f.cases.len(), 8, "le haut du mur, une rangée");
}

/// Deux murs qui regardent du même côté, la même version, le même réglage :
/// passer de l'un à l'autre relit la face — elle ne contient plus la case.
#[test]
fn passer_a_un_autre_mur_relit_la_face() {
    let deux_murs = |c: [i32; 3]| {
        (0..4).contains(&c[1])
            && (0..4).contains(&c[2])
            && (c[0] == 10 || c[0] == 20)
            && !(c[0] == 20 && c[2] < 2)
    };
    let lire2 = |c: BlockPos, d: Direction, limite: u64| {
        let plein = |p: BlockPos| deux_murs([p.x, p.y, p.z]);
        face(c, d, &plein, &|p| !plein(p), limite)
    };
    let mut e = Etat::cadre([0.0, 0.0, 0.0], [32.0, 32.0, 32.0], 1.0);
    e.choisir_mode(Mode::Conception);
    e.choisir_outil(Outil::Extruder);
    let vers = |z: f32| Camera {
        oeil: [0.5, 2.5, z],
        cible: [1.5, 2.5, z],
        ..camera_face_au_mur()
    };
    e.relever_vise(&vers(1.5), 1.0, Some(CENTRE), 64.0, &deux_murs);
    e.relever_face(1, |c, d, r| lire2(c, d, r.limite));
    assert_eq!(e.face_survolee.as_ref().unwrap().cases.len(), 16);
    // L'œil passé entre les deux murs : le second, plus étroit, regarde du
    // même côté que le premier.
    let sur_le_second = Camera {
        oeil: [15.5, 2.5, 2.5],
        cible: [16.5, 2.5, 2.5],
        ..camera_face_au_mur()
    };
    e.relever_vise(&sur_le_second, 1.0, Some(CENTRE), 64.0, &deux_murs);
    assert_eq!(e.vise.case, Some(BlockPos::new(20, 2, 2)));
    e.relever_face(1, |c, d, r| lire2(c, d, r.limite));
    let f = e.face_survolee.as_ref().unwrap();
    assert!(
        f.cases.contient(BlockPos::new(20, 2, 2)),
        "la face du SECOND mur"
    );
    assert_eq!(f.cases.len(), 8);
}

// ── le geste ────────────────────────────────────────────────────────────────

#[test]
fn glisser_puis_relacher_fait_avancer_de_ce_que_montre_la_souris() {
    let mut e = etat_qui_survole();
    assert!(e
        .cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE)
        .is_none());
    let x: &ExtrusionEnCours = e.extrusion.as_ref().expect("la face est en main");
    assert!(
        (x.ancre[0] - 10.0).abs() < 1e-4,
        "l'ancre est SUR le plan de la face"
    );
    assert!(e.tirer_extrusion(&vue_de_cote(), 1.0, CENTRE));
    assert_eq!(e.extrusion.as_ref().unwrap().couches, 3);
    assert!(e.message.contains("3 couche"), "{}", e.message);

    let c = e.relacher_extrusion().expect("un geste qui a bougé part");
    let (op, d, n, sel, forme) = params_de(&c);
    assert_eq!(op, "extruder");
    assert_eq!(d, Direction::MoinsX);
    assert_eq!(n, 3);
    assert_eq!(
        sel,
        BBox::new(BlockPos::new(10, 0, 0), BlockPos::new(10, 7, 7))
    );
    let Forme::Cases(cases) = forme else {
        panic!("la FACE est la forme, pas sa boîte");
    };
    assert_eq!(cases.len(), 64);
    assert!(e.extrusion.is_none());
    assert!(e.face_survolee.is_none(), "le monde va changer : à relire");
}

/// **Une face qui n'a pas bougé reste en main** — le clic-déplacer-clic de
/// SketchUp — et des chiffres tapés décident à la place de la souris.
#[test]
fn une_face_immobile_reste_en_main_et_les_chiffres_decident() {
    let mut e = etat_qui_survole();
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    assert!(e.relacher_extrusion().is_none());
    assert!(e.extrusion.is_some(), "la face attend le second clic");
    assert!(e.message.contains("en main"), "{}", e.message);

    assert_eq!(e.touche(Touche::Chiffre(5), false, false), Reaction::Prise);
    assert!(
        !e.saisie.vide(),
        "le chiffre est une saisie, pas un raccourci"
    );
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e
        .demande
        .take()
        .expect("Entrée lâche la face au nombre tapé");
    assert_eq!(params_de(&c).2, 5);
    assert!(e.extrusion.is_none());
    assert!(e.saisie.vide());
}

/// Le nombre tapé garde le SENS du geste : une face qu'on recule, reculée.
#[test]
fn le_nombre_tape_garde_le_sens_du_geste() {
    let mut e = etat_qui_survole();
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    // Une vue qui regarde x = 12 : deux blocs DANS le mur — on recule.
    let dedans = Camera {
        oeil: [12.0, 4.5, -40.0],
        cible: [12.0, 4.5, 4.5],
        ..vue_de_cote()
    };
    assert!(e.tirer_extrusion(&dedans, 1.0, CENTRE));
    assert_eq!(e.extrusion.as_ref().unwrap().couches, -2);
    e.touche(Touche::Chiffre(1), false, false);
    assert!(e.relacher_extrusion().is_none(), "la saisie attend Entrée");
    let c = e
        .cliquer_extruder(&dedans, 1.0, CENTRE)
        .expect("un clic finit aussi, au nombre TAPÉ");
    assert_eq!(params_de(&c).2, -1);
}

/// Une souris emmenée très loin ne dépasse pas la borne du catalogue — et
/// ce que l'écran annonce est ce qui partira.
#[test]
fn un_geste_demesure_s_arrete_a_la_borne() {
    let mut e = etat_qui_survole();
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    let tres_loin = Camera {
        oeil: [-990.0, 4.5, -40.0],
        cible: [-990.0, 4.5, 4.5],
        ..vue_de_cote()
    };
    assert!(e.tirer_extrusion(&tres_loin, 1.0, CENTRE));
    let m = tf_ops::extrusion::COUCHES_MAX;
    assert_eq!(e.extrusion.as_ref().unwrap().couches, m);
    assert!(e.message.contains(&format!("{m} couche")), "{}", e.message);
    let c = e.relacher_extrusion().unwrap();
    assert_eq!(params_de(&c).2, i64::from(m));
}

/// **Le droit fait le geste rapide** : une couche de plus, Ctrl une de
/// moins — et pendant le geste, il abandonne.
#[test]
fn le_droit_avance_ou_recule_d_une_couche_ou_abandonne() {
    let mut e = etat_qui_survole();
    let c = e.clic_droit_extruder(false).expect("une couche de plus");
    assert_eq!(params_de(&c).2, 1);

    let mut e = etat_qui_survole();
    let c = e.clic_droit_extruder(true).expect("une couche de moins");
    assert_eq!(params_de(&c).2, -1);

    let mut e = etat_qui_survole();
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    assert!(e.clic_droit_extruder(false).is_none());
    assert!(e.extrusion.is_none(), "le droit abandonne le geste en main");
    assert!(e.message.contains("abandonn"), "{}", e.message);
}

#[test]
fn echap_un_autre_outil_ou_l_autre_mode_lachent_la_face() {
    let mut e = etat_qui_survole();
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    e.touche(Touche::Chiffre(4), false, false);
    assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Prise);
    assert!(e.extrusion.is_none());
    assert!(e.saisie.vide());
    assert!(e.message.contains("extrusion"), "{}", e.message);

    let mut e = etat_qui_survole();
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    e.choisir_outil(Outil::Tirer);
    assert!(e.extrusion.is_none() && e.face_survolee.is_none());

    // L'extrudeuse est au Monde : passer au Dessin la lâche.
    let mut e = etat_qui_survole();
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    e.choisir_mode(Mode::Conception);
    assert!(e.extrusion.is_none());
}

/// Un clic dans le vide n'attrape rien — et le dit.
#[test]
fn un_clic_sans_face_n_attrape_rien() {
    let mut e = Etat::cadre([0.0, 0.0, 0.0], [32.0, 32.0, 32.0], 1.0);
    e.choisir_mode(Mode::Conception);
    e.choisir_outil(Outil::Extruder);
    assert!(e
        .cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE)
        .is_none());
    assert!(e.extrusion.is_none());
    assert!(e.message.contains("aucune face"), "{}", e.message);
    assert!(e.clic_droit_extruder(false).is_none());
}

/// La lettre X choisit l'outil — et passe au Monde, son mode, la main le
/// tenant.
#[test]
fn x_choisit_l_extrudeuse() {
    let mut e = Etat::cadre([0.0, 0.0, 0.0], [32.0, 32.0, 32.0], 1.0);
    e.choisir_mode(Mode::Conception);
    assert_eq!(e.touche(Touche::Lettre('x'), false, false), Reaction::Prise);
    assert_eq!(e.outil_en_main(), Some(Outil::Extruder));
    assert_eq!(e.mode, Mode::Edition);
}

// ── la jonction ─────────────────────────────────────────────────────────────

fn attendre(m: &mut Moteur) -> Reponse {
    let debut = Instant::now();
    loop {
        if let Some(r) = m.recevoir().into_iter().next() {
            return r;
        }
        assert!(debut.elapsed() < Duration::from_secs(60), "pas de réponse");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn poser(m: &mut Moteur, bloc: &str, b: BBox) -> Reponse {
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte(bloc));
    assert!(m.envoyer(Commande::Appliquer {
        op: "poser",
        params,
        sel: b,
        forme: Forme::Boite,
        compter: false,
        seed: 0,
    }));
    let r = attendre(m);
    assert!(!r.echoue(), "{}", r.texte());
    r
}

fn ouvrir_un_monde(etiquette: &str) -> (Jetable, Jetable, Ouvert, Moteur) {
    let codex = Jetable::neuf(&format!("codex-{etiquette}"));
    let pack = commun::codex(codex.chemin(), &["glowstone"]);
    let save = Jetable::neuf(&format!("monde-{etiquette}"));
    let dir = save.chemin().to_path_buf();
    std::fs::create_dir_all(dir.join("region")).unwrap();
    std::fs::write(
        dir.join("region/r.0.0.mca"),
        tf_bench::region(&tf_bench::Terrain::petite()),
    )
    .unwrap();
    std::fs::write(dir.join("level.dat"), []).unwrap();
    let ouvert = Ouvert::ouvrir(&pack, Some(dir.to_str().unwrap()), [0, 0, 1, 1])
        .expect("le monde doit s'ouvrir");
    let moteur = Moteur::lancer(
        ouvert.staging.clone().unwrap(),
        tf_world::Dimension::Overworld,
        Journal::new(),
        Some(dir),
    );
    (codex, save, ouvert, moteur)
}

/// **Les trois critères, lus sur la scène** : un sol de chêne couché dans
/// deux sens, bordé de glowstone. « Même état » ne prend qu'un sens, « même
/// bloc » les deux, « tout sauf l'air » le sol entier.
#[test]
fn le_critere_decide_ce_qui_fait_la_face_sur_la_scene() {
    let (_c, _s, mut ouvert, mut moteur) = ouvrir_un_monde("criteres");
    let b = |x0: i32, x1: i32, y0: i32, y1: i32| {
        BBox::new(BlockPos::new(x0, y0, 8), BlockPos::new(x1, y1, 15))
    };
    for (bloc, boite) in [
        ("minecraft:air", b(8, 15, -39, -35)),
        ("minecraft:oak_log[axis=x]", b(8, 11, -40, -40)),
        ("minecraft:oak_log[axis=z]", b(12, 13, -40, -40)),
        ("minecraft:glowstone", b(14, 15, -40, -40)),
    ] {
        let r = poser(&mut moteur, bloc, boite);
        ouvert.remailler(r.bornes()).unwrap();
    }
    let n = |critere| {
        ouvert
            .monde
            .face(
                BlockPos::new(9, -40, 11),
                Direction::PlusY,
                critere,
                100_000,
            )
            .cases
            .len()
    };
    assert_eq!(
        n(tf_ops::Critere::MemeEtat),
        32,
        "le chêne couché en x seul"
    );
    assert_eq!(
        n(tf_ops::Critere::MemeBloc),
        48,
        "le chêne, dans ses deux sens"
    );
    assert_eq!(n(tf_ops::Critere::ToutSaufAir), 64, "le sol entier");
    moteur.arreter();
}

/// **Tout le trajet** : un sol de glowstone au fond d'une poche d'air ; la
/// face lue sur la SCÈNE est le sol entier et rien du terrain autour ; la
/// commande que l'état en tire, écrite par le fil, fait monter le sol de
/// deux couches — et la scène relue le montre, le terrain intact.
#[test]
fn la_face_lue_sur_la_scene_avance_dans_le_monde() {
    let (_codex, _save, mut ouvert, mut moteur) = ouvrir_un_monde("extruder");
    let poche = BBox::new(BlockPos::new(8, -39, 8), BlockPos::new(15, -35, 15));
    let sol = BBox::new(BlockPos::new(8, -40, 8), BlockPos::new(15, -40, 15));
    let r = poser(&mut moteur, "minecraft:air", poche);
    ouvert.remailler(r.bornes()).unwrap();
    let r = poser(&mut moteur, "minecraft:glowstone", sol);
    ouvert.remailler(r.bornes()).unwrap();

    // La face, lue sur la scène : le sol entier, rien d'autre.
    let v = ouvert.monde.version();
    let f = ouvert.monde.face(
        BlockPos::new(11, -40, 11),
        Direction::PlusY,
        tf_ops::Critere::MemeBloc,
        100_000,
    );
    assert_eq!(f.cases.len(), 64, "le sol de 8 × 8, et rien du terrain");
    assert!(!f.tronquee);
    // Vue de dessous, la face n'est pas exposée : elle est collée au terrain.
    let cachee = ouvert.monde.face(
        BlockPos::new(11, -40, 11),
        Direction::MoinsY,
        tf_ops::Critere::MemeBloc,
        100_000,
    );
    assert!(cachee.cases.is_empty(), "une face cachée ne se pousse pas");

    // L'état construit la commande depuis cette face.
    let mut e = Etat::cadre([0.0, -64.0, 0.0], [32.0, 0.0, 32.0], 1.0);
    e.choisir_mode(Mode::Conception);
    e.choisir_outil(Outil::Extruder);
    let du_dessus = Camera {
        oeil: [11.5, -36.0, 11.5],
        cible: [11.5, -50.0, 11.6],
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    };
    e.relever_vise(&du_dessus, 1.0, Some(CENTRE), 64.0, &ouvert.monde.solide());
    assert_eq!(e.vise.case, Some(BlockPos::new(11, -40, 11)));
    e.relever_face(v, |c, d, r| ouvert.monde.face(c, d, r.critere, r.limite));
    let face = e.face_survolee.clone().expect("le sol est sous le curseur");
    assert_eq!(face.sortie, Direction::PlusY);
    assert_eq!(face.cases.len(), 64);
    let c = e.demande_extrusion(&face, 2).unwrap();

    assert!(moteur.envoyer(c));
    let r = attendre(&mut moteur);
    assert!(!r.echoue(), "{}", r.texte());
    ouvert.remailler(r.bornes()).unwrap();
    assert_ne!(
        ouvert.monde.version(),
        v,
        "la scène a changé : la face se relira"
    );
    for x in 8..=15 {
        for z in 8..=15 {
            assert_eq!(ouvert.monde.etat_en(x, -39, z), "minecraft:glowstone");
            assert_eq!(ouvert.monde.etat_en(x, -38, z), "minecraft:glowstone");
            assert_eq!(
                ouvert.monde.etat_en(x, -37, z),
                "minecraft:air",
                "deux couches"
            );
        }
    }
    // Le terrain autour de la poche n'a pas bougé.
    assert_ne!(ouvert.monde.etat_en(7, -39, 11), "minecraft:glowstone");
    assert_ne!(ouvert.monde.etat_en(16, -38, 11), "minecraft:glowstone");

    // Et UN Ctrl+Z la défait entière.
    assert!(moteur.envoyer(Commande::Annuler));
    let r = attendre(&mut moteur);
    assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");
    ouvert.remailler(r.bornes()).unwrap();
    for x in 8..=15 {
        assert_eq!(ouvert.monde.etat_en(x, -39, 11), "minecraft:air");
    }
    moteur.arreter();
}

/// **Une face extrudée en main garde SA vue** — même règle que le tirage.
#[test]
fn une_extrusion_en_main_garde_sa_vue() {
    let mut e = etat_qui_survole();
    assert!(e.peut_changer_de_vue(), "témoin");
    e.cliquer_extruder(&camera_face_au_mur(), 1.0, CENTRE);
    assert!(e.extrusion.is_some());
    assert!(!e.peut_changer_de_vue());
}
