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
use tf_render::controles::Mode;
use tf_world::selection::DIRECTIONS;

use crate::etat::{Etat, Note, Outil, PLAN_Y};
use crate::habit::{self, Palette, Theme};
use crate::nuancier::Nuancier;

/// **Ce qu'un champ de bloc propose** : le nuancier, et le bloc visé — la
/// première proposition, puisqu'on regarde en général ce qu'on veut prendre.
#[derive(Clone, Copy)]
pub struct Aide<'a> {
    pub nuancier: &'a Nuancier,
    pub vise: Option<&'a str>,
}

impl<'a> Aide<'a> {
    /// Celle de l'état : ce que la coque a nourri.
    pub fn de(e: &'a Etat) -> Aide<'a> {
        Aide {
            nuancier: &e.nuancier,
            vise: e.bloc_vise.as_deref(),
        }
    }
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

/// **Dessine toute l'interface par-dessus le viewport**, dans la
/// disposition d'Axiom : une barre de menus en haut, les OUTILS à gauche,
/// leurs réglages à droite, et en bas une barre qui dit ce que font les
/// boutons. Les barres d'abord : elles prennent toute la largeur, et les
/// panneaux se rangent entre elles.
pub fn dessiner(ctx: &egui::Context, e: &mut Etat) {
    habit::suivre(ctx, e.habit);
    let p = e.habit.palette();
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
    egui::SidePanel::left("outils")
        .frame(cadre(7.0, 10.0))
        .resizable(false)
        .exact_width(56.0)
        .show(ctx, |ui| rail(ui, e));
    egui::SidePanel::right("inspecteur")
        .frame(cadre(10.0, 10.0))
        .default_width(340.0)
        .width_range(290.0..=560.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| inspecteur(ui, e));
        });
    // **Pas de réticule au centre** : on vise sous la SOURIS, et le bloc
    // visé se montre par son contour, dans la scène. Un « + » au milieu de
    // l'écran désignerait un endroit où rien ne se passe.
    if e.accueil.ouvert {
        accueil(ctx, &mut e.accueil);
    }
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
                .on_hover_text("Refaire — Ctrl+Y")
                .clicked()
            {
                e.demande = Some(crate::moteur::Commande::Refaire);
            }
            if ui
                .add_enabled(actif, bouton_icone(icone::ARROW_COUNTER_CLOCKWISE))
                .on_hover_text("Annuler — Ctrl+Z")
                .clicked()
            {
                e.demande = Some(crate::moteur::Commande::Annuler);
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
            etiquette(ui, &pal(ui), "ÉCRIRE DANS LA SAVE");
            ecrire_contenu(ui, e);
        }
    });
    ui.menu_button("Édition", |ui| {
        let actif = e.editable && !e.occupe;
        if ui
            .add_enabled(
                actif,
                egui::Button::new(format!("{}  Annuler", icone::ARROW_COUNTER_CLOCKWISE))
                    .shortcut_text("Ctrl+Z"),
            )
            .clicked()
        {
            e.demande = Some(crate::moteur::Commande::Annuler);
            ui.close_menu();
        }
        if ui
            .add_enabled(
                actif,
                egui::Button::new(format!("{}  Refaire", icone::ARROW_CLOCKWISE))
                    .shortcut_text("Ctrl+Y"),
            )
            .clicked()
        {
            e.demande = Some(crate::moteur::Commande::Refaire);
            ui.close_menu();
        }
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
}

/// **Le commutateur de mode**, un contrôle segmenté comme ceux d'Apple. Les
/// deux modes sont nommés d'après ce qu'ils FONT, pas d'après les logiciels
/// dont ils héritent.
fn commutateur_de_mode(ui: &mut Ui, e: &mut Etat, p: &Palette) {
    egui::Frame::none()
        .fill(p.champ)
        .stroke(egui::Stroke::new(habit::TRAIT, p.ligne))
        .rounding(9.0)
        .inner_margin(egui::Margin::same(2.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (m, ic, nom, aide) in [
                (
                    Mode::Edition,
                    icone::BOUNDING_BOX,
                    "Édition",
                    "Transformer ce qui existe. Gauche et droit posent les deux coins d'un volume.",
                ),
                (
                    Mode::Conception,
                    icone::PENCIL_RULER,
                    "Conception",
                    "Concevoir. Gauche et droit désignent des faces, des arêtes, des composants.",
                ),
            ] {
                let choisi = e.mode == m;
                let b = egui::Button::new(RichText::new(format!("{ic}  {nom}")).color(if choisi {
                    p.texte
                } else {
                    p.texte_2
                }))
                .fill(if choisi {
                    p.voile(70)
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(if choisi {
                    egui::Stroke::new(habit::TRAIT, p.voile(140))
                } else {
                    egui::Stroke::NONE
                })
                .rounding(7.0);
                if ui.add(b).on_hover_text(aide).clicked() {
                    e.mode = m;
                }
            }
        });
}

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
    ui.checkbox(&mut e.jeu_ferme, "Minecraft est fermé");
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
        let legende = match e.mode {
            Mode::Edition => "gauche : coin 1 · droit : coin 2",
            Mode::Conception => e.outil.legende(),
        };
        ui.label(RichText::new(icone::MOUSE).color(p.texte_3));
        ui.label(RichText::new(legende).small().color(p.texte_2));
        // La répartition de la caméra est FIXE, et écrite là où on la lit
        // sans chercher : la caméra a un bouton à elle, qu'aucun outil ne
        // prend.
        ui.label(
            RichText::new("· molette enfoncée : tourner · +Maj : panoramique · rouler : avancer")
                .small()
                .color(p.texte_3),
        );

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

/// **Le rail d'outils**, à gauche comme dans Axiom et SketchUp : les outils
/// du MODE en haut, ce qu'on allume ou éteint dans la vue en bas.
fn rail(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        match e.mode {
            // En Édition, l'outil est la sélection : gauche et droit en posent
            // les deux coins, comme WorldEdit.
            Mode::Edition => {
                bouton_outil(
                    ui,
                    &p,
                    icone::BOUNDING_BOX,
                    true,
                    "Sélection — gauche : coin 1 · droit : coin 2",
                );
            }
            Mode::Conception => {
                for o in Outil::TOUS {
                    if bouton_outil(
                        ui,
                        &p,
                        icone_outil(o),
                        e.outil == o,
                        &format!("{} — {}", o.nom(), o.legende()),
                    )
                    .clicked()
                    {
                        e.outil = o;
                    }
                }
            }
        }
        ui.separator();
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
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if bouton_outil(
            ui,
            &p,
            icone::STACK,
            e.plan.actif,
            "Plan de référence — ce que vise un rayon qui ne touche aucun bloc",
        )
        .clicked()
        {
            e.plan.actif = !e.plan.actif;
        }
        if bouton_outil(
            ui,
            &p,
            icone::GRID_FOUR,
            e.quadrillage.mca.is_some(),
            "Fichiers .mca (512 blocs)",
        )
        .clicked()
        {
            e.quadrillage.mca = if e.quadrillage.mca.is_some() {
                None
            } else {
                Some(1)
            };
        }
        if bouton_outil(
            ui,
            &p,
            icone::SQUARES_FOUR,
            e.quadrillage.chunks.is_some(),
            "Chunks (16 blocs)",
        )
        .clicked()
        {
            e.quadrillage.chunks = if e.quadrillage.chunks.is_some() {
                None
            } else {
                Some(2)
            };
        }
    });
}

/// L'icône d'un outil de Conception. Ici et pas dans `etat.rs` : c'est du
/// dessin, et l'état ne sait rien de ce qui se dessine.
pub fn icone_outil(o: Outil) -> &'static str {
    match o {
        Outil::Tirer => icone::ARROW_FAT_LINES_UP,
        Outil::Poser => icone::CUBE,
        Outil::Casser => icone::HAMMER,
        Outil::Composant => icone::PUZZLE_PIECE,
        Outil::Coller => icone::CLIPBOARD_TEXT,
    }
}

// ── les briques ─────────────────────────────────────────────────────────────

/// Un bouton du rail : une icône, un fond seulement quand il est choisi ou
/// survolé — la barre d'outils d'une application d'Apple.
fn bouton_outil(ui: &mut Ui, p: &Palette, ic: &str, actif: bool, aide: &str) -> egui::Response {
    let texte = RichText::new(ic)
        .size(19.0)
        .color(if actif { p.accent } else { p.texte_2 });
    ui.add_sized([40.0, 38.0], egui::SelectableLabel::new(actif, texte))
        .on_hover_text(aide)
}

/// Un bouton d'icône seule, sans cadre au repos.
fn bouton_icone(ic: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(ic).size(16.0)).frame(false)
}

/// **Le bouton principal** : l'accent plein, le texte qui tient dessus.
fn bouton_principal(p: &Palette, texte: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(texte.to_string()).color(p.sur_accent))
        .fill(p.accent_plein)
        .rounding(8.0)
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

/// Une étiquette de section : petite, en capitales, en Space Mono — la
/// signature du site.
fn etiquette(ui: &mut Ui, p: &Palette, texte: &str) {
    ui.label(
        RichText::new(texte)
            .text_style(egui::TextStyle::Name(habit::ETIQUETTE.into()))
            .extra_letter_spacing(0.6)
            .color(p.texte_3),
    );
}

/// L'en-tête d'une carte : son icône dans l'accent, son étiquette.
fn entete(ui: &mut Ui, p: &Palette, ic: &str, titre: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(ic).color(p.accent));
        etiquette(ui, p, titre);
    });
}

/// Le cadre d'une carte : un voile clair, un trait fin, des coins ronds.
fn cadre_de_carte(p: &Palette) -> egui::Frame {
    egui::Frame::none()
        .fill(p.carte)
        .stroke(egui::Stroke::new(habit::TRAIT, p.ligne))
        .rounding(12.0)
        .inner_margin(egui::Margin::same(12.0))
}

/// **Une carte de l'inspecteur** — ce qu'est une fenêtre dans Axiom : un
/// titre, et ce qui s'y règle.
fn carte(ui: &mut Ui, ic: &str, titre: &str, contenu: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    cadre_de_carte(&p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        entete(ui, &p, ic, titre);
        ui.add_space(2.0);
        contenu(ui);
    });
}

/// Une carte qu'on replie : ce qu'on ne règle pas à chaque geste.
fn carte_repliable(
    ui: &mut Ui,
    cle: &str,
    ic: &str,
    titre: &str,
    ouverte: bool,
    contenu: impl FnOnce(&mut Ui),
) {
    let p = pal(ui);
    cadre_de_carte(&p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let id = ui.make_persistent_id(cle);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, ouverte)
            .show_header(ui, |ui| entete(ui, &p, ic, titre))
            .body(|ui| contenu(ui));
    });
}

// ── l'inspecteur ────────────────────────────────────────────────────────────

/// **L'inspecteur** : des cartes, comme les fenêtres d'Axiom — où l'on vise,
/// l'outil, la sélection, l'opération, les échanges.
fn inspecteur(ui: &mut Ui, e: &mut Etat) {
    ui.spacing_mut().item_spacing.y = 8.0;
    carte(ui, icone::CROSSHAIR, "SOUS LE CURSEUR", |ui| {
        sous_le_curseur(ui, e)
    });
    // Le pousser-tirer n'a de sens qu'en Conception : l'afficher en Édition
    // proposerait un geste que les boutons n'y font pas.
    if e.mode == Mode::Conception {
        let titre = format!("OUTIL · {}", e.outil.nom().to_uppercase());
        carte(ui, icone_outil(e.outil), &titre, |ui| fiche_outil(ui, e));
    }
    carte(ui, icone::BOUNDING_BOX, "SÉLECTION", |ui| selection(ui, e));
    carte(ui, icone::SPARKLE, "OPÉRATION", |ui| operations(ui, e));
    carte_repliable(ui, "echanges", icone::EXPORT, "ÉCHANGES", false, |ui| {
        echanges(ui, e)
    });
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
            if let Some(b) = &e.bloc_vise {
                ui.label(RichText::new(b).small().color(p.texte_3));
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
            ui.label(
                RichText::new(format!("{} blocs", r.volume))
                    .small()
                    .color(p.texte_2),
            );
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
        }
    }
}

/// **L'affichage** — le thème, le découpage, le plan de référence. Dans le
/// menu « Affichage » : ce n'est le réglage d'aucun outil.
fn affichage(ui: &mut Ui, e: &mut Etat) {
    let p = pal(ui);
    etiquette(ui, &p, "THÈME");
    for t in Theme::TOUS {
        ui.radio_value(&mut e.habit, t, t.nom());
    }

    ui.separator();
    etiquette(ui, &p, "DÉCOUPAGE");
    let mut chunks = e.quadrillage.chunks.is_some();
    if ui.checkbox(&mut chunks, "chunks (16)").changed() {
        e.quadrillage.chunks = chunks.then_some(2);
    }
    if let Some(r) = &mut e.quadrillage.chunks {
        ui.add(egui::Slider::new(r, 0..=8).text("rayon"));
    }
    let mut mca = e.quadrillage.mca.is_some();
    if ui.checkbox(&mut mca, "fichiers .mca (512)").changed() {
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
    etiquette(ui, &p, "PLAN DE RÉFÉRENCE");
    ui.horizontal(|ui| {
        ui.checkbox(&mut e.plan.actif, "viser le vide à y =");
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
    etiquette(ui, &p, "ACCROCHAGE");
    ui.add(egui::Slider::new(&mut e.tolerance, 0..=8).text("tolérance (blocs)"));
    ui.label(
        RichText::new("0 éteint. La tolérance est en BLOCS, pas en pixels.")
            .small()
            .color(p.texte_3),
    );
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
                .desired_width(230.0)
                .hint_text("un dossier"),
        );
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
                .desired_width(200.0)
                .hint_text("chemin d'un .litematic, .schem, .nbt"),
        );
        let tape = e.echanges.a_importer.trim().to_string();
        if ui
            .add_enabled(actif && !tape.is_empty(), egui::Button::new("Importer"))
            .clicked()
        {
            choisi = Some(tape.into());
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

/// **La fiche de l'outil Coller** : ce que porte le presse-papiers, ce que sa
/// lecture n'a pas su porter, et comment il se pose.
fn coller(ui: &mut Ui, e: &mut Etat) {
    use crate::etat::{nom_orientation, ORIENTATIONS};
    let p = pal(ui);
    etiquette(ui, &p, "PRESSE-PAPIERS");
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
    ui.checkbox(&mut e.echanges.avec_air, "coller aussi l'air")
        .on_hover_text(
            "Non par défaut, comme WorldEdit : on colle un bâtiment sur un terrain. \
             Oui pour reposer un extrait à l'identique, trous compris.",
        );
}

/// L'identifiant du champ « bloc en main » : un seul dans l'interface, et
/// la capture sait ainsi lui donner le focus.
pub const ID_BLOC_EN_MAIN: &str = "bloc-en-main";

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
    let aide = Aide {
        nuancier: &e.nuancier,
        vise: e.bloc_vise.as_deref(),
    };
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
        let aide = Aide {
            nuancier: &e.nuancier,
            vise: e.bloc_vise.as_deref(),
        };
        if champ(ui, p, &mut v, aide) {
            e.atelier.params.poser(p.nom, v);
        } else {
            // Il ne peut pas se produire tant que le test de couverture
            // passe ; s'il se produit quand même, il se VOIT.
            ui.colored_label(pa.erreur, format!("saisie non dessinable : {}", p.nom));
        }
    }

    if d.cout.forme {
        volume(ui, e);
    }

    // ── les réglages qui ne sont pas des paramètres d'opération
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.checkbox(&mut e.compter, "compter les blocs")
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
    let pret = !notes.iter().any(|n| n.bloque()) && e.editable && !e.occupe;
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
    etiquette(ui, &p, "FORME");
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
            ui.checkbox(renversee, "pointe en bas");
        }
        Volume::Murs { epaisseur } | Volume::Faces { epaisseur } => {
            ui.add(egui::Slider::new(epaisseur, 1.0..=32.0).text("épaisseur"));
        }
    }
    if !matches!(e.volume, Volume::Aucun) {
        let mut creux = e.creux.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut creux, "creuse").changed() {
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
        (Saisie::Vecteur, Valeur::Vecteur(d)) => {
            ui.horizontal(|ui| {
                for (k, axe) in ["x", "y", "z"].iter().enumerate() {
                    ui.label(*axe);
                    ui.add(egui::DragValue::new(&mut d[k]).speed(1.0));
                }
            });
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
            egui::ComboBox::from_id_salt(p.nom)
                .selected_text(nom_transfo(*t))
                .show_ui(ui, |ui| {
                    ui.selectable_value(t, None, nom_transfo(None));
                    for cand in tf_blocks::transfo::TOUTES {
                        ui.selectable_value(t, Some(cand), nom_transfo(Some(cand)));
                    }
                });
            true
        }
        // Un mélange est une LISTE : une case de texte y perdrait les poids,
        // ce qui est très exactement la faute d'`ExeWorldEdit`.
        (Saisie::Melange, Valeur::Melange(entrees)) => {
            let mut retirer = None;
            for (i, (poids, bloc)) in entrees.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(poids).speed(1.0).range(0..=1000));
                    if ui.small_button("×").clicked() {
                        retirer = Some(i);
                    }
                });
                let id = ui.make_persistent_id(("melange", p.nom, i));
                champ_de_bloc(ui, id, bloc, aide, ui.available_width());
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
    let r = ui.add(
        egui::TextEdit::singleline(s)
            .id(id)
            .desired_width(largeur)
            .hint_text("stone, minecraft:oak_stairs[facing=east]…"),
    );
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
            if props.is_empty() {
                ui.label(
                    RichText::new("aucun bloc connu ne répond")
                        .small()
                        .color(p.texte_3),
                );
            }
            for c in props {
                ui.horizontal(|ui| {
                    if ui.selectable_label(false, &c.affiche).clicked() {
                        pris = Some(c.affiche.clone());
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
fn accueil(ctx: &egui::Context, a: &mut crate::accueil::Accueil) {
    let p = habit::palette_de(ctx);
    let mut ouvert = a.ouvert;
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
                        etiquette(ui, &p, "RÉCENTS");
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
                            RichText::new(
                                "Aucune save trouvée dans une installation de Minecraft. \
                                 Coller le chemin d'un monde ci-dessous, ou glisser son \
                                 dossier sur la fenêtre.",
                            )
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
