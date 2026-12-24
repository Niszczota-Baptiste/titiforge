//! **L'habit se lit, sur chaque thème.**
//!
//! Une couleur d'interface se juge à ce qu'on VOIT, pas à ce qu'on a écrit :
//! les panneaux sont translucides et se posent sur la scène, qui peut être
//! un ciel clair ou un souterrain noir. Chaque texte est donc mesuré sur le
//! fond COMPOSÉ, dans les deux cas extrêmes, à la règle du texte courant de
//! WCAG — 4,5:1. C'est la règle que le site tient pour ses accents
//! (`inkOn`), reprise telle quelle.

use egui::{Color32, FontFamily};
use tf_app::habit::{self, composer, contraste, Theme};

/// Les deux extrêmes de ce qu'il y a derrière un panneau.
const DERRIERE: [Color32; 2] = [Color32::WHITE, Color32::BLACK];

#[test]
fn le_contraste_se_mesure_comme_wcag() {
    assert!((contraste(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    assert!((contraste(Color32::WHITE, Color32::BLACK) - 21.0).abs() < 0.01);
    let gris = Color32::from_rgb(0x77, 0x77, 0x77);
    assert!((contraste(gris, gris) - 1.0).abs() < 1e-6);
    // Le gris de référence de WCAG : #777 sur blanc vaut 4,48:1, juste sous
    // le seuil — c'est le contre-exemple que tout le monde cite.
    let c = contraste(gris, Color32::WHITE);
    assert!((c - 4.48).abs() < 0.01, "{c}");
}

#[test]
fn composer_pose_un_voile_sur_son_fond() {
    let voile = Color32::from_rgba_unmultiplied(255, 0, 0, 128);
    let vu = composer(voile, Color32::BLACK);
    assert_eq!(vu, Color32::from_rgb(128, 0, 0));
    assert_eq!(
        composer(Color32::from_rgb(1, 2, 3), Color32::WHITE),
        Color32::from_rgb(1, 2, 3)
    );
    assert_eq!(
        composer(Color32::TRANSPARENT, Color32::WHITE),
        Color32::WHITE
    );
}

/// **Chaque texte se lit, partout où il se pose** : sur un panneau, sur une
/// carte dans ce panneau, sur un élément choisi — devant une scène blanche
/// comme devant une scène noire.
#[test]
fn chaque_texte_tient_quatre_et_demi_sur_chaque_fond() {
    for theme in Theme::TOUS {
        let p = theme.palette();
        for derriere in DERRIERE {
            let panneau = composer(p.panneau, derriere);
            let carte = composer(p.carte, panneau);
            let choisi = composer(p.voile(60), carte);
            for (fond, nom_fond) in [(panneau, "panneau"), (carte, "carte")] {
                for (texte, nom) in [
                    (p.texte, "texte"),
                    (p.texte_2, "texte_2"),
                    (p.texte_3, "texte_3"),
                    (p.ok, "ok"),
                    (p.attention, "attention"),
                    (p.erreur, "erreur"),
                ] {
                    let c = contraste(texte, fond);
                    assert!(
                        c >= 4.5,
                        "{theme:?} : {nom} sur {nom_fond} (scène {derriere:?}) = {c:.2}:1"
                    );
                }
            }
            let c = contraste(p.texte, choisi);
            assert!(c >= 4.5, "{theme:?} : texte d'un élément choisi = {c:.2}:1");
            // Une icône n'est pas du texte courant : 3:1, la règle des
            // éléments graphiques.
            let c = contraste(p.accent, panneau);
            assert!(c >= 3.0, "{theme:?} : accent sur panneau = {c:.2}:1");
        }
        // Le bouton principal : son texte sur l'accent PLEIN.
        let c = contraste(p.sur_accent, p.accent_plein);
        assert!(c >= 4.5, "{theme:?} : bouton principal = {c:.2}:1");
    }
}

/// Une couleur dit ce qu'elle VEUT DIRE : trois sens, trois couleurs, et un
/// accent qu'on ne confond pas avec le texte.
#[test]
fn les_couleurs_de_sens_ne_se_confondent_pas() {
    for theme in Theme::TOUS {
        let p = theme.palette();
        let sens = [p.ok, p.attention, p.erreur, p.accent, p.texte];
        for (i, a) in sens.iter().enumerate() {
            for b in &sens[i + 1..] {
                assert_ne!(a, b, "{theme:?}");
            }
        }
    }
    assert_ne!(Theme::Nuit.palette(), Theme::Graphite.palette());
}

/// **Les icônes passent DEVANT le texte**, dans chaque famille. Pretendard a
/// des glyphes dans la zone privée d'Unicode, aux codes mêmes des icônes :
/// derrière elle, « refaire » se dessinait « ő ». Et nos polices passent
/// devant celles d'egui, qui ne restent qu'en repli.
#[test]
fn les_icones_passent_devant_le_texte() {
    let f = habit::polices();
    for famille in [
        FontFamily::Proportional,
        FontFamily::Monospace,
        FontFamily::Name(habit::TITRE.into()),
    ] {
        let noms = &f.families[&famille];
        let rang = |n: &str| noms.iter().position(|x| x == n);
        assert_eq!(rang("phosphor"), Some(0), "{famille:?} : {noms:?}");
        let pretendard = rang("pretendard").expect("Pretendard dans chaque famille");
        let egui = rang("Ubuntu-Light").expect("les polices d'egui en repli");
        assert!(pretendard < egui, "{famille:?} : {noms:?}");
    }
    assert_eq!(
        f.families[&FontFamily::Name(habit::TITRE.into())][1],
        "pretendard-demi",
        "un titre est en demi-gras"
    );
    assert_eq!(f.families[&FontFamily::Monospace][1], "space-mono");
}

fn une_image(ctx: &egui::Context, theme: Theme) {
    let _ = ctx.run(egui::RawInput::default(), |ctx| habit::suivre(ctx, theme));
}

/// **Le style suit le thème choisi**, et seulement quand il change — sans
/// toucher à ce que l'hôte a réglé lui-même, la durée des animations (des
/// plis et du défilement) que la capture met à zéro.
#[test]
fn le_style_suit_le_theme_sans_toucher_aux_animations() {
    let ctx = egui::Context::default();
    habit::installer(&ctx, Theme::Nuit);
    let sans_defilement = egui::style::ScrollAnimation::none();
    ctx.style_mut(|s| {
        s.animation_time = 0.0;
        s.scroll_animation = sans_defilement;
    });
    une_image(&ctx, Theme::Nuit);
    assert_eq!(
        ctx.style().visuals.panel_fill,
        Theme::Nuit.palette().panneau
    );
    assert_eq!(habit::palette_de(&ctx), Theme::Nuit.palette());

    une_image(&ctx, Theme::Graphite);
    assert_eq!(
        ctx.style().visuals.panel_fill,
        Theme::Graphite.palette().panneau
    );
    assert_eq!(habit::palette_de(&ctx), Theme::Graphite.palette());
    assert_eq!(ctx.style().animation_time, 0.0, "l'hôte l'avait réglée");
    assert_eq!(
        ctx.style().scroll_animation,
        sans_defilement,
        "le défilement aussi"
    );

    // Un réglage d'hôte posé APRÈS : le même thème ne le repose pas.
    ctx.style_mut(|s| s.visuals.panel_fill = Color32::RED);
    une_image(&ctx, Theme::Graphite);
    assert_eq!(
        ctx.style().visuals.panel_fill,
        Color32::RED,
        "rien n'a changé"
    );
}

/// **Sur un contexte que personne n'a habillé**, l'interface ne tombe pas :
/// les titres restent dans la famille du texte, nos polices se posent, et
/// elles prennent la main à l'image suivante.
#[test]
fn les_polices_se_posent_d_elles_memes_et_prennent_la_main_a_l_image_suivante() {
    let ctx = egui::Context::default();
    let mut actives = Vec::new();
    let mut titres = Vec::new();
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            habit::suivre(ctx, Theme::Nuit);
            actives.push(habit::polices_actives(ctx));
            titres.push(habit::famille_titre(ctx));
            // Ce qu'une fenêtre dessine : un titre, au style « Heading ».
            let titre = egui::TextStyle::Heading.resolve(&ctx.style());
            ctx.fonts(|f| f.has_glyph(&titre, 'A'));
        });
    }
    assert_eq!(actives, [false, true]);
    assert_eq!(
        titres,
        [
            FontFamily::Proportional,
            FontFamily::Name(habit::TITRE.into())
        ]
    );
    assert_eq!(
        egui::TextStyle::Heading.resolve(&ctx.style()).family,
        FontFamily::Name(habit::TITRE.into()),
        "le style a suivi les polices"
    );
}

/// **Graphite est le défaut**, et le premier du menu : la consigne a tranché
/// — « part sur l'interface style Apple moderne pro ». Un contexte que
/// personne n'a habillé le prend aussi.
#[test]
fn graphite_est_le_defaut_et_le_premier_du_menu() {
    assert_eq!(Theme::default(), Theme::Graphite);
    assert_eq!(Theme::TOUS[0], Theme::default(), "le défaut ouvre le menu");
    let ctx = egui::Context::default();
    assert_eq!(habit::theme_de(&ctx), Theme::Graphite);
    assert_eq!(habit::palette_de(&ctx), Theme::Graphite.palette());
    assert_eq!(habit::allure_de(&ctx), Theme::Graphite.allure());
}

/// **Un thème se nomme**, en minuscules ou non — et un mot inconnu se
/// REFUSE : retomber en silence sur un thème quelconque ferait croire
/// qu'une faute de frappe a été comprise.
#[test]
fn un_theme_se_nomme_et_un_mot_inconnu_se_refuse() {
    for t in Theme::TOUS {
        // Exhaustif : un thème de plus devra dire le mot qui le nomme.
        let mot = match t {
            Theme::Graphite => "graphite",
            Theme::Nuit => "nuit",
        };
        assert_eq!(Theme::depuis_nom(mot), Some(t));
        assert_eq!(Theme::depuis_nom(&mot.to_uppercase()), Some(t));
    }
    assert_eq!(Theme::depuis_nom("Apple"), Some(Theme::Graphite));
    assert_eq!(Theme::depuis_nom(" site "), Some(Theme::Nuit));
    for inconnu in ["", "graphit", "nuits", "clair"] {
        assert_eq!(Theme::depuis_nom(inconnu), None, "« {inconnu} »");
    }
}

/// **L'allure tient ses règles.** Un contrôle n'est jamais plus rond que ce
/// qui le contient. Et le texte TIENT dans son contrôle : sinon egui grandit
/// le bouton au-delà de la hauteur des champs, et une rangée de boutons ne
/// s'aligne plus sur ses champs — mesuré avec NOS polices, pas estimé.
#[test]
fn l_allure_tient_ses_regles() {
    let ctx = egui::Context::default();
    habit::installer(&ctx, Theme::default());
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    assert!(habit::polices_actives(&ctx));
    for theme in Theme::TOUS {
        let a = theme.allure();
        assert!(a.rayon <= a.rayon_menu, "{theme:?} : contrôle et menu");
        assert!(a.rayon <= a.rayon_carte, "{theme:?} : contrôle et carte");
        assert!(
            a.rayon_carte <= a.rayon_fenetre,
            "{theme:?} : carte et fenêtre"
        );
        let ligne = ctx.fonts(|f| f.row_height(&egui::FontId::proportional(a.corps)));
        let bouton = ligne + 2.0 * a.marge_bouton[1];
        assert!(
            bouton <= a.controle,
            "{theme:?} : un bouton fait {bouton} pour des contrôles de {}",
            a.controle
        );
        // Le style porte l'allure — pas une seconde table à tenir juste.
        let s = habit::style(theme);
        assert_eq!(s.spacing.interact_size.y, a.controle);
        assert_eq!(
            s.visuals.widgets.inactive.rounding,
            egui::Rounding::same(a.rayon)
        );
        assert_eq!(
            s.visuals.window_rounding,
            egui::Rounding::same(a.rayon_fenetre)
        );
    }
    // Les deux thèmes ne se distinguent pas que par leurs couleurs.
    assert_ne!(Theme::Graphite.allure(), Theme::Nuit.allure());
}
