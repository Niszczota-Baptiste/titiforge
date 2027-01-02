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
use tf_world::coords::{BBox, BlockPos};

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
    /// Il peint en DÉGRADÉ ce qui est bâti, entre deux points FIGÉS à la
    /// pression : changer les points pendant le trait ne change pas ce
    /// qu'il peint.
    Degrade {
        depuis: tf_world::coords::BlockPos,
        vers: tf_world::coords::BlockPos,
    },
    /// Il peint du BRUIT sur ce qui est bâti, avec les paramètres FIGÉS à
    /// la pression — comme les points du dégradé : un clic droit pendant
    /// le trait ne change pas le motif qu'il peint.
    Bruit { params: tf_ops::catalogue::Params },
    /// Il remodèle le TERRAIN sous lui — monter, descendre, aplanir, mettre
    /// en pente —, ses hauteurs FIGÉES à la pression.
    Relief(GesteRelief),
}

/// **Ce qu'un trait de RELIEF fait du terrain sous lui** — l'*Elevation* et
/// le *Slope* d'Axiom, chacun sur une opération du catalogue qui accepte une
/// FORME : le trait ne bouge que les colonnes qu'il touche, et chacune
/// d'autant moins qu'elle est près du BORD du trait (l'atténuation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GesteRelief {
    /// Monte chaque surface de tant de blocs — la descend, en négatif.
    Elever(i32),
    /// Amène chaque surface à cette hauteur : celle qu'on a PRESSÉE.
    Aplanir(i32),
    /// Pose chaque surface sur la rampe d'un point à l'autre (ou le cône
    /// autour du départ).
    Pente { depuis: BlockPos, vers: BlockPos },
}

impl GesteRelief {
    /// L'opération du catalogue qui le fait.
    pub const fn op(self) -> &'static str {
        match self {
            GesteRelief::Elever(_) => "elever",
            GesteRelief::Aplanir(_) => "aplanir",
            GesteRelief::Pente { .. } => "pente",
        }
    }

    /// Ce que l'historique dit d'un TRAIT : ce que l'utilisateur a fait —
    /// descendre est un « elever » négatif, mais personne ne l'appelle ainsi.
    pub fn libelle(self) -> &'static str {
        match self {
            GesteRelief::Elever(d) if d < 0 => "Relief · abaisser",
            GesteRelief::Elever(_) => "Relief · élever",
            GesteRelief::Aplanir(_) => "Relief · aplanir",
            GesteRelief::Pente { .. } => "Pente",
        }
    }

    /// Ce que l'historique dit du même geste sur la SÉLECTION entière.
    pub fn libelle_selection(self) -> &'static str {
        match self {
            GesteRelief::Elever(d) if d < 0 => "Abaisser la sélection",
            GesteRelief::Elever(_) => "Élever la sélection",
            GesteRelief::Aplanir(_) => "Aplanir la sélection",
            GesteRelief::Pente { .. } => "Mettre la sélection en pente",
        }
    }

    /// **La boîte qu'un trait de relief fait LIRE**, depuis les bornes de
    /// ses cases. Ses colonnes, et en hauteur ses cases élargies de ce que
    /// la surface doit pouvoir atteindre — monter de `d`, descendre au
    /// niveau, suivre la rampe d'un bout à l'autre — et de la PEAU qu'elle
    /// emporte : les deux blocs sous la plus basse.
    ///
    /// La surface d'une colonne est relevée DANS la boîte (`executer`) : un
    /// trait ne bouge que les surfaces qu'il touche, pas un toit de feuilles
    /// au-dessus ni une grotte en dessous. Bornée au monde.
    pub fn boite(self, cases: BBox, monde: tf_world::coords::Height) -> BBox {
        let (bas, haut) = (cases.min.y, cases.max.y);
        let (bas, haut) = match self {
            GesteRelief::Elever(d) => (bas + d.min(0), haut + d.max(0)),
            GesteRelief::Aplanir(y) => (bas.min(y), haut.max(y)),
            GesteRelief::Pente { depuis, vers } => (
                bas.min(depuis.y).min(vers.y),
                haut.max(depuis.y).max(vers.y),
            ),
        };
        let serrer = |y: i32| y.clamp(monde.min_y, monde.max_y);
        BBox::new(
            BlockPos {
                y: serrer(bas - 2),
                ..cases.min
            },
            BlockPos {
                y: serrer(haut),
                ..cases.max
            },
        )
    }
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
    /// Le même lissage, la surface habillée de dalles, d'escaliers et de
    /// quarts de bloc de la famille choisie dans la fiche.
    LisserFormes,
}

impl Sculpture {
    pub const TOUTES: [Sculpture; 4] = [
        Sculpture::Ajouter,
        Sculpture::Creuser,
        Sculpture::Lisser,
        Sculpture::LisserFormes,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            Sculpture::Ajouter => "ajouter",
            Sculpture::Creuser => "creuser",
            Sculpture::Lisser => "lisser",
            Sculpture::LisserFormes => "lisser en formes",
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
            Sculpture::LisserFormes => "lisser-formes",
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

// ── le rectangle et les figures ─────────────────────────────────────────────

/// **Comment un mur, une dalle, un toit ou une face se trace** : point par
/// point, par deux coins opposés — le rectangle de SketchUp, la pièce de
/// Revit —, ou par une FIGURE : l'ellipse inscrite dans sa boîte, le cercle,
/// le polygone régulier et l'arc depuis leur centre. Une pièce rectangulaire
/// est le cas de TOUS les jours, une tour ronde ou octogonale celui de tout
/// château, une abside celui de toute chapelle ; les cliquer point par
/// point, c'est rater un coin, et la symétrie à coup sûr. Les figures
/// viennent de `tf_ops::figure` : les générateurs les reçoivent comme un
/// tracé cliqué.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeDeTrace {
    #[default]
    Polyligne,
    Rectangle,
    Ellipse,
    Cercle,
    Polygone,
    Arc,
    /// **La courbe qui passe par chaque point cliqué** — une Catmull-Rom
    /// centripète, celle de l'outil Chemin ([`courbe`]). Elle se clique comme
    /// une polyligne, un point par clic, et part comme ELLE : le premier
    /// point la ferme, le dernier la finit, Entrée aussi.
    Courbe,
}

impl ModeDeTrace {
    /// Dans l'ordre de la touche R : les deux tracés par POINTS, puis les
    /// deux figures par COINS, puis les trois par CENTRE — passer de l'une à
    /// sa voisine garde au premier point le sens qu'il avait, et de la
    /// polyligne à la courbe, TOUS les points.
    pub const TOUS: [ModeDeTrace; 7] = [
        ModeDeTrace::Polyligne,
        ModeDeTrace::Courbe,
        ModeDeTrace::Rectangle,
        ModeDeTrace::Ellipse,
        ModeDeTrace::Cercle,
        ModeDeTrace::Polygone,
        ModeDeTrace::Arc,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            ModeDeTrace::Polyligne => "Polyligne",
            ModeDeTrace::Rectangle => "Rectangle",
            ModeDeTrace::Ellipse => "Ellipse",
            ModeDeTrace::Cercle => "Cercle",
            ModeDeTrace::Polygone => "Polygone",
            ModeDeTrace::Arc => "Arc",
            ModeDeTrace::Courbe => "Courbe",
        }
    }

    /// Le suivant dans l'ordre de R ; après le dernier, le premier.
    pub const fn suivant(self) -> ModeDeTrace {
        match self {
            ModeDeTrace::Polyligne => ModeDeTrace::Courbe,
            ModeDeTrace::Courbe => ModeDeTrace::Rectangle,
            ModeDeTrace::Rectangle => ModeDeTrace::Ellipse,
            ModeDeTrace::Ellipse => ModeDeTrace::Cercle,
            ModeDeTrace::Cercle => ModeDeTrace::Polygone,
            ModeDeTrace::Polygone => ModeDeTrace::Arc,
            ModeDeTrace::Arc => ModeDeTrace::Polyligne,
        }
    }

    /// **Le tracé se clique-t-il point par point ?** La polyligne et la
    /// courbe : autant de clics qu'on veut, fermés sur le premier, finis sur
    /// le dernier. Les figures n'en prennent que DEUX.
    pub const fn par_points(self) -> bool {
        matches!(self, ModeDeTrace::Polyligne | ModeDeTrace::Courbe)
    }

    /// Le premier point est un CENTRE — le cercle, le polygone et l'arc —,
    /// et non un coin ou le début d'une polyligne.
    pub const fn depuis_le_centre(self) -> bool {
        matches!(
            self,
            ModeDeTrace::Cercle | ModeDeTrace::Polygone | ModeDeTrace::Arc
        )
    }

    /// **La figure se FERME-t-elle ?** Toutes, sauf l'arc d'un tracé en
    /// LIGNE : un mur en arc suit la courbe — une abside, un rempart qui
    /// tourne —, et la fermer le doublerait d'une corde. Une surface, elle,
    /// prend la part de tarte, qui est fermée ([`figure`]).
    pub const fn fermee(self, ligne: bool) -> bool {
        !(ligne && matches!(self, ModeDeTrace::Arc))
    }

    /// **Ce qu'on tape après le premier point** : la longueur du segment
    /// suivant, les dimensions d'une boîte (« 5,3 », ou « 5 » pour un carré),
    /// ou un rayon.
    pub const fn grandeur(self) -> Grandeur {
        match self {
            ModeDeTrace::Polyligne | ModeDeTrace::Courbe => Grandeur::Longueur,
            ModeDeTrace::Rectangle | ModeDeTrace::Ellipse => Grandeur::Dimensions,
            ModeDeTrace::Cercle | ModeDeTrace::Polygone | ModeDeTrace::Arc => Grandeur::Rayon,
        }
    }

    /// **Les deux clics d'une figure**, pour la barre d'état — `None` en
    /// polyligne et en courbe, dont les points n'ont pas de nombre.
    pub const fn deux_clics(self) -> Option<&'static str> {
        match self {
            ModeDeTrace::Polyligne | ModeDeTrace::Courbe => None,
            ModeDeTrace::Rectangle => Some("un coin, puis le coin opposé"),
            ModeDeTrace::Ellipse => Some("un coin de sa boîte, puis l'opposé"),
            ModeDeTrace::Cercle => Some("le centre, puis un point de l'anneau"),
            ModeDeTrace::Polygone => Some("le centre, puis un sommet"),
            ModeDeTrace::Arc => Some("le centre, puis le milieu de l'arc"),
        }
    }
}

/// Ce qu'une saisie chiffrée veut dire pendant un tracé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grandeur {
    Longueur,
    Dimensions,
    Rayon,
}

impl Grandeur {
    pub const fn nom(self) -> &'static str {
        match self {
            Grandeur::Longueur => "longueur",
            Grandeur::Dimensions => "dimensions",
            Grandeur::Rayon => "rayon",
        }
    }
}

/// Le nombre de côtés d'un polygone neuf : l'octogone, la tour de tous les
/// châteaux de Minecraft.
pub const COTES_PAR_DEFAUT: u32 = 8;

/// L'angle d'un arc neuf : le demi-cercle — l'abside d'une chapelle, la
/// tribune d'une arène, le bastion en demi-lune.
pub const ANGLE_PAR_DEFAUT: u32 = 180;

/// **Ce qu'une figure règle sans un clic** : les côtés d'un polygone,
/// l'angle d'un arc, et ce que l'outil trace — une LIGNE, le mur, qui suit
/// l'arc ; ou une SURFACE, la dalle, le toit, la face d'un volume, qui
/// prennent la part de tarte qu'il ferme. `sommets` : le polygone par ses
/// SOMMETS, ce que Suivre parcourt (`figure::sommets_du_polygone`), et non
/// par le contour de ses cases, que le mur et la dalle relisent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageFigure {
    pub cotes: u32,
    pub angle: u32,
    pub ligne: bool,
    pub sommets: bool,
}

/// **La figure de premier point `a` et de second point `b`**, en points de
/// tracé : le rectangle de coins `a` et `b`, l'ellipse inscrite dans leur
/// boîte, le cercle de centre `a` qui passe par `b`, le polygone de centre
/// `a` dont un sommet vise `b` (`pas_le_plus_proche` le range sur une
/// orientation symétrique), l'arc de centre `a` dont le milieu vise `b`
/// (`huitieme_le_plus_proche` le tourne vers l'axe ou la diagonale la plus
/// proche) — ouvert pour une ligne, fermé en secteur pour une surface.
/// `None` en polyligne : deux points n'y font pas une figure, mais un
/// segment de plus.
///
/// Le rayon est la distance de `a` à `b` ARRONDIE au bloc (`rayon_arrondi`) :
/// la case visée tombe dans l'anneau.
pub fn figure(
    mode: ModeDeTrace,
    a: [i32; 2],
    b: [i32; 2],
    reglage: ReglageFigure,
) -> Option<Result<Vec<[i32; 2]>, tf_ops::trace::Refus>> {
    use tf_ops::figure;
    let (dx, dz) = (
        i64::from(b[0]) - i64::from(a[0]),
        i64::from(b[1]) - i64::from(a[1]),
    );
    let rayon = u32::try_from(tf_ops::axe::rayon_arrondi(dx, dz)).unwrap_or(u32::MAX);
    match mode {
        ModeDeTrace::Polyligne | ModeDeTrace::Courbe => None,
        ModeDeTrace::Rectangle => Some(Ok(rectangle(a, b))),
        ModeDeTrace::Ellipse => Some(figure::ellipse(a, b)),
        ModeDeTrace::Cercle | ModeDeTrace::Polygone | ModeDeTrace::Arc => {
            figure_de_rayon(mode, a, b, rayon, reglage)
        }
    }
}

/// **Ce que mesure la figure de premier point `a` et de second point `b`**,
/// tel que la fiche l'écrit — « rectangle : 5 × 3 blocs », « cercle : rayon
/// 8 · 17 blocs de diamètre », « secteur de 90° : rayon 12 » —, les
/// longueurs comptant les deux bouts. `None` en polyligne.
pub fn mesure_de_figure(
    mode: ModeDeTrace,
    a: [i32; 2],
    b: [i32; 2],
    reglage: ReglageFigure,
) -> Option<String> {
    use tf_ops::figure::{ANGLE_MAX, ANGLE_MIN, COTES_MAX, COTES_MIN};
    let l = |k: usize| (i64::from(b[k]) - i64::from(a[k])).unsigned_abs() + 1;
    let r = tf_ops::axe::rayon_arrondi(
        i64::from(b[0]) - i64::from(a[0]),
        i64::from(b[1]) - i64::from(a[1]),
    );
    let cotes = reglage.cotes.clamp(COTES_MIN, COTES_MAX);
    let angle = reglage.angle.clamp(ANGLE_MIN, ANGLE_MAX);
    match mode {
        ModeDeTrace::Polyligne | ModeDeTrace::Courbe => None,
        ModeDeTrace::Rectangle => Some(format!("rectangle : {} × {} blocs", l(0), l(1))),
        ModeDeTrace::Ellipse => Some(format!("ellipse : {} × {} blocs", l(0), l(1))),
        ModeDeTrace::Cercle => Some(format!(
            "cercle : rayon {r} · {} blocs de diamètre",
            2 * r + 1
        )),
        ModeDeTrace::Polygone => Some(format!("polygone à {cotes} côtés : rayon {r}")),
        ModeDeTrace::Arc => Some(format!(
            "{} de {angle}° : rayon {r}",
            if reglage.ligne { "arc" } else { "secteur" }
        )),
    }
}

/// **La figure d'un RAYON tapé** depuis le centre `a` : le cercle, le
/// polygone dont un sommet vise la souris (`vers`) — la souris sur le
/// centre, un côté face au nord —, ou l'arc dont le milieu la vise — au
/// nord sans elle : l'arc OUVERT pour une ligne, le secteur pour une
/// surface. `None` hors de ces trois modes.
pub fn figure_de_rayon(
    mode: ModeDeTrace,
    a: [i32; 2],
    vers: [i32; 2],
    rayon: u32,
    reglage: ReglageFigure,
) -> Option<Result<Vec<[i32; 2]>, tf_ops::trace::Refus>> {
    use tf_ops::figure;
    let (dx, dz) = (
        i64::from(vers[0]) - i64::from(a[0]),
        i64::from(vers[1]) - i64::from(a[1]),
    );
    let cotes = reglage.cotes;
    match mode {
        ModeDeTrace::Cercle => Some(figure::cercle(a, rayon)),
        ModeDeTrace::Polygone => {
            let pas = figure::pas_le_plus_proche(cotes, dx, dz);
            Some(if reglage.sommets {
                figure::sommets_du_polygone(a, rayon, cotes, pas)
            } else {
                figure::polygone(a, rayon, cotes, pas)
            })
        }
        ModeDeTrace::Arc => {
            let huitieme = figure::huitieme_le_plus_proche(dx, dz);
            Some(if reglage.ligne {
                figure::arc(a, rayon, huitieme, reglage.angle)
            } else {
                figure::secteur(a, rayon, huitieme, reglage.angle)
            })
        }
        _ => None,
    }
}

/// **Le TRACÉ qu'un profil suivra**, depuis les deux clics d'une figure —
/// ce que l'outil Suivre envoie. Le cercle, l'arc et l'ellipse sont ceux du
/// MOTEUR (`tf_ops::suivre::Directrice`), exacts, et non le contour en
/// marches que la figure en rend : suivre une marche ferait un coin. Leur
/// anneau est pourtant celui de la figure — les colonnes à distance nulle —,
/// donc l'aperçu de la figure montre juste. Le polygone part par ses
/// sommets, au bloc près ([`ReglageFigure::sommets`]) ; le rectangle est sa
/// polyligne fermée, et aplati, un segment. L'arc est celui d'un MUR,
/// ouvert : on suit une ligne, on ne remplit pas une part de tarte.
///
/// **Normalisé** : ce que le moteur refuserait se refuse ici, avec ses mots
/// — un rayon nul, une ellipse trop grande. `None` en polyligne, comme
/// [`figure`] ; le rayon est le même, arrondi au bloc.
pub fn directrice(
    mode: ModeDeTrace,
    a: [i32; 2],
    b: [i32; 2],
    reglage: ReglageFigure,
) -> Option<Result<tf_ops::suivre::Directrice, String>> {
    use tf_ops::suivre::Directrice;
    let rayon = u32::try_from(tf_ops::axe::rayon_arrondi(
        i64::from(b[0]) - i64::from(a[0]),
        i64::from(b[1]) - i64::from(a[1]),
    ))
    .unwrap_or(u32::MAX);
    match mode {
        ModeDeTrace::Polyligne | ModeDeTrace::Courbe => None,
        ModeDeTrace::Rectangle => {
            let points = rectangle(a, b);
            let fermee = points.len() > 2;
            Some(Directrice::Polyligne { points, fermee }.normaliser())
        }
        ModeDeTrace::Ellipse => Some(Directrice::Ellipse { a, b }.normaliser()),
        ModeDeTrace::Cercle | ModeDeTrace::Polygone | ModeDeTrace::Arc => {
            directrice_de_rayon(mode, a, b, rayon, reglage)
        }
    }
}

/// **Le tracé d'un RAYON tapé** depuis le centre `a`, tourné vers la souris
/// (`vers`) comme [`figure_de_rayon`] : la même orientation, le même pas.
/// `None` hors du cercle, du polygone et de l'arc.
pub fn directrice_de_rayon(
    mode: ModeDeTrace,
    a: [i32; 2],
    vers: [i32; 2],
    rayon: u32,
    reglage: ReglageFigure,
) -> Option<Result<tf_ops::suivre::Directrice, String>> {
    use tf_ops::figure;
    use tf_ops::suivre::Directrice;
    let (dx, dz) = (
        i64::from(vers[0]) - i64::from(a[0]),
        i64::from(vers[1]) - i64::from(a[1]),
    );
    let d = match mode {
        ModeDeTrace::Cercle => Directrice::Cercle { centre: a, rayon },
        ModeDeTrace::Polygone => {
            let reglage = ReglageFigure {
                sommets: true,
                ..reglage
            };
            match figure_de_rayon(mode, a, vers, rayon, reglage)? {
                Ok(points) => Directrice::Polyligne {
                    points,
                    fermee: true,
                },
                Err(e) => return Some(Err(e.to_string())),
            }
        }
        ModeDeTrace::Arc => Directrice::Arc {
            centre: a,
            rayon,
            huitieme: figure::huitieme_le_plus_proche(dx, dz),
            angle: reglage.angle.clamp(figure::ANGLE_MIN, figure::ANGLE_MAX),
        },
        _ => return None,
    };
    Some(d.normaliser())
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

/// **Des points de tracé, et la hauteur de chacun** quand le tracé en a
/// une par point — ce qu'une rampe de Suivre emporte.
pub type PointsDeTrace = (Vec<[i32; 2]>, Option<Vec<i32>>);

/// **Ce qu'une courbe s'écarte au plus de la vraie**, en blocs, avant
/// d'arrondir ses sommets à la case : assez fin pour qu'un mur suive l'arc
/// sans pans visibles — un rayon de dix blocs fait des pans de cinq —,
/// assez large pour qu'une courbe de cent blocs tienne en une vingtaine de
/// sommets, que le document d'un élément garde sans peine.
pub const TOLERANCE_COURBE: f64 = 0.3;

/// **La COURBE qui passe par chaque nœud**, en points de tracé : la
/// Catmull-Rom centripète de l'outil Chemin (`chemin::echantillonner`,
/// pas de 1/8 de bloc), simplifiée tronçon par tronçon à
/// [`TOLERANCE_COURBE`] (`chemin::indices_simplifies`) — chaque nœud reste
/// un sommet, exact —, puis chaque sommet ramené à la case qui le contient.
/// Les générateurs la reçoivent comme une polyligne cliquée : le mur la
/// trace segment par segment relié par les faces (`trace::ligne_sol`),
/// donc étanche, la dalle en prend l'intérieur, Suivre la longe.
///
/// `fermee` la boucle sur son premier nœud, lisse là aussi — il en faut
/// trois distincts ; ouverte, ses bouts partent droit vers leur voisin.
/// Moins de trois nœuds distincts : les nœuds tels quels, un segment ou un
/// point — la courbe n'a rien à arrondir.
///
/// `hauteurs` — celle du plan à chaque clic — devient celle de chaque
/// sommet, au prorata de la LONGUEUR de courbe depuis le nœud d'où part
/// son tronçon, arrondie au bloc : une rampe qui tourne. Une courbe
/// fermée revient à la hauteur de son premier nœud.
pub fn courbe(
    noeuds: &[[i32; 2]],
    hauteurs: Option<&[i32]>,
    fermee: bool,
) -> Result<PointsDeTrace, String> {
    use crate::chemin;
    use tf_world::coords::BlockPos;
    let hauteurs = hauteurs.filter(|h| h.len() == noeuds.len());
    // Les nœuds DISTINCTS d'affilée, chacun avec sa hauteur : un clic
    // répété n'est pas un tronçon de longueur nulle.
    let mut n: Vec<([i32; 2], i32)> = Vec::with_capacity(noeuds.len());
    // Une boucle qui repasse par son premier nœud : l'outil Chemin le
    // retire lui-même (`chemin::echantillonner`), et le tronçon qui y
    // revient prend la hauteur de ce dernier clic.
    for (i, &p) in noeuds.iter().enumerate() {
        if n.last().map(|&(q, _)| q) != Some(p) {
            n.push((p, hauteurs.map_or(0, |h| h[i])));
        }
    }
    // Moins de trois : rien à arrondir — une garde de coût, la courbe d'un
    // segment est ce segment.
    if n.len() < 3 {
        let points = n.iter().map(|&(p, _)| p).collect();
        return Ok((
            points,
            hauteurs.map(|_| n.iter().map(|&(_, h)| h).collect()),
        ));
    }
    let bp: Vec<BlockPos> = n
        .iter()
        .map(|&([x, z], _)| BlockPos { x, y: 0, z })
        .collect();
    let reglage = chemin::ReglageChemin {
        courbe: chemin::Courbe::CatmullRom,
        boucle: fermee,
        ..chemin::ReglageChemin::default()
    };
    let e = chemin::echantillonner(&bp, &reglage).map_err(|m| m.replace("chemin", "tracé"))?;
    let case = |p: [f64; 3]| [p[0].floor() as i32, p[2].floor() as i32];
    let mut points: Vec<[i32; 2]> = Vec::new();
    let mut hs: Vec<i32> = Vec::new();
    // Deux sommets gardés ne tombent pas dans la même case : la
    // tolérance (0,3 bloc) est plus petite qu'une case, et une courbe entre
    // des nœuds distincts d'au moins un bloc n'a pas de pli plus serré —
    // `jamais_deux_sommets_pareils_d_affilee` le tient sur des milliers de
    // courbes serrées tirées au hasard.
    let mut poser = |c: [i32; 2], h: i32| {
        points.push(c);
        hs.push(h);
    };
    for (k, w) in e.atteints.windows(2).enumerate() {
        let tronçon = &e.points[w[0]..=w[1]];
        let (h0, h1) = (n[k].1, n[(k + 1) % n.len()].1);
        // La longueur de courbe depuis le nœud, échantillon par échantillon.
        let mut cumul = Vec::with_capacity(tronçon.len());
        let mut l = 0.0f64;
        for (i, p) in tronçon.iter().enumerate() {
            if i > 0 {
                let q = tronçon[i - 1];
                l += ((p[0] - q[0]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
            }
            cumul.push(l);
        }
        let garder = chemin::indices_simplifies(tronçon, TOLERANCE_COURBE);
        // Le dernier sommet d'un tronçon est le premier du suivant.
        for &i in &garder[..garder.len() - 1] {
            // Deux nœuds distincts : le tronçon a une longueur.
            let h = (f64::from(h0) + f64::from(h1 - h0) * cumul[i] / l).round() as i32;
            poser(case(tronçon[i]), h);
        }
    }
    // Ouverte, elle finit sur son dernier nœud ; fermée, elle revient au
    // premier, qui est déjà là : la fermeture le relie.
    if !fermee {
        let &(p, h) = n.last().expect("au moins trois nœuds");
        poser(p, h);
    }
    let hs = hauteurs.map(|_| hs);
    Ok((points, hs))
}

/// **Une polyligne en cours** — les points cliqués sur le niveau, en
/// colonnes `(x, z)`, et la hauteur du plan à chaque clic : changer de
/// couche entre deux clics (Page ↑, Page ↓) fait MONTER un tracé de Suivre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Polyligne {
    pub points: Vec<[i32; 2]>,
    /// La hauteur du plan au clic de chaque point. Un geste qui pose des
    /// points autrement — une figure, une face de volume — n'en tient pas :
    /// elles ne valent que si chaque point a la sienne ([`Polyligne::hauteurs`]).
    pub hauteurs: Vec<i32>,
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
    /// Pose le point (déjà contraint), le plan à la hauteur `y`. Ne pose
    /// rien quand le tracé part.
    pub fn cliquer(&mut self, p: [i32; 2], y: i32) -> Clic {
        if self.points.len() >= 3 && self.points.first() == Some(&p) {
            return Clic::Ferme;
        }
        if self.points.last() == Some(&p) {
            return Clic::Finit;
        }
        self.points.push(p);
        self.hauteurs.push(y);
        Clic::Ajoute
    }

    /// Retire le dernier point, et sa hauteur.
    pub fn retirer(&mut self) -> Option<[i32; 2]> {
        let p = self.points.pop()?;
        self.hauteurs.truncate(self.points.len());
        Some(p)
    }

    /// **Les hauteurs, quand chaque point a la sienne** — sinon le tracé est
    /// plat.
    pub fn hauteurs(&self) -> Option<&[i32]> {
        (self.hauteurs.len() == self.points.len()).then_some(&self.hauteurs)
    }
}

/// **La montée d'un cercle ou d'un arc de Suivre**, réglée dans sa fiche :
/// `pas` blocs par tour — zéro : à plat —, sur `tours` tours (un arc n'en
/// fait qu'un), dans le sens horaire ou l'autre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonteeDeSuivre {
    pub pas: u32,
    pub tours: u32,
    pub horaire: bool,
}

impl Default for MonteeDeSuivre {
    fn default() -> Self {
        MonteeDeSuivre {
            pas: 0,
            tours: 1,
            horaire: true,
        }
    }
}

/// **Fait monter un cercle ou un arc de Suivre** de `m` — normalisé, comme
/// ce que deux clics envoient. Le départ d'un cercle est la direction la
/// plus proche de son second point `b`, vu du centre `a` : l'escalier
/// commence là où l'on a cliqué l'anneau. Un arc part de son bout ; un
/// polygone, un rectangle, une ellipse restent plats.
pub fn enrouler(
    d: tf_ops::suivre::Directrice,
    m: MonteeDeSuivre,
    a: [i32; 2],
    b: [i32; 2],
) -> Result<tf_ops::suivre::Directrice, String> {
    use tf_ops::suivre::{Directrice, Montee};
    let (tours, depuis) = match d {
        _ if m.pas == 0 => return Ok(d),
        Directrice::Cercle { .. } => (
            m.tours,
            tf_ops::figure::huitieme_le_plus_proche(
                i64::from(b[0]) - i64::from(a[0]),
                i64::from(b[1]) - i64::from(a[1]),
            ),
        ),
        Directrice::Arc { .. } => (1, 0),
        _ => return Ok(d),
    };
    Directrice::Montante {
        base: Box::new(d),
        montee: Montee::Spirale {
            pas: m.pas,
            tours,
            depuis,
            horaire: m.horaire,
        },
    }
    .normaliser()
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

    /// **Des niveaux TAPÉS** — `"Sol:-10;Étage 1:-5*;Toit:2"` : un nom et
    /// sa hauteur par niveau, séparés de points-virgules ; une étoile au bout
    /// désigne celui où l'on bâtit, rendu à part pour que l'appelant allume
    /// le plan. Ce qui ne se lit pas est REFUSÉ, en nommant le morceau :
    /// deviné, un niveau sans hauteur se poserait à une hauteur que
    /// personne n'a dite.
    pub fn depuis_texte(t: &str) -> Result<(Niveaux, Option<usize>), String> {
        let mut liste = Vec::new();
        let mut etoile = None;
        for morceau in t.split(';').map(str::trim).filter(|m| !m.is_empty()) {
            let (m, actif) = match morceau.strip_suffix('*') {
                Some(m) => (m.trim_end(), true),
                None => (morceau, false),
            };
            let Some((nom, y)) = m.rsplit_once(':') else {
                return Err(format!(
                    "« {morceau} » : il faut un nom et sa hauteur, « Étage 1:69 »"
                ));
            };
            let nom = nom.trim();
            if nom.is_empty() {
                return Err(format!("« {morceau} » : le niveau n'a pas de nom"));
            }
            let y = y
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("« {morceau} » : « {} » n'est pas une hauteur", y.trim()))?;
            if actif {
                if etoile.is_some() {
                    return Err("une seule étoile : on ne bâtit que sur un niveau à la fois".into());
                }
                etoile = Some(liste.len());
            }
            liste.push(Niveau {
                nom: nom.to_string(),
                y,
            });
        }
        if liste.is_empty() {
            return Err("aucun niveau — « Sol:64;Étage 1:69 »".into());
        }
        let niveaux = Niveaux {
            liste,
            actif: etoile.unwrap_or(0),
            ..Niveaux::default()
        };
        Ok((niveaux, etoile))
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

/// **Deux lettres pour un bloc sans icône** — la tuile d'un bloc que le pack
/// ne sait pas dessiner (un bloc du serveur quand son pack n'est pas là) :
/// les initiales des deux premiers mots qui comptent (« Encrier avec plume »
/// → « EP »), les deux premières lettres d'un mot seul (« Ardoise » →
/// « Ar »), « ? » s'il n'y a rien à lire.
pub fn monogramme(nom: &str) -> String {
    const PETITS: [&str; 18] = [
        "de", "du", "des", "d", "la", "le", "les", "l", "en", "et", "a", "à", "au", "aux", "avec",
        "sur", "of", "the",
    ];
    let mots: Vec<&str> = nom
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !PETITS.contains(&w.to_lowercase().as_str()))
        .collect();
    let majuscule = |c: char| c.to_uppercase().collect::<String>();
    match mots.as_slice() {
        [] => "?".to_string(),
        [seul] => {
            let mut c = seul.chars();
            let premiere = c.next().map(majuscule).unwrap_or_default();
            let seconde: String = c
                .next()
                .map(|x| x.to_lowercase().collect())
                .unwrap_or_default();
            premiere + &seconde
        }
        [a, b, ..] => {
            let initiale = |w: &str| w.chars().next().map(majuscule).unwrap_or_default();
            initiale(a) + &initiale(b)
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

// ── la forme posée au clic ──────────────────────────────────────────────────

/// **Les formes de l'outil Forme** — celles du *Shape* d'Axiom qu'un
/// constructeur prend le plus souvent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GenreDeForme {
    Sphere,
    /// La moitié HAUTE d'une sphère, posée sur sa base : la coupole d'une
    /// arène, le toit d'une tour.
    Dome,
    Cube,
    /// L'axe est vertical.
    Cylindre,
    /// Pointe en haut.
    Cone,
    /// Base carrée, pointe en haut.
    Pyramide,
    /// Un anneau autour de l'axe vertical.
    Tore,
}

impl GenreDeForme {
    pub const TOUS: [GenreDeForme; 7] = [
        GenreDeForme::Sphere,
        GenreDeForme::Dome,
        GenreDeForme::Cube,
        GenreDeForme::Cylindre,
        GenreDeForme::Cone,
        GenreDeForme::Pyramide,
        GenreDeForme::Tore,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            GenreDeForme::Sphere => "sphère",
            GenreDeForme::Dome => "dôme",
            GenreDeForme::Cube => "cube",
            GenreDeForme::Cylindre => "cylindre",
            GenreDeForme::Cone => "cône",
            GenreDeForme::Pyramide => "pyramide",
            GenreDeForme::Tore => "tore",
        }
    }

    /// Le nom précédé de son article — « une sphère », « un cône » : le
    /// journal dit « Poser une sphère ».
    pub const fn avec_article(self) -> &'static str {
        match self {
            GenreDeForme::Sphere => "une sphère",
            GenreDeForme::Dome => "un dôme",
            GenreDeForme::Cube => "un cube",
            GenreDeForme::Cylindre => "un cylindre",
            GenreDeForme::Cone => "un cône",
            GenreDeForme::Pyramide => "une pyramide",
            GenreDeForme::Tore => "un tore",
        }
    }

    /// **Le centre de la case `(u, v, w)` est-il dedans ?** Coordonnées
    /// NORMALISÉES : la boîte va de −1 à 1 sur chaque axe, `v` vers le haut.
    /// `pas_v` est la hauteur d'une case dans cette mesure (`2 / hauteur`) :
    /// les formes qui s'effilent en ont besoin pour garder une pointe.
    fn dedans(self, u: f64, v: f64, w: f64, pas: [f64; 3], taille: [u32; 3]) -> bool {
        // La hauteur depuis la BASE, de 0 à 1, au centre de la case.
        let t = (v + 1.0) / 2.0;
        match self {
            GenreDeForme::Sphere => u * u + v * v + w * w <= 1.0,
            GenreDeForme::Dome => u * u + t * t + w * w <= 1.0,
            GenreDeForme::Cube => true,
            GenreDeForme::Cylindre => u * u + w * w <= 1.0,
            GenreDeForme::Cone | GenreDeForme::Pyramide => {
                // Le rayon de l'étage se prend à son BAS : la base a toute sa
                // largeur, la dernière rangée garde un pas. Et la case du
                // centre (les quatre, en largeur paire) est TOUJOURS dedans —
                // sans elle, une pointe de largeur paire tomberait entre
                // quatre cases et l'étage du haut sortirait vide.
                let rayon = 1.0 - (t - pas[1] / 4.0);
                let centre = u.abs() <= pas[0] / 2.0 && w.abs() <= pas[2] / 2.0;
                centre
                    || if self == GenreDeForme::Cone {
                        u * u + w * w <= rayon * rayon
                    } else {
                        u.abs().max(w.abs()) <= rayon
                    }
            }
            GenreDeForme::Tore => {
                let (a, b) = tore_rayons(taille);
                let rho = (u * u + w * w).sqrt();
                let d = (rho - a) / b;
                d * d + v * v <= 1.0
            }
        }
    }
}

/// **La taille d'une forme aux tailles liées** : un seul nombre, la
/// largeur, et les PROPORTIONS de la forme. Un dôme, un cône et une pyramide
/// sont deux fois moins hauts que larges — une pyramide de neuf monte en
/// cinq marches, la pente d'un escalier ; un tore est épais d'un tiers de sa
/// largeur.
pub fn taille_liee(g: GenreDeForme, d: u32) -> [u32; 3] {
    let d = d.clamp(1, TAILLE_FORME_MAX);
    let h = match g {
        GenreDeForme::Sphere | GenreDeForme::Cube | GenreDeForme::Cylindre => d,
        GenreDeForme::Dome | GenreDeForme::Cone | GenreDeForme::Pyramide => d.div_ceil(2),
        GenreDeForme::Tore => (d / 3).max(1),
    };
    [d, h, d]
}

/// **Les deux rayons d'un tore** dans sa boîte de taille `s`, relatifs à sa
/// demi-largeur : celui du cercle que suit le centre du tube, et celui du
/// tube. Le tube est rond en BLOCS quand la boîte le permet — son
/// demi-diamètre horizontal vaut la demi-hauteur —, sans jamais dépasser
/// la moitié de la demi-largeur : au-delà, il passerait de l'autre côté de
/// l'axe. Une seule règle : les cases et l'aperçu la lisent tous les deux.
pub fn tore_rayons(s: [u32; 3]) -> (f64, f64) {
    let b = (f64::from(s[1].max(1)) / f64::from(s[0].min(s[2]).max(1))).min(0.5);
    (1.0 - b, b)
}

/// Le côté le plus grand qu'on accepte pour une forme, en blocs. Une forme
/// se construit case par case, à la souris : au-delà, c'est un `//set`.
pub const TAILLE_FORME_MAX: u32 = 256;

/// Où la forme se pose par rapport à la case visée — le *Pivot* d'Axiom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pivot {
    /// Elle SORT de la face visée : posée sur le sol, elle s'y assied ;
    /// contre un mur, elle s'y adosse. Creusée, elle entre dans la matière.
    SurLaFace,
    /// Elle se CENTRE sur la case : à moitié dans le sol — un cratère, une
    /// bulle enfoncée.
    Centree,
}

impl Pivot {
    pub const TOUS: [Pivot; 2] = [Pivot::SurLaFace, Pivot::Centree];

    pub const fn nom(self) -> &'static str {
        match self {
            Pivot::SurLaFace => "sur la face",
            Pivot::Centree => "centrée",
        }
    }
}

/// **Les réglages du pot de peinture** — le *Floodfill* d'Axiom, le
/// `//fill` et le `//fillr` de WorldEdit : jusqu'où la région s'étend, ce
/// qui la continue, et ce qu'on fait d'une région qui sort de la PORTÉE.
///
/// Les trois premiers sont des types du MOTEUR (`tf_ops::remplissage`) : la
/// fiche dessine leurs mots, le moteur les relit — aucune table ici qui
/// puisse diverger de la sienne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageRemplissage {
    pub etendue: tf_ops::remplissage::Etendue,
    pub ressemblance: tf_ops::remplissage::Ressemblance,
    /// **« Refuser » par défaut, à l'inverse du catalogue.** Une sélection,
    /// on l'a DESSINÉE : son bord est un mur voulu. La boîte de l'outil,
    /// personne ne l'a vue — remplir jusqu'à son bord poserait un cube de
    /// verre au milieu de la plaine, pour une porte restée ouverte.
    pub bord: tf_ops::remplissage::Bord,
    /// La demi-arête de la boîte autour du départ, en blocs.
    pub portee: u32,
}

/// La plus grande portée du pot : une boîte de 257 blocs d'arête, que
/// l'opération lit en entier, une case de marge comprise — 17,4 millions de
/// cases, 226 Mo tenus d'un coup (`OCTETS_REMPLISSAGE`), loin de la garde du
/// moteur. Au-delà, c'est une sélection qu'il faut dessiner.
pub const PORTEE_POT_MAX: u32 = 128;

impl Default for ReglageRemplissage {
    fn default() -> Self {
        ReglageRemplissage {
            etendue: Default::default(),
            ressemblance: Default::default(),
            bord: tf_ops::remplissage::Bord::Refuser,
            portee: 32,
        }
    }
}

impl ReglageRemplissage {
    /// **La boîte du geste** : la portée autour du départ, en cube, bornée à
    /// la hauteur du monde. `None` si le départ en sort — au-dessus du
    /// plafond, il n'y a rien à remplir qu'on puisse poser.
    pub fn boite(&self, depart: BlockPos, monde: tf_world::coords::Height) -> Option<BBox> {
        if depart.y < monde.min_y || depart.y > monde.max_y {
            return None;
        }
        let r = self.portee.clamp(1, PORTEE_POT_MAX) as i32;
        Some(BBox::new(
            BlockPos::new(
                depart.x.saturating_sub(r),
                depart.y.saturating_sub(r).max(monde.min_y),
                depart.z.saturating_sub(r),
            ),
            BlockPos::new(
                depart.x.saturating_add(r),
                depart.y.saturating_add(r).min(monde.max_y),
                depart.z.saturating_add(r),
            ),
        ))
    }

    /// Les paramètres de l'opération « remplissage » du catalogue, dans SES
    /// mots : le normaliseur les relit comme ceux d'une fiche.
    pub fn params(
        &self,
        bloc: &str,
        depart: BlockPos,
        face: tf_world::selection::Direction,
    ) -> tf_ops::catalogue::Params {
        use tf_ops::catalogue::{Params, Valeur};
        let mut p = Params::new();
        p.poser("bloc", Valeur::texte(bloc));
        p.poser("depart", Valeur::Vecteur([depart.x, depart.y, depart.z]));
        p.poser("etendue", Valeur::texte(self.etendue.nom()));
        p.poser("face", Valeur::Direction(face));
        p.poser("critere", Valeur::texte(self.ressemblance.nom()));
        p.poser("bord", Valeur::texte(self.bord.nom()));
        p
    }
}

/// **Les réglages de l'outil Forme.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageForme {
    pub genre: GenreDeForme,
    /// Largeur (x), hauteur (y), profondeur (z), en blocs — n'importe quelle
    /// taille, PAIRE comprise : une tour de huit est une tour de huit.
    pub taille: [u32; 3],
    /// Les trois tailles vont ensemble (le *Diameter* d'Axiom) ; décoché,
    /// chacune se règle seule (*Separate XYZ*).
    pub liees: bool,
    /// L'épaisseur de la coque, en blocs ; 0 = pleine.
    pub creux: u32,
    /// Creuse, la coque reste OUVERTE sur sa base — du côté de la face où
    /// elle se pose : un dôme sans plancher, une tour sans fond, une pièce
    /// adossée au mur qui la porte. Sans effet sur la sphère et le tore,
    /// qui n'ont pas de base.
    pub ouverte: bool,
    /// Ne remplir que l'AIR : ce qui est bâti reste (*Keep Existing*).
    pub garder: bool,
    pub pivot: Pivot,
}

impl Default for ReglageForme {
    fn default() -> Self {
        ReglageForme {
            genre: GenreDeForme::Sphere,
            taille: [9, 9, 9],
            liees: true,
            creux: 0,
            ouverte: true,
            garder: false,
            pivot: Pivot::SurLaFace,
        }
    }
}

impl ReglageForme {
    /// La taille SERRÉE : de 1 à [`TAILLE_FORME_MAX`] sur chaque axe.
    pub fn taille_serree(&self) -> [u32; 3] {
        self.taille.map(|t| t.clamp(1, TAILLE_FORME_MAX))
    }

    /// **La case locale `(i, j, k)` — de 0 à la taille exclue — est-elle de la
    /// forme ?** Une case l'est quand son CENTRE est dedans : c'est la
    /// convention de `//sphere`, et une sphère de taille impaire tombe case
    /// pour case sur celle de WorldEdit (croisé au moteur dans les tests).
    ///
    /// Creuse, c'est la même forme MOINS elle-même posée dans la boîte
    /// rétrécie de `creux` de chaque côté : la coque a l'épaisseur demandée
    /// le long de chaque axe, plancher et plafond compris. Ouverte, la boîte
    /// intérieure descend jusqu'à la base : plus de plancher.
    pub fn contient(&self, i: u32, j: u32, k: u32) -> bool {
        let s = self.taille_serree();
        if i >= s[0] || j >= s[1] || k >= s[2] {
            return false;
        }
        if !dedans_la_boite(self.genre, [i, j, k], s) {
            return false;
        }
        let e = self.creux;
        if e == 0 {
            return true;
        }
        let bas = if self.ouverte && self.a_une_base() {
            0
        } else {
            e
        };
        let interieur = [
            s[0].saturating_sub(2 * e),
            s[1].saturating_sub(e.saturating_add(bas)),
            s[2].saturating_sub(2 * e),
        ];
        if interieur.contains(&0) {
            return true;
        }
        match [i.checked_sub(e), j.checked_sub(bas), k.checked_sub(e)] {
            [Some(a), Some(b), Some(c)] => !dedans_la_boite(self.genre, [a, b, c], interieur),
            _ => true,
        }
    }

    /// **Le point `p` est-il dans la forme ?** — `contient` pour un point
    /// quelconque de la boîte, en cases (le centre de la case `i` est à
    /// `i + ½`) : la même forme, la même coque, jugée plus finement. C'est ce
    /// que les huitièmes échantillonnent.
    pub fn contient_point(&self, p: [f64; 3]) -> bool {
        let s = self.taille_serree();
        if !dedans_la_boite_point(self.genre, p, s) {
            return false;
        }
        let e = self.creux;
        if e == 0 {
            return true;
        }
        let bas = if self.ouverte && self.a_une_base() {
            0
        } else {
            e
        };
        let interieur = [
            s[0].saturating_sub(2 * e),
            s[1].saturating_sub(e.saturating_add(bas)),
            s[2].saturating_sub(2 * e),
        ];
        if interieur.contains(&0) {
            return true;
        }
        let q = [
            p[0] - f64::from(e),
            p[1] - f64::from(bas),
            p[2] - f64::from(e),
        ];
        !dedans_la_boite_point(self.genre, q, interieur)
    }

    /// **La forme posée dans `boite`, au HUITIÈME près** : ses cases, et pour
    /// celles du bord — une case dont une voisine, même en diagonale, n'est
    /// pas de la forme, et ces voisines —, les huitièmes dont le CENTRE est
    /// dans la forme (`contient_point`). Ce qu'il faut à « Poser en formes »
    /// pour habiller le dessus, les flancs ET le dessous.
    pub fn huitiemes_dans(
        &self,
        boite: &BBox,
        haut: [i32; 3],
    ) -> Option<tf_ops::huitiemes::Huitiemes> {
        let cases = self.cases_dans(boite, haut)?;
        let (axes, renverse) = axes_de_forme(haut)?;
        let s = self.taille_serree();
        // Un point du monde, en cases depuis le coin de la boîte, dans le
        // repère de la forme — la même règle que `cases_dans`, en réels.
        let dedans = |o: [f64; 3]| {
            let j = o[axes[1]];
            let j = if renverse { f64::from(s[1]) - j } else { j };
            self.contient_point([o[axes[0]], j, o[axes[2]]])
        };
        Some(habiller_le_bord(cases, boite, |c, (ox, oy, oz)| {
            dedans([
                f64::from(c.x - boite.min.x) + 0.25 + 0.5 * f64::from(ox),
                f64::from(c.y - boite.min.y) + 0.25 + 0.5 * f64::from(oy),
                f64::from(c.z - boite.min.z) + 0.25 + 0.5 * f64::from(oz),
            ])
        }))
    }

    /// La forme a-t-elle une BASE plate, en bas de sa boîte — ce qu'une
    /// coque peut laisser ouvert ? La sphère et le tore n'en ont pas.
    pub const fn a_une_base(&self) -> bool {
        !matches!(self.genre, GenreDeForme::Sphere | GenreDeForme::Tore)
    }

    /// **Les cases de la forme posée dans `boite`, sa hauteur le long de
    /// `haut`.** Ligne par ligne le long de x : chaque suite de cases dedans
    /// part d'un coup (`inserer_rangee`), donc une forme pleine coûte ses
    /// rangées et pas ses cases.
    ///
    /// `None` si `haut` n'est pas un pas unitaire, ou si la boîte n'a pas la
    /// taille de la forme couchée ainsi — les deux viennent de
    /// [`placer_forme`], qui ne peut pas se tromper ; un appelant qui
    /// fabriquerait l'un sans l'autre, si.
    pub fn cases_dans(&self, boite: &BBox, haut: [i32; 3]) -> Option<Ensemble> {
        let (axes, renverse) = axes_de_forme(haut)?;
        let s = self.taille_serree();
        let w = taille_monde(s, haut)?;
        let (bx, by, bz) = boite.size();
        if [bx, by, bz] != w {
            return None;
        }
        let mut e = Ensemble::new();
        for y in 0..w[1] {
            for z in 0..w[2] {
                let mut debut: Option<u32> = None;
                for x in 0..=w[0] {
                    let pris = x < w[0] && {
                        let o = [x, y, z];
                        let j = o[axes[1]];
                        let j = if renverse { s[1] - 1 - j } else { j };
                        self.contient(o[axes[0]], j, o[axes[2]])
                    };
                    match (pris, debut) {
                        (true, None) => debut = Some(x),
                        (false, Some(d)) => {
                            // Dans la boîte, qui est une `BBox` valide : les
                            // sommes tiennent en `i32`.
                            e.inserer_rangee(
                                boite.min.y + y as i32,
                                boite.min.z + z as i32,
                                boite.min.x + d as i32,
                                boite.min.x + x as i32 - 1,
                            );
                            debut = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        Some(e)
    }
}

/// **Les axes du MONDE que prennent la largeur, la hauteur et la profondeur
/// d'une forme dont la hauteur suit `haut`** — et si elle y est renversée.
///
/// Posée sur un sol, rien ne change. Sous un plafond, la hauteur descend : un
/// cône PEND. Contre un mur, elle sort du mur : une pyramide y pointe comme
/// une pique, un dôme y fait une abside. La largeur reste horizontale tant
/// qu'elle le peut, la profondeur prend ce qui reste.
///
/// `None` si `haut` n'est pas un pas unitaire le long d'un axe.
pub fn axes_de_forme(haut: [i32; 3]) -> Option<([usize; 3], bool)> {
    let (axe, positif) = match haut {
        [n, 0, 0] if n.abs() == 1 => (0, n > 0),
        [0, n, 0] if n.abs() == 1 => (1, n > 0),
        [0, 0, n] if n.abs() == 1 => (2, n > 0),
        _ => return None,
    };
    let axes = match axe {
        0 => [2, 0, 1],
        1 => [0, 1, 2],
        _ => [0, 2, 1],
    };
    Some((axes, !positif))
}

/// La taille dans le MONDE — x, y, z — d'une forme de `taille` (largeur,
/// hauteur, profondeur) couchée le long de `haut`.
pub fn taille_monde(taille: [u32; 3], haut: [i32; 3]) -> Option<[u32; 3]> {
    let (axes, _) = axes_de_forme(haut)?;
    let mut w = [0; 3];
    for (k, a) in axes.into_iter().enumerate() {
        w[a] = taille[k];
    }
    Some(w)
}

/// **Où la forme se pose, et couchée comment** : sa boîte dans le monde et
/// la direction de sa hauteur.
///
/// - `case` est la case visée, `pose` celle d'avant — la voisine par la face
///   touchée ; `dehors = pose − case` sort donc de la matière.
/// - Sur la face, POSER part de `pose` et monte le long de `dehors` : la
///   forme s'assied sur ce qu'on vise. CREUSER part de `case` et entre dans
///   la matière : sa base est à la surface, sa pointe au fond — un dôme
///   creusé dans le sol est une cuvette, un cône un entonnoir.
/// - Centrée, la boîte se centre sur `case`, debout.
///
/// `None` si les deux cases ne sont pas voisines par une face, ou si la boîte
/// sortait des coordonnées qu'un bloc peut avoir.
pub fn placer_forme(
    r: &ReglageForme,
    case: tf_world::coords::BlockPos,
    pose: tf_world::coords::BlockPos,
    creuser: bool,
) -> Option<(BBox, [i32; 3])> {
    let dehors = [
        pose.x.checked_sub(case.x)?,
        pose.y.checked_sub(case.y)?,
        pose.z.checked_sub(case.z)?,
    ];
    let (appui, haut) = match r.pivot {
        Pivot::SurLaFace if creuser => (case, dehors.map(|d| -d)),
        Pivot::SurLaFace => (pose, dehors),
        Pivot::Centree => (case, [0, 1, 0]),
    };
    let taille = taille_monde(r.taille_serree(), haut)?;
    Some((boite_de_forme(taille, appui, haut, r.pivot)?, haut))
}

/// **Le bord d'une forme au huitième près** : ses `cases` pleines, et pour
/// chaque case du bord — dont une voisine, même en diagonale, n'est pas de
/// la forme — et chacune de ces voisines prise dans `boite`, les huitièmes
/// que `dedans` retient, par case et par huitième `(x, y, z)`. Une case que
/// la forme remplit avec toutes ses voisines reste pleine sans rien juger.
pub fn habiller_le_bord(
    cases: Ensemble,
    boite: &BBox,
    dedans: impl Fn(BlockPos, (u8, u8, u8)) -> bool,
) -> tf_ops::huitiemes::Huitiemes {
    use tf_ops::huitiemes::{bit, Huitiemes};
    let mut a_juger: Vec<BlockPos> = Vec::new();
    let mut vues = std::collections::HashSet::new();
    for c in cases.cases() {
        let mut bord = false;
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let q = BlockPos::new(c.x + dx, c.y + dy, c.z + dz);
                    if cases.contient(q) {
                        continue;
                    }
                    bord = true;
                    if boite.contains(q) && vues.insert(q) {
                        a_juger.push(q);
                    }
                }
            }
        }
        if bord && vues.insert(c) {
            a_juger.push(c);
        }
    }
    let mut h = Huitiemes::depuis_cases(cases);
    for c in a_juger {
        let mut m = 0u8;
        for o in 0..8u8 {
            let (ox, oy, oz) = (o & 1, o >> 2, (o >> 1) & 1);
            if dedans(c, (ox, oy, oz)) {
                m |= bit(ox, oy, oz);
            }
        }
        h.poser(c, m);
    }
    h
}

/// Le point `c` d'une boîte de taille `s` est-il dans la forme PLEINE ?
/// `dedans_la_boite`, pour un point quelconque — le centre de la case `i`
/// est à `i + ½`, donc les deux se lisent exactement pareil.
fn dedans_la_boite_point(g: GenreDeForme, c: [f64; 3], s: [u32; 3]) -> bool {
    if (0..3).any(|k| c[k] < 0.0 || c[k] >= f64::from(s[k])) {
        return false;
    }
    let n = |c: f64, s: u32| (2.0 * c - f64::from(s)) / f64::from(s);
    let pas = s.map(|t| 2.0 / f64::from(t));
    g.dedans(n(c[0], s[0]), n(c[1], s[1]), n(c[2], s[2]), pas, s)
}

/// La case `c` d'une boîte de taille `s` est-elle dans la forme PLEINE ?
/// Hors de la boîte, jamais : un cube ou un cylindre ne lisent pas toutes
/// les coordonnées, et l'intérieur d'une coque déborderait de la sienne.
fn dedans_la_boite(g: GenreDeForme, c: [u32; 3], s: [u32; 3]) -> bool {
    if c[0] >= s[0] || c[1] >= s[1] || c[2] >= s[2] {
        return false;
    }
    // Le centre de la case, de −1 à 1 : `(2c + 1 − s) / s`. Exactement
    // symétrique — `c` et `s − 1 − c` donnent deux opposés exacts, donc la
    // forme l'est aussi, sans un ulp de travers.
    let n = |c: u32, s: u32| (2.0 * f64::from(c) + 1.0 - f64::from(s)) / f64::from(s);
    let pas = s.map(|t| 2.0 / f64::from(t));
    g.dedans(n(c[0], s[0]), n(c[1], s[1]), n(c[2], s[2]), pas, s)
}

/// **La boîte où la forme se pose** — `taille` est sa taille dans le MONDE
/// (x, y, z), `appui` la case d'où elle part, `normale` le pas unitaire le
/// long duquel elle s'éloigne.
///
/// Sur la face, elle commence à `appui` et s'éloigne le long de la normale ;
/// sur les deux autres axes, elle se centre sur lui — en taille paire, la
/// case de plus va du côté positif. Centrée, elle se centre sur les trois.
///
/// `None` si elle sortait des coordonnées qu'un bloc peut avoir, ou si la
/// normale n'est pas un pas unitaire le long d'un axe.
pub fn boite_de_forme(
    taille: [u32; 3],
    appui: tf_world::coords::BlockPos,
    normale: [i32; 3],
    pivot: Pivot,
) -> Option<BBox> {
    let axe = match normale {
        [n, 0, 0] if n.abs() == 1 => 0,
        [0, n, 0] if n.abs() == 1 => 1,
        [0, 0, n] if n.abs() == 1 => 2,
        _ => return None,
    };
    let a = [appui.x, appui.y, appui.z].map(i64::from);
    let s = taille.map(|t| i64::from(t.clamp(1, TAILLE_FORME_MAX)));
    let mut min = [0i64; 3];
    for k in 0..3 {
        min[k] = if pivot == Pivot::SurLaFace && k == axe {
            if normale[k] > 0 {
                a[k]
            } else {
                a[k] - (s[k] - 1)
            }
        } else {
            a[k] - (s[k] - 1) / 2
        };
    }
    let c = |v: i64| i32::try_from(v).ok();
    let p = |v: [i64; 3]| -> Option<tf_world::coords::BlockPos> {
        Some(tf_world::coords::BlockPos::new(
            c(v[0])?,
            c(v[1])?,
            c(v[2])?,
        ))
    };
    Some(BBox::new(
        p(min)?,
        p([min[0] + s[0] - 1, min[1] + s[1] - 1, min[2] + s[2] - 1])?,
    ))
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
    /// Page précédente et page suivante : la couche de Litematica, qu'on
    /// monte et descend sans lâcher la souris.
    PageHaut,
    PageBas,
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
            Touche::PageHaut => "Page ↑".into(),
            Touche::PageBas => "Page ↓".into(),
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
    /// Passer au mode de tracé suivant : points, rectangle, ellipse,
    /// cercle, polygone.
    BasculerTrace,
    /// **Entrer dans la vue en plan, ou en sortir** — F5, la touche qui
    /// change de vue dans le jeu.
    VueEnPlan,
    /// **Entrer dans l'élévation, ou en sortir** — F6, à côté du plan.
    VueEnElevation,
    /// **Ranger le presse-papiers dans la bibliothèque** — le Ctrl+P
    /// d'Axiom, qui ouvre son *Create Blueprint*.
    RangerPlan,
    /// **Enregistrer une vue là où l'on est** — le « + » des onglets de
    /// vues, le *New View* d'Axiom.
    NouvelleVue,
    /// **Aller à la vue `n`** (0..9), comme Ctrl+1 … 9 va à un onglet de
    /// navigateur.
    Vue(usize),
    /// **Tourner autour du point sous la souris, ou revenir au vol** — F7,
    /// à côté des deux autres vues : la caméra de la CAO, choisie.
    Orbite,
    /// **Monter la couche d'un bloc** — le plan de référence, et la coupe
    /// qu'il porte. Page ↑, comme la couche de Litematica.
    MonterCouche,
    /// La descendre d'un bloc — Page ↓.
    DescendreCouche,
    /// **Couper la vue 3D au-dessus de la couche, ou la découvrir** — F8.
    CouperLaVue,
}

impl Action {
    /// **Ce qu'une touche tenue répète.** Annuler en rafale est un geste
    /// connu ; remplir en rafale enverrait dix fois la même opération, et
    /// une case de la barre tenue n'a rien à répéter.
    pub const fn se_repete(self) -> bool {
        matches!(
            self,
            Action::Annuler
                | Action::Refaire
                | Action::RetirerPoint
                | Action::MonterCouche
                | Action::DescendreCouche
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
    /// **Ce que l'aide en dit**, précédé du MODE où l'action fait passer —
    /// « Monde · Peindre », « Dessin · Mur ». Le mode se lit sur l'outil
    /// (`Outil::mode`), jamais recopié dans le texte : deux tables finiraient
    /// par se contredire.
    pub fn libelle(&self) -> String {
        match mode_de_l_action(self.action) {
            Some(m) => format!("{} · {}", crate::etat::nom_du_mode(m), self.texte),
            None => self.texte.to_string(),
        }
    }

    /// La combinaison, telle que le menu l'écrit : « Ctrl+F ».
    pub fn combinaison(&self) -> String {
        if self.ctrl {
            format!("Ctrl+{}", self.touche.nom())
        } else {
            self.touche.nom()
        }
    }
}

/// **Le mode où fait passer une action** : un outil de sélection est au
/// Monde, un outil au mode qui est le sien ; le reste ne change pas de mode.
pub fn mode_de_l_action(a: Action) -> Option<tf_render::controles::Mode> {
    match a {
        Action::Selection(_) => Some(tf_render::controles::Mode::Edition),
        Action::Outil(o) => Some(o.mode()),
        _ => None,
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
pub const RACCOURCIS: [Raccourci; 71] = [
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
        Touche::Lettre('p'),
        true,
        Action::RangerPlan,
        "Ranger le presse-papiers dans la bibliothèque de plans",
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
        "Sélection en boîte",
    ),
    r(
        Touche::Lettre('b'),
        false,
        Action::Selection(OutilSelection::Baguette),
        "Baguette magique",
    ),
    r(
        Touche::Lettre('u'),
        false,
        Action::Selection(OutilSelection::Pinceau),
        "Pinceau de sélection",
    ),
    r(
        Touche::Lettre('l'),
        false,
        Action::Selection(OutilSelection::Lasso),
        "Lasso",
    ),
    r(
        Touche::Lettre('p'),
        false,
        Action::Outil(crate::etat::Outil::Tirer),
        "Pousser-tirer une face",
    ),
    r(
        Touche::Lettre('v'),
        false,
        Action::Outil(crate::etat::Outil::Deplacer),
        "Déplacer la sélection et ce qu'elle contient",
    ),
    r(
        Touche::Lettre('o'),
        false,
        Action::Outil(crate::etat::Outil::Poser),
        "Poser un bloc",
    ),
    r(
        Touche::Lettre('e'),
        false,
        Action::Outil(crate::etat::Outil::Casser),
        "Casser un bloc",
    ),
    r(
        Touche::Lettre('i'),
        false,
        Action::Outil(crate::etat::Outil::Peindre),
        "Peindre",
    ),
    // Le dégradé est une PEINTURE : la lettre du pinceau, avec Ctrl — les
    // lettres sans Ctrl sont toutes prises.
    r(
        Touche::Lettre('i'),
        true,
        Action::Outil(crate::etat::Outil::Degrade),
        "Dégradé : des blocs dans l'ordre, du départ à l'arrivée",
    ),
    // Le bruit aussi : Ctrl+B, B comme bruit — B seul reste la baguette.
    r(
        Touche::Lettre('b'),
        true,
        Action::Outil(crate::etat::Outil::Bruit),
        "Bruit : des blocs tirés par un champ, chacun sa part",
    ),
    // Le pot de peinture : Ctrl+G, le G du pot chez Photoshop — toutes les
    // lettres seules sont prises, ou servent au vol.
    r(
        Touche::Lettre('g'),
        true,
        Action::Outil(crate::etat::Outil::PotDePeinture),
        "Pot de peinture : ce qui est relié au départ et lui ressemble",
    ),
    r(
        Touche::Lettre('u'),
        true,
        Action::Outil(crate::etat::Outil::Tampon),
        "Tampon : poser d'un clic, tourné au hasard, et recommencer",
    ),
    r(
        Touche::Lettre('k'),
        false,
        Action::Outil(crate::etat::Outil::Sculpter),
        "Sculpter : ajouter, creuser, lisser",
    ),
    // Le relief est une SCULPTURE du terrain : la lettre du pinceau de
    // sculpture, avec Ctrl.
    r(
        Touche::Lettre('k'),
        true,
        Action::Outil(crate::etat::Outil::Relief),
        "Relief : élever, abaisser, aplanir le terrain",
    ),
    // Ctrl+H : H comme « hauteur » — une rampe ne fait que ça, d'un point
    // à l'autre. H seul reste la porte.
    r(
        Touche::Lettre('h'),
        true,
        Action::Outil(crate::etat::Outil::Pente),
        "Pente : le terrain sur la rampe entre deux points",
    ),
    r(
        Touche::Lettre('f'),
        false,
        Action::Outil(crate::etat::Outil::Forme),
        "Forme : sphère, dôme, cylindre… posée d'un clic",
    ),
    r(
        Touche::Lettre('y'),
        false,
        Action::Outil(crate::etat::Outil::Texte),
        "Texte : des lettres en blocs, écrites ou gravées",
    ),
    // Toutes les lettres sans Ctrl sont prises (vingt outils, plus les six
    // du vol) : le chemin prend Ctrl+L, la lettre du lasso — c'est une
    // LIGNE qu'on trace.
    r(
        Touche::Lettre('l'),
        true,
        Action::Outil(crate::etat::Outil::Chemin),
        "Chemin : des nœuds, une courbe, un rayon",
    ),
    r(
        Touche::Lettre('x'),
        false,
        Action::Outil(crate::etat::Outil::Extruder),
        "Extruder une face : la pousser ou la tirer",
    ),
    // Le volume prend Ctrl+O : un VOLUME se pose, comme le bloc de O. Les
    // autres lettres libres avec Ctrl (S, A, W, Q) se tapent par réflexe —
    // enregistrer, tout choisir, fermer, quitter — et changer d'outil sur
    // un réflexe perdrait le tracé en cours.
    r(
        Touche::Lettre('o'),
        true,
        Action::Outil(crate::etat::Outil::Volume),
        "Volume : tracer une face, puis la pousser-tirer",
    ),
    // S comme SUIVRE — et Ctrl, parce que toutes les lettres seules sont
    // prises ou servent au vol. « Écrire dans la save » n'a délibérément
    // aucun raccourci : Ctrl+S par réflexe ne peut que changer d'outil.
    r(
        Touche::Lettre('s'),
        true,
        Action::Outil(crate::etat::Outil::Suivre),
        "Suivre : balayer la sélection le long d'un tracé",
    ),
    r(
        Touche::Lettre('m'),
        false,
        Action::Outil(crate::etat::Outil::Mur),
        "Mur",
    ),
    r(
        Touche::Lettre('n'),
        false,
        Action::Outil(crate::etat::Outil::Dalle),
        "Dalle",
    ),
    r(
        Touche::Lettre('h'),
        false,
        Action::Outil(crate::etat::Outil::Ouverture),
        "Porte ou fenêtre dans un mur",
    ),
    r(
        Touche::Lettre('t'),
        false,
        Action::Outil(crate::etat::Outil::Toit),
        "Toit",
    ),
    r(
        Touche::Lettre('g'),
        false,
        Action::Outil(crate::etat::Outil::Composant),
        "Composant",
    ),
    r(
        Touche::Lettre('j'),
        false,
        Action::Outil(crate::etat::Outil::Metre),
        "Mètre : mesurer entre deux cases",
    ),
    // Ctrl+N : N comme « note ». N seul reste la dalle.
    r(
        Touche::Lettre('n'),
        true,
        Action::Outil(crate::etat::Outil::Note),
        "Note : un texte et sa flèche sur une face",
    ),
    // Ctrl+E : E comme « en miroir ». Ctrl+M est déjà « retourner », et
    // c'est lui qui change les miroirs une fois l'outil en main.
    r(
        Touche::Lettre('e'),
        true,
        Action::Outil(crate::etat::Outil::Symetrie),
        "Symétrie : un nœud, des miroirs, une rotation",
    ),
    r(
        Touche::Lettre('r'),
        false,
        Action::BasculerTrace,
        "Tracer par points, en rectangle, en ellipse, en cercle ou en polygone",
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
    r(
        Touche::Fonction(6),
        false,
        Action::VueEnElevation,
        "Élévation face au regard, coupée verticalement — ou retour au vol",
    ),
    r(
        Touche::Fonction(7),
        false,
        Action::Orbite,
        "Tourner autour du point sous la souris — ou revenir au vol libre",
    ),
    r(
        Touche::Fonction(8),
        false,
        Action::CouperLaVue,
        "Couper la vue 3D au-dessus de la couche — ou la découvrir",
    ),
    r(
        Touche::PageHaut,
        false,
        Action::MonterCouche,
        "Monter la couche d'un bloc — le plan, et la coupe qu'il porte",
    ),
    r(
        Touche::PageBas,
        false,
        Action::DescendreCouche,
        "Descendre la couche d'un bloc — le plan, et la coupe qu'il porte",
    ),
    r(
        Touche::Lettre('t'),
        true,
        Action::NouvelleVue,
        "Enregistrer une vue, là où l'on est",
    ),
    r(Touche::Chiffre(1), true, Action::Vue(0), "Aller à la vue 1"),
    r(Touche::Chiffre(2), true, Action::Vue(1), "Aller à la vue 2"),
    r(Touche::Chiffre(3), true, Action::Vue(2), "Aller à la vue 3"),
    r(Touche::Chiffre(4), true, Action::Vue(3), "Aller à la vue 4"),
    r(Touche::Chiffre(5), true, Action::Vue(4), "Aller à la vue 5"),
    r(Touche::Chiffre(6), true, Action::Vue(5), "Aller à la vue 6"),
    r(Touche::Chiffre(7), true, Action::Vue(6), "Aller à la vue 7"),
    r(Touche::Chiffre(8), true, Action::Vue(7), "Aller à la vue 8"),
    r(Touche::Chiffre(9), true, Action::Vue(8), "Aller à la vue 9"),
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

// ── le double-clic de molette ───────────────────────────────────────────────

/// Deux pressions séparées d'au plus ce temps font un double-clic — le
/// réglage par défaut de Windows, un peu moins large.
pub const DOUBLE_CLIC_MS: u64 = 450;

/// … et d'au plus cette distance, en pixels PHYSIQUES : quatre pixels chez
/// Windows, un peu plus sur un écran dense.
pub const DOUBLE_CLIC_PX: f32 = 6.0;

/// **Le double-clic de la molette** — le geste de SketchUp qui choisit le
/// point qu'on regarde, ici celui autour duquel on tourne. Pur : l'heure et
/// la place lui sont DONNÉES, donc il se teste sans souris.
///
/// Une pression qui a servi à un double-clic n'en recommence pas un : trois
/// pressions rapides font UN double-clic, pas deux.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DoubleClic {
    derniere: Option<(u64, [f32; 2])>,
}

impl DoubleClic {
    /// Une pression à `t_ms`, en `ou` : rend vrai si elle FAIT un
    /// double-clic avec la précédente.
    pub fn presser(&mut self, t_ms: u64, ou: [f32; 2]) -> bool {
        let double = self.derniere.is_some_and(|(t, p)| {
            t_ms.saturating_sub(t) <= DOUBLE_CLIC_MS
                && (p[0] - ou[0]).hypot(p[1] - ou[1]) <= DOUBLE_CLIC_PX
        });
        self.derniere = (!double).then_some((t_ms, ou));
        double
    }
}

// ── la symétrie ─────────────────────────────────────────────────────────────

/// **Le réglage de la symétrie** — le [*Setup Symmetry*](https://axiomdocs.moulberry.com/builder/buildertools/setupsymmetry.html)
/// d'Axiom : un NŒUD, des miroirs, une rotation. Il survit aux changements
/// d'outil : on pose le nœud, puis on peint, on sculpte, on pose des formes
/// — et chaque geste se répète sur ses images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageSymetrie {
    /// Le nœud, en DEMI-blocs ([`tf_ops::Symetrie`]) ; `None` : pas de
    /// symétrie.
    pub centre: Option<[i64; 3]>,
    /// Éteinte, elle garde son nœud — gris dans la vue, jaune allumée, comme
    /// chez Axiom.
    pub active: bool,
    /// Le miroir est-ouest : `x → −x` autour du nœud.
    pub miroir_x: bool,
    /// Le miroir nord-sud : `z → −z`.
    pub miroir_z: bool,
    /// La rotation autour de la verticale : 1 (aucune), 2 (le demi-tour) ou 4
    /// (le quart de tour).
    pub ordre: u8,
}

impl Default for ReglageSymetrie {
    /// Le miroir est-ouest : le cas de presque tout bâtiment, et celui
    /// qu'Axiom propose d'abord.
    fn default() -> Self {
        ReglageSymetrie {
            centre: None,
            active: true,
            miroir_x: true,
            miroir_z: false,
            ordre: 1,
        }
    }
}

impl ReglageSymetrie {
    /// Les rotations qu'une grille de blocs connaît.
    pub const ORDRES: [u8; 3] = [1, 2, 4];

    /// **La symétrie que les gestes reçoivent** : `None` sans nœud, éteinte,
    /// ou quand elle ne répète rien ; une erreur si le réglage ne tient pas.
    pub fn symetrie(&self) -> Option<Result<tf_ops::Symetrie, String>> {
        let c = self.centre.filter(|_| self.active)?;
        match tf_ops::Symetrie::nouvelle(c, self.miroir_x, self.miroir_z, self.ordre) {
            Ok(s) if s.est_triviale() => None,
            r => Some(r),
        }
    }

    /// Le réglage tient-il ? Sans nœud, tout tient : le nœud se pose après.
    pub fn verifier(&self) -> Result<(), String> {
        match self.centre {
            None => Ok(()),
            Some(c) => {
                tf_ops::Symetrie::nouvelle(c, self.miroir_x, self.miroir_z, self.ordre).map(|_| ())
            }
        }
    }

    /// Combien d'exemplaires d'un geste, l'original compris — ce que le
    /// réglage FERAIT, nœud posé ou non.
    pub fn nombre(&self) -> usize {
        // Le centre (0, 0) tient pour toute rotation : seul le GROUPE compte.
        tf_ops::Symetrie::nouvelle([0; 3], self.miroir_x, self.miroir_z, self.ordre)
            .map(|s| s.nombre())
            .unwrap_or(1)
    }

    /// **Ctrl+R, l'outil en main** : la rotation suivante — aucune, le
    /// demi-tour, le quart de tour. Le quart de tour se SAUTE quand le nœud
    /// est au milieu d'une arête, où il ne retomberait pas sur la grille :
    /// rester bloqué sur un refus ferait croire la touche cassée. Rend vrai
    /// s'il a été sauté.
    pub fn rotation_suivante(&mut self) -> bool {
        self.ordre = match self.ordre {
            1 => 2,
            2 => 4,
            _ => 1,
        };
        if self.ordre == 4 && self.verifier().is_err() {
            self.ordre = 1;
            return true;
        }
        false
    }

    /// **Ctrl+M, l'outil en main** : les miroirs suivants — est-ouest,
    /// nord-sud, les deux, aucun.
    pub fn miroirs_suivants(&mut self) {
        (self.miroir_x, self.miroir_z) = match (self.miroir_x, self.miroir_z) {
            (true, false) => (false, true),
            (false, true) => (true, true),
            (true, true) => (false, false),
            (false, false) => (true, false),
        };
    }

    /// **Un réglage TAPÉ** — l'option `--symetrie` de la capture : le nœud en
    /// blocs (`10.5,64,-3` : un nœud tombe sur un bloc ou un demi-bloc), puis
    /// ses miroirs (`x`, `z`), sa rotation (`2`, `4`) ou `eteinte`, dans
    /// n'importe quel ordre. Sans miroir ni rotation : le réglage par défaut.
    /// Ce qui ne se lit pas est REFUSÉ et nommé — une capture qui montrerait
    /// un autre réglage que celui tapé ne prouverait rien.
    pub fn depuis_texte(texte: &str) -> Result<ReglageSymetrie, String> {
        let mut mots = texte
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|m| !m.is_empty());
        let mut centre = [0i64; 3];
        for (k, axe) in ["x", "y", "z"].into_iter().enumerate() {
            let m = mots
                .next()
                .ok_or_else(|| format!("le nœud : il manque {axe} (« x,y,z », en blocs)"))?;
            let v: f64 = m
                .parse()
                .map_err(|_| format!("« {m} » n'est pas une coordonnée"))?;
            let d = v * 2.0;
            if !d.is_finite() || d.fract() != 0.0 {
                return Err(format!(
                    "« {m} » : un nœud tombe sur un bloc ou un demi-bloc (10 ou 10.5)"
                ));
            }
            centre[k] = d as i64;
        }
        let mut r = ReglageSymetrie {
            centre: Some(centre),
            ..ReglageSymetrie::default()
        };
        let (mut regle, mut mx, mut mz, mut ordre) = (false, false, false, 1);
        for m in mots {
            match m.to_lowercase().as_str() {
                "x" => mx = true,
                "z" => mz = true,
                "2" => ordre = 2,
                "4" => ordre = 4,
                "eteinte" | "éteinte" => {
                    r.active = false;
                    continue;
                }
                autre => {
                    return Err(format!(
                        "« {autre} » : un miroir (x, z), une rotation (2, 4) ou « eteinte »"
                    ))
                }
            }
            regle = true;
        }
        if regle {
            (r.miroir_x, r.miroir_z, r.ordre) = (mx, mz, ordre);
        }
        r.verifier()?;
        Ok(r)
    }

    /// Ce que le réglage fait, en mots : « miroir est-ouest + quart de tour
    /// · ×8 ».
    pub fn resume(&self) -> String {
        let mut parts = Vec::new();
        match (self.miroir_x, self.miroir_z) {
            (true, true) => parts.push("deux miroirs"),
            (true, false) => parts.push("miroir est-ouest"),
            (false, true) => parts.push("miroir nord-sud"),
            (false, false) => {}
        }
        match self.ordre {
            2 => parts.push("demi-tour"),
            4 => parts.push("quart de tour"),
            _ => {}
        }
        if parts.is_empty() {
            return "rien à répéter".into();
        }
        format!("{} · ×{}", parts.join(" + "), self.nombre())
    }
}

/// **Le nœud de symétrie que la souris désigne** — Axiom pose le sien sur
/// une face, une arête ou un coin. En DEMI-blocs : sur l'axe de la face
/// visée, son PLAN ; sur les deux autres, le point touché ramené au plus
/// proche demi-bloc — le milieu de la face dans sa moitié centrale, le bord
/// au-delà. Neuf positions par face : son milieu, ceux de ses quatre arêtes,
/// ses quatre coins.
///
/// `face` : l'axe de la face visée et son côté (`true` : celle des plus
/// grandes coordonnées, le haut d'un bloc pour l'axe vertical). Sans face —
/// un rayon parti de l'intérieur d'un solide —, le milieu de la case.
pub fn noeud_de_symetrie(case: [i32; 3], face: Option<(usize, bool)>, point: [f32; 3]) -> [i64; 3] {
    let mut n = [0i64; 3];
    for k in 0..3 {
        let bas = 2 * case[k] as i64;
        n[k] = bas
            + match face {
                None => 1,
                Some((axe, positif)) if axe == k => {
                    if positif {
                        2
                    } else {
                        0
                    }
                }
                Some(_) => {
                    // Le point touché, DANS la case : un flottant ne doit pas
                    // désigner la case voisine pour un arrondi.
                    let f = point[k] - case[k] as f32;
                    if f < 0.25 {
                        0
                    } else if f < 0.75 {
                        1
                    } else {
                        2
                    }
                }
            };
    }
    n
}

/// Un nœud en blocs, pour un écran : `10,5 · 64 · −3`.
pub fn nom_du_noeud(n: [i64; 3]) -> String {
    let demi = |v: i64| {
        if v.rem_euclid(2) == 0 {
            format!("{}", v.div_euclid(2))
        } else {
            let e = v.div_euclid(2);
            // −1 en demi-blocs vaut −0,5 : la partie entière par plancher est
            // −1, et −1 + 0,5 s'écrit « −0,5 », pas « −1,5 ».
            if e < 0 {
                format!("-{},5", -(e + 1))
            } else {
                format!("{e},5")
            }
        }
    };
    format!("{} · {} · {}", demi(n[0]), demi(n[1]), demi(n[2]))
}
