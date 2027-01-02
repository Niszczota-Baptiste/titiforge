//! **Le dessin de l'interface. Il LIT l'état, il ne décide rien.**
//!
//! **Aucun formulaire d'opération ne s'écrit ici.** Ils se GÉNÈRENT depuis les
//! descripteurs de `tf-ops` : ce fichier sait dessiner une saisie — un bloc,
//! un entier borné, une direction — et ne sait RIEN des opérations qui
//! existent. Ajouter `//deform` au moteur demandera zéro ligne de renderer.
//!
//! C'est la leçon d'`ExeWorldEdit`, reprise telle quelle, et sa contrepartie
//! aussi : *un type de paramètre déclaré sans champ pour le saisir* y a livré
//! « Remplacer » et « Mélange » inutilisables, sans la moindre erreur à
//! l'écran. D'où `champ`, qui rend `false` quand il ne sait pas dessiner — et
//! un test qui l'exige vrai pour CHAQUE variante de `Saisie`.

use egui::{Color32, RichText, Ui};
use egui_phosphor::regular as icone;
use tf_ops::catalogue::{self, Param, Saisie, Valeur};
use tf_ops::suivre::Directrice;
use tf_render::controles::Mode;
use tf_world::selection::DIRECTIONS;

use crate::disposition::{Fenetre, VUE_PRINCIPALE};
use crate::etat::{
    Bande, Etat, EtatDeLElement, EtatDuType, GroupeOutils, Note, Outil, PointsProposes, TypeEnMain,
    PLAN_Y,
};
use crate::gestes::{self, Action, OutilSelection};
use crate::habit::{self, Allure, Palette, Sections, Theme, Titres};
use crate::navigateur::{Destination, Entree, Rubrique};
use crate::notes;
use crate::nuancier::Nuancier;
use crate::vues;
use tf_ops::elements::{self, Categorie, Gabarit, Implantation};

/// **Ce qu'un champ de bloc propose** : le nuancier, et le bloc visé — la
/// première proposition, puisqu'on regarde en général ce qu'on veut prendre.
#[derive(Clone, Copy)]
pub struct Aide<'a> {
    pub nuancier: &'a Nuancier,
    pub vise: Option<&'a str>,
    /// L'icône de chaque bloc, que les propositions montrent.
    pub vignettes: &'a crate::vignettes::Vignettes,
    /// La couleur de chaque bloc : les parts d'un mélange, « Assortir ».
    pub couleurs: &'a tf_assets::couleur::Couleurs,
    /// Ce que les boutons d'un champ de POSITION proposent.
    pub points: PointsProposes,
}

/// **L'aide qu'un champ reçoit de l'état**, écrite une fois. Une macro et
/// pas une méthode : elle n'emprunte que les CHAMPS qu'elle lit, et la fiche
/// garde le reste de l'état à elle — la valeur qu'elle règle, souvent. La
/// seconde forme prend des points déjà relevés, pour une fiche qui tient
/// déjà une part de l'état en écriture quand elle bâtit son aide.
macro_rules! aide {
    ($e:ident) => {
        aide!($e, $e.points_proposes())
    };
    ($e:ident, $points:expr) => {
        Aide {
            nuancier: &$e.nuancier,
            vise: $e.bloc_vise.as_deref(),
            vignettes: &$e.vignettes,
            couleurs: &$e.couleurs,
            points: $points,
        }
    };
}

/// Les couleurs du QUADRILLAGE, partagées avec ce qui le dessine en 3D —
/// une seule table, sinon la légende finit par mentir sur ce qu'on voit.
/// Elles ne suivent pas le thème : ce sont celles des lignes de la scène.
pub const BLEU: Color32 = Color32::from_rgb(90, 170, 255);
pub const ORANGE: Color32 = Color32::from_rgb(255, 190, 90);
pub const ROUGE: Color32 = Color32::from_rgb(255, 90, 90);

/// La palette du thème posé — ce que chaque fonction de dessin lit.
fn pal(ui: &Ui) -> Palette {
    habit::palette_de(ui.ctx())
}

/// L'allure du thème posé — la FORME, là où `pal` donne les couleurs.
fn allure(ui: &Ui) -> Allure {
    habit::allure_de(ui.ctx())
}

/// **Dessine toute l'interface**, dans la disposition d'Axiom : une barre
/// de menus en haut, une barre d'état en bas, et entre les deux des
/// FENÊTRES qu'on range à sa main — les outils et leurs réglages, la vue,
/// la palette, le bloc actif, l'historique… (`fenetres`). Les vues n'y
/// dessinent rien : la scène est dessous, rendue par la coque dans le cadre
/// que chacune a pris (`Etat::cadres_des_vues`).
pub fn dessiner(ctx: &egui::Context, e: &mut Etat) {
    habit::suivre(ctx, e.habit, e.mode);
    let p = e.palette();
    let cadre = |x: f32, y: f32| {
        egui::Frame::none()
            .fill(p.panneau)
            .inner_margin(egui::Margin::symmetric(x, y))
    };
    egui::TopBottomPanel::top("barre")
        .frame(cadre(10.0, 6.0))
        .show(ctx, |ui| barre(ui, e));
    egui::TopBottomPanel::bottom("etat")
        .frame(cadre(12.0, 5.0))
        .show(ctx, |ui| barre_d_etat(ui, e));
    // Ce qu'on a demandé à voir — Ctrl+P, le navigateur, un élément choisi —
    // ouvre sa fenêtre AVANT qu'on dessine l'arbre : elle se montre dès
    // cette image.
    demandes_de_fenetres(ctx, e);
    fenetres(ctx, e);
    // **Pas de réticule au centre** : on vise sous la SOURIS. Ce qui se pose
    // par-dessus une vue se pose sur la vue ACTIVE — celle dont la caméra a
    // relevé ces repères —, quand elle est dans cette fenêtre.
    if let Some(c) = e.cadre_de_l_active() {
        surcouches(ctx, e, rect_de(c));
    }
    // La barre de blocs, au bas de la vue principale : celle du jeu est au
    // bas de l'écran, et une seule suffit.
    let bas = e
        .cadres_des_vues
        .iter()
        .find(|(id, _)| *id == VUE_PRINCIPALE)
        .or(e.cadres_des_vues.first())
        .map(|(_, c)| rect_de(*c));
    if let Some(r) = bas {
        barre_de_blocs(ctx, e, r);
    }
    if e.accueil.ouvert && accueil(ctx, &mut e.accueil, e.dialogues_natifs) {
        e.parcourir_monde();
    }
    // La case active de la barre RETIENT le bloc en main, d'où qu'il vienne
    // — un champ tapé, la pipette. C'est l'état qui le fait ; l'appeler ici
    // garantit qu'aucune image ne l'oublie, la capture comprise.
    e.retenir_en_main();
}

/// **Rien d'egui au-dessus de ce point** — sinon la couche du FOND, celle
/// des fenêtres rangées et des vues : ni fenêtre flottante, ni menu, ni
/// bulle, ni repère posé sur la vue. C'est la question que la coque pose
/// avant de donner la souris à la scène : les vues et les fenêtres rangées
/// sont dans la même couche, c'est le cadre d'une vue qui les départage.
pub fn sur_le_fond(ctx: &egui::Context, pos: egui::Pos2) -> bool {
    ctx.layer_id_at(pos)
        .is_none_or(|l| l.order == egui::Order::Background)
}

/// **La vue dont la SCÈNE est sous ce point**, en points de la fenêtre —
/// pas une fenêtre d'outils qui la couvrirait, ni sa colonne de bascules, ni
/// un menu ouvert dessus. La coque la lit pour rendre active la vue survolée
/// et pour ne pas laisser egui « consommer » un clic sur la scène.
pub fn vue_sous_la_souris(ctx: &egui::Context, e: &Etat, pos: egui::Pos2) -> Option<u32> {
    e.vue_sous(pos.x, pos.y).filter(|_| sur_le_fond(ctx, pos))
}

/// **Un cadre en pixels ENTIERS** : `c` (en points) multiplié par l'échelle
/// `k`, ses deux coins arrondis — deux vues voisines se touchent donc sans
/// trou ni recouvrement. La scène se rend dans CETTE zone et la souris s'y
/// lit : une seule règle pour la fenêtre et la capture, sinon la visée
/// tomberait à un pixel de ce qu'on voit.
pub fn zone_de(c: [f32; 4], k: f32) -> tf_render::Zone {
    let x0 = (c[0] * k).round().max(0.0);
    let y0 = (c[1] * k).round().max(0.0);
    let x1 = ((c[0] + c[2]) * k).round().max(x0);
    let y1 = ((c[1] + c[3]) * k).round().max(y0);
    tf_render::Zone {
        x: x0 as u32,
        y: y0 as u32,
        largeur: (x1 - x0) as u32,
        hauteur: (y1 - y0) as u32,
    }
}

/// Un cadre `[x, y, largeur, hauteur]` de l'état, en rectangle d'egui.
pub fn rect_de([x, y, l, h]: [f32; 4]) -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(l, h))
}

/// **Les repères de la vue active, par-dessus elle** — dans cette fenêtre,
/// ou dans la fenêtre du système qui la porte : la coque appelle la même
/// fonction avec le cadre de celle-là.
pub fn surcouches(ctx: &egui::Context, e: &mut Etat, vue: egui::Rect) {
    onglets_de_vues(ctx, e, vue);
    colonne_de_vue(ctx, e, vue);
    lignes_de_niveau(ctx, e, vue);
    etiquettes_de_notes(ctx, e, vue);
    trace_du_lasso(ctx, e, vue);
    etiquette_du_metre(ctx, e, vue);
}

// ── les fenêtres ────────────────────────────────────────────────────────────

/// **Ce qu'on a demandé à voir ouvre sa fenêtre**, et la met devant les
/// autres onglets de sa feuille — rouverte à sa place si on l'avait fermée
/// (`Disposition::montrer`). Une demande sert une fois.
fn demandes_de_fenetres(ctx: &egui::Context, e: &mut Etat) {
    let m = e.mode;
    if std::mem::take(&mut e.montrer_element) && e.element_choisi.is_some() {
        e.disposition.montrer(m, Fenetre::Element);
    }
    if std::mem::take(&mut e.montrer_projet) {
        e.disposition.montrer(m, Fenetre::Projet);
    }
    if std::mem::take(&mut e.nomenclature.montrer) {
        e.disposition.montrer(m, Fenetre::Nomenclature);
    }
    // Ctrl+P ouvre la bibliothèque sur son rangement, et le champ du nom
    // prend la main : on tape le nom sans viser.
    if std::mem::take(&mut e.plans.montrer) {
        e.disposition.montrer(m, Fenetre::Bibliotheque);
        if e.plans.a_ranger.is_some() {
            ctx.memory_mut(|mm| mm.request_focus(egui::Id::new(ID_NOM_DU_PLAN)));
        }
    }
    // L'assistant de dégradé vit DANS les options de l'outil : leur fenêtre
    // se montre, et elle défile jusqu'à lui (`options`), qui éteint la
    // demande quand il est à l'écran.
    if e.montrer_gamme {
        e.disposition.montrer(m, Fenetre::Options);
    }
}

/// **Les fenêtres du mode, dans leur arbre** — egui_dock les range, les
/// laisse glisser par leur onglet, regrouper, flotter, fermer. L'arbre est
/// celui de l'état, ôté le temps du dessin puis rendu : ce qu'une fenêtre
/// y change (un onglet déplacé) reste. Chaque vue note où elle s'est
/// dessinée.
fn fenetres(ctx: &egui::Context, e: &mut Etat) {
    let ids = e.vues_rangees();
    e.disposition.accorder_vues(&ids);
    let m = e.mode;
    let mut arbre = std::mem::replace(
        e.disposition.du_mode_mut(m),
        egui_dock::DockState::new(Vec::new()),
    );
    let style = style_des_fenetres(ctx, &e.palette(), &e.habit.allure());
    let mut v = Visionneuse {
        e: &mut *e,
        cadres: Vec::new(),
    };
    egui::CentralPanel::default()
        .frame(egui::Frame::none())
        .show(ctx, |ui| {
            egui_dock::DockArea::new(&mut arbre)
                .id(egui::Id::new("fenêtres"))
                .style(style)
                .show_close_buttons(true)
                .show_add_buttons(false)
                .draggable_tabs(true)
                .tab_context_menus(true)
                .show_window_close_buttons(true)
                .show_window_collapse_buttons(true)
                .show_inside(ui, &mut v);
        });
    let Visionneuse { cadres, .. } = v;
    *e.disposition.du_mode_mut(m) = arbre;
    e.cadres_des_vues = cadres
        .into_iter()
        .map(|(id, r)| (id, [r.left(), r.top(), r.width(), r.height()]))
        .collect();
}

/// **L'habit des fenêtres** — celui d'Axiom sur l'ardoise : des onglets en
/// tête de chaque fenêtre, l'actif plein d'ACCENT, un trait d'accent sous la
/// rangée, des fenêtres posées sur le fond et séparées par lui. Tout vient
/// de la palette et de l'allure du thème : la même règle que le reste.
fn style_des_fenetres(ctx: &egui::Context, p: &Palette, a: &Allure) -> egui_dock::Style {
    let mut s = egui_dock::Style::from_egui(&ctx.style());
    s.dock_area_padding = None;
    s.main_surface_border_stroke = egui::Stroke::NONE;
    s.main_surface_border_rounding = egui::Rounding::ZERO;
    // Entre deux fenêtres, le FOND : des fenêtres côte à côte, pas un seul
    // panneau découpé.
    s.separator.width = 3.0;
    s.separator.extra_interact_width = 3.0;
    s.separator.color_idle = egui::Color32::TRANSPARENT;
    s.separator.color_hovered = p.ligne_forte;
    s.separator.color_dragged = p.accent;
    let haut = egui::Rounding {
        nw: a.rayon,
        ne: a.rayon,
        sw: 0.0,
        se: 0.0,
    };
    s.tab_bar.bg_fill = p.fenetre;
    s.tab_bar.height = (a.controle + 3.0).max(22.0);
    s.tab_bar.hline_color = p.accent_plein;
    s.tab_bar.rounding = haut;
    s.tab_bar.fill_tab_bar = false;
    // Une rangée d'onglets trop étroite défile à la molette, et sa BARRE le
    // dit : sans elle, « Échanges » et « Nomenclature » sortaient du bord de
    // la colonne de droite à 1 400 points de large, sans rien qui signale
    // qu'elles existent. La barre n'apparaît que quand ça déborde.
    s.tab_bar.show_scroll_bar_on_overflow = true;
    let onglet = |fond: egui::Color32, texte: egui::Color32| egui_dock::TabInteractionStyle {
        outline_color: egui::Color32::TRANSPARENT,
        rounding: haut,
        bg_fill: fond,
        text_color: texte,
    };
    s.tab.active = onglet(p.accent_plein, p.sur_accent);
    s.tab.focused = onglet(p.accent_plein, p.sur_accent);
    s.tab.active_with_kb_focus = onglet(p.accent_plein, p.sur_accent);
    s.tab.focused_with_kb_focus = onglet(p.accent_plein, p.sur_accent);
    s.tab.inactive = onglet(p.fenetre, p.texte_2);
    s.tab.inactive_with_kb_focus = onglet(p.fenetre, p.texte_2);
    s.tab.hovered = onglet(p.ligne_forte, p.texte);
    s.tab.hline_below_active_tab_name = false;
    s.tab.tab_body = egui_dock::TabBodyStyle {
        inner_margin: egui::Margin::same(8.0),
        stroke: egui::Stroke::NONE,
        rounding: egui::Rounding::ZERO,
        bg_fill: p.panneau,
    };
    s.buttons.close_tab_color = p.texte_3;
    s.buttons.close_tab_active_color = p.sur_accent;
    s.buttons.close_tab_bg_fill = p.ligne_forte;
    s.overlay.selection_color = p.accent.gamma_multiply(0.35);
    s
}

/// L'icône d'une fenêtre, dans son onglet et dans le menu Fenêtre.
pub fn icone_de_fenetre(f: Fenetre) -> &'static str {
    match f {
        Fenetre::Vue(_) => icone::CUBE_FOCUS,
        Fenetre::Outils => icone::TOOLBOX,
        Fenetre::Options => icone::SLIDERS,
        Fenetre::SousLeCurseur => icone::CROSSHAIR,
        Fenetre::Element => icone::SLIDERS_HORIZONTAL,
        Fenetre::Selection => icone::BOUNDING_BOX,
        Fenetre::Operation => icone::SPARKLE,
        Fenetre::Historique => icone::CLOCK_COUNTER_CLOCKWISE,
        Fenetre::Palette => icone::PALETTE,
        Fenetre::Catalogue => icone::SQUARES_FOUR,
        Fenetre::BlocActif => icone::CUBE,
        Fenetre::PressePapiers => icone::CLIPBOARD_TEXT,
        Fenetre::Niveaux => icone::BUILDINGS,
        Fenetre::Projet => icone::TREE_VIEW,
        Fenetre::Bibliotheque => icone::BOOKS,
        Fenetre::Echanges => icone::EXPORT,
        Fenetre::Nomenclature => icone::LIST_CHECKS,
    }
}

/// Ce que l'arbre des fenêtres demande à chaque onglet : son titre, son
/// contenu, s'il se ferme, s'il flotte.
struct Visionneuse<'a> {
    e: &'a mut Etat,
    /// Où chaque vue s'est dessinée à cette image.
    cadres: Vec<(u32, egui::Rect)>,
}

impl egui_dock::TabViewer for Visionneuse<'_> {
    type Tab = Fenetre;

    /// Le titre suit l'allure du thème, comme un titre de section : en
    /// capitales sur le site, en casse de phrase ailleurs.
    fn title(&mut self, f: &mut Fenetre) -> egui::WidgetText {
        let nom = match *f {
            Fenetre::Vue(i) => self.e.nom_de_vue(i),
            _ => f.nom().to_string(),
        };
        let nom = match self.e.habit.allure().titres {
            Titres::Capitales => nom.to_uppercase(),
            Titres::DemiGras => nom,
        };
        format!("{}  {nom}", icone_de_fenetre(*f)).into()
    }

    fn ui(&mut self, ui: &mut Ui, f: &mut Fenetre) {
        let e = &mut *self.e;
        match *f {
            // **Rien n'y est dessiné** : la scène est DESSOUS, rendue par la
            // coque dans ce cadre. Le fond n'est pas peint
            // (`clear_background`), la marge est nulle (`tab_style_override`)
            // : le cadre est celui de l'onglet, au point près.
            Fenetre::Vue(i) => self.cadres.push((i, ui.max_rect())),
            Fenetre::Outils => outils(ui, e),
            Fenetre::Options => options(ui, e),
            Fenetre::SousLeCurseur => sous_le_curseur(ui, e),
            Fenetre::Element => fenetre_element(ui, e),
            Fenetre::Selection => selection(ui, e),
            Fenetre::Operation => operations(ui, e),
            Fenetre::Historique => historique(ui, e),
            Fenetre::Palette => palette_de_blocs(ui, e),
            Fenetre::Catalogue => catalogue(ui, e),
            Fenetre::BlocActif => bloc_actif(ui, e),
            Fenetre::PressePapiers => presse_papiers(ui, e),
            Fenetre::Niveaux => niveaux(ui, e),
            Fenetre::Projet => navigateur(ui, e),
            Fenetre::Bibliotheque => plans(ui, e),
            Fenetre::Echanges => echanges(ui, e),
            Fenetre::Nomenclature => nomenclature(ui, e),
        }
    }

    fn id(&mut self, f: &mut Fenetre) -> egui::Id {
        egui::Id::new(("fenêtre", *f))
    }

    fn closeable(&mut self, f: &mut Fenetre) -> bool {
        *f != Fenetre::Vue(VUE_PRINCIPALE)
    }

    /// Fermer l'onglet d'une vue FERME la vue : elle n'existe que là.
    fn on_close(&mut self, f: &mut Fenetre) -> bool {
        if let Fenetre::Vue(i) = *f {
            self.e.fermer_vue(i);
        }
        true
    }

    fn clear_background(&self, f: &Fenetre) -> bool {
        !f.est_une_vue()
    }

    /// Une fenêtre défile en hauteur, jamais en largeur : son contenu se
    /// replie à sa largeur. Une vue ne défile pas, le catalogue a son propre
    /// défilement, qui ne dessine que les rangées visibles.
    fn scroll_bars(&self, f: &Fenetre) -> [bool; 2] {
        [false, !(f.est_une_vue() || *f == Fenetre::Catalogue)]
    }

    /// **Une vue ne flotte pas** : la scène se rend sous l'interface, et une
    /// fenêtre flottante passerait dessous les panneaux qu'elle survole. Pour
    /// une vue sur un autre écran : « Dans une fenêtre du système ».
    fn allowed_in_windows(&self, f: &mut Fenetre) -> bool {
        !f.est_une_vue()
    }

    fn tab_style_override(
        &self,
        f: &Fenetre,
        global: &egui_dock::TabStyle,
    ) -> Option<egui_dock::TabStyle> {
        f.est_une_vue().then(|| {
            let mut s = global.clone();
            s.tab_body.inner_margin = egui::Margin::ZERO;
            s
        })
    }

    fn context_menu(
        &mut self,
        ui: &mut Ui,
        f: &mut Fenetre,
        _: egui_dock::SurfaceIndex,
        _: egui_dock::NodeIndex,
    ) {
        if let Fenetre::Vue(i) = *f {
            menu_de_vue(ui, self.e, i);
        }
    }
}

/// **Le menu d'une vue**, au clic droit sur son onglet : ce qu'elle montre
/// (plan, élévation, orbite — elle devient d'abord l'active : ses bascules
/// sont celles de l'état), son nom, et une fenêtre du système pour un autre
/// écran.
fn menu_de_vue(ui: &mut Ui, e: &mut Etat, id: u32) {
    ui.set_min_width(240.0);
    let r = e.regard_de(id);
    let bascules = [
        (
            BoutonDeVue::Plan,
            Action::VueEnPlan,
            r.is_some_and(|r| r.plan.is_some()),
        ),
        (
            BoutonDeVue::Elevation,
            Action::VueEnElevation,
            r.is_some_and(|r| r.elevation.is_some()),
        ),
        (
            BoutonDeVue::Orbite,
            Action::Orbite,
            r.is_some_and(|r| r.orbite.is_some()),
        ),
    ];
    for (b, a, allume) in bascules {
        let mut bouton = egui::Button::new(format!("{}  {}", b.icone(), b.nom())).selected(allume);
        if let Some(rc) = gestes::raccourci_de(a) {
            bouton = bouton.shortcut_text(rc.combinaison());
        }
        if ui.add(bouton).clicked() {
            e.activer_vue(id);
            e.agir(a);
            ui.close_menu();
        }
    }
    ui.separator();
    let cle = egui::Id::new(("nom de la vue", id));
    let mut nom = ui
        .data(|d| d.get_temp::<String>(cle))
        .unwrap_or_else(|| e.nom_de_vue(id));
    ui.horizontal(|ui| {
        ui.label(RichText::new(icone::PENCIL_SIMPLE).color(pal(ui).texte_3));
        let r = ui.add(egui::TextEdit::singleline(&mut nom).desired_width(170.0));
        if r.changed() {
            if let Err(m) = e.renommer_vue_ouverte(id, &nom) {
                e.message = m;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(cle, nom));
    if id != VUE_PRINCIPALE {
        ui.separator();
        if ui
            .button(format!(
                "{}  Dans une fenêtre du système",
                icone::ARROW_SQUARE_OUT
            ))
            .on_hover_text(
                "La vue quitte la fenêtre de l'application : glissez-la sur un autre écran.",
            )
            .clicked()
        {
            e.detacher_vue(id, true);
            ui.close_menu();
        }
    }
}

/// **Une vue dans une fenêtre du SYSTÈME** — sur un autre écran : une barre
/// à son nom et « Rattacher » ; le reste est la scène, rendue dessous par la
/// coque, et active, ses repères et sa colonne de bascules (`surcouches`).
/// Rend le cadre où la scène se voit, en points.
pub fn dessiner_fenetre_de_vue(ctx: &egui::Context, e: &mut Etat, id: u32) -> egui::Rect {
    habit::suivre(ctx, e.habit, e.mode);
    let p = e.palette();
    egui::TopBottomPanel::top("barre de la vue")
        .frame(
            egui::Frame::none()
                .fill(p.panneau)
                .inner_margin(egui::Margin::symmetric(8.0, 4.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icone::CUBE_FOCUS).color(p.accent));
                ui.label(RichText::new(e.nom_de_vue(id)).strong().color(p.texte));
                if id == e.vue_active {
                    pastille(ui, &p, "active");
                } else {
                    ui.label(
                        RichText::new("la souris sur la vue la rend active")
                            .small()
                            .color(p.texte_3),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(format!("{}  Rattacher", icone::ARROW_SQUARE_IN))
                        .on_hover_text("Ramener la vue parmi les fenêtres de l'application.")
                        .clicked()
                    {
                        e.detacher_vue(id, false);
                    }
                });
            });
        });
    let vue = ctx.available_rect();
    if e.vue_active == id {
        surcouches(ctx, e, vue);
    }
    vue
}

/// Ce qu'une tête de niveau demande — appliqué APRÈS la boucle : on ne
/// change pas les niveaux qu'on est en train de tracer.
enum GesteDeNiveau {
    Activer(usize),
    Glisser(usize, f32),
}

/// **Les lignes de niveau de l'élévation** — les niveaux de Revit sur une
/// coupe : un trait à la hauteur de chaque niveau, et sa TÊTE au bout droit
/// de la vue, le nom et la hauteur. Le niveau où l'on bâtit en trait plein,
/// couleur d'accent ; les autres en tirets. Un clic sur la tête y bâtit ; la
/// glisser change la hauteur du niveau, et le plan suit s'il le portait.
///
/// Le trait se peint sous les panneaux, rogné à la vue ; la tête est une
/// zone d'egui, donc un clic sur elle ne part pas aux outils.
fn lignes_de_niveau(ctx: &egui::Context, e: &mut Etat, vue: egui::Rect) {
    if e.lignes_de_niveau.is_empty() {
        return;
    }
    let p = e.palette();
    let a = e.habit.allure();
    // La vue est l'écran de la caméra qui a relevé les lignes : leurs NDC
    // se lisent dans SON cadre, et le trait s'y rogne.
    let (ecran, zone) = (vue, vue);
    let aspect = ecran.width() / ecran.height().max(1.0);
    let ndc_du_point = |y: f32| 1.0 - 2.0 * (y - ecran.top()) / ecran.height().max(1.0);
    let peintre = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("lignes de niveau"),
        ))
        .with_clip_rect(zone);
    let mut geste = None;
    for l in &e.lignes_de_niveau {
        let y = ecran.top() + (1.0 - l.ndc_y) * 0.5 * ecran.height();
        let couleur = if l.porte_le_plan { p.accent } else { p.texte_2 };
        let bouts = [egui::pos2(zone.left(), y), egui::pos2(zone.right(), y)];
        if l.porte_le_plan {
            peintre.line_segment(bouts, egui::Stroke::new(1.5_f32, couleur));
        } else {
            peintre.extend(egui::Shape::dashed_line(
                &bouts,
                egui::Stroke::new(1.0_f32, couleur),
                8.0,
                5.0,
            ));
        }
        let id = egui::Id::new(("tête de niveau", l.niveau));
        let tete = egui::Area::new(id)
            .pivot(egui::Align2::RIGHT_CENTER)
            .fixed_pos(egui::pos2(zone.right() - 10.0, y))
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(p.panneau)
                    .stroke(egui::Stroke::new(habit::TRAIT, couleur))
                    .rounding(a.rayon)
                    .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{} · y {}", l.nom, l.y))
                                .small()
                                .color(if l.porte_le_plan { p.texte } else { p.texte_2 }),
                        )
                    })
                    .response
            })
            .inner
            .interact(egui::Sense::click_and_drag())
            .on_hover_text("clic : bâtir sur ce niveau · glisser : changer sa hauteur");
        // L'écart entre la souris et la ligne, pris là où le bouton s'est
        // ENFONCÉ — egui ne reconnaît un glisser qu'après quelques points de
        // mouvement, et le prendre à ce moment-là perdrait ces points. Sans
        // écart, la ligne sauterait sous la souris : de vingt blocs, de loin.
        if tete.drag_started() {
            if let Some(o) = ctx.input(|i| i.pointer.press_origin()) {
                ctx.data_mut(|d| d.insert_temp(id, o.y - y));
            }
        }
        if tete.dragged() {
            if let Some(m) = tete.interact_pointer_pos() {
                let ecart = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
                geste = Some(GesteDeNiveau::Glisser(l.niveau, ndc_du_point(m.y - ecart)));
            }
        } else if tete.clicked() {
            geste = Some(GesteDeNiveau::Activer(l.niveau));
        }
    }
    match geste {
        Some(GesteDeNiveau::Activer(i)) => e.activer_niveau(i),
        Some(GesteDeNiveau::Glisser(i, ndc_y)) => e.glisser_niveau(i, ndc_y, aspect),
        None => {}
    }
}

/// Ce qu'une étiquette de note demande — appliqué APRÈS la boucle : on ne
/// retire pas une note de la liste qu'on est en train de dessiner.
enum GesteDeNote {
    Choisir(usize),
    Glisser(usize, [f32; 2]),
    Retirer(usize),
}

/// La largeur où le texte d'une étiquette passe à la ligne, en points : une
/// note de quatre-vingts caractères tient en trois lignes, sans couvrir la
/// moitié de la vue.
const LARGEUR_D_ETIQUETTE: f32 = 200.0;

/// **Les notes dans la vue** — les étiquettes de Revit, le texte à repère de
/// SketchUp : une flèche dont la pointe est sur la face annotée, et le texte
/// à son décalage d'écran. Les repères viennent de l'état, relevés avec la
/// caméra (`Etat::reperes_de_notes`) : l'interface ne fabrique pas de
/// caméra.
///
/// La flèche se peint sous les panneaux, rognée à la vue, avec un liseré qui
/// la détache de n'importe quel bloc ; l'étiquette est une zone d'egui, donc
/// un clic sur elle ne part pas aux outils. Glisser la place, un clic la
/// choisit (la fiche montre son texte), le clic droit propose de la retirer.
fn etiquettes_de_notes(ctx: &egui::Context, e: &mut Etat, vue: egui::Rect) {
    if e.reperes_de_notes.is_empty() {
        return;
    }
    let p = e.palette();
    let a = e.habit.allure();
    let (ecran, zone) = (vue, vue);
    let peintre = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("flèches des notes"),
        ))
        .with_clip_rect(zone);
    let liseré = egui::Stroke::new(3.5_f32, p.fenetre);
    let mut geste = None;
    for r in &e.reperes_de_notes {
        let pointe = egui::pos2(
            ecran.left() + (r.ndc[0] + 1.0) * 0.5 * ecran.width(),
            ecran.top() + (1.0 - r.ndc[1]) * 0.5 * ecran.height(),
        );
        // Une pointe sous un panneau désignerait ce qu'on ne voit pas.
        if !zone.contains(pointe) {
            continue;
        }
        // Cachée, elle pâlit : elle dit où est la note sans prétendre qu'on
        // en voit la face.
        let pale = |c: Color32| if r.cachee { c.gamma_multiply(0.55) } else { c };
        let couleur = pale(if r.choisie { p.accent } else { p.texte });
        // Le décalage désigne le CENTRE de l'étiquette : elle se place d'un
        // côté ou de l'autre de sa pointe sans qu'aucun bord ne la désigne.
        let centre = pointe + egui::vec2(r.decalage[0] as f32, r.decalage[1] as f32);
        let id = egui::Id::new(("note", r.note));
        let etiquette = egui::Area::new(id)
            .pivot(egui::Align2::CENTER_CENTER)
            .fixed_pos(centre)
            .constrain_to(zone)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pale(p.fenetre))
                    .stroke(egui::Stroke::new(
                        habit::TRAIT,
                        pale(if r.choisie { p.accent } else { p.ligne_forte }),
                    ))
                    .rounding(a.rayon)
                    .inner_margin(egui::Margin::symmetric(7.0, 3.0))
                    .show(ui, |ui| {
                        ui.set_max_width(LARGEUR_D_ETIQUETTE);
                        ui.add(
                            egui::Label::new(RichText::new(&r.texte).small().color(pale(p.texte)))
                                .wrap()
                                .selectable(false),
                        )
                    })
                    .response
            })
            .inner
            .interact(egui::Sense::click_and_drag())
            .on_hover_text(if r.cachee {
                "derrière quelque chose : sa face ne se voit pas d'ici\nglisser : placer \
                 l'étiquette · clic : choisir · clic droit : retirer"
            } else {
                "glisser : placer l'étiquette · clic : choisir · clic droit : retirer"
            });
        // L'écart entre la souris et le centre, pris là où le bouton s'est
        // ENFONCÉ — comme la tête d'un niveau : sans lui, l'étiquette
        // sauterait sous la souris au premier mouvement.
        if etiquette.drag_started() {
            if let Some(o) = ctx.input(|i| i.pointer.press_origin()) {
                ctx.data_mut(|d| d.insert_temp(id, o - centre));
            }
        }
        if etiquette.dragged() {
            if let Some(m) = etiquette.interact_pointer_pos() {
                let ecart = ctx
                    .data(|d| d.get_temp::<egui::Vec2>(id))
                    .unwrap_or_default();
                let d = m - ecart - pointe;
                geste = Some(GesteDeNote::Glisser(r.note, [d.x, d.y]));
            }
        } else if etiquette.clicked() {
            geste = Some(GesteDeNote::Choisir(r.note));
        }
        etiquette.context_menu(|ui| {
            if ui
                .button(format!("{}  Modifier le texte", icone::PENCIL_SIMPLE))
                .clicked()
            {
                geste = Some(GesteDeNote::Choisir(r.note));
                ui.close_menu();
            }
            if ui.button(format!("{}  Retirer", icone::TRASH)).clicked() {
                geste = Some(GesteDeNote::Retirer(r.note));
                ui.close_menu();
            }
        });
        // La flèche, de l'étiquette à la pointe : son trait part du point du
        // cadre le plus proche, et s'arrête au talon de la tête, pour que la
        // pointe reste nette. Une étiquette posée SUR sa pointe n'en a pas.
        let bord = etiquette.rect.clamp(pointe);
        let longueur = (pointe - bord).length();
        if longueur > 1.0 {
            let sens = (pointe - bord) / longueur;
            let tete = longueur.min(9.0);
            let talon = pointe - sens * tete;
            let travers = egui::vec2(-sens.y, sens.x) * (tete * 0.45);
            if r.cachee {
                peintre.extend(egui::Shape::dashed_line(
                    &[bord, talon],
                    egui::Stroke::new(1.5_f32, couleur),
                    5.0,
                    4.0,
                ));
            } else {
                peintre.line_segment([bord, talon], liseré);
                peintre.line_segment([bord, talon], egui::Stroke::new(1.5_f32, couleur));
            }
            peintre.add(egui::Shape::convex_polygon(
                vec![pointe, talon + travers, talon - travers],
                couleur,
                egui::Stroke::new(1.0_f32, p.fenetre),
            ));
        } else {
            peintre.circle(pointe, 3.5, couleur, egui::Stroke::new(1.5_f32, p.fenetre));
        }
    }
    match geste {
        Some(GesteDeNote::Choisir(i)) => e.choisir_note(i),
        Some(GesteDeNote::Glisser(i, d)) => e.glisser_note(i, d),
        Some(GesteDeNote::Retirer(i)) => e.retirer_note(i),
        None => {}
    }
}

/// **Le contour du lasso** pendant qu'on le trace, par-dessus la scène : un
/// trait de la couleur de ce qu'il fera — vert qui prend, rouge qui retire.
/// Les points sont en pixels PHYSIQUES (ceux de la souris) ; egui dessine en
/// points, d'où la division par l'échelle.
fn trace_du_lasso(ctx: &egui::Context, e: &Etat, vue: egui::Rect) {
    let Some(l) = &e.lasso else { return };
    let p = e.palette();
    let k = ctx.pixels_per_point().max(0.1);
    // Les points sont comptés depuis le coin de la VUE, qui est l'écran du
    // relevé (`finir_lasso`).
    let points: Vec<egui::Pos2> = l
        .points
        .iter()
        .map(|q| vue.min + egui::vec2(q[0] / k, q[1] / k))
        .collect();
    if points.len() < 2 {
        return;
    }
    let couleur = match l.combinaison {
        gestes::Combinaison::Retirer => p.attention,
        _ => p.ok,
    };
    let peintre = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("lasso"),
    ));
    // Le trait, puis sa fermeture en pointillé : ce qui sera
    // pris est ce qui est ENTOURÉ, et le dernier côté se referme tout seul.
    peintre.add(egui::Shape::line(
        points.clone(),
        egui::Stroke::new(1.5_f32, couleur),
    ));
    let (a, b) = (points[points.len() - 1], points[0]);
    peintre.extend(egui::Shape::dashed_line(
        &[a, b],
        egui::Stroke::new(1.0_f32, couleur.gamma_multiply(0.7)),
        4.0,
        4.0,
    ));
}

/// **La mesure écrite DANS la vue**, au milieu de son trait — ce que
/// SketchUp affiche au bout du mètre. Le repère vient de l'état, relevé avec
/// la caméra à chaque image : l'interface ne fabrique pas de caméra. Le
/// cadre prend la couleur du trait, celle de son axe quand il n'en suit
/// qu'un — la même table que les lignes 3D (`scene::COULEURS_D_AXE`), pour
/// que l'étiquette et le trait disent la même chose.
fn etiquette_du_metre(ctx: &egui::Context, e: &Etat, vue: egui::Rect) {
    let (Some(m), Some(ndc)) = (e.metre, e.repere_metre) else {
        return;
    };
    // Hors champ, rien : une étiquette collée au bord désignerait un point
    // qu'on ne voit pas.
    if ndc[0].abs() > 1.0 || ndc[1].abs() > 1.0 {
        return;
    }
    let p = e.palette();
    let ecran = vue;
    let ou = egui::pos2(
        ecran.left() + (ndc[0] + 1.0) * 0.5 * ecran.width(),
        ecran.top() + (1.0 - ndc[1]) * 0.5 * ecran.height() - 18.0,
    );
    let cadre = match m.axe() {
        Some(k) => {
            let (r, g, b) = crate::scene::COULEURS_D_AXE[k];
            Color32::from_rgb(r, g, b)
        }
        None => p.ligne_forte,
    };
    let peintre = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("metre"),
    ));
    let texte = peintre.layout_no_wrap(m.texte(), egui::FontId::proportional(13.0), p.texte);
    let rect = egui::Rect::from_center_size(ou, texte.size() + egui::vec2(16.0, 8.0));
    peintre.rect_filled(rect, 6.0, p.panneau);
    peintre.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(if m.fige { 1.5_f32 } else { 1.0 }, cadre),
    );
    peintre.galley(rect.center() - texte.size() / 2.0, texte, p.texte);
}

// ── les barres ──────────────────────────────────────────────────────────────

/// **La barre du haut** : la marque, les MENUS, le mode, le monde ouvert —
/// et à droite ce qu'on fait sans y penser, annuler, refaire, écrire.
fn barre(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(icone::CUBE_TRANSPARENT)
                .size(18.0)
                .color(p.accent),
        );
        ui.label(
            RichText::new("titiforge")
                .family(habit::famille_titre(ui.ctx()))
                .size(15.0)
                .color(p.texte),
        );
        ui.add_space(6.0);
        // Le style des menus d'egui, SANS `menu::bar` : celle-ci prend toute
        // la largeur, et poussait hors de la barre le mode, le monde et les
        // boutons de droite — sans rien dire, une absence de plus.
        ui.scope(|ui| {
            let s = ui.style_mut();
            s.spacing.button_padding = egui::vec2(6.0, 2.0);
            s.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            s.visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
            s.visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
            s.visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
            menus(ui, e);
        });
        ui.add_space(6.0);
        commutateur_de_mode(ui, e, &p);
        ui.add_space(6.0);

        // Le monde ouvert, sous le nom que le jeu lui donne.
        let nom = e.nom_du_monde.clone().unwrap_or_else(|| {
            if e.editable {
                "monde sans nom".into()
            } else {
                "fixture — aucun monde ouvert".into()
            }
        });
        ui.label(RichText::new(icone::GLOBE_HEMISPHERE_WEST).color(p.texte_3));
        ui.add(egui::Label::new(RichText::new(nom).color(p.texte_2)).truncate());
        if e.monde_vide {
            pastille(ui, &p, "monde vide").on_hover_text(
                "Une opération y CRÉE les chunks qui manquent : pas de bord sur \
                 les côtés, seulement la hauteur du jeu.",
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if e.editable {
                ecrire(ui, e, &p);
            }
            let actif = e.editable && !e.occupe;
            if ui
                .add_enabled(actif, bouton_icone(icone::ARROW_CLOCKWISE))
                .on_hover_text(aide_d_action("Refaire", Action::Refaire))
                .clicked()
            {
                e.agir(Action::Refaire);
            }
            if ui
                .add_enabled(actif, bouton_icone(icone::ARROW_COUNTER_CLOCKWISE))
                .on_hover_text(aide_d_action("Annuler", Action::Annuler))
                .clicked()
            {
                e.agir(Action::Annuler);
            }
        });
    });
}

/// **Les menus**, ceux d'une application : ce que les boutons font aussi,
/// rangé là où on le cherche — et l'affichage, qui n'a rien à faire dans
/// l'inspecteur d'un outil.
fn menus(ui: &mut Ui, e: &mut Etat) {
    ui.menu_button("Fichier", |ui| {
        if ui
            .button(format!("{}  Ouvrir un monde…", icone::FOLDER_OPEN))
            .clicked()
        {
            e.accueil.ouvert = true;
            ui.close_menu();
        }
        if e.editable {
            ui.separator();
            etiquette(ui, &pal(ui), "Écrire dans la save");
            ecrire_contenu(ui, e);
        }
        ui.separator();
        // Pas de raccourci : aucune touche ne quitte (`Reaction`). Le
        // travail non écrit reste dans la copie, et se reprend.
        if ui
            .button(format!("{}  Quitter", icone::SIGN_OUT))
            .on_hover_text(
                "Fermer titiforge. Ce qui n'est pas écrit dans la save reste dans \
                 la copie de travail, et se reprend au prochain lancement.",
            )
            .clicked()
        {
            e.quitter = true;
            ui.close_menu();
        }
    });
    ui.menu_button("Édition", |ui| {
        ui.set_min_width(260.0);
        let actif = e.editable && !e.occupe;
        let sel = actif && e.selection.boite().is_some();
        let a = icone::ARROW_COUNTER_CLOCKWISE;
        entree_d_action(ui, e, actif, a, "Annuler", Action::Annuler);
        entree_d_action(
            ui,
            e,
            actif,
            icone::ARROW_CLOCKWISE,
            "Refaire",
            Action::Refaire,
        );
        ui.separator();
        entree_d_action(ui, e, sel, icone::COPY, "Copier", Action::Copier);
        entree_d_action(
            ui,
            e,
            sel && actif,
            icone::SCISSORS,
            "Couper",
            Action::Couper,
        );
        entree_d_action(
            ui,
            e,
            actif,
            icone::CLIPBOARD_TEXT,
            "Coller",
            Action::Outil(Outil::Coller),
        );
        entree_d_action(
            ui,
            e,
            actif && e.presse.taille.is_some(),
            icone::BOOKMARK_SIMPLE,
            "Ranger dans la bibliothèque…",
            Action::RangerPlan,
        );
        ui.separator();
        // Ce qu'on a en main (Coller, Composant) tourne aussi par ces
        // touches : l'entrée le dit, plutôt que d'annoncer la sélection.
        let (tourner, retourner) = if e.pose_en_main() {
            ("Tourner la pose", "Retourner la pose")
        } else {
            ("Tourner sur place", "Retourner sur place")
        };
        let en_main = actif && e.pose_en_main();
        entree_d_action(
            ui,
            e,
            sel || en_main,
            icone::ARROWS_CLOCKWISE,
            tourner,
            Action::Tourner,
        );
        entree_d_action(
            ui,
            e,
            sel || en_main,
            icone::FLIP_HORIZONTAL,
            retourner,
            Action::Retourner,
        );
        entree_d_action(
            ui,
            e,
            sel,
            icone::COPY_SIMPLE,
            "Dupliquer à côté",
            Action::Dupliquer,
        );
        ui.separator();
        let f = format!("Remplir de « {} »", gestes::nom_court(&e.bloc_tirage));
        // Le ROULEAU : le pot, dans tous les logiciels de dessin, remplit ce
        // qui est RELIÉ — c'est l'outil Pot de peinture.
        entree_d_action(ui, e, sel, icone::PAINT_ROLLER, &f, Action::Remplir);
        entree_d_action(ui, e, sel, icone::ERASER, "Vider (de l'air)", Action::Vider);
        let d = e.selection.boite().is_some();
        entree_d_action(
            ui,
            e,
            d,
            icone::SELECTION_SLASH,
            "Tout désélectionner",
            Action::ToutDeselectionner,
        );
        ui.separator();
        if ui
            .add(
                egui::Button::new(format!("{}  Pipette", icone::EYEDROPPER))
                    .shortcut_text("Alt+clic"),
            )
            .clicked()
        {
            e.armer_pipette(true);
            ui.close_menu();
        }
    });
    ui.menu_button("Affichage", |ui| {
        ui.set_min_width(250.0);
        affichage(ui, e);
    });
    ui.menu_button("Fenêtre", |ui| {
        ui.set_min_width(270.0);
        menu_fenetre(ui, e);
    });
    ui.menu_button("Aide", |ui| {
        ui.set_min_width(330.0);
        raccourcis(ui);
    });
}

/// **Le menu Fenêtre** : chaque fenêtre qui a un sens dans ce mode, en
/// évidence si elle est ouverte — un clic la ferme, ou la rouvre là où on la
/// cherche ; puis les vues — une de plus ici, ou dans une fenêtre du
/// système pour un autre écran — ; et la disposition par défaut du mode.
fn menu_fenetre(ui: &mut Ui, e: &mut Etat) {
    let m = e.mode;
    for f in Fenetre::PANNEAUX.into_iter().filter(|f| f.permise(m)) {
        let ouverte = e.disposition.ouverte(m, f);
        let b =
            egui::Button::new(format!("{}  {}", icone_de_fenetre(f), f.nom())).selected(ouverte);
        if ui.add(b).clicked() {
            e.disposition.basculer(m, f);
            ui.close_menu();
        }
    }
    ui.separator();
    if ui
        .button(format!("{}  Nouvelle vue", icone::COLUMNS))
        .on_hover_text(
            "Une vue de plus, à côté de la principale : ce qu'elle montre se règle à part — \
             la souris sur une vue la rend active.",
        )
        .clicked()
    {
        e.ouvrir_une_vue(false);
        ui.close_menu();
    }
    if ui
        .button(format!(
            "{}  Nouvelle vue dans une fenêtre",
            icone::ARROW_SQUARE_OUT
        ))
        .on_hover_text("Une vue dans une fenêtre du système, à glisser sur un autre écran.")
        .clicked()
    {
        e.ouvrir_une_vue(true);
        ui.close_menu();
    }
    for id in e.vues_detachees() {
        let t = format!(
            "{}  Rattacher « {} »",
            icone::ARROW_SQUARE_IN,
            e.nom_de_vue(id)
        );
        if ui.button(t).clicked() {
            e.detacher_vue(id, false);
            ui.close_menu();
        }
    }
    ui.separator();
    if ui
        .button(format!("{}  Réinitialiser la disposition", icone::LAYOUT))
        .on_hover_text(format!(
            "Remettre les fenêtres du {} là où elles étaient au premier lancement.",
            crate::etat::nom_du_mode(m)
        ))
        .clicked()
    {
        e.disposition.reinitialiser(m);
        ui.close_menu();
    }
}

/// **Une entrée de menu passe par `agir`** — le chemin du clavier : un menu
/// qui referait l'action à sa façon finirait par ne pas faire la même chose.
/// Son raccourci s'écrit depuis LA table, jamais recopié.
fn entree_d_action(ui: &mut Ui, e: &mut Etat, actif: bool, ic: &str, nom: &str, a: Action) {
    let mut b = egui::Button::new(format!("{ic}  {nom}"));
    if let Some(r) = gestes::raccourci_de(a) {
        b = b.shortcut_text(r.combinaison());
    }
    if ui.add_enabled(actif, b).clicked() {
        e.agir(a);
        ui.close_menu();
    }
}

/// Une bulle d'aide qui dit le raccourci, lu dans la table.
fn aide_d_action(nom: &str, a: Action) -> String {
    match gestes::raccourci_de(a) {
        Some(r) => format!("{nom} — {}", r.combinaison()),
        None => nom.to_string(),
    }
}

/// **Les raccourcis, tels que la table les déclare.** Les neuf cases de la
/// barre tiennent sur une ligne, les neuf vues aussi : elles disent la même
/// chose neuf fois.
fn raccourcis(ui: &mut Ui) {
    let p = pal(ui);
    etiquette(ui, &p, "Raccourcis");
    egui::Grid::new("raccourcis")
        .num_columns(2)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            for r in gestes::RACCOURCIS
                .iter()
                .filter(|r| !matches!(r.action, Action::Case(i) | Action::Vue(i) if i > 0))
            {
                let (touche, texte) = match r.action {
                    Action::Case(_) => ("1 … 9".to_string(), "Prendre la case de la barre".into()),
                    Action::Vue(_) => ("Ctrl+1 … 9".to_string(), "Aller à la vue 1 … 9".into()),
                    _ => (r.combinaison(), r.libelle()),
                };
                ui.label(RichText::new(touche).monospace().color(p.accent));
                ui.label(texte);
                ui.end_row();
            }
        });
    ui.separator();
    etiquette(ui, &p, "Souris");
    for t in [
        "molette enfoncée : tourner · + Maj : panoramique",
        "molette roulée : avancer",
        "Alt + clic gauche : pipette",
        "pendant un tracé, des CHIFFRES : la longueur du segment",
    ] {
        ui.label(RichText::new(t).small().color(p.texte_2));
    }
}

/// **Le commutateur de mode** : deux grands segments, le MONDE et le DESSIN,
/// nommés d'après ce qu'ils font. Le segment choisi se remplit de l'accent
/// de SON mode — celui qui habille alors l'écran entier —, donc on voit d'un
/// coup d'œil où l'on est. La bulle dit ce que chacun fait, et d'où il
/// vient : Axiom pour le Monde, SketchUp et Revit pour le Dessin.
fn commutateur_de_mode(ui: &mut Ui, e: &mut Etat, p: &Palette) {
    // Des coins CONCENTRIQUES : le cadre arrondit de la marge en plus de ses
    // segments, sinon le segment choisi ne suit plus le bord qui l'entoure.
    let rayon = allure(ui).rayon;
    egui::Frame::none()
        .fill(p.champ)
        .stroke(egui::Stroke::new(habit::TRAIT, p.ligne))
        .rounding(rayon + 2.0)
        .inner_margin(egui::Margin::same(2.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (m, ic) in [
                (Mode::Edition, icone::CUBE_FOCUS),
                (Mode::Conception, icone::PENCIL_RULER),
            ] {
                let choisi = e.mode == m;
                let sienne = e.habit.palette_du_mode(m);
                let nom = crate::etat::nom_du_mode(m);
                let texte = RichText::new(format!("{ic}  {nom}"))
                    .family(habit::famille_titre(ui.ctx()))
                    .color(if choisi { sienne.sur_accent } else { p.texte_2 });
                let b = egui::Button::new(texte)
                    .fill(if choisi {
                        sienne.accent_plein
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(egui::Stroke::NONE)
                    .rounding(rayon)
                    .min_size(egui::vec2(LARGEUR_SEGMENT_DE_MODE, 0.0));
                let aide = format!("{nom} — {}", crate::etat::aide_du_mode(m));
                if ui.add(b).on_hover_text(aide).clicked() {
                    e.choisir_mode(m);
                }
            }
        });
}

/// La largeur d'un segment du commutateur : les deux segments font la même,
/// sinon le plus court se lirait comme le moins important.
const LARGEUR_SEGMENT_DE_MODE: f32 = 92.0;

/// **Écrire dans la save** : le bouton principal, et sous lui ce qu'il faut
/// confirmer. Un bouton qui écrit dans le monde de quelqu'un ne part pas sur
/// un seul clic.
fn ecrire(ui: &mut Ui, e: &mut Etat, p: &Palette) {
    let r = ui
        .add_enabled(
            !e.occupe,
            bouton_principal(p, &format!("{}  Écrire dans la save", icone::FLOPPY_DISK)),
        )
        .on_hover_text(
            "Refuse si le jeu tient le monde, SAUVEGARDE en copie horodatée, puis \
             écrit. Dans cet ordre.",
        );
    let id = ui.make_persistent_id("ecrire-dans-la-save");
    if r.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    egui::popup_below_widget(
        ui,
        id,
        &r,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(300.0);
            ecrire_contenu(ui, e);
        },
    );
}

/// Ce que l'écriture demande de confirmer — le même dans le menu et sous le
/// bouton : deux textes écrits deux fois finiraient par se contredire.
fn ecrire_contenu(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.add(Interrupteur::new(&mut e.jeu_ferme, "Minecraft est fermé"));
    ui.label(
        RichText::new(
            "Hors Windows, le verrou de la save est consultatif : une ouverture \
             réussie ne prouve rien. C'est donc à vous de le dire.",
        )
        .small()
        .color(p.texte_3),
    );
    ui.label(
        RichText::new(
            "Jusque-là tout se fait sur une COPIE de travail : la save n'est pas touchée.",
        )
        .small()
        .color(p.texte_3),
    );
    if ui
        .add_enabled(
            e.jeu_ferme && !e.occupe,
            bouton_principal(&p, "Sauvegarder, puis écrire"),
        )
        .clicked()
    {
        e.demande = Some(crate::moteur::Commande::Ecrire {
            confirme_sans_verrou: e.jeu_ferme,
        });
        ui.memory_mut(|m| m.close_popup());
        ui.close_menu();
    }
}

/// **La barre d'état**, en bas, comme celle d'Axiom : ce que font les
/// boutons à gauche, ce que la dernière action a dit au milieu, et à droite
/// où l'on vise, le plan, le moteur.
fn barre_d_etat(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        // La légende vient de l'OUTIL, pas d'une phrase écrite à côté : deux
        // constantes indépendantes finissent par diverger, et une barre qui
        // annonce le mauvais bouton est pire qu'une barre muette.
        let legende = e.legende();
        ui.label(RichText::new(icone::MOUSE).color(p.texte_3));
        ui.label(RichText::new(legende).small().color(p.texte_2));
        // Ce qu'on est en train de faire, en NOMBRES : SketchUp affiche la
        // longueur pendant le geste, et c'est la moitié de sa précision.
        if !e.saisie.vide() {
            let quoi = if e.tirage.is_some() {
                "distance"
            } else if e.extrusion.is_some() || e.volume_en_main.poussee.is_some() {
                "couches"
            } else {
                e.mode_de_trace.grandeur().nom()
            };
            pastille(ui, &p, &format!("{quoi} {} — Entrée", e.saisie.lisible()));
        }
        if let Some(t) = &e.tirage {
            pastille(ui, &p, &format!("tirage : {} bloc(s)", t.blocs));
        }
        if let Some(x) = &e.extrusion {
            pastille(ui, &p, &format!("extrusion : {} couche(s)", x.couches));
        }
        if let Some(t) = &e.trait_en_cours {
            pastille(ui, &p, &format!("trait : {} cases", t.trait_.cases().len()));
        }
        // La symétrie survit aux changements d'outil : la dire ici, c'est
        // ce qui empêche de peindre en double sans le savoir — ou de croire
        // peindre en double avec un outil qu'elle ne répète pas.
        if let Some(o) = e.outil_en_main() {
            if let Some(Ok(s)) = e.symetrie.symetrie() {
                let pour = if o.repete_en_symetrie() || o == Outil::Symetrie {
                    ""
                } else {
                    " · pas cet outil"
                };
                pastille(ui, &p, &format!("symétrie ×{}{pour}", s.nombre()));
            }
        }
        // La répartition de la caméra est FIXE, et écrite là où on la lit
        // sans chercher : la caméra a un bouton à elle, qu'aucun outil ne
        // prend.
        if let Some(v) = &e.en_elevation {
            let axe = ["x", "y", "z"][v.regard().axe()];
            pastille(
                ui,
                &p,
                &format!(
                    "élévation {} · coupe {axe} {} · {:.0} blocs de haut",
                    v.facade().nom(),
                    v.profondeur(),
                    2.0 * v.demi
                ),
            );
            ui.label(
                RichText::new(
                    "· molette enfoncée : quart de tour · +Maj : glisser · rouler : zoomer · \
                     Z/W, S : pousser la coupe",
                )
                .small()
                .color(p.texte_3),
            );
        } else if let Some(v) = &e.en_plan {
            let coupe = match e.hauteur_de_coupe() {
                Some(c) => format!("coupe y {c}"),
                None => "sans coupe".into(),
            };
            pastille(
                ui,
                &p,
                &format!("plan · {coupe} · {:.0} blocs de haut", 2.0 * v.demi),
            );
            ui.label(
                RichText::new("· molette enfoncée : pivoter · +Maj : glisser · rouler : zoomer")
                    .small()
                    .color(p.texte_3),
            );
        } else if let Some(o) = &e.orbite {
            pastille(
                ui,
                &p,
                &format!("orbite · à {:.0} blocs du point", o.distance),
            );
            ui.label(
                RichText::new(
                    "· molette enfoncée : tourner autour · +Maj : glisser · rouler : approcher \
                     · double-clic de molette : un autre point · F7 : vol libre",
                )
                .small()
                .color(p.texte_3),
            );
        } else {
            ui.label(
                RichText::new(
                    "· molette enfoncée : tourner · +Maj : panoramique · rouler : avancer · F7 \
                     : orbite",
                )
                .small()
                .color(p.texte_3),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if e.occupe {
                ui.label(
                    RichText::new("le moteur travaille…")
                        .small()
                        .color(p.attention),
                );
                ui.add(egui::Spinner::new().size(12.0).color(p.attention));
            } else {
                ui.label(RichText::new("prêt").small().color(p.texte_3));
                ui.label(RichText::new(icone::CHECK_CIRCLE).color(p.ok));
            }
            ui.separator();
            if let Some(c) = e.vise.case {
                ui.label(
                    RichText::new(format!("x {}  y {}  z {}", c.x, c.y, c.z))
                        .monospace()
                        .color(p.texte_2),
                );
                ui.label(RichText::new(icone::CROSSHAIR).color(p.texte_3));
                ui.separator();
            }
            // Le plan de référence, réglable sans ouvrir de menu : dans un
            // monde vide, c'est ce qu'on vise.
            if e.plan.actif {
                ui.add(
                    egui::DragValue::new(&mut e.plan.y)
                        .speed(0.25)
                        .range(PLAN_Y.0..=PLAN_Y.1)
                        .prefix("plan  y "),
                )
                .on_hover_text(
                    "Le plan de référence : ce que vise un rayon qui ne touche aucun bloc.",
                );
                ui.separator();
            }
            // Ce que la dernière action a dit — ou, sans rien d'autre à dire,
            // pourquoi les boutons sont gris.
            let message = if !e.message.is_empty() {
                e.message.clone()
            } else if !e.editable {
                "La fixture n'a pas de save derrière elle : rien à éditer — Fichier › \
                 Ouvrir un monde…"
                    .to_string()
            } else {
                String::new()
            };
            if !message.is_empty() {
                ui.add(egui::Label::new(RichText::new(&message).small().color(p.texte)).truncate())
                    .on_hover_text(&message);
            }
        });
    });
}

/// **Ce qu'on allume ou éteint dans la vue** — au bas de la fenêtre Outils,
/// et dans la barre d'une vue ouverte dans une fenêtre du système.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoutonDeVue {
    /// La vue en plan — F5.
    Plan,
    /// L'élévation — F6.
    Elevation,
    /// L'orbite autour du point visé — F7.
    Orbite,
    /// Le plan de référence.
    Reference,
    /// La vue 3D coupée au-dessus de la couche — F8.
    Coupe,
    /// Le quadrillage des fichiers .mca.
    Mca,
    /// Le quadrillage des chunks.
    Chunks,
}

impl BoutonDeVue {
    /// Tous, dans l'ordre de la fenêtre Outils.
    pub const TOUS: [BoutonDeVue; 7] = [
        BoutonDeVue::Plan,
        BoutonDeVue::Elevation,
        BoutonDeVue::Orbite,
        BoutonDeVue::Reference,
        BoutonDeVue::Coupe,
        BoutonDeVue::Mca,
        BoutonDeVue::Chunks,
    ];

    pub fn icone(self) -> &'static str {
        match self {
            BoutonDeVue::Plan => icone::BLUEPRINT,
            BoutonDeVue::Elevation => icone::BUILDING_OFFICE,
            BoutonDeVue::Orbite => icone::PLANET,
            BoutonDeVue::Reference => icone::STACK,
            BoutonDeVue::Coupe => icone::KNIFE,
            BoutonDeVue::Mca => icone::GRID_FOUR,
            BoutonDeVue::Chunks => icone::SQUARES_FOUR,
        }
    }

    /// Son nom, dans le menu d'une vue.
    pub fn nom(self) -> &'static str {
        match self {
            BoutonDeVue::Plan => "Vue en plan",
            BoutonDeVue::Elevation => "Élévation",
            BoutonDeVue::Orbite => "Orbite",
            BoutonDeVue::Reference => "Plan de référence",
            BoutonDeVue::Coupe => "Couper la vue 3D",
            BoutonDeVue::Mca => "Fichiers .mca",
            BoutonDeVue::Chunks => "Chunks",
        }
    }

    fn allume(self, e: &Etat) -> bool {
        match self {
            BoutonDeVue::Plan => e.en_plan.is_some(),
            BoutonDeVue::Elevation => e.en_elevation.is_some(),
            BoutonDeVue::Orbite => e.orbite.is_some(),
            BoutonDeVue::Reference => e.plan.actif,
            BoutonDeVue::Coupe => e.coupe_3d,
            BoutonDeVue::Mca => e.quadrillage.mca.is_some(),
            BoutonDeVue::Chunks => e.quadrillage.chunks.is_some(),
        }
    }

    fn aide(self) -> String {
        match self {
            BoutonDeVue::Plan => aide_d_action(
                "Vue en plan, coupée au niveau — ou retour au vol",
                Action::VueEnPlan,
            ),
            BoutonDeVue::Elevation => aide_d_action(
                "Élévation face au regard, coupée verticalement — ou retour au vol",
                Action::VueEnElevation,
            ),
            BoutonDeVue::Orbite => aide_d_action(
                "Tourner autour du point sous la souris, à la souris seule — ou revenir au \
                 vol libre (double-clic de molette : un autre point)",
                Action::Orbite,
            ),
            BoutonDeVue::Reference => {
                "Plan de référence — ce que vise un rayon qui ne touche aucun bloc".into()
            }
            BoutonDeVue::Coupe => aide_d_action(
                "Couper la vue 3D au-dessus de la couche — Page ↑ et Page ↓ la déplacent",
                Action::CouperLaVue,
            ),
            BoutonDeVue::Mca => "Fichiers .mca (512 blocs)".into(),
            BoutonDeVue::Chunks => "Chunks (16 blocs)".into(),
        }
    }

    /// Les deux vues passent par `agir`, comme F5 et F6 : un bouton qui
    /// basculerait à sa façon finirait par ne pas cadrer pareil.
    fn basculer(self, e: &mut Etat) {
        match self {
            BoutonDeVue::Plan => {
                e.agir(Action::VueEnPlan);
            }
            BoutonDeVue::Elevation => {
                e.agir(Action::VueEnElevation);
            }
            BoutonDeVue::Orbite => {
                e.agir(Action::Orbite);
            }
            BoutonDeVue::Reference => e.plan.actif = !e.plan.actif,
            BoutonDeVue::Coupe => {
                e.agir(Action::CouperLaVue);
            }
            BoutonDeVue::Mca => {
                e.quadrillage.mca = match e.quadrillage.mca {
                    Some(_) => None,
                    None => Some(1),
                }
            }
            BoutonDeVue::Chunks => {
                e.quadrillage.chunks = match e.quadrillage.chunks {
                    Some(_) => None,
                    None => Some(2),
                }
            }
        }
    }
}

/// Le côté d'un bouton de la grille des outils, l'écart entre deux, et la
/// taille de son icône.
pub const BOUTON_OUTIL: f32 = 34.0;
pub const ECART_OUTIL: f32 = 4.0;
const ICONE_OUTIL: f32 = 18.0;

/// **Combien de colonnes la grille des outils tient** dans une largeur —
/// une au moins : étroite, la fenêtre est le rail d'avant ; large, une
/// grille, comme celle d'Axiom.
pub fn colonnes_d_outils(largeur: f32) -> usize {
    (((largeur + ECART_OUTIL) / (BOUTON_OUTIL + ECART_OUTIL)).floor() as usize).max(1)
}

/// **La fenêtre Outils** — la grille d'icônes d'Axiom : les outils du MODE,
/// groupe après groupe (`GroupeOutils::du_mode`), et au Monde les outils de
/// sélection d'abord ; la pipette ; puis ce qu'on allume dans la vue. Autant
/// de colonnes que la largeur en tient, rangées de gauche à droite.
fn outils(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.spacing_mut().item_spacing = egui::vec2(ECART_OUTIL, ECART_OUTIL);
    let colonnes = colonnes_d_outils(ui.available_width());
    let mut k = 0usize;
    let mut fin_de_case = |ui: &mut Ui| {
        k += 1;
        if k.is_multiple_of(colonnes) {
            ui.end_row();
        }
    };
    // **Une colonne a la largeur d'un bouton**, pas les quarante points
    // qu'egui donne par défaut à une cellule : la grille débordait de la
    // fenêtre, la septième colonne coupée — la capture l'a montré.
    egui::Grid::new("grille des outils")
        .spacing(egui::vec2(ECART_OUTIL, ECART_OUTIL))
        .min_col_width(BOUTON_OUTIL)
        .min_row_height(BOUTON_OUTIL)
        .show(ui, |ui| {
            // Au Monde, d'abord la SÉLECTION : gauche et droit en posent les
            // deux coins, comme WorldEdit ; la baguette, le pinceau et le
            // lasso sont d'Axiom.
            if e.mode == Mode::Edition {
                for o in OutilSelection::TOUS {
                    let choisi = e.outil_en_main().is_none() && e.outil_selection == o;
                    let aide = format!(
                        "{} — {}",
                        aide_d_action(o.nom(), Action::Selection(o)),
                        o.legende()
                    );
                    if bouton_outil(ui, &p, icone_selection(o), choisi, &aide).clicked() {
                        e.agir(Action::Selection(o));
                    }
                    fin_de_case(ui);
                }
            }
            for &g in GroupeOutils::du_mode(e.mode) {
                for &o in g.outils() {
                    let aide = format!(
                        "{} — {} · {}",
                        aide_d_action(o.nom(), Action::Outil(o)),
                        g.nom(),
                        o.legende()
                    );
                    if bouton_outil(ui, &p, icone_outil(o), e.tient(o), &aide).clicked() {
                        e.agir(Action::Outil(o));
                    }
                    fin_de_case(ui);
                }
            }
            // **Le bouton ARME la pipette, il ne la déclenche pas.** Pour
            // l'atteindre, la souris a quitté ce qu'elle désignait.
            if bouton_outil(
                ui,
                &p,
                icone::EYEDROPPER,
                e.pipette_armee,
                "Pipette — puis cliquer un bloc dans la scène : il devient le bloc en main. \
                 Aussi : Alt + clic gauche.",
            )
            .clicked()
            {
                e.armer_pipette(!e.pipette_armee);
            }
        });
}

/// Le côté d'un bouton de la colonne de la vue.
pub const BOUTON_DE_VUE: f32 = 28.0;

/// **La colonne de la vue** — ce qu'on allume ou éteint dans la vue, posé
/// SUR elle, au bord droit : le plan, l'élévation, l'orbite, le plan de
/// référence, la coupe, les quadrillages. Sur la vue ACTIVE, qui est celle
/// que ces bascules changent ; une autre vue passe active dès que la souris
/// la survole. Une zone d'egui : un clic ne part pas aux outils.
fn colonne_de_vue(ctx: &egui::Context, e: &mut Etat, vue: egui::Rect) {
    let p = e.palette();
    let a = e.habit.allure();
    egui::Area::new(egui::Id::new("colonne de la vue"))
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(vue.right_top() + egui::vec2(-8.0, 8.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(p.panneau)
                .stroke(egui::Stroke::new(habit::TRAIT, p.ligne))
                .rounding(a.rayon_carte)
                .inner_margin(egui::Margin::same(3.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                    for b in BoutonDeVue::TOUS {
                        let (rect, r) = ui.allocate_exact_size(
                            egui::vec2(BOUTON_DE_VUE, BOUTON_DE_VUE),
                            egui::Sense::click(),
                        );
                        let allume = b.allume(e);
                        r.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::Button,
                                true,
                                allume,
                                b.nom(),
                            )
                        });
                        let fond = if allume {
                            p.accent_plein
                        } else if r.hovered() {
                            p.ligne_forte
                        } else {
                            p.carte
                        };
                        ui.painter().rect_filled(rect, a.rayon, fond);
                        let couleur = if allume { p.sur_accent } else { p.texte_2 };
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            b.icone(),
                            egui::FontId::proportional(15.0),
                            couleur,
                        );
                        if r.on_hover_text(b.aide()).clicked() {
                            b.basculer(e);
                        }
                    }
                });
        });
}

/// L'icône d'un outil de Conception. Ici et pas dans `etat.rs` : c'est du
/// dessin, et l'état ne sait rien de ce qui se dessine.
pub fn icone_outil(o: Outil) -> &'static str {
    match o {
        Outil::Tirer => icone::ARROW_FAT_LINES_UP,
        Outil::Deplacer => icone::ARROWS_OUT_CARDINAL,
        Outil::Extruder => icone::STACK_PLUS,
        Outil::Volume => icone::CUBE_TRANSPARENT,
        Outil::Suivre => icone::FOOTPRINTS,
        Outil::Poser => icone::CUBE,
        Outil::Casser => icone::HAMMER,
        Outil::Peindre => icone::PAINT_BRUSH_BROAD,
        Outil::Degrade => icone::GRADIENT,
        Outil::Bruit => icone::WAVES,
        Outil::PotDePeinture => icone::PAINT_BUCKET,
        Outil::Sculpter => icone::MOUNTAINS,
        Outil::Relief => icone::ARROWS_VERTICAL,
        Outil::Pente => icone::ANGLE,
        Outil::Forme => icone::SHAPES,
        Outil::Texte => icone::TEXT_T,
        Outil::Chemin => icone::PATH,
        Outil::Mur => icone::WALL,
        Outil::Dalle => icone::SQUARE_HALF_BOTTOM,
        Outil::Ouverture => icone::DOOR,
        Outil::Toit => icone::HOUSE_SIMPLE,
        Outil::Composant => icone::PUZZLE_PIECE,
        Outil::Coller => icone::CLIPBOARD_TEXT,
        Outil::Tampon => icone::STAMP,
        Outil::Metre => icone::RULER,
        Outil::Note => icone::NOTE_PENCIL,
        Outil::Symetrie => icone::FLIP_HORIZONTAL,
    }
}

/// L'icône d'un outil de SÉLECTION, en Édition.
pub fn icone_selection(o: OutilSelection) -> &'static str {
    match o {
        OutilSelection::Boite => icone::BOUNDING_BOX,
        OutilSelection::Baguette => icone::MAGIC_WAND,
        OutilSelection::Pinceau => icone::PAINT_BRUSH,
        OutilSelection::Lasso => icone::LASSO,
    }
}

// ── les briques ─────────────────────────────────────────────────────────────

/// Un bouton du rail : une icône, un fond seulement quand il est choisi ou
/// survolé — la barre d'outils d'une application d'Apple. Choisi, l'icône
/// prend la couleur du TEXTE sur le voile d'accent : de l'accent sur un fond
/// teinté d'accent ne se lit plus, et c'est la paire que `tests/habit.rs`
/// mesure (« texte d'un élément choisi »).
/// **Un bouton de la grille des outils** : un carré, l'icône au centre ; plein
/// d'ACCENT quand c'est l'outil en main — le bleu d'Axiom au Monde, le
/// violet au Dessin.
fn bouton_outil(ui: &mut Ui, p: &Palette, ic: &str, actif: bool, aide: &str) -> egui::Response {
    let a = allure(ui);
    let (rect, r) =
        ui.allocate_exact_size(egui::vec2(BOUTON_OUTIL, BOUTON_OUTIL), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, actif, aide));
    let fond = if actif {
        p.accent_plein
    } else if r.hovered() {
        p.ligne_forte
    } else {
        p.carte
    };
    ui.painter().rect_filled(rect, a.rayon, fond);
    let couleur = if actif {
        p.sur_accent
    } else if r.hovered() {
        p.texte
    } else {
        p.texte_2
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        ic,
        egui::FontId::proportional(ICONE_OUTIL),
        couleur,
    );
    r.on_hover_text(aide)
}

/// Un bouton d'icône seule, sans cadre au repos.
fn bouton_icone(ic: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(ic).size(16.0)).frame(false)
}

/// **Le bouton principal** : l'accent plein, le texte qui tient dessus. Ses
/// coins sont ceux de tous les contrôles — le style les porte déjà.
fn bouton_principal(p: &Palette, texte: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(texte.to_string()).color(p.sur_accent)).fill(p.accent_plein)
}

/// Une pastille : un mot sur un fond voilé — l'état d'une chose, pas une
/// action.
fn pastille(ui: &mut Ui, p: &Palette, texte: &str) -> egui::Response {
    egui::Frame::none()
        .fill(p.voile(36))
        .stroke(egui::Stroke::new(habit::TRAIT, p.voile(90)))
        .rounding(99.0)
        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(texte).small().color(p.accent));
        })
        .response
}

/// Une étiquette de sous-section, dans l'allure du thème. Elle s'écrit en
/// casse de PHRASE à l'appel (`Titres`).
fn etiquette(ui: &mut Ui, p: &Palette, texte: &str) {
    let t = texte_d_etiquette(ui, p, texte);
    ui.add(egui::Label::new(t).selectable(false));
}

/// Le texte d'une étiquette : petites capitales en Space Mono sur le site,
/// demi-gras discret chez Apple.
fn texte_d_etiquette(ui: &Ui, p: &Palette, texte: &str) -> RichText {
    match allure(ui).titres {
        Titres::Capitales => capitales(texte, p),
        Titres::DemiGras => RichText::new(texte)
            .family(habit::famille_titre(ui.ctx()))
            .size(11.5)
            .color(p.texte_2),
    }
}

/// Le titre d'une section : un cran au-dessus d'une étiquette — chez Apple,
/// du demi-gras dans la couleur du texte ; sur le site, les mêmes capitales.
fn texte_de_titre(ui: &Ui, p: &Palette, texte: &str) -> RichText {
    match allure(ui).titres {
        Titres::Capitales => capitales(texte, p),
        Titres::DemiGras => RichText::new(texte)
            .family(habit::famille_titre(ui.ctx()))
            .size(12.5)
            .color(p.texte),
    }
}

/// Les petites capitales du site (`.bn-app-tabgroup`).
fn capitales(texte: &str, p: &Palette) -> RichText {
    RichText::new(texte.to_uppercase())
        .text_style(egui::TextStyle::Name(habit::ETIQUETTE.into()))
        .extra_letter_spacing(0.6)
        .color(p.texte_3)
}

/// **Une section de l'inspecteur** — ce qu'est une fenêtre dans Axiom : un
/// titre, ce qui s'y règle, et un chevron pour la replier. Toute la RANGÉE
/// du titre replie, pas seulement le chevron : c'est la cible que la main
/// vise, et un triangle de dix pixels n'en est pas une.
///
/// Sa forme vient du thème (`Sections`) : une carte sur le site, une section
/// à plat sous un filet chez Apple. `cle` la nomme pour egui et ne suit pas
/// le titre — replier « l'outil » vaut pour tous les outils.
fn section(
    ui: &mut Ui,
    cle: &str,
    ic: &str,
    titre: &str,
    ouverte: bool,
    contenu: impl FnOnce(&mut Ui),
) {
    let p = pal(ui);
    let a = allure(ui);
    let id = ui.make_persistent_id(cle);
    let dedans = |ui: &mut Ui| {
        ui.set_min_width(ui.available_width());
        let mut etat =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, ouverte);
        // L'icône : l'accent sur le site ; chez Apple, un gris — l'accent y
        // est réservé à ce qui est CHOISI, sinon il ne désigne plus rien.
        let teinte = match a.titres {
            Titres::Capitales => p.accent,
            Titres::DemiGras => p.texte_3,
        };
        let rangee = ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (place, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(12.0), egui::Sense::hover());
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(ic).color(teinte)).selectable(false));
                    let t = texte_de_titre(ui, &p, titre);
                    ui.add(egui::Label::new(t).selectable(false).truncate());
                });
                place
            })
            .inner
        });
        let r = ui.interact(
            rangee.response.rect,
            id.with("entete"),
            egui::Sense::click(),
        );
        if r.clicked() {
            etat.toggle(ui);
        }
        let couleur = if r.hovered() { p.texte } else { p.texte_3 };
        chevron(ui, rangee.inner, etat.openness(ui.ctx()), couleur);
        r.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::CollapsingHeader, true, titre)
        });
        etat.show_body_unindented(ui, |ui| {
            ui.add_space(2.0);
            contenu(ui)
        });
    };
    match a.sections {
        Sections::Cartes => {
            egui::Frame::none()
                .fill(p.carte)
                .stroke(egui::Stroke::new(habit::TRAIT, p.ligne))
                .rounding(a.rayon_carte)
                .inner_margin(egui::Margin::same(12.0))
                .show(ui, dedans);
        }
        Sections::Filets => {
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(2.0, 0.0))
                .show(ui, dedans);
            ui.add(egui::Separator::default().spacing(0.0));
        }
        // Le bandeau se peint SOUS la rangée du titre, une fois qu'on sait où
        // elle est : une forme réservée avant, remplie après.
        Sections::Bandeaux => {
            let fond = ui.painter().add(egui::Shape::Noop);
            let haut = ui.cursor().top();
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(6.0, 0.0))
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    dedans(ui);
                    // De l'air sous le contenu : la section suivante
                    // commence à son bandeau, pas contre la dernière ligne.
                    ui.add_space(4.0);
                });
            let titre = egui::Rect::from_min_max(
                egui::pos2(ui.min_rect().left(), haut),
                egui::pos2(ui.max_rect().right(), haut + a.controle + 4.0),
            );
            ui.painter()
                .set(fond, egui::Shape::rect_filled(titre, a.rayon, p.carte));
        }
    }
}

/// Le chevron d'une section : vers la droite repliée, vers le bas ouverte,
/// et il TOURNE entre les deux pendant l'animation — celui d'Apple.
fn chevron(ui: &Ui, place: egui::Rect, ouverture: f32, couleur: Color32) {
    let c = place.center();
    let s = 3.5;
    let angle = egui::remap(ouverture, 0.0..=1.0, -std::f32::consts::FRAC_PI_2..=0.0);
    let tour = egui::emath::Rot2::from_angle(angle);
    let points = [
        egui::vec2(-s, -s / 2.0),
        egui::vec2(0.0, s / 2.0),
        egui::vec2(s, -s / 2.0),
    ]
    .map(|v| c + tour * v);
    ui.painter().add(egui::Shape::line(
        points.to_vec(),
        egui::Stroke::new(1.5_f32, couleur),
    ));
}

// ── le contenu des fenêtres ─────────────────────────────────────────────────

/// Le titre d'une fiche : l'icône de ce qu'on tient, son nom, et ce que font
/// ses deux boutons — la même phrase que la barre d'état.
fn titre_de_fiche(ui: &mut Ui, e: &Etat, ic: &str, nom: &str) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.label(RichText::new(ic).size(17.0).color(p.accent));
        ui.label(texte_de_titre(ui, &p, nom));
    });
    ui.label(RichText::new(e.legende()).small().color(p.texte_3));
}

/// **La fenêtre « Options de l'outil »** — le *Tool Options* d'Axiom : la
/// fiche de ce que la main TIENT, un outil de sélection ou un outil ; sous
/// elle, l'assistant de dégradé pour les deux peintres qui prennent une
/// SUITE de blocs, et le type de l'élément pour les outils qui en posent.
fn options(ui: &mut Ui, e: &mut Etat) {
    ui.spacing_mut().item_spacing.y = 8.0;
    let mut amener: Option<egui::Rect> = None;
    match e.outil_en_main() {
        None => {
            let o = e.outil_selection;
            titre_de_fiche(ui, e, icone_selection(o), o.nom());
            // La boîte n'a rien à régler : ses deux boutons sont dits.
            if o != OutilSelection::Boite {
                fiche_selection(ui, e);
            }
        }
        Some(_) => {
            let o = e.outil;
            titre_de_fiche(ui, e, icone_outil(o), o.nom());
            fiche_outil(ui, e);
            // L'assistant ne sert que les deux peintres qui prennent une
            // SUITE de blocs : ailleurs, il proposerait un envoi sans
            // destinataire.
            if matches!(e.outil, Outil::Degrade | Outil::Bruit) {
                // « Choisir par la couleur » le demande : il se déplie, et la
                // fenêtre défile jusqu'à lui — sous la fiche du peintre, il
                // est presque toujours sous le pli.
                let montrer = e.montrer_gamme;
                if montrer {
                    let id = ui.make_persistent_id("gamme");
                    let mut pli = egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        id,
                        true,
                    );
                    pli.set_open(true);
                    pli.store(ui.ctx());
                }
                let haut = ui.cursor().top();
                let ic = icone::PALETTE;
                section(ui, "gamme", ic, "Assistant de dégradé", true, |ui| {
                    assistant_de_degrade(ui, e)
                });
                // La demande TIENT (`amener_jusqu_ici`) : à la première
                // image, ce qui est au-dessus n'a pas toujours sa hauteur
                // finale.
                if montrer {
                    let m = &mut e.montrer_gamme;
                    amener = Some(amener_jusqu_ici(ui, "gamme", haut, m));
                }
            }
            if let Some(c) = e.categorie_de_l_outil() {
                let titre = match c {
                    Categorie::Mur => "Type de mur",
                    Categorie::Dalle => "Type de dalle",
                    Categorie::Ouverture => "Type d'ouverture",
                    Categorie::Toit => "Type de toit",
                };
                section(ui, "type", icone::SWATCHES, titre, true, |ui| {
                    type_d_element(ui, e, c)
                });
            }
        }
    }
    if let Some(place) = amener {
        ui.scroll_to_rect(place, Some(egui::Align::TOP));
    }
}

/// **La fenêtre « Élément »** — les propriétés d'instance de Revit : la fiche
/// de l'élément typé choisi, ou comment en choisir un.
fn fenetre_element(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let Some(ch) = &e.element_choisi else {
        ui.label(
            RichText::new(
                "Aucun élément choisi — Ctrl + clic gauche sur un mur, une dalle, un toit \
                 ou une ouverture avec l'outil qui les pose, ou un clic dans le navigateur \
                 de projet.",
            )
            .color(p.texte_3),
        );
        return;
    };
    let titre = format!("Élément · {} n° {}", ch.categorie().nom(), ch.id());
    ui.label(texte_de_titre(ui, &p, &titre));
    ui.add_space(4.0);
    fiche_element(ui, e);
}

// ── la palette, le catalogue, le bloc actif ─────────────────────────────────

/// Le côté d'une tuile de bloc — la palette, le catalogue.
pub const TUILE_DE_BLOC: f32 = 38.0;

/// Combien de tuiles le catalogue montre au plus d'un coup : au-delà, on
/// cherche.
pub const CATALOGUE_MAX: usize = 4096;

/// Ce qu'un geste sur une tuile de bloc demande — appliqué APRÈS la grille :
/// on ne change pas les listes qu'on est en train de parcourir.
#[derive(Debug, Clone)]
enum GesteDeBloc {
    Prendre(String),
    Favori(String),
    DansLaPalette(usize, String),
    HorsDeLaPalette(usize, String),
    DansLaBarre(usize, String),
    PaletteDansLaBarre(usize),
    /// Une palette neuve, et le bloc qui la commence s'il y en a un.
    NouvellePalette(Option<String>),
    Renommer(usize),
    Supprimer(usize),
}

/// **Une tuile de bloc** : son icône, le cadre d'ACCENT s'il est en main,
/// l'étoile s'il est favori. Un clic le prend en main ; le clic droit ouvre
/// le menu du bloc (`menu_de_bloc`).
fn tuile_de_bloc(ui: &mut Ui, e: &Etat, cle: &str) -> egui::Response {
    let p = pal(ui);
    let a = allure(ui);
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(TUILE_DE_BLOC, TUILE_DE_BLOC),
        egui::Sense::click(),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, cle));
    let fond = if r.hovered() { p.ligne_forte } else { p.champ };
    ui.painter().rect_filled(rect, a.rayon, fond);
    vignette_ou_initiales(ui, e, cle, rect.shrink(4.0));
    if cle == e.bloc_tirage {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            a.rayon,
            egui::Stroke::new(2.0_f32, p.accent),
        );
    }
    if e.palettes.est_favori(cle) {
        ui.painter().text(
            rect.right_top() + egui::vec2(-7.0, 7.0),
            egui::Align2::CENTER_CENTER,
            icone::STAR,
            egui::FontId::proportional(10.0),
            p.attention,
        );
    }
    r.on_hover_text(e.nuancier.bulle(cle))
}

/// **Le menu d'un bloc**, au clic droit d'une tuile ou d'une case de la
/// barre : le prendre, l'étoile, une palette, une case de la barre.
fn menu_de_bloc(
    ui: &mut Ui,
    e: &Etat,
    cle: &str,
    dans: Option<usize>,
    gestes: &mut Vec<GesteDeBloc>,
) {
    ui.set_min_width(220.0);
    if ui
        .button(format!("{}  Prendre en main", icone::HAND_GRABBING))
        .clicked()
    {
        gestes.push(GesteDeBloc::Prendre(cle.into()));
        ui.close_menu();
    }
    let t = if e.palettes.est_favori(cle) {
        "Retirer des favoris"
    } else {
        "Ajouter aux favoris"
    };
    if ui.button(format!("{}  {t}", icone::STAR)).clicked() {
        gestes.push(GesteDeBloc::Favori(cle.into()));
        ui.close_menu();
    }
    ui.menu_button(format!("{}  Dans une palette", icone::PALETTE), |ui| {
        for (i, pn) in e.palettes.nommees().iter().enumerate() {
            let deja = pn.blocs.iter().any(|b| b == cle);
            if ui.add_enabled(!deja, egui::Button::new(&pn.nom)).clicked() {
                gestes.push(GesteDeBloc::DansLaPalette(i, cle.into()));
                ui.close_menu();
            }
        }
        if ui
            .button(format!("{}  Nouvelle palette", icone::PLUS))
            .clicked()
        {
            gestes.push(GesteDeBloc::NouvellePalette(Some(cle.into())));
            ui.close_menu();
        }
    });
    if let Some(i) = dans {
        if ui
            .button(format!("{}  Retirer de cette palette", icone::X))
            .clicked()
        {
            gestes.push(GesteDeBloc::HorsDeLaPalette(i, cle.into()));
            ui.close_menu();
        }
    }
    ui.menu_button(format!("{}  Dans la barre", icone::ARROW_LINE_DOWN), |ui| {
        for (k, c) in e.barre.cases.iter().enumerate() {
            let t = format!("case {} — {}", k + 1, gestes::nom_court(c));
            if ui.button(t).clicked() {
                gestes.push(GesteDeBloc::DansLaBarre(k, cle.into()));
                ui.close_menu();
            }
        }
    });
}

/// Une grille de tuiles, repliée à la largeur de la fenêtre.
fn grille_de_blocs(
    ui: &mut Ui,
    e: &Etat,
    blocs: &[String],
    dans: Option<usize>,
    gestes: &mut Vec<GesteDeBloc>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for cle in blocs {
            let r = tuile_de_bloc(ui, e, cle);
            if r.clicked() {
                gestes.push(GesteDeBloc::Prendre(cle.clone()));
            }
            r.context_menu(|ui| menu_de_bloc(ui, e, cle, dans, gestes));
        }
    });
}

/// Applique ce que les tuiles ont demandé.
fn appliquer_gestes_de_bloc(e: &mut Etat, gestes: Vec<GesteDeBloc>) {
    for g in gestes {
        match g {
            GesteDeBloc::Prendre(c) => e.prendre_en_main(&c),
            GesteDeBloc::Favori(c) => e.basculer_favori(&c),
            GesteDeBloc::DansLaPalette(i, c) => {
                if e.palettes.ajouter(i, &c) {
                    e.palettes_a_ecrire = true;
                    let nom = &e.palettes.nommees()[i].nom;
                    e.message = format!("{c} dans « {nom} »");
                }
            }
            GesteDeBloc::HorsDeLaPalette(i, c) => {
                if e.palettes.retirer(i, &c) {
                    e.palettes_a_ecrire = true;
                }
            }
            GesteDeBloc::DansLaBarre(k, c) => e.mettre_dans_la_barre(k, &c),
            GesteDeBloc::PaletteDansLaBarre(i) => e.palette_dans_la_barre(i),
            GesteDeBloc::NouvellePalette(premier) => {
                let nom = e.palettes.nom_suivant();
                match e.palettes.nouvelle(&nom) {
                    Ok(i) => {
                        if let Some(c) = premier {
                            e.palettes.ajouter(i, &c);
                        }
                        e.renommage_palette = Some((i, nom));
                        e.palettes_a_ecrire = true;
                    }
                    Err(m) => e.message = m,
                }
            }
            GesteDeBloc::Renommer(i) => {
                if let Some(pn) = e.palettes.nommees().get(i) {
                    e.renommage_palette = Some((i, pn.nom.clone()));
                }
            }
            GesteDeBloc::Supprimer(i) => {
                if let Some(pn) = e.palettes.supprimer(i) {
                    e.message = format!("palette « {} » supprimée", pn.nom);
                    e.palettes_a_ecrire = true;
                    e.renommage_palette = None;
                }
            }
        }
    }
}

/// **La fenêtre Palette** — les blocs qu'on garde sous la main, comme la
/// *Palette* d'Axiom : les RÉCENTS, les FAVORIS (l'étoile d'un bloc, d'où
/// qu'on le voie), et des palettes NOMMÉES qu'on remplit au clic droit et
/// qu'on vide dans la barre d'un clic.
fn palette_de_blocs(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let mut gestes = Vec::new();
    etiquette(ui, &p, "Récents");
    let recents = e.nuancier.recents().to_vec();
    if recents.is_empty() {
        ui.label(
            RichText::new("les blocs qu'on prend s'ajoutent ici")
                .small()
                .color(p.texte_3),
        );
    } else {
        grille_de_blocs(ui, e, &recents, None, &mut gestes);
    }
    ui.add_space(6.0);
    etiquette(ui, &p, "Favoris");
    let favoris = e.palettes.favoris().to_vec();
    if favoris.is_empty() {
        ui.label(
            RichText::new(
                "aucun — l'étoile d'un bloc (Bloc actif, Catalogue, clic droit sur une case \
                 de la barre) le met ici",
            )
            .small()
            .color(p.texte_3),
        );
    } else {
        grille_de_blocs(ui, e, &favoris, None, &mut gestes);
    }
    ui.add_space(6.0);
    etiquette(ui, &p, "Palettes");
    for i in 0..e.palettes.nommees().len() {
        let pn = e.palettes.nommees()[i].clone();
        ui.horizontal(|ui| {
            if let Some((_, texte)) = e.renommage_palette.as_mut().filter(|(j, _)| *j == i) {
                let r = ui.add(
                    egui::TextEdit::singleline(texte)
                        .desired_width(150.0)
                        .char_limit(crate::palettes::NOM_MAX),
                );
                r.request_focus();
                if r.lost_focus() {
                    let echap = ui.input(|k| k.key_pressed(egui::Key::Escape));
                    let nom = texte.clone();
                    e.renommage_palette = None;
                    if !echap {
                        match e.palettes.renommer(i, &nom) {
                            Ok(()) => e.palettes_a_ecrire = true,
                            Err(m) => e.message = m,
                        }
                    }
                }
            } else {
                let r = ui
                    .add(
                        egui::Label::new(RichText::new(&pn.nom).strong().color(p.texte))
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text("double-clic : renommer");
                if r.double_clicked() {
                    gestes.push(GesteDeBloc::Renommer(i));
                }
                ui.label(
                    RichText::new(format!("{}", pn.blocs.len()))
                        .small()
                        .color(p.texte_3),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(bouton_icone(icone::TRASH))
                    .on_hover_text("supprimer la palette")
                    .clicked()
                {
                    gestes.push(GesteDeBloc::Supprimer(i));
                }
                if ui
                    .add(bouton_icone(icone::PENCIL_SIMPLE))
                    .on_hover_text("renommer")
                    .clicked()
                {
                    gestes.push(GesteDeBloc::Renommer(i));
                }
                if ui
                    .add_enabled(!pn.blocs.is_empty(), bouton_icone(icone::ARROW_LINE_DOWN))
                    .on_hover_text("dans la barre : ses neuf premiers blocs, depuis la case 1")
                    .clicked()
                {
                    gestes.push(GesteDeBloc::PaletteDansLaBarre(i));
                }
            });
        });
        if pn.blocs.is_empty() {
            ui.label(
                RichText::new("vide — clic droit sur un bloc, « Dans une palette »")
                    .small()
                    .color(p.texte_3),
            );
        } else {
            grille_de_blocs(ui, e, &pn.blocs, Some(i), &mut gestes);
        }
        ui.add_space(2.0);
    }
    if ui
        .button(format!("{}  Nouvelle palette", icone::PLUS))
        .clicked()
    {
        gestes.push(GesteDeBloc::NouvellePalette(None));
    }
    appliquer_gestes_de_bloc(e, gestes);
}

/// **La fenêtre Catalogue** — l'*Inventory* d'Axiom : tous les blocs du pack,
/// cherchés par leur nom, par la règle du sélecteur (`Nuancier::chercher`).
/// Un défilement à elle, qui ne dessine que les rangées à l'écran : deux
/// mille icônes ne se dessinent pas à chaque image.
fn catalogue(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.add(
        egui::TextEdit::singleline(&mut e.recherche_catalogue)
            .hint_text(format!(
                "{}  chercher — « chaise », « oak », « minefield: »",
                icone::MAGNIFYING_GLASS
            ))
            .desired_width(f32::INFINITY),
    );
    // Les RAYONS, comme les catégories du sélecteur du site : tous, les
    // blocs du jeu, ceux du serveur, puis chaque catégorie du codex.
    let rayons = e.nuancier.rayons();
    egui::ComboBox::from_id_salt("rayon du catalogue")
        .selected_text(e.rayon_catalogue.nom())
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (r, n) in &rayons {
                ui.selectable_value(
                    &mut e.rayon_catalogue,
                    r.clone(),
                    format!("{}  ·  {n}", r.nom()),
                );
            }
        });
    let q = e.recherche_catalogue.trim().to_string();
    let blocs = e.nuancier.catalogue(&q, &e.rayon_catalogue, CATALOGUE_MAX);
    let texte = match (q.is_empty(), blocs.len()) {
        (true, 0) => "ce rayon est vide".to_string(),
        (false, 0) => "aucun bloc ne porte ce nom".to_string(),
        (true, n) => format!("{n} blocs — clic : en main · clic droit : favori, palette, barre"),
        (false, n) => format!("{n} bloc(s)"),
    };
    ui.label(RichText::new(texte).small().color(p.texte_3));
    let ecart = 4.0;
    let colonnes =
        (((ui.available_width() + ecart) / (TUILE_DE_BLOC + ecart)).floor() as usize).max(1);
    let rangees = blocs.len().div_ceil(colonnes);
    let mut gestes = Vec::new();
    egui::ScrollArea::vertical()
        .id_salt("catalogue")
        .auto_shrink([false, false])
        .show_rows(ui, TUILE_DE_BLOC + ecart, rangees, |ui, lignes| {
            for r in lignes {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(ecart, ecart);
                    for cle in blocs.iter().skip(r * colonnes).take(colonnes) {
                        let t = tuile_de_bloc(ui, e, cle);
                        if t.clicked() {
                            gestes.push(GesteDeBloc::Prendre(cle.clone()));
                        }
                        t.context_menu(|ui| menu_de_bloc(ui, e, cle, None, &mut gestes));
                    }
                });
            }
        });
    appliquer_gestes_de_bloc(e, gestes);
}

/// **La fenêtre « Bloc actif »** — l'*Active Block* d'Axiom : le bloc en
/// main, son icône, son identifiant, l'étoile ; le champ qui le change et la
/// pipette ; et ses PROPRIÉTÉS d'état, celles que le pack déclare, réglables
/// une à une — « snowy » vrai ou faux, « facing » vers où.
fn bloc_actif(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let a = allure(ui);
    // La forme CANONIQUE : le champ garde ce qu'on tape — « oak_stairs[
    // facing=east] » —, les propriétés se lisent sur la clé.
    let cle = catalogue::cle_de_bloc(&e.bloc_tirage).unwrap_or_else(|_| e.bloc_tirage.clone());
    let (nom, props) = crate::palettes::decouper(&cle);
    let (nom, props): (String, Vec<(String, String)>) = (
        nom.to_string(),
        props
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    );
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, a.rayon_carte, p.champ);
        vignette_ou_initiales(ui, e, &cle, rect.shrink(5.0));
        ui.vertical(|ui| {
            // Le nom FRANÇAIS d'un bloc du serveur, celui du site ; le nom
            // court sinon.
            ui.label(
                RichText::new(e.nuancier.titre(&cle))
                    .strong()
                    .color(p.texte),
            );
            ui.label(RichText::new(&nom).small().monospace().color(p.texte_3));
            if let Some(cat) = e.nuancier.categorie(&cle) {
                ui.label(RichText::new(cat).small().color(p.texte_3));
            }
            let favori = e.palettes.est_favori(&cle);
            let t = RichText::new(format!("{}  favori", icone::STAR)).color(if favori {
                p.attention
            } else {
                p.texte_2
            });
            if ui
                .add(egui::SelectableLabel::new(favori, t))
                .on_hover_text(
                    "l'étoile met le bloc, sous cet état exact, parmi les favoris de la palette",
                )
                .clicked()
            {
                e.basculer_favori(&cle);
            }
        });
    });
    // Son champ à LUI : deux champs du même identifiant — celui-ci et celui
    // de la fiche de Poser — se partageraient le focus et la liste des
    // propositions.
    ui.horizontal(|ui| {
        let t =
            egui::SelectableLabel::new(e.pipette_armee, format!("{}  pipette", icone::EYEDROPPER));
        if ui
            .add(t)
            .on_hover_text("Puis cliquer un bloc dans la scène : il devient le bloc en main.")
            .clicked()
        {
            e.armer_pipette(!e.pipette_armee);
        }
    });
    let aide = aide!(e);
    let largeur = ui.available_width().min(320.0);
    champ_de_bloc(
        ui,
        egui::Id::new(ID_BLOC_ACTIF),
        &mut e.bloc_tirage,
        aide,
        largeur,
    );
    let Some(declarees) = e.proprietes.get(&nom).filter(|m| !m.is_empty()).cloned() else {
        ui.label(
            RichText::new("le pack ne déclare aucun état pour ce bloc")
                .small()
                .color(p.texte_3),
        );
        return;
    };
    ui.add_space(4.0);
    etiquette(ui, &p, "Propriétés");
    let mut change: Option<(String, Option<String>)> = None;
    egui::Grid::new("propriétés du bloc actif")
        .num_columns(2)
        .spacing(egui::vec2(10.0, 6.0))
        .show(ui, |ui| {
            for (k, valeurs) in &declarees {
                ui.label(RichText::new(k).color(p.texte_2));
                let actuelle = props.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
                if valeurs.len() <= 4 {
                    ui.horizontal_wrapped(|ui| {
                        for v in valeurs {
                            if ui
                                .selectable_label(actuelle.as_deref() == Some(v), v)
                                .clicked()
                            {
                                change = Some((k.clone(), Some(v.clone())));
                            }
                        }
                        if ui
                            .selectable_label(actuelle.is_none(), "—")
                            .on_hover_text(
                                "sans valeur : le jeu prend celle de son état par défaut",
                            )
                            .clicked()
                        {
                            change = Some((k.clone(), None));
                        }
                    });
                } else {
                    egui::ComboBox::from_id_salt(("propriété", k))
                        .selected_text(actuelle.clone().unwrap_or_else(|| "—".into()))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(actuelle.is_none(), "—").clicked() {
                                change = Some((k.clone(), None));
                            }
                            for v in valeurs {
                                if ui
                                    .selectable_label(actuelle.as_deref() == Some(v), v)
                                    .clicked()
                                {
                                    change = Some((k.clone(), Some(v.clone())));
                                }
                            }
                        });
                }
                ui.end_row();
            }
        });
    if let Some((k, v)) = change {
        e.regler_propriete_en_main(&k, v.as_deref());
    }
}

/// **La fenêtre « Presse-papiers »** — le *Clipboard* d'Axiom : ce qu'il
/// tient, d'où, ce que la lecture n'a pas su porter, comment il se pose ; et
/// ce qu'on en fait — le coller, le ranger, le remplir depuis la sélection.
fn presse_papiers(ui: &mut Ui, e: &mut Etat) {
    coller(ui, e);
    ui.add_space(6.0);
    let actif = e.editable && !e.occupe;
    let sel = e.selection.boite().is_some();
    let plein = e.presse.taille.is_some();
    ui.horizontal_wrapped(|ui| {
        let boutons = [
            (icone::COPY, "Copier la sélection", Action::Copier, sel),
            (icone::SCISSORS, "Couper", Action::Couper, sel && actif),
            (
                icone::CLIPBOARD_TEXT,
                "Coller",
                Action::Outil(Outil::Coller),
                actif && plein,
            ),
            (
                icone::BOOKMARK_SIMPLE,
                "Ranger",
                Action::RangerPlan,
                actif && plein,
            ),
        ];
        for (ic, nom, a, permis) in boutons {
            if ui
                .add_enabled(permis, egui::Button::new(format!("{ic}  {nom}")))
                .on_hover_text(aide_d_action(nom, a))
                .clicked()
            {
                e.agir(a);
            }
        }
    });
}

// ── le navigateur de projet ─────────────────────────────────────────────────

/// **Le navigateur de projet** — le *Project Browser* de Revit : ce que le
/// monde porte, rubrique par rubrique, et un clic qui y mène. L'arbre, la
/// recherche et ce qu'un clic fait se décident dans l'état
/// (`crate::navigateur`) ; ici, on dessine.
fn navigateur(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.add(
        egui::TextEdit::singleline(&mut e.recherche_du_projet)
            .hint_text("chercher un niveau, un type, une note…")
            .desired_width(f32::INFINITY),
    );
    let recherche = e.recherche_du_projet.trim().to_string();
    let arbre = e.navigateur(&recherche);
    if arbre.is_empty() {
        ui.label(RichText::new(format!("rien ne répond à « {recherche} »")).color(p.texte_3));
        return;
    }
    // Pendant une recherche, tout se déplie — sous d'AUTRES clés : les plis
    // choisis à la main se retrouvent quand on efface.
    let cherche = !recherche.is_empty();
    let mut aller = None;
    for (r, entrees) in &arbre {
        let titre = format!(
            "{}  {}  ·  {}",
            icone_de_rubrique(*r),
            r.titre(),
            entrees.len()
        );
        egui::CollapsingHeader::new(RichText::new(titre).color(p.texte_2))
            .id_salt(("projet", *r, cherche))
            .default_open(true)
            .show(ui, |ui| {
                for en in entrees {
                    ligne_du_projet(ui, en, cherche, &mut aller);
                }
            });
    }
    if let Some(d) = aller {
        e.aller_a(d);
    }
    if !cherche && arbre.len() <= 2 {
        ui.label(
            RichText::new(
                "les types, les composants et les notes s'y rangent à mesure qu'on les pose",
            )
            .small()
            .color(p.texte_3),
        );
    }
}

/// L'icône d'une rubrique : celle de l'outil qui en pose les lignes — le
/// rail et le navigateur disent la même chose de la même façon.
fn icone_de_rubrique(r: Rubrique) -> &'static str {
    match r {
        Rubrique::Niveaux => icone::BUILDINGS,
        Rubrique::Vues => icone::CAMERA,
        Rubrique::Types(c) => icone_outil(Etat::outil_de(c)),
        Rubrique::Composants => icone_outil(Outil::Composant),
        Rubrique::Notes => icone_outil(Outil::Note),
    }
}

/// Une ligne du navigateur, et ses enfants dépliables sous elle — les
/// éléments d'un type, les instances d'un composant. Le triangle déplie,
/// le nom y mène : deux gestes, deux cibles.
fn ligne_du_projet(ui: &mut Ui, en: &Entree, cherche: bool, aller: &mut Option<Destination>) {
    let aide = format!("{} — {}", en.texte, en.destination.aide());
    if en.enfants.is_empty() {
        if rangee_de_liste(ui, en.courante, &en.texte, &en.detail)
            .on_hover_text(aide)
            .clicked()
        {
            *aller = Some(en.destination);
        }
        return;
    }
    let id = ui.make_persistent_id(("projet-ligne", en.destination, cherche));
    let mut clic = false;
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, cherche)
        .show_header(ui, |ui| {
            clic = rangee_de_liste(ui, en.courante, &en.texte, &en.detail)
                .on_hover_text(&aide)
                .clicked();
        })
        .body(|ui| {
            for f in &en.enfants {
                ligne_du_projet(ui, f, cherche, aller);
            }
        });
    if clic {
        *aller = Some(en.destination);
    }
}

/// **Une rangée de liste**, à la manière des barres latérales d'Apple : le
/// nom à gauche, le détail en petit à droite, tous deux ROGNÉS à la largeur
/// — un nom de quatre-vingts caractères ne pousse pas l'inspecteur hors de
/// l'écran. Choisie, elle prend le voile de ce qui est choisi, et son détail
/// la couleur de son texte : c'est la paire que `tests/habit.rs` mesure.
fn rangee_de_liste(ui: &mut Ui, choisie: bool, texte: &str, detail: &str) -> egui::Response {
    let p = pal(ui);
    let pad = ui.spacing().button_padding;
    let largeur = ui.available_width().max(2.0 * pad.x + 1.0);
    let hauteur = ui.spacing().interact_size.y;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(largeur, hauteur), egui::Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            choisie,
            texte,
        )
    });
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let v = ui.style().interact_selectable(&r, choisie);
    if choisie || r.hovered() || r.has_focus() {
        ui.painter().rect(
            rect.expand(v.expansion),
            v.rounding,
            v.weak_bg_fill,
            v.bg_stroke,
        );
    }
    let couleur = v.text_color();
    let interieur = rect.shrink2(pad);
    let rogne = |t: &str, style: egui::TextStyle, c: Color32, max: f32| {
        let mut job = egui::text::LayoutJob::single_section(
            t.to_owned(),
            egui::TextFormat::simple(style.resolve(ui.style()), c),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(max.max(1.0));
        ui.fonts(|f| f.layout_job(job))
    };
    // Le détail d'abord : il prend au plus la moitié, le nom le reste.
    let d = (!detail.is_empty()).then(|| {
        let c = if choisie { couleur } else { p.texte_3 };
        rogne(detail, egui::TextStyle::Small, c, interieur.width() * 0.5)
    });
    let place_du_detail = d.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let nom = rogne(
        texte,
        egui::TextStyle::Button,
        couleur,
        interieur.width() - place_du_detail,
    );
    let y = |g: &std::sync::Arc<egui::Galley>| interieur.center().y - g.size().y * 0.5;
    ui.painter()
        .galley(egui::pos2(interieur.left(), y(&nom)), nom, couleur);
    if let Some(g) = d {
        let x = interieur.right() - g.size().x;
        ui.painter().galley(egui::pos2(x, y(&g)), g, couleur);
    }
    r
}

/// **La fiche de l'outil de sélection** — la baguette ou le pinceau : ce que
/// la fenêtre « Tool Options » d'Axiom montre pour eux.
fn fiche_selection(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    match e.outil_selection {
        OutilSelection::Boite => {}
        OutilSelection::Baguette => {
            let r = &mut e.reglage_baguette;
            etiquette(ui, &p, "Continue si");
            ui.horizontal_wrapped(|ui| {
                for c in tf_ops::Critere::TOUS {
                    ui.selectable_value(&mut r.critere, c, c.nom());
                }
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut r.voisinage, tf_ops::Voisinage::Faces, "par les faces")
                    .on_hover_text("Six voisins : deux blocs qui ne se touchent que par un coin ne se continuent pas.");
                ui.selectable_value(&mut r.voisinage, tf_ops::Voisinage::Tout, "coins compris")
                    .on_hover_text("Vingt-six voisins : une branche, un escalier posé en diagonale.");
            });
            ui.add(
                egui::Slider::new(&mut r.portee, 1..=tf_ops::baguette::PORTEE_MAX)
                    .text("portée (blocs)"),
            )
            .on_hover_text("Demi-côté de la boîte lue autour du clic. Au-delà, la sélection est COUPÉE — et le dit.");
            ui.add(
                egui::DragValue::new(&mut r.limite)
                    .speed(1000.0)
                    .range(1..=tf_ops::baguette::LIMITE_MAX)
                    .prefix("au plus ")
                    .suffix(" cases"),
            );
            ui.label(
                RichText::new("gauche remplace · Ctrl + gauche ajoute · droit retire")
                    .small()
                    .color(p.texte_3),
            );
        }
        OutilSelection::Pinceau => {
            reglage_pinceau(ui, e);
            ui.label(
                RichText::new(
                    "gauche ajoute à une forme libre, remplace une boîte · Ctrl \
                     ajoute toujours · droit retire",
                )
                .small()
                .color(p.texte_3),
            );
        }
        OutilSelection::Lasso => {
            let r = &mut e.reglage_lasso;
            ui.add(
                egui::Slider::new(&mut r.profondeur, 1..=crate::lasso::PROFONDEUR_MAX)
                    .text("profondeur (blocs)"),
            )
            .on_hover_text(
                "Combien de blocs sous la surface VUE : 1 prend la peau, 3 une façade de \
                 trois blocs d'épaisseur. On ne traverse jamais un vide.",
            );
            ui.add(Interrupteur::new(
                &mut r.non_solides,
                "prendre aussi fleurs, herbes, torches",
            ))
            .on_hover_text(
                "Éteint, le lasso voit À TRAVERS ce qui ne bouche pas sa case : on entoure \
                     un terrain pour son sol, pas pour l'herbe qui le couvre.",
            );
            ui.label(
                RichText::new(
                    "Entourer ce qu'on VOIT, bouton tenu : gauche remplace · Ctrl + gauche \
                     ajoute · droit retire. En plan (F5), le contour se pose au sol.",
                )
                .small()
                .color(p.texte_3),
            );
        }
    }
}

/// Le rayon et la pointe du pinceau — partagés par le pinceau de sélection et
/// celui qui peint : une main qui change d'outil garde sa brosse.
/// **Les pinceaux de sculpture** : le pinceau commun, ce que font les trois
/// gestes, le bloc qu'on ajoute, et le lissage — ses champs viennent du
/// descripteur de « Lisser », bornes comprises : deux sources pour la même
/// borne divergeraient.
/// **La fiche du peintre en dégradé** : le pinceau, les paramètres de
/// l'opération « degrade » — DESSINÉS depuis son descripteur, comme le
/// lissage : un paramètre qu'elle gagne apparaît ici sans une ligne —, ses
/// deux points, et « Appliquer à la sélection ». Le départ et l'arrivée ne
/// se tapent pas : ce sont les clics qui les posent.
fn fiche_degrade(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    reglage_pinceau(ui, e);
    if let Some(d) = tf_ops::catalogue::descripteur("degrade") {
        for decl in d.params {
            if matches!(decl.nom, "depuis" | "vers") {
                continue;
            }
            let Some(mut v) = e.degrade.params.get(decl.nom).cloned() else {
                continue;
            };
            ui.label(decl.label);
            let aide = aide!(e);
            if champ(ui, decl, &mut v, aide) {
                e.degrade.params.poser(decl.nom, v);
            }
            if decl.nom == "blocs" {
                bouton_vers_l_assistant(ui, e);
            }
        }
    }
    ui.add_space(4.0);
    etiquette(ui, &p, "Points");
    let case = |c: Option<tf_world::coords::BlockPos>| {
        c.map_or_else(|| "—".to_string(), |c| format!("{}, {}, {}", c.x, c.y, c.z))
    };
    let tenue = if e.degrade.tenue { "  (tenue)" } else { "" };
    ui.label(format!("départ   {}", case(e.degrade.depart)));
    ui.label(format!("arrivée  {}{tenue}", case(e.degrade.arrivee)));
    match (e.degrade.depart, e.degrade.arrivee) {
        (None, _) => {
            ui.label(
                RichText::new("gauche : poser le départ, là où le premier bloc est pur")
                    .small()
                    .color(p.texte_3),
            );
        }
        (Some(_), None) => {
            ui.label(
                RichText::new(
                    "gauche : peindre — l'arrivée se pose là où le trait commence ; Ctrl + droit la pose et la tient",
                )
                .small()
                .color(p.texte_3),
            );
        }
        (Some(a), Some(b)) => match e.degrade.compiler(a, b) {
            Ok(d) => {
                let [dx, dy, dz] = [b.x - a.x, b.y - a.y, b.z - a.z].map(|v| v as f64);
                let longueur = (dx * dx + dy * dy + dz * dz).sqrt();
                let quoi = match d.forme() {
                    tf_ops::FormeDegrade::Plan => "de long",
                    tf_ops::FormeDegrade::Sphere => "de rayon",
                };
                ui.label(
                    RichText::new(format!(
                        "{} bloc(s) · ≈ {longueur:.0} blocs {quoi}",
                        d.bandes().len()
                    ))
                    .color(p.ok),
                );
            }
            Err(m) => {
                ui.label(RichText::new(m).color(p.attention));
            }
        },
    }
    let actif = e.editable && !e.occupe;
    let complet = e.degrade.depart.is_some() && e.degrade.arrivee.is_some();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                actif && complet && e.selection.boite().is_some(),
                bouton_principal(&p, &format!("{}  Appliquer à la sélection", icone::GRADIENT)),
            )
            .on_hover_text(
                "Le dégradé sur TOUTE la sélection, sa forme comprise, d'un seul coup — un mur entier sans pinceau.",
            )
            .clicked()
        {
            if let Some(d) = e.demande_degrade() {
                e.demande = Some(d);
            }
        }
        if ui
            .add_enabled(
                e.degrade.depart.is_some() || e.degrade.arrivee.is_some(),
                egui::Button::new("Oublier les points"),
            )
            .on_hover_text("Comme un clic droit, ou Échap.")
            .clicked()
        {
            e.oublier_degrade();
        }
    });
    for (geste, quoi) in [
        (
            "gauche",
            "le départ s'il manque, puis peindre depuis l'arrivée",
        ),
        ("droit", "oublie les deux points"),
        ("Ctrl + gauche", "déplace le départ"),
        (
            "Ctrl + droit",
            "pose l'arrivée et la TIENT : les traits ne la bougent plus",
        ),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(geste).strong());
            ui.label(RichText::new(quoi).small().color(p.texte_2));
        });
    }
    ui.label(
        RichText::new(
            "Le premier bloc est pur au départ, le dernier à l'arrivée ; le passage se TRAME entre deux — la graine du projet le rejoue. Un trait est UNE opération : un seul Ctrl+Z le défait.",
        )
        .small()
        .color(p.texte_3),
    );
}

/// « Choisir par la couleur… », sous les blocs d'un peintre : amène
/// l'assistant de dégradé à l'écran.
fn bouton_vers_l_assistant(ui: &mut Ui, e: &mut Etat) {
    if ui
        .small_button(format!("{}  Choisir par la couleur…", icone::PALETTE))
        .on_hover_text(
            "L'assistant de dégradé : épinglez deux blocs, il trouve ceux qui vont entre — puis « Vers le … » les met ici.",
        )
        .clicked()
    {
        e.montrer_gamme = true;
    }
}

/// L'identifiant sous lequel la rangée de l'assistant range sa boîte, une
/// image après l'autre : c'est par lui qu'un test sait où cliquer — les
/// cases n'ont pas de texte à chercher.
pub const ID_RANGEE_DE_GAMME: &str = "rangée de l'assistant de dégradé";

/// Ce qu'un geste sur la rangée demande — appliqué APRÈS elle : on ne
/// change pas la liste qu'on est en train de dessiner.
enum GesteDeGamme {
    Choisir(usize),
    Tourner(usize, i64),
    Liberer(usize),
    EpinglerLeChoix(usize),
    EpinglerEnMain(usize),
    PrendreEnMain(usize),
}

/// Une couleur LINÉAIRE à l'écran : egui attend du sRGB.
fn en_ecran(l: [f32; 3]) -> Color32 {
    use tf_assets::couleur::en_srgb8;
    Color32::from_rgb(en_srgb8(l[0]), en_srgb8(l[1]), en_srgb8(l[2]))
}

/// Ce que l'infobulle d'une case dit d'elle.
fn bulle_de_case(r: &crate::gamme::Resolue, connue: bool) -> String {
    let pourquoi_vide = || {
        if r.cible.is_none() {
            "aucune case épinglée dont le pack connaisse la couleur"
        } else {
            "aucun bloc ne passe les filtres"
        }
    };
    match (&r.bloc, r.epinglee) {
        (Some(b), true) if connue => format!("{b}\népinglé"),
        (Some(b), true) => {
            format!("{b}\népinglé — le pack ne dit pas sa couleur : il ne guide pas le dégradé")
        }
        (Some(b), false) => format!(
            "{b}\nle {}{} plus proche sur {} · écart {:.3}\nclic droit : le suivant",
            r.rang + 1,
            if r.rang == 0 { "er" } else { "e" },
            r.candidats,
            r.ecart.unwrap_or(0.0)
        ),
        (None, _) => format!("libre — {}", pourquoi_vide()),
    }
}

/// **L'assistant de dégradé** — le
/// [*Gradient Helper*](https://axiomdocs.moulberry.com/builder/gradienthelper.html)
/// d'Axiom : une rangée de pastilles, la couleur de chaque bloc et, en
/// bande fine dessous, celle qui l'ATTENDAIT — l'écart entre les deux dit
/// ce que le pack n'a pas. Un clic choisit une case, le clic droit donne à
/// une case libre le bloc suivant. Tout ce qui décide est dans l'état
/// (`gamme.rs`, `Etat::gamme_resolue`) ; ici on dessine.
fn assistant_de_degrade(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let resolue = e.gamme_resolue();
    let n = resolue.len();
    if e.couleurs().is_empty() {
        ui.label(
            RichText::new(
                "Le pack ne donne la couleur d'aucun bloc : rien à proposer. Les cases épinglées partent quand même.",
            )
            .small()
            .color(p.attention),
        );
    }
    let mut geste = None;
    // La rangée : une marque d'épingle au-dessus, la pastille, puis la bande
    // de la cible. Les marques et le contour vivent HORS des pastilles —
    // sur le fond du panneau, où leur contraste se mesure ; posés sur une
    // couleur de bloc quelconque, ils disparaîtraient sur la moitié d'elles.
    let pas = (ui.available_width() / n.max(1) as f32)
        .floor()
        .clamp(6.0, 40.0);
    let (marque, haut, bande) = (6.0, 28.0, 6.0);
    let (boite, _) = ui.allocate_exact_size(
        egui::vec2(pas * n as f32, marque + haut + 3.0 + bande),
        egui::Sense::hover(),
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(ID_RANGEE_DE_GAMME), boite));
    let peintre = ui.painter_at(boite.expand(3.0));
    let mut choisie = None;
    for (i, r) in resolue.iter().enumerate() {
        let x = boite.left() + pas * i as f32;
        let case = egui::Rect::from_min_size(
            egui::pos2(x + 1.0, boite.top() + marque),
            egui::vec2(pas - 2.0, haut),
        );
        let cible = egui::Rect::from_min_size(
            egui::pos2(case.left(), case.bottom() + 3.0),
            egui::vec2(case.width(), bande),
        );
        let couleur = r
            .bloc
            .as_deref()
            .and_then(|b| crate::gamme::couleur_de(e.couleurs(), b));
        match couleur {
            Some(c) => {
                peintre.rect_filled(case, 2.0, en_ecran(c.lineaire));
            }
            None => {
                peintre.rect_stroke(case, 2.0, egui::Stroke::new(habit::TRAIT, p.ligne));
                peintre.text(
                    case.center(),
                    egui::Align2::CENTER_CENTER,
                    "?",
                    egui::FontId::proportional(11.0),
                    p.texte_3,
                );
            }
        }
        if let Some(t) = r.cible {
            let l = tf_assets::couleur::lineaire_de_oklab(t);
            peintre.rect_filled(cible, 1.0, en_ecran(l));
        }
        if r.epinglee {
            let haut_case = case.center_top();
            peintre.circle_filled(haut_case - egui::vec2(0.0, marque * 0.5), 2.0, p.texte);
        }
        if e.case_de_gamme == Some(i) {
            choisie = Some(case.union(cible).expand(2.0));
        }
        let rep = ui
            .interact(
                case.union(cible),
                egui::Id::new((ID_RANGEE_DE_GAMME, i)),
                egui::Sense::click(),
            )
            .on_hover_text(bulle_de_case(r, couleur.is_some()));
        if rep.clicked() {
            geste = Some(GesteDeGamme::Choisir(i));
        }
        // Une épinglée ne tourne pas : `Gamme::tourner` la refuse, c'est
        // l'état qui décide.
        if rep.secondary_clicked() {
            geste = Some(GesteDeGamme::Tourner(i, 1));
        }
    }
    // Le contour de la choisie APRÈS toutes les pastilles : la voisine,
    // peinte ensuite, en mangerait le bord.
    if let Some(c) = choisie {
        peintre.rect_stroke(c, 3.0, egui::Stroke::new(2.0_f32, p.accent));
    }
    // La case choisie.
    match e.case_de_gamme.filter(|&i| i < n) {
        Some(i) => {
            let r = &resolue[i];
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Case {}", i + 1)).strong());
                let etat = match (&r.bloc, r.epinglee) {
                    (_, true) => "épinglée".to_string(),
                    (Some(b), false) => format!(
                        "libre · {}, le {}{} plus proche sur {}",
                        gestes::nom_court(b),
                        r.rang + 1,
                        if r.rang == 0 { "er" } else { "e" },
                        r.candidats
                    ),
                    (None, false) => "libre · vide".to_string(),
                };
                ui.label(RichText::new(etat).small().color(p.texte_2));
            });
            let id = egui::Id::new("gamme-bloc");
            let aide = aide!(e);
            let largeur = ui.available_width();
            champ_de_bloc(ui, id, &mut e.saisie_de_gamme, aide, largeur);
            if !ui.memory(|m| m.has_focus(id)) {
                e.valider_saisie_de_gamme();
            }
            ui.horizontal_wrapped(|ui| {
                if r.epinglee {
                    if ui
                        .button(format!("{}  Libérer", icone::PUSH_PIN_SLASH))
                        .on_hover_text("La case reprend le bloc le plus proche de sa couleur.")
                        .clicked()
                    {
                        geste = Some(GesteDeGamme::Liberer(i));
                    }
                } else {
                    let plusieurs = r.candidats > 1;
                    if ui
                        .add_enabled(plusieurs, egui::Button::new(icone::CARET_LEFT))
                        .on_hover_text("Le bloc précédent, plus proche.")
                        .clicked()
                    {
                        geste = Some(GesteDeGamme::Tourner(i, -1));
                    }
                    if ui
                        .add_enabled(plusieurs, egui::Button::new(icone::CARET_RIGHT))
                        .on_hover_text("Le bloc suivant, un peu plus loin — comme le clic droit.")
                        .clicked()
                    {
                        geste = Some(GesteDeGamme::Tourner(i, 1));
                    }
                    if ui
                        .add_enabled(
                            r.bloc.is_some(),
                            egui::Button::new(format!("{}  Épingler", icone::PUSH_PIN)),
                        )
                        .on_hover_text("Ce bloc ne bougera plus quand les épinglées changeront.")
                        .clicked()
                    {
                        geste = Some(GesteDeGamme::EpinglerLeChoix(i));
                    }
                }
                if ui
                    .button(format!("{}  Bloc en main", icone::HAND_GRABBING))
                    .on_hover_text(format!(
                        "Épingle le bloc en main : {}",
                        gestes::nom_court(&e.bloc_tirage)
                    ))
                    .clicked()
                {
                    geste = Some(GesteDeGamme::EpinglerEnMain(i));
                }
                if ui
                    .add_enabled(
                        r.bloc.is_some(),
                        egui::Button::new(format!("{}  Prendre", icone::EYEDROPPER)),
                    )
                    .on_hover_text("Met ce bloc EN MAIN, pour peindre avec.")
                    .clicked()
                {
                    geste = Some(GesteDeGamme::PrendreEnMain(i));
                }
            });
        }
        None => {
            ui.label(
                RichText::new("Un clic sur une case la règle ; clic droit : le bloc suivant.")
                    .small()
                    .color(p.texte_3),
            );
        }
    }
    match geste {
        Some(GesteDeGamme::Choisir(i)) => e.choisir_case_de_gamme(i),
        Some(GesteDeGamme::Tourner(i, pas)) => {
            e.tourner_case(i, pas);
        }
        Some(GesteDeGamme::Liberer(i)) => {
            e.liberer_case(i);
        }
        Some(GesteDeGamme::EpinglerLeChoix(i)) => {
            if e.epingler_le_choix(i) {
                e.choisir_case_de_gamme(i);
            }
        }
        Some(GesteDeGamme::EpinglerEnMain(i)) => {
            if e.epingler_en_main(i) {
                e.choisir_case_de_gamme(i);
            }
        }
        Some(GesteDeGamme::PrendreEnMain(i)) => {
            e.prendre_case_en_main(i);
        }
        None => {}
    }
    // Les cases, puis ce qu'on propose.
    let epinglees = e.gamme.epinglees().len();
    let mut cases = e.gamme.cases.len();
    let plancher = epinglees.max(crate::gamme::CASES_MIN);
    if ui
        .add(egui::Slider::new(&mut cases, plancher..=crate::gamme::CASES_MAX).text("cases"))
        .on_hover_text("Les épinglées gardent leur place relative, celles des bouts aux bouts.")
        .changed()
    {
        e.redimensionner_gamme(cases);
    }
    etiquette(ui, &p, "Proposer seulement");
    ui.horizontal_wrapped(|ui| {
        let f = &mut e.gamme.filtres;
        ui.toggle_value(&mut f.cube, "cubes pleins").on_hover_text(
            "Rien qu'un cube qui remplit sa case : ni dalle, ni escalier, ni fleur.",
        );
        ui.toggle_value(&mut f.opaque, "opaques")
            .on_hover_text("Rien qu'on voie au travers : ni verre, ni feuilles, ni glace.");
        ui.toggle_value(&mut f.une_texture, "une seule texture")
            .on_hover_text("La même texture sur les six faces : pas de bûche, pas de citrouille.");
    });
    let (quoi, vers_bruit) = match e.outil {
        Outil::Bruit => ("bruit", true),
        _ => ("dégradé", false),
    };
    // Rien de tout ça n'écrit dans le monde : ni copie de travail ni moteur
    // libre ne sont requis — c'est le peintre qui écrira.
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(bouton_principal(
                &p,
                &format!("{}  Vers le {quoi}", icone::ARROW_SQUARE_IN),
            ))
            .on_hover_text(format!(
                "La rangée devient les blocs du {quoi} — une bande par suite de cases au même bloc, aussi large que la suite."
            ))
            .clicked()
        {
            if vers_bruit {
                e.gamme_vers_bruit();
            } else {
                e.gamme_vers_degrade();
            }
        }
        if ui
            .button(format!("{}  Reprendre ses blocs", icone::ARROW_SQUARE_OUT))
            .on_hover_text(format!(
                "Les blocs du {quoi} s'épinglent dans l'ordre, répartis sur la rangée."
            ))
            .clicked()
        {
            if vers_bruit {
                e.gamme_depuis_bruit();
            } else {
                e.gamme_depuis_degrade();
            }
        }
        if ui
            .button(format!("{}  Vers la barre", icone::TRAY_ARROW_DOWN))
            .on_hover_text("Les blocs de la rangée dans la barre, touches 1 et suivantes — neuf au plus.")
            .clicked()
        {
            e.gamme_vers_barre();
        }
    });
    ui.label(
        RichText::new(
            "Épinglez deux blocs ou plus : chaque case libre prend le bloc le plus proche de la couleur qui l'attend entre ses voisines, mêlée et comparée en OKLab — l'espace où un même écart se VOIT pareil partout. La bande fine montre cette couleur : l'écart entre les deux dit ce que le pack n'a pas.",
        )
        .small()
        .color(p.texte_3),
    );
}

/// **La fiche du peintre à bruit** : le pinceau, les paramètres de
/// l'opération « bruit » — DESSINÉS depuis son descripteur, comme ceux du
/// dégradé —, l'aperçu, et « Appliquer à la sélection ». Un réglage qui ne
/// changerait rien ne s'affiche pas : la finesse et la force d'une octave
/// à l'autre n'ont rien à dire avec une seule octave, le désordre rien à
/// un champ sans germes. Un champ muet se lit « l'outil ne marche pas ».
fn fiche_bruit(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    reglage_pinceau(ui, e);
    let genre = match e.bruit.params.get("genre") {
        Some(Valeur::Texte(g)) => tf_ops::GenreBruit::depuis_nom(g),
        _ => None,
    };
    let octaves = match e.bruit.params.get("octaves") {
        Some(Valeur::Entier(n)) => *n,
        _ => 1,
    };
    if let Some(d) = tf_ops::catalogue::descripteur("bruit") {
        for decl in d.params {
            let muet = match decl.nom {
                "lacunarite" | "gain" => octaves <= 1,
                "desordre" => !genre.is_some_and(|g| g.a_des_germes()),
                _ => false,
            };
            if muet {
                continue;
            }
            let Some(mut v) = e.bruit.params.get(decl.nom).cloned() else {
                continue;
            };
            ui.label(decl.label);
            let aide = aide!(e);
            if champ(ui, decl, &mut v, aide) {
                e.bruit.params.poser(decl.nom, v);
            }
            if decl.nom == "blocs" {
                bouton_vers_l_assistant(ui, e);
            }
            if decl.nom == "genre" {
                if let Some(g) = genre {
                    ui.label(RichText::new(g.premier_bloc()).small().color(p.texte_3));
                }
            }
        }
    }
    ui.add_space(4.0);
    etiquette(ui, &p, "Aperçu");
    match e.apercu_bruit() {
        Ok(a) => apercu_bruit(ui, &p, &a),
        Err(m) => {
            ui.label(RichText::new(m).color(p.attention));
        }
    }
    let actif = e.editable && !e.occupe;
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                actif && e.selection.boite().is_some(),
                bouton_principal(&p, &format!("{}  Appliquer à la sélection", icone::WAVES)),
            )
            .on_hover_text(
                "Le bruit sur TOUTE la sélection, sa forme comprise, d'un seul coup — \
                 un mur entier sans pinceau.",
            )
            .clicked()
        {
            if let Some(d) = e.demande_bruit() {
                e.demande = Some(d);
            }
        }
        if ui
            .button(format!("{}  Autre motif", icone::DICE_FIVE))
            .on_hover_text(
                "Comme un clic droit dans la vue : même champ, mêmes parts, un autre dessin.",
            )
            .clicked()
        {
            e.cliquer_bruit(true);
        }
    });
    for (geste, quoi) in [
        (
            "gauche",
            "peint le bruit sur ce qui est bâti sous le pinceau",
        ),
        ("droit", "tire le motif suivant — même champ, mêmes parts"),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(geste).strong());
            ui.label(RichText::new(quoi).small().color(p.texte_2));
        });
    }
    ui.label(
        RichText::new(
            "Chaque bloc couvre SA PART des cases : sa largeur sur la somme, quel que soit \
             le bruit — le champ est égalisé. Le motif se hache sur la position : la \
             graine du projet et le numéro de motif le rejouent. Un trait est UNE \
             opération : un seul Ctrl+Z le défait.",
        )
        .small()
        .color(p.texte_3),
    );
}

/// La teinte de la bande `k` sur `n` dans l'aperçu du bruit : du fond d'un
/// champ vers le texte, pour se lire sur les deux thèmes — calculée entre
/// deux couleurs de la PALETTE, aucune n'est écrite ici.
fn teinte_de_bande(p: &Palette, k: usize, n: usize) -> egui::Color32 {
    let t = if n <= 1 {
        0.5
    } else {
        0.18 + 0.82 * k as f32 / (n - 1) as f32
    };
    let (a, b) = (p.champ, p.texte);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// **L'aperçu du bruit** : la tranche vue d'en haut, une teinte par bloc,
/// les rangées fusionnées là où le bloc ne change pas ; le survol nomme le
/// bloc et la case. Puis la légende : chaque bloc, sa teinte, sa part.
fn apercu_bruit(ui: &mut Ui, p: &Palette, a: &crate::etat::ApercuBruit) {
    let n = crate::etat::COTE_APERCU_BRUIT;
    let cote = ui.available_width().clamp(96.0, 224.0);
    let (rect, reponse) = ui.allocate_exact_size(egui::vec2(cote, cote), egui::Sense::hover());
    let pas_px = cote / n as f32;
    let nb = a.blocs.len();
    let mut maillage = egui::Mesh::default();
    for ligne in 0..n {
        let rangee = &a.bandes[ligne * n..(ligne + 1) * n];
        let mut debut = 0;
        while debut < n {
            let b = rangee[debut];
            let mut fin = debut + 1;
            while fin < n && rangee[fin] == b {
                fin += 1;
            }
            let r = egui::Rect::from_min_max(
                rect.min + egui::vec2(debut as f32 * pas_px, ligne as f32 * pas_px),
                rect.min + egui::vec2(fin as f32 * pas_px, (ligne + 1) as f32 * pas_px),
            );
            maillage.add_colored_rect(r, teinte_de_bande(p, b as usize, nb));
            debut = fin;
        }
    }
    ui.painter().add(egui::Shape::mesh(maillage));
    ui.painter()
        .rect_stroke(rect, 0.0, egui::Stroke::new(1.0_f32, p.ligne_forte));
    if let Some(pos) = reponse.hover_pos() {
        let c = (((pos.x - rect.min.x) / pas_px) as usize).min(n - 1);
        let l = (((pos.y - rect.min.y) / pas_px) as usize).min(n - 1);
        let (x, z) = (
            a.origine.x + c as i32 * a.pas,
            a.origine.z + l as i32 * a.pas,
        );
        let nom = a
            .blocs
            .get(a.bandes[l * n + c] as usize)
            .map_or("?", |(_, b)| b.as_str());
        reponse.on_hover_text(format!("{nom}\n{x}, {}, {z}", a.origine.y));
    }
    let largeur = n as i32 * a.pas;
    ui.label(
        RichText::new(format!(
            "vu d'en haut, nord en haut · {largeur} × {largeur} blocs · y = {}",
            a.origine.y
        ))
        .small()
        .color(p.texte_3),
    );
    let total: u32 = a.blocs.iter().map(|(l, _)| l).sum::<u32>().max(1);
    for (k, (l, b)) in a.blocs.iter().enumerate() {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 2.0, teinte_de_bande(p, k, nb));
            ui.label(
                RichText::new(format!(
                    "{}  {} %",
                    b.strip_prefix("minecraft:").unwrap_or(b),
                    (100 * l + total / 2) / total
                ))
                .small(),
            );
        });
    }
}

fn fiche_sculpture(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    reglage_pinceau(ui, e);
    for (geste, quoi) in [
        (
            "gauche",
            "AJOUTE le bloc en main dans l'air, devant la surface visée",
        ),
        ("droit", "CREUSE ce qui est bâti sous le pinceau"),
        (
            "Ctrl + gauche",
            if e.sculpture_en_formes {
                "LISSE le terrain sous le pinceau, en dalles, escaliers et quarts de bloc"
            } else {
                "LISSE le terrain sous le pinceau"
            },
        ),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(geste).strong());
            ui.label(RichText::new(quoi).small().color(p.texte_2));
        });
    }
    ui.label(
        RichText::new(
            "Un trait est UNE opération — un seul Ctrl+Z le défait. Il ne touche \
             que les cases du trait, jamais sa boîte.",
        )
        .small()
        .color(p.texte_3),
    );
    bloc_en_main(ui, e);
    ui.add_space(4.0);
    etiquette(ui, &p, "Lissage");
    ui.add(Interrupteur::new(&mut e.sculpture_en_formes, "En formes"))
        .on_hover_text(
            "Ctrl + gauche habille la surface lissée de dalles, d'escaliers et de quarts de \
             bloc de la famille du bloc plein — « Lisser en formes » sous le pinceau",
        );
    if e.sculpture_en_formes {
        champs_de(ui, e, gestes::Sculpture::LisserFormes.op(), &[], |e| {
            &mut e.lissage_formes
        });
        let f = e.famille_du_pinceau();
        famille_du_lissage(ui, e, &f);
    } else {
        // Les défauts du descripteur y sont depuis le départ : un paramètre
        // absent est un paramètre que « Lisser » a gagné depuis, et la fiche
        // le montrera dès la prochaine séance.
        champs_de(ui, e, gestes::Sculpture::Lisser.op(), &[], |e| {
            &mut e.lissage
        });
    }
}

/// Les champs d'une opération du catalogue que la fiche d'un outil règle —
/// dessinés depuis le DESCRIPTEUR, bornes comprises —, sauf ceux de `sauf`,
/// que les gestes posent eux-mêmes. Un paramètre absent de `params` est un
/// paramètre que l'opération a gagné depuis : la fiche le montrera dès la
/// prochaine séance.
fn champs_de(
    ui: &mut Ui,
    e: &mut Etat,
    op: &str,
    sauf: &[&str],
    quel: fn(&mut Etat) -> &mut catalogue::Params,
) {
    let Some(d) = tf_ops::catalogue::descripteur(op) else {
        return;
    };
    for decl in d.params.iter().filter(|d| !sauf.contains(&d.nom)) {
        let Some(mut v) = quel(e).get(decl.nom).cloned() else {
            continue;
        };
        ui.label(decl.label);
        let aide = aide!(e);
        if champ(ui, decl, &mut v, aide) {
            quel(e).poser(decl.nom, v);
        }
    }
}

/// Ce que font les boutons d'un outil, une ligne par geste.
fn gestes_de_l_outil(ui: &mut Ui, p: &Palette, lignes: &[(&str, &str)]) {
    for (geste, quoi) in lignes {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(*geste).strong());
            ui.label(RichText::new(*quoi).small().color(p.texte_2));
        });
    }
}

/// `sauf`, plus « En formes » et les paramètres de la famille, que
/// [`en_formes`] dessine à part.
fn sans_famille<'a>(sauf: &[&'a str]) -> Vec<&'a str> {
    let mut v = sauf.to_vec();
    v.push(catalogue::EN_FORMES.nom);
    v.extend(catalogue::PARAMS_DE_FAMILLE);
    v
}

/// **« En formes »** dans la fiche d'un relief : l'interrupteur, puis —
/// allumé — le bloc plein, ses genres de formes, et la famille que le pack
/// lui donne, lue par la règle du moteur. Éteint, rien de la famille ne se
/// montre : il ne changerait rien.
fn en_formes(ui: &mut Ui, e: &mut Etat, op: &str, quel: fn(&mut Etat) -> &mut catalogue::Params) {
    let p = pal(ui);
    ui.add_space(4.0);
    etiquette(ui, &p, "En formes");
    let nom = catalogue::EN_FORMES.nom;
    let mut allume = matches!(quel(e).get(nom), Some(Valeur::Texte(t)) if t == "oui");
    if ui
        .add(Interrupteur::new(
            &mut allume,
            "Dalles, escaliers et quarts de bloc",
        ))
        .on_hover_text(
            "La surface visée garde sa fraction — la pente exacte, l'atténuation sans marche — \
             et chaque case du bord prend la forme de la famille qui l'épouse le mieux. Ce \
             qui monte est du bloc plein de la famille",
        )
        .changed()
    {
        quel(e).poser(nom, Valeur::texte(if allume { "oui" } else { "non" }));
    }
    if !allume {
        return;
    }
    let Some(d) = tf_ops::catalogue::descripteur(op) else {
        return;
    };
    let autres: Vec<&str> = d
        .params
        .iter()
        .map(|x| x.nom)
        .filter(|n| !catalogue::PARAMS_DE_FAMILLE.contains(n))
        .collect();
    champs_de(ui, e, op, &autres, quel);
    let params = quel(e).clone();
    let f = e.famille_depuis(&params);
    famille_du_lissage(ui, e, &f);
}

/// **La fiche du Relief** — l'*Elevation* d'Axiom : le pinceau, la hauteur
/// d'un trait, l'atténuation et son profil, puis le niveau et le sens
/// d'« Aplanir », et les mêmes gestes sur la sélection entière.
fn fiche_relief(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    reglage_pinceau(ui, e);
    champs_de(ui, e, "elever", &sans_famille(&[]), |e| {
        &mut e.relief.params
    });
    gestes_de_l_outil(
        ui,
        &p,
        &[
            ("gauche", "ÉLÈVE le terrain de la hauteur"),
            ("droit", "l'ABAISSE d'autant"),
            (
                "Ctrl + gauche",
                "l'APLANIT à la hauteur de la case pressée — gardée ci-dessous",
            ),
        ],
    );
    ui.label(
        RichText::new(
            "Chaque surface bouge avec sa peau — l'herbe reste dessus, la fleur aussi —, d'autant \
             moins qu'elle est près du BORD du trait : l'atténuation dit sur quelle part. Un trait \
             est UNE opération : un seul Ctrl+Z le défait.",
        )
        .small()
        .color(p.texte_3),
    );
    ui.add_space(4.0);
    etiquette(ui, &p, "Aplanir");
    champs_de(
        ui,
        e,
        "aplanir",
        &sans_famille(&["attenuation", "profil"]),
        |e| &mut e.relief.params,
    );
    en_formes(ui, e, "elever", |e| &mut e.relief.params);
    let actif = e.editable && !e.occupe && e.selection.boite().is_some();
    let h = e.relief.hauteur();
    let mut demande = None;
    ui.horizontal_wrapped(|ui| {
        let boutons = [
            (
                icone::ARROW_FAT_UP,
                "Élever",
                gestes::GesteRelief::Elever(h),
            ),
            (
                icone::ARROW_FAT_DOWN,
                "Abaisser",
                gestes::GesteRelief::Elever(-h),
            ),
            (
                icone::EQUALS,
                "Aplanir",
                gestes::GesteRelief::Aplanir(e.relief.niveau()),
            ),
        ];
        for (icone, quoi, geste) in boutons {
            if ui
                .add_enabled(actif, egui::Button::new(format!("{icone}  {quoi}")))
                .on_hover_text(format!(
                    "{} — sa forme comprise, d'un seul coup. La sélection borne ce qui se lit : \
                     une surface au-dessus d'elle ne bouge pas.",
                    geste.libelle_selection()
                ))
                .clicked()
            {
                demande = Some(geste);
            }
        }
    });
    if let Some(geste) = demande {
        if let Some(d) = e.demande_relief(geste) {
            e.demande = Some(d);
        }
    }
}

/// **La fiche de la Pente** — le *Slope* d'Axiom : le pinceau, la forme
/// (rampe ou cône), le sens, l'atténuation, puis les deux points et
/// « Appliquer à la sélection ».
fn fiche_pente(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    reglage_pinceau(ui, e);
    champs_de(ui, e, "pente", &sans_famille(&["depuis", "vers"]), |e| {
        &mut e.pente.params
    });
    en_formes(ui, e, "pente", |e| &mut e.pente.params);
    ui.add_space(4.0);
    etiquette(ui, &p, "Points");
    let case = |c: Option<tf_world::coords::BlockPos>| {
        c.map_or_else(|| "—".to_string(), |c| format!("{}, {}, {}", c.x, c.y, c.z))
    };
    let tenue = if e.pente.tenue { "  (tenue)" } else { "" };
    ui.label(format!("départ   {}", case(e.pente.depart)));
    ui.label(format!("arrivée  {}{tenue}", case(e.pente.arrivee)));
    match (e.pente.depart, e.pente.arrivee) {
        (None, _) => {
            ui.label(
                RichText::new("gauche : poser le départ, sur la surface qu'il garde")
                    .small()
                    .color(p.texte_3),
            );
        }
        (Some(_), None) => {
            ui.label(
                RichText::new(
                    "gauche : mettre en pente — l'arrivée se pose là où le trait commence ; \
                     Ctrl + droit la pose et la tient",
                )
                .small()
                .color(p.texte_3),
            );
        }
        (Some(a), Some(b)) => match e.pente.verifier(a, b) {
            Ok(()) => {
                let (dx, dz) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
                let longueur = (dx * dx + dz * dz).sqrt();
                let quoi = if e.pente.cone() {
                    "de rayon"
                } else {
                    "de long"
                };
                ui.label(
                    RichText::new(format!(
                        "{:+} bloc(s) de haut · ≈ {longueur:.0} blocs {quoi}",
                        b.y - a.y
                    ))
                    .color(p.ok),
                );
            }
            Err(m) => {
                ui.label(RichText::new(m).color(p.attention));
            }
        },
    }
    let actif = e.editable && !e.occupe;
    let complet = e.pente.depart.is_some() && e.pente.arrivee.is_some();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                actif && complet && e.selection.boite().is_some(),
                bouton_principal(&p, &format!("{}  Appliquer à la sélection", icone::ANGLE)),
            )
            .on_hover_text(
                "La pente sur TOUTE la sélection, sa forme comprise, d'un seul coup. La \
                 sélection borne ce qui se lit : une surface au-dessus d'elle ne bouge pas.",
            )
            .clicked()
        {
            if let Some(d) = e.demande_pente() {
                e.demande = Some(d);
            }
        }
        if ui
            .add_enabled(
                e.pente.depart.is_some() || e.pente.arrivee.is_some(),
                egui::Button::new("Oublier les points"),
            )
            .on_hover_text("Comme un clic droit, ou Échap.")
            .clicked()
        {
            e.oublier_pente();
        }
    });
    gestes_de_l_outil(
        ui,
        &p,
        &[
            (
                "gauche",
                "le départ s'il manque, puis la pente depuis l'arrivée",
            ),
            ("droit", "oublie les deux points"),
            ("Ctrl + gauche", "déplace le départ"),
            (
                "Ctrl + droit",
                "pose l'arrivée et la TIENT : les traits ne la bougent plus",
            ),
        ],
    );
    ui.label(
        RichText::new(
            "Chaque point garde la hauteur de sa case ; entre deux, le terrain suit la rampe, \
             constante en travers. En cône, le départ est le sommet (ou le fond) et l'arrivée \
             donne le rayon. Un trait est UNE opération : un seul Ctrl+Z le défait.",
        )
        .small()
        .color(p.texte_3),
    );
}

/// L'icône d'une forme de l'outil Forme.
pub fn icone_forme(g: gestes::GenreDeForme) -> &'static str {
    use gestes::GenreDeForme as G;
    match g {
        G::Sphere => icone::SPHERE,
        G::Dome => icone::MOSQUE,
        G::Cube => icone::CUBE,
        G::Cylindre => icone::CYLINDER,
        G::Cone => icone::TRAFFIC_CONE,
        G::Pyramide => icone::TRIANGLE,
        G::Tore => icone::LIFEBUOY,
    }
}

/// **La fiche du pot de peinture** — le *Floodfill* d'Axiom : jusqu'où la
/// région s'étend, ce qui la continue, et ce qu'on fait d'une région qui
/// sort de la portée. Les mots sont ceux du MOTEUR (`Etendue::nom`…) :
/// rien n'est recopié ici qui puisse diverger de ce qu'il relit.
fn fiche_pot(ui: &mut Ui, e: &mut Etat) {
    use tf_ops::remplissage::{Bord, Etendue, Ressemblance};
    let p = pal(ui);
    {
        let r = &mut e.reglage_remplissage;
        ui.horizontal_wrapped(|ui| {
            for x in Etendue::TOUTES {
                ui.selectable_value(&mut r.etendue, x, x.nom())
                    .on_hover_text(aide_etendue(x));
            }
        });
        ui.label(
            RichText::new(aide_etendue(r.etendue))
                .small()
                .color(p.texte_3),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("continue par");
            for x in Ressemblance::TOUTES {
                ui.selectable_value(&mut r.ressemblance, x, x.nom());
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("hors de portée");
            for x in Bord::TOUS {
                ui.selectable_value(&mut r.bord, x, x.nom())
                    .on_hover_text(match x {
                        Bord::Refuser => {
                            "Une région qui sort de la portée n'est pas fermée : rien \
                         n'est écrit, et la case par où elle sort se marque en rouge."
                        }
                        Bord::Rogner => {
                            "Le bord de la portée fait mur : la région s'arrête à lui, \
                         fermée ou non."
                        }
                    });
            }
        });
        ui.add(
            egui::Slider::new(&mut r.portee, 1..=gestes::PORTEE_POT_MAX)
                .logarithmic(true)
                .text("portée"),
        )
        .on_hover_text(
            "La demi-arête de la boîte autour du départ, en blocs. Elle se lit en \
             entier : la plus grande pèse 226 Mo le temps du remplissage.",
        );
    }
    match e.portee_du_pot() {
        Some(b) => {
            let (x, y, z) = b.size();
            ui.label(RichText::new(format!("portée : {x} × {y} × {z} blocs")).color(p.ok));
        }
        None => {
            ui.label(
                RichText::new("viser une face : la portée s'y montre avant le clic")
                    .small()
                    .color(p.texte_3),
            );
        }
    }
    if let Some(f) = e.fuite {
        ui.label(
            RichText::new(format!(
                "la dernière région sortait par {}, en ({}, {}, {}) — marquée en rouge ; \
                 Échap efface la marque",
                f.direction.avec_article(),
                f.case.x,
                f.case.y,
                f.case.z
            ))
            .small()
            .color(p.erreur),
        );
    }
    bloc_en_main(ui, e);
}

/// Ce qu'une étendue veut dire, en une phrase.
fn aide_etendue(x: tf_ops::remplissage::Etendue) -> &'static str {
    use tf_ops::remplissage::Etendue;
    match x {
        Etendue::Volume => "Tout ce qui est relié, dans les six directions.",
        Etendue::APlat => {
            "Seulement le plan de la face visée : un sol sans les murs, un mur sans \
             le plafond."
        }
        Etendue::SousLeDepart => {
            "Rien au-dessus du départ — le //fillr de WorldEdit : une grotte jusqu'à \
             mi-hauteur, une douve jusqu'au ras du sol."
        }
        Etendue::Bassin => {
            "Comme l'eau : elle monte d'une couche tant qu'elle ne déborde pas, et garde \
             la dernière qui tient — un bassin jusqu'à son bord le plus bas."
        }
    }
}

/// **L'outil Forme** — le *Shape* d'Axiom : la forme, sa taille (liée ou
/// axe par axe), son creux, et où elle se pose.
fn fiche_forme(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let mut genre = e.reglage_forme.genre;
    ui.horizontal_wrapped(|ui| {
        for g in gestes::GenreDeForme::TOUS {
            ui.selectable_value(&mut genre, g, format!("{}  {}", icone_forme(g), g.nom()));
        }
    });
    if genre != e.reglage_forme.genre {
        e.choisir_genre_de_forme(genre);
    }
    let max = gestes::TAILLE_FORME_MAX;
    {
        let r = &mut e.reglage_forme;
        if r.liees {
            let mut d = r.taille[0];
            if ui
                .add(
                    egui::Slider::new(&mut d, 1..=max)
                        .logarithmic(true)
                        .text("taille"),
                )
                .changed()
            {
                r.taille = gestes::taille_liee(r.genre, d);
            }
        } else {
            egui::Grid::new("taille_de_la_forme")
                .num_columns(2)
                .show(ui, |ui| {
                    for (k, nom) in ["largeur", "hauteur", "profondeur"].into_iter().enumerate() {
                        ui.label(nom);
                        ui.add(
                            egui::DragValue::new(&mut r.taille[k])
                                .range(1..=max)
                                .suffix(" bloc(s)"),
                        );
                        ui.end_row();
                    }
                });
        }
        let mut separees = !r.liees;
        if ui
            .add(Interrupteur::new(&mut separees, "tailles séparées"))
            .on_hover_text(
                "Décoché, un seul nombre règle la forme et elle garde ses proportions. \
                 Coché, largeur, hauteur et profondeur se règlent chacune.",
            )
            .changed()
        {
            r.liees = !separees;
            if r.liees {
                r.taille = gestes::taille_liee(r.genre, r.taille[0]);
            }
        }
        let s = r.taille_serree();
        let plus_petit = s.iter().copied().min().unwrap_or(1);
        let creux_max = plus_petit.div_ceil(2).max(1);
        r.creux = r.creux.min(creux_max);
        ui.add(egui::Slider::new(&mut r.creux, 0..=creux_max).text("creux"))
            .on_hover_text("0 : pleine. Sinon, l'épaisseur de la coque, en blocs.");
        if r.creux > 0 && r.a_une_base() {
            ui.add(Interrupteur::new(&mut r.ouverte, "ouverte sur sa base"))
                .on_hover_text(
                    "La coque reste ouverte du côté de la face où elle se pose : un dôme \
                 sans plancher, une tour sans fond, une pièce adossée au mur.",
                );
        }
        ui.add(Interrupteur::new(&mut r.garder, "garder ce qui est bâti"))
            .on_hover_text("Ne remplit que l'AIR : ce qui est déjà construit reste.");
        ui.horizontal(|ui| {
            ui.label("pivot");
            for pv in gestes::Pivot::TOUS {
                ui.selectable_value(&mut r.pivot, pv, pv.nom());
            }
        });
    }
    match e.placement_de_forme(false) {
        Some((b, _)) => {
            let (x, y, z) = b.size();
            ui.label(
                RichText::new(format!(
                    "{x} × {y} × {z} blocs, de ({}, {}, {}) à ({}, {}, {})",
                    b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z
                ))
                .color(p.ok),
            );
        }
        None => {
            ui.label(
                RichText::new("viser une face : la forme s'y montre avant le clic")
                    .small()
                    .color(p.texte_3),
            );
        }
    }
    for (geste, quoi) in [
        (
            "gauche",
            "POSE la forme du bloc en main, assise sur la face visée",
        ),
        ("droit", "la CREUSE dans la matière : sa base à la surface"),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(geste).strong());
            ui.label(RichText::new(quoi).small().color(p.texte_2));
        });
    }
    ui.label(
        RichText::new(
            "Sur la face, la HAUTEUR suit la face visée : sous un plafond la forme \
             pend, contre un mur elle en sort. Centrée, elle reste debout sur le bloc \
             visé. Un clic est UNE opération, qui ne paie que la forme.",
        )
        .small()
        .color(p.texte_3),
    );
    bloc_en_main(ui, e);
    pose_en_formes(
        ui,
        e,
        |e| &mut e.forme_en_formes,
        "Habiller en formes",
        "Pose dans le bloc en main, au huitième près, habillé de sa famille : dalles du bas \
         et du haut, escaliers à l'endroit et retournés, dalles et escaliers verticaux, quarts \
         de bloc — une sphère arrondie dessus, sur ses flancs et dessous. Rien ne s'y perd : \
         une case qui laisserait un huitième dehors prend la forme qui le couvre. Creuser \
         reste creuser",
    );
}

/// L'identifiant du champ de l'outil Texte : un test y tape comme au
/// clavier.
pub const ID_TEXTE_DE_L_OUTIL: &str = "texte-de-l-outil";

/// L'icône d'un alignement de texte.
fn icone_alignement(a: crate::texte::Alignement) -> &'static str {
    use crate::texte::Alignement as A;
    match a {
        A::Gauche => icone::TEXT_ALIGN_LEFT,
        A::Centre => icone::TEXT_ALIGN_CENTER,
        A::Droite => icone::TEXT_ALIGN_RIGHT,
    }
}

/// **La fiche de l'outil Texte** : le texte, sa police, sa hauteur en
/// blocs, son épaisseur, son alignement ; ce que le raster donne, ou ce qui
/// l'empêche — avant le clic.
fn fiche_texte(ui: &mut Ui, e: &mut Etat) {
    use crate::texte::{Alignement, Police, HAUTEUR_MAX, PROFONDEUR_MAX};
    let p = pal(ui);
    {
        let r = &mut e.reglage_texte;
        ui.add(
            egui::TextEdit::multiline(&mut r.texte)
                .id(egui::Id::new(ID_TEXTE_DE_L_OUTIL))
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("le texte à écrire — Entrée pour une ligne de plus"),
        );
        ui.horizontal_wrapped(|ui| {
            for po in Police::TOUTES {
                ui.selectable_value(&mut r.police, po, po.nom());
            }
        });
        ui.add(
            egui::Slider::new(&mut r.hauteur, 1..=HAUTEUR_MAX)
                .logarithmic(true)
                .text("hauteur"),
        )
        .on_hover_text(
            "La hauteur d'une CAPITALE, en blocs : un « H » de 12 fait 12 blocs. Les \
             jambages (g, p) descendent dessous, les accents montent dessus.",
        );
        ui.add(egui::Slider::new(&mut r.profondeur, 1..=PROFONDEUR_MAX).text("épaisseur"))
            .on_hover_text(
                "Combien de couches de blocs : hors de la face pour écrire, dans la \
                 matière pour graver.",
            );
        ui.horizontal_wrapped(|ui| {
            for a in Alignement::TOUS {
                ui.selectable_value(
                    &mut r.alignement,
                    a,
                    format!("{}  {}", icone_alignement(a), a.nom()),
                )
                .on_hover_text("Où le curseur tombe dans chaque ligne");
            }
        });
        ui.add(Interrupteur::new(&mut r.contour, "lettres creuses"))
            .on_hover_text("Seul le BORD de chaque lettre, d'un bloc d'épaisseur.");
        ui.add(Interrupteur::new(&mut r.garder, "garder ce qui est bâti"))
            .on_hover_text("N'écrit que dans l'AIR : ce qui est déjà construit reste.");
    }
    pose_en_formes(
        ui,
        e,
        |e| &mut e.reglage_texte.en_formes,
        "Lettres au demi-bloc",
        "Les lettres deux fois plus fines, habillées de la famille du bloc en main : dalles \
         et escaliers — VERTICAUX sur un mur —, quarts de bloc pour les pointes. La hauteur \
         d'une capitale ne change pas. Graver reste au bloc près",
    );
    match e.raster_texte() {
        Ok(t) => {
            let r = &t.raster;
            let posees = r.compte() as u64 * u64::from(e.reglage_texte.profondeur);
            let texte = if e.reglage_texte.en_formes {
                format!(
                    "{} × {} blocs au demi-bloc près · {} demi-case(s) par couche",
                    r.largeur.div_ceil(2),
                    r.hauteur.div_ceil(2),
                    r.compte()
                )
            } else {
                format!(
                    "{} × {} blocs · {} bloc(s) posé(s)",
                    r.largeur, r.hauteur, posees
                )
            };
            ui.label(RichText::new(texte).color(p.ok));
            if t.aretes.len() > crate::texte::ARETES_APERCU_MAX {
                ui.label(
                    RichText::new(
                        "aperçu simplifié : le contour des lettres est trop long à tracer \
                         à chaque image, la vue n'en montre que la boîte",
                    )
                    .small()
                    .color(p.texte_3),
                );
            }
        }
        Err(m) => {
            ui.label(RichText::new(m).color(p.attention));
        }
    }
    if e.placement_de_texte(false).is_none() {
        ui.label(
            RichText::new("viser une face : le texte s'y montre avant le clic")
                .small()
                .color(p.texte_3),
        );
    }
    for (geste, quoi) in [
        ("gauche", "ÉCRIT le texte du bloc en main sur la face visée"),
        ("droit", "le GRAVE dans la matière, de l'épaisseur réglée"),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(geste).strong());
            ui.label(RichText::new(quoi).small().color(p.texte_2));
        });
    }
    ui.label(
        RichText::new(
            "Sur un mur, les lettres se lisent debout ; sur un sol ou un plafond, à \
             l'endroit depuis où l'on regarde. Le curseur tient le pied de la dernière \
             ligne. Un clic est UNE opération, qui ne paie que les lettres.",
        )
        .small()
        .color(p.texte_3),
    );
    bloc_en_main(ui, e);
}

/// **La fiche du Chemin** : la courbe et ses réglages, le rayon et la
/// coupe, puis les nœuds en main et ce qu'on peut en faire.
fn fiche_chemin(ui: &mut Ui, e: &mut Etat) {
    use crate::chemin::{Courbe, Section, MOU_MAX, RAYON_MAX};
    let p = pal(ui);
    {
        let r = &mut e.reglage_chemin;
        ui.horizontal_wrapped(|ui| {
            for c in Courbe::TOUTES {
                ui.selectable_value(&mut r.courbe, c, c.nom())
                    .on_hover_text(c.aide());
            }
        });
        if r.courbe == Courbe::Chainette {
            ui.add(
                egui::Slider::new(&mut r.mou, 0..=MOU_MAX)
                    .text("mou")
                    .suffix(" %"),
            )
            .on_hover_text(
                "Le câble mesure la distance entre deux nœuds, plus ce pourcentage : à 0, \
                 il est tendu, donc droit.",
            );
            ui.add(Interrupteur::new(&mut r.arche, "en arche"))
                .on_hover_text("Le câble retourné : il monte au lieu de pendre.");
        }
        ui.add(egui::Slider::new(&mut r.rayon, 0..=RAYON_MAX).text("rayon"))
            .on_hover_text(
                "0 : un trait d'un bloc. Au-delà : un tube de 2 × rayon + 1 blocs de large.",
            );
        if r.rayon > 0 {
            ui.horizontal_wrapped(|ui| {
                for s in Section::TOUTES {
                    let aide = match s {
                        Section::Ronde => {
                            "une boule promenée le long de la courbe : un tube, un tunnel"
                        }
                        Section::APlat => {
                            "un ruban horizontal, un bloc par colonne : une route, une rampe"
                        }
                    };
                    ui.selectable_value(&mut r.section, s, s.nom())
                        .on_hover_text(aide);
                }
            });
        }
        ui.add(Interrupteur::new(&mut r.boucle, "bouclé"))
            .on_hover_text("Le dernier nœud se relie au premier.");
        ui.add(Interrupteur::new(&mut r.creuser, "creuser"))
            .on_hover_text(
                "Ce que le chemin traverse devient de l'air — et ses nœuds se posent DANS la \
             matière visée.",
            );
        if !r.creuser {
            ui.add(Interrupteur::new(&mut r.garder, "garder ce qui est bâti"))
                .on_hover_text("N'écrit que dans l'AIR : ce qui est déjà construit reste.");
        }
    }
    let n = e.noeuds_chemin.len();
    let suivi = e.noeuds_de_l_apercu().len();
    if suivi < 2 {
        ui.label(
            RichText::new(if n == 0 {
                "cliquer le premier nœud : sur une face, ou sur le plan de référence"
            } else {
                "viser où ira le nœud suivant : la courbe suit la souris"
            })
            .small()
            .color(p.texte_3),
        );
    } else {
        match e.courbe_du_chemin().as_ref() {
            Ok(c) => {
                let jusqu_ou = if suivi > n { " jusqu'au curseur" } else { "" };
                ui.label(
                    RichText::new(format!(
                        "{n} nœud(s) · ≈ {:.0} blocs de long{jusqu_ou}",
                        c.longueur()
                    ))
                    .color(p.ok),
                );
            }
            Err(m) => {
                ui.label(RichText::new(m).color(p.attention));
            }
        }
    }
    let actif = e.editable && !e.occupe;
    let verbe = if e.reglage_chemin.creuser {
        "Creuser"
    } else {
        "Poser"
    };
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                actif && n >= 2,
                bouton_principal(&p, &format!("{}  {verbe} le chemin", icone::PATH)),
            )
            .on_hover_text(aide_d_action("Poser le chemin", Action::Finir))
            .clicked()
        {
            e.agir(Action::Finir);
        }
        if ui
            .add_enabled(n > 0, egui::Button::new("Retirer un nœud"))
            .on_hover_text(aide_d_action(
                "Retirer le dernier nœud",
                Action::RetirerPoint,
            ))
            .clicked()
        {
            e.agir(Action::RetirerPoint);
        }
        if ui
            .add_enabled(n > 0, egui::Button::new("Abandonner"))
            .on_hover_text(aide_d_action("Abandonner", Action::Abandonner))
            .clicked()
        {
            e.agir(Action::Abandonner);
        }
        if ui
            .add_enabled(
                n == 0 && !e.dernier_chemin.is_empty(),
                egui::Button::new("Reprendre le dernier"),
            )
            .on_hover_text(
                "Remet en main les nœuds du dernier chemin posé : on corrige, Ctrl+Z défait \
                 l'ancien, Entrée pose le nouveau.",
            )
            .clicked()
        {
            e.reprendre_chemin();
        }
    });
    for (geste, quoi) in [
        (
            "gauche",
            "un nœud de plus, sur la face visée ou sur le plan",
        ),
        ("droit", "retire le dernier nœud"),
        ("Entrée", "pose le chemin du bloc en main — ou le creuse"),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(geste).strong());
            ui.label(RichText::new(quoi).small().color(p.texte_2));
        });
    }
    ui.label(
        RichText::new(
            "La courbe suit la souris avant le clic. Un chemin est UNE opération : un seul \
             Ctrl+Z le défait, et « Reprendre » rend ses nœuds.",
        )
        .small()
        .color(p.texte_3),
    );
    bloc_en_main(ui, e);
    pose_en_formes(
        ui,
        e,
        |e| &mut e.chemin_en_formes,
        "Habiller en formes",
        "Pose dans le bloc en main, habillé de sa famille : un tube ROND au huitième près — \
         dessus, flancs et dessous —, une route À PLAT par son dessus, moyenné le long \
         d'elle, en dalles sur une pente douce et en escaliers à 45°. Creuser reste creuser",
    );
}

/// **« En formes »** dans la fiche d'un outil qui POSE (la forme, le
/// chemin) : l'interrupteur, puis — allumé — les genres de formes de la
/// famille du bloc en main, le lissage du dessus, et la famille que le pack
/// lui donne, lue par la règle du moteur (`Etat::famille_de_pose`).
fn pose_en_formes(
    ui: &mut Ui,
    e: &mut Etat,
    quel: fn(&mut Etat) -> &mut bool,
    libelle: &str,
    aide: &str,
) {
    let p = pal(ui);
    ui.add_space(4.0);
    etiquette(ui, &p, "En formes");
    ui.add(Interrupteur::new(quel(e), libelle))
        .on_hover_text(aide);
    if !*quel(e) {
        return;
    }
    champs_de(ui, e, "poser-formes", &["matiere", "garder"], |e| {
        &mut e.pose_formes
    });
    let f = e.famille_de_pose();
    famille_du_lissage(ui, e, &f);
}

fn reglage_pinceau(ui: &mut Ui, e: &mut Etat) {
    ui.add(egui::Slider::new(&mut e.pinceau.rayon, 0..=gestes::RAYON_PROPOSE).text("rayon"));
    ui.horizontal(|ui| {
        for t in tf_ops::Pointe::TOUTES {
            ui.selectable_value(&mut e.pinceau.pointe, t, t.nom());
        }
    });
}

/// **Les niveaux**, à la Revit : des hauteurs NOMMÉES. Aller à un niveau pose
/// le plan de référence à sa hauteur — le plan reste la seule hauteur en
/// service, un niveau n'en est qu'un repère.
fn niveaux(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let au_plan = e.niveau_du_plan().filter(|_| e.plan.actif);
    let mut aller = None;
    let mut retirer = None;
    let mut regler = None;
    for (i, n) in e.niveaux.liste.iter().enumerate() {
        ui.horizontal(|ui| {
            let r = ui.selectable_label(
                au_plan == Some(i),
                format!("{}  {}", icone::STACK_SIMPLE, n.nom),
            );
            if r.on_hover_text("Y aller : le plan de référence prend cette hauteur")
                .clicked()
            {
                aller = Some(i);
            }
            let mut y = n.y;
            if ui
                .add(
                    egui::DragValue::new(&mut y)
                        .speed(0.25)
                        .range(PLAN_Y.0..=PLAN_Y.1)
                        .prefix("y "),
                )
                .changed()
            {
                regler = Some((i, y));
            }
            if ui
                .add_enabled(e.niveaux.liste.len() > 1, bouton_icone(icone::TRASH))
                .on_hover_text("Retirer ce niveau (il en reste toujours un)")
                .clicked()
            {
                retirer = Some(i);
            }
        });
    }
    if let Some((i, y)) = regler {
        e.regler_niveau(i, y);
    }
    if let Some(i) = aller {
        e.activer_niveau(i);
    }
    if let Some(i) = retirer {
        e.niveaux.retirer(i);
    }
    if let Some(n) = e.niveaux.liste.get_mut(e.niveaux.actif) {
        ui.horizontal(|ui| {
            ui.label("nom");
            ui.add(egui::TextEdit::singleline(&mut n.nom).desired_width(150.0));
        });
    }
    ui.horizontal(|ui| {
        if ui
            .button(format!("{}  Niveau au-dessus", icone::PLUS))
            .on_hover_text("Un étage plus haut que le plus haut niveau")
            .clicked()
        {
            let i = e.niveaux.ajouter(PLAN_Y.1);
            e.activer_niveau(i);
        }
        ui.add(
            egui::DragValue::new(&mut e.niveaux.hauteur_d_etage)
                .speed(0.25)
                .range(1..=64)
                .prefix("étage ")
                .suffix(" blocs"),
        );
    });
    if au_plan.is_none() && e.plan.actif {
        ui.label(
            RichText::new(format!("le plan (y = {}) n'est sur aucun niveau", e.plan.y))
                .small()
                .color(p.texte_3),
        );
    }
}

/// **L'historique**, comme la fenêtre d'Axiom : chaque action, et un clic y
/// REMONTE — le fil défait ou refait autant d'actions qu'il faut, une par une,
/// par le même chemin que Ctrl+Z.
fn historique(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let actif = e.editable && !e.occupe;
    let h = e.historique.clone();
    if h.entrees.is_empty() {
        ui.label(RichText::new("aucune action pour l'instant").color(p.texte_3));
        return;
    }
    let hauteur = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
    let mut vise: Option<Option<u64>> = None;
    // Le plancher égale le plafond : dans un inspecteur DÉFILÉ, egui ne
    // laisse à une aire imbriquée que ce qui reste de la vue au-dessus d'elle
    // — rien, donc son plancher de 64 points, deux lignes. Une liste plus
    // courte se resserre quand même sur ce qu'elle porte.
    egui::ScrollArea::vertical()
        .id_salt("historique")
        .max_height(190.0)
        .min_scrolled_height(190.0)
        .stick_to_bottom(true)
        .show_rows(ui, hauteur, h.entrees.len() + 1, |ui, rangs| {
            for k in rangs {
                // Le rang 0 est l'état d'avant toute action ; le rang k est
                // l'état APRÈS la k-ième.
                let (texte, ici, fait, apres) = if k == 0 {
                    ("état initial".to_string(), h.curseur == 0, true, None)
                } else {
                    let l = &h.entrees[k - 1];
                    let marque = if l.reprise {
                        icone::FLAG
                    } else {
                        icone::DOT_OUTLINE
                    };
                    (
                        format!("{marque}  {}", l.label),
                        h.curseur == k,
                        k <= h.curseur,
                        Some(l.id),
                    )
                };
                let couleur = if ici {
                    p.accent
                } else if fait {
                    p.texte
                } else {
                    p.texte_3
                };
                let r = ui.add_enabled(
                    actif,
                    egui::SelectableLabel::new(ici, RichText::new(texte).color(couleur)),
                );
                if r.clicked() && !ici {
                    vise = Some(apres);
                }
            }
        });
    if let Some(apres) = vise {
        e.demande = Some(e.demande_remonter(apres));
    }
    ui.label(
        RichText::new("en gris : ce qu'un Ctrl+Y referait · cliquer remonte jusque-là")
            .small()
            .color(p.texte_3),
    );
}

/// La place d'une section qu'on vient de dessiner : de `haut` (son titre)
/// jusqu'au curseur.
fn place_depuis(ui: &Ui, haut: f32) -> egui::Rect {
    egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), haut..=ui.cursor().top())
}

/// **Une section qu'on a demandé de MONTRER** : sa place, que l'inspecteur
/// demandera d'amener à l'écran, et la demande ne retombe qu'une fois
/// SERVIE — quand la place n'a plus bougé de DEUX images : le défilement a
/// fait ce qu'il pouvait, et le pli a fini de s'ouvrir (tant qu'il s'anime,
/// le bas de la section descend). « Son titre se voit » ne suffisait pas :
/// une section dont le titre se voyait déjà s'ouvrait à moitié sous le pli,
/// et n'en sortait plus.
///
/// Deux, parce qu'egui défile une image EN RETARD : la cible demandée à la
/// fin d'une image se pose au début de la suivante, APRÈS que son contenu a
/// été placé — cette image-là montre encore l'ancienne place. Une seule image
/// immobile retombait donc juste avant que la liste arrive à l'écran.
///
/// D'une IMAGE à l'autre, pas d'une passe : egui rejoue l'image dont une
/// grille se mesure, sans avoir défilé entre les deux passes. Une passe
/// rejouée se compare donc à ce que l'image d'AVANT a laissé, comme la
/// première passe — jamais à la passe jetée.
fn amener_jusqu_ici(ui: &mut Ui, cle: &str, haut: f32, montrer: &mut bool) -> egui::Rect {
    /// La place vue à une image, et depuis combien d'images elle tient ;
    /// `avant`, ce que l'image précédente avait laissé.
    #[derive(Clone, Copy)]
    struct Suivi {
        image: u64,
        place: egui::Rect,
        immobile: u8,
        avant: Option<(egui::Rect, u8)>,
    }
    let place = place_depuis(ui, haut);
    let ctx = ui.ctx().clone();
    let image = ctx.cumulative_pass_nr() - ctx.output(|o| o.num_completed_passes) as u64;
    let memo = ui.make_persistent_id(cle).with("place-amenee");
    let avant = match ctx.data(|d| d.get_temp::<Suivi>(memo)) {
        Some(s) if s.image == image => s.avant,
        Some(s) => Some((s.place, s.immobile)),
        None => None,
    };
    let immobile = match avant {
        Some((p, n)) if p == place => n + 1,
        _ => 0,
    };
    if immobile >= 2 {
        *montrer = false;
        ctx.data_mut(|d| d.remove::<Suivi>(memo));
    } else {
        let s = Suivi {
            image,
            place,
            immobile,
            avant,
        };
        ctx.data_mut(|d| d.insert_temp(memo, s));
    }
    place
}

/// **La nomenclature** — les *nomenclatures* de Revit : ce que la sélection
/// ou le presse-papiers demande d'OBJETS, rangés en piles et en boîtes de
/// shulker ; « Copier » la donne à un tableur. Le relevé se fait dans le fil
/// (`Commande::Recenser`) ; ici, on le dessine, marqué quand ce qu'il
/// recense a changé depuis (`Etat::nomenclature_perimee`).
fn nomenclature(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let actif = e.editable && !e.occupe;
    ui.horizontal_wrapped(|ui| {
        let sel = actif && e.selection.boite().is_some();
        if ui
            .add_enabled(
                sel,
                egui::Button::new(format!("{}  La sélection", icone::BOUNDING_BOX)),
            )
            .on_hover_text("ce que la sélection porte, sous sa forme — lu sans rien écrire")
            .clicked()
        {
            e.demande = e.demande_nomenclature_de_la_selection();
        }
        let presse = actif && e.presse.taille.is_some();
        if ui
            .add_enabled(
                presse,
                egui::Button::new(format!("{}  Le presse-papiers", icone::CLIPBOARD_TEXT)),
            )
            .on_hover_text(
                "ce que le presse-papiers porte — un plan pris dans la bibliothèque compris",
            )
            .clicked()
        {
            e.demande = e.demande_nomenclature_du_presse_papiers();
        }
    });
    let en_cours = e.nomenclature_en_cours();
    if en_cours {
        ui.label(
            RichText::new(format!("{}  relevé en cours…", icone::HOURGLASS))
                .small()
                .color(p.texte_2),
        );
    }
    let Some(r) = e.nomenclature.releve.clone() else {
        if !en_cours {
            ui.label(
                RichText::new(
                    "ce qu'il faut réunir pour bâtir : chaque objet, sa quantité, en piles et \
                     en boîtes de shulker",
                )
                .small()
                .color(p.texte_3),
            );
        }
        return;
    };
    let n = &r.nomenclature;
    ui.label(RichText::new(format!("{} : {} objets", r.source, n.total())).color(p.texte));
    if let Some(pourquoi) = e.nomenclature_perimee() {
        ui.label(
            RichText::new(format!(
                "{}  {pourquoi} — recenser à nouveau",
                icone::WARNING
            ))
            .small()
            .color(p.attention),
        );
    }
    if n.lignes.is_empty() {
        // Du feu seul n'est pas « que de l'air » : il se nomme plus bas.
        let rien = if n.sans_objet.is_empty() {
            "rien à réunir : que de l'air"
        } else {
            "aucun objet à réunir"
        };
        ui.label(RichText::new(rien).color(p.texte_3));
    } else {
        // Plancher et plafond égaux, comme l'historique : sinon, l'inspecteur
        // défilé jusqu'ici, la liste se tasse sur deux lignes.
        egui::ScrollArea::vertical()
            .id_salt("nomenclature")
            .max_height(260.0)
            .min_scrolled_height(260.0)
            .show(ui, |ui| {
                egui::Grid::new("nomenclature-lignes")
                    .num_columns(3)
                    .spacing([10.0, 3.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for titre in ["Objet", "Quantité", "Rangement"] {
                            ui.label(RichText::new(titre).small().color(p.texte_3));
                        }
                        ui.end_row();
                        for l in &n.lignes {
                            ui.label(gestes::nom_court(&l.objet))
                                .on_hover_text(&l.objet);
                            ui.label(RichText::new(l.quantite.to_string()).monospace());
                            let pile = tf_ops::nomenclature::taille_de_pile(&l.objet);
                            let rang = tf_ops::nomenclature::ranger(l.quantite, pile);
                            ui.label(RichText::new(rang.texte()).color(p.texte_2));
                            ui.end_row();
                        }
                    });
            });
    }
    // Hors de la liste qui défile : il n'y en a jamais plus de six (le feu,
    // les portails, la glace givrée — `SANS_OBJET`).
    if !n.sans_objet.is_empty() {
        ui.label(
            RichText::new("sans objet — aucun objet ne les pose :")
                .small()
                .color(p.texte_3),
        );
        for s in &n.sans_objet {
            ui.label(
                RichText::new(format!(
                    "{} · {} case(s)",
                    gestes::nom_court(&s.bloc),
                    s.cases
                ))
                .small()
                .color(p.texte_3),
            )
            .on_hover_text(&s.bloc);
        }
    }
    let a_copier = !n.lignes.is_empty() || !n.sans_objet.is_empty();
    if ui
        .add_enabled(
            a_copier,
            egui::Button::new(format!("{}  Copier", icone::COPY)),
        )
        .on_hover_text(
            "en texte tabulé — objet, quantité, boîtes, piles, reste — à coller dans un tableur",
        )
        .clicked()
    {
        ui.ctx().copy_text(tf_ops::nomenclature::en_texte(n));
        e.message = format!(
            "nomenclature copiée : {} ligne(s), à coller dans un tableur",
            n.lignes.len()
        );
    }
    // Ce qu'a coûté le relevé : COMPTÉ, pas chronométré.
    let c = &r.recensement;
    let [homogenes, entieres, bordees] = c.sections;
    let mut pied = format!("{} cases recensées", c.cases());
    if homogenes + entieres + bordees > 0 {
        pied.push_str(&format!(
            " · sections : {homogenes} d'un seul bloc, {entieres} entières, {bordees} en bordure"
        ));
    }
    if c.chunks_absents > 0 {
        pied.push_str(&format!(
            " · {} chunk(s) jamais générés, de l'air",
            c.chunks_absents
        ));
    }
    ui.label(RichText::new(pied).small().color(p.texte_3));
}

/// **La barre de blocs**, en bas de la vue comme celle du jeu : neuf blocs
/// sous la main, 1 à 9 pour les prendre. La case active RETIENT ce qu'on met
/// en main par ailleurs.
fn barre_de_blocs(ctx: &egui::Context, e: &mut Etat, vue: egui::Rect) {
    let p = e.palette();
    let a = e.habit.allure();
    let zone = vue;
    let n = e.barre.cases.len() as f32;
    let large = ((zone.width() - 48.0) / n - 4.0).clamp(40.0, 84.0);
    let lettres = (((large - 10.0) / 6.0) as usize).max(3);
    egui::Area::new(egui::Id::new("barre-de-blocs"))
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(zone.center_bottom() - egui::vec2(0.0, 10.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(p.panneau)
                .stroke(egui::Stroke::new(habit::TRAIT, p.ligne))
                .rounding(a.rayon_carte)
                .inner_margin(egui::Margin::same(5.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.horizontal(|ui| {
                        let mut choisi = None;
                        let mut gestes_de_bloc = Vec::new();
                        for (i, cle) in e.barre.cases.iter().enumerate() {
                            let actif = i == e.barre.active;
                            let nom = couper(&gestes::nom_court(cle), lettres);
                            let r =
                                case_de_la_barre(ui, &p, &e.vignettes, cle, &nom, i, actif, large)
                                    .on_hover_text(format!(
                                        "{cle} — touche {} · clic droit : favori, palette",
                                        i + 1
                                    ));
                            if r.clicked() {
                                choisi = Some(i);
                            }
                            r.context_menu(|ui| {
                                menu_de_bloc(ui, e, cle, None, &mut gestes_de_bloc)
                            });
                        }
                        if let Some(i) = choisi {
                            e.choisir_case(i);
                        }
                        appliquer_gestes_de_bloc(e, gestes_de_bloc);
                    });
                });
        });
}

/// **Un interrupteur** — ce qu'une case à cocher dit, à la manière des
/// réglages d'un générateur : une glissière qui se remplit de l'ACCENT quand
/// elle est allumée, son bouton qui glisse, le libellé à droite, et toute la
/// rangée cliquable. Même réponse qu'une case à cocher (`changed`, l'info
/// d'accessibilité `Checkbox`) : il la remplace sans rien changer à ce qui
/// l'écoute.
pub struct Interrupteur<'a> {
    allume: &'a mut bool,
    texte: egui::WidgetText,
}

impl<'a> Interrupteur<'a> {
    pub fn new(allume: &'a mut bool, texte: impl Into<egui::WidgetText>) -> Self {
        Interrupteur {
            allume,
            texte: texte.into(),
        }
    }
}

impl egui::Widget for Interrupteur<'_> {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        let p = pal(ui);
        let haut = (ui.spacing().interact_size.y * 0.7).round();
        let large = (haut * 1.75).round();
        let ecart = ui.spacing().icon_spacing.max(6.0);
        let galley = (!self.texte.is_empty()).then(|| {
            let largeur = ui.available_width() - large - ecart;
            self.texte
                .into_galley(ui, None, largeur, egui::TextStyle::Button)
        });
        let mut taille = egui::vec2(large, haut);
        if let Some(g) = &galley {
            taille.x += ecart + g.size().x;
            taille.y = taille.y.max(g.size().y);
        }
        taille.y = taille.y.max(ui.spacing().interact_size.y);
        let (rect, mut r) = ui.allocate_exact_size(taille, egui::Sense::click());
        if r.clicked() {
            *self.allume = !*self.allume;
            r.mark_changed();
        }
        let allume = *self.allume;
        r.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Checkbox,
                ui.is_enabled(),
                allume,
                galley.as_ref().map_or("", |g| g.text()),
            )
        });
        if ui.is_rect_visible(rect) {
            let t = ui.ctx().animate_bool_responsive(r.id, allume);
            let piste = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - haut / 2.0),
                egui::vec2(large, haut),
            );
            let melange = |a: Color32, b: Color32| {
                let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
                Color32::from_rgba_premultiplied(
                    m(a.r(), b.r()),
                    m(a.g(), b.g()),
                    m(a.b(), b.b()),
                    m(a.a(), b.a()),
                )
            };
            let (mut fond, mut bord) = (
                melange(p.champ, p.accent_plein),
                melange(p.ligne_forte, p.accent_plein),
            );
            let (mut bouton, mut encre) = (melange(p.texte_2, p.sur_accent), p.texte);
            if r.hovered() {
                bord = p.accent;
            }
            if !ui.is_enabled() {
                for c in [&mut fond, &mut bord, &mut bouton, &mut encre] {
                    *c = c.gamma_multiply(0.45);
                }
            }
            let peintre = ui.painter();
            peintre.rect(
                piste,
                haut / 2.0,
                fond,
                egui::Stroke::new(habit::TRAIT, bord),
            );
            let rayon = haut / 2.0 - 2.5;
            let x = egui::lerp(
                (piste.left() + haut / 2.0)..=(piste.right() - haut / 2.0),
                t,
            );
            peintre.circle_filled(egui::pos2(x, piste.center().y), rayon, bouton);
            if let Some(g) = galley {
                let pos = egui::pos2(piste.right() + ecart, rect.center().y - g.size().y / 2.0);
                peintre.galley(pos, g, encre);
            }
        }
        r
    }
}

/// La hauteur d'une case de la barre de blocs : l'icône, et le nom dessous.
const HAUT_DE_CASE: f32 = 54.0;
/// Le côté de l'icône d'une case.
const ICONE_DE_CASE: f32 = 30.0;

/// **Une case de la barre de blocs** — celle d'un inventaire : l'ICÔNE du
/// bloc, son numéro dans le coin, son nom dessous. Choisie, elle prend le
/// voile et le trait de l'accent, comme l'outil choisi du rail.
#[allow(clippy::too_many_arguments)]
fn case_de_la_barre(
    ui: &mut Ui,
    p: &Palette,
    v: &crate::vignettes::Vignettes,
    cle: &str,
    nom: &str,
    i: usize,
    actif: bool,
    large: f32,
) -> egui::Response {
    let a = allure(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(large, HAUT_DE_CASE), egui::Sense::click());
    let peintre = ui.painter();
    let (fond, bord) = if actif {
        (p.voile(60), egui::Stroke::new(habit::TRAIT, p.accent))
    } else if r.hovered() {
        (p.voile(28), egui::Stroke::new(habit::TRAIT, p.ligne_forte))
    } else {
        (p.carte, egui::Stroke::new(habit::TRAIT, p.ligne))
    };
    peintre.rect(rect, a.rayon, fond, bord);
    let icone = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 4.0 + ICONE_DE_CASE / 2.0),
        egui::Vec2::splat(ICONE_DE_CASE),
    );
    dessiner_vignette(ui, v, cle, icone);
    peintre.text(
        rect.left_top() + egui::vec2(5.0, 3.0),
        egui::Align2::LEFT_TOP,
        format!("{}", i + 1),
        egui::FontId::monospace(10.0),
        // Le texte, pas l'accent : posé sur le voile de l'accent, l'accent
        // ne se lirait plus — le trait de la case dit déjà qu'elle est prise.
        if actif { p.texte } else { p.texte_3 },
    );
    peintre.text(
        egui::pos2(rect.center().x, rect.bottom() - 4.0),
        egui::Align2::CENTER_BOTTOM,
        nom,
        egui::FontId::proportional(10.5),
        if actif { p.texte } else { p.texte_2 },
    );
    r
}

/// **La texture egui de la vignette d'un bloc**, créée à sa première demande
/// et gardée par le contexte sous la GÉNÉRATION des vignettes et le nom du
/// bloc : une texture ne survit pas au pack qui l'a dessinée. `None` tant
/// que les vignettes se dessinent, ou pour un bloc qui n'en a pas.
fn texture_de_bloc(
    ctx: &egui::Context,
    v: &crate::vignettes::Vignettes,
    cle: &str,
) -> Option<egui::TextureHandle> {
    let vignette = v.de(cle)?;
    let nom = crate::vignettes::nom_du_bloc(cle);
    let id = egui::Id::new(("vignette", v.generation(), &nom));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let cote = vignette.cote as usize;
    let image = egui::ColorImage::from_rgba_unmultiplied([cote, cote], &vignette.rgba);
    let t = ctx.load_texture(
        format!("vignette {nom}"),
        image,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// L'icône d'un bloc dans `rect` — rien tant que les vignettes se
/// dessinent : un emplacement vide vaut mieux qu'un carré faux.
fn dessiner_vignette(
    ui: &Ui,
    v: &crate::vignettes::Vignettes,
    cle: &str,
    rect: egui::Rect,
) -> bool {
    let Some(t) = texture_de_bloc(ui.ctx(), v, cle) else {
        return false;
    };
    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    ui.painter().image(t.id(), rect, uv, Color32::WHITE);
    true
}

/// **L'icône d'un bloc, ou ses initiales** : un bloc que le pack ne dessine
/// pas — un bloc du serveur quand son pack n'est pas là — montre deux
/// lettres de son nom (`gestes::monogramme`), pas une case vide.
fn vignette_ou_initiales(ui: &Ui, e: &Etat, cle: &str, rect: egui::Rect) {
    if dessiner_vignette(ui, &e.vignettes, cle, rect) {
        return;
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        gestes::monogramme(&e.nuancier.titre(cle)),
        egui::FontId::proportional((rect.height() * 0.42).clamp(9.0, 20.0)),
        pal(ui).texte_2,
    );
}

/// L'icône d'un bloc, `cote` points de côté, à sa place dans la rangée.
fn icone_de_bloc(ui: &mut Ui, v: &crate::vignettes::Vignettes, cle: &str, cote: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(cote), egui::Sense::hover());
    dessiner_vignette(ui, v, cle, rect);
}

/// Ce qu'un onglet de vue demande — appliqué APRÈS la rangée : on ne change
/// pas la liste qu'on est en train de dessiner.
enum GesteDeVue {
    Aller(usize),
    Nouvelle,
    Epingler(usize),
    Renommer(usize),
    FinirRenommage,
    AnnulerRenommage,
    Deplacer(usize, usize),
    Retirer(usize),
}

/// **Les vues enregistrées, en onglets** au coin de la vue — les
/// [*Saved Views*](https://axiomdocs.moulberry.com/editor/windows/views.html)
/// d'Axiom. Un clic va à une vue, et recliquer une vue ÉPINGLÉE y ramène ;
/// un double clic la renomme ; le clic droit dit tout ce qu'on peut en
/// faire ; « + » en enregistre une là où l'on est. Toujours là, même seule :
/// c'est ce qui dit qu'elles existent.
fn onglets_de_vues(ctx: &egui::Context, e: &mut Etat, vue: egui::Rect) {
    let p = e.palette();
    let a = e.habit.allure();
    let zone = vue;
    let mut geste = None;
    egui::Area::new(egui::Id::new("vues"))
        .pivot(egui::Align2::LEFT_TOP)
        .fixed_pos(zone.left_top() + egui::vec2(10.0, 10.0))
        .show(ctx, |ui| {
            ui.set_max_width((zone.width() - 20.0).max(120.0));
            egui::Frame::none()
                .fill(p.panneau)
                .stroke(egui::Stroke::new(habit::TRAIT, p.ligne))
                .rounding(a.rayon_carte)
                .inner_margin(egui::Margin::same(4.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.horizontal_wrapped(|ui| {
                        let n = e.vues.len();
                        let active = e.vues.active();
                        for (i, v) in e.vues.liste().iter().enumerate() {
                            if let Some((_, texte)) =
                                e.renommage_vue.as_mut().filter(|(j, _)| *j == i)
                            {
                                let r = ui.add(
                                    egui::TextEdit::singleline(texte)
                                        .desired_width(120.0)
                                        .char_limit(vues::NOM_MAX),
                                );
                                if r.lost_focus() {
                                    let echap = ui.input(|k| k.key_pressed(egui::Key::Escape));
                                    geste = Some(if echap {
                                        GesteDeVue::AnnulerRenommage
                                    } else {
                                        GesteDeVue::FinirRenommage
                                    });
                                } else if !r.has_focus() {
                                    r.request_focus();
                                }
                                continue;
                            }
                            let actif = i == active;
                            let titre = if v.epinglee {
                                format!("{} {}", icone::PUSH_PIN, v.nom)
                            } else {
                                v.nom.clone()
                            };
                            let texte = RichText::new(titre).small().color(if actif {
                                p.texte
                            } else {
                                p.texte_2
                            });
                            let r = ui
                                .add(egui::SelectableLabel::new(actif, texte))
                                .on_hover_text(aide_de_vue(i, v.epinglee));
                            if r.clicked() {
                                geste = Some(GesteDeVue::Aller(i));
                            }
                            if r.double_clicked() {
                                geste = Some(GesteDeVue::Renommer(i));
                            }
                            r.context_menu(|ui| {
                                let epingle = match (v.epinglee, actif) {
                                    (true, _) => (icone::PUSH_PIN_SLASH, "Désépingler"),
                                    (false, true) => (icone::PUSH_PIN, "Épingler ici"),
                                    (false, false) => (icone::PUSH_PIN, "Épingler"),
                                };
                                let mut choix = |ui: &mut Ui, ok: bool, ic: &str, nom: &str, g| {
                                    if ui
                                        .add_enabled(ok, egui::Button::new(format!("{ic}  {nom}")))
                                        .clicked()
                                    {
                                        geste = Some(g);
                                        ui.close_menu();
                                    }
                                };
                                choix(ui, true, epingle.0, epingle.1, GesteDeVue::Epingler(i));
                                choix(
                                    ui,
                                    true,
                                    icone::PENCIL_SIMPLE,
                                    "Renommer",
                                    GesteDeVue::Renommer(i),
                                );
                                choix(
                                    ui,
                                    i > 0,
                                    icone::CARET_LEFT,
                                    "Déplacer à gauche",
                                    GesteDeVue::Deplacer(i, i.saturating_sub(1)),
                                );
                                choix(
                                    ui,
                                    i + 1 < n,
                                    icone::CARET_RIGHT,
                                    "Déplacer à droite",
                                    GesteDeVue::Deplacer(i, i + 1),
                                );
                                ui.separator();
                                choix(
                                    ui,
                                    n > 1,
                                    icone::TRASH,
                                    "Retirer la vue",
                                    GesteDeVue::Retirer(i),
                                );
                            });
                        }
                        let plus = ui
                            .add_enabled(
                                n < vues::VUES_MAX,
                                egui::Button::new(RichText::new(icone::PLUS).small()).frame(false),
                            )
                            .on_hover_text(aide_d_action(
                                "Enregistrer une vue, là où l'on est",
                                Action::NouvelleVue,
                            ));
                        if plus.clicked() {
                            geste = Some(GesteDeVue::Nouvelle);
                        }
                    });
                });
        });
    match geste {
        Some(GesteDeVue::Aller(i)) => e.aller_a_la_vue(i),
        Some(GesteDeVue::Nouvelle) => {
            e.agir(Action::NouvelleVue);
        }
        Some(GesteDeVue::Epingler(i)) => e.epingler_vue(i),
        Some(GesteDeVue::Renommer(i)) => e.commencer_renommage(i),
        Some(GesteDeVue::FinirRenommage) => e.finir_renommage(),
        Some(GesteDeVue::AnnulerRenommage) => e.renommage_vue = None,
        Some(GesteDeVue::Deplacer(i, vers)) => e.deplacer_vue(i, vers),
        Some(GesteDeVue::Retirer(i)) => e.retirer_vue(i),
        None => {}
    }
}

/// La bulle d'un onglet de vue : son raccourci, et ce que l'épingle change.
fn aide_de_vue(i: usize, epinglee: bool) -> String {
    let touche = match gestes::raccourci_de(Action::Vue(i)) {
        Some(r) => format!("{} · ", r.combinaison()),
        None => String::new(),
    };
    if epinglee {
        format!(
            "{touche}épinglée : elle ramène toujours au même endroit, et un clic \
             de plus y ramène encore — clic droit pour le reste"
        )
    } else {
        format!(
            "{touche}elle retient où l'on était en la quittant — double clic : \
             renommer, clic droit : épingler, déplacer, retirer"
        )
    }
}

/// Coupe un nom à `n` caractères — des CARACTÈRES, pas des octets : un nom de
/// bloc en hangeul se couperait au milieu d'une lettre.
fn couper(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut c: String = s.chars().take(n.saturating_sub(1)).collect();
    c.push('…');
    c
}

/// Ce que le curseur désigne : la case qu'on casserait, celle où l'on
/// poserait, et ce à quoi l'accrochage tient.
fn sous_le_curseur(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    match (e.vise.case, e.vise.pose) {
        // Le plan de référence n'est pas un bloc : on ne propose pas de le
        // casser, on dit où l'on sélectionne et où l'on pose. La hauteur est
        // celle du PLAN, pas déduite de la case : vue d'en dessous, la case
        // visée est au-dessus de lui.
        (Some(c), pose) if e.vise.sur_le_plan => {
            ui.label(RichText::new(format!("plan de référence, y = {}", e.plan.y)).color(p.ok));
            ui.label(format!("case   : {}, {}, {}", c.x, c.y, c.z));
            if let Some(p) = pose {
                ui.label(format!("poser  : {}, {}, {}", p.x, p.y, p.z));
            }
        }
        (Some(c), pose) => {
            ui.label(format!("casser : {}, {}, {}", c.x, c.y, c.z));
            match pose {
                // **Les deux, parce que poser et casser ne visent pas la même
                // case.** Un rayon touche une face, donc un plan ENTRE deux
                // cases.
                Some(q) => ui.label(format!("poser  : {}, {}, {}", q.x, q.y, q.z)),
                None => ui.label(RichText::new("poser  : rien (on est dedans)").color(p.texte_3)),
            };
            if let Some(b) = e.bloc_vise.clone() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    icone_de_bloc(ui, &e.vignettes, &b, 18.0);
                    let r = match e.nuancier.nom_francais(&b) {
                        Some(fr) => ui.label(RichText::new(fr).small().color(p.texte_2)),
                        None => ui.label(RichText::new(&b).small().color(p.texte_3)),
                    };
                    r.on_hover_text(&b);
                });
                ui.horizontal(|ui| {
                    if ui
                        .small_button(format!("{}  prendre en main", icone::HAND_GRABBING))
                        .on_hover_text("le bloc visé, sous son état exact, devient le bloc en main")
                        .clicked()
                    {
                        e.prendre_en_main(&b);
                    }
                    let favori = e.palettes.est_favori(&b);
                    let t = RichText::new(format!("{}  favori", icone::STAR)).color(if favori {
                        p.attention
                    } else {
                        p.texte_2
                    });
                    if ui.add(egui::SelectableLabel::new(favori, t)).clicked() {
                        e.basculer_favori(&b);
                    }
                });
            }
        }
        _ => {
            ui.label(RichText::new("rien — le rayon ne touche pas").color(p.texte_3));
        }
    }

    // ── l'accrochage, et POURQUOI
    if let Some(a) = &e.vise.accroche {
        let n = a.axes_accroches();
        let quoi = match n {
            0 => "libre".to_string(),
            1 => "accroché à un PLAN".to_string(),
            2 => "accroché à une DROITE".to_string(),
            _ => "accroché à un POINT".to_string(),
        };
        ui.label(
            RichText::new(format!("inférence : {quoi}")).color(if n > 0 {
                p.ok
            } else {
                p.texte_3
            }),
        );
        // Une inférence qui accroche en SILENCE est une inférence qu'on
        // combat : on dit à quoi, axe par axe.
        for (k, r) in a.raisons.iter().enumerate() {
            if let Some(r) = r {
                let axe = ["x", "y", "z"][k];
                ui.label(
                    RichText::new(format!(
                        "  {axe} ➡ {} ({}, {}, {})",
                        r.genre.nom(),
                        r.reference.x,
                        r.reference.y,
                        r.reference.z
                    ))
                    .color(p.ok)
                    .small(),
                );
            }
        }
    }
}

/// La sélection : sa taille, ses coins, son alignement.
fn selection(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    match e.resume_selection() {
        None => {
            ui.label(
                RichText::new("aucune — gauche pose le coin 1, droit le coin 2").color(p.texte_3),
            );
        }
        Some(r) => {
            let (sx, sy, sz) = r.taille;
            ui.label(
                RichText::new(format!("{sx} × {sy} × {sz}"))
                    .family(habit::famille_titre(ui.ctx()))
                    .size(16.0),
            );
            match r.cases {
                Some(n) => {
                    ui.horizontal(|ui| {
                        pastille(ui, &p, "forme libre");
                        ui.label(
                            RichText::new(format!("{n} cases · boîte de {} blocs", r.volume))
                                .small()
                                .color(p.texte_2),
                        );
                    });
                    if e.contour_cases.is_none() {
                        ui.label(
                            RichText::new(
                                "contour trop détaillé pour être dessiné : la boîte le montre",
                            )
                            .small()
                            .color(p.texte_3),
                        );
                    }
                }
                None => {
                    ui.label(
                        RichText::new(format!("{} blocs", r.volume))
                            .small()
                            .color(p.texte_2),
                    );
                }
            }
            ui.label(
                RichText::new(format!(
                    "{}, {}, {} ↔ {}, {}, {}",
                    r.min.x, r.min.y, r.min.z, r.max.x, r.max.y, r.max.z
                ))
                .monospace()
                .color(p.texte_3),
            );
            // **Le coût n'est PAS ici.** Il dépend de l'opération : une
            // opération à portée `Colonne` ne verra jamais l'étage palette,
            // quelle que soit l'alignement de la sélection. Le dire deux fois
            // ferait dire deux choses différentes le jour où elles divergent.
            ui.label(
                RichText::new(if r.alignee_chunk {
                    "alignée sur les chunks"
                } else {
                    "non alignée sur les chunks"
                })
                .small()
                .color(if r.alignee_chunk { p.ok } else { p.texte_3 }),
            );
            placer(ui, e);
            if let Some(rc) = gestes::raccourci_de(Action::ToutDeselectionner) {
                ui.label(
                    RichText::new(format!("{} : tout désélectionner", rc.combinaison()))
                        .small()
                        .color(p.texte_3),
                );
            }
        }
    }
}

/// **Tourner, retourner, dupliquer** — les gestes de placement d'Axiom, en
/// une rangée : les quatre orientations sur place, et la copie à côté. Ici
/// ils visent TOUJOURS la sélection (Ctrl+R, lui, tourne ce qu'on a en main
/// quand on tient Coller ou Composant). Le sens antihoraire et le miroir
/// d'un axe choisi n'ont pas de touche : un bouton suffit.
fn placer(ui: &mut Ui, e: &mut Etat) {
    use tf_blocks::Transfo;
    let actif = e.editable && !e.occupe;
    let gestes: [(&str, String, Option<Transfo>); 5] = [
        (
            icone::ARROW_CLOCKWISE,
            aide_d_action("Un quart de tour, sens horaire", Action::Tourner),
            Some(Transfo::Rot90),
        ),
        (
            icone::ARROW_COUNTER_CLOCKWISE,
            "Un quart de tour, sens antihoraire".into(),
            Some(Transfo::Rot270),
        ),
        (
            icone::ARROWS_LEFT_RIGHT,
            format!("Retourner : {}", Transfo::MiroirX.nom()),
            Some(Transfo::MiroirX),
        ),
        (
            icone::ARROWS_DOWN_UP,
            format!("Retourner : {}", Transfo::MiroirZ.nom()),
            Some(Transfo::MiroirZ),
        ),
        (
            icone::COPY_SIMPLE,
            aide_d_action("Dupliquer à côté, vers où l'on regarde", Action::Dupliquer),
            None,
        ),
    ];
    let mut choisi = None;
    ui.horizontal(|ui| {
        for (ic, aide, geste) in gestes {
            if ui
                .add_enabled(actif, bouton_icone(ic))
                .on_hover_text(aide)
                .clicked()
            {
                choisi = Some(geste);
            }
        }
    });
    if let Some(g) = choisi {
        e.demande = match g {
            Some(t) => e.demande_pivoter(t),
            None => e.demande_dupliquer(),
        };
    }
}

/// **L'affichage** — le thème, le découpage, le plan de référence. Dans le
/// menu « Affichage » : ce n'est le réglage d'aucun outil.
fn affichage(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    etiquette(ui, &p, "Vues enregistrées");
    entree_d_action(
        ui,
        e,
        e.vues.len() < vues::VUES_MAX,
        icone::PLUS,
        "Nouvelle vue",
        Action::NouvelleVue,
    );
    let active = e.vues.active();
    let liste: Vec<(String, bool)> = e
        .vues
        .liste()
        .iter()
        .map(|v| (v.nom.clone(), v.epinglee))
        .collect();
    for (i, (nom, epinglee)) in liste.into_iter().enumerate() {
        let ic = match (i == active, epinglee) {
            (true, _) => icone::CHECK,
            (false, true) => icone::PUSH_PIN,
            (false, false) => icone::FRAME_CORNERS,
        };
        if i < 9 {
            entree_d_action(ui, e, true, ic, &nom, Action::Vue(i));
        } else if ui.button(format!("{ic}  {nom}")).clicked() {
            e.aller_a_la_vue(i);
            ui.close_menu();
        }
    }

    ui.separator();
    etiquette(ui, &p, "Vue");
    let mut en_plan = e.en_plan.is_some();
    let r = ui.add(Interrupteur::new(&mut en_plan, "Vue en plan"));
    let r = match gestes::raccourci_de(Action::VueEnPlan) {
        Some(k) => r.on_hover_text(format!("{} — {}", k.combinaison(), k.texte)),
        None => r,
    };
    if r.changed() {
        e.agir(Action::VueEnPlan);
    }
    let mut en_elevation = e.en_elevation.is_some();
    let r = ui.add(Interrupteur::new(
        &mut en_elevation,
        "Élévation, coupée verticalement",
    ));
    let r = match gestes::raccourci_de(Action::VueEnElevation) {
        Some(k) => r.on_hover_text(format!("{} — {}", k.combinaison(), k.texte)),
        None => r,
    };
    if r.changed() {
        e.agir(Action::VueEnElevation);
    }
    let mut en_orbite = e.orbite.is_some();
    let r = ui.add_enabled(
        e.en_plan.is_none() && e.en_elevation.is_none(),
        Interrupteur::new(&mut en_orbite, "Orbite autour du point visé"),
    );
    let r = match gestes::raccourci_de(Action::Orbite) {
        Some(k) => r.on_hover_text(format!(
            "{} — {} ; double-clic de molette : un autre point",
            k.combinaison(),
            k.texte
        )),
        None => r,
    };
    if r.changed() {
        e.agir(Action::Orbite);
    }
    // La coupe a besoin d'un NIVEAU : sans lui, rien ne dit où couper.
    let niveau = e.plan.hauteur().is_some();
    let r = ui.add_enabled(
        niveau && e.en_plan.is_none() && e.en_elevation.is_none(),
        Interrupteur::new(&mut e.coupe_3d, "Couper la vue 3D au niveau"),
    );
    if let Some(k) = gestes::raccourci_de(Action::CouperLaVue) {
        r.on_hover_text(format!(
            "{} — {} ; Page ↑ et Page ↓ montent et descendent la couche",
            k.combinaison(),
            k.texte
        ));
    }
    ui.horizontal(|ui| {
        entree_d_action(
            ui,
            e,
            true,
            icone::ARROW_FAT_UP,
            "Monter la couche",
            Action::MonterCouche,
        );
        entree_d_action(
            ui,
            e,
            true,
            icone::ARROW_FAT_DOWN,
            "Descendre",
            Action::DescendreCouche,
        );
    });
    let aide = if niveau {
        match e.hauteur_de_coupe() {
            Some(c) => format!("la coupe passe à y = {c}, un bloc et demi au-dessus du niveau"),
            None => String::new(),
        }
    } else {
        "pas de niveau : le plan est une vue de dessus, sans coupe".to_string()
    };
    ui.label(RichText::new(aide).small().color(p.texte_3));
    let n = e.notes.len();
    ui.add(Interrupteur::new(
        &mut e.montrer_notes,
        if n == 0 {
            "Notes".to_string()
        } else {
            format!("Notes ({n})")
        },
    ))
    .on_hover_text("les notes posées avec l'outil Note — Ctrl+N");
    if ui
        .button(format!("{}  Navigateur de projet", icone::TREE_VIEW))
        .on_hover_text(
            "les niveaux, les vues, les types, les composants et les notes du monde — un clic y mène",
        )
        .clicked()
    {
        e.montrer_le_projet();
        ui.close_menu();
    }
    // Les *nomenclatures* de Revit sont au menu Vue : on y va voir ce qu'un
    // projet demande, on n'y édite rien.
    if ui
        .add_enabled(
            e.editable && !e.occupe && e.selection.boite().is_some(),
            egui::Button::new(format!(
                "{}  Nomenclature de la sélection",
                icone::LIST_CHECKS
            )),
        )
        .on_hover_text(
            "les objets qu'il faut réunir pour bâtir la sélection, en piles et en boîtes",
        )
        .clicked()
    {
        e.demande = e.demande_nomenclature_de_la_selection();
        e.nomenclature.montrer = true;
        ui.close_menu();
    }

    ui.separator();
    etiquette(ui, &p, "Thème");
    for t in Theme::TOUS {
        ui.radio_value(&mut e.habit, t, t.nom());
    }

    ui.separator();
    etiquette(ui, &p, "Découpage");
    let mut chunks = e.quadrillage.chunks.is_some();
    if ui
        .add(Interrupteur::new(&mut chunks, "chunks (16)"))
        .changed()
    {
        e.quadrillage.chunks = chunks.then_some(2);
    }
    if let Some(r) = &mut e.quadrillage.chunks {
        ui.add(egui::Slider::new(r, 0..=8).text("rayon"));
    }
    let mut mca = e.quadrillage.mca.is_some();
    if ui
        .add(Interrupteur::new(&mut mca, "fichiers .mca (512)"))
        .changed()
    {
        e.quadrillage.mca = mca.then_some(1);
    }
    ui.label(
        RichText::new("les chunks se teignent par la parité de LEUR .mca")
            .small()
            .color(p.texte_3),
    );
    ui.horizontal(|ui| {
        ui.colored_label(BLEU, "■");
        ui.label(RichText::new("pair").small());
        ui.colored_label(ORANGE, "■");
        ui.label(RichText::new("impair").small());
        ui.colored_label(ROUGE, "■");
        ui.label(RichText::new(".mca").small());
    });

    ui.separator();
    etiquette(ui, &p, "Plan de référence");
    ui.horizontal(|ui| {
        ui.add(Interrupteur::new(&mut e.plan.actif, "viser le vide à y ="));
        ui.add_enabled(
            e.plan.actif,
            egui::DragValue::new(&mut e.plan.y)
                .speed(0.25)
                .range(PLAN_Y.0..=PLAN_Y.1),
        );
    });
    ui.label(
        RichText::new("ce que vise un rayon qui ne touche aucun bloc — un bloc gagne toujours")
            .small()
            .color(p.texte_3),
    );
    if e.monde_vide {
        ui.label(
            RichText::new("monde vide : une opération crée les chunks qui manquent")
                .small()
                .color(p.ok),
        );
    }
}

/// **La fiche de l'outil Extruder** : ce qui fait une face, jusqu'où elle se
/// lit, et ce que le geste vaut pendant qu'on le fait.
fn fiche_extrusion(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    match &e.extrusion {
        Some(x) => {
            let n = x.couches;
            ui.label(
                RichText::new(crate::etat::texte_extrusion(x.face.sortie, n)).color(if n >= 0 {
                    p.ok
                } else {
                    p.attention
                }),
            );
            ui.label(
                RichText::new(if n >= 0 {
                    "chaque colonne prolonge l'état de SA case, dans l'air seulement"
                } else {
                    "la face recule jusqu'au vide : un mur d'une épaisseur est percé, pas creusé au-delà"
                })
                .small()
                .color(p.texte_3),
            );
            if !e.saisie.vide() {
                ui.label(
                    RichText::new(format!("tapé : {} couche(s) — Entrée", e.saisie.lisible()))
                        .color(p.ok),
                );
            }
        }
        None => match &e.face_survolee {
            Some(f) => {
                ui.label(
                    RichText::new(format!(
                        "face {} : {} case(s)",
                        f.sortie.nom(),
                        f.cases.len()
                    ))
                    .color(p.ok),
                );
                if f.tronquee {
                    ui.label(
                        RichText::new(
                            "coupée à la limite — elle continue au-delà ; monter la limite \
                             pour la prendre entière",
                        )
                        .small()
                        .color(p.attention),
                    );
                }
            }
            None => {
                ui.label(
                    RichText::new(
                        "Viser un mur, un sol, un toit : la FACE se dessine en blanc. Gauche \
                         l'attrape — glisser, ou taper un nombre puis Entrée ; droit la fait \
                         avancer d'une couche, Ctrl + droit reculer d'une. Échap abandonne.",
                    )
                    .small()
                    .color(p.texte_3),
                );
            }
        },
    }
    let r = &mut e.reglage_extrusion;
    etiquette(ui, &p, "La face continue si");
    ui.horizontal_wrapped(|ui| {
        for c in tf_ops::Critere::TOUS {
            ui.selectable_value(&mut r.critere, c, c.nom());
        }
    });
    ui.add(
        egui::DragValue::new(&mut r.limite)
            .speed(1000.0)
            .range(1..=tf_ops::baguette::LIMITE_MAX)
            .prefix("au plus ")
            .suffix(" cases"),
    )
    .on_hover_text("Au-delà, la face est COUPÉE — et le dit.");
}

/// **La fiche du MÈTRE** : la mesure en entier — chaque axe nommé, les deux
/// points, la distance de centre à centre — et, tant qu'il n'y en a pas, ce
/// que font les boutons.
fn fiche_metre(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let Some(m) = e.metre else {
        ui.label(
            RichText::new(
                "Clic gauche sur une case, puis sur une autre : ce qui les sépare, en \
                 blocs BORNES COMPRISES — un mur de x = 0 à x = 9 fait dix blocs — et \
                 de centre à centre.",
            )
            .small()
            .color(p.texte_3),
        );
        return;
    };
    ui.label(RichText::new(m.texte()).color(if m.fige { p.ok } else { p.texte_2 }));
    let n = m.blocs();
    let point = |q: tf_world::coords::BlockPos| format!("{}, {}, {}", q.x, q.y, q.z);
    egui::Grid::new("mesure_du_metre")
        .num_columns(2)
        .spacing([12.0, 2.0])
        .show(ui, |ui| {
            for (k, axe) in ["x", "y", "z"].into_iter().enumerate() {
                ui.label(
                    RichText::new(format!("{} ({axe})", gestes::AXES_DU_METRE[k])).color(p.texte_2),
                );
                ui.label(RichText::new(format!("{} bloc(s)", n[k])).monospace());
                ui.end_row();
            }
            ui.label(RichText::new("de centre à centre").color(p.texte_2));
            ui.label(RichText::new(gestes::decimale(m.distance())).monospace());
            ui.end_row();
            ui.label(RichText::new("de").color(p.texte_2));
            ui.label(RichText::new(point(m.a)).monospace());
            ui.end_row();
            ui.label(RichText::new("à").color(p.texte_2));
            ui.label(RichText::new(point(m.b)).monospace());
            ui.end_row();
        });
    ui.label(
        RichText::new(if m.fige {
            "Figée : elle reste à l'écran d'un outil à l'autre. Échap ou clic droit l'efface."
        } else {
            "Le second point suit la souris — clic gauche pour le figer."
        })
        .small()
        .color(p.texte_3),
    );
}

/// Ce que la liste des notes de la fiche demande — appliqué après elle.
enum GesteDeListe {
    Choisir(usize),
    Retirer(usize),
}

/// Un texte de note pour une ligne de liste : ses premiers caractères, et
/// « … » s'il en a plus. La bulle montre le texte entier.
fn resume_de_note(texte: &str) -> String {
    const N: usize = 34;
    let mut s: String = texte.chars().take(N).collect();
    if texte.chars().count() > N {
        s.push('…');
    }
    s
}

/// **La fiche de la Note** — les étiquettes de Revit : le texte de la
/// PROCHAINE note (ce que le clic gauche pose), la note choisie et son texte,
/// prêt à changer, puis toutes les notes du monde. Rien ne se décide ici :
/// chaque geste passe par l'état (`poser_note`, `valider_saisie_de_note`,
/// `retirer_note`…).
fn fiche_note(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.label(RichText::new("Texte de la prochaine note").color(p.texte_2));
    ui.add(
        egui::TextEdit::singleline(&mut e.texte_de_note)
            .hint_text("porte du donjon, à finir…")
            .char_limit(notes::TEXTE_MAX)
            .desired_width(f32::INFINITY),
    );
    let (aide, couleur) = if e.texte_de_note.trim().is_empty() {
        (
            "Tapez le texte, puis clic gauche sur une face : la note s'y pose, sa flèche sur \
             la face, son texte à côté. Elle vit hors de la save, dans le fichier des notes \
             du monde."
                .to_string(),
            p.texte_3,
        )
    } else {
        match notes::verifier_texte(&e.texte_de_note) {
            Ok(_) => (
                "Clic gauche sur une face : la note s'y pose. Clic droit : les notes de la \
                 case visée s'en vont."
                    .to_string(),
                p.texte_3,
            ),
            Err(m) => (m, p.attention),
        }
    };
    ui.label(RichText::new(aide).small().color(couleur));

    if let Some(n) = e.note_choisie.and_then(|i| e.notes.liste().get(i).cloned()) {
        let i = e.note_choisie.unwrap_or_default();
        ui.separator();
        ui.label(
            RichText::new(format!(
                "Note choisie · {}, {}, {} · face {}",
                n.case.x,
                n.case.y,
                n.case.z,
                n.face.nom()
            ))
            .color(p.texte_2),
        );
        let r = ui.add(
            egui::TextEdit::singleline(&mut e.saisie_de_note)
                .char_limit(notes::TEXTE_MAX)
                .desired_width(f32::INFINITY),
        );
        if r.lost_focus() {
            e.valider_saisie_de_note();
        }
        ui.horizontal(|ui| {
            if ui.button(format!("{}  Retirer", icone::TRASH)).clicked() {
                e.retirer_note(i);
            }
            if ui.button("Oublier le choix").clicked() {
                e.valider_saisie_de_note();
                e.note_choisie = None;
            }
        });
    }

    if !e.notes.is_empty() {
        ui.separator();
        let n = e.notes.len();
        ui.label(
            RichText::new(if n == 1 {
                "1 note dans ce monde".to_string()
            } else {
                format!("{n} notes dans ce monde")
            })
            .color(p.texte_2),
        );
        let mut geste = None;
        egui::ScrollArea::vertical()
            .id_salt("liste des notes")
            .max_height(200.0)
            .show(ui, |ui| {
                for (i, n) in e.notes.liste().iter().enumerate() {
                    ui.horizontal(|ui| {
                        let lieu = format!(
                            "{}, {}, {} · face {}",
                            n.case.x,
                            n.case.y,
                            n.case.z,
                            n.face.nom()
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{}  Retirer", icone::TRASH)).small(),
                                )
                                .frame(false),
                            )
                            .on_hover_text("retirer cette note")
                            .clicked()
                        {
                            geste = Some(GesteDeListe::Retirer(i));
                        }
                        if ui
                            .selectable_label(e.note_choisie == Some(i), resume_de_note(&n.texte))
                            .on_hover_text(format!("{}\n{lieu}", n.texte))
                            .clicked()
                        {
                            geste = Some(GesteDeListe::Choisir(i));
                        }
                    });
                }
            });
        match geste {
            Some(GesteDeListe::Choisir(i)) => e.choisir_note(i),
            Some(GesteDeListe::Retirer(i)) => e.retirer_note(i),
            None => {}
        }
    }
    ui.add(Interrupteur::new(
        &mut e.montrer_notes,
        "Montrer les notes dans la vue",
    ));
}

/// **La fiche de la Symétrie** — le *Setup Symmetry* d'Axiom : le nœud, les
/// miroirs, la rotation. Chaque changement passe par
/// `Etat::regler_symetrie`, qui refuse ce qui ne tiendrait pas : l'écran ne
/// montre jamais un réglage que le geste suivant refuserait.
fn fiche_symetrie(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let mut r = e.symetrie;
    match r.centre {
        None => {
            ui.label(
                RichText::new(
                    "Clic gauche pour poser le NŒUD : au milieu de la face visée, au milieu d'une de ses arêtes ou sur un coin, selon l'endroit où l'on clique. Chaque geste d'outil se répète alors sur ses images.",
                )
                .small()
                .color(p.texte_3),
            );
        }
        Some(n) => {
            ui.horizontal(|ui| {
                ui.add(Interrupteur::new(&mut r.active, "active"))
                    .on_hover_text(
                        "Éteinte, elle garde son nœud — gris dans la vue, jaune allumée.",
                    );
                ui.label(
                    RichText::new(gestes::nom_du_noeud(n))
                        .monospace()
                        .color(p.texte_2),
                );
            });
        }
    }
    ui.add(Interrupteur::new(&mut r.miroir_x, "miroir est-ouest"))
        .on_hover_text("Ce qui se pose à l'est du nœud se pose aussi à l'ouest.");
    ui.add(Interrupteur::new(&mut r.miroir_z, "miroir nord-sud"))
        .on_hover_text("Ce qui se pose au sud du nœud se pose aussi au nord.");
    ui.horizontal(|ui| {
        ui.label("rotation");
        for (ordre, nom) in [(1u8, "aucune"), (2, "demi-tour"), (4, "quart de tour")] {
            let essai = gestes::ReglageSymetrie { ordre, ..r };
            // Un quart de tour autour du milieu d'une arête ne retombe pas
            // sur la grille : grisé, avec la raison au survol.
            let tient = essai.verifier();
            let b = ui.add_enabled(
                tient.is_ok(),
                egui::SelectableLabel::new(r.ordre == ordre, nom),
            );
            if b.clicked() {
                r.ordre = ordre;
            }
            if let Err(raison) = tient {
                b.on_disabled_hover_text(raison);
            }
        }
    });
    if r != e.symetrie {
        e.regler_symetrie(r);
    }
    let r = e.symetrie;
    ui.label(RichText::new(r.resume()).color(if r.symetrie().is_some() {
        p.ok
    } else {
        p.texte_2
    }));
    if r.centre.is_some() && ui.button("Retirer le nœud").clicked() {
        e.retirer_noeud_symetrie();
    }
    ui.label(
        RichText::new(
            "Se répètent : poser, casser, extruder, peindre, dégradé, bruit, sculpter, forme, texte, chemin — en UNE annulation. Pas la sélection, ni « Appliquer à la sélection », ni les éléments typés, ni ce qu'on colle. Il n'y a pas de miroir haut-bas : un escalier n'a pas d'état « à l'envers ».",
        )
        .small()
        .color(p.texte_3),
    );
}

/// **La fiche de l'outil de Conception choisi** — ce qu'est la fenêtre
/// « Tool Options » d'Axiom : les réglages de l'outil, et ce qu'il fait
/// pendant qu'on le fait.
///
/// **Un geste qui ne DIT pas ce qu'il vaut est un geste qu'on refait trois
/// fois.** SketchUp affiche le nombre pendant le glissement, et c'est la
/// moitié de sa précision.
fn fiche_outil(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    match e.outil {
        Outil::Composant => composants(ui, e),
        Outil::Coller => coller(ui, e),
        Outil::Tampon => {
            fiche_tampon(ui, e);
            return;
        }
        Outil::Peindre => {
            reglage_pinceau(ui, e);
            ui.label(
                RichText::new(
                    "Peint ce qui est BÂTI : l'air reste de l'air. Un trait est UNE \
                     opération — un seul Ctrl+Z le défait.",
                )
                .small()
                .color(p.texte_3),
            );
            ui.add(Interrupteur::new(
                &mut e.peinture_en_formes,
                "Garder les formes",
            ))
            .on_hover_text(
                "Une dalle, un escalier, un quart de bloc repeints restent une dalle, un \
                 escalier, un quart de bloc — dans la matière du bloc en main, tournés de \
                 même. Une forme que la matière n'a pas reste telle quelle, et le journal \
                 la nomme",
            );
            bloc_en_main(ui, e);
            return;
        }
        Outil::Degrade => {
            fiche_degrade(ui, e);
            return;
        }
        Outil::Bruit => {
            fiche_bruit(ui, e);
            return;
        }
        Outil::PotDePeinture => {
            fiche_pot(ui, e);
            return;
        }
        Outil::Sculpter => {
            fiche_sculpture(ui, e);
            return;
        }
        Outil::Relief => {
            fiche_relief(ui, e);
            return;
        }
        Outil::Pente => {
            fiche_pente(ui, e);
            return;
        }
        Outil::Forme => {
            fiche_forme(ui, e);
            return;
        }
        Outil::Texte => {
            fiche_texte(ui, e);
            return;
        }
        Outil::Chemin => {
            fiche_chemin(ui, e);
            return;
        }
        Outil::Extruder => {
            fiche_extrusion(ui, e);
            return;
        }
        Outil::Volume => {
            fiche_volume(ui, e);
            return;
        }
        Outil::Suivre => {
            fiche_suivre(ui, e);
            return;
        }
        Outil::Mur | Outil::Dalle | Outil::Toit => {
            fiche_trace(ui, e);
            return;
        }
        Outil::Ouverture => {
            fiche_ouverture(ui, e);
            return;
        }
        Outil::Metre => {
            fiche_metre(ui, e);
            return;
        }
        Outil::Note => {
            fiche_note(ui, e);
            return;
        }
        Outil::Symetrie => {
            fiche_symetrie(ui, e);
            return;
        }
        Outil::Poser | Outil::Casser => {
            ui.label(
                RichText::new(
                    "Poser et casser ne visent pas la même case : un rayon touche \
                     une FACE, donc un plan ENTRE deux cases. « Sous le curseur » \
                     montre les deux.",
                )
                .small()
                .color(p.texte_3),
            );
            bloc_en_main(ui, e);
        }
        Outil::Deplacer => match &e.tirage {
            Some(t) if t.deplace => {
                let n = t.blocs;
                let vers = if n >= 0 { t.face } else { t.face.opposee() };
                ui.label(
                    RichText::new(format!("{} bloc(s) vers {}", n.abs(), vers.nom())).color(p.ok),
                );
                if let Some(r) = t.raison {
                    ui.label(
                        RichText::new(format!(
                            "accroché : {} ({}, {}, {})",
                            r.genre.nom(),
                            r.reference.x,
                            r.reference.y,
                            r.reference.z
                        ))
                        .small()
                        .color(p.ok),
                    );
                }
            }
            _ => {
                ui.label(
                    RichText::new(
                        "Clic gauche sur une FACE de la sélection, puis glisser le long \
                             de son axe : le CONTENU part, forme comprise — un lasso déplace \
                             ce qu'il a entouré. Un chiffre puis Entrée donne la distance. \
                             Droit ou Échap abandonne ; Ctrl+Z défait en une fois.",
                    )
                    .small()
                    .color(p.texte_3),
                );
            }
        },
        Outil::Tirer => {
            match &e.tirage {
                None => {
                    ui.label(
                        RichText::new(
                            "Clic gauche sur une FACE de la sélection, puis glisser. \
                             Droit ou Échap abandonne.",
                        )
                        .small()
                        .color(p.texte_3),
                    );
                }
                Some(t) => {
                    let n = t.blocs;
                    ui.label(
                        RichText::new(format!(
                            "{} {} de {} bloc(s)",
                            if n >= 0 { "tiré" } else { "poussé" },
                            t.face.nom(),
                            n.abs()
                        ))
                        .color(if n >= 0 { p.ok } else { p.attention }),
                    );
                    ui.label(
                        RichText::new(if n >= 0 {
                            "tirer POSE la matière"
                        } else {
                            "pousser pose de l'AIR"
                        })
                        .small()
                        .color(p.texte_3),
                    );
                    // **Une inférence qui accroche en SILENCE est une
                    // inférence qu'on combat.** Ce qui rend celle de SketchUp
                    // utilisable n'est pas sa précision, c'est qu'elle DIT ce
                    // qu'elle a attrapé.
                    if let Some(r) = t.raison {
                        ui.label(
                            RichText::new(format!(
                                "accroché : {} ({}, {}, {})",
                                r.genre.nom(),
                                r.reference.x,
                                r.reference.y,
                                r.reference.z
                            ))
                            .small()
                            .color(p.ok),
                        );
                    }
                }
            }
            bloc_en_main(ui, e);
        }
    }

    // ── l'accrochage : ce que la POSE fait de la case visée
    ui.add_space(4.0);
    etiquette(ui, &p, "Accrochage");
    ui.add(egui::Slider::new(&mut e.tolerance, 0..=8).text("tolérance (blocs)"));
    ui.label(
        RichText::new("0 éteint. La tolérance est en BLOCS, pas en pixels.")
            .small()
            .color(p.texte_3),
    );
}

/// **La fiche de l'outil Ouverture** : où elle tomberait sous le curseur,
/// et comment elle se pose — tournée, charnière de l'autre côté. Ce qu'elle
/// EST appartient à son type, dans la section d'à côté.
fn fiche_ouverture(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    match e.ouverture_visee() {
        Ok((elements::Implantation::Ouverture { hote, segment, .. }, b)) => {
            let largeur = 1 + (b.max.x - b.min.x).max(b.max.z - b.min.z);
            ui.label(format!(
                "mur n° {hote}, pan n° {} · {largeur} × {} bloc(s)",
                segment + 1,
                b.max.y - b.min.y + 1
            ));
        }
        Ok(_) => {}
        Err(m) => {
            ui.label(RichText::new(m).small().color(p.texte_3));
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.add(Interrupteur::new(
            &mut e.pose_ouverture.retourne,
            "tournée de l'autre côté",
        ))
        .on_hover_text("Le clic droit bascule aussi : une porte qui s'ouvre vers le dehors");
        ui.add(Interrupteur::new(
            &mut e.pose_ouverture.miroir,
            "charnière de l'autre côté",
        ));
    });
    ui.label(
        RichText::new(
            "Une ouverture vit DANS son mur : changer le type du mur la redessine, \
             retirer le mur l'emporte, et un Ctrl+Z les rend ensemble.",
        )
        .small()
        .color(p.texte_3),
    );
}

/// **La fiche d'un TRACÉ** — mur ou dalle : la hauteur où il se pose, ses
/// points, et la longueur qu'on tape. Le geste se DIT pendant qu'on le fait :
/// un segment de « 12 blocs » se vérifie avant le clic. Ce qu'il dessine est
/// à son TYPE, dans la section d'à côté.
fn fiche_trace(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let (etiquette, explication) = match e.outil {
        Outil::Mur => (
            "pied du mur",
            "le mur part DU plan et monte ; un point seul fait un poteau",
        ),
        Outil::Toit => (
            "bas du toit",
            "les marches du contour se posent SUR le plan — sur le haut des murs ; le débord \
             descend en dessous",
        ),
        _ => (
            "dalle sous",
            "la dalle est juste SOUS le plan : on y marche à la hauteur du niveau",
        ),
    };
    ui.horizontal(|ui| {
        ui.label(etiquette);
        ui.add(
            egui::DragValue::new(&mut e.plan.y)
                .speed(0.25)
                .range(PLAN_Y.0..=PLAN_Y.1)
                .prefix("y "),
        );
        if let Some(n) = e.niveau_du_plan().and_then(|i| e.niveaux.liste.get(i)) {
            pastille(ui, &p, &n.nom.clone());
        }
    });
    ui.label(RichText::new(explication).small().color(p.texte_3));
    if e.outil == Outil::Toit {
        sens_du_toit(ui, e);
    }
    points_du_trace(ui, e);
}

/// **Le tracé en cours** — par points ou par figure (R), ses points, la
/// figure ou le segment qui suit la souris, ce qu'on a tapé, et Finir,
/// Fermer, Retirer, Abandonner. Le mur, la dalle, le toit et Suivre le
/// partagent ; seuls le mur et Suivre se FERMENT d'un bouton — une dalle
/// l'est toujours.
fn points_du_trace(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let fermable = matches!(e.outil, Outil::Mur | Outil::Suivre);
    ui.add_space(4.0);
    bascule_de_trace(ui, e);
    let mode = e.mode_de_trace;
    let figure = !mode.par_points();
    let n = e.polyligne.points.len();
    match e.polyligne.points.last().copied() {
        None => {
            ui.label(
                RichText::new(if mode.depuis_le_centre() {
                    "gauche pose le centre sur le plan"
                } else if figure {
                    "gauche pose le premier coin sur le plan"
                } else {
                    "gauche pose le premier point sur le plan"
                })
                .color(p.texte_3),
            );
        }
        Some(d) => {
            if figure {
                let nom = if mode.depuis_le_centre() {
                    "centre"
                } else {
                    "coin 1"
                };
                ui.label(format!("{nom} : x {}, z {}", d[0], d[1]));
                mesure_de_figure(ui, e, d);
            } else {
                ui.label(format!("{n} point(s) — dernier : x {}, z {}", d[0], d[1]));
                match e.courbe_en_cours().as_deref() {
                    // La courbe dit ce qui partira : ses sommets, ou pourquoi
                    // elle ne partirait pas.
                    Some(Ok(c)) => {
                        ui.label(
                            RichText::new(format!(
                                "courbe jusqu'à la souris : {} sommet(s)",
                                c.len()
                            ))
                            .monospace()
                            .color(p.accent),
                        );
                    }
                    Some(Err(m)) => {
                        ui.label(RichText::new(m).small().color(p.attention));
                    }
                    None => {
                        if let Some(q) = e.point_de_trace() {
                            let (dx, dz) = (q[0] - d[0], q[1] - d[1]);
                            let l = dx.unsigned_abs().max(dz.unsigned_abs()) + 1;
                            ui.label(
                                RichText::new(format!("segment : {l} blocs (x {dx:+}, z {dz:+})"))
                                    .monospace()
                                    .color(p.accent),
                            );
                        }
                    }
                }
            }
            ui.label(if e.saisie.vide() {
                RichText::new(conseil_de_saisie(mode))
                    .small()
                    .color(p.texte_3)
            } else {
                RichText::new(format!(
                    "{} tapé(e)s : {} — Entrée pose {} vers la souris",
                    mode.grandeur().nom(),
                    e.saisie.lisible(),
                    match mode {
                        gestes::ModeDeTrace::Polyligne | gestes::ModeDeTrace::Courbe => "le point",
                        gestes::ModeDeTrace::Rectangle => "la pièce",
                        _ => "la figure",
                    }
                ))
                .color(p.ok)
            });
            let actif = e.editable && !e.occupe;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(actif, egui::Button::new("Finir"))
                    .on_hover_text(aide_d_action("Finir le tracé", Action::Finir))
                    .clicked()
                {
                    e.agir(Action::Finir);
                }
                if fermable
                    && !figure
                    && ui
                        .add_enabled(actif && n >= 3, egui::Button::new("Fermer"))
                        .on_hover_text("Relier le dernier point au premier : une boucle")
                        .clicked()
                {
                    e.demande = e.finir_trace(true);
                }
                if ui
                    .button("Retirer un point")
                    .on_hover_text(aide_d_action(
                        "Retirer le dernier point",
                        Action::RetirerPoint,
                    ))
                    .clicked()
                {
                    e.agir(Action::RetirerPoint);
                }
                if ui
                    .button("Abandonner")
                    .on_hover_text(aide_d_action("Abandonner", Action::Abandonner))
                    .clicked()
                {
                    e.agir(Action::Abandonner);
                }
            });
        }
    }
}

/// **La fiche de SUIVRE** : le profil qu'est la sélection, la bande que le
/// tracé en cours lui ferait balayer — AU PLUS, lue sur ses colonnes —, ce
/// qui serait refusé, et le tracé lui-même, aux gestes du mur. La hauteur
/// vient du PROFIL : le plan ne sert qu'à cliquer.
fn fiche_suivre(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    match e.selection.boite() {
        Some(b) => {
            let (sx, sy, sz) = b.size();
            ui.label(format!("profil : la sélection, {sx} × {sy} × {sz}"));
        }
        None => {
            ui.label(
                RichText::new(
                    "pas de profil : sélectionner d'abord, en Édition, une tranche en travers \
                     du tracé",
                )
                .color(p.attention),
            );
        }
    }
    ui.label(
        RichText::new(
            "Chaque colonne de la bande prend la colonne du profil à SA distance du tracé — \
             à droite du sens de marche, au-dehors d'un cercle — et ses blocs tournent avec \
             lui. L'air ne se pose pas ; le profil reste où il est.",
        )
        .small()
        .color(p.texte_3),
    );
    ui.horizontal(|ui| {
        ui.label("plan du tracé");
        ui.add(
            egui::DragValue::new(&mut e.plan.y)
                .speed(0.25)
                .range(PLAN_Y.0..=PLAN_Y.1)
                .prefix("y "),
        );
    });
    montee_de_suivre(ui, e);
    match e.directrice_en_cours() {
        Some(Ok(d)) => {
            let (texte, couleur) = match e.bande_de(&d) {
                Some(Bande::De(lo, hi)) => (
                    format!("bande : de {lo:+} à {hi:+} blocs du tracé, au plus"),
                    p.accent,
                ),
                Some(Bande::HorsDuTrace) => {
                    (tf_ops::suivre::HORS_DU_TRACE.to_string(), p.attention)
                }
                Some(Bande::TropGrande) => (
                    "bande : trop de colonnes pour la mesurer d'avance — le moteur comptera".into(),
                    p.texte_3,
                ),
                None => (String::new(), p.texte_3),
            };
            if !texte.is_empty() {
                ui.label(RichText::new(texte).color(couleur));
            }
            ui.label(
                RichText::new(d.to_string())
                    .small()
                    .monospace()
                    .color(p.texte_3),
            );
        }
        Some(Err(m)) => {
            ui.label(RichText::new(m).color(p.attention));
        }
        None => {}
    }
    points_du_trace(ui, e);
}

/// **Comment le tracé de Suivre MONTE** : par points, la couche au clic de
/// chacun — Page ↑ et Page ↓ entre deux clics ; en cercle ou en arc, de
/// tant de blocs par tour, sur des tours, dans un sens. Un polygone, un
/// rectangle, une ellipse restent plats, et la fiche le dit.
fn montee_de_suivre(ui: &mut Ui, e: &mut Etat) {
    use gestes::ModeDeTrace;
    let p = pal(ui);
    let aide = |ui: &mut Ui, t: &str| {
        ui.label(RichText::new(t).small().color(p.texte_3));
    };
    match e.mode_de_trace {
        ModeDeTrace::Polyligne | ModeDeTrace::Courbe => aide(
            ui,
            "Pour une rampe : Page ↑ ou Page ↓ entre deux clics — chaque point prend la \
             hauteur du plan à son clic, et le tracé monte de l'un à l'autre.",
        ),
        ModeDeTrace::Cercle | ModeDeTrace::Arc => {
            let m = &mut e.montee_de_suivre;
            let cercle = e.mode_de_trace == ModeDeTrace::Cercle;
            ui.horizontal(|ui| {
                ui.label(if cercle {
                    "monte de"
                } else {
                    "monte, sur l'arc, de"
                });
                ui.add(
                    egui::DragValue::new(&mut m.pas)
                        .range(0..=tf_ops::suivre::PAS_MAX)
                        .suffix(if cercle { " blocs par tour" } else { " blocs" }),
                );
            });
            if m.pas > 0 {
                ui.horizontal(|ui| {
                    if cercle {
                        ui.add(
                            egui::DragValue::new(&mut m.tours)
                                .range(1..=tf_ops::suivre::TOURS_MAX)
                                .suffix(" tour(s)"),
                        );
                    }
                    ui.selectable_value(&mut m.horaire, true, "horaire");
                    ui.selectable_value(&mut m.horaire, false, "antihoraire");
                });
                aide(
                    ui,
                    if cercle {
                        "Un escalier en colimaçon : une marche par seuil, et l'hélice part du \
                         point de l'anneau que l'on clique."
                    } else {
                        "L'arc monte d'un bout à l'autre, dans le sens choisi."
                    },
                );
            } else {
                aide(ui, "0 : à plat.");
            }
        }
        _ => aide(
            ui,
            "Ce tracé reste à plat : un cercle ou un arc s'enroulent, une polyligne ou une \
             courbe montent par leurs points.",
        ),
    }
}

/// **Par points, par deux coins ou par une figure** : le choix se voit et
/// se prend ici, et sa touche est écrite à côté — une bascule qu'on ne
/// trouve qu'au clavier est une bascule que personne ne trouve. Le mur, la
/// dalle, le toit et le volume la partagent, comme ils partagent la
/// polyligne. Le polygone y règle ses côtés, l'arc son angle.
fn bascule_de_trace(ui: &mut Ui, e: &mut Etat) {
    ui.horizontal_wrapped(|ui| {
        for m in gestes::ModeDeTrace::TOUS {
            let choisi = e.mode_de_trace == m;
            let aide = aide_d_action(
                match m {
                    gestes::ModeDeTrace::Polyligne => "Un point par clic",
                    gestes::ModeDeTrace::Courbe => {
                        "Un point par clic, et la courbe passe par chacun : un rempart qui \
                         serpente, un bassin, une allée de jardin"
                    }
                    gestes::ModeDeTrace::Rectangle => "Deux coins opposés : une pièce",
                    gestes::ModeDeTrace::Ellipse => {
                        "Deux coins de sa boîte : une arène — un carré donne un cercle"
                    }
                    gestes::ModeDeTrace::Cercle => {
                        "Le centre, puis un point de l'anneau : une tour ronde"
                    }
                    gestes::ModeDeTrace::Polygone => {
                        "Le centre, puis un sommet : une tour à pans, tournée vers la souris"
                    }
                    gestes::ModeDeTrace::Arc => {
                        "Le centre, puis le milieu de l'arc : un mur courbe, une abside — une \
                         dalle, un toit ou un volume en prennent la part de tarte"
                    }
                },
                Action::BasculerTrace,
            );
            if ui
                .selectable_label(choisi, m.nom())
                .on_hover_text(aide)
                .clicked()
                && !choisi
            {
                e.choisir_mode_de_trace(m);
            }
        }
    });
    if e.mode_de_trace == gestes::ModeDeTrace::Polygone {
        ui.horizontal(|ui| {
            ui.label("côtés");
            ui.add(
                egui::DragValue::new(&mut e.cotes_du_polygone)
                    .range(tf_ops::figure::COTES_MIN..=tf_ops::figure::COTES_MAX),
            )
            .on_hover_text(
                "Un nombre pair met un côté face à chaque axe, ou un sommet ; impair, un côté \
                 face à la souris et un sommet à l'opposé",
            );
        });
    }
    if e.mode_de_trace == gestes::ModeDeTrace::Arc {
        ui.horizontal(|ui| {
            ui.label("angle");
            ui.add(
                egui::DragValue::new(&mut e.angle_de_l_arc)
                    .range(tf_ops::figure::ANGLE_MIN..=tf_ops::figure::ANGLE_MAX)
                    .suffix("°"),
            )
            .on_hover_text(
                "180° : le demi-cercle, 90° : le coin arrondi. L'arc se tourne vers l'axe ou la \
                 diagonale la plus proche de la souris — les seules directions où il est \
                 symétrique",
            );
        });
    }
}

/// **Ce que mesure la figure en cours**, en accent — ou pourquoi elle serait
/// refusée, en couleur d'attention : une figure trop grande ne part pas, et
/// la fiche le dit avant le clic.
fn mesure_de_figure(ui: &mut Ui, e: &Etat, depart: [i32; 2]) {
    let p = pal(ui);
    if let Some(m) = e
        .point_de_trace()
        .and_then(|q| gestes::mesure_de_figure(e.mode_de_trace, depart, q, e.reglage_de_figure()))
    {
        ui.label(RichText::new(m).monospace().color(p.accent));
    }
    if let Some(Err(refus)) = e.figure_en_cours() {
        ui.label(RichText::new(refus.to_string()).small().color(p.attention));
    }
}

/// Ce qu'on peut taper après le premier point, selon le mode.
fn conseil_de_saisie(mode: gestes::ModeDeTrace) -> &'static str {
    match mode {
        gestes::ModeDeTrace::Polyligne | gestes::ModeDeTrace::Courbe => {
            "taper une longueur au clavier, puis Entrée"
        }
        gestes::ModeDeTrace::Rectangle => "taper « 5,3 » (ou « 5 » pour un carré), puis Entrée",
        gestes::ModeDeTrace::Ellipse => "taper « 21,15 » (ou « 21 » pour un cercle), puis Entrée",
        gestes::ModeDeTrace::Cercle | gestes::ModeDeTrace::Polygone | gestes::ModeDeTrace::Arc => {
            "taper un rayon, puis Entrée"
        }
    }
}

/// **La fiche du Volume** : où en est la face — à commencer, en traçage,
/// fermée —, sur quel plan, ce que le pousser-tirer vaut en cases, et le
/// bloc qu'il posera.
fn fiche_volume(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    let actif = e.editable && !e.occupe;
    match (e.volume_en_main.plan, e.texte_du_volume()) {
        (None, _) => {
            ui.label(
                RichText::new(
                    "Viser une face — un mur, un sol, un plafond, ou le plan de référence — et \
                     y poser des points ; le premier ou le dernier la ferme. Puis tirer pour un \
                     volume du bloc en main, ou pousser pour creuser. R : un rectangle, une \
                     ellipse, un cercle, un polygone, ou la part de tarte d'un arc.",
                )
                .small()
                .color(p.texte_3),
            );
            bascule_de_trace(ui, e);
        }
        (Some(plan), None) => {
            let [u, v] = plan.noms();
            let axe = ["x", "y", "z"][plan.axe()];
            ui.label(
                RichText::new(format!(
                    "sur la face {}, {axe} = {}",
                    plan.face.nom(),
                    plan.frontiere
                ))
                .color(p.ok),
            );
            bascule_de_trace(ui, e);
            let mode = e.mode_de_trace;
            if let Some(&d) = e.polyligne.points.last() {
                let n = e.polyligne.points.len();
                if mode.par_points() {
                    ui.label(format!(
                        "{n} point(s) — dernier : {u} {}, {v} {}",
                        d[0], d[1]
                    ));
                    if let Some(q) = e.point_de_trace() {
                        let l = (q[0] - d[0])
                            .unsigned_abs()
                            .max((q[1] - d[1]).unsigned_abs())
                            + 1;
                        ui.label(
                            RichText::new(format!("segment : {l} blocs"))
                                .monospace()
                                .color(p.accent),
                        );
                    }
                } else {
                    let nom = if mode.depuis_le_centre() {
                        "centre"
                    } else {
                        "coin 1"
                    };
                    ui.label(format!("{nom} : {u} {}, {v} {}", d[0], d[1]));
                    mesure_de_figure(ui, e, d);
                }
            }
            if !e.saisie.vide() {
                ui.label(
                    RichText::new(format!("tapé : {} — Entrée", e.saisie.lisible())).color(p.ok),
                );
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(actif, egui::Button::new("Fermer la face"))
                    .on_hover_text(aide_d_action("Fermer la face", Action::Finir))
                    .clicked()
                {
                    e.agir(Action::Finir);
                }
                if ui
                    .button("Retirer un point")
                    .on_hover_text(aide_d_action(
                        "Retirer le dernier point",
                        Action::RetirerPoint,
                    ))
                    .clicked()
                {
                    e.agir(Action::RetirerPoint);
                }
            });
        }
        (Some(_), Some(texte)) => {
            let n = e.volume_en_main.poussee.as_ref().map_or(0, |x| x.couches);
            ui.label(RichText::new(texte).color(if n >= 0 { p.ok } else { p.attention }));
            if e.saisie.vide() {
                ui.label(
                    RichText::new(
                        "glisser, puis cliquer — ou taper un nombre de couches puis Entrée ; \
                         le sens suit la souris",
                    )
                    .small()
                    .color(p.texte_3),
                );
            } else {
                ui.label(
                    RichText::new(format!("tapé : {} couche(s) — Entrée", e.saisie.lisible()))
                        .color(p.ok),
                );
            }
            ui.horizontal_wrapped(|ui| {
                let (poser, allume) = e.bouton_de_pose();
                if ui
                    .add_enabled(actif && allume, egui::Button::new(poser))
                    .on_hover_text(aide_d_action("Poser le volume", Action::Finir))
                    .clicked()
                {
                    e.agir(Action::Finir);
                }
                if ui
                    .button("Rouvrir la face")
                    .on_hover_text(aide_d_action(
                        "Rouvrir la face, pour en changer les points",
                        Action::RetirerPoint,
                    ))
                    .clicked()
                {
                    e.agir(Action::RetirerPoint);
                }
            });
        }
    }
    if e.volume_en_main.plan.is_some()
        && ui
            .button("Abandonner")
            .on_hover_text(aide_d_action("Abandonner", Action::Abandonner))
            .clicked()
    {
        e.agir(Action::Abandonner);
    }
    ui.add(Interrupteur::new(
        &mut e.volume_en_main.garder,
        "garder ce qui est bâti",
    ))
    .on_hover_text("Un volume tiré ne remplit que l'AIR : ce qui est déjà construit reste.");
    bloc_en_main(ui, e);
}

/// **Le type du mur ou de la dalle** — le sélecteur de type et les propriétés
/// de type de Revit, en une fiche. Les champs se modifient librement ; rien
/// ne part au moteur avant un bouton : une modification redessine TOUS les
/// éléments du type et laisse une entrée de journal, pas une par frappe.
///
/// Rien n'est décidé ici : l'état dit où en est le type (`etat_du_type`) et
/// construit chaque commande.
fn type_d_element(ui: &mut Ui, e: &mut Etat, c: Categorie) {
    let p = pal(ui);
    if let Some(err) = &e.elements.erreur {
        ui.colored_label(p.erreur, format!("{err} — rien n'y sera écrit"));
    }
    let actif = e.editable && !e.occupe && e.elements.erreur.is_none();
    let doc = std::sync::Arc::clone(&e.elements.doc);
    let (un, des) = match c {
        Categorie::Mur => ("mur", "murs"),
        Categorie::Dalle => ("dalle", "dalles"),
        Categorie::Ouverture => ("ouverture", "ouvertures"),
        Categorie::Toit => ("toit", "toits"),
    };
    let compte = |n: usize| format!("{n} {}", if n > 1 { des } else { un });

    // ── le sélecteur : les types du monde, puis les modèles
    let t = e.type_en_main(c);
    let affiche = match t.id.and_then(|id| doc.type_(id)) {
        Some(d) => format!("{} · {}", d.nom, compte(doc.elements_de(d.id).count())),
        None => format!("{} · pas encore posé", t.nom.trim()),
    };
    egui::ComboBox::from_id_salt(("type", c.nom()))
        .selected_text(affiche)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            let mut aucun = true;
            for d in doc.types_de(c) {
                aucun = false;
                let n = doc.elements_de(d.id).count();
                let choisi = e.type_en_main(c).id == Some(d.id);
                let texte = format!("{} — {}", d.nom, compte(n));
                if ui.selectable_label(choisi, texte).clicked() {
                    e.choisir_type(d.id);
                }
            }
            if aucun {
                ui.label(
                    RichText::new(format!("aucun type de {un} dans ce monde"))
                        .small()
                        .color(p.texte_3),
                );
            }
            ui.separator();
            ui.label(RichText::new("Modèles").small().color(p.texte_3));
            for (i, (nom, _)) in elements::modeles(c).into_iter().enumerate() {
                if ui.selectable_label(false, nom).clicked() {
                    e.choisir_modele(c, i);
                }
            }
        });

    // ── où il en est
    let etat = e.etat_du_type(c);
    let (texte, couleur) = match &etat {
        EtatDuType::Neuf => (
            match c {
                Categorie::Ouverture => "pas encore dans ce monde : la première posée le crée",
                _ => "pas encore dans ce monde : le premier tracé le crée",
            }
            .to_string(),
            p.texte_3,
        ),
        EtatDuType::AJour => (
            "changer ses propriétés redessine TOUS ses éléments, en un seul Ctrl+Z".into(),
            p.texte_3,
        ),
        EtatDuType::Renomme => ("nom modifié — pas encore appliqué".into(), p.attention),
        EtatDuType::Modifie { elements } => (
            format!(
                "modifié — pas encore appliqué : {} à redessiner",
                compte(*elements)
            ),
            p.attention,
        ),
        EtatDuType::Invalide(m) => (m.clone(), p.erreur),
    };
    ui.label(RichText::new(texte).small().color(couleur));

    // ── ses propriétés
    let largeur = ui.available_width();
    // Les points se relèvent AVANT que la fiche tienne son type en écriture :
    // les relever emprunte tout l'état. Aucun champ de position ne s'y
    // dessine aujourd'hui ; le jour où il y en aura un, il proposera juste.
    let points = e.points_proposes();
    // La matière qu'un toit passé en formes prendrait — lue avant que la
    // fiche tienne son type en écriture, et seulement s'il peut y passer.
    let matiere_proposee = match &e.type_toit.gabarit {
        Gabarit::Toit(g) if c == Categorie::Toit && g.formes.is_none() => {
            Some(e.matiere_pour_le_toit())
        }
        _ => None,
    };
    let t = match c {
        Categorie::Mur => &mut e.type_mur,
        Categorie::Dalle => &mut e.type_dalle,
        Categorie::Ouverture => &mut e.type_ouverture,
        Categorie::Toit => &mut e.type_toit,
    };
    let aide = aide!(e, points);
    let familles = &e.familles;
    ui.horizontal(|ui| {
        ui.label("nom");
        ui.add(egui::TextEdit::singleline(&mut t.nom).desired_width(f32::INFINITY));
    });
    if c == Categorie::Ouverture {
        if proprietes_ouverture(ui, t, aide, familles, largeur) {
            e.bloc_d_ouverture_change();
        }
        if let Some(a) = e.avertissement_ouverture() {
            ui.label(RichText::new(a).small().color(p.attention));
        }
        gestes_du_type(ui, e, c, &doc, actif, &etat, &compte);
        element_sous_le_curseur(ui, e, &doc, actif);
        return;
    }
    if c == Categorie::Toit {
        proprietes_toit(ui, t, aide, largeur, matiere_proposee.as_deref());
        e.figer_famille_du_toit();
        if let Some(f) = e.famille_du_toit() {
            famille_du_lissage(ui, e, &f);
        }
        if let Some(a) = e.avertissement_toit() {
            ui.label(RichText::new(a).small().color(p.attention));
        }
        gestes_du_type(ui, e, c, &doc, actif, &etat, &compte);
        element_sous_le_curseur(ui, e, &doc, actif);
        return;
    }
    let legende = |ui: &mut Ui, texte: &str| {
        ui.label(RichText::new(texte).small().color(p.texte_2));
    };
    let (nom_cadre, aide_cadre) = match c {
        Categorie::Mur => (
            "cadre",
            "Un poteau à chaque angle, à chaque bout et tous les « entraxe » blocs, \
             une lisse en bas et une en haut — les rondins d'un colombage.",
        ),
        _ => (
            "bordure",
            "Le contour de la dalle, sur toute son épaisseur.",
        ),
    };
    let mut avec = match &t.gabarit {
        Gabarit::Mur(g) => g.cadre.is_some(),
        Gabarit::Dalle(g) => g.bordure.is_some(),
        Gabarit::Ouverture(g) => g.remplissage.is_some(),
        Gabarit::Toit(g) => g.pignons.is_some(),
    };
    legende(ui, "remplissage");
    match &mut t.gabarit {
        Gabarit::Mur(g) => {
            let id = ui.make_persistent_id(("type-remplissage", c.nom()));
            champ_de_bloc(ui, id, &mut g.remplissage, aide, largeur);
        }
        Gabarit::Dalle(g) => {
            let id = ui.make_persistent_id(("type-remplissage", c.nom()));
            champ_de_bloc(ui, id, &mut g.remplissage, aide, largeur);
        }
        Gabarit::Ouverture(_) | Gabarit::Toit(_) => {}
    }
    if ui
        .add(Interrupteur::new(&mut avec, nom_cadre))
        .on_hover_text(aide_cadre)
        .changed()
    {
        t.basculer_cadre(avec);
    }
    let epaisseur_max = tf_ops::trace::EPAISSEUR_MAX;
    match &mut t.gabarit {
        Gabarit::Mur(g) => {
            if let Some(cadre) = &mut g.cadre {
                let id = ui.make_persistent_id(("type-cadre", c.nom()));
                champ_de_bloc(ui, id, cadre, aide, largeur);
                ui.add(
                    egui::DragValue::new(&mut g.entraxe)
                        .speed(0.1)
                        .range(0..=elements::ENTRAXE_MAX)
                        .prefix("poteaux tous les ")
                        .suffix(" blocs"),
                )
                .on_hover_text("0 : aux angles et aux bouts seulement");
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut g.hauteur)
                        .speed(0.25)
                        .range(1..=elements::HAUTEUR_MAX)
                        .prefix("hauteur ")
                        .suffix(" blocs"),
                );
                ui.add(
                    egui::DragValue::new(&mut g.epaisseur)
                        .speed(0.1)
                        .range(1..=epaisseur_max)
                        .prefix("épaisseur "),
                );
            });
        }
        Gabarit::Dalle(g) => {
            if let Some(bordure) = &mut g.bordure {
                let id = ui.make_persistent_id(("type-cadre", c.nom()));
                champ_de_bloc(ui, id, bordure, aide, largeur);
            }
            ui.add(
                egui::DragValue::new(&mut g.epaisseur)
                    .speed(0.1)
                    .range(1..=epaisseur_max)
                    .prefix("épaisseur ")
                    .suffix(" blocs"),
            );
        }
        Gabarit::Ouverture(_) | Gabarit::Toit(_) => {}
    }
    gestes_du_type(ui, e, c, &doc, actif, &etat, &compte);
    element_sous_le_curseur(ui, e, &doc, actif);
}

/// **Les propriétés d'un type de TOIT** : sa forme, ses escaliers, son
/// faîtage, ses pignons, son débord. Le SENS des pans n'en est pas : il est
/// au toit posé, dans la fiche de l'outil — deux toits du même type se
/// tournent le dos.
fn proprietes_toit(
    ui: &mut Ui,
    t: &mut TypeEnMain,
    aide: Aide,
    largeur: f32,
    matiere_proposee: Option<&str>,
) {
    use elements::FormeToit;
    let p = pal(ui);
    let Gabarit::Toit(g) = &mut t.gabarit else {
        return;
    };
    ui.horizontal(|ui| {
        for f in FormeToit::TOUTES {
            let (texte, survol) = match f {
                FormeToit::DeuxPans => (
                    "Deux pans",
                    "Deux pans qui se rejoignent au faîtage, deux pignons aux bouts",
                ),
                FormeToit::Croupe => (
                    "Croupe",
                    "Tous les bords montent : arêtiers aux angles, noues aux angles rentrants",
                ),
                FormeToit::Appentis => ("Appentis", "Un seul pan, adossé à un mur haut"),
            };
            if ui
                .selectable_label(g.forme == f, texte)
                .on_hover_text(survol)
                .clicked()
            {
                g.forme = f;
            }
        }
    });
    let legende = |ui: &mut Ui, texte: &str, survol: &str| {
        ui.label(RichText::new(texte).small().color(p.texte_2))
            .on_hover_text(survol);
    };
    let mut en_formes = g.formes.is_some();
    if ui
        .add(Interrupteur::new(&mut en_formes, "en formes"))
        .on_hover_text(
            "Le toit au huitième près, à la pente qu'on veut, habillé dans la famille d'un bloc \
             plein — escaliers à l'endroit et retournés, dalles du bas et du haut, quarts de \
             bloc, les formes Minefield comprises",
        )
        .changed()
    {
        g.formes = en_formes.then(|| elements::HabitToit {
            matiere: matiere_proposee.unwrap_or("minecraft:stone").to_string(),
            pente: 2,
            escaliers: true,
            escaliers_verticaux: true,
            dalles: true,
            dalles_verticales: true,
            quarts: true,
            famille: Default::default(),
        });
    }
    if let Some(h) = &mut g.formes {
        legende(
            ui,
            "matière",
            "Le bloc PLEIN dont le toit prend la famille : ses dalles, ses escaliers, ses \
             quarts de bloc, lus dans le pack",
        );
        let id = ui.make_persistent_id(("type-matiere", "toit"));
        champ_de_bloc(ui, id, &mut h.matiere, aide, largeur);
        ui.horizontal_wrapped(|ui| {
            ui.add(Interrupteur::new(&mut h.escaliers, "escaliers"));
            ui.add(Interrupteur::new(
                &mut h.escaliers_verticaux,
                "escaliers verticaux",
            ));
            ui.add(Interrupteur::new(&mut h.dalles, "dalles"));
            ui.add(Interrupteur::new(
                &mut h.dalles_verticales,
                "dalles verticales",
            ));
            ui.add(Interrupteur::new(&mut h.quarts, "quarts de bloc"));
        });
        let degres = (f64::from(h.pente) / 2.0).atan().to_degrees();
        ui.add(
            egui::DragValue::new(&mut h.pente)
                .speed(0.05)
                .range(1..=elements::PENTE_MAX)
                .prefix("pente ")
                .suffix(format!(" demi-bloc(s) par bloc — {degres:.0}°")),
        )
        .on_hover_text(
            "De combien le toit monte à chaque bloc, en demi-blocs : 1, un toit bas de dalles \
             alternées ; 2, les 45° des escaliers ; 4 et plus, un toit raide",
        );
    } else {
        legende(
            ui,
            "escaliers",
            "Leur sens et leur forme — droite, intérieure, extérieure — sont posés par la règle \
         du jeu : aucune mise à jour de bloc ne redessinera le toit",
        );
        let id = ui.make_persistent_id(("type-couverture", "toit"));
        champ_de_bloc(ui, id, &mut g.couverture, aide, largeur);
        legende(
            ui,
            "faîtage",
            "Ce qui coiffe une arête d'une case de large et le sommet d'une croupe : une dalle \
         prolonge la pente d'une demi-case, un bloc plein fait une poutre faîtière",
        );
        let id = ui.make_persistent_id(("type-faitage", "toit"));
        champ_de_bloc(ui, id, &mut g.faitage, aide, largeur);
    }
    let mut avec = g.pignons.is_some();
    if ui
        .add(Interrupteur::new(&mut avec, "pignons"))
        .on_hover_text(
            "Fermer sous le toit le contour de l'emprise, du niveau jusqu'aux marches : les \
             triangles des bouts, le mur haut d'un appentis",
        )
        .changed()
    {
        t.basculer_cadre(avec);
    }
    let Gabarit::Toit(g) = &mut t.gabarit else {
        return;
    };
    if let Some(b) = &mut g.pignons {
        let id = ui.make_persistent_id(("type-pignons", "toit"));
        champ_de_bloc(ui, id, b, aide, largeur);
    }
    ui.add(
        egui::DragValue::new(&mut g.debord)
            .speed(0.1)
            .range(0..=tf_ops::toit::DEBORD_MAX)
            .prefix("débord ")
            .suffix(" bloc(s)"),
    )
    .on_hover_text("De combien le toit dépasse l'emprise — une marche plus bas par bloc");
}

/// **Vers où regardent les pans du prochain toit.** « Auto » met le faîtage
/// dans la longueur de l'emprise, comme sur toute maison ; une croupe monte
/// de tous ses bords et n'a pas de sens à choisir. À deux pans, nord et sud
/// font le même toit : le choix se dit par l'axe du FAÎTAGE.
fn sens_du_toit(ui: &mut Ui, e: &mut Etat) {
    use elements::{FormeToit, Orientation};
    let p = pal(ui);
    let Gabarit::Toit(g) = &e.type_toit.gabarit else {
        return;
    };
    let forme = g.forme;
    if !forme.oriente() {
        ui.label(
            RichText::new("une croupe monte de tous ses bords : aucun sens à choisir")
                .small()
                .color(p.texte_3),
        );
        return;
    }
    let choix: &[(Option<Orientation>, &str)] = match forme {
        FormeToit::DeuxPans => &[
            (None, "Auto"),
            (Some(Orientation::Sud), "faîtage est-ouest"),
            (Some(Orientation::Est), "faîtage nord-sud"),
        ],
        _ => &[
            (None, "Auto"),
            (Some(Orientation::Nord), "bas au nord"),
            (Some(Orientation::Est), "à l'est"),
            (Some(Orientation::Sud), "au sud"),
            (Some(Orientation::Ouest), "à l'ouest"),
        ],
    };
    let nord_sud = |o: Orientation| matches!(o, Orientation::Nord | Orientation::Sud);
    ui.horizontal_wrapped(|ui| {
        ui.label("sens");
        for &(o, texte) in choix {
            let choisi = match (forme, e.pose_toit, o) {
                (FormeToit::DeuxPans, Some(a), Some(b)) => nord_sud(a) == nord_sud(b),
                (_, a, b) => a == b,
            };
            let survol = match o {
                None => "Le long côté de l'emprise porte le faîtage",
                Some(_) => "Pour ce toit et les suivants, jusqu'à « Auto »",
            };
            if ui
                .selectable_label(choisi, texte)
                .on_hover_text(survol)
                .clicked()
            {
                e.pose_toit = o;
            }
        }
    });
}

/// **Les propriétés d'un type d'OUVERTURE** : porte ou fenêtre, son bloc —
/// ou aucun, un passage —, ses dimensions. Rend vrai si ce qui décide du
/// raccord d'une vitre a changé (le bloc, le genre) : c'est à l'état de le
/// redécider, d'après le pack.
fn proprietes_ouverture(
    ui: &mut Ui,
    t: &mut TypeEnMain,
    aide: Aide,
    familles: &crate::etat::Familles,
    largeur: f32,
) -> bool {
    use elements::GenreOuverture;
    let p = pal(ui);
    let mut change = false;
    let Gabarit::Ouverture(g) = &mut t.gabarit else {
        return false;
    };
    ui.horizontal(|ui| {
        for genre in GenreOuverture::TOUS {
            let texte = match genre {
                GenreOuverture::Porte => "Porte",
                GenreOuverture::Fenetre => "Fenêtre",
            };
            if ui.selectable_label(g.genre == genre, texte).clicked() && g.genre != genre {
                g.genre = genre;
                if genre == GenreOuverture::Porte {
                    g.largeur = g.largeur.min(elements::BATTANTS_MAX);
                }
                change = true;
            }
        }
    });
    let mut avec = g.remplissage.is_some();
    if ui
        .add(Interrupteur::new(&mut avec, "bouchée par un bloc"))
        .on_hover_text("Décochée : un passage, une baie, une meurtrière — de l'air")
        .changed()
    {
        t.basculer_cadre(avec);
        change = true;
    }
    let Gabarit::Ouverture(g) = &mut t.gabarit else {
        return change;
    };
    let porte = g.genre == GenreOuverture::Porte;
    if let Some(b) = &mut g.remplissage {
        let id = ui.make_persistent_id(("type-remplissage", "ouverture"));
        let avant = b.clone();
        champ_de_bloc(ui, id, b, aide, largeur);
        change |= *b != avant;
        if !porte {
            let possible = familles.peut_se_relier(b) != Some(false);
            ui.add_enabled(
                possible || g.relier,
                Interrupteur::new(&mut g.relier, "relier aux voisins"),
            )
            .on_hover_text(
                "Une vitre posée hors du jeu ne se relie à rien tant qu'aucun voisin \
                 ne change : elle resterait un poteau. Cochée d'office quand le pack \
                 dit que le bloc se relie.",
            )
            .on_disabled_hover_text("Ce bloc ne se relie pas à ses voisins, d'après le pack");
        }
    }
    let largeur_max = if porte {
        elements::BATTANTS_MAX
    } else {
        elements::LARGEUR_MAX
    };
    ui.horizontal(|ui| {
        ui.add(
            egui::DragValue::new(&mut g.largeur)
                .speed(0.1)
                .range(1..=largeur_max)
                .prefix("largeur "),
        )
        .on_hover_text(if porte {
            "un battant, ou deux qui s'ouvrent par le milieu"
        } else {
            "le long du mur, en blocs"
        });
        ui.add(
            egui::DragValue::new(&mut g.hauteur)
                .speed(0.1)
                .range(1..=elements::HAUTEUR_MAX)
                .prefix("hauteur "),
        );
    });
    ui.add(
        egui::DragValue::new(&mut g.allege)
            .speed(0.1)
            .range(0..=elements::HAUTEUR_MAX - 1)
            .prefix("allège ")
            .suffix(" au-dessus du pied du mur"),
    );
    ui.label(
        RichText::new(
            "L'ouverture perce le mur sur toute son épaisseur ; la porte ou la vitre \
             va dans la rangée du milieu. Changer le type du MUR la redessine avec lui.",
        )
        .small()
        .color(p.texte_3),
    );
    change
}

/// Les boutons d'un type : mettre à jour, annuler, dupliquer, supprimer.
fn gestes_du_type(
    ui: &mut Ui,
    e: &mut Etat,
    c: Categorie,
    doc: &elements::Document,
    actif: bool,
    etat: &EtatDuType,
    compte: &dyn Fn(usize) -> String,
) {
    let p = pal(ui);
    let maj = e.demande_mettre_a_jour_type(c);
    let supprimer = e.demande_supprimer_type(c);
    let attend = matches!(etat, EtatDuType::Renomme | EtatDuType::Modifie { .. });
    ui.horizontal_wrapped(|ui| {
        let texte = match etat {
            EtatDuType::Modifie { elements } => format!("Mettre à jour · {}", compte(*elements)),
            EtatDuType::Renomme => "Renommer".into(),
            _ => "Mettre à jour".into(),
        };
        if ui
            .add_enabled(actif && maj.is_some(), bouton_principal(&p, &texte))
            .on_hover_text(
                "Le type prend ces propriétés, et TOUS ses éléments sont \
                 redessinés — dans toutes les dimensions. Une fenêtre percée à la \
                 main survit : seul ce qui change est réécrit. Un Ctrl+Z défait le tout.",
            )
            .clicked()
        {
            e.demande = maj;
        }
        if ui
            .add_enabled(attend, egui::Button::new("Annuler"))
            .on_hover_text("Les champs reprennent les valeurs du type")
            .clicked()
        {
            e.annuler_modifications(c);
        }
        if ui
            .add_enabled(actif, egui::Button::new("Dupliquer"))
            .on_hover_text(
                "Un type NEUF depuis ces champs — les éléments du type d'origine ne \
                 bougent pas. C'est ainsi qu'on change quelques murs sans changer \
                 tous les autres.",
            )
            .clicked()
        {
            e.dupliquer_type(c);
        }
        let employe = e
            .type_en_main(c)
            .id
            .map_or(0, |id| doc.elements_de(id).count());
        let r = ui.add_enabled(actif && supprimer.is_some(), bouton_icone(icone::TRASH));
        let r = if employe > 0 {
            r.on_disabled_hover_text(format!(
                "{} de ce type dans le monde : un type employé ne se supprime pas",
                compte(employe)
            ))
        } else {
            r.on_hover_text("Supprimer ce type du monde")
        };
        if r.clicked() {
            e.demande = supprimer;
        }
    });
}

/// **L'élément typé sous le curseur** — ce qu'il est, et deux gestes : en
/// prendre le type, le retirer.
fn element_sous_le_curseur(ui: &mut Ui, e: &mut Etat, doc: &elements::Document, actif: bool) {
    let p = pal(ui);
    ui.add_space(4.0);
    let vise = e.element_vise().map(|el| {
        let nom = doc
            .type_(el.type_id)
            .map_or_else(|| "?".to_string(), |t| t.nom.clone());
        let genre = el.implantation.categorie().nom();
        let mut texte = format!("sous le curseur : {genre} n° {} « {nom} »", el.id);
        if let Some(h) = el.implantation.hote() {
            texte.push_str(&format!(" — dans le mur n° {h}"));
        }
        let percees = doc.ouvertures_de(el.id).count();
        if percees > 0 {
            texte.push_str(&format!(" — {percees} ouverture(s)"));
        }
        texte
    });
    match vise {
        None => {
            ui.label(
                RichText::new("sous le curseur : aucun élément typé")
                    .small()
                    .color(p.texte_3),
            );
        }
        Some(texte) => {
            ui.label(texte);
            let retirer = e.demande_retirer_vise();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Choisir")
                    .on_hover_text(
                        "Sa fiche s'ouvre dans l'inspecteur : son type, sa hauteur, sa place — \
                         Ctrl + gauche fait de même dans la vue",
                    )
                    .clicked()
                {
                    e.choisir_element_vise();
                }
                if ui
                    .button("Prendre son type")
                    .on_hover_text("Son type devient le type en main — pour en tracer d'autres, ou le modifier")
                    .clicked()
                {
                    e.prendre_type_vise();
                }
                if ui
                    .add_enabled(actif, egui::Button::new("Retirer"))
                    .on_hover_text(
                        "Ses cases rendent ce que les autres éléments y montrent — un \
                         mur en coin garde son coin —, ou de l'air. Un mur emporte ses \
                         portes et fenêtres ; une ouverture retirée rend son mur plein.",
                    )
                    .clicked()
                {
                    e.demande = retirer;
                }
            });
        }
    }
}

/// **La fiche de l'élément choisi** — la palette « Propriétés » de Revit pour
/// UNE instance : son type, dans sa catégorie, et ce qui le place. Les champs
/// ne partent qu'à « Appliquer », comme ceux d'un type, et la vue montre en
/// ambre où l'élément irait. Rien n'est décidé ici : l'état dit où en sont
/// les champs (`etat_de_l_element`) et construit la commande.
fn fiche_element(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    if let Some(err) = &e.elements.erreur {
        ui.colored_label(p.erreur, format!("{err} — rien n'y sera écrit"));
    }
    let actif = e.editable && !e.occupe && e.elements.erreur.is_none();
    let doc = std::sync::Arc::clone(&e.elements.doc);
    let Some(ch) = e.element_choisi.clone() else {
        return;
    };
    let (c, vu) = (ch.categorie(), ch.vu().clone());

    // ── ce qu'il est, et sa taille
    let mut texte = e.nommer_element(&vu);
    if let Some(b) = doc.emprise(&vu) {
        let (x, y, z) = b.size();
        texte.push_str(&format!(" · {x} × {y} × {z}"));
    }
    if let Some(h) = vu.implantation.hote() {
        texte.push_str(&format!(" — dans le mur n° {h}"));
    }
    let percees = doc.ouvertures_de(vu.id).count();
    if percees > 0 {
        texte.push_str(&format!(" — {percees} ouverture(s), qui le suivent"));
    }
    ui.label(RichText::new(texte).small().color(p.texte_2));

    // ── son type, dans SA catégorie : un mur ne devient pas une dalle
    let compte = |id: u64| {
        let n = doc.elements_de(id).count();
        let s = if n > 1 { "s" } else { "" };
        format!("{n} {}{s}", c.nom())
    };
    let affiche = match doc.type_(ch.type_id) {
        Some(t) if t.id == vu.type_id => format!("{} · le sien", t.nom),
        Some(t) => format!(
            "{} · au lieu de « {} »",
            t.nom,
            nom_du_type(&doc, vu.type_id)
        ),
        None => format!("type n° {} — plus dans ce monde", ch.type_id),
    };
    let mut type_id = ch.type_id;
    ui.horizontal(|ui| {
        ui.label("type");
        egui::ComboBox::from_id_salt("type de l'élément choisi")
            .selected_text(affiche)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for t in doc.types_de(c) {
                    let texte = format!("{} — {}", t.nom, compte(t.id));
                    ui.selectable_value(&mut type_id, t.id, texte);
                }
            });
    });

    // ── ce qui le place : lu AVANT d'emprunter les champs
    let gabarit = doc.type_(type_id).map(|t| t.gabarit.clone());
    let debuts = e.debuts_de_l_ouverture_choisie();
    let niveau = e.niveau_pour_l_element();
    let Some(ch) = e.element_choisi.as_mut() else {
        return;
    };
    ch.type_id = type_id;
    let mut sur_le_niveau = false;
    if let Some(y) = ch.hauteur() {
        let (etiquette, aide) = match c {
            Categorie::Dalle => (
                "dessus",
                "La case du DESSUS de la dalle : son épaisseur descend de là",
            ),
            Categorie::Toit => (
                "base",
                "La case des premières marches, sur le haut des murs : le débord descend \
                 en dessous",
            ),
            _ => (
                "base",
                "La première case du mur, celle qui repose sur le niveau",
            ),
        };
        let mut y = y;
        ui.horizontal(|ui| {
            ui.label(etiquette);
            let r = ui
                .add(
                    egui::DragValue::new(&mut y)
                        .range(vu.monde.min_y..=vu.monde.max_y)
                        .clamp_existing_to_range(false),
                )
                .on_hover_text(aide);
            if r.changed() {
                ch.regler_hauteur(y);
            }
            if let Some((h, nom)) = &niveau {
                let r = ui
                    .add_enabled(*h != y, egui::Button::new("Sur le niveau").small())
                    .on_hover_text(format!(
                        "Le poser sur {nom}, comme s'il venait d'y être tracé"
                    ));
                sur_le_niveau |= r.clicked();
            }
        });
    }
    let mut decalage = None;
    if let Some(mut d) = ch.decalage() {
        let mut change = false;
        ui.horizontal(|ui| {
            ui.label("déplacer");
            ui.label(RichText::new("x").color(p.texte_3));
            change |= ui
                .add(egui::DragValue::new(&mut d[0]).speed(0.25))
                .on_hover_text("Vers l'est (+) ou l'ouest (−), en blocs, depuis sa place")
                .changed();
            ui.label(RichText::new("z").color(p.texte_3));
            change |= ui
                .add(egui::DragValue::new(&mut d[1]).speed(0.25))
                .on_hover_text("Vers le sud (+) ou le nord (−), en blocs, depuis sa place")
                .changed();
        });
        if change {
            decalage = Some(d);
        }
    }
    if sur_le_niveau {
        e.poser_l_element_sur_le_niveau();
    }
    if let Some(d) = decalage {
        e.decaler_element(d);
    }
    let Some(ch) = e.element_choisi.as_mut() else {
        return;
    };
    match (&mut ch.implantation, &gabarit) {
        (Implantation::Toit { orientation, .. }, Some(Gabarit::Toit(g))) if g.forme.oriente() => {
            use tf_ops::toit::{FormeToit, Orientation};
            let choix: &[(Orientation, &str)] = match g.forme {
                FormeToit::DeuxPans => &[
                    (Orientation::Sud, "faîtage est-ouest"),
                    (Orientation::Est, "faîtage nord-sud"),
                ],
                _ => &[
                    (Orientation::Nord, "bas au nord"),
                    (Orientation::Est, "à l'est"),
                    (Orientation::Sud, "au sud"),
                    (Orientation::Ouest, "à l'ouest"),
                ],
            };
            let nord_sud = |o: Orientation| matches!(o, Orientation::Nord | Orientation::Sud);
            ui.horizontal_wrapped(|ui| {
                ui.label("sens");
                for &(o, texte) in choix {
                    let choisi = match g.forme {
                        FormeToit::DeuxPans => nord_sud(*orientation) == nord_sud(o),
                        _ => *orientation == o,
                    };
                    if ui.selectable_label(choisi, texte).clicked() && !choisi {
                        *orientation = o;
                    }
                }
            });
        }
        (
            Implantation::Ouverture {
                segment,
                debut,
                retourne,
                miroir,
                ..
            },
            g,
        ) => {
            ui.horizontal(|ui| {
                ui.label(format!("pan n° {}, case", *segment + 1));
                match debuts {
                    Some((lo, hi)) => {
                        ui.add(
                            egui::DragValue::new(debut)
                                .range(lo..=hi)
                                .clamp_existing_to_range(false),
                        )
                        .on_hover_text(format!(
                            "Sa première case le long du pan, comptée depuis son premier \
                             point — de {lo} à {hi} : un jambage reste à chaque bout"
                        ));
                    }
                    None => {
                        ui.label(RichText::new(format!("{debut}")).color(p.texte_2));
                        ui.label(
                            RichText::new("— ce type ne tient nulle part sur ce pan")
                                .small()
                                .color(p.attention),
                        );
                    }
                }
            });
            // Une fenêtre se dessine pareil des deux côtés : seule une
            // PORTE a un sens et une charnière.
            let porte = matches!(g, Some(Gabarit::Ouverture(o))
                if o.genre == elements::GenreOuverture::Porte && o.remplissage.is_some());
            if porte {
                ui.horizontal_wrapped(|ui| {
                    ui.add(Interrupteur::new(retourne, "tournée de l'autre côté"));
                    ui.add(Interrupteur::new(miroir, "charnière de l'autre côté"));
                });
            }
        }
        _ => {}
    }

    // ── où il en est, et les gestes
    let etat = e.etat_de_l_element();
    let (texte, couleur) = match &etat {
        Some(EtatDeLElement::Modifie) => {
            let mut t = "modifié — pas encore appliqué".to_string();
            if percees > 0 {
                t.push_str(&format!(" : ses {percees} ouverture(s) suivront"));
            }
            (t, p.attention)
        }
        Some(EtatDeLElement::Refus(m)) => (m.clone(), p.erreur),
        _ => (
            "Ctrl + gauche sur un autre élément pour le choisir · Échap pour le lâcher".into(),
            p.texte_3,
        ),
    };
    ui.label(RichText::new(texte).small().color(couleur));
    let appliquer = e.demande_modifier_element();
    let retirer = e.demande_retirer_element();
    let attend = !matches!(etat, Some(EtatDeLElement::AJour) | None);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                actif && appliquer.is_some(),
                bouton_principal(&p, "Appliquer"),
            )
            .on_hover_text(
                "L'élément prend ces champs — ses portes et fenêtres le suivent. Seul ce \
                 qui change est réécrit, et un Ctrl+Z défait le tout.",
            )
            .clicked()
        {
            e.demande = appliquer;
        }
        if ui
            .add_enabled(attend, egui::Button::new("Rétablir"))
            .on_hover_text("Les champs reprennent les valeurs du monde")
            .clicked()
        {
            e.retablir_element();
        }
        if ui
            .button("Montrer")
            .on_hover_text("Le cadrer entier dans la vue, rien devant")
            .clicked()
        {
            e.aller_a(Destination::Element(vu.id));
        }
        if ui
            .button("Prendre son type")
            .on_hover_text("Son type devient le type en main — pour en tracer d'autres")
            .clicked()
        {
            e.prendre_type_de_l_element();
        }
        if ui
            .add_enabled(actif && retirer.is_some(), bouton_icone(icone::TRASH))
            .on_hover_text(
                "Le retirer : ses cases rendent ce que les autres éléments y montrent, ou \
                 de l'air. Un mur emporte ses portes et fenêtres.",
            )
            .clicked()
        {
            e.demande = retirer;
        }
        if ui
            .add(bouton_icone(icone::X))
            .on_hover_text("Le lâcher (Échap)")
            .clicked()
        {
            e.oublier_element_choisi();
        }
    });
}

/// Le nom d'un type du document, « ? » s'il n'y est plus.
fn nom_du_type(doc: &elements::Document, id: u64) -> String {
    doc.type_(id).map_or_else(|| "?".into(), |t| t.nom.clone())
}

/// **La fiche de l'outil Composant** : les définitions du monde, la création
/// depuis la sélection, l'orientation de la pose, et l'instance visée.
///
/// Rien n'est décidé ici : chaque bouton envoie ce que l'état construit
/// (`Etat::demande_*`), et les identifiants viennent du document que le fil
/// a publié.
fn composants(ui: &mut Ui, e: &mut Etat) {
    use crate::etat::{nom_orientation, ORIENTATIONS};
    let p = pal(ui);
    if let Some(err) = &e.composants.erreur {
        ui.colored_label(p.erreur, format!("{err} — rien n'y sera écrit"));
    }
    let actif = e.editable && !e.occupe && e.composants.erreur.is_none();

    // ── créer, renommer
    ui.horizontal(|ui| {
        ui.label("nom");
        ui.add(
            egui::TextEdit::singleline(&mut e.nom_composant)
                .desired_width(150.0)
                .hint_text("fenêtre, porte…"),
        );
    });
    let creer = e.demande_creer_composant();
    let renommer = e.demande_renommer();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                actif && creer.is_some(),
                egui::Button::new("Créer depuis la sélection"),
            )
            .on_hover_text(
                "La sélection devient un composant, et sa première instance sur \
                 place. L'air n'en fait pas partie : une instance y est \
                 transparente, et le terrain autour reste.",
            )
            .clicked()
        {
            e.demande = creer;
        }
        if ui
            .add_enabled(
                actif && renommer.is_some(),
                egui::Button::new("Renommer le choisi"),
            )
            .clicked()
        {
            e.demande = renommer;
        }
    });
    if e.selection.boite().is_none() {
        ui.label(
            RichText::new("créer demande une sélection — en Édition, gauche et droit")
                .small()
                .color(p.texte_3),
        );
    }

    // ── les définitions du monde
    ui.add_space(4.0);
    let projet = std::sync::Arc::clone(&e.composants.projet);
    if projet.definitions.is_empty() {
        ui.label(RichText::new("aucun composant dans ce monde").color(p.texte_3));
    }
    for d in &projet.definitions {
        let n = projet.instances_de(d.id).count();
        let [x, y, z] = d.contenu.taille;
        let texte = format!("{} — {x} × {y} × {z} · {n} instance(s)", d.nom);
        if ui
            .selectable_label(e.composant_choisi == Some(d.id), texte)
            .clicked()
        {
            e.composant_choisi = Some(d.id);
        }
    }

    // ── la pose
    ui.add_space(4.0);
    ui.label(
        RichText::new("la pose met le coin de plus petites coordonnées sur la case visée")
            .small()
            .color(p.texte_3),
    );
    ui.horizontal_wrapped(|ui| {
        for t in ORIENTATIONS {
            ui.selectable_value(&mut e.orientation, t, nom_orientation(t));
        }
    });

    // ── l'instance sous le curseur
    ui.add_space(6.0);
    match e.instance_visee().cloned() {
        None => {
            ui.label(RichText::new("sous le curseur : aucune instance").color(p.texte_3));
        }
        Some(i) => {
            let nom = projet
                .definition(i.definition)
                .map_or("?", |d| d.nom.as_str());
            ui.label(format!(
                "sous le curseur : instance n° {} de « {nom} » ({})",
                i.id,
                nom_orientation(i.transfo)
            ));
            let maj = e.demande_mettre_a_jour();
            let detacher = e.demande_detacher();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(actif, egui::Button::new(format!("Mettre à jour « {nom} »")))
                    .on_hover_text(
                        "La définition prend TOUT ce que la boîte de cette instance \
                         contient — un mur autour y entre, et le compte rendu le \
                         dit. Toutes les autres instances suivent ; un Ctrl+Z défait \
                         le tout.",
                    )
                    .clicked()
                {
                    e.demande = maj;
                }
                if ui
                    .add_enabled(actif, egui::Button::new("Détacher"))
                    .on_hover_text("Elle garde ses blocs et ne suit plus sa définition.")
                    .clicked()
                {
                    e.demande = detacher;
                }
            });
        }
    }
    ui.label(
        RichText::new(
            "une retouche faite dans une instance survit, sauf là où la définition change",
        )
        .small()
        .color(p.texte_3),
    );
}

/// **Les échanges** : exporter la sélection dans un fichier que WorldEdit,
/// Litematica ou un bloc de structure liront ; importer un fichier dans le
/// presse-papiers ; copier la sélection.
///
/// Rien n'est décidé ici : les boutons envoient ce que l'état construit, et
/// le dossier proposé vient de `dossier_par_defaut`.
/// Le champ du nom d'un plan à ranger : Ctrl+P lui donne la main.
const ID_NOM_DU_PLAN: &str = "nom-du-plan";

/// **La bibliothèque de plans** — le *Blueprint Browser* d'Axiom : chercher,
/// choisir (le plan part au presse-papiers et l'outil Coller vient en main),
/// et ranger le presse-papiers (Ctrl+P). Un dossier, rien d'autre : ce qu'on
/// y dépose à la main s'y montre aussi.
fn plans(ui: &mut Ui, e: &mut Etat) {
    use crate::bibliotheque::{chemin_pour, chercher};
    let p = pal(ui);
    let actif = e.editable && !e.occupe;
    let Some(racine) = e.plans.racine.clone() else {
        ui.label(
            RichText::new("aucun dossier pour la bibliothèque : ni LOCALAPPDATA, ni HOME")
                .small()
                .color(p.texte_3),
        );
        return;
    };

    // ── ranger
    if e.plans.a_ranger.is_some() {
        etiquette(ui, &p, "Ranger le presse-papiers");
        let mut nom = e.plans.a_ranger.clone().unwrap_or_default();
        let r = ui.add(
            egui::TextEdit::singleline(&mut nom)
                .id(egui::Id::new(ID_NOM_DU_PLAN))
                .desired_width(ui.available_width())
                .hint_text("tours/donjon"),
        );
        let entree = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let ou = chemin_pour(&racine, &nom);
        e.plans.a_ranger = Some(nom);
        match &ou {
            Ok(c) => {
                let rel = c.strip_prefix(&racine).unwrap_or(c);
                ui.label(
                    RichText::new(format!(
                        "→ {} · {}",
                        rel.display(),
                        resume_taille(e.presse.taille)
                    ))
                    .small()
                    .color(p.texte_3),
                );
            }
            Err(m) => {
                ui.label(RichText::new(m).small().color(p.attention));
            }
        }
        let maintenant = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        ui.horizontal(|ui| {
            let peut = actif && ou.is_ok();
            if ui
                .add_enabled(peut, egui::Button::new("Ranger").shortcut_text("Entrée"))
                .on_hover_text(
                    "Un .schem, que WorldEdit relit. Un plan du même nom n'est jamais \
                     écrasé : le nouveau prend « (2) ».",
                )
                .clicked()
                || (entree && peut)
            {
                e.demande = e.demande_ranger(maintenant);
            }
            if ui
                .add(egui::Button::new("Annuler").shortcut_text("Échap"))
                .clicked()
            {
                e.plans.a_ranger = None;
            }
        });
        ui.add_space(4.0);
    } else {
        let plein = e.presse.taille.is_some();
        let b = egui::Button::new(format!(
            "{}  Ranger le presse-papiers",
            icone::BOOKMARK_SIMPLE
        ))
        .shortcut_text("Ctrl+P");
        if ui
            .add_enabled(actif && plein, b)
            .on_hover_text("Le presse-papiers tel qu'il est — tourné, retourné — devient un plan.")
            .clicked()
        {
            e.agir(Action::RangerPlan);
        }
        if !plein {
            ui.label(
                RichText::new(
                    "presse-papiers vide : Ctrl+C sur une sélection, ou un fichier importé",
                )
                .small()
                .color(p.texte_3),
            );
        }
    }

    // ── chercher
    ui.horizontal(|ui| {
        ui.label(RichText::new(icone::MAGNIFYING_GLASS).color(p.texte_3));
        let large = if e.dialogues_natifs { 120.0 } else { 160.0 };
        ui.add(
            egui::TextEdit::singleline(&mut e.plans.recherche)
                .desired_width(large)
                .hint_text("chercher un plan"),
        );
        if ui
            .small_button("relire")
            .on_hover_text("Relit le dossier de la bibliothèque.")
            .clicked()
        {
            e.relire_plans();
        }
        if e.dialogues_natifs
            && ui
                .small_button(icone::FOLDER_OPEN)
                .on_hover_text(
                    "Ouvrir la bibliothèque dans l'explorateur — un .schem, un \
                     .litematic ou un .nbt qu'on y dépose s'y montre.",
                )
                .clicked()
        {
            e.ouvrir_dossier = Some(racine.clone());
        }
    });

    // ── les plans
    let mut choisi = None;
    let tous = &e.plans.rayonnage.plans;
    let trouves = chercher(tous, &e.plans.recherche);
    // Une hauteur PLANCHER : au bas de l'inspecteur, la liste ne recevrait
    // que ce qui reste de l'écran — mesuré à la capture, deux plans sur
    // neuf. Avec elle, c'est l'inspecteur qui défile.
    egui::ScrollArea::vertical()
        .id_salt("plans-de-la-bibliotheque")
        .min_scrolled_height(180.0)
        .max_height(220.0)
        .show(ui, |ui| {
            if tous.is_empty() {
                ui.label(
                    RichText::new(
                        "aucun plan : Ctrl+P range le presse-papiers ici, et un .schem, \
                         .litematic ou .nbt déposé dans le dossier s'y montre",
                    )
                    .small()
                    .color(p.texte_3),
                );
            } else if trouves.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "aucun plan ne répond à « {} »",
                        e.plans.recherche.trim()
                    ))
                    .small()
                    .color(p.texte_3),
                );
            }
            for plan in &trouves {
                let ligne = ligne_de_plan(ui, &p, plan);
                if ui
                    .add_enabled(actif, egui::Button::new(ligne).frame(false))
                    .on_hover_text(format!(
                        "{}\nUn clic : au presse-papiers, l'outil Coller en main.",
                        plan.chemin.display()
                    ))
                    .clicked()
                {
                    choisi = Some((*plan).clone());
                }
            }
        });
    if e.plans.rayonnage.tronque {
        ui.label(
            RichText::new(format!(
                "liste tronquée : plus de {} plans, ou plus de {} dossiers de profondeur",
                crate::bibliotheque::PLANS_MAX,
                crate::bibliotheque::PROFONDEUR_MAX
            ))
            .small()
            .color(p.attention),
        );
    }
    let compte = match (tous.len(), trouves.len()) {
        (0, _) => String::new(),
        (n, k) if k == n => format!("{n} plan{} · ", if n > 1 { "s" } else { "" }),
        (n, k) => format!("{k} sur {n} · "),
    };
    ui.label(
        RichText::new(format!("{compte}{}", racine.display()))
            .small()
            .color(p.texte_3),
    );
    if let Some(plan) = choisi {
        e.demande = Some(e.demande_plan(&plan));
    }
}

/// Une ligne de la liste : le NOM d'abord, le dossier et le poids en retrait
/// — c'est le nom qu'on lit en cherchant.
fn ligne_de_plan(
    ui: &Ui,
    p: &habit::Palette,
    plan: &crate::bibliotheque::Plan,
) -> egui::text::LayoutJob {
    let corps = egui::TextStyle::Body.resolve(ui.style());
    let petit = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.append(plan.nom(), 0.0, egui::TextFormat::simple(corps, p.texte));
    let mut suite = String::new();
    if !plan.dossier().is_empty() {
        suite.push_str(&format!("  {}", plan.dossier()));
    }
    suite.push_str(&format!("  {} Ko", plan.octets.div_ceil(1024)));
    job.append(&suite, 0.0, egui::TextFormat::simple(petit, p.texte_3));
    job
}

/// « 12 × 8 × 15 blocs », ou rien quand le presse-papiers est vide.
fn resume_taille(t: Option<[u32; 3]>) -> String {
    match t {
        Some([x, y, z]) => format!("{x} × {y} × {z} blocs"),
        None => "presse-papiers vide".into(),
    }
}

fn echanges(ui: &mut Ui, e: &mut Etat) {
    use tf_formats::Format;
    let p = pal(ui);
    let actif = e.editable && !e.occupe;

    // ── exporter
    ui.horizontal_wrapped(|ui| {
        for f in Format::TOUS {
            if ui
                .selectable_label(e.echanges.format == f, f.nom())
                .on_hover_text(f.pour())
                .clicked()
            {
                e.choisir_format(f);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("nom");
        ui.add(
            egui::TextEdit::singleline(&mut e.echanges.nom)
                .desired_width(170.0)
                .hint_text("porte nord"),
        );
    });
    ui.horizontal(|ui| {
        ui.label("dans");
        ui.add(
            egui::TextEdit::singleline(&mut e.echanges.dossier)
                .desired_width(if e.dialogues_natifs { 190.0 } else { 230.0 })
                .hint_text("un dossier"),
        );
        if e.dialogues_natifs
            && ui
                .small_button("…")
                .on_hover_text("Choisir le dossier d'export dans l'explorateur")
                .clicked()
        {
            e.parcourir_export();
        }
    });
    match e.chemin_d_export() {
        Some(c) => {
            ui.label(
                RichText::new(c.display().to_string())
                    .small()
                    .color(p.texte_3),
            );
        }
        None => {
            ui.label(
                RichText::new("aucun dossier : ouvrir un monde d'une installation, ou en taper un")
                    .small()
                    .color(p.texte_3),
            );
        }
    }
    let maintenant = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let exporter = e.demande_exporter(maintenant);
    let copier = e.demande_copier();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                actif && exporter.is_some(),
                egui::Button::new("Exporter la sélection"),
            )
            .on_hover_text(
                "Ce que la copie de travail porte, retouches comprises. Un fichier \
                 du même nom n'est jamais écrasé : le nouveau prend « (2) ».",
            )
            .clicked()
        {
            e.demande = exporter;
        }
        if ui
            .add_enabled(actif && copier.is_some(), egui::Button::new("Copier"))
            .on_hover_text("La sélection devient le presse-papiers, que l'outil Coller pose.")
            .clicked()
        {
            e.demande = copier;
        }
    });
    if e.selection.boite().is_none() {
        ui.label(
            RichText::new("exporter et copier demandent une sélection")
                .small()
                .color(p.texte_3),
        );
    }

    // ── importer
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("importer").color(p.texte_3));
        if ui
            .small_button("relire")
            .on_hover_text("Relit les dossiers de Litematica, de WorldEdit et du monde.")
            .clicked()
        {
            e.chercher_fichiers();
        }
    });
    let mut choisi = None;
    egui::ScrollArea::vertical()
        .id_salt("fichiers-d-echange")
        .max_height(120.0)
        .show(ui, |ui| {
            if e.echanges.trouves.is_empty() {
                ui.label(
                    RichText::new("aucun fichier dans les dossiers habituels")
                        .small()
                        .color(p.texte_3),
                );
            }
            for t in &e.echanges.trouves {
                if ui
                    .add_enabled(
                        actif,
                        egui::Button::new(format!("{} — {} Ko", t.nom, t.octets.div_ceil(1024)))
                            .frame(false),
                    )
                    .on_hover_text(t.chemin.display().to_string())
                    .clicked()
                {
                    choisi = Some(t.chemin.clone());
                }
            }
        });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut e.echanges.a_importer)
                .desired_width(if e.dialogues_natifs { 160.0 } else { 200.0 })
                .hint_text("chemin d'un .litematic, .schem, .nbt"),
        );
        let tape = e.echanges.a_importer.trim().to_string();
        if ui
            .add_enabled(actif && !tape.is_empty(), egui::Button::new("Importer"))
            .clicked()
        {
            choisi = Some(tape.into());
        }
        if e.dialogues_natifs
            && ui
                .add_enabled(actif, egui::Button::new("…").small())
                .on_hover_text("Choisir le fichier à importer dans l'explorateur")
                .clicked()
        {
            e.parcourir_import();
        }
    });
    ui.label(
        RichText::new("ou glisser le fichier sur la fenêtre")
            .small()
            .color(p.texte_3),
    );
    if let Some(c) = choisi {
        e.demande = Some(e.demande_importer(&c));
    }
}

/// Combien de plans de la bibliothèque la fiche du tampon propose à la fois :
/// la recherche fait le reste.
const PROPOSES_AU_TAMPON: usize = 8;

/// **La fiche du TAMPON** : d'où vient ce qu'il pose — le presse-papiers ou
/// des plans pesés —, ce qu'il tire au hasard, et le PROCHAIN tirage, que
/// l'aperçu montre dans la vue. La fiche ne décide rien : ajouter, retirer
/// et tirer passent par l'état.
fn fiche_tampon(ui: &mut Ui, e: &mut Etat) {
    use crate::tampon::{Source, POIDS_MAX};
    let p = pal(ui);
    ui.horizontal_wrapped(|ui| {
        let r = &mut e.reglage_tampon;
        ui.selectable_value(&mut r.source, Source::Presse, "Presse-papiers");
        ui.selectable_value(&mut r.source, Source::Plans, "Plans de la bibliothèque")
            .on_hover_text("Un plan tiré à chaque clic, selon son poids.");
    });
    match e.reglage_tampon.source {
        Source::Presse => match e.presse.taille {
            Some([x, y, z]) => {
                ui.label(format!("« {} » — {x} × {y} × {z}", e.presse.source));
            }
            None => {
                ui.label(
                    RichText::new(
                        "vide — copier la sélection (Ctrl+C), importer un fichier, ou \
                         prendre des plans de la bibliothèque",
                    )
                    .small()
                    .color(p.texte_3),
                );
            }
        },
        Source::Plans => {
            let mut retirer = None;
            for (i, plan) in e.reglage_tampon.plans.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if ui
                        .small_button(icone::X)
                        .on_hover_text("Retirer du tampon")
                        .clicked()
                    {
                        retirer = Some(i);
                    }
                    ui.add(
                        egui::DragValue::new(&mut plan.poids)
                            .range(1..=POIDS_MAX)
                            .prefix("× "),
                    )
                    .on_hover_text("Son poids : combien de fois il compte dans le tirage.");
                    ui.label(&plan.nom);
                    match e.plans_lus.get(&plan.chemin) {
                        Some(Ok([x, y, z])) => {
                            ui.label(
                                RichText::new(format!("{x} × {y} × {z}"))
                                    .small()
                                    .color(p.texte_3),
                            );
                        }
                        Some(Err(m)) => {
                            ui.label(RichText::new(icone::WARNING).color(p.erreur))
                                .on_hover_text(m);
                        }
                        None => {
                            ui.label(RichText::new("…").color(p.texte_3))
                                .on_hover_text("en cours de lecture");
                        }
                    }
                });
            }
            if let Some(i) = retirer {
                e.retirer_du_tampon(i);
            }
            plans_a_prendre(ui, e, &p);
        }
    }
    ui.add_space(4.0);
    {
        let r = &mut e.reglage_tampon;
        ui.add(Interrupteur::new(&mut r.tourner, "tourner au hasard"))
            .on_hover_text("Chaque pose d'un quart de tour tiré au sort.");
        ui.add(Interrupteur::new(&mut r.retourner, "retourner au hasard"))
            .on_hover_text("Chaque pose telle quelle ou dans l'un des deux miroirs.");
    }
    if !e.reglage_tampon.tourner && !e.reglage_tampon.retourner {
        use crate::etat::{nom_orientation, ORIENTATIONS};
        ui.horizontal_wrapped(|ui| {
            for t in ORIENTATIONS {
                ui.selectable_value(&mut e.orientation, t, nom_orientation(t));
            }
        });
    }
    ui.add(Interrupteur::new(
        &mut e.reglage_tampon.avec_air,
        "poser aussi l'air",
    ))
    .on_hover_text(
        "Non par défaut : on sème des arbres sur un terrain, sans creuser une boîte \
             autour de chacun.",
    );
    ui.add_space(4.0);
    etiquette(ui, &p, "Prochain");
    match e.pose_du_tampon() {
        Ok(pose) => {
            ui.label(RichText::new(pose.decrire()).color(p.ok));
        }
        Err(m) => {
            ui.label(RichText::new(m).small().color(p.texte_3));
        }
    }
    ui.horizontal(|ui| {
        if ui
            .button(format!("{}  Précédent", icone::CARET_LEFT))
            .on_hover_text("Le tirage d'avant (Ctrl + clic droit)")
            .clicked()
        {
            e.autre_tirage(true);
        }
        if ui
            .button(format!("Suivant  {}", icone::CARET_RIGHT))
            .on_hover_text("Un autre tirage (clic droit)")
            .clicked()
        {
            e.autre_tirage(false);
        }
    });
    ui.label(
        RichText::new(
            "le plan se pose CONTRE la face visée, centré sur elle — sur un sol, son \
             pied sur la case ; le contour ambre montre où, le repère sur son dessus \
             comment il est tourné. Chaque pose est UNE action : un Ctrl+Z la défait.",
        )
        .small()
        .color(p.texte_3),
    );
}

/// Les plans de la bibliothèque qu'on peut prendre dans le tampon : ceux que
/// la recherche trouve et qui n'y sont pas déjà.
fn plans_a_prendre(ui: &mut Ui, e: &mut Etat, p: &Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(icone::MAGNIFYING_GLASS).color(p.texte_3));
        ui.add(
            egui::TextEdit::singleline(&mut e.recherche_du_tampon)
                .desired_width(f32::INFINITY)
                .hint_text("chercher un plan à prendre"),
        );
    });
    let mut prendre = None;
    {
        let dedans = &e.reglage_tampon.plans;
        let trouves: Vec<&crate::bibliotheque::Plan> =
            crate::bibliotheque::chercher(&e.plans.rayonnage.plans, &e.recherche_du_tampon)
                .into_iter()
                .filter(|pl| !dedans.iter().any(|d| d.chemin == pl.chemin))
                .take(PROPOSES_AU_TAMPON)
                .collect();
        if trouves.is_empty() {
            ui.label(
                RichText::new(if e.plans.rayonnage.plans.is_empty() {
                    "la bibliothèque est vide — Ctrl+P y range le presse-papiers"
                } else {
                    "aucun autre plan ne correspond"
                })
                .small()
                .color(p.texte_3),
            );
        }
        for pl in trouves {
            ui.horizontal(|ui| {
                if ui
                    .small_button(icone::PLUS)
                    .on_hover_text("Prendre dans le tampon")
                    .clicked()
                {
                    prendre = Some(pl.clone());
                }
                ui.label(RichText::new(&pl.relatif).small());
            });
        }
    }
    if let Some(pl) = prendre {
        e.ajouter_au_tampon(&pl);
    }
}

/// **La fiche de l'outil Coller** : ce que porte le presse-papiers, ce que sa
/// lecture n'a pas su porter, et comment il se pose.
fn coller(ui: &mut Ui, e: &mut Etat) {
    use crate::etat::{nom_orientation, ORIENTATIONS};
    let p = pal(ui);
    etiquette(ui, &p, "Presse-papiers");
    match e.presse.taille {
        None => {
            ui.label(
                RichText::new("vide — importer un fichier ou copier la sélection (carte ÉCHANGES)")
                    .color(p.texte_3),
            );
            return;
        }
        Some([x, y, z]) => {
            ui.label(format!("« {} » — {x} × {y} × {z}", e.presse.source));
        }
    }
    if let Some((f, m)) = e.presse_plus_recente() {
        ui.colored_label(
            p.erreur,
            format!(
                "fichier d'un Minecraft plus récent que ce monde (DataVersion {f} > {m}) : \
                 des blocs peuvent ne pas y exister — le jeu les remplacerait par de l'air"
            ),
        );
    }
    for r in &e.presse.remarques {
        ui.label(RichText::new(r).small().color(p.attention));
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "la pose met le coin de plus petites coordonnées sur la case visée — le \
             contour ambre montre où",
        )
        .small()
        .color(p.texte_3),
    );
    ui.horizontal_wrapped(|ui| {
        for t in ORIENTATIONS {
            ui.selectable_value(&mut e.orientation, t, nom_orientation(t));
        }
    });
    ui.add(Interrupteur::new(
        &mut e.echanges.avec_air,
        "coller aussi l'air",
    ))
    .on_hover_text(
        "Non par défaut, comme WorldEdit : on colle un bâtiment sur un terrain. \
             Oui pour reposer un extrait à l'identique, trous compris.",
    );
}

/// L'identifiant du champ « bloc en main » des fiches : un seul par image,
/// et la capture sait ainsi lui donner le focus.
pub const ID_BLOC_EN_MAIN: &str = "bloc-en-main";
/// Celui de la fenêtre « Bloc actif » — un autre : les deux se montrent
/// ensemble.
pub const ID_BLOC_ACTIF: &str = "bloc-actif";

/// **Le bloc EN MAIN** — celui que posent « Poser » et le pousser-tirer — et
/// la pipette qui le prend dans la scène.
///
/// **Le bouton ARME la pipette, il ne la déclenche pas.** Pour l'atteindre, la
/// souris quitte la scène : ce qu'elle désignait en dernier est le bloc du
/// bord, pas celui qu'on voulait. C'est le geste de toute pipette de logiciel
/// de dessin : on la prend, PUIS on clique ce qu'on veut.
fn bloc_en_main(ui: &mut Ui, e: &mut Etat) {
    ui.horizontal(|ui| {
        ui.label("bloc en main");
        let bouton = egui::SelectableLabel::new(e.pipette_armee, "pipette");
        if ui
            .add(bouton)
            .on_hover_text(
                "Puis cliquer un bloc dans la scène : il devient le bloc en \
                 main, sous l'état exact que le jeu a écrit. Aussi : Alt + clic \
                 gauche, directement.",
            )
            .clicked()
        {
            e.armer_pipette(!e.pipette_armee);
        }
    });
    let aide = aide!(e);
    champ_de_bloc(
        ui,
        egui::Id::new(ID_BLOC_EN_MAIN),
        &mut e.bloc_tirage,
        aide,
        260.0,
    );
}

/// La palette d'opérations et le formulaire de celle qui est choisie.
///
/// Rien de ce qui suit ne nomme une opération. Tout vient du catalogue.
fn operations(ui: &mut Ui, e: &mut Etat) {
    let pa = pal(ui);

    // La palette. On tape ce qu'on connaît — « //walls » aussi bien que
    // « mur » — et on VOIT les candidats : `//set` en nomme deux, et en
    // choisir un à la place de l'utilisateur serait décider pour lui.
    ui.horizontal(|ui| {
        ui.label("chercher");
        ui.add(
            egui::TextEdit::singleline(&mut e.atelier.recherche)
                .desired_width(150.0)
                .hint_text("//walls, mur…"),
        );
    });
    let trouves: Vec<&'static catalogue::Descripteur> =
        catalogue::chercher(&e.atelier.recherche).collect();
    if trouves.is_empty() {
        ui.colored_label(pa.attention, "aucune opération ne répond");
    }
    let courant = e.atelier.op();
    let mut choix: Option<&'static str> = None;
    ui.horizontal_wrapped(|ui| {
        for d in &trouves {
            if ui
                .selectable_label(d.id == courant, d.label)
                .on_hover_text(format!("{}\n{}", d.we.join("  "), d.resume))
                .clicked()
            {
                choix = Some(d.id);
            }
        }
    });
    if let Some(id) = choix {
        e.atelier.choisir(id);
    }

    let d = e.atelier.descripteur();
    ui.add_space(4.0);
    ui.label(RichText::new(d.resume).small().color(pa.texte_3));

    // ── les champs, un par paramètre DÉCLARÉ
    ui.add_space(6.0);
    for p in d.params {
        let mut v = e.atelier.valeur(p.nom);
        ui.horizontal(|ui| {
            ui.label(p.label);
        });
        let aide = aide!(e);
        if champ(ui, p, &mut v, aide) {
            e.atelier.params.poser(p.nom, v);
        } else {
            // Il ne peut pas se produire tant que le test de couverture
            // passe ; s'il se produit quand même, il se VOIT.
            ui.colored_label(pa.erreur, format!("saisie non dessinable : {}", p.nom));
        }
    }
    // Un bloc tapé SANS état là où le jeu en écrit toujours un : dit avant
    // l'application, avec de quoi passer à l'opération qui vise le nom.
    if let Some(c) = e.conseil_d_etat() {
        ui.label(
            RichText::new(format!("⚠ {}", c.texte()))
                .small()
                .color(pa.attention),
        );
        if ui
            .button(format!("Passer à « {} »", c.label()))
            .on_hover_text("Les mêmes blocs, tapés pareil — tous leurs états visés.")
            .clicked()
        {
            e.suivre_conseil_d_etat();
        }
    }

    // La FAMILLE que « Lisser en formes » posera, lue dans le pack par la
    // règle du moteur — et son refus, avant le clic.
    let famille = e.famille_de_lissage();
    if let Some(f) = &famille {
        famille_du_lissage(ui, e, f);
    }

    if d.cout.forme {
        volume(ui, e);
    }

    // ── les réglages qui ne sont pas des paramètres d'opération
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(Interrupteur::new(&mut e.compter, "compter les blocs"))
            .on_hover_text(
                "Coûte × 31 à l'étage palette : c'est le parcours qu'on vient \
                 d'éviter. Un choix, jamais un service rendu d'office.",
            );
        ui.label("graine");
        ui.add(egui::DragValue::new(&mut e.seed).speed(1.0));
    });

    // ── ce que ça coûterait, avant de le faire
    ui.add_space(6.0);
    let resume = e.resume_selection();
    let notes = e.atelier.verdict(resume.as_ref());
    for n in &notes {
        let (c, prefixe) = match n {
            Note::Bloquant(_) => (pa.erreur, "✖ "),
            Note::Attention(_) => (pa.attention, "⚠ "),
            Note::Info(_) => (pa.texte_3, ""),
        };
        ui.label(
            RichText::new(format!("{prefixe}{}", n.texte()))
                .small()
                .color(c),
        );
    }

    ui.add_space(4.0);
    let pret = !notes.iter().any(|n| n.bloque())
        && famille.as_ref().is_none_or(|f| f.laisse_partir())
        && e.editable
        && !e.occupe;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(pret, |ui| {
            if ui
                .add(bouton_principal(
                    &pa,
                    &format!("{}  Appliquer", icone::PLAY),
                ))
                .clicked()
            {
                // L'interface DÉCRIT ce qu'elle veut ; c'est la boucle qui
                // envoie, et c'est l'ÉTAT qui construit la commande. La bâtir
                // ici est ce qui avait fait perdre la forme, la graine et le
                // comptage — trois réglages câblés en dur dans un bouton que
                // personne ne teste.
                e.demande = e.demande_operation();
            }
        });
        ui.add_enabled_ui(e.editable && !e.occupe, |ui| {
            if ui.button("Annuler").on_hover_text("Ctrl+Z").clicked() {
                e.demande = Some(crate::moteur::Commande::Annuler);
            }
            if ui.button("Refaire").on_hover_text("Ctrl+Y").clicked() {
                e.demande = Some(crate::moteur::Commande::Refaire);
            }
        });
    });
}

/// **La famille de « Lisser en formes »** : ce que le pack a donné — le bloc
/// plein, les dalles, les escaliers, les quarts, chacun avec son icône et
/// son nom —, combien de formes en sortent, et ce qui manque. Rien ne s'y
/// décide : `Etat::famille_de_lissage` a lu le pack par la règle du moteur.
fn famille_du_lissage(ui: &mut Ui, e: &Etat, f: &crate::etat::FamilleDeLissage) {
    use crate::etat::FamilleDeLissage as F;
    let p = pal(ui);
    let a = allure(ui);
    ui.add_space(4.0);
    etiquette(ui, &p, "Famille");
    let petit = |ui: &mut Ui, t: &str, c: egui::Color32| {
        ui.label(RichText::new(t).small().color(c));
    };
    match f {
        F::EnCours => petit(
            ui,
            "les formes du pack se lisent encore — le lissage les attendra",
            p.texte_3,
        ),
        F::SansPack => petit(
            ui,
            "✖ aucun pack : dalles, escaliers et quarts ne se lisent que dans le pack — \
             désigner les assets du jeu",
            p.erreur,
        ),
        F::Refusee(pourquoi) => petit(ui, &format!("✖ {pourquoi}"), p.erreur),
        F::Trouvee(fam) => {
            for (genre, bloc) in &fam.blocs {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, a.rayon_carte, p.champ);
                    vignette_ou_initiales(ui, e, bloc, rect.shrink(2.0));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(e.nuancier.titre(bloc)).color(p.texte));
                        ui.label(
                            RichText::new(format!("{genre} · {bloc}"))
                                .small()
                                .color(p.texte_3),
                        );
                    });
                })
                .response
                .on_hover_text(e.nuancier.bulle(bloc));
            }
            let escaliers = fam
                .formes
                .iter()
                .filter(|x| x.escalier.as_ref().is_some_and(|s| s.regle))
                .count();
            let mut t = format!(
                "{} forme{} pour épouser la surface",
                fam.formes.len(),
                if fam.formes.len() > 1 { "s" } else { "" }
            );
            if escaliers > 0 {
                t.push_str(" — les escaliers prennent en coin la forme que le jeu leur donnerait");
            }
            petit(ui, &t, p.texte_3);
            if !fam.absents.is_empty() {
                petit(
                    ui,
                    &format!(
                        "⚠ absent du pack : {} — le lissage pose ce qui existe",
                        fam.absents.join(", ")
                    ),
                    p.attention,
                );
            }
        }
    }
}

/// Le VOLUME visé dans la sélection — et il n'apparaît que pour les
/// opérations qui en acceptent un.
///
/// **Le catalogue le DIT** (`cout.forme`). Proposer une sphère à `//move`
/// donnerait un réglage sans effet, ce qui est pire qu'un réglage absent :
/// l'utilisateur croit avoir demandé quelque chose.
fn volume(ui: &mut Ui, e: &mut Etat) {
    use tf_ops::Volume;
    let p = pal(ui);
    ui.add_space(4.0);
    etiquette(ui, &p, "Forme");
    if e.cases.is_some() {
        ui.label(
            RichText::new("la sélection est une forme libre : c'est elle qui sert de forme")
                .small()
                .color(p.texte_3),
        );
        return;
    }
    let courant = e.volume.rang();
    let mut choix = None;
    ui.horizontal_wrapped(|ui| {
        for v in Volume::TOUS {
            if ui.selectable_label(v.rang() == courant, v.nom()).clicked() {
                choix = Some(v);
            }
        }
    });
    if let Some(v) = choix {
        // On repart des valeurs par défaut de la variante : garder un rayon
        // en changeant de forme donnerait une pyramide de « rayon 8 », qui ne
        // veut rien dire.
        e.volume = v;
    }
    // Les champs de la forme choisie, engendrés depuis sa variante.
    match &mut e.volume {
        Volume::Aucun => {}
        Volume::Sphere { rayon } => {
            ui.add(egui::Slider::new(rayon, 1.0..=256.0).text("rayon"));
        }
        Volume::Cylindre { rayon, hauteur } => {
            ui.add(egui::Slider::new(rayon, 1.0..=256.0).text("rayon"));
            ui.add(egui::Slider::new(hauteur, 1.0..=256.0).text("demi-hauteur"));
        }
        Volume::Pyramide {
            demi_base,
            hauteur,
            renversee,
        } => {
            ui.add(egui::Slider::new(demi_base, 1.0..=256.0).text("demi-base"));
            ui.add(egui::Slider::new(hauteur, 1.0..=256.0).text("hauteur"));
            ui.add(Interrupteur::new(renversee, "pointe en bas"));
        }
        Volume::Murs { epaisseur } | Volume::Faces { epaisseur } => {
            ui.add(egui::Slider::new(epaisseur, 1.0..=32.0).text("épaisseur"));
        }
    }
    if !matches!(e.volume, Volume::Aucun) {
        let mut creux = e.creux.is_some();
        ui.horizontal(|ui| {
            if ui.add(Interrupteur::new(&mut creux, "creuse")).changed() {
                e.creux = creux.then_some(1.0);
            }
            if let Some(ep) = &mut e.creux {
                ui.add(egui::DragValue::new(ep).speed(0.5).range(0.5..=32.0));
            }
        });
        ui.label(
            RichText::new(
                "« creuse » évide la FORME (//hsphere). Géométrique — à ne pas \
                 confondre avec « Creuser », qui INSPECTE ce qui touche le dehors.",
            )
            .small()
            .color(p.texte_3),
        );
        ui.label(
            RichText::new(if e.volume.enveloppe() {
                "prise sur la sélection"
            } else {
                "centrée sur la sélection"
            })
            .small()
            .color(p.texte_3),
        );
    }
}

/// **Dessine le champ d'un paramètre, et rien d'autre.**
///
/// Rend `false` quand ce genre de saisie n'a pas de champ — c'est ce qu'un
/// test exige faux pour chaque variante de `Saisie`. Dans `ExeWorldEdit`, trois
/// types déclarés sans champ retombaient sur la case de texte par défaut, et
/// la chaîne partait telle quelle vers une opération qui attend un tableau :
/// deux opérations inutilisables, sans une erreur à l'écran. Un repli muet est
/// pire qu'un refus visible.
pub fn champ(ui: &mut Ui, p: &Param, v: &mut Valeur, aide: Aide) -> bool {
    match (p.saisie, v) {
        (Saisie::Bloc, Valeur::Texte(s)) => {
            let id = ui.make_persistent_id(("bloc", p.nom));
            champ_de_bloc(ui, id, s, aide, ui.available_width());
            true
        }
        (Saisie::Biome, Valeur::Texte(s)) => {
            ui.add(
                egui::TextEdit::singleline(s)
                    .desired_width(f32::INFINITY)
                    .hint_text("minecraft:plains"),
            );
            true
        }
        // **Les bornes viennent du descripteur.** L'interface ne connaît pas
        // le maximum d'un rayon de lissage, et ne doit pas : deux sources
        // pour la même borne divergeraient, et c'est le serrage qui décide.
        (Saisie::Entier { min, max }, Valeur::Entier(n)) => {
            let (bas, haut) = (min.max(i32::MIN as i64), max.min(i32::MAX as i64));
            ui.add(egui::Slider::new(n, bas..=haut));
            true
        }
        (Saisie::Vecteur | Saisie::Point, Valeur::Vecteur(d)) => {
            ui.horizontal(|ui| {
                for (k, axe) in ["x", "y", "z"].iter().enumerate() {
                    ui.label(*axe);
                    ui.add(egui::DragValue::new(&mut d[k]).speed(1.0));
                }
            });
            // Un POINT se désigne dans le monde ; un vecteur est un
            // déplacement, et la case visée n'y voudrait rien dire.
            if p.saisie == Saisie::Point {
                let PointsProposes { case_visee, centre } = aide.points;
                ui.horizontal_wrapped(|ui| {
                    let b = egui::Button::new(format!("{}  Case visée", icone::CROSSHAIR_SIMPLE));
                    if ui
                        .add_enabled(case_visee.is_some(), b.small())
                        .on_hover_text("La case que la souris désignait avant de venir ici.")
                        .on_disabled_hover_text("Viser un bloc dans la vue d'abord.")
                        .clicked()
                    {
                        if let Some(c) = case_visee {
                            *d = c;
                        }
                    }
                    let b = egui::Button::new(format!(
                        "{}  Centre de la sélection",
                        icone::BOUNDING_BOX
                    ));
                    if ui
                        .add_enabled(centre.is_some(), b.small())
                        .on_hover_text(
                            "Au bloc près : une largeur paire tombe entre deux cases, et \
                             l'on prend celle de l'ouest (du nord, du bas).",
                        )
                        .on_disabled_hover_text("Aucune sélection.")
                        .clicked()
                    {
                        if let Some(c) = centre {
                            *d = c;
                        }
                    }
                });
            }
            true
        }
        (Saisie::Direction, Valeur::Direction(d)) => {
            egui::ComboBox::from_id_salt(p.nom)
                .selected_text(d.nom())
                .show_ui(ui, |ui| {
                    for cand in DIRECTIONS {
                        ui.selectable_value(d, cand, cand.nom());
                    }
                });
            true
        }
        (Saisie::Transformation, Valeur::Transformation(t)) => {
            // « Aucune » seulement là où l'opération la prend : tourner sur
            // place n'aurait rien à faire, et le bouton échouerait.
            let aucune = p.accepte_sans_transformation();
            egui::ComboBox::from_id_salt(p.nom)
                .selected_text(nom_transfo(*t))
                .show_ui(ui, |ui| {
                    if aucune {
                        ui.selectable_value(t, None, nom_transfo(None));
                    }
                    for cand in tf_blocks::transfo::TOUTES {
                        ui.selectable_value(t, Some(cand), nom_transfo(Some(cand)));
                    }
                });
            true
        }
        // Peu de mots : des boutons côte à côte, qu'on voit tous d'un coup ;
        // plus de quatre, une liste. Un mot inconnu (une valeur venue d'un
        // vieux journal) reste affiché tel quel, sans être remplacé : c'est
        // le normaliseur qui le refusera, en nommant les choix.
        // « non / oui » : un interrupteur, la valeur restant le MOT.
        (Saisie::Choix(mots), Valeur::Texte(t)) if mots == catalogue::OUI_NON => {
            let mut b = t == "oui";
            let libelle = if b { "oui" } else { "non" };
            if ui.add(Interrupteur::new(&mut b, libelle)).changed() {
                *t = if b { "oui" } else { "non" }.to_string();
            }
            true
        }
        (Saisie::Choix(mots), Valeur::Texte(t)) => {
            if mots.len() <= 4 {
                ui.horizontal_wrapped(|ui| {
                    for m in mots {
                        if ui.selectable_label(t == m, *m).clicked() {
                            *t = m.to_string();
                        }
                    }
                });
            } else {
                egui::ComboBox::from_id_salt(p.nom)
                    .selected_text(t.as_str())
                    .show_ui(ui, |ui| {
                        for m in mots {
                            if ui.selectable_label(t == m, *m).clicked() {
                                *t = m.to_string();
                            }
                        }
                    });
            }
            true
        }
        // Un TRACÉ se tape comme il s'affiche, et se lit par le moteur.
        (Saisie::Directrice, Valeur::Directrice(d)) => {
            let id = ui.make_persistent_id(("trace", p.nom));
            champ_de_trace(ui, id, d);
            true
        }
        // Un mélange est une LISTE : une case de texte y perdrait les poids,
        // ce qui est très exactement la faute d'`ExeWorldEdit`. Des BANDES
        // sont la même liste dans un ordre qui compte : chaque ligne s'y
        // monte ou s'y descend.
        // Un mélange se règle en PALETTE : l'ordre n'y compte pas.
        (Saisie::Melange, Valeur::Melange(entrees)) => {
            editeur_de_melange(ui, p.nom, entrees, aide);
            true
        }
        (Saisie::Bandes, Valeur::Melange(entrees)) => {
            let ordonne = true;
            let n = entrees.len();
            let mut retirer = None;
            let mut monter = None;
            for (i, (poids, bloc)) in entrees.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(poids).speed(1.0).range(0..=1000));
                    if ordonne {
                        if ui
                            .add_enabled(i > 0, egui::Button::new(icone::ARROW_UP).small())
                            .on_hover_text("plus près du départ")
                            .clicked()
                        {
                            monter = Some(i);
                        }
                        if ui
                            .add_enabled(i + 1 < n, egui::Button::new(icone::ARROW_DOWN).small())
                            .on_hover_text("plus près de l'arrivée")
                            .clicked()
                        {
                            monter = Some(i + 1);
                        }
                    }
                    if ui.small_button("×").clicked() {
                        retirer = Some(i);
                    }
                });
                let id = ui.make_persistent_id(("melange", p.nom, i));
                champ_de_bloc(ui, id, bloc, aide, ui.available_width());
            }
            if let Some(i) = monter {
                entrees.swap(i - 1, i);
            }
            if let Some(i) = retirer {
                entrees.remove(i);
            }
            if ui.small_button("+ un bloc").clicked() {
                entrees.push((1, String::new()));
            }
            // Les proportions, dites : un poids seul ne se lit pas.
            let total: u32 = entrees.iter().map(|(n, _)| *n).sum();
            if total > 0 {
                let part: Vec<String> = entrees
                    .iter()
                    .filter(|(n, _)| *n > 0)
                    .map(|(n, b)| {
                        let court = b.rsplit(':').next().unwrap_or(b);
                        format!("{court} {:.0} %", *n as f32 * 100.0 / total as f32)
                    })
                    .collect();
                ui.label(
                    RichText::new(part.join(" · "))
                        .small()
                        .color(pal(ui).texte_3),
                );
            }
            true
        }
        // Valeur et saisie ne s'accordent pas : on ne réécrit RIEN. Convertir
        // en silence est ce qui a fait planter « Naturaliser → Personnalisé ».
        _ => false,
    }
}

/// Le côté d'une tuile de la palette d'un mélange.
pub const TUILE_DE_MELANGE: f32 = 40.0;

/// **La palette d'un mélange** — celle d'un générateur de sentiers : une
/// grille de blocs, chacun son icône et son POIDS. La molette sur un bloc en
/// met plus ou moins (Ctrl : dix d'un coup), un clic le retire ; dessous, la
/// barre des PARTS, chaque bloc de sa couleur ; puis on en cherche un autre,
/// ou « Assortir » propose celui dont la couleur va avec. Les gestes sont
/// ceux de `melange`, purs : ce dessin ne décide rien.
fn editeur_de_melange(ui: &mut Ui, nom: &str, entrees: &mut Vec<(u32, String)>, aide: Aide) {
    let p = pal(ui);
    let a = allure(ui);
    let parts = crate::melange::parts(entrees);
    let mut retirer = None;
    let mut ajuster = None;
    if entrees.is_empty() {
        ui.label(
            RichText::new("aucun bloc — en chercher un, ou en taper un ci-dessous")
                .small()
                .color(p.texte_3),
        );
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for (i, (poids, cle)) in entrees.iter().enumerate() {
            let (rect, r) =
                ui.allocate_exact_size(egui::Vec2::splat(TUILE_DE_MELANGE), egui::Sense::click());
            let survol = r.hovered();
            let (fond, bord) = if survol {
                (p.voile(34), p.accent)
            } else {
                (p.carte, p.ligne)
            };
            ui.painter()
                .rect(rect, a.rayon, fond, egui::Stroke::new(habit::TRAIT, bord));
            let icone = egui::Rect::from_center_size(
                rect.center() - egui::vec2(0.0, 4.0),
                egui::Vec2::splat(TUILE_DE_MELANGE - 16.0),
            );
            if texture_de_bloc(ui.ctx(), aide.vignettes, cle).is_some() {
                dessiner_vignette(ui, aide.vignettes, cle, icone);
            } else {
                ui.painter().text(
                    icone.center(),
                    egui::Align2::CENTER_CENTER,
                    couper(&gestes::nom_court(cle), 6),
                    egui::FontId::proportional(9.5),
                    p.texte_2,
                );
            }
            ui.painter().text(
                rect.right_bottom() - egui::vec2(4.0, 2.0),
                egui::Align2::RIGHT_BOTTOM,
                format!("{poids}"),
                egui::FontId::monospace(10.0),
                if survol { p.texte } else { p.texte_2 },
            );
            let part = parts.get(i).copied().unwrap_or(0.0) * 100.0;
            let r = r.on_hover_text(format!(
                "{cle} — poids {poids}, {part:.0} %\nmolette : plus ou moins (Ctrl : dix) · \
                 clic : retirer"
            ));
            if survol {
                let (pas, ctrl) = ui.input(|i| (i.raw_scroll_delta.y, i.modifiers.ctrl));
                if pas != 0.0 {
                    let n = if ctrl { 10 } else { 1 };
                    ajuster = Some((i, if pas > 0.0 { n } else { -n }));
                    // La molette est au poids, pas à l'inspecteur : il ne
                    // défile pas sous la main qui règle.
                    ui.input_mut(|i| {
                        i.raw_scroll_delta = egui::Vec2::ZERO;
                        i.smooth_scroll_delta = egui::Vec2::ZERO;
                    });
                }
            }
            if r.clicked() {
                retirer = Some(i);
            }
        }
    });
    if let Some((i, pas)) = ajuster {
        crate::melange::ajuster(entrees, i, pas);
    }
    if let Some(i) = retirer {
        entrees.remove(i);
    }
    barre_des_parts(ui, &p, entrees, aide.couleurs);

    // Ajouter : ce qu'on cherche, ou ce qui va avec.
    let memo = ui.make_persistent_id(("melange-ajout", nom));
    let mut texte = ui.data(|d| d.get_temp::<String>(memo)).unwrap_or_default();
    let large = (ui.available_width() - 150.0).max(80.0);
    champ_de_bloc(ui, memo.with("champ"), &mut texte, aide, large);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !texte.trim().is_empty(),
                egui::Button::new(format!("{}  Ajouter", icone::PLUS)),
            )
            .clicked()
            && crate::melange::ajouter(entrees, &texte)
        {
            texte.clear();
        }
        let propose = crate::melange::assortir(entrees, aide.couleurs);
        let aide_assortir = match &propose {
            Some(b) => format!(
                "ajoute {} — le bloc du pack dont la couleur va le mieux avec le mélange",
                gestes::nom_court(b)
            ),
            None => "il faut d'abord un bloc dont la couleur est connue".to_string(),
        };
        if ui
            .add_enabled(
                propose.is_some(),
                egui::Button::new(format!("{}  Assortir", icone::SPARKLE)),
            )
            .on_hover_text(aide_assortir)
            .on_disabled_hover_text("il faut d'abord un bloc dont la couleur est connue")
            .clicked()
        {
            if let Some(b) = propose {
                crate::melange::ajouter(entrees, &b);
            }
        }
        if ui
            .add_enabled(!entrees.is_empty(), egui::Button::new("Vider"))
            .clicked()
        {
            entrees.clear();
        }
    });
    ui.data_mut(|d| d.insert_temp(memo, texte));
}

/// **La barre des parts** d'un mélange : un segment par bloc, aussi large
/// que sa part, de la couleur que le bloc montre de loin — ce qu'on verra
/// posé. Un bloc dont la couleur est inconnue y est gris.
fn barre_des_parts(
    ui: &mut Ui,
    p: &Palette,
    entrees: &[(u32, String)],
    couleurs: &tf_assets::couleur::Couleurs,
) {
    let parts = crate::melange::parts(entrees);
    if parts.iter().all(|&x| x <= 0.0) {
        return;
    }
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
    let mut x = rect.left();
    for ((_, cle), part) in entrees.iter().zip(&parts) {
        let w = rect.width() * part;
        let c = couleurs
            .de(&crate::vignettes::nom_du_bloc(cle))
            .map(|c| {
                let [r, g, b] = c.lineaire.map(tf_assets::couleur::en_srgb8);
                Color32::from_rgb(r, g, b)
            })
            .unwrap_or(p.texte_3);
        let seg =
            egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + w, rect.bottom()));
        ui.painter().rect_filled(seg, 0.0, c);
        x += w;
    }
    ui.painter()
        .rect_stroke(rect, 2.0, egui::Stroke::new(habit::TRAIT, p.ligne_forte));
}

/// **Le champ d'un TRACÉ** (`Saisie::Directrice`) : il se tape comme il
/// s'affiche — `0,0 20,0 20,20 fermé`, `cercle 5,5 10`… — et se lit par le
/// MOTEUR (`Directrice::lire`), jamais par une seconde grammaire. Un texte
/// qui ne se lit pas ne change rien : le champ dit pourquoi tant qu'on le
/// tape, et reprend le dernier tracé lu quand on le quitte — ce qui partira
/// est ce qu'on voit. Ce que le tracé VEUT dire (un demi-tour, un rayon trop
/// grand), c'est le verdict de la fiche qui le dit, avec les mots du
/// normaliseur.
pub fn champ_de_trace(ui: &mut Ui, id: egui::Id, d: &mut Directrice) {
    let p = pal(ui);
    let memoire = id.with("texte");
    let mut texte = ui
        .data(|m| m.get_temp::<String>(memoire))
        .unwrap_or_else(|| d.to_string());
    let r = ui.add(
        egui::TextEdit::singleline(&mut texte)
            .id(id)
            .desired_width(f32::INFINITY)
            .hint_text("0,0 20,0 20,20 fermé · cercle 5,5 10 · arc 5,5 10 120 sud"),
    );
    let lu = Directrice::lire(&texte);
    if let Ok(t) = &lu {
        if t != d {
            *d = t.clone();
        }
    }
    if r.has_focus() {
        if let Err(e) = &lu {
            if !texte.trim().is_empty() {
                ui.colored_label(p.erreur, e);
            }
        }
        ui.data_mut(|m| m.insert_temp(memoire, texte));
    } else {
        ui.data_mut(|m| m.remove::<String>(memoire));
    }
}

/// **Un champ de bloc : on tape, il propose.**
///
/// Sous le texte, les propositions du nuancier — le visé, les récents, ce que
/// le monde porte, ce que le pack déclare. Un clic en prend une ; Entrée
/// prend la première quand ce qui est tapé n'est pas déjà un bloc connu — un
/// identifiant exact tapé à la main n'est pas remplacé par un voisin.
///
/// **Ce qui ne va pas se dit TOUT DE SUITE**, sous le champ : un texte qui ne
/// se lit pas comme un bloc, ou un bloc que ni le pack ni le monde ne
/// connaissent — très probablement une faute de frappe, et le jeu remplace
/// par de l'air ce qu'il ne connaît pas. Attendre « Appliquer » pour le dire,
/// c'est le dire après qu'on a regardé ailleurs.
pub fn champ_de_bloc(ui: &mut Ui, id: egui::Id, s: &mut String, aide: Aide, largeur: f32) {
    let p = pal(ui);
    // L'icône du bloc tapé, devant le champ : on voit ce qu'on va poser.
    let cote = ui.spacing().interact_size.y;
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            icone_de_bloc(ui, aide.vignettes, s, cote);
            ui.add(
                egui::TextEdit::singleline(s)
                    .id(id)
                    .desired_width((largeur - cote - 4.0).max(40.0))
                    .hint_text("stone, minecraft:oak_stairs[facing=east]…"),
            )
        })
        .inner;
    let popup = id.with("propositions");
    // Ouverte tant que le champ a le focus — pas seulement quand il le
    // GAGNE : un focus donné avant l'image (la capture, un raccourci) ne
    // passe jamais par `gained_focus`, et la liste ne s'ouvrait qu'à la
    // première lettre tapée.
    if r.has_focus() {
        ui.memory_mut(|m| m.open_popup(popup));
    }
    let lisible = catalogue::cle_de_bloc(s);
    let connu = lisible.as_ref().is_ok_and(|c| aide.nuancier.connu(c));
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        if !connu {
            if let Some(c) = aide.nuancier.chercher(s, aide.vise, 1).into_iter().next() {
                *s = c.affiche;
            }
        }
        ui.memory_mut(|m| m.close_popup());
    }
    let mut pris = None;
    egui::popup_below_widget(
        ui,
        popup,
        &r,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(largeur.max(260.0));
            let props = aide.nuancier.chercher(s, aide.vise, 10);
            // Un identifiant EXACT tapé avec son état — « oak_stairs[facing=
            // east] » — ne ressemble à aucun NOM du pack : la recherche ne
            // rend rien, et ce n'est pas qu'il est inconnu. Entrée le garde.
            if props.is_empty() && connu {
                ui.label(
                    RichText::new("bloc reconnu, tel quel — Entrée le garde")
                        .small()
                        .color(p.ok),
                );
            } else if props.is_empty() {
                ui.label(
                    RichText::new("aucun bloc connu ne répond")
                        .small()
                        .color(p.texte_3),
                );
            }
            for c in props {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    icone_de_bloc(ui, aide.vignettes, &c.affiche, 20.0);
                    if ui.selectable_label(false, &c.affiche).clicked() {
                        pris = Some(c.affiche.clone());
                    }
                    if let Some(fr) = aide.nuancier.nom_francais(&c.cle) {
                        ui.label(RichText::new(fr).small().color(p.texte_2));
                    }
                    ui.label(RichText::new(c.origine.nom()).small().color(p.texte_3));
                });
            }
        },
    );
    if let Some(a) = pris {
        *s = a;
        ui.memory_mut(|m| m.close_popup());
    }
    // Pendant la frappe, c'est la LISTE qui répond : « oak st » est une
    // recherche, pas un identifiant raté, et le dire en rouge à chaque lettre
    // serait crier avant la fin de la phrase.
    if r.has_focus() || s.trim().is_empty() {
        return;
    }
    match catalogue::cle_de_bloc(s) {
        Err(e) => {
            ui.label(RichText::new(e).small().color(p.erreur));
        }
        Ok(c) if !aide.nuancier.connu(&c) => {
            ui.label(
                RichText::new(
                    "inconnu du pack et du monde — le jeu remplace ce qu'il ne \
                     connaît pas par de l'air",
                )
                .small()
                .color(p.attention),
            );
        }
        Ok(_) => {}
    }
}

/// « Aucune » n'est pas une transformation, donc ce n'est pas à `tf-blocks`
/// de la nommer ; tout le reste vient de là.
fn nom_transfo(t: Option<tf_blocks::Transfo>) -> &'static str {
    match t {
        None => "aucune",
        Some(x) => x.nom(),
    }
}

/// **L'écran d'ouverture d'un monde.** Il LIT l'accueil et y pose ce qu'on
/// choisit ; c'est la coque qui ouvre.
/// Rend vrai quand on a demandé « Parcourir… » — c'est l'état qui décide d'où
/// partir (`Etat::parcourir_monde`), pas le dessin.
fn accueil(ctx: &egui::Context, a: &mut crate::accueil::Accueil, natifs: bool) -> bool {
    let p = habit::palette_de(ctx);
    let mut ouvert = a.ouvert;
    let mut parcourir = false;
    egui::Window::new("Ouvrir un monde")
        .open(&mut ouvert)
        // Pas de fondu : une capture ne dessine que deux images, et
        // l'accueil y sortait à moitié transparent — illisible.
        .fade_in(false)
        .collapsible(false)
        .default_width(460.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    if !a.recents.is_empty() {
                        etiquette(ui, &p, "Récents");
                        let mut choix = None;
                        for s in &a.recents {
                            if ligne_de_save(ui, s) {
                                choix = Some(s.save.chemin.clone());
                            }
                        }
                        if let Some(c) = choix {
                            a.choisir(c);
                        }
                        ui.add_space(8.0);
                    }
                    if a.nombre_de_saves() == 0 {
                        ui.label(
                            RichText::new(if natifs {
                                "Aucune save trouvée dans une installation de Minecraft. \
                                 Coller le chemin d'un monde ci-dessous, le choisir avec \
                                 « Parcourir… », ou glisser son dossier sur la fenêtre."
                            } else {
                                "Aucune save trouvée dans une installation de Minecraft. \
                                 Coller le chemin d'un monde ci-dessous, ou glisser son \
                                 dossier sur la fenêtre."
                            })
                            .color(p.attention),
                        );
                    }
                    let mut choix = None;
                    for i in &a.installations {
                        if i.saves.is_empty() {
                            continue;
                        }
                        ui.label(
                            RichText::new(i.nom.to_uppercase())
                                .text_style(egui::TextStyle::Name(habit::ETIQUETTE.into()))
                                .color(p.texte_3),
                        )
                        .on_hover_text(i.racine.display().to_string());
                        for s in &i.saves {
                            if ligne_de_save(ui, s) {
                                choix = Some(s.save.chemin.clone());
                            }
                        }
                        ui.add_space(6.0);
                    }
                    if let Some(c) = choix {
                        a.choisir(c);
                    }
                });
            ui.separator();
            ui.label("Autre monde — le dossier qui contient level.dat :");
            ui.horizontal(|ui| {
                let champ = ui.add(
                    egui::TextEdit::singleline(&mut a.chemin)
                        .desired_width(330.0)
                        .hint_text(r"C:\…\saves\Mon monde"),
                );
                let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Ouvrir").clicked() || entree {
                    a.choisir_texte();
                }
                if natifs
                    && ui
                        .button(format!("{}  Parcourir…", icone::FOLDER_OPEN))
                        .on_hover_text("Choisir le dossier du monde dans l'explorateur")
                        .clicked()
                {
                    parcourir = true;
                }
            });
            ui.label(
                RichText::new("On peut aussi glisser le dossier d'une save sur la fenêtre.")
                    .small()
                    .color(p.texte_3),
            );
            if let Some(err) = &a.erreur {
                ui.colored_label(p.erreur, err);
            }
        });
    a.ouvert = ouvert;
    parcourir
}

/// Une save dans la liste. Rend vrai si on l'a choisie.
fn ligne_de_save(ui: &mut Ui, s: &crate::accueil::SaveVue) -> bool {
    let p = pal(ui);
    let mut texte = RichText::new(&s.save.nom);
    if s.seance_en_cours {
        texte = texte.color(p.attention);
    }
    let r = ui.selectable_label(false, texte);
    let r = if s.seance_en_cours {
        r.on_hover_text(format!(
            "{}\nModifications pas encore écrites dans la save : elles seront \
             reprises à l'ouverture.",
            s.save.chemin.display()
        ))
    } else {
        r.on_hover_text(s.save.chemin.display().to_string())
    };
    if s.seance_en_cours {
        ui.label(
            RichText::new("  ✏ modifications pas encore écrites")
                .small()
                .color(p.attention),
        );
    }
    r.clicked()
}
