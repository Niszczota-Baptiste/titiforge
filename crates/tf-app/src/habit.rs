//! **L'habit de la coque** : couleurs, polices, formes. Rien ici ne décide ;
//! tout ici fait qu'elle se lit comme l'éditeur qu'elle prend pour base —
//! Axiom, le thème par défaut, la direction donnée : « prend en base le
//! visuel de Axiom » —, comme une application pro d'Apple, ou comme le site.
//!
//! Un thème, c'est deux tables : sa `Palette` (les couleurs, par ce qu'elles
//! veulent dire) et son `Allure` (tout ce qui n'est pas une couleur : la
//! forme des sections, des titres, des coins, la densité). Les séparer, c'est
//! ce qui permet au test de contraste de parcourir les couleurs sans rien
//! savoir des formes, et à l'interface de lire les formes sans comparer des
//! thèmes : elle ne fait jamais `if theme == Graphite`.
//!
//! **Chaque MODE a son accent**, dans chaque thème : le bleu du Monde, le
//! violet (ou la menthe sur le site) du Dessin. C'est la couleur de ce qui
//! est choisi — l'outil, le segment du commutateur, le bouton principal —,
//! donc on voit d'un coup d'œil dans quel mode on est
//! (`Theme::palette_du_mode`).
//!
//! **Une seule table par thème, installée par une seule fonction**, et les
//! deux hôtes — la fenêtre et la capture — passent par elle. Une capture
//! habillée autrement que la fenêtre serait une image fausse de ce qu'on
//! livre, et ce dépôt ne vérifie que les captures.
//!
//! Les polices sont EMBARQUÉES, non modifiées (`polices/LISEZMOI.md`) :
//! - **Pretendard**, dessinée pour se lire comme la police système d'Apple
//!   — sa partie latine vient d'Inter, la police de texte du site — et qui
//!   couvre le hangeul ;
//! - **Space Mono**, la police des étiquettes et des nombres du site ;
//! - les icônes **Phosphor** (`egui-phosphor`).
//!
//! Les polices d'egui restent derrière, en REPLI : un caractère qu'aucune des
//! nôtres n'a se dessine encore, au lieu d'un carré (`tests/glyphes.rs`).

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Shadow, Stroke};
use egui::{Margin, TextStyle, Vec2};
use tf_render::controles::Mode;

/// L'épaisseur d'un trait de l'interface. Une constante typée : un littéral
/// `1.0` passé à `Stroke::new` retombe sur `f32` par défaut, ce que le
/// compilateur annonce comme une erreur à venir.
pub const TRAIT: f32 = 1.0;

/// La famille des TITRES : Pretendard demi-gras. egui ne sait pas épaissir
/// une police ; un titre gras demande donc son propre fichier.
pub const TITRE: &str = "titre";

/// Le style des ÉTIQUETTES de section — petites, en capitales, en Space
/// Mono : la signature du site (`.bn-app-tabgroup`).
pub const ETIQUETTE: &str = "etiquette";

/// **Les thèmes.** La consigne en a nommé deux — « type Apple ou mon site »
/// —, puis a tranché pour la base : « prend en base le visuel de Axiom ».
/// L'Ardoise est donc le défaut ; les deux autres restent au menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Theme {
    /// L'ardoise d'un éditeur de monde à la Axiom : des gris neutres presque
    /// opaques, des contrôles DENSES, des coins à peine arrondis, des titres
    /// de section en BANDEAU qu'on replie d'un clic. Sans dominante, comme le
    /// graphite : la couleur des blocs se juge sans qu'un cadre la tire.
    #[default]
    Ardoise,
    /// Le graphite d'Apple : des gris neutres et un accent bleu — le mode
    /// sombre de macOS, avec l'allure de ses applications pro (Final Cut,
    /// Logic, Xcode).
    Graphite,
    /// La nuit du site : un noir violet et un accent lavande — les jetons de
    /// `titisite/src/site/app.css`, repris tels quels.
    Nuit,
}

impl Theme {
    /// Le défaut d'abord : c'est l'ordre du menu.
    pub const TOUS: [Theme; 3] = [Theme::Ardoise, Theme::Graphite, Theme::Nuit];

    pub const fn nom(self) -> &'static str {
        match self {
            Theme::Ardoise => "Ardoise — comme Axiom",
            Theme::Graphite => "Graphite — comme Apple",
            Theme::Nuit => "Nuit — comme le site",
        }
    }

    /// **Le thème que nomme un mot** — celui de `--theme`, en minuscules ou
    /// non. `None` pour un mot inconnu : c'est à l'appelant de le DIRE, et de
    /// garder le défaut. Retomber en silence sur un thème quelconque ferait
    /// croire qu'une faute de frappe a été comprise.
    pub fn depuis_nom(mot: &str) -> Option<Theme> {
        match mot.trim().to_lowercase().as_str() {
            "ardoise" | "axiom" => Some(Theme::Ardoise),
            "graphite" | "apple" => Some(Theme::Graphite),
            "nuit" | "site" => Some(Theme::Nuit),
            _ => None,
        }
    }

    /// **L'allure du thème** : tout ce qui n'est pas une couleur.
    ///
    /// Le site pose des CARTES — un voile, un trait, de grands coins — et des
    /// étiquettes en petites capitales. Une application pro d'Apple pose ses
    /// réglages À PLAT, une section sous un filet, avec des titres en
    /// demi-gras et des contrôles serrés : la place va à ce qu'on édite, ici
    /// la scène. Les chiffres sont ceux de macOS — un contrôle « regular » de
    /// 22 points, du texte en 13, des coins de 6 sur un contrôle et de 10 sur
    /// une fenêtre.
    pub const fn allure(self) -> Allure {
        match self {
            // La densité d'un éditeur de monde : un contrôle de 21 points, des
            // coins de 4, peu d'air — la place va à la scène, et une fiche
            // d'outil tient sans défiler. Des titres en bandeau, comme les
            // en-têtes repliables des fenêtres d'outil d'Axiom.
            Theme::Ardoise => Allure {
                sections: Sections::Bandeaux,
                titres: Titres::DemiGras,
                corps: 13.0,
                controle: 21.0,
                marge_bouton: [7.0, 2.0],
                interligne: 5.0,
                rayon: 4.0,
                rayon_carte: 6.0,
                rayon_menu: 6.0,
                rayon_fenetre: 8.0,
            },
            Theme::Graphite => Allure {
                sections: Sections::Filets,
                titres: Titres::DemiGras,
                corps: 13.0,
                controle: 22.0,
                marge_bouton: [8.0, 3.0],
                interligne: 6.0,
                rayon: 6.0,
                rayon_carte: 10.0,
                rayon_menu: 8.0,
                rayon_fenetre: 12.0,
            },
            Theme::Nuit => Allure {
                sections: Sections::Cartes,
                titres: Titres::Capitales,
                corps: 13.5,
                controle: 26.0,
                marge_bouton: [10.0, 5.0],
                interligne: 7.0,
                rayon: 8.0,
                rayon_carte: 12.0,
                rayon_menu: 10.0,
                rayon_fenetre: 14.0,
            },
        }
    }

    /// Les couleurs du thème.
    pub fn palette(self) -> Palette {
        let rgba = Color32::from_rgba_unmultiplied;
        let rgb = Color32::from_rgb;
        match self {
            // Des gris d'ardoise, sans teinte : le panneau presque opaque
            // (une scène claire derrière ne doit pas le délaver), les champs
            // un cran plus sombres, un bleu franc pour ce qui est choisi.
            Theme::Ardoise => Palette {
                panneau: rgba(27, 28, 31, 242),
                carte: rgba(255, 255, 255, 12),
                fenetre: rgba(33, 34, 38, 252),
                champ: rgba(0, 0, 0, 100),
                ligne: rgba(255, 255, 255, 20),
                ligne_forte: rgba(255, 255, 255, 40),
                texte: rgb(0xec, 0xed, 0xf0),
                texte_2: rgb(0xc3, 0xc6, 0xcd),
                texte_3: rgb(0x9a, 0x9e, 0xa8),
                accent: rgb(0x5a, 0xa2, 0xff),
                accent_plein: rgb(0x2f, 0x6f, 0xdc),
                sur_accent: rgb(0xff, 0xff, 0xff),
                ok: rgb(0x4c, 0xd6, 0x8f),
                attention: rgb(0xf2, 0xb8, 0x4b),
                erreur: rgb(0xff, 0x74, 0x74),
            },
            // `app.css` : --bar, --app-panel, --app-input, --line, --text…
            // Les fonds sont un peu plus OPAQUES que sur le site : ici ils se
            // posent sur une scène 3D claire, pas sur un fond de nuit.
            Theme::Nuit => Palette {
                panneau: rgba(10, 7, 24, 236),
                carte: rgba(255, 255, 255, 8),
                fenetre: rgba(17, 12, 35, 250),
                champ: rgba(6, 4, 16, 190),
                ligne: rgba(160, 120, 230, 43),
                ligne_forte: rgba(170, 130, 240, 77),
                texte: rgb(0xed, 0xe8, 0xf8),
                texte_2: rgb(0xc3, 0xb9, 0xd8),
                texte_3: rgb(0x97, 0x8c, 0xb1),
                accent: rgb(0xc9, 0xa8, 0xe8),
                accent_plein: rgb(0xc9, 0xa8, 0xe8),
                sur_accent: rgb(0x15, 0x0e, 0x28),
                ok: rgb(0x8f, 0xd6, 0xa8),
                attention: rgb(0xf0, 0xc2, 0x7a),
                erreur: rgb(0xff, 0x8a, 0x9b),
            },
            // Le mode sombre de macOS : fonds #1C1C1E / #2C2C2E, libellés
            // clairs, couleurs système. Deux bleus, comme deux encres sur le
            // site (`--accent-ink` / `--accent-fill`) : le bleu système pour ce
            // qui se lit SUR le fond, celui d'apple.com pour le bouton plein —
            // le blanc ne tient pas 4,5:1 sur le premier, et le test l'exige.
            // Le libellé discret est un cran plus clair que celui d'Apple :
            // posé sur un panneau translucide devant une scène claire, le gris
            // d'origine tombait à 4,4:1.
            Theme::Graphite => Palette {
                panneau: rgba(28, 28, 30, 240),
                carte: rgba(255, 255, 255, 10),
                fenetre: rgba(36, 36, 38, 252),
                champ: rgba(0, 0, 0, 90),
                ligne: rgba(255, 255, 255, 22),
                ligne_forte: rgba(255, 255, 255, 44),
                texte: rgb(0xf5, 0xf5, 0xf7),
                texte_2: rgb(0xc7, 0xc7, 0xcc),
                texte_3: rgb(0x98, 0x98, 0x9d),
                accent: rgb(0x0a, 0x84, 0xff),
                accent_plein: rgb(0x00, 0x71, 0xe3),
                sur_accent: rgb(0xff, 0xff, 0xff),
                ok: rgb(0x30, 0xd1, 0x58),
                attention: rgb(0xff, 0x9f, 0x0a),
                // Le rouge système à contraste RENFORCÉ : le rouge ordinaire
                // (#FF453A) tombait à 4,3:1 devant une scène claire.
                erreur: rgb(0xff, 0x69, 0x61),
            },
        }
    }
}

impl Theme {
    /// **Les couleurs du thème dans un MODE** : celles du thème, l'accent en
    /// moins pour le Dessin, qui a le sien — violet, ou menthe sur le site,
    /// où l'accent du Monde est déjà lavande. Trois champs, et eux seuls :
    /// ce qu'une couleur VEUT DIRE (ok, attention, erreur) ne change pas
    /// avec le mode.
    pub fn palette_du_mode(self, mode: Mode) -> Palette {
        let p = self.palette();
        let rgb = Color32::from_rgb;
        match (mode, self) {
            (Mode::Edition, _) => p,
            (Mode::Conception, Theme::Ardoise) => Palette {
                accent: rgb(0xb1, 0x96, 0xff),
                accent_plein: rgb(0x75, 0x53, 0xdc),
                sur_accent: rgb(0xff, 0xff, 0xff),
                ..p
            },
            (Mode::Conception, Theme::Graphite) => Palette {
                accent: rgb(0xbf, 0x5a, 0xf2),
                accent_plein: rgb(0x8e, 0x3f, 0xc0),
                sur_accent: rgb(0xff, 0xff, 0xff),
                ..p
            },
            (Mode::Conception, Theme::Nuit) => Palette {
                accent: rgb(0x7f, 0xd6, 0xc2),
                accent_plein: rgb(0x7f, 0xd6, 0xc2),
                sur_accent: rgb(0x0b, 0x20, 0x1b),
                ..p
            },
        }
    }
}

/// Les couleurs d'un thème, par ce qu'elles VEULENT DIRE — jamais par leur
/// teinte : « attention » reste « attention » quel que soit le thème.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Les barres et les panneaux, posés sur la scène.
    pub panneau: Color32,
    /// Une carte dans un panneau : un voile clair, un cran au-dessus.
    pub carte: Color32,
    /// Une fenêtre flottante, un menu : presque opaque, sinon on lit au
    /// travers.
    pub fenetre: Color32,
    /// Le fond d'un champ de saisie.
    pub champ: Color32,
    /// Les traits : séparateurs, bordures de carte.
    pub ligne: Color32,
    pub ligne_forte: Color32,
    /// Le texte : principal, secondaire, discret.
    pub texte: Color32,
    pub texte_2: Color32,
    pub texte_3: Color32,
    /// L'accent qui se lit SUR le fond : icônes, liens, élément choisi.
    pub accent: Color32,
    /// L'accent PLEIN, fond du bouton principal…
    pub accent_plein: Color32,
    /// … et ce qui s'écrit dessus.
    pub sur_accent: Color32,
    pub ok: Color32,
    pub attention: Color32,
    pub erreur: Color32,
}

impl Palette {
    /// L'accent, voilé : le fond d'un élément choisi ou survolé.
    pub fn voile(&self, alpha: u8) -> Color32 {
        let [r, g, b, _] = self.accent.to_array();
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    }
}

/// **L'allure d'un thème** : ce qui n'est pas une couleur, nommé par ce que
/// ça FAIT — comme la palette. `tests/habit.rs` en vérifie les règles :
/// des coins concentriques, et un texte qui tient dans son contrôle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Allure {
    /// La forme d'une section de l'inspecteur.
    pub sections: Sections,
    /// La manière d'écrire un titre de section ou une étiquette.
    pub titres: Titres,
    /// La taille du texte courant, en points.
    pub corps: f32,
    /// La hauteur d'un contrôle — bouton, champ, case.
    pub controle: f32,
    /// L'air autour du texte d'un bouton, en largeur puis en hauteur.
    pub marge_bouton: [f32; 2],
    /// L'espace vertical entre deux éléments.
    pub interligne: f32,
    /// Les coins : d'un contrôle, d'une carte ou d'une barre flottante,
    /// d'un menu, d'une fenêtre. Un contrôle n'est jamais plus rond que ce
    /// qui le contient.
    pub rayon: f32,
    pub rayon_carte: f32,
    pub rayon_menu: f32,
    pub rayon_fenetre: f32,
}

/// La forme d'une section de l'inspecteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sections {
    /// Un voile clair, un trait fin, de grands coins — les cartes du site.
    Cartes,
    /// À plat, un filet sous chaque section — l'inspecteur d'une
    /// application pro d'Apple.
    Filets,
    /// Le titre sur un BANDEAU de toute la largeur, le contenu à plat
    /// dessous — les en-têtes repliables d'un éditeur de monde.
    Bandeaux,
}

/// La manière d'écrire un titre. **Il s'écrit en casse de PHRASE à
/// l'appel** : les capitales sont une manière de l'afficher, pas une autre
/// phrase — sinon le thème qui ne les veut pas devrait les défaire, et
/// « ÉCHANGES » ne redevient pas « Échanges » sans dictionnaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Titres {
    /// Petites capitales en Space Mono, espacées — la signature du site
    /// (`.bn-app-tabgroup`).
    Capitales,
    /// Demi-gras, en casse de phrase — comme Apple.
    DemiGras,
}

/// **Le contraste WCAG** entre deux couleurs opaques : 1 (rien) à 21 (noir
/// sur blanc). Ce que les tests exigent des textes : 4,5:1, la règle du
/// texte courant.
pub fn contraste(a: Color32, b: Color32) -> f32 {
    fn lineaire(c: u8) -> f32 {
        let c = c as f32 / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    let lum =
        |c: Color32| 0.2126 * lineaire(c.r()) + 0.7152 * lineaire(c.g()) + 0.0722 * lineaire(c.b());
    let (la, lb) = (lum(a), lum(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// La couleur qu'on VOIT d'un fond translucide posé sur `dessous` — ce que
/// le contraste doit mesurer, pas la couleur déclarée.
pub fn composer(dessus: Color32, dessous: Color32) -> Color32 {
    let a = dessus.a() as f32 / 255.0;
    let m = |x: u8, y: u8| (x as f32 * a + y as f32 * (1.0 - a)).round() as u8;
    // `Color32` garde ses canaux PRÉMULTIPLIÉS : on mélange les valeurs
    // DÉCLARÉES, sinon l'alpha s'appliquerait deux fois.
    let [r, g, b, _] = dessus.to_srgba_unmultiplied();
    Color32::from_rgb(m(r, dessous.r()), m(g, dessous.g()), m(b, dessous.b()))
}

/// Pretendard, telle qu'embarquée — l'interface la dessine, l'outil Texte
/// en rastérise les contours. Lue, jamais modifiée (`polices/LISEZMOI.md`).
pub const PRETENDARD_REGULIER: &[u8] = include_bytes!("../polices/Pretendard-Regular.otf");
/// Pretendard demi-grasse : les titres, et les lettres épaisses de l'outil
/// Texte.
pub const PRETENDARD_DEMI_GRAS: &[u8] = include_bytes!("../polices/Pretendard-SemiBold.otf");
/// Space Mono : les nombres alignés de l'interface, et la chasse fixe de
/// l'outil Texte.
pub const SPACE_MONO: &[u8] = include_bytes!("../polices/SpaceMono-Regular.ttf");

/// **Les polices** : les nôtres d'abord, celles d'egui en repli.
pub fn polices() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    f.font_data.insert(
        "pretendard".into(),
        FontData::from_static(PRETENDARD_REGULIER),
    );
    f.font_data.insert(
        "pretendard-demi".into(),
        FontData::from_static(PRETENDARD_DEMI_GRAS),
    );
    f.font_data
        .insert("space-mono".into(), FontData::from_static(SPACE_MONO));
    // Phosphor RÉDUITE à la zone privée d'Unicode (`polices/LISEZMOI.md`) :
    // Pretendard a 382 glyphes dans cette zone, dont 145 aux codes mêmes
    // des icônes — derrière elle, « refaire » se dessinait « ő ». Et la
    // police entière ne peut pas passer DEVANT, elle porte aussi l'espace et
    // les lettres de ses ligatures.
    f.font_data.insert(
        "phosphor".into(),
        FontData::from_static(include_bytes!("../polices/Phosphor-icones.ttf")),
    );

    // Les replis d'egui (emoji, symboles), communs à toutes les familles :
    // ce qu'aucune de nos polices n'a doit encore se dessiner.
    let replis: Vec<String> = f
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let famille = |tete: &[&str]| -> Vec<String> {
        // Les icônes EN TÊTE, et dans toutes les familles : réduite à la
        // zone privée, Phosphor ne prend la place d'aucune lettre, et une
        // icône dans un titre ou une étiquette ne tombe pas en carré.
        let mut v: Vec<String> = vec!["phosphor".into()];
        v.extend(tete.iter().map(|s| s.to_string()));
        v.extend(replis.iter().cloned());
        v
    };
    f.families
        .insert(FontFamily::Proportional, famille(&["pretendard"]));
    f.families.insert(
        FontFamily::Monospace,
        // Space Mono n'a pas le hangeul : Pretendard derrière elle.
        famille(&["space-mono", "pretendard", "Hack"]),
    );
    f.families.insert(
        FontFamily::Name(TITRE.into()),
        famille(&["pretendard-demi", "pretendard"]),
    );
    f
}

/// **Le style** d'un thème, dans le mode par défaut.
pub fn style(theme: Theme) -> egui::Style {
    style_du_mode(theme, Mode::default())
}

/// **Le style** d'un thème dans un mode : couleurs — l'accent du mode —,
/// formes, espacements, tailles.
pub fn style_du_mode(theme: Theme, mode: Mode) -> egui::Style {
    let p = theme.palette_du_mode(mode);
    let a = theme.allure();
    let mut s = egui::Style {
        visuals: egui::Visuals::dark(),
        ..Default::default()
    };

    s.text_styles = [
        (
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(a.corps, FontFamily::Proportional),
        ),
        (
            TextStyle::Button,
            FontId::new(a.corps, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(17.0, FontFamily::Name(TITRE.into())),
        ),
        (
            TextStyle::Monospace,
            FontId::new(12.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Name(ETIQUETTE.into()),
            FontId::new(10.5, FontFamily::Monospace),
        ),
    ]
    .into();

    // La densité vient de l'allure : serrée chez Apple, plus aérée sur le
    // site. Huit points entre deux éléments d'une rangée, dans les deux.
    let sp = &mut s.spacing;
    sp.item_spacing = Vec2::new(8.0, a.interligne);
    sp.button_padding = Vec2::from(a.marge_bouton);
    sp.interact_size = Vec2::new(40.0, a.controle);
    sp.window_margin = Margin::same(14.0);
    sp.menu_margin = Margin::same(6.0);
    sp.indent = 14.0;
    sp.slider_width = 140.0;

    let v = &mut s.visuals;
    v.panel_fill = p.panneau;
    v.window_fill = p.fenetre;
    v.window_stroke = Stroke::new(TRAIT, p.ligne_forte);
    v.window_rounding = Rounding::same(a.rayon_fenetre);
    v.menu_rounding = Rounding::same(a.rayon_menu);
    // Une barre de titre NEUTRE : egui teinte d'accent celle de la fenêtre
    // au premier plan, ce qui fait d'un simple titre la chose la plus vive
    // de l'écran. L'accent reste à ce qui est choisi.
    v.window_highlight_topmost = false;
    // Des ombres DOUCES : une fenêtre d'Apple se détache par un halo large
    // et léger, pas par une tache sombre sous elle.
    v.window_shadow = Shadow {
        offset: Vec2::new(0.0, 12.0),
        blur: 36.0,
        spread: 0.0,
        color: Color32::from_black_alpha(130),
    };
    v.popup_shadow = Shadow {
        offset: Vec2::new(0.0, 6.0),
        blur: 20.0,
        spread: 0.0,
        color: Color32::from_black_alpha(110),
    };
    v.extreme_bg_color = p.champ;
    v.faint_bg_color = p.carte;
    v.code_bg_color = p.champ;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.attention;
    v.error_fg_color = p.erreur;
    // Un élément choisi : l'accent voilé derrière un texte qui reste le
    // texte — c'est le `aria-current` du site.
    v.selection.bg_fill = p.voile(60);
    v.selection.stroke = Stroke::new(TRAIT, p.texte);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.indent_has_left_vline = false;
    v.striped = false;

    let w = &mut v.widgets;
    let rond = Rounding::same(a.rayon);
    w.noninteractive.bg_fill = p.carte;
    w.noninteractive.weak_bg_fill = p.carte;
    w.noninteractive.bg_stroke = Stroke::new(TRAIT, p.ligne);
    w.noninteractive.fg_stroke = Stroke::new(TRAIT, p.texte);
    w.noninteractive.rounding = rond;

    w.inactive.weak_bg_fill = Color32::from_white_alpha(12);
    w.inactive.bg_fill = Color32::from_white_alpha(22);
    w.inactive.bg_stroke = Stroke::new(TRAIT, p.ligne);
    w.inactive.fg_stroke = Stroke::new(TRAIT, p.texte);
    w.inactive.rounding = rond;

    // Survoler et presser ne FONT PAS GRANDIR un bouton (`expansion` à
    // zéro) : un contrôle qui bouge sous la souris se lit comme un saut.
    w.hovered.weak_bg_fill = p.voile(34);
    w.hovered.bg_fill = p.voile(48);
    w.hovered.bg_stroke = Stroke::new(TRAIT, p.voile(120));
    w.hovered.fg_stroke = Stroke::new(TRAIT, p.texte);
    w.hovered.rounding = rond;
    w.hovered.expansion = 0.0;

    w.active.weak_bg_fill = p.voile(62);
    w.active.bg_fill = p.voile(80);
    w.active.bg_stroke = Stroke::new(TRAIT, p.accent);
    w.active.fg_stroke = Stroke::new(TRAIT, p.texte);
    w.active.rounding = rond;
    w.active.expansion = 0.0;

    w.open = w.hovered;
    s
}

/// **Installe l'habit** sur un contexte neuf : ses polices, qui deviennent
/// actives à la première image. Les deux hôtes l'appellent AVANT elle —
/// posées à la première, elles feraient clignoter celles d'egui le temps
/// d'une image. Le style suit à la première image (`suivre`).
pub fn installer(ctx: &egui::Context, theme: Theme) {
    ctx.set_fonts(polices());
    ctx.data_mut(|d| {
        d.insert_temp(cle_polices(), true);
        d.insert_temp(cle_theme(), (theme, Mode::default()));
    });
}

/// Ce que le contexte retient : le thème et le mode choisis, l'état posé
/// (thème, mode, polices actives), et si nos polices ont déjà été demandées.
fn cle_theme() -> egui::Id {
    egui::Id::new("titiforge-habit-theme")
}
fn cle_pose() -> egui::Id {
    egui::Id::new("titiforge-habit-pose")
}
fn cle_polices() -> egui::Id {
    egui::Id::new("titiforge-habit-polices")
}

/// **Nos polices sont-elles ACTIVES sur ce contexte ?** Pas sur un contexte
/// qu'aucun hôte n'a habillé — un test qui dessine l'interface. Y nommer la
/// famille des titres ferait paniquer epaint (« FontFamily::Name("titre") is
/// not bound to any fonts ») : une interface ne doit jamais tomber faute
/// d'une police. À n'appeler que pendant une image.
pub fn polices_actives(ctx: &egui::Context) -> bool {
    ctx.fonts(|f| f.families().contains(&FontFamily::Name(TITRE.into())))
}

/// La famille des titres — ou celle du texte, tant que nos polices ne sont
/// pas actives.
pub fn famille_titre(ctx: &egui::Context) -> FontFamily {
    if polices_actives(ctx) {
        FontFamily::Name(TITRE.into())
    } else {
        FontFamily::Proportional
    }
}

/// **Le thème posé sur ce contexte** — sur un contexte que personne n'a
/// habillé, le thème par défaut.
pub fn theme_de(ctx: &egui::Context) -> Theme {
    habit_de(ctx).0
}

/// **Le mode posé sur ce contexte** — celui dont l'accent habille l'écran.
pub fn mode_de(ctx: &egui::Context) -> Mode {
    habit_de(ctx).1
}

fn habit_de(ctx: &egui::Context) -> (Theme, Mode) {
    ctx.data(|d| d.get_temp::<(Theme, Mode)>(cle_theme()))
        .unwrap_or_default()
}

/// **La palette posée sur ce contexte** — celle du thème, dans le mode :
/// ce que les fonctions de dessin lisent, sans qu'on la leur passe de main
/// en main.
pub fn palette_de(ctx: &egui::Context) -> Palette {
    let (theme, mode) = habit_de(ctx);
    theme.palette_du_mode(mode)
}

/// **L'allure du thème posé sur ce contexte**, comme sa palette.
pub fn allure_de(ctx: &egui::Context) -> Allure {
    theme_de(ctx).allure()
}

/// Pose le style d'un thème, sans toucher à ce que l'hôte a réglé lui-même —
/// la durée des animations, celles des plis comme celles du défilement, que
/// la capture met à zéro : une capture en deux passes prise au milieu d'une
/// animation montrerait un panneau à moitié ouvert, ou à moitié défilé.
fn poser_le_style(ctx: &egui::Context, theme: Theme, mode: Mode, polices: bool) {
    ctx.style_mut(|s| {
        let animation = s.animation_time;
        let defilement = s.scroll_animation;
        *s = style_du_mode(theme, mode);
        s.animation_time = animation;
        s.scroll_animation = defilement;
        if !polices {
            // La famille des titres n'existe pas encore : les titres de
            // fenêtre prennent celle du texte jusqu'à l'image suivante.
            s.text_styles.insert(
                TextStyle::Heading,
                FontId::new(17.0, FontFamily::Proportional),
            );
        }
    });
}

/// **Suit le thème et le mode choisis**, à chaque image : repose le style
/// quand l'un d'eux a changé — ou quand nos polices viennent de devenir
/// actives —, et seulement alors. Pose nos polices sur un contexte qui ne
/// les a pas.
pub fn suivre(ctx: &egui::Context, theme: Theme, mode: Mode) {
    let actives = polices_actives(ctx);
    if !actives && ctx.data(|d| d.get_temp::<bool>(cle_polices())) != Some(true) {
        // Actives à l'image SUIVANTE : celle-ci se dessine sans elles.
        ctx.set_fonts(polices());
        ctx.data_mut(|d| d.insert_temp(cle_polices(), true));
    }
    let voulu = (theme, mode, actives);
    if ctx.data(|d| d.get_temp::<(Theme, Mode, bool)>(cle_pose())) != Some(voulu) {
        poser_le_style(ctx, theme, mode, actives);
        ctx.data_mut(|d| {
            d.insert_temp(cle_pose(), voulu);
            d.insert_temp(cle_theme(), (theme, mode));
        });
    }
}
