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
/// le défaut ; la baguette, le pinceau et le lasso sont ceux d'Axiom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutilSelection {
    /// Deux coins, comme WorldEdit.
    #[default]
    Boite,
    /// Ce qui est RELIÉ au bloc cliqué.
    Baguette,
    /// Les cases sous un pinceau qu'on promène.
    Pinceau,
    /// Un contour tracé À L'ÉCRAN, projeté sur les blocs qu'on voit — le
    /// lasso d'Axiom. Voir `lasso.rs`.
    Lasso,
}

impl OutilSelection {
    pub const TOUS: [OutilSelection; 4] = [
        OutilSelection::Boite,
        OutilSelection::Baguette,
        OutilSelection::Pinceau,
        OutilSelection::Lasso,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            OutilSelection::Boite => "Boîte",
            OutilSelection::Baguette => "Baguette magique",
            OutilSelection::Pinceau => "Pinceau de sélection",
            OutilSelection::Lasso => "Lasso",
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
            OutilSelection::Lasso => {
                "gauche : entourer ce qu'on voit · Ctrl + gauche : l'ajouter · droit : le retirer"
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
    /// Il SCULPTE : la FORME de ce qui est bâti change. `bloc` ne sert qu'à
    /// ajouter.
    Sculpture { geste: Sculpture, bloc: String },
}

/// **Ce qu'un trait de sculpture fait de la matière sous lui** — les
/// pinceaux de sculpture d'Axiom, chacun sur une opération du catalogue qui
/// accepte une FORME : le trait ne touche que ses cases, jamais sa boîte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sculpture {
    /// Remplit l'AIR sous le pinceau du bloc en main : la surface avance.
    Ajouter,
    /// Vide ce qui est bâti sous le pinceau : la surface recule.
    Creuser,
    /// Moyenne la hauteur du terrain sous le pinceau — le `//smooth` de
    /// WorldEdit, borné au trait.
    Lisser,
}

impl Sculpture {
    pub const TOUTES: [Sculpture; 3] = [Sculpture::Ajouter, Sculpture::Creuser, Sculpture::Lisser];

    pub const fn nom(self) -> &'static str {
        match self {
            Sculpture::Ajouter => "ajouter",
            Sculpture::Creuser => "creuser",
            Sculpture::Lisser => "lisser",
        }
    }

    /// L'opération du catalogue qui le fait. Creuser est une PEINTURE
    /// d'air : son masque laisse l'air où il est, donc le trait n'écrit que
    /// ce qu'il retire.
    pub const fn op(self) -> &'static str {
        match self {
            Sculpture::Ajouter => "ajouter",
            Sculpture::Creuser => "peindre",
            Sculpture::Lisser => "lisser",
        }
    }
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

// ── le rectangle ────────────────────────────────────────────────────────────

/// **Comment un mur ou une dalle se trace** : point par point, ou par deux
/// coins opposés — le rectangle de SketchUp, et la pièce de Revit. Une pièce
/// rectangulaire est le cas de TOUS les jours ; la cliquer en cinq points
/// (le cinquième pour fermer) est cinq occasions de rater un coin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeDeTrace {
    #[default]
    Polyligne,
    Rectangle,
}

impl ModeDeTrace {
    pub const TOUS: [ModeDeTrace; 2] = [ModeDeTrace::Polyligne, ModeDeTrace::Rectangle];

    pub const fn nom(self) -> &'static str {
        match self {
            ModeDeTrace::Polyligne => "Polyligne",
            ModeDeTrace::Rectangle => "Rectangle",
        }
    }

    pub const fn autre(self) -> ModeDeTrace {
        match self {
            ModeDeTrace::Polyligne => ModeDeTrace::Rectangle,
            ModeDeTrace::Rectangle => ModeDeTrace::Polyligne,
        }
    }
}

/// **Les sommets du rectangle de coins opposés `a` et `b`**, dans l'ordre du
/// tour, en partant de `a`.
///
/// **Un rectangle APLATI n'est pas un rectangle.** Quatre sommets dont deux
/// confondus feraient un mur qui repasse sur lui-même — deux fois les mêmes
/// cases, et un « fermé » qui relie un point à lui-même. Un rectangle d'une
/// case de large est donc un SEGMENT (deux points), et d'une case en tout un
/// POINT : un poteau, une dalle d'une case. Le tracé qui en sort est le même
/// que si on l'avait cliqué ainsi.
pub fn rectangle(a: [i32; 2], b: [i32; 2]) -> Vec<[i32; 2]> {
    if a == b {
        vec![a]
    } else if a[0] == b[0] || a[1] == b[1] {
        vec![a, b]
    } else {
        vec![a, [b[0], a[1]], b, [a[0], b[1]]]
    }
}

/// **Le coin opposé d'un rectangle TAPÉ** : `lx` blocs sur X et `lz` sur Z
/// depuis `a`, du côté que montre la souris (`vers`).
///
/// Les longueurs comptent les deux bouts, comme [`a_distance`] : une pièce
/// de 5 × 3 va de `x` à `x + 4` et de `z` à `z + 2`. Sur un axe où la souris
/// est exactement alignée, le rectangle part vers les coordonnées
/// CROISSANTES (l'est, le sud) plutôt que de refuser : la direction d'un
/// rectangle se lit sur deux axes, et l'un des deux suffit à la montrer.
/// `None` pour une longueur nulle.
pub fn coin_tape(a: [i32; 2], vers: [i32; 2], lx: u32, lz: u32) -> Option<[i32; 2]> {
    if lx == 0 || lz == 0 {
        return None;
    }
    let serrer = |v: i64| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let cote = |depart: i32, cible: i32, l: u32| {
        let sens = if cible < depart { -1 } else { 1 };
        serrer(depart as i64 + sens * (l as i64 - 1))
    };
    Some([cote(a[0], vers[0], lx), cote(a[1], vers[1], lz)])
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

/// **Ce qu'on tape pendant un geste** : une longueur en blocs, comme dans la
/// boîte de mesures de SketchUp — ou DEUX, séparées d'une virgule, pour un
/// rectangle (« 5,3 » : une pièce de 5 sur 3). Des chiffres seulement : un
/// bloc ne se coupe pas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saisie {
    pub texte: String,
}

/// La longueur la plus grande qu'on accepte de taper : au-delà, c'est une
/// faute de frappe, et le moteur la refuserait de toute façon (`Refus`).
pub const SAISIE_MAX: u32 = 1 << 20;

/// Ce qui sépare les deux dimensions d'un rectangle, dans le texte tapé.
pub const SEPARATEUR: char = ',';

impl Saisie {
    /// Un chiffre de plus, à la dimension en cours. Refusé s'il la ferait
    /// dépasser [`SAISIE_MAX`].
    pub fn chiffre(&mut self, c: u8) -> bool {
        if c > 9 {
            return false;
        }
        let (tete, part) = match self.texte.split_once(SEPARATEUR) {
            Some((a, b)) => (Some(a), b),
            None => (None, self.texte.as_str()),
        };
        // Un zéro de tête se REMPLACE : sans ça, une touche 0 tenue
        // allongeait le texte sans fin pour une valeur qui reste nulle.
        let mut t = if part == "0" {
            String::new()
        } else {
            part.to_string()
        };
        t.push(char::from(b'0' + c));
        match t.parse::<u32>() {
            Ok(v) if v <= SAISIE_MAX => {
                self.texte = match tete {
                    Some(a) => format!("{a}{SEPARATEUR}{t}"),
                    None => t,
                };
                true
            }
            _ => false,
        }
    }

    /// **Passe à la seconde dimension.** Une seule fois, et jamais en tête :
    /// « ,3 » ne dit pas la première.
    pub fn separer(&mut self) -> bool {
        if self.texte.is_empty() || self.texte.contains(SEPARATEUR) {
            return false;
        }
        self.texte.push(SEPARATEUR);
        true
    }

    pub fn effacer(&mut self) -> bool {
        self.texte.pop().is_some()
    }

    /// UNE longueur — `None` pour zéro, ou quand deux dimensions sont tapées :
    /// un segment n'a qu'une longueur, et en prendre la première en silence
    /// poserait autre chose que ce qu'on a tapé.
    pub fn valeur(&self) -> Option<u32> {
        self.texte.parse().ok().filter(|&v| v > 0)
    }

    /// **Les dimensions d'un rectangle** : « 5,3 » donne (5, 3), et « 5 » un
    /// CARRÉ (5, 5). `None` quand l'une manque ou vaut zéro.
    pub fn dimensions(&self) -> Option<(u32, u32)> {
        let lire = |t: &str| t.parse::<u32>().ok().filter(|&v| v > 0);
        match self.texte.split_once(SEPARATEUR) {
            None => self.valeur().map(|v| (v, v)),
            Some((a, b)) => Some((lire(a)?, lire(b)?)),
        }
    }

    /// Le texte tel qu'on l'affiche : « 5 × 3 », pas « 5,3 ».
    pub fn lisible(&self) -> String {
        self.texte.replace(SEPARATEUR, " × ")
    }

    pub fn vide(&self) -> bool {
        self.texte.is_empty()
    }
}

// ── le mètre ────────────────────────────────────────────────────────────────

/// **Une mesure entre deux cases** — le mètre de SketchUp, la règle d'Axiom.
///
/// Un constructeur compte en BLOCS, bornes comprises : un mur qui va de
/// x = 0 à x = 9 fait dix blocs, pas neuf. La distance de centre à centre est
/// là aussi, parce qu'une diagonale ne se compte pas en blocs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mesure {
    pub a: tf_world::coords::BlockPos,
    pub b: tf_world::coords::BlockPos,
    /// Le second point est FIGÉ par un second clic ; sinon il suit la souris.
    pub fige: bool,
}

/// Le nom de chaque axe tel qu'un constructeur le dit — x, y, z.
pub const AXES_DU_METRE: [&str; 3] = ["est-ouest", "en hauteur", "nord-sud"];

impl Mesure {
    /// Un premier point posé : le second part de lui et suivra la souris.
    pub const fn depuis(a: tf_world::coords::BlockPos) -> Mesure {
        Mesure {
            a,
            b: a,
            fige: false,
        }
    }

    /// L'écart de A à B, axe par axe. En `i64` : deux cases aux deux bouts du
    /// domaine des coordonnées ne tiennent pas leur différence en `i32`.
    pub fn ecart(&self) -> [i64; 3] {
        let (a, b) = (self.a, self.b);
        [
            i64::from(b.x) - i64::from(a.x),
            i64::from(b.y) - i64::from(a.y),
            i64::from(b.z) - i64::from(a.z),
        ]
    }

    /// Les dimensions de la boîte qui contient les deux cases, BORNES
    /// COMPRISES — ce que `//size` de WorldEdit annonce.
    pub fn blocs(&self) -> [u64; 3] {
        self.ecart().map(|d| d.unsigned_abs() + 1)
    }

    /// Le milieu des deux CENTRES, en coordonnées de monde : c'est là que la
    /// vue écrit la mesure.
    pub fn milieu(&self) -> [f32; 3] {
        let m = |a: i32, b: i32| ((f64::from(a) + f64::from(b)) / 2.0 + 0.5) as f32;
        [
            m(self.a.x, self.b.x),
            m(self.a.y, self.b.y),
            m(self.a.z, self.b.z),
        ]
    }

    /// La distance entre les CENTRES des deux cases, en blocs.
    pub fn distance(&self) -> f64 {
        let [x, y, z] = self.ecart().map(|d| d as f64);
        (x * x + y * y + z * z).sqrt()
    }

    /// L'axe le long duquel la mesure court, quand il n'y en a qu'UN : 0 pour
    /// x, 1 pour y, 2 pour z. Deux points sur la même case n'en ont aucun.
    pub fn axe(&self) -> Option<usize> {
        let e = self.ecart();
        let mut seul = None;
        for (k, d) in e.into_iter().enumerate() {
            if d != 0 {
                if seul.is_some() {
                    return None;
                }
                seul = Some(k);
            }
        }
        seul
    }

    /// **Ce que la coque écrit**, en une ligne : la longueur et son axe le
    /// long d'un axe, les trois dimensions et la diagonale sinon.
    pub fn texte(&self) -> String {
        if self.a == self.b {
            return "1 bloc : les deux points sont sur la même case".into();
        }
        let n = self.blocs();
        match self.axe() {
            Some(k) => format!(
                "{} blocs {} · {} d'un centre à l'autre",
                n[k],
                AXES_DU_METRE[k],
                n[k] - 1
            ),
            None => format!(
                "{} × {} × {} blocs · diagonale {}",
                n[0],
                n[1],
                n[2],
                decimale(self.distance())
            ),
        }
    }
}

/// **Un nombre à la française**, au dixième : « 9,5 », et « 5 » plutôt que
/// « 5,0 » quand il tombe juste — une diagonale de 3 sur 4 vaut 5 blocs.
pub fn decimale(v: f64) -> String {
    let dixiemes = (v * 10.0).round();
    if dixiemes % 10.0 == 0.0 {
        format!("{}", dixiemes / 10.0)
    } else {
        format!("{:.1}", dixiemes / 10.0).replace('.', ",")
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
    /// La virgule — ou le point-virgule, qui est à sa place sur un AZERTY :
    /// ce qui sépare les deux dimensions d'un rectangle tapé.
    Virgule,
    Entree,
    Retour,
    Suppr,
    Echap,
    /// Une touche de FONCTION, F1 à F12 : F5 est la vue du jeu.
    Fonction(u8),
}

impl Touche {
    pub fn nom(self) -> String {
        match self {
            Touche::Chiffre(c) => c.to_string(),
            Touche::Lettre(c) => c.to_ascii_uppercase().to_string(),
            Touche::Virgule => ",".into(),
            Touche::Entree => "Entrée".into(),
            Touche::Retour => "Retour arrière".into(),
            Touche::Suppr => "Suppr".into(),
            Touche::Echap => "Échap".into(),
            Touche::Fonction(n) => format!("F{n}"),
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
    /// Copier, puis vider — UNE entrée de journal : le Ctrl+X d'Axiom.
    Couper,
    /// **Tourner la sélection d'un quart de tour SUR PLACE**, dans le sens
    /// des aiguilles d'une montre vu d'en haut — ou ce qu'on a EN MAIN
    /// (Coller, Composant), qui tourne avant d'être posé.
    Tourner,
    /// **Retourner la sélection sur place**, comme `//flip` : le long de
    /// l'axe vers lequel on regarde.
    Retourner,
    /// **Dupliquer la sélection** à côté d'elle, vers où l'on regarde — et
    /// la sélection suit la copie : Ctrl+J répété aligne une rangée.
    Dupliquer,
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
    /// **Prendre un outil de Conception** — et passer en Conception : une
    /// lettre qui ne ferait rien hors de son mode serait une touche qu'on
    /// croit cassée. « Coller » en est un : Ctrl+V le prend.
    Outil(crate::etat::Outil),
    /// Prendre un outil de SÉLECTION — et passer en Édition.
    Selection(OutilSelection),
    /// Tracer par points ou par rectangle.
    BasculerTrace,
    /// **Entrer dans la vue en plan, ou en sortir** — F5, la touche qui
    /// change de vue dans le jeu.
    VueEnPlan,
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
///
/// **Aucune lettre de vol.** Le vol se lit à la POSITION (ZQSD sur un
/// AZERTY, WASD sur un QWERTY), et une lettre prise par un raccourci ne vole
/// plus : `z`, `q`, `s`, `d`, `w` et `a` sont donc interdites sans Ctrl, sur
/// les deux claviers à la fois — un test le vérifie. Les lettres d'outils
/// suivent SketchUp quand elles le peuvent (P pousser-tirer, E effacer,
/// G composant, R rectangle), et le reste s'en déduit du nom.
pub const RACCOURCIS: [Raccourci; 42] = [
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
        Touche::Lettre('x'),
        true,
        Action::Couper,
        "Couper la sélection",
    ),
    r(
        Touche::Lettre('v'),
        true,
        Action::Outil(crate::etat::Outil::Coller),
        "Coller (prend l'outil)",
    ),
    r(
        Touche::Lettre('r'),
        true,
        Action::Tourner,
        "Tourner d'un quart de tour, sur place",
    ),
    r(
        Touche::Lettre('m'),
        true,
        Action::Retourner,
        "Retourner, sur place, le long du regard",
    ),
    r(
        Touche::Lettre('j'),
        true,
        Action::Dupliquer,
        "Dupliquer à côté, vers où l'on regarde",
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
        "Finir le tracé, ou poser ce qui est tapé",
    ),
    r(
        Touche::Retour,
        false,
        Action::RetirerPoint,
        "Retirer le dernier point du tracé",
    ),
    r(
        Touche::Lettre('c'),
        false,
        Action::Selection(OutilSelection::Boite),
        "Édition · sélection en boîte",
    ),
    r(
        Touche::Lettre('b'),
        false,
        Action::Selection(OutilSelection::Baguette),
        "Édition · baguette magique",
    ),
    r(
        Touche::Lettre('u'),
        false,
        Action::Selection(OutilSelection::Pinceau),
        "Édition · pinceau de sélection",
    ),
    r(
        Touche::Lettre('l'),
        false,
        Action::Selection(OutilSelection::Lasso),
        "Édition · lasso",
    ),
    r(
        Touche::Lettre('p'),
        false,
        Action::Outil(crate::etat::Outil::Tirer),
        "Conception · pousser-tirer une face",
    ),
    r(
        Touche::Lettre('v'),
        false,
        Action::Outil(crate::etat::Outil::Deplacer),
        "Conception · déplacer la sélection et ce qu'elle contient",
    ),
    r(
        Touche::Lettre('o'),
        false,
        Action::Outil(crate::etat::Outil::Poser),
        "Conception · poser un bloc",
    ),
    r(
        Touche::Lettre('e'),
        false,
        Action::Outil(crate::etat::Outil::Casser),
        "Conception · casser un bloc",
    ),
    r(
        Touche::Lettre('i'),
        false,
        Action::Outil(crate::etat::Outil::Peindre),
        "Conception · peindre",
    ),
    r(
        Touche::Lettre('k'),
        false,
        Action::Outil(crate::etat::Outil::Sculpter),
        "Conception · sculpter : ajouter, creuser, lisser",
    ),
    r(
        Touche::Lettre('x'),
        false,
        Action::Outil(crate::etat::Outil::Extruder),
        "Conception · extruder une face : la pousser ou la tirer",
    ),
    r(
        Touche::Lettre('m'),
        false,
        Action::Outil(crate::etat::Outil::Mur),
        "Conception · mur",
    ),
    r(
        Touche::Lettre('n'),
        false,
        Action::Outil(crate::etat::Outil::Dalle),
        "Conception · dalle",
    ),
    r(
        Touche::Lettre('h'),
        false,
        Action::Outil(crate::etat::Outil::Ouverture),
        "Conception · porte ou fenêtre dans un mur",
    ),
    r(
        Touche::Lettre('t'),
        false,
        Action::Outil(crate::etat::Outil::Toit),
        "Conception · toit",
    ),
    r(
        Touche::Lettre('g'),
        false,
        Action::Outil(crate::etat::Outil::Composant),
        "Conception · composant",
    ),
    r(
        Touche::Lettre('j'),
        false,
        Action::Outil(crate::etat::Outil::Metre),
        "Conception · mètre : mesurer entre deux cases",
    ),
    r(
        Touche::Lettre('r'),
        false,
        Action::BasculerTrace,
        "Tracer par points ou en rectangle",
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
    r(
        Touche::Fonction(5),
        false,
        Action::VueEnPlan,
        "Vue en plan, coupée au niveau — ou retour au vol",
    ),
];

/// **Les lettres du VOL**, sur les deux claviers : WASD en QWERTY, ZQSD en
/// AZERTY. Un raccourci sans Ctrl sur l'une d'elles empêcherait de voler.
pub const LETTRES_DE_VOL: [char; 6] = ['w', 'a', 's', 'd', 'z', 'q'];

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
