//! **Les fenêtres de l'interface et leur disposition** — les *windows*
//! d'Axiom. Chaque morceau de l'interface est une FENÊTRE : on la déplace par
//! son onglet, on la regroupe avec d'autres, on la fait flotter au-dessus de
//! la vue, on la ferme et on la rouvre (menu Fenêtre). Et **chaque mode a sa
//! disposition** : le Monde range ses peintres et sa palette là où le Dessin
//! range ses niveaux et son navigateur.
//!
//! Pur : l'arbre se décide ici, par les fonctions d'`egui_dock`, et se teste
//! sans écran ; l'interface ne fait que le montrer. Le fichier qui la garde
//! d'une séance à l'autre se relit au moindre doute comme s'il n'existait
//! pas (`decoder`) : une disposition fausse coûterait une interface où l'on
//! ne retrouve rien, la disposition par défaut ne coûte rien.
//!
//! Les VUES y sont des fenêtres comme les autres — plusieurs à la fois, côte
//! à côte —, à deux règles près : la principale ne se ferme pas et ne flotte
//! pas, et l'ensemble des vues est celui qu'`Etat` tient (`accorder_vues`) —
//! chaque mode les range à sa façon, mais ce sont les mêmes.

use egui_dock::{
    DockState, Node, NodeIndex, SurfaceIndex, TabContextMenuTranslations, TabIndex, Translations,
    WindowTranslations,
};
use serde::{Deserialize, Serialize};
use tf_render::controles::Mode;

/// Le numéro de la vue principale : elle ne se ferme pas, et ne quitte pas
/// la fenêtre de l'application.
pub const VUE_PRINCIPALE: u32 = 0;

/// **Une fenêtre de l'interface.**
///
/// Les noms écrits dans le fichier sont posés À LA MAIN (`rename`) : le nom
/// d'une variante Rust n'est pas un format de fichier, et renommer l'une
/// ferait oublier sa place à toutes les dispositions gardées.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fenetre {
    /// Une vue du monde ; la `VUE_PRINCIPALE` est toujours là.
    #[serde(rename = "vue")]
    Vue(u32),
    /// Les outils du mode, en grille d'icônes.
    #[serde(rename = "outils")]
    Outils,
    /// Les réglages de l'outil en main (*Tool Options*).
    #[serde(rename = "options")]
    Options,
    /// Le bloc sous la souris (*Target Info*).
    #[serde(rename = "sous-le-curseur")]
    SousLeCurseur,
    /// L'élément typé choisi — les propriétés d'instance de Revit.
    #[serde(rename = "element")]
    Element,
    #[serde(rename = "selection")]
    Selection,
    /// Les opérations de masse du catalogue — WorldEdit.
    #[serde(rename = "operation")]
    Operation,
    #[serde(rename = "historique")]
    Historique,
    /// Les blocs qu'on garde sous la main : récents, favoris, palettes.
    #[serde(rename = "palette")]
    Palette,
    /// Tous les blocs du pack, cherchés par leur nom (*Inventory*).
    #[serde(rename = "catalogue")]
    Catalogue,
    /// Le bloc en main, et ses propriétés (*Active Block*).
    #[serde(rename = "bloc-actif")]
    BlocActif,
    /// Ce que le presse-papiers tient, et comment il se pose (*Clipboard*).
    #[serde(rename = "presse-papiers")]
    PressePapiers,
    #[serde(rename = "niveaux")]
    Niveaux,
    /// Le navigateur de projet de Revit.
    #[serde(rename = "projet")]
    Projet,
    /// Les plans rangés (*Blueprint Browser*).
    #[serde(rename = "bibliotheque")]
    Bibliotheque,
    #[serde(rename = "echanges")]
    Echanges,
    #[serde(rename = "nomenclature")]
    Nomenclature,
}

impl Fenetre {
    /// **Toutes les fenêtres qui ne sont pas des vues**, dans l'ordre du menu
    /// Fenêtre. Le `match` de `nom` est exhaustif et un test exige que la
    /// liste les porte toutes, une fois chacune.
    pub const PANNEAUX: [Fenetre; 16] = [
        Fenetre::Outils,
        Fenetre::Options,
        Fenetre::SousLeCurseur,
        Fenetre::Element,
        Fenetre::Selection,
        Fenetre::Operation,
        Fenetre::Historique,
        Fenetre::Palette,
        Fenetre::Catalogue,
        Fenetre::BlocActif,
        Fenetre::PressePapiers,
        Fenetre::Niveaux,
        Fenetre::Projet,
        Fenetre::Bibliotheque,
        Fenetre::Echanges,
        Fenetre::Nomenclature,
    ];

    /// Le nom de la fenêtre, tel que son onglet et le menu l'écrivent. Celui
    /// d'une vue vient de l'état, qui seul connaît son nom.
    pub fn nom(self) -> &'static str {
        match self {
            Fenetre::Vue(VUE_PRINCIPALE) => "Vue principale",
            Fenetre::Vue(_) => "Vue",
            Fenetre::Outils => "Outils",
            Fenetre::Options => "Options de l'outil",
            Fenetre::SousLeCurseur => "Sous le curseur",
            Fenetre::Element => "Élément",
            Fenetre::Selection => "Sélection",
            Fenetre::Operation => "Opération",
            Fenetre::Historique => "Historique",
            Fenetre::Palette => "Palette",
            Fenetre::Catalogue => "Catalogue",
            Fenetre::BlocActif => "Bloc actif",
            Fenetre::PressePapiers => "Presse-papiers",
            Fenetre::Niveaux => "Niveaux",
            Fenetre::Projet => "Projet",
            Fenetre::Bibliotheque => "Bibliothèque",
            Fenetre::Echanges => "Échanges",
            Fenetre::Nomenclature => "Nomenclature",
        }
    }

    /// **La fenêtre a-t-elle un sens dans ce mode ?** Les opérations de
    /// masse et la bibliothèque de plans sont au MONDE (WorldEdit, Axiom) ;
    /// les niveaux et le navigateur de projet au DESSIN (Revit). Le reste
    /// sert les deux. Une fenêtre qui n'a pas de sens dans un mode n'y entre
    /// pas, même par un fichier de disposition qui l'y mettrait.
    pub fn permise(self, m: Mode) -> bool {
        match self {
            Fenetre::Operation | Fenetre::Bibliotheque => m == Mode::Edition,
            Fenetre::Niveaux | Fenetre::Projet => m == Mode::Conception,
            _ => true,
        }
    }

    pub fn est_une_vue(self) -> bool {
        matches!(self, Fenetre::Vue(_))
    }
}

/// Les libellés qu'`egui_dock` écrit lui-même, en français. Ils voyagent
/// DANS l'arbre ; `assainir` les repose sur ce qu'un fichier rapporte.
fn en_francais() -> Translations {
    Translations {
        tab_context_menu: TabContextMenuTranslations {
            close_button: "Fermer".into(),
            eject_button: "Faire flotter".into(),
        },
        window: WindowTranslations {
            close_button_tooltip: "Cette fenêtre porte la vue principale, qui ne se ferme pas."
                .into(),
        },
    }
}

/// **La disposition par défaut d'un mode** — celle d'Axiom : les outils et
/// leurs réglages à GAUCHE, la vue au milieu, à DROITE ce qu'on consulte
/// (le bloc visé, le presse-papiers, la palette, le bloc en main,
/// l'historique). Le Dessin y range ses niveaux et son navigateur.
///
/// **La fraction d'une coupe est la part du nœud de GAUCHE (ou du HAUT)**,
/// quel que soit celui qui est neuf : `split_right` et `split_below` la
/// laissent à l'ancien, `split_left` la donne au NOUVEAU — ce que la
/// documentation d'egui_dock ne dit pas. Lue à l'envers, la colonne des
/// outils prenait quatre cinquièmes de l'écran : la première capture l'a
/// montré.
pub fn defaut(m: Mode) -> DockState<Fenetre> {
    use Fenetre::*;
    let mut d = DockState::new(vec![Vue(VUE_PRINCIPALE)]);
    d.translations = en_francais();
    let t = d.main_surface_mut();
    // La colonne de gauche prend un cinquième de la largeur, celle de droite
    // un quart de ce qui reste : sur 1 400 points, 280 et 336 — la vue en
    // garde 784.
    let [vue, gauche] = t.split_left(NodeIndex::root(), 0.20, vec![Outils]);
    match m {
        Mode::Edition => {
            let [_, haut] = t.split_right(vue, 0.70, vec![SousLeCurseur, PressePapiers]);
            // La grille des outils ne demande que ses rangées : le reste va
            // aux réglages, qui sont longs.
            t.split_below(gauche, 0.32, vec![Options, Operation]);
            // 18 / 30 / 24 / 28 % de la colonne, de haut en bas.
            let [_, palette] = t.split_below(haut, 0.18, vec![Palette, Catalogue]);
            let [_, bloc] = t.split_below(palette, 0.366, vec![BlocActif]);
            t.split_below(
                bloc,
                0.46,
                vec![Historique, Selection, Bibliotheque, Echanges, Nomenclature],
            );
        }
        Mode::Conception => {
            let [_, haut] = t.split_right(vue, 0.70, vec![SousLeCurseur, Element]);
            t.split_below(gauche, 0.26, vec![Options]);
            // 24 / 28 / 24 / 24 %.
            let [_, niveaux] = t.split_below(haut, 0.24, vec![Niveaux, Projet]);
            let [_, palette] = t.split_below(niveaux, 0.37, vec![Palette, BlocActif, Catalogue]);
            t.split_below(
                palette,
                0.50,
                vec![Historique, Selection, Echanges, Nomenclature, PressePapiers],
            );
        }
    }
    d
}

/// Où est l'onglet de `f`, et est-ce l'onglet AFFICHÉ de sa feuille.
fn trouver(d: &DockState<Fenetre>, f: Fenetre) -> Option<(SurfaceIndex, NodeIndex, TabIndex)> {
    d.find_tab(&f)
}

fn affiche(d: &DockState<Fenetre>, (s, n, t): (SurfaceIndex, NodeIndex, TabIndex)) -> bool {
    matches!(&d[s][n], Node::Leaf { active, .. } if *active == t)
}

/// Les voisines de `f` dans la disposition par défaut d'un mode : les
/// fenêtres de sa feuille, dans l'ordre.
fn voisines_par_defaut(m: Mode, f: Fenetre) -> Vec<Fenetre> {
    let d = defaut(m);
    let Some((s, n, _)) = trouver(&d, f) else {
        return Vec::new();
    };
    match &d[s][n] {
        Node::Leaf { tabs, .. } => tabs.iter().copied().filter(|t| *t != f).collect(),
        _ => Vec::new(),
    }
}

/// **Met `f` dans la feuille où elle a le plus de chances d'être cherchée** :
/// celle de ses voisines par défaut dans ce mode, puis dans l'autre — une
/// fenêtre du Dessin qu'on ouvre au Monde va là où le Dessin la range — ;
/// sinon la dernière feuille qui ne porte pas de vue ; sinon elle FLOTTE.
fn inserer(d: &mut DockState<Fenetre>, m: Mode, f: Fenetre) {
    let autre = match m {
        Mode::Edition => Mode::Conception,
        Mode::Conception => Mode::Edition,
    };
    let mut candidates = voisines_par_defaut(m, f);
    candidates.extend(voisines_par_defaut(autre, f));
    for c in candidates {
        if let Some((s, n, _)) = trouver(d, c) {
            if let Node::Leaf { tabs, active, .. } = &mut d[s][n] {
                tabs.push(f);
                *active = TabIndex(tabs.len() - 1);
                return;
            }
        }
    }
    let main = SurfaceIndex::main();
    let derniere = d[main].iter().enumerate().rev().find_map(|(i, n)| match n {
        Node::Leaf { tabs, .. } if !tabs.iter().any(|t| t.est_une_vue()) => Some(NodeIndex(i)),
        _ => None,
    });
    match derniere {
        Some(n) => {
            if let Node::Leaf { tabs, active, .. } = &mut d[main][n] {
                tabs.push(f);
                *active = TabIndex(tabs.len() - 1);
            }
        }
        None => {
            d.add_window(vec![f]);
        }
    }
}

/// **Place une vue qui manque** : à droite de la vue principale, la moitié
/// de sa place — deux vues se voient ensemble, c'est pour ça qu'on en ouvre
/// une seconde.
fn placer_vue(d: &mut DockState<Fenetre>, id: u32) {
    let v = Fenetre::Vue(id);
    match d.find_main_surface_tab(&Fenetre::Vue(VUE_PRINCIPALE)) {
        Some((n, _)) => {
            d.main_surface_mut().split_right(n, 0.5, vec![v]);
        }
        None => d.push_to_first_leaf(v),
    }
}

/// Retire toutes les occurrences qui ne passent pas `garder`, une à une par
/// `remove_tab` — qui replie les sous-arbres comme il faut, là où
/// `retain_tabs` ne remonte que d'un niveau.
fn retirer_si(d: &mut DockState<Fenetre>, mut retirer: impl FnMut(SurfaceIndex, Fenetre) -> bool) {
    loop {
        let cible = d
            .iter_all_tabs()
            .find(|((s, _), t)| retirer(*s, **t))
            .map(|((s, n), t)| (s, n, *t));
        let Some((s, n, t)) = cible else { return };
        let Some(i) = d[s][n].tabs().and_then(|v| v.iter().position(|x| *x == t)) else {
            return;
        };
        d.remove_tab((s, n, TabIndex(i)));
    }
}

/// **Rend un arbre venu du disque à ce qu'on sait tenir** — ou `false` s'il
/// n'en reste rien d'utilisable. Ce qui ne sert pas dans ce mode part ; une
/// fenêtre en double ne garde que sa première place ; une vue qui flotte
/// (l'interface ne le permet pas, un fichier le pourrait) retourne parmi
/// les autres ; les libellés reprennent le français.
fn assainir(d: &mut DockState<Fenetre>, m: Mode) -> bool {
    d.translations = en_francais();
    let mut vues_a_replacer = Vec::new();
    let mut vues = std::collections::HashSet::new();
    loop {
        // Un passage : la PREMIÈRE faute trouvée part, et l'on recommence —
        // retirer change les indices.
        let mut vus = std::collections::HashSet::new();
        let faute = d.iter_all_tabs().find_map(|((s, n), t)| {
            let double = !vus.insert(*t);
            let flottante = t.est_une_vue() && s != SurfaceIndex::main();
            (double || flottante || !t.permise(m)).then_some((s, n, *t, flottante && !double))
        });
        let Some((s, n, t, replacer)) = faute else {
            break;
        };
        if replacer {
            if let Fenetre::Vue(i) = t {
                vues_a_replacer.push(i);
            }
        }
        let Some(i) = d[s][n].tabs().and_then(|v| v.iter().position(|x| *x == t)) else {
            return false;
        };
        d.remove_tab((s, n, TabIndex(i)));
    }
    for i in vues_a_replacer {
        if vues.insert(i) && d.find_tab(&Fenetre::Vue(i)).is_none() {
            placer_vue(d, i);
        }
    }
    d.find_main_surface_tab(&Fenetre::Vue(VUE_PRINCIPALE))
        .is_some()
}

/// **Des rectangles FINIS dans tout l'arbre.** Un nœud qu'aucune image n'a
/// encore posé garde `Rect::NOTHING` — des infinis —, que JSON écrit `null`
/// et ne sait pas relire : une disposition fraîche s'encodait en un fichier
/// que son propre décodeur refusait, attrapé par le test. Ces rectangles se
/// recalculent à chaque image ; zéro ne perd rien.
fn rects_finis(d: &mut DockState<Fenetre>) {
    let fini = |r: &mut egui::Rect| {
        if !r.is_finite() {
            *r = egui::Rect::ZERO;
        }
    };
    for s in d.iter_surfaces_mut() {
        let Some(t) = s.node_tree_mut() else { continue };
        for n in t.iter_mut() {
            match n {
                Node::Leaf { rect, viewport, .. } => {
                    fini(rect);
                    fini(viewport);
                }
                Node::Vertical { rect, .. } | Node::Horizontal { rect, .. } => fini(rect),
                Node::Empty => {}
            }
        }
    }
}

/// **Les deux dispositions, une par mode.**
#[derive(Clone, Debug)]
pub struct Disposition {
    monde: DockState<Fenetre>,
    dessin: DockState<Fenetre>,
}

impl Default for Disposition {
    fn default() -> Disposition {
        Disposition::par_defaut()
    }
}

/// Ce que le fichier porte : un en-tête, les deux arbres, et le nom de
/// chaque vue — l'arbre ne connaît que des numéros.
#[derive(Serialize, Deserialize)]
struct Fichier {
    format: String,
    version: u32,
    monde: DockState<Fenetre>,
    dessin: DockState<Fenetre>,
    #[serde(default)]
    vues: Vec<(u32, String)>,
}

/// Le fichier de la disposition, à côté des blocs récents et des séances :
/// `<données>/titiforge/disposition.json`. Une disposition par UTILISATEUR,
/// pas par monde : c'est la main de quelqu'un, pas une propriété d'une save.
pub fn fichier(seances: &std::path::Path) -> Option<std::path::PathBuf> {
    Some(seances.parent()?.join("disposition.json"))
}

/// L'en-tête du fichier, et sa version : un fichier d'une version plus
/// récente est refusé entier, jamais lu à moitié.
pub const FORMAT: &str = "titiforge-disposition";
pub const VERSION: u32 = 1;

/// Le nom d'une vue ne dépasse pas ce que son onglet montre.
pub const NOM_DE_VUE_MAX: usize = 40;

impl Disposition {
    pub fn par_defaut() -> Disposition {
        Disposition {
            monde: defaut(Mode::Edition),
            dessin: defaut(Mode::Conception),
        }
    }

    pub fn du_mode(&self, m: Mode) -> &DockState<Fenetre> {
        match m {
            Mode::Edition => &self.monde,
            Mode::Conception => &self.dessin,
        }
    }

    pub fn du_mode_mut(&mut self, m: Mode) -> &mut DockState<Fenetre> {
        match m {
            Mode::Edition => &mut self.monde,
            Mode::Conception => &mut self.dessin,
        }
    }

    /// La fenêtre est-elle dans la disposition — affichée ou derrière un
    /// autre onglet de sa feuille ?
    pub fn ouverte(&self, m: Mode, f: Fenetre) -> bool {
        trouver(self.du_mode(m), f).is_some()
    }

    /// **La fenêtre se DESSINE-t-elle ?** Ouverte, et l'onglet affiché de sa
    /// feuille : egui_dock ne dessine que celui-là.
    pub fn visible(&self, m: Mode, f: Fenetre) -> bool {
        let d = self.du_mode(m);
        trouver(d, f).is_some_and(|i| affiche(d, i))
    }

    /// **Montre une fenêtre** : rouverte si on l'avait fermée, à la place où
    /// on la cherche (`inserer`), puis mise DEVANT les autres onglets de sa
    /// feuille. C'est ce que font le menu Fenêtre et tout ce qui demande à
    /// voir une fenêtre (Ctrl+P, le navigateur, un élément choisi). Une
    /// fenêtre qui n'a pas de sens dans ce mode ne s'ouvre pas.
    pub fn montrer(&mut self, m: Mode, f: Fenetre) {
        if !f.permise(m) {
            return;
        }
        let d = self.du_mode_mut(m);
        if trouver(d, f).is_none() {
            inserer(d, m, f);
        }
        if let Some((s, n, t)) = trouver(d, f) {
            d.set_active_tab((s, n, t));
            d.set_focused_node_and_surface((s, n));
        }
    }

    /// **Ferme une fenêtre** — jamais la vue principale. Rend si elle l'était.
    pub fn fermer(&mut self, m: Mode, f: Fenetre) -> bool {
        if f == Fenetre::Vue(VUE_PRINCIPALE) {
            return false;
        }
        let d = self.du_mode_mut(m);
        let Some(i) = trouver(d, f) else {
            return false;
        };
        d.remove_tab(i).is_some()
    }

    /// Le menu Fenêtre : ouverte, elle se ferme ; fermée, elle se montre.
    pub fn basculer(&mut self, m: Mode, f: Fenetre) {
        if !self.fermer(m, f) {
            self.montrer(m, f);
        }
    }

    /// **Remet le mode à sa disposition par défaut.** Les vues ouvertes en
    /// plus de la principale reviennent à droite d'elle à la prochaine image
    /// (`accorder_vues`) : réinitialiser range, il ne ferme rien.
    pub fn reinitialiser(&mut self, m: Mode) {
        *self.du_mode_mut(m) = defaut(m);
    }

    /// Les vues rangées dans ce mode, dans l'ordre de l'arbre.
    pub fn vues(&self, m: Mode) -> Vec<u32> {
        self.du_mode(m)
            .iter_all_tabs()
            .filter_map(|(_, t)| match t {
                Fenetre::Vue(i) => Some(*i),
                _ => None,
            })
            .collect()
    }

    /// **Les vues de l'arbre suivent celles qui existent** — `ids`, celles
    /// que l'état tient dans la fenêtre de l'application : une vue fermée
    /// quitte les deux dispositions, une vue neuve entre dans les deux, à
    /// droite de la principale. La principale est toujours là.
    pub fn accorder_vues(&mut self, ids: &[u32]) {
        for m in [Mode::Edition, Mode::Conception] {
            let d = self.du_mode_mut(m);
            retirer_si(d, |_, t| match t {
                Fenetre::Vue(i) => i != VUE_PRINCIPALE && !ids.contains(&i),
                _ => false,
            });
            for &i in ids {
                if d.find_tab(&Fenetre::Vue(i)).is_none() {
                    placer_vue(d, i);
                }
            }
        }
    }

    /// **Le texte du fichier**, avec le nom de chaque vue.
    pub fn encoder(&self, vues: &[(u32, String)]) -> String {
        let (mut monde, mut dessin) = (self.monde.clone(), self.dessin.clone());
        rects_finis(&mut monde);
        rects_finis(&mut dessin);
        let f = Fichier {
            format: FORMAT.into(),
            version: VERSION,
            monde,
            dessin,
            vues: vues.to_vec(),
        };
        serde_json::to_string(&f).unwrap_or_default()
    }

    /// **Relit un fichier de disposition** — `None` au moindre doute : un
    /// autre format, une version plus récente, un arbre qu'on ne sait pas
    /// tenir, un nom de vue vide ou en double. Un mode dont l'arbre a perdu
    /// la vue principale repart de sa disposition par défaut ; l'autre garde
    /// la sienne.
    pub fn decoder(texte: &str) -> Option<(Disposition, Vec<(u32, String)>)> {
        let f: Fichier = serde_json::from_str(texte).ok()?;
        if f.format != FORMAT || f.version != VERSION {
            return None;
        }
        let mut ids = std::collections::HashSet::new();
        for (i, nom) in &f.vues {
            let n = nom.trim();
            if n.is_empty() || n.chars().count() > NOM_DE_VUE_MAX || !ids.insert(*i) {
                return None;
            }
        }
        let mut d = Disposition {
            monde: f.monde,
            dessin: f.dessin,
        };
        for m in [Mode::Edition, Mode::Conception] {
            if !assainir(d.du_mode_mut(m), m) {
                *d.du_mode_mut(m) = defaut(m);
            }
        }
        Some((d, f.vues))
    }
}
