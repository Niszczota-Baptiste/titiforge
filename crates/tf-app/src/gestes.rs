//! **Les gestes d'Axiom, de Revit et de SketchUp — en types purs.**
//!
//! Ce qui suit DÉCIDE et ne dessine rien : comment une sélection neuve se
//! combine à l'ancienne, ce qu'un pinceau retient, où tombe le point suivant
//! d'un mur, quel bloc la barre met en main, ce qu'une touche veut dire.
//! `etat.rs` s'en sert, `interface.rs` le lit, `coque.rs` traduit le clavier
//! de winit en [`Touche`] — et rien de tout ça ne demande une fenêtre pour se
//! vérifier.
//!
//! ## La table des raccourcis est UNIQUE
//!
//! `ExeWorldEdit` a payé deux fois le piège des constantes indépendantes :
//! les lettres des outils dans une table, les combinaisons dans une autre, et
//! rien qui empêchait deux actions de partager une touche. Ici le clavier, le
//! menu et l'aide lisent tous [`RACCOURCIS`], et un test refuse deux entrées
//! sur la même touche.

use std::sync::Arc;

use tf_ops::ensemble::{Arete, Ensemble, PLAFOND_OCTETS};
use tf_ops::trace::{Pointe, Trait, RAYON_MAX};
use tf_world::coords::BBox;

// ── la combinaison des sélections ───────────────────────────────────────────

/// **Comment une sélection neuve se combine à celle qui existe.**
///
/// **Ctrl ajoute, le bouton droit retire** — la règle de Revit et de
/// SketchUp, et pas celle de Photoshop (Maj ajoute) : ici Maj fait DESCENDRE
/// la caméra, comme dans le jeu. Un Maj + clic plongerait la vue pendant le
/// geste, et la case visée filerait sous le curseur avant le clic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Combinaison {
    /// La neuve remplace l'ancienne : un clic sans modificateur.
    #[default]
    Remplacer,
    /// Ctrl : la neuve s'AJOUTE.
    Ajouter,
    /// Le bouton droit : la neuve se RETIRE de l'ancienne.
    Retirer,
}

impl Combinaison {
    /// Retirer l'emporte sur ajouter : un clic droit avec Ctrl tenu retire,
    /// parce que le bouton dit plus fort ce qu'on veut que le doigt qui
    /// traîne sur Ctrl.
    pub fn depuis(ajouter: bool, retirer: bool) -> Combinaison {
        if retirer {
            Combinaison::Retirer
        } else if ajouter {
            Combinaison::Ajouter
        } else {
            Combinaison::Remplacer
        }
    }

    /// Combine. `avant` est ce que la sélection porte déjà, en cases.
    ///
    /// Rend `None` quand rien ne reste : une sélection vide n'est pas une
    /// sélection, et la garder ferait griser « Appliquer » sans dire pourquoi.
    pub fn appliquer(self, avant: Option<&Ensemble>, neuf: Ensemble) -> Option<Ensemble> {
        let out = match (self, avant) {
            (Combinaison::Remplacer, _) | (Combinaison::Ajouter, None) => neuf,
            (Combinaison::Ajouter, Some(a)) => {
                let mut e = a.clone();
                e.unir(&neuf);
                e
            }
            // Retirer de rien laisse rien.
            (Combinaison::Retirer, None) => return None,
            (Combinaison::Retirer, Some(a)) => {
                let mut e = a.clone();
                e.retrancher(&neuf);
                e
            }
        };
        (!out.is_empty()).then_some(out)
    }

    pub const fn nom(self) -> &'static str {
        match self {
            Combinaison::Remplacer => "remplacer",
            Combinaison::Ajouter => "ajouter",
            Combinaison::Retirer => "retirer",
        }
    }
}

/// **Une boîte, en cases** — ce qu'une combinaison prend comme « avant »
/// quand la sélection est encore une boîte. `None` quand l'ensemble passerait
/// le plafond commun : une boîte qui couvre une région entière ne se
/// matérialise pas pour lui ajouter trois blocs.
pub fn boite_en_cases(b: &BBox) -> Option<Ensemble> {
    (Ensemble::octets_d_une_boite(b) <= PLAFOND_OCTETS as u128).then(|| Ensemble::depuis_boite(b))
}

// ── les outils de sélection ─────────────────────────────────────────────────

/// **Ce que gauche et droit font en Édition.** La boîte de WorldEdit reste
/// le défaut ; la baguette et le pinceau sont ceux d'Axiom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutilSelection {
    /// Deux coins, comme WorldEdit.
    #[default]
    Boite,
    /// Ce qui est RELIÉ au bloc cliqué.
    Baguette,
    /// Les cases sous un pinceau qu'on promène.
    Pinceau,
}

impl OutilSelection {
    pub const TOUS: [OutilSelection; 3] = [
        OutilSelection::Boite,
        OutilSelection::Baguette,
        OutilSelection::Pinceau,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            OutilSelection::Boite => "Boîte",
            OutilSelection::Baguette => "Baguette magique",
            OutilSelection::Pinceau => "Pinceau de sélection",
        }
    }

    /// Ce que la barre d'état annonce — les DEUX boutons, toujours.
    pub const fn legende(self) -> &'static str {
        match self {
            OutilSelection::Boite => "gauche : coin 1 · droit : coin 2",
            OutilSelection::Baguette => {
                "gauche : ce qui est relié · Ctrl + gauche : l'ajouter · droit : le retirer"
            }
            OutilSelection::Pinceau => {
                "gauche : peindre la sélection · Ctrl : toujours ajouter · droit : l'effacer"
            }
        }
    }
}

// ── le pinceau ──────────────────────────────────────────────────────────────

/// Les réglages d'un pinceau — celui de la sélection et celui qui peint, les
/// mêmes : deux réglages de rayon finiraient par ne pas dire la même chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pinceau {
    /// Rayon EFFECTIF `r + ½` : un rayon de 2 fait cinq blocs de large.
    pub rayon: u32,
    pub pointe: Pointe,
}

impl Default for Pinceau {
    fn default() -> Self {
        Pinceau {
            rayon: 2,
            pointe: Pointe::Sphere,
        }
    }
}

/// Le rayon le plus grand que l'interface propose. Le moteur serre à
/// [`RAYON_MAX`] ; au-delà de seize, une empreinte fait déjà trente-trois
/// blocs de large et le trait se lit mal.
pub const RAYON_PROPOSE: u32 = 16;
const _: () = assert!(RAYON_PROPOSE <= RAYON_MAX);

/// Ce qu'un trait fera quand on le lâchera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum But {
    /// Il devient (ou modifie) la sélection.
    Selection(Combinaison),
    /// Il PEINT : la matière de ce qui est bâti change, l'air reste de l'air.
    Peinture { bloc: String },
}

/// Les arêtes au-delà desquelles l'APERÇU d'un trait se rabat sur sa boîte.
/// Un aperçu se paie à chaque image : vingt mille segments, c'est déjà
/// 640 ko de sommets envoyés par image.
pub const ARETES_APERCU: usize = 20_000;

/// **Un trait de pinceau en cours** : le trait du moteur, ce qu'on en fera,
/// et son aperçu — refait seulement quand le trait a GRANDI.
#[derive(Debug, Clone)]
pub struct TraitEnCours {
    pub trait_: Trait,
    pub but: But,
    /// Le bouton qui l'a commencé : c'est son relâchement qui le finit, pas
    /// celui de l'autre.
    pub droit: bool,
    /// `(cases au moment du calcul, arêtes)` ; arêtes `None` = trop
    /// détaillé, on dessine la boîte.
    pub apercu: Option<(u64, Option<Arc<Vec<Arete>>>)>,
}

impl TraitEnCours {
    pub fn new(p: Pinceau, but: But, droit: bool) -> TraitEnCours {
        TraitEnCours {
            trait_: Trait::new(p.rayon, p.pointe),
            but,
            droit,
            apercu: None,
        }
    }

    /// Refait l'aperçu s'il a vieilli. Rend vrai quand il a changé.
    pub fn rafraichir_apercu(&mut self) -> bool {
        let n = self.trait_.cases().len();
        if self.apercu.as_ref().is_some_and(|(m, _)| *m == n) {
            return false;
        }
        let a = self.trait_.cases().aretes(ARETES_APERCU).map(Arc::new);
        self.apercu = Some((n, a));
        true
    }
}

// ── la polyligne : murs et dalles ───────────────────────────────────────────

/// Le seuil d'accrochage d'un segment à un axe : tan 22,5°, en millièmes.
/// En deçà de 22,5° d'un axe, le segment s'y couche — c'est la moitié de
/// l'angle entre un axe et la diagonale, donc personne ne vise une diagonale
/// en tombant dedans par hasard.
pub const TAN_22_5_MILLIEMES: i64 = 414;

/// **Le point qu'un clic poserait après `depuis`**, couché sur un axe s'il
/// en est assez proche — l'inférence d'axe de SketchUp, en entiers exacts.
pub fn contraindre(depuis: [i32; 2], vers: [i32; 2]) -> [i32; 2] {
    let dx = vers[0] as i64 - depuis[0] as i64;
    let dz = vers[1] as i64 - depuis[1] as i64;
    if dz.abs() * 1000 <= dx.abs() * TAN_22_5_MILLIEMES {
        [vers[0], depuis[1]]
    } else if dx.abs() * 1000 <= dz.abs() * TAN_22_5_MILLIEMES {
        [depuis[0], vers[1]]
    } else {
        vers
    }
}

/// **Le point à `longueur` blocs de `depuis`**, dans la direction de `vers`,
/// sur l'axe DOMINANT : la saisie chiffrée de Revit.
///
/// **La longueur compte les deux bouts** — c'est ce qu'on lit en jeu en
/// comptant les blocs d'un mur : un mur de 5 va de `x` à `x + 4`. Une saisie
/// qui compterait la distance entre centres ferait des murs d'un bloc trop
/// longs, ce qui se lit « la saisie se trompe d'un ».
///
/// `None` quand la direction est indécidable (le curseur sur le point même)
/// ou la longueur nulle. Une longueur de 1 rend `depuis` lui-même : un
/// segment d'un bloc est son propre point.
pub fn a_distance(depuis: [i32; 2], vers: [i32; 2], longueur: u32) -> Option<[i32; 2]> {
    if longueur == 0 {
        return None;
    }
    let dx = vers[0] as i64 - depuis[0] as i64;
    let dz = vers[1] as i64 - depuis[1] as i64;
    if dx == 0 && dz == 0 {
        return None;
    }
    let pas = longueur as i64 - 1;
    let serrer = |v: i64| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    Some(if dx.abs() >= dz.abs() {
        [serrer(depuis[0] as i64 + pas * dx.signum()), depuis[1]]
    } else {
        [depuis[0], serrer(depuis[1] as i64 + pas * dz.signum())]
    })
}

/// Les réglages du MUR — hauteur et épaisseur, comme le type de mur de Revit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageMur {
    pub hauteur: u32,
    pub epaisseur: u32,
}

impl Default for ReglageMur {
    fn default() -> Self {
        // Quatre de haut : un étage de Minecraft, plafond compris dans le
        // niveau du dessus.
        ReglageMur {
            hauteur: 4,
            epaisseur: 1,
        }
    }
}

/// Les réglages de la DALLE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageDalle {
    pub epaisseur: u32,
}

impl Default for ReglageDalle {
    fn default() -> Self {
        ReglageDalle { epaisseur: 1 }
    }
}

/// **Une polyligne en cours** — les points cliqués sur le niveau, en
/// colonnes `(x, z)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Polyligne {
    pub points: Vec<[i32; 2]>,
}

impl Polyligne {
    /// Où un clic sur `vise` tomberait : contraint par le dernier point.
    pub fn suivant(&self, vise: [i32; 2]) -> [i32; 2] {
        match self.points.last() {
            Some(&d) => contraindre(d, vise),
            None => vise,
        }
    }
}

/// Ce qu'un clic fait à une polyligne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clic {
    /// Un point de plus.
    Ajoute,
    /// Le clic retombe sur le PREMIER point d'un tracé d'au moins trois :
    /// la pièce se ferme, et le tracé part.
    Ferme,
    /// Le clic retombe sur le DERNIER point : le tracé part, ouvert. C'est
    /// le double-clic de SketchUp, sans dépendre d'un délai.
    Finit,
}

impl Polyligne {
    /// Pose le point (déjà contraint). Ne pose rien quand le tracé part.
    pub fn cliquer(&mut self, p: [i32; 2]) -> Clic {
        if self.points.len() >= 3 && self.points.first() == Some(&p) {
            return Clic::Ferme;
        }
        if self.points.last() == Some(&p) {
            return Clic::Finit;
        }
        self.points.push(p);
        Clic::Ajoute
    }
}

// ── les niveaux ─────────────────────────────────────────────────────────────

/// **Un niveau nommé**, à la Revit : une frontière de cases où l'on bâtit.
/// `y = 64` sépare la case 63 de la 64 — le mur du niveau commence en 64, sa
/// dalle a son dessus en 63.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Niveau {
    pub nom: String,
    pub y: i32,
}

/// La liste des niveaux, et celui où l'on travaille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Niveaux {
    pub liste: Vec<Niveau>,
    pub actif: usize,
    /// L'écart entre deux niveaux qu'« ajouter » propose.
    pub hauteur_d_etage: i32,
}

impl Default for Niveaux {
    fn default() -> Self {
        Niveaux {
            liste: vec![Niveau {
                nom: "Niveau 0".into(),
                y: 64,
            }],
            actif: 0,
            hauteur_d_etage: 5,
        }
    }
}

impl Niveaux {
    pub fn courant(&self) -> &Niveau {
        &self.liste[self.actif.min(self.liste.len() - 1)]
    }

    /// Un niveau de plus, un étage AU-DESSUS du plus haut — et il devient
    /// l'actif : on l'ajoute pour y bâtir.
    pub fn ajouter(&mut self, plafond: i32) -> usize {
        let haut = self.liste.iter().map(|n| n.y).max().unwrap_or(64);
        let y = haut.saturating_add(self.hauteur_d_etage).min(plafond);
        let n = self.liste.len();
        self.liste.push(Niveau {
            nom: format!("Niveau {n}"),
            y,
        });
        self.actif = n;
        n
    }

    /// Retire un niveau. Le dernier reste : on bâtit toujours SUR quelque
    /// chose.
    pub fn retirer(&mut self, i: usize) -> bool {
        if self.liste.len() <= 1 || i >= self.liste.len() {
            return false;
        }
        self.liste.remove(i);
        if self.actif >= self.liste.len() || self.actif > i {
            self.actif = self.actif.saturating_sub(1);
        }
        true
    }
}

// ── la barre de blocs ───────────────────────────────────────────────────────

/// **La barre de blocs**, celle de Minecraft et d'Axiom : neuf cases, une
/// active. La case active porte TOUJOURS le bloc en main — c'est
/// `Etat::retenir_en_main` qui tient l'égalité, dans un sens, et
/// `Etat::choisir_case` dans l'autre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Barre {
    pub cases: [String; 9],
    pub active: usize,
}

impl Default for Barre {
    fn default() -> Self {
        // Neuf matériaux de construction vanilla de 1.18 — ce qu'on prend
        // pour bâtir avant d'aller chercher plus loin.
        Barre {
            cases: [
                "minecraft:stone",
                "minecraft:stone_bricks",
                "minecraft:oak_planks",
                "minecraft:spruce_log",
                "minecraft:glass",
                "minecraft:white_concrete",
                "minecraft:smooth_stone",
                "minecraft:bricks",
                "minecraft:deepslate_tiles",
            ]
            .map(str::to_string),
            active: 0,
        }
    }
}

/// Le nom court d'un bloc pour une case de la barre : sans espace de noms
/// vanilla, sans état, soulignés en espaces. Un `minefield:*` GARDE son
/// espace de noms abrégé — il ne se confond jamais avec un vanilla.
pub fn nom_court(cle: &str) -> String {
    let sans_etat = cle.split(['[', '|']).next().unwrap_or(cle);
    let (ns, nom) = sans_etat
        .split_once(':')
        .unwrap_or(("minecraft", sans_etat));
    let nom = nom.replace('_', " ");
    if ns == "minecraft" {
        nom
    } else {
        format!("{}·{nom}", ns.chars().next().unwrap_or('?'))
    }
}

// ── la saisie chiffrée ──────────────────────────────────────────────────────

/// **Ce qu'on tape pendant un tracé** : une longueur en blocs, comme dans la
/// boîte de mesures de SketchUp. Des chiffres seulement — un bloc ne se
/// coupe pas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saisie {
    pub texte: String,
}

/// La longueur la plus grande qu'on accepte de taper : au-delà, c'est une
/// faute de frappe, et le moteur la refuserait de toute façon (`Refus`).
pub const SAISIE_MAX: u32 = 1 << 20;

impl Saisie {
    /// Un chiffre de plus. Refusé s'il ferait dépasser [`SAISIE_MAX`].
    pub fn chiffre(&mut self, c: u8) -> bool {
        if c > 9 {
            return false;
        }
        // Un zéro de tête se REMPLACE : sans ça, une touche 0 tenue
        // allongeait le texte sans fin pour une valeur qui reste nulle.
        let mut t = if self.texte == "0" {
            String::new()
        } else {
            self.texte.clone()
        };
        t.push(char::from(b'0' + c));
        match t.parse::<u32>() {
            Ok(v) if v <= SAISIE_MAX => {
                self.texte = t;
                true
            }
            _ => false,
        }
    }

    pub fn effacer(&mut self) -> bool {
        self.texte.pop().is_some()
    }

    pub fn valeur(&self) -> Option<u32> {
        self.texte.parse().ok().filter(|&v| v > 0)
    }

    pub fn vide(&self) -> bool {
        self.texte.is_empty()
    }
}

// ── le clavier ──────────────────────────────────────────────────────────────

/// **Une touche, telle que les gestes la comprennent.** La coque la traduit
/// depuis winit : les CHIFFRES par leur position physique (la rangée du haut
/// d'un clavier AZERTY donne « & é " » sans Maj, et la barre de Minecraft se
/// lit pourtant à la position), les LETTRES par ce qu'elles écrivent — Ctrl+Z
/// doit annuler sur un AZERTY, où la touche Z est à la place du W.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Touche {
    Chiffre(u8),
    Lettre(char),
    Entree,
    Retour,
    Suppr,
    Echap,
}

impl Touche {
    pub fn nom(self) -> String {
        match self {
            Touche::Chiffre(c) => c.to_string(),
            Touche::Lettre(c) => c.to_ascii_uppercase().to_string(),
            Touche::Entree => "Entrée".into(),
            Touche::Retour => "Retour arrière".into(),
            Touche::Suppr => "Suppr".into(),
            Touche::Echap => "Échap".into(),
        }
    }
}

/// Ce qu'une touche déclenche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Remplir la sélection du bloc en main — le Ctrl+F d'Axiom.
    Remplir,
    /// Vider la sélection : de l'air.
    Vider,
    Copier,
    /// Prendre l'outil « Coller » : le clic suivant pose.
    Coller,
    ToutDeselectionner,
    Annuler,
    Refaire,
    /// Abandonner le geste en cours.
    Abandonner,
    /// Finir le tracé en cours.
    Finir,
    /// Retirer le dernier point du tracé.
    RetirerPoint,
    /// Mettre en main la case `n` de la barre (0..9).
    Case(usize),
}

impl Action {
    /// **Ce qu'une touche tenue répète.** Annuler en rafale est un geste
    /// connu ; remplir en rafale enverrait dix fois la même opération, et
    /// une case de la barre tenue n'a rien à répéter.
    pub const fn se_repete(self) -> bool {
        matches!(
            self,
            Action::Annuler | Action::Refaire | Action::RetirerPoint
        )
    }
}

/// Une ligne de la table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Raccourci {
    pub touche: Touche,
    pub ctrl: bool,
    pub action: Action,
    /// Ce que le menu et l'aide affichent.
    pub texte: &'static str,
}

impl Raccourci {
    /// La combinaison, telle que le menu l'écrit : « Ctrl+F ».
    pub fn combinaison(&self) -> String {
        if self.ctrl {
            format!("Ctrl+{}", self.touche.nom())
        } else {
            self.touche.nom()
        }
    }
}

const fn r(touche: Touche, ctrl: bool, action: Action, texte: &'static str) -> Raccourci {
    Raccourci {
        touche,
        ctrl,
        action,
        texte,
    }
}

/// **LA table des raccourcis.** Le clavier, les menus et l'aide la lisent ;
/// personne n'en recopie une ligne.
pub const RACCOURCIS: [Raccourci; 19] = [
    r(
        Touche::Lettre('f'),
        true,
        Action::Remplir,
        "Remplir la sélection du bloc en main",
    ),
    r(Touche::Suppr, false, Action::Vider, "Vider la sélection"),
    r(
        Touche::Lettre('c'),
        true,
        Action::Copier,
        "Copier la sélection",
    ),
    r(
        Touche::Lettre('v'),
        true,
        Action::Coller,
        "Coller (prend l'outil)",
    ),
    r(
        Touche::Lettre('d'),
        true,
        Action::ToutDeselectionner,
        "Tout désélectionner",
    ),
    r(Touche::Lettre('z'), true, Action::Annuler, "Annuler"),
    r(Touche::Lettre('y'), true, Action::Refaire, "Refaire"),
    r(
        Touche::Echap,
        false,
        Action::Abandonner,
        "Abandonner le geste en cours",
    ),
    r(
        Touche::Entree,
        false,
        Action::Finir,
        "Finir le tracé, ou poser la longueur tapée",
    ),
    r(
        Touche::Retour,
        false,
        Action::RetirerPoint,
        "Retirer le dernier point du tracé",
    ),
    r(
        Touche::Chiffre(1),
        false,
        Action::Case(0),
        "Case 1 de la barre",
    ),
    r(
        Touche::Chiffre(2),
        false,
        Action::Case(1),
        "Case 2 de la barre",
    ),
    r(
        Touche::Chiffre(3),
        false,
        Action::Case(2),
        "Case 3 de la barre",
    ),
    r(
        Touche::Chiffre(4),
        false,
        Action::Case(3),
        "Case 4 de la barre",
    ),
    r(
        Touche::Chiffre(5),
        false,
        Action::Case(4),
        "Case 5 de la barre",
    ),
    r(
        Touche::Chiffre(6),
        false,
        Action::Case(5),
        "Case 6 de la barre",
    ),
    r(
        Touche::Chiffre(7),
        false,
        Action::Case(6),
        "Case 7 de la barre",
    ),
    r(
        Touche::Chiffre(8),
        false,
        Action::Case(7),
        "Case 8 de la barre",
    ),
    r(
        Touche::Chiffre(9),
        false,
        Action::Case(8),
        "Case 9 de la barre",
    ),
];

/// L'action d'une touche, s'il y en a une. **Les modificateurs ABSENTS
/// comptent autant que les présents** : « Z » ne doit pas répondre à Ctrl+Z,
/// sinon une annulation change d'outil au passage.
pub fn action(touche: Touche, ctrl: bool) -> Option<Action> {
    RACCOURCIS
        .iter()
        .find(|r| r.touche == touche && r.ctrl == ctrl)
        .map(|r| r.action)
}

/// Le raccourci d'une action — le premier de la table — pour l'écrire à
/// côté de son entrée de menu.
pub fn raccourci_de(a: Action) -> Option<&'static Raccourci> {
    RACCOURCIS.iter().find(|r| r.action == a)
}
