//! **Les éléments TYPÉS : des murs et des dalles qui gardent leurs
//! paramètres** — la moitié de Revit que SketchUp n'a pas.
//!
//! Un mur tracé n'est pas un tas de blocs : c'est l'INSTANCE d'un TYPE. Le
//! type dit QUOI — un motif de blocs (rondins en cadre, planches en
//! remplissage), une épaisseur, une hauteur ; l'instance dit OÙ — les points
//! cliqués sur le niveau, fermé ou non, la hauteur du niveau. Changer le type
//! redessine tous ses murs, dans toutes les dimensions, en UNE action — donc
//! un seul Ctrl+Z. Une dalle est la même chose sur un polygone : un
//! remplissage, une bordure, une épaisseur.
//!
//! ## Rejouable depuis ses paramètres
//!
//! Le rendu est PUR ([`rendre`]) : un type et une instance en entrée, des
//! couches de cases en sortie — les générateurs de `trace.rs`, rien qui lise
//! le monde. C'est ce qui rend un mur redessinable : son instance garde ses
//! paramètres dans le document, et l'entrée de journal qui l'a posé les porte
//! aussi (`params`, la couture du journal), au format du document — elle
//! suffit à le redessiner.
//!
//! ## Ce qu'une modification écrit
//!
//! Les éléments se recouvrent — deux murs qui se rejoignent en coin partagent
//! un carré, un mur posé sur une dalle touche sa bordure. Le monde montre,
//! case par case, le DERNIER élément posé : c'est l'ordre dans lequel ils ont
//! été estampés. C'est le COMPOSITE, et les identifiants en donnent l'ordre.
//!
//! Modifier un type ou retirer un élément écrit **la différence entre le
//! composite d'avant et celui d'après, et rien d'autre** :
//! - une case dont le bloc composite change prend le nouveau ;
//! - une case qu'un élément quitte mais qu'un AUTRE couvre prend le bloc de
//!   l'autre — retirer un mur ne troue pas son voisin en coin ;
//! - une case qu'aucun élément ne couvre plus devient de l'AIR : ce qui était
//!   là avant le premier mur n'est connu de personne, le journal excepté ;
//! - le reste n'est pas touché. Une fenêtre percée à la main survit à un
//!   changement de hauteur ; elle ne survit pas à un changement du bloc de
//!   remplissage, qui réécrit justement ces cases. C'est la règle des
//!   composants (`composant.rs`), et pour la même raison : le monde reste
//!   souverain.
//!
//! Poser un élément NEUF, en revanche, l'estampe en entier : il est le
//! dernier, donc il gagne partout où il passe — c'est ce qu'on attend d'un
//! mur qu'on vient de tracer.
//!
//! ## Les ouvertures : des éléments HÉBERGÉS
//!
//! Une porte ou une fenêtre n'a pas de tracé à elle : elle désigne un MUR
//! (son hôte), un pan de ce mur et une position le long du pan. Elle perce
//! le mur sur toute son épaisseur — de l'AIR, et dans la rangée médiane une
//! porte en deux moitiés ou une vitre reliée —, et son rendu se calcule
//! depuis celui de son mur : changer le type du mur (une épaisseur, une
//! hauteur) la redessine avec lui, dans la même entrée de journal, et retirer
//! le mur l'emporte. Posée APRÈS son mur, elle gagne sur lui dans le
//! composite : c'est ce qui la rend visible sans rien soustraire au mur.
//!
//! ## Les toits : une emprise, une forme, des escaliers posés par la règle du jeu
//!
//! Un toit se trace comme une dalle — un polygone sur le niveau — et son type
//! dit sa FORME (deux pans, croupe, appentis), ses escaliers, son faîtage, ses
//! pignons et son débord. Le calcul est dans `toit.rs` : le rang de chaque
//! colonne, le `facing` vers l'amont, et la forme de chaque marche par la
//! règle du jeu — un toit qu'aucune mise à jour de bloc ne redessine.
//!
//! ## Où vit le document
//!
//! Comme celui des composants : un fichier du MONDE ([`FICHIER`]) dans la
//! copie de travail, écrit dans la save avec les régions après la même
//! sauvegarde, et annulé par le même journal — [`faire`] fait UNE entrée des
//! correctifs des chunks et de celui du document.

use std::collections::{BTreeMap, BTreeSet};

use tf_anvil::Interner;
use tf_world::coords::{BBox, BlockPos, ChunkPos, Height};
use tf_world::journal::{Correction, FichierPatch, Genre, Journal, Record};
use tf_world::source::{Dimension, Folder, RegionSource, SourceError};
use tf_world::staging::{RegionStore, Staging};

use crate::catalogue::cle_de_bloc;
use crate::codec::{R, W};
use crate::edition::{
    appliquer, chunks_absents, defaire_rapport, peut_creer_combien, Erreur, RapportRegion,
};
use crate::ensemble::Ensemble;
use crate::forme::Forme;
use crate::lissage_formes::{famille_toutes, habit_en_cles, Demande, Famille, FamilleFigee};
use crate::masque::Masque;
use crate::motif::Motif;
use crate::plan::{Plan, Visee};
pub use crate::toit::PENTE_MAX;
pub use crate::toit::{FormeToit, Orientation};
use crate::toit::{Piece, Toit, DEBORD_MAX};
use crate::trace::{self, etalement, Refus, EPAISSEUR_MAX};

/// Le fichier du monde qui porte le document : `titiforge-elements`, à la
/// racine de la save — à côté de celui des composants.
pub const FICHIER: &str = "elements";

/// Magie du format. Un format se reconnaît à ses OCTETS.
const MAGIE: &[u8; 4] = b"TFE1";
/// La version la plus récente qu'on lise. Un document d'une version PLUS
/// RÉCENTE est refusé : le réécrire le tronquerait de ce qu'on n'en comprend
/// pas.
const VERSION: u16 = 4;
/// La version d'un document qui porte des OUVERTURES. Un lecteur de la
/// version 1 ne connaît pas la catégorie : il doit dire « version plus
/// récente », pas « document abîmé » — et surtout ne pas réécrire le document
/// sans elles. Un document sans ouverture s'écrit toujours en version 1 :
/// rien ne force à monter de version ce qu'un lecteur d'avant comprend.
const VERSION_OUVERTURES: u16 = 2;
/// La version d'un document qui porte des TOITS — même règle : un document
/// sans toit s'écrit dans la version d'avant.
const VERSION_TOITS: u16 = 3;
/// La version d'un document qui porte un toit EN FORMES. Un lecteur de la
/// version 3 le lirait en escaliers — un autre toit que celui qui est écrit,
/// et le redessiner effacerait le vrai : il doit dire « version plus
/// récente ». Chaque type de toit y finit par l'octet de son habit.
const VERSION_TOITS_EN_FORMES: u16 = 4;

/// La plus grande hauteur d'un type de mur : toute celle d'un monde 1.18.
/// Au-delà, le rendu serrerait de toute façon au plafond.
pub const HAUTEUR_MAX: u32 = 384;
/// Le plus grand entraxe de poteaux. Au-delà, un poteau intermédiaire ne
/// tombe sur aucun mur raisonnable.
pub const ENTRAXE_MAX: u32 = 1024;
/// La plus grande largeur d'une ouverture : une baie de quatre chunks.
pub const LARGEUR_MAX: u32 = 64;
/// Les battants d'une porte : un, ou deux qui s'ouvrent depuis le milieu.
pub const BATTANTS_MAX: u32 = 2;
/// Les points d'un tracé, au plus. Une polyligne cliquée en a une poignée ;
/// un document forgé en annoncerait des milliards, et `vec![]` n'échoue pas
/// gentiment.
pub const POINTS_MAX: usize = 4096;

/// Ce que laisse une case qu'aucun élément ne couvre plus.
const AIR: &str = "minecraft:air";

// ── les types ───────────────────────────────────────────────────────────────

/// Ce qu'un type dessine : un mur ou une dalle. Un mur ne se pose qu'avec un
/// type de mur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Categorie {
    Mur,
    Dalle,
    /// Une porte ou une fenêtre, hébergée par un mur.
    Ouverture,
    /// Un toit, sur une emprise tracée comme une dalle.
    Toit,
}

impl Categorie {
    pub const TOUTES: [Categorie; 4] = [
        Categorie::Mur,
        Categorie::Dalle,
        Categorie::Ouverture,
        Categorie::Toit,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            Categorie::Mur => "mur",
            Categorie::Dalle => "dalle",
            Categorie::Ouverture => "ouverture",
            Categorie::Toit => "toit",
        }
    }

    /// « un » mur, « une » dalle : une phrase qui accorde mal se lit comme une
    /// phrase écrite par une machine.
    pub const fn article(self) -> &'static str {
        match self {
            Categorie::Mur | Categorie::Toit => "un",
            Categorie::Dalle | Categorie::Ouverture => "une",
        }
    }

    /// Le code écrit dans le document — à la main : le discriminant d'un
    /// `enum` n'est pas un format de fichier.
    const fn code(self) -> u8 {
        match self {
            Categorie::Mur => 1,
            Categorie::Dalle => 2,
            Categorie::Ouverture => 3,
            Categorie::Toit => 4,
        }
    }

    fn depuis_code(c: u8) -> Option<Categorie> {
        match c {
            1 => Some(Categorie::Mur),
            2 => Some(Categorie::Dalle),
            3 => Some(Categorie::Ouverture),
            4 => Some(Categorie::Toit),
            _ => None,
        }
    }
}

/// **Ce qu'un type dessine** — un motif de blocs et des dimensions. La moitié
/// « type » de Revit ; l'autre, où l'on pose, est l'[`Implantation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gabarit {
    Mur(GabaritMur),
    Dalle(GabaritDalle),
    Ouverture(GabaritOuverture),
    Toit(GabaritToit),
}

/// Un type de MUR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GabaritMur {
    /// Tout ce que le cadre ne prend pas.
    pub remplissage: String,
    /// Le CADRE, s'il y en a un : un poteau à chaque angle, à chaque
    /// extrémité et tous les `entraxe` blocs, une lisse en bas et une en haut
    /// — les rondins d'un colombage.
    pub cadre: Option<String>,
    /// L'écart entre deux poteaux intermédiaires, en blocs ; 0 : aux angles
    /// et aux extrémités seulement.
    pub entraxe: u32,
    pub epaisseur: u32,
    pub hauteur: u32,
}

/// Un type de DALLE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GabaritDalle {
    /// Tout ce que la bordure ne prend pas.
    pub remplissage: String,
    /// La BORDURE, s'il y en a une : le contour, sur toute l'épaisseur.
    pub bordure: Option<String>,
    pub epaisseur: u32,
}

/// Ce qui bouche une ouverture — et donc comment son bloc s'écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GenreOuverture {
    /// Une PORTE : son bloc s'écrit en deux moitiés (`half`), tournées vers
    /// l'un des côtés du mur (`facing`), un battant par case de large — deux
    /// battants s'ouvrent depuis le milieu (`hinge`).
    Porte,
    /// Une FENÊTRE : son bloc remplit l'ouverture dans la rangée médiane du
    /// mur ; reliée, une vitre porte ses connexions le long du mur.
    Fenetre,
}

impl GenreOuverture {
    pub const TOUS: [GenreOuverture; 2] = [GenreOuverture::Porte, GenreOuverture::Fenetre];

    pub const fn nom(self) -> &'static str {
        match self {
            GenreOuverture::Porte => "porte",
            GenreOuverture::Fenetre => "fenêtre",
        }
    }

    /// Écrit À LA MAIN, comme celui des catégories.
    const fn code(self) -> u8 {
        match self {
            GenreOuverture::Porte => 1,
            GenreOuverture::Fenetre => 2,
        }
    }

    fn depuis_code(c: u8) -> Option<GenreOuverture> {
        match c {
            1 => Some(GenreOuverture::Porte),
            2 => Some(GenreOuverture::Fenetre),
            _ => None,
        }
    }
}

/// Un type d'OUVERTURE : une porte ou une fenêtre, et ses dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GabaritOuverture {
    pub genre: GenreOuverture,
    /// Ce qui bouche l'ouverture — la porte, la vitre — ou rien : une baie,
    /// un passage, une meurtrière.
    pub remplissage: Option<String>,
    /// La vitre porte-t-elle ses connexions (`east`/`west` le long d'un mur
    /// nord-sud… ) ? Posée hors du jeu, une vitre ne se relie à rien tant
    /// qu'aucun voisin ne change : elle resterait un poteau. C'est la COQUE
    /// qui le décide, d'après ce que le PACK déclare du bloc — jamais d'après
    /// son nom. Toujours faux pour une porte ou une baie.
    pub relier: bool,
    /// Le long du mur, en blocs.
    pub largeur: u32,
    pub hauteur: u32,
    /// La hauteur du bas de l'ouverture au-dessus du pied du mur : 0 pour une
    /// porte, souvent 1 pour une fenêtre.
    pub allege: u32,
}

/// Un type de TOIT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GabaritToit {
    pub forme: FormeToit,
    /// Les ESCALIERS des pans. Leur `facing`, `half` et `shape` sont écrits
    /// par le calcul — ce qu'on tape d'autre reste (une variante de bloc).
    /// C'est la COQUE qui vérifie, d'après le pack, que le bloc en est un.
    pub couverture: String,
    /// Le FAÎTAGE : ce qui coiffe une arête d'une case de large et le sommet
    /// d'une croupe — une dalle prolonge la pente d'une demi-case, un bloc
    /// plein fait une poutre faîtière.
    pub faitage: String,
    /// Les PIGNONS, s'il y en a : sous le toit, sur le contour de l'emprise,
    /// du niveau jusqu'aux escaliers — les triangles des bouts, le mur haut
    /// d'un appentis.
    pub pignons: Option<String>,
    /// De combien le toit dépasse l'emprise, en blocs.
    pub debord: u32,
    /// **En formes** : au huitième près, à sa pente, habillé dans la famille
    /// d'une matière — escaliers et escaliers retournés, dalles du bas et du
    /// haut, quarts de bloc. Couverture et faîtage ne servent plus ; les
    /// pignons, si.
    pub formes: Option<HabitToit>,
}

/// **L'habit d'un toit en formes.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HabitToit {
    /// Le bloc PLEIN de la famille : ce qui remplit une case entière.
    pub matiere: String,
    /// La pente, en demi-blocs de montée par bloc : 2 pour 45°, 1 pour un
    /// toit bas de dalles, jusqu'à [`PENTE_MAX`].
    pub pente: u32,
    pub escaliers: bool,
    pub escaliers_verticaux: bool,
    pub dalles: bool,
    pub dalles_verticales: bool,
    pub quarts: bool,
    /// Ce que le pack disait de la famille quand le type a été réglé
    /// (`FamilleFigee::depuis`) : le rendu n'a pas besoin du pack, et se
    /// rejoue tel qu'il a été écrit.
    pub famille: FamilleFigee,
}

impl HabitToit {
    /// La demande que la famille reçoit.
    pub fn demande(&self) -> Demande {
        Demande {
            matiere: self.matiere.clone(),
            escaliers: self.escaliers,
            escaliers_verticaux: self.escaliers_verticaux,
            dalles: self.dalles,
            dalles_verticales: self.dalles_verticales,
            quarts: self.quarts,
            rayon: 0,
            passes: 0,
        }
    }

    /// La famille, re-dérivée sur ce qui a été figé — ou la phrase du refus.
    pub fn famille(&self) -> Result<Famille, String> {
        let f = famille_toutes(&self.famille, &self.demande())?;
        if f.formes.is_empty() {
            return Err(format!(
                "« {} » n'a ni dalle, ni escalier, ni quart de bloc demandé dans le pack",
                self.matiere
            ));
        }
        Ok(f)
    }
}

impl Gabarit {
    pub fn categorie(&self) -> Categorie {
        match self {
            Gabarit::Mur(_) => Categorie::Mur,
            Gabarit::Dalle(_) => Categorie::Dalle,
            Gabarit::Ouverture(_) => Categorie::Ouverture,
            Gabarit::Toit(_) => Categorie::Toit,
        }
    }

    /// **La forme canonique, ou le refus** — en une phrase qui dit quel
    /// champ. Les blocs passent par `cle_de_bloc`, la porte de tout paramètre
    /// de bloc ; les dimensions par leurs bornes. Tout ce qui entre dans le
    /// document passe par ici : un type n'y est jamais à moitié valide.
    ///
    /// Refuser plutôt que serrer : une hauteur de 9 000 tapée pour 9 n'est
    /// pas une hauteur de 384, c'est une faute de frappe.
    pub fn normaliser(&self) -> Result<Gabarit, String> {
        let bloc = |champ: &str, t: &str| cle_de_bloc(t).map_err(|e| format!("{champ} : {e}"));
        let borne = |champ: &str, v: u32, lo: u32, hi: u32| {
            if (lo..=hi).contains(&v) {
                Ok(v)
            } else {
                Err(format!("{champ} : {v} hors de {lo} … {hi}"))
            }
        };
        Ok(match self {
            Gabarit::Mur(m) => Gabarit::Mur(GabaritMur {
                remplissage: bloc("remplissage", &m.remplissage)?,
                cadre: m.cadre.as_deref().map(|c| bloc("cadre", c)).transpose()?,
                entraxe: borne("entraxe", m.entraxe, 0, ENTRAXE_MAX)?,
                epaisseur: borne("épaisseur", m.epaisseur, 1, EPAISSEUR_MAX)?,
                hauteur: borne("hauteur", m.hauteur, 1, HAUTEUR_MAX)?,
            }),
            Gabarit::Dalle(d) => Gabarit::Dalle(GabaritDalle {
                remplissage: bloc("remplissage", &d.remplissage)?,
                bordure: d
                    .bordure
                    .as_deref()
                    .map(|c| bloc("bordure", c))
                    .transpose()?,
                epaisseur: borne("épaisseur", d.epaisseur, 1, EPAISSEUR_MAX)?,
            }),
            Gabarit::Ouverture(o) => {
                let remplissage = o
                    .remplissage
                    .as_deref()
                    .map(|b| bloc("remplissage", b))
                    .transpose()?;
                let porte = o.genre == GenreOuverture::Porte;
                let largeur = if porte && o.largeur > BATTANTS_MAX {
                    return Err(format!(
                        "largeur : {} — une porte a un battant ou deux ({BATTANTS_MAX} au plus) ; \
                         au-delà, c'est une baie",
                        o.largeur
                    ));
                } else {
                    borne("largeur", o.largeur, 1, LARGEUR_MAX)?
                };
                // Une porte tient sur DEUX cases : sur une seule, sa moitié
                // haute manquerait et le jeu la casserait au premier voisin
                // qui change.
                let h_min = if porte && remplissage.is_some() { 2 } else { 1 };
                let hauteur = borne("hauteur", o.hauteur, h_min, HAUTEUR_MAX)?;
                let allege = borne("allège", o.allege, 0, HAUTEUR_MAX - 1)?;
                Gabarit::Ouverture(GabaritOuverture {
                    genre: o.genre,
                    relier: o.relier && !porte && remplissage.is_some(),
                    remplissage,
                    largeur,
                    hauteur,
                    allege,
                })
            }
            Gabarit::Toit(t) => Gabarit::Toit(GabaritToit {
                forme: t.forme,
                couverture: bloc("escaliers", &t.couverture)?,
                faitage: bloc("faîtage", &t.faitage)?,
                pignons: t
                    .pignons
                    .as_deref()
                    .map(|b| bloc("pignons", b))
                    .transpose()?,
                debord: borne("débord", t.debord, 0, DEBORD_MAX)?,
                formes: t
                    .formes
                    .as_ref()
                    .map(|h| -> Result<HabitToit, String> {
                        let habit = HabitToit {
                            matiere: bloc("matière", &h.matiere)?,
                            pente: borne("pente", h.pente, 1, PENTE_MAX)?,
                            famille: FamilleFigee {
                                blocs: h
                                    .famille
                                    .blocs
                                    .iter()
                                    .map(|(n, etats)| {
                                        let etats = etats
                                            .iter()
                                            .map(|(k, m)| Ok((bloc("famille", k)?, *m)))
                                            .collect::<Result<Vec<_>, String>>()?;
                                        Ok((bloc("famille", n)?, etats))
                                    })
                                    .collect::<Result<Vec<_>, String>>()?,
                            },
                            ..h.clone()
                        };
                        habit
                            .famille()
                            .map_err(|m| format!("toit en formes : {m}"))?;
                        Ok(habit)
                    })
                    .transpose()?,
            }),
        })
    }
}

/// **Les modèles** d'une catégorie : de quoi tracer avant d'avoir créé le
/// moindre type. Rien n'est écrit tant qu'on ne pose rien — un modèle devient
/// un type du document au premier élément tracé avec lui. Le plus simple
/// d'abord : c'est le type en main d'une coque qui démarre.
pub fn modeles(c: Categorie) -> Vec<(&'static str, Gabarit)> {
    let mur = |remplissage: &str, cadre: Option<&str>, entraxe, epaisseur, hauteur| {
        Gabarit::Mur(GabaritMur {
            remplissage: remplissage.into(),
            cadre: cadre.map(Into::into),
            entraxe,
            epaisseur,
            hauteur,
        })
    };
    let dalle = |remplissage: &str, bordure: Option<&str>, epaisseur| {
        Gabarit::Dalle(GabaritDalle {
            remplissage: remplissage.into(),
            bordure: bordure.map(Into::into),
            epaisseur,
        })
    };
    let ouverture = |genre, remplissage: Option<&str>, largeur, hauteur, allege| {
        Gabarit::Ouverture(GabaritOuverture {
            genre,
            remplissage: remplissage.map(Into::into),
            relier: genre == GenreOuverture::Fenetre && remplissage.is_some(),
            largeur,
            hauteur,
            allege,
        })
    };
    let toit = |forme, couverture: &str, faitage: &str, pignons: Option<&str>, debord| {
        Gabarit::Toit(GabaritToit {
            forme,
            couverture: couverture.into(),
            faitage: faitage.into(),
            pignons: pignons.map(Into::into),
            debord,
            formes: None,
        })
    };
    use GenreOuverture::{Fenetre, Porte};
    match c {
        Categorie::Mur => vec![
            (
                "Mur de pierre",
                mur("minecraft:stone_bricks", None, 0, 1, 4),
            ),
            (
                "Colombage",
                mur("minecraft:oak_planks", Some("minecraft:oak_log"), 4, 1, 4),
            ),
            (
                "Muraille",
                mur(
                    "minecraft:cobblestone",
                    Some("minecraft:stone_bricks"),
                    6,
                    3,
                    8,
                ),
            ),
        ],
        Categorie::Dalle => vec![
            ("Dalle de pierre", dalle("minecraft:smooth_stone", None, 1)),
            (
                "Plancher de chêne",
                dalle("minecraft:oak_planks", Some("minecraft:oak_log"), 1),
            ),
        ],
        // Toutes tiennent dans le mur le plus bas des modèles (quatre blocs).
        Categorie::Ouverture => vec![
            (
                "Porte de chêne",
                ouverture(Porte, Some("minecraft:oak_door"), 1, 2, 0),
            ),
            (
                "Porte double",
                ouverture(Porte, Some("minecraft:spruce_door"), 2, 2, 0),
            ),
            (
                "Fenêtre",
                ouverture(Fenetre, Some("minecraft:glass_pane"), 1, 2, 1),
            ),
            (
                "Grande fenêtre",
                ouverture(Fenetre, Some("minecraft:glass_pane"), 3, 2, 1),
            ),
            ("Passage", ouverture(Porte, None, 2, 3, 0)),
        ],
        Categorie::Toit => vec![
            (
                "Toit à deux pans",
                toit(
                    FormeToit::DeuxPans,
                    "minecraft:spruce_stairs",
                    "minecraft:spruce_slab",
                    Some("minecraft:spruce_planks"),
                    1,
                ),
            ),
            (
                "Toit à croupe",
                toit(
                    FormeToit::Croupe,
                    "minecraft:dark_oak_stairs",
                    "minecraft:dark_oak_slab",
                    None,
                    1,
                ),
            ),
            (
                "Appentis",
                toit(
                    FormeToit::Appentis,
                    "minecraft:oak_stairs",
                    "minecraft:oak_slab",
                    Some("minecraft:oak_planks"),
                    1,
                ),
            ),
            (
                "Toit de pierre",
                toit(
                    FormeToit::DeuxPans,
                    "minecraft:stone_brick_stairs",
                    "minecraft:stone_brick_slab",
                    Some("minecraft:stone_bricks"),
                    0,
                ),
            ),
        ],
    }
}

/// Un type du document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeElement {
    pub id: u64,
    pub nom: String,
    pub gabarit: Gabarit,
}

// ── les instances ───────────────────────────────────────────────────────────

/// **Où une instance est posée** — la moitié « instance ». Les points sont
/// des colonnes `(x, z)` sur le niveau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Implantation {
    /// `base` est la PREMIÈRE case du mur, celle qui repose sur le niveau ;
    /// `ferme` relie le dernier point au premier.
    Mur {
        points: Vec<[i32; 2]>,
        ferme: bool,
        base: i32,
    },
    /// `haut` est la case du DESSUS ; l'épaisseur du type descend.
    Dalle { points: Vec<[i32; 2]>, haut: i32 },
    /// Hébergée par le mur n° `hote` : dans son pan n° `segment` (le rang
    /// des segments de son tracé, `trace::segments`), à partir de la case
    /// d'axe n° `debut` comptée depuis le premier point du pan. `retourne`
    /// tourne la porte vers l'autre côté du mur ; `miroir` met sa charnière
    /// de l'autre côté.
    Ouverture {
        hote: u64,
        segment: u32,
        debut: u32,
        retourne: bool,
        miroir: bool,
    },
    /// L'emprise d'un toit : un polygone, comme une dalle. `base` est la case
    /// des escaliers posés SUR son contour — sur le haut des murs ;
    /// `orientation` dit vers où regardent ses pans (`toit.rs`).
    Toit {
        points: Vec<[i32; 2]>,
        base: i32,
        orientation: Orientation,
    },
}

impl Implantation {
    pub fn categorie(&self) -> Categorie {
        match self {
            Implantation::Mur { .. } => Categorie::Mur,
            Implantation::Dalle { .. } => Categorie::Dalle,
            Implantation::Ouverture { .. } => Categorie::Ouverture,
            Implantation::Toit { .. } => Categorie::Toit,
        }
    }

    /// Les points cliqués — aucun pour une ouverture, qui tient sa place de
    /// son mur.
    pub fn points(&self) -> &[[i32; 2]] {
        match self {
            Implantation::Mur { points, .. }
            | Implantation::Dalle { points, .. }
            | Implantation::Toit { points, .. } => points,
            Implantation::Ouverture { .. } => &[],
        }
    }

    /// Le mur qui héberge, pour une ouverture.
    pub fn hote(&self) -> Option<u64> {
        match self {
            Implantation::Ouverture { hote, .. } => Some(*hote),
            _ => None,
        }
    }

    fn valider(&self) -> Result<(), String> {
        if let Implantation::Ouverture { .. } = self {
            // Sa place se vérifie contre son mur (`verifier_pose`).
            return Ok(());
        }
        let n = self.points().len();
        if n == 0 {
            return Err("aucun point".into());
        }
        if n > POINTS_MAX {
            return Err(format!("{n} points pour un plafond de {POINTS_MAX}"));
        }
        Ok(())
    }
}

/// Une instance : un type posé quelque part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub id: u64,
    pub type_id: u64,
    pub dim: Dimension,
    /// Les bornes verticales du monde où il est posé. Le rendu ne les dépasse
    /// jamais — même quand son type grandit au-delà du plafond — et une
    /// instance du Nether n'a pas celles de la surface.
    pub monde: Height,
    pub implantation: Implantation,
}

/// Les cases qu'un mur occupe en hauteur, serrées aux bornes du monde.
/// `None` : hors du monde.
fn etage_mur(base: i32, hauteur: u32, monde: Height) -> Option<(i32, i32)> {
    let lo = (base as i64).max(monde.min_y as i64);
    let hi = (base as i64 + hauteur as i64 - 1).min(monde.max_y as i64);
    (lo <= hi).then_some((lo as i32, hi as i32))
}

/// Une dalle a son dessus en `haut` et descend de son épaisseur.
fn etage_dalle(haut: i32, epaisseur: u32, monde: Height) -> Option<(i32, i32)> {
    let hi = (haut as i64).min(monde.max_y as i64);
    let lo = (haut as i64 - epaisseur as i64 + 1).max(monde.min_y as i64);
    (lo <= hi).then_some((lo as i32, hi as i32))
}

/// **Les cases qu'un toit peut occuper en hauteur**, sans le calculer : du
/// bord bas du débord jusqu'au plus haut rang que son emprise permet —
/// la moitié de sa plus petite largeur à croupe, de sa largeur le long de la
/// pente à deux pans, sa longueur entière en appentis. `etendue` est celle
/// des POINTS, en x et en z.
fn etage_toit(
    g: &GabaritToit,
    base: i32,
    orientation: Orientation,
    etendue: [i64; 2],
    monde: Height,
) -> Option<(i32, i32)> {
    let d = g.debord.min(DEBORD_MAX) as i64;
    // La largeur de l'emprise élargie, en colonnes, sur chaque axe.
    let [lx, lz] = etendue.map(|e| e + 1 + 2 * d);
    let selon_z = matches!(orientation, Orientation::Nord | Orientation::Sud);
    let pente = if selon_z { lz } else { lx };
    let rang_max = match g.forme {
        FormeToit::Croupe => (lx.min(lz) - 1) / 2,
        FormeToit::DeuxPans => (pente - 1) / 2,
        FormeToit::Appentis => pente - 1,
    };
    let (bas, haut) = match &g.formes {
        None => (base as i64 - d, base as i64 - d + rang_max),
        // Au huitième près, la grille est deux fois plus fine : le plus haut
        // rang y est au plus `2 · rang_max + 1`, et la couche d'une
        // demi-colonne de rang `r` est `2 · base + ⌊(r − 2 · débord) · pente / 2⌋`.
        Some(h) => {
            let p = h.pente.clamp(1, PENTE_MAX) as i64;
            let couche = |r: i64| 2 * base as i64 + ((r - 2 * d) * p).div_euclid(2);
            (
                couche(0).div_euclid(2),
                couche(2 * rang_max + 1).div_euclid(2),
            )
        }
    };
    let lo = bas.max(monde.min_y as i64);
    let hi = haut.min(monde.max_y as i64);
    (lo <= hi).then_some((lo as i32, hi as i32))
}

impl Element {
    /// **Une boîte qui contient tout ce que l'élément dessine**, SANS le
    /// rendre : de quoi savoir quels voisins une modification concerne. Une
    /// borne supérieure — jamais plus petite que le rendu, et un test l'exige.
    /// `None` : rien à dessiner, ou un type d'une autre catégorie.
    pub fn emprise(&self, t: &TypeElement) -> Option<BBox> {
        let pts = self.implantation.points();
        let x0 = pts.iter().map(|p| p[0]).min()? as i64;
        let x1 = pts.iter().map(|p| p[0]).max()? as i64;
        let z0 = pts.iter().map(|p| p[1]).min()? as i64;
        let z1 = pts.iter().map(|p| p[1]).max()? as i64;
        let ((lo, hi), (y0, y1)) = match (&self.implantation, &t.gabarit) {
            (Implantation::Mur { base, .. }, Gabarit::Mur(m)) => (
                etalement(m.epaisseur),
                etage_mur(*base, m.hauteur, self.monde)?,
            ),
            (Implantation::Dalle { haut, .. }, Gabarit::Dalle(d)) => {
                ((0, 0), etage_dalle(*haut, d.epaisseur, self.monde)?)
            }
            (
                Implantation::Toit {
                    base, orientation, ..
                },
                Gabarit::Toit(g),
            ) => {
                let d = g.debord.min(DEBORD_MAX) as i32;
                let etage = etage_toit(g, *base, *orientation, [x1 - x0, z1 - z0], self.monde)?;
                ((-d, d), etage)
            }
            _ => return None,
        };
        let c = |v: i64| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        Some(BBox::new(
            BlockPos::new(c(x0 + lo as i64), y0, c(z0 + lo as i64)),
            BlockPos::new(c(x1 + hi as i64), y1, c(z1 + hi as i64)),
        ))
    }
}

// ── le rendu ────────────────────────────────────────────────────────────────

/// **Ce qu'une instance dessine** : des couches DISJOINTES, un bloc chacune —
/// le cadre ou la bordure d'abord, le remplissage ensuite. Une couche vide
/// n'y figure pas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rendu {
    pub couches: Vec<(String, Ensemble)>,
}

impl Rendu {
    pub fn cases(&self) -> u64 {
        self.couches.iter().map(|(_, e)| e.len()).sum()
    }

    pub fn est_vide(&self) -> bool {
        self.couches.is_empty()
    }

    /// Toutes les cases, quelle que soit leur couche.
    pub fn tout(&self) -> Ensemble {
        let mut e = Ensemble::new();
        for (_, c) in &self.couches {
            e.unir(c);
        }
        e
    }

    /// Le bloc d'une case, ou `None` si l'élément ne la couvre pas.
    pub fn bloc(&self, p: BlockPos) -> Option<&str> {
        self.couches
            .iter()
            .find(|(_, e)| e.contient(p))
            .map(|(b, _)| b.as_str())
    }

    fn pousser(&mut self, bloc: &str, e: Ensemble) {
        if !e.is_empty() {
            self.couches.push((bloc.to_string(), e));
        }
    }
}

/// **Le rendu d'une instance** — PUR : son type, ses points, les bornes de
/// son monde ; rien qui lise le monde. C'est ce qui la rend redessinable
/// quand son type change, et rejouable depuis ses seuls paramètres.
pub fn rendre(t: &TypeElement, e: &Element) -> Result<Rendu, ErreurElement> {
    match (&t.gabarit, &e.implantation) {
        (
            Gabarit::Mur(g),
            Implantation::Mur {
                points,
                ferme,
                base,
            },
        ) => rendre_mur(g, points, *ferme, *base, e.monde).map_err(ErreurElement::Refus),
        (Gabarit::Dalle(g), Implantation::Dalle { points, haut }) => {
            rendre_dalle(g, points, *haut, e.monde).map_err(ErreurElement::Refus)
        }
        (Gabarit::Toit(g), Implantation::Toit { .. }) => match &g.formes {
            Some(h) => rendre_toit_en_formes(g, h, e),
            None => rendre_toit(g, &toiture_de(g, e)?.unwrap_or_default()),
        },
        (Gabarit::Ouverture(_), Implantation::Ouverture { .. }) => Err(sans_hote()),
        _ => Err(ErreurElement::Categorie {
            type_: t.gabarit.categorie(),
            element: e.implantation.categorie(),
        }),
    }
}

/// Une ouverture se calcule avec son mur : [`Document::rendu`],
/// [`Document::emprise`], [`Document::contient`].
fn sans_hote() -> ErreurElement {
    ErreurElement::Ouverture(
        "une ouverture se calcule avec son mur — passer par le document".into(),
    )
}

/// **Toutes les cases d'une instance, en rangées** — sans les construire :
/// le mur ou la dalle entiers, cadre et bordure compris (ils découpent le
/// tracé, ils n'en sortent jamais). Le coût se dit avant (`Refus`).
/// `None` : rien à dessiner, hors du monde.
fn trace_de(t: &TypeElement, e: &Element) -> Result<Option<trace::Trace>, ErreurElement> {
    let tr = match (&t.gabarit, &e.implantation) {
        (
            Gabarit::Mur(g),
            Implantation::Mur {
                points,
                ferme,
                base,
            },
        ) => {
            let Some((lo, hi)) = etage_mur(*base, g.hauteur, e.monde) else {
                return Ok(None);
            };
            let h = (hi as i64 - lo as i64 + 1) as u32;
            trace::mur(points, *ferme, lo, h, g.epaisseur)
        }
        (Gabarit::Dalle(g), Implantation::Dalle { points, haut }) => {
            let Some((lo, hi)) = etage_dalle(*haut, g.epaisseur, e.monde) else {
                return Ok(None);
            };
            let ep = (hi as i64 - lo as i64 + 1) as u32;
            trace::dalle(points, hi, ep)
        }
        (Gabarit::Ouverture(_), Implantation::Ouverture { .. }) => return Err(sans_hote()),
        _ => {
            return Err(ErreurElement::Categorie {
                type_: t.gabarit.categorie(),
                element: e.implantation.categorie(),
            })
        }
    };
    let tr = tr.map_err(ErreurElement::Refus)?;
    Ok((!tr.est_vide()).then_some(tr))
}

/// **Le toit d'une instance, calculé** — sans rien construire : une grille
/// de rangs et de pièces. `None` : rien à poser, hors du monde. Le refus
/// vient AVANT toute réservation qui le dépasserait.
fn toiture_de(g: &GabaritToit, e: &Element) -> Result<Option<crate::toit::Toiture>, ErreurElement> {
    let Implantation::Toit {
        points,
        base,
        orientation,
    } = &e.implantation
    else {
        return Err(ErreurElement::Categorie {
            type_: Categorie::Toit,
            element: e.implantation.categorie(),
        });
    };
    let t = Toit {
        points,
        forme: g.forme,
        orientation: *orientation,
        base: *base,
        debord: g.debord,
        pignons: g.pignons.is_some(),
    }
    .calculer(e.monde.min_y, e.monde.max_y)
    .map_err(ErreurElement::Refus)?;
    Ok((!t.est_vide()).then_some(t))
}

/// **La boîte que l'instance couvrira, sans la construire** — ou le refus.
/// De quoi refuser AVANT d'envoyer : un tracé démesuré, ou tombé hors du
/// monde, se dit tout de suite à qui le trace, et ses points restent.
/// `None` : rien à dessiner.
pub fn bornes(t: &TypeElement, e: &Element) -> Result<Option<BBox>, ErreurElement> {
    if let (Gabarit::Toit(g), Implantation::Toit { .. }) = (&t.gabarit, &e.implantation) {
        if let Some(h) = &g.formes {
            let r = rendre_toit_en_formes(g, h, e)?;
            return Ok(r
                .couches
                .iter()
                .filter_map(|(_, c)| c.bornes())
                .reduce(|mut a, b| {
                    a.extend(b.min);
                    a.extend(b.max);
                    a
                }));
        }
        return Ok(toiture_de(g, e)?.and_then(|t| t.bornes()));
    }
    Ok(trace_de(t, e)?.and_then(|tr| tr.bornes()))
}

/// **L'instance couvre-t-elle cette case ?** Sans la rendre : son emprise
/// d'abord, ses rangées — ou sa grille de toit — ensuite. Ce que la coque
/// demande à chaque image pour dire quel mur est sous le curseur.
pub fn contient(t: &TypeElement, e: &Element, p: BlockPos) -> bool {
    if !e.emprise(t).is_some_and(|b| b.contains(p)) {
        return false;
    }
    if let (Gabarit::Toit(g), Implantation::Toit { .. }) = (&t.gabarit, &e.implantation) {
        if let Some(h) = &g.formes {
            return matches!(rendre_toit_en_formes(g, h, e),
                Ok(r) if r.couches.iter().any(|(_, c)| c.contient(p)));
        }
        return matches!(toiture_de(g, e), Ok(Some(toit)) if toit.contient(p));
    }
    matches!(trace_de(t, e), Ok(Some(tr)) if tr.contient(p))
}

fn rendre_mur(
    g: &GabaritMur,
    points: &[[i32; 2]],
    ferme: bool,
    base: i32,
    monde: Height,
) -> Result<Rendu, Refus> {
    let mut r = Rendu::default();
    let Some((lo, hi)) = etage_mur(base, g.hauteur, monde) else {
        return Ok(r);
    };
    let h = (hi as i64 - lo as i64 + 1) as u32;
    let mut tout = trace::mur(points, ferme, lo, h, g.epaisseur)?.construire();
    if let Some(cadre) = &g.cadre {
        // Les deux lisses — la même emprise que le mur, sur une rangée —, puis
        // les poteaux sur toute la hauteur. Tous DANS le mur par construction
        // (un poteau est le carré du mur sous sa colonne d'axe) : le
        // remplissage est le reste, et un test vérifie que les deux couches
        // rendent exactement le mur.
        let mut f = trace::mur(points, ferme, lo, 1, g.epaisseur)?.construire();
        f.unir(&trace::mur(points, ferme, hi, 1, g.epaisseur)?.construire());
        let colonnes = trace::colonnes_de_poteaux(points, ferme, g.entraxe);
        f.unir(&trace::poteaux(&colonnes, lo, h, g.epaisseur)?.construire());
        tout.retrancher(&f);
        r.pousser(cadre, f);
    }
    r.pousser(&g.remplissage, tout);
    Ok(r)
}

fn rendre_dalle(
    g: &GabaritDalle,
    points: &[[i32; 2]],
    haut: i32,
    monde: Height,
) -> Result<Rendu, Refus> {
    let mut r = Rendu::default();
    let Some((lo, hi)) = etage_dalle(haut, g.epaisseur, monde) else {
        return Ok(r);
    };
    let ep = (hi as i64 - lo as i64 + 1) as u32;
    let mut tout = trace::dalle(points, hi, ep)?.construire();
    if let Some(bordure) = &g.bordure {
        // Le contour est le mur d'un bloc d'épaisseur FERMÉ sur les mêmes
        // points : la même ligne reliée par les faces que la dalle comprend.
        let c = trace::mur(points, true, lo, ep, 1)?.construire();
        tout.retrancher(&c);
        r.pousser(bordure, c);
    }
    r.pousser(&g.remplissage, tout);
    Ok(r)
}

/// **Le rendu d'un toit EN FORMES** : le toit au huitième près, à sa pente
/// (`Toit::huitiemes`), habillé dans sa famille figée par la règle de
/// l'habit (`lissage_formes::habit_en_cles`), puis ses pignons, sous la plus
/// basse case de chaque colonne du contour.
fn rendre_toit_en_formes(
    g: &GabaritToit,
    h: &HabitToit,
    e: &Element,
) -> Result<Rendu, ErreurElement> {
    let Implantation::Toit {
        points,
        base,
        orientation,
    } = &e.implantation
    else {
        return Err(ErreurElement::Categorie {
            type_: Categorie::Toit,
            element: e.implantation.categorie(),
        });
    };
    let toit = Toit {
        points,
        forme: g.forme,
        orientation: *orientation,
        base: *base,
        debord: g.debord,
        pignons: false,
    };
    let huitiemes = toit
        .huitiemes(h.pente, e.monde.min_y, e.monde.max_y)
        .map_err(ErreurElement::Refus)?;
    let famille = h
        .famille()
        .map_err(|m| ErreurElement::Gabarit(format!("toit en formes : {m}")))?;
    // Deux couches du même bloc se fondent en une : des pignons de la
    // matière même du toit n'en font pas une seconde.
    let mut blocs: BTreeMap<String, Ensemble> =
        habit_en_cles(&huitiemes, &famille).into_iter().collect();
    if let Some(bloc) = &g.pignons {
        let mut tout = Ensemble::new();
        for c in blocs.values() {
            tout.unir(c);
        }
        let mut p = Ensemble::new();
        for (z, x, y0, y1) in toit.pignons_sous_l_habit(&tout, e.monde.min_y, e.monde.max_y) {
            p.inserer_boite(&BBox::new(BlockPos::new(x, y0, z), BlockPos::new(x, y1, z)));
        }
        blocs.entry(bloc.clone()).or_default().unir(&p);
    }
    let mut r = Rendu::default();
    for (cle, c) in blocs {
        r.pousser(&cle, c);
    }
    Ok(r)
}

/// **Le rendu d'un toit** : une couche par état d'escalier — `facing`,
/// `half` et `shape` imposés, `waterlogged` comme le jeu l'écrit —, le
/// faîtage, puis les pignons. Les clés se fabriquent une fois par état, pas
/// une fois par colonne ; deux couches de même bloc se fondent en une.
fn rendre_toit(g: &GabaritToit, t: &crate::toit::Toiture) -> Result<Rendu, ErreurElement> {
    use crate::toit::{Marche, HORAIRE};
    let mut par_etat: Vec<Ensemble> = vec![Ensemble::new(); 4 * Marche::TOUTES.len()];
    let mut faitage = Ensemble::new();
    for (p, piece) in t.pieces() {
        match piece {
            Piece::Escalier { facing, marche } => {
                let m = Marche::TOUTES
                    .iter()
                    .position(|x| *x == marche)
                    .unwrap_or(0);
                par_etat[facing as usize % 4 * Marche::TOUTES.len() + m].inserer(p);
            }
            Piece::Faitage => {
                faitage.inserer(p);
            }
        }
    }
    let mut blocs: BTreeMap<String, Ensemble> = BTreeMap::new();
    let mut verser = |cle: String, e: Ensemble| {
        if !e.is_empty() {
            blocs.entry(cle).or_default().unir(&e);
        }
    };
    for (k, e) in par_etat.into_iter().enumerate() {
        let (f, m) = (k / Marche::TOUTES.len(), k % Marche::TOUTES.len());
        if e.is_empty() {
            continue;
        }
        let cle = avec_proprietes(
            &g.couverture,
            &[
                ("facing", HORAIRE[f]),
                ("half", "bottom"),
                ("shape", Marche::TOUTES[m].etat()),
            ],
            &[("waterlogged", "false")],
        );
        verser(cle, e);
    }
    verser(g.faitage.clone(), faitage);
    if let Some(bloc) = &g.pignons {
        let mut e = Ensemble::new();
        for &(z, x, y0, y1) in t.pignons() {
            e.inserer_boite(&BBox::new(BlockPos::new(x, y0, z), BlockPos::new(x, y1, z)));
        }
        verser(bloc.clone(), e);
    }
    let mut r = Rendu::default();
    for (cle, e) in blocs {
        r.pousser(&cle, e);
    }
    Ok(r)
}

// ── les ouvertures ──────────────────────────────────────────────────────────

/// **Où une ouverture tombe dans son mur** : le pan droit qui la porte, la
/// boîte qu'elle perce, et de quoi y placer ses blocs. Pur : le mur, son
/// type, le gabarit de l'ouverture — rien qui lise le monde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Baie {
    /// Toutes les cases percées : l'épaisseur entière du mur, la largeur de
    /// l'ouverture le long du pan, sa hauteur — serrées aux JAMBAGES du pan,
    /// au mur et au monde.
    pub boite: BBox,
    /// Le pan court le long de X ; sinon le long de Z.
    pub le_long_de_x: bool,
    /// Le sens du pan sur son axe, de son premier point vers le second : +1
    /// ou −1.
    pub sens: i32,
    /// La coordonnée, le long de l'axe du pan, de son PREMIER point.
    origine: i32,
    /// Les rangs d'axe qu'une ouverture peut occuper, bornes comprises : le
    /// pan moins un jambage à chaque bout.
    utiles: (i64, i64),
    /// La coordonnée de l'axe du mur sur l'axe normal : la rangée MÉDIANE,
    /// celle où vont la porte et la vitre.
    pub mediane: i32,
    /// La première case de l'ouverture le long du pan, comptée depuis son
    /// premier point.
    debut: u32,
    /// Le bas de l'ouverture tel que le gabarit le veut, AVANT d'être serré :
    /// une porte n'est posée que si ses deux moitiés tiennent depuis là.
    pub bas: i32,
}

impl Baie {
    /// La position monde d'une case d'axe de rang `k` (depuis le premier point
    /// du pan), à la hauteur `y` et sur la rangée médiane.
    fn case(&self, k: u32, y: i32) -> BlockPos {
        let u = (self.origine as i64 + self.sens as i64 * k as i64) as i32;
        if self.le_long_de_x {
            BlockPos::new(u, y, self.mediane)
        } else {
            BlockPos::new(self.mediane, y, u)
        }
    }

    /// Les rangs d'axe de l'ouverture que le pan porte encore — hors des
    /// jambages.
    fn rangs(&self, largeur: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..largeur)
            .map(move |i| (i, self.debut + i))
            .filter(move |&(_, k)| (self.utiles.0..=self.utiles.1).contains(&(k as i64)))
    }
}

/// Le jambage d'un pan : les cases de chaque bout qu'une ouverture laisse au
/// mur. Le carré d'un mur qui vient en coin déborde d'une demi-épaisseur
/// (`etalement`) : une ouverture qui y mordrait percerait le mur d'à côté.
pub fn jambage(epaisseur: u32) -> u32 {
    etalement(epaisseur).1 as u32 + 1
}

/// **La baie d'une ouverture**, dans le mur `hote` de type `mur`.
///
/// `strict` : la POSE — refuse, en le disant, ce qui ne tiendrait pas : un
/// pan en biais, une ouverture qui mord sur un jambage ou dépasse le haut du
/// mur. Sinon le rendu d'une ouverture DÉJÀ posée, qui se serre à ce que le
/// mur offre aujourd'hui : son type a pu changer depuis, et un mur qu'on
/// abaisse ne doit pas devenir impossible à redessiner. Serrée, elle ne mord
/// JAMAIS sur un jambage : une fenêtre élargie après coup percerait sinon le
/// coin, donc le mur d'à côté. `Ok(None)` : rien à percer — hors du monde, ou
/// plus rien entre les jambages.
pub fn baie(
    mur: &GabaritMur,
    hote: &Element,
    g: &GabaritOuverture,
    segment: u32,
    debut: u32,
    strict: bool,
) -> Result<Option<Baie>, String> {
    let Implantation::Mur {
        points,
        ferme,
        base,
    } = &hote.implantation
    else {
        return Err(format!("l'élément n° {} n'est pas un mur", hote.id));
    };
    let segs = trace::segments(points, *ferme);
    let Some(&(a, b)) = segs.get(segment as usize) else {
        return Err(format!(
            "le mur n° {} n'a pas de pan n° {} ({} pan(s))",
            hote.id,
            segment,
            segs.len()
        ));
    };
    if a == b {
        return Err("un poteau n'a pas de pan où percer".into());
    }
    let le_long_de_x = a[1] == b[1];
    if !le_long_de_x && a[0] != b[0] {
        return Err(
            "pan en biais : une ouverture se perce dans un pan droit, le long de X ou de Z".into(),
        );
    }
    let (ua, ub, mediane) = if le_long_de_x {
        (a[0], b[0], a[1])
    } else {
        (a[1], b[1], a[0])
    };
    let sens = if ub > ua { 1 } else { -1 };
    let longueur = (ub as i64 - ua as i64).abs() + 1;
    let (debut_i, largeur) = (debut as i64, g.largeur as i64);
    let m = jambage(mur.epaisseur) as i64;
    if strict {
        if debut_i < m || debut_i + largeur > longueur - m {
            let reste = (longueur - 2 * m).max(0);
            return Err(format!(
                "l'ouverture ne tient pas à cet endroit : le pan a {longueur} case(s), dont {m} \
                 de jambage à chaque bout — il en reste {reste} pour une ouverture de {largeur}"
            ));
        }
        if g.allege as u64 + g.hauteur as u64 > mur.hauteur as u64 {
            return Err(format!(
                "l'ouverture monte à {} bloc(s) au-dessus du pied du mur, le mur n'en a que {}",
                g.allege as u64 + g.hauteur as u64,
                mur.hauteur
            ));
        }
    }
    let utiles = (m, longueur - m - 1);
    let (premier, fin) = (debut_i.max(utiles.0), (debut_i + largeur - 1).min(utiles.1));
    if premier > fin {
        return Ok(None);
    }
    let Some((lo, hi)) = etage_mur(*base, mur.hauteur, hote.monde) else {
        return Ok(None);
    };
    let bas = *base as i64 + g.allege as i64;
    let haut = bas + g.hauteur as i64 - 1;
    let (y0, y1) = (bas.max(lo as i64), haut.min(hi as i64));
    if y0 > y1 {
        return Ok(None);
    }
    let (e0, e1) = etalement(mur.epaisseur);
    let c = |v: i64| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let (u0, u1) = (
        ua as i64 + sens as i64 * premier,
        ua as i64 + sens as i64 * fin,
    );
    let (umin, umax) = (c(u0.min(u1)), c(u0.max(u1)));
    let (nmin, nmax) = (c(mediane as i64 + e0 as i64), c(mediane as i64 + e1 as i64));
    let (y0, y1) = (y0 as i32, y1 as i32);
    let boite = if le_long_de_x {
        BBox::new(BlockPos::new(umin, y0, nmin), BlockPos::new(umax, y1, nmax))
    } else {
        BBox::new(BlockPos::new(nmin, y0, umin), BlockPos::new(nmax, y1, umax))
    };
    Ok(Some(Baie {
        boite,
        le_long_de_x,
        sens,
        origine: ua,
        utiles,
        mediane,
        debut,
        bas: c(bas),
    }))
}

/// Les quatre directions du sol, dans l'ordre des aiguilles d'une montre vues
/// d'en haut — celui du jeu (`Direction::getClockWise`).
const HORAIRE: [&str; 4] = ["north", "east", "south", "west"];

fn tourner(d: &str, quarts: usize) -> &'static str {
    let i = HORAIRE.iter().position(|x| *x == d).unwrap_or(0);
    HORAIRE[(i + quarts) % 4]
}

/// **La clé d'un bloc dont on IMPOSE des propriétés.** Celles du remplissage
/// restent, celles qu'on impose les remplacent ou s'y ajoutent, et `defauts`
/// ne s'ajoutent que si le remplissage ne les dit pas. Une porte posée par le
/// jeu porte ses CINQ propriétés : l'écrire pareil, c'est ne pas dédoubler la
/// palette d'un monde où le jeu en a déjà posé.
fn avec_proprietes(cle: &str, imposees: &[(&str, &str)], defauts: &[(&str, &str)]) -> String {
    let (nom, props) = cle.split_once('|').unwrap_or((cle, ""));
    let mut paires: Vec<(String, String)> = props
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    for (k, v) in imposees {
        match paires.iter_mut().find(|(x, _)| x == k) {
            Some(p) => p.1 = (*v).to_string(),
            None => paires.push(((*k).to_string(), (*v).to_string())),
        }
    }
    for (k, v) in defauts {
        if !paires.iter().any(|(x, _)| x == k) {
            paires.push(((*k).to_string(), (*v).to_string()));
        }
    }
    tf_anvil::state_key(nom, &mut paires)
}

/// **Le `facing` d'une porte dans un pan** : perpendiculaire au mur — une
/// porte tournée le long du mur aurait son battant en travers —, à main
/// droite du sens du pan, ou à main gauche si elle est `retournee`.
pub fn facing_de_porte(b: &Baie, retournee: bool) -> &'static str {
    let sens = match (b.le_long_de_x, b.sens > 0) {
        (true, true) => "east",
        (true, false) => "west",
        (false, true) => "south",
        (false, false) => "north",
    };
    tourner(sens, if retournee { 3 } else { 1 })
}

/// **La charnière du battant n° `i`** d'une porte de `largeur` battants.
///
/// La règle du jeu à la pose (`DoorBlock::getHinge`) : le battant qui a une
/// porte du côté ANTIHORAIRE de son `facing` prend `right`, celui qui en a une
/// du côté horaire prend `left` — les deux charnières aux bords, et la porte
/// double s'ouvre par le milieu. Le côté antihoraire du `facing` est le sens
/// du pan, ou son contraire si la porte est retournée. Une porte seule prend
/// `left` ; `miroir` inverse tout.
fn charniere(i: u32, largeur: u32, retournee: bool, miroir: bool) -> &'static str {
    let gauche = if largeur < 2 {
        true
    } else {
        // Le battant le plus loin dans le sens du pan est du côté antihoraire
        // du `facing` — sauf porte retournée.
        (i + 1 == largeur) != retournee
    };
    if gauche != miroir {
        "left"
    } else {
        "right"
    }
}

/// **Le rendu d'une ouverture** : de l'AIR dans toute la baie, et, dans la
/// rangée médiane, la porte (deux moitiés par battant) ou la vitre — reliée
/// le long du mur si le type le dit. Les couches sont disjointes, les blocs
/// d'abord, l'air ensuite.
pub fn rendre_ouverture(
    g: &GabaritOuverture,
    implantation: &Implantation,
    mur: &GabaritMur,
    hote: &Element,
) -> Result<Rendu, ErreurElement> {
    let Implantation::Ouverture {
        segment,
        debut,
        retourne,
        miroir,
        ..
    } = implantation
    else {
        return Err(ErreurElement::Categorie {
            type_: Categorie::Ouverture,
            element: implantation.categorie(),
        });
    };
    let mut r = Rendu::default();
    let Some(b) = baie(mur, hote, g, *segment, *debut, false).map_err(ErreurElement::Ouverture)?
    else {
        return Ok(r);
    };
    let mut air = Ensemble::depuis_boite(&b.boite);
    let mut blocs: BTreeMap<String, Ensemble> = BTreeMap::new();
    if let Some(bloc) = &g.remplissage {
        match g.genre {
            GenreOuverture::Porte => {
                let (bas, haut) = (b.bas, b.bas as i64 + 1);
                // Les deux moitiés, ou rien : une moitié seule se casse au
                // premier voisin qui change.
                if bas >= b.boite.min.y && haut <= b.boite.max.y as i64 {
                    let facing = facing_de_porte(&b, *retourne);
                    for (i, k) in b.rangs(g.largeur) {
                        let hinge = charniere(i, g.largeur, *retourne, *miroir);
                        for (y, half) in [(bas, "lower"), (bas + 1, "upper")] {
                            let cle = avec_proprietes(
                                bloc,
                                &[("facing", facing), ("half", half), ("hinge", hinge)],
                                &[("open", "false"), ("powered", "false")],
                            );
                            blocs.entry(cle).or_default().inserer(b.case(k, y));
                        }
                    }
                }
            }
            GenreOuverture::Fenetre => {
                let cle = if g.relier {
                    let (le_long, en_travers) = if b.le_long_de_x {
                        ("true", "false")
                    } else {
                        ("false", "true")
                    };
                    avec_proprietes(
                        bloc,
                        &[
                            ("east", le_long),
                            ("west", le_long),
                            ("north", en_travers),
                            ("south", en_travers),
                        ],
                        &[("waterlogged", "false")],
                    )
                } else {
                    bloc.clone()
                };
                let vitre = blocs.entry(cle).or_default();
                for (_, k) in b.rangs(g.largeur) {
                    for y in b.boite.min.y..=b.boite.max.y {
                        vitre.inserer(b.case(k, y));
                    }
                }
            }
        }
    }
    for (cle, cases) in blocs {
        air.retrancher(&cases);
        r.pousser(&cle, cases);
    }
    r.pousser(AIR, air);
    Ok(r)
}

/// **Où poser une ouverture sous le curseur** : le pan droit du mur `hote`
/// qui passe par la colonne `p` (x, z) — le plus proche de son axe si deux y
/// passent, en coin —, et le début qui CENTRE l'ouverture sur `p`, serré
/// entre les jambages. `None` : aucun pan droit n'y passe, ou l'ouverture n'y
/// tient nulle part.
pub fn placer_ouverture(
    mur: &GabaritMur,
    hote: &Element,
    g: &GabaritOuverture,
    p: [i32; 2],
) -> Option<(u32, u32)> {
    let Implantation::Mur { points, ferme, .. } = &hote.implantation else {
        return None;
    };
    let (e0, e1) = etalement(mur.epaisseur);
    let m = jambage(mur.epaisseur) as i64;
    let mut meilleur: Option<(i64, u32, u32)> = None;
    for (i, &(a, b)) in trace::segments(points, *ferme).iter().enumerate() {
        if a == b || (a[0] != b[0] && a[1] != b[1]) {
            continue;
        }
        let le_long_de_x = a[1] == b[1];
        let (ua, ub, n, pu, pn) = if le_long_de_x {
            (a[0], b[0], a[1], p[0], p[1])
        } else {
            (a[1], b[1], a[0], p[1], p[0])
        };
        let ecart = pn as i64 - n as i64;
        if ecart < e0 as i64 || ecart > e1 as i64 || pu < ua.min(ub) || pu > ua.max(ub) {
            continue;
        }
        let longueur = (ub as i64 - ua as i64).abs() + 1;
        let largeur = g.largeur as i64;
        let (lo, hi) = (m, longueur - m - largeur);
        if hi < lo {
            continue;
        }
        let k = (pu as i64 - ua as i64).abs();
        let debut = (k - (largeur - 1) / 2).clamp(lo, hi);
        let note = ecart.abs();
        if meilleur.is_none_or(|(n0, _, _)| note < n0) {
            meilleur = Some((note, i as u32, debut as u32));
        }
    }
    meilleur.map(|(_, s, d)| (s, d))
}

/// **Où une ouverture peut glisser le long de son pan** : le premier et le
/// dernier début que la pose accepterait — un jambage à chaque bout, sa
/// largeur comprise. C'est ce que la fiche d'une ouverture borne, par la
/// règle même de [`baie`] : un test les croise, début par début. `None` :
/// pas un pan droit, ou l'ouverture n'y tient nulle part.
pub fn debuts_possibles(
    mur: &GabaritMur,
    hote: &Element,
    g: &GabaritOuverture,
    segment: u32,
) -> Option<(u32, u32)> {
    let Implantation::Mur { points, ferme, .. } = &hote.implantation else {
        return None;
    };
    let &(a, b) = trace::segments(points, *ferme).get(segment as usize)?;
    let (ua, ub) = match (a[0] == b[0], a[1] == b[1]) {
        (true, true) => return None,
        (false, true) => (a[0], b[0]),
        (true, false) => (a[1], b[1]),
        (false, false) => return None,
    };
    let longueur = (ub as i64 - ua as i64).abs() + 1;
    let m = jambage(mur.epaisseur) as i64;
    let (lo, hi) = (m, longueur - m - g.largeur as i64);
    (lo <= hi).then(|| (lo as u32, hi.min(u32::MAX as i64) as u32))
}

// ── le composite ────────────────────────────────────────────────────────────

/// **Le composite** d'éléments sur une zone : case par case, le bloc du
/// DERNIER élément qui la couvre — l'ordre où ils ont été estampés.
#[derive(Debug, Default)]
struct Composite {
    par_bloc: BTreeMap<String, Ensemble>,
    couvert: Ensemble,
}

/// Les rendus arrivent dans l'ordre des identifiants : chaque couche prend
/// ses cases aux blocs posés avant elle. En ENSEMBLES, jamais case par case —
/// une muraille de ville a des centaines de milliers de cases.
fn composer<'a>(rendus: impl Iterator<Item = &'a Rendu>, zone: &Ensemble) -> Composite {
    let mut par_bloc: BTreeMap<String, Ensemble> = BTreeMap::new();
    for r in rendus {
        for (bloc, cases) in &r.couches {
            let mut c = cases.clone();
            c.intersecter(zone);
            if c.is_empty() {
                continue;
            }
            for (b, e) in par_bloc.iter_mut() {
                if b != bloc {
                    e.retrancher(&c);
                }
            }
            par_bloc.entry(bloc.clone()).or_default().unir(&c);
        }
    }
    par_bloc.retain(|_, e| !e.is_empty());
    let mut couvert = Ensemble::new();
    for e in par_bloc.values() {
        couvert.unir(e);
    }
    Composite { par_bloc, couvert }
}

/// Ce qu'il faut écrire pour passer d'un composite à l'autre : les cases
/// dont le bloc CHANGE, et l'air là où plus rien ne couvre. Disjoint par
/// construction, donc l'ordre des passes n'y change rien.
fn difference(avant: &Composite, apres: &Composite) -> Vec<(String, Ensemble)> {
    let mut v = Vec::new();
    for (b, e) in &apres.par_bloc {
        let mut w = e.clone();
        if let Some(a) = avant.par_bloc.get(b) {
            w.retrancher(a);
        }
        if !w.is_empty() {
            v.push((b.clone(), w));
        }
    }
    let mut air = avant.couvert.clone();
    air.retrancher(&apres.couvert);
    if !air.is_empty() {
        v.push((AIR.to_string(), air));
    }
    v
}

/// Les colonnes de chunks que des couches touchent VRAIMENT — pas celles de
/// leur boîte : un mur en L ne touche pas le coin vide de la sienne.
fn colonnes(couches: &[(String, Ensemble)]) -> BTreeSet<ChunkPos> {
    couches
        .iter()
        .flat_map(|(_, e)| e.sections().map(|(s, _)| ChunkPos { x: s.x, z: s.z }))
        .collect()
}

/// **Le terrain se vérifie AVANT la première écriture.** Une passe saute les
/// chunks que le jeu n'a jamais générés ; un mur dont une partie y tomberait
/// serait donc posé à moitié pendant que le document l'annoncerait entier —
/// et la prochaine modification de son type écrirait une différence contre
/// des blocs qui ne sont pas là. La règle des composants, pour la même
/// raison. Dans un monde vide, rien à vérifier : la passe les CRÉE
/// (`peut_creer_combien`, la seule règle, comptée sur les chunks visés).
fn garder_du_terrain<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    colonnes: &BTreeSet<ChunkPos>,
) -> Result<(), ErreurElement> {
    // Chaque passe ne vise que les chunks de SES cases (`ecrire`), donc n'en
    // crée jamais plus que toutes les couches ensemble.
    if peut_creer_combien(staging, dim, Folder::Region, colonnes.len() as u64).is_some() {
        return Ok(());
    }
    let absents = chunks_absents(staging, dim, Folder::Region, colonnes)?;
    match absents.first() {
        Some(&exemple) => Err(ErreurElement::HorsTerrain {
            absents: absents.len(),
            exemple,
        }),
        None => Ok(()),
    }
}

/// **Écrit des couches dans le monde** — le terrain vérifié d'abord, puis une
/// passe par bloc, absorbées dans `total` à mesure : UNE entrée de journal
/// pour toutes, et ce qui est déjà écrit reste visible de l'appelant, qui le
/// défait si une passe échoue (`abandonner`). Une passe qui échoue défait
/// elle-même ce qu'elle avait écrit (`edition::echouer`).
///
/// **Les chunks se comptent une fois pour l'action**, sur les colonnes que
/// les couches touchent : chaque passe compte l'emprise de sa BOÎTE, donc
/// deux fois le même chunk pour un cadre et son remplissage, et en
/// « absents » ceux du coin vide d'un mur en L. Le terrain vérifié, toutes
/// les colonnes touchées existent ou ont été créées.
fn ecrire<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    couches: Vec<(String, Ensemble)>,
    interner: &mut Interner,
    total: &mut RapportRegion,
) -> Result<(), ErreurElement> {
    let touchees = colonnes(&couches);
    garder_du_terrain(staging, dim, &touchees)?;
    let (absents0, presents0) = (total.chunks_absents, total.chunks_presents);
    for (bloc, cases) in couches {
        let Some(sel) = cases.bornes() else {
            continue;
        };
        // La boîte d'un mur en L couvre la cour qu'il borde : la passe ne
        // décode que les chunks de ses cases.
        let chunks = cases
            .sections()
            .map(|(s, _)| ChunkPos { x: s.x, z: s.z })
            .collect();
        let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(interner.intern(&bloc)))
            .dans(Forme::cases(cases));
        let vise = Visee { op: &plan, chunks };
        let r = appliquer(staging, dim, Folder::Region, &sel, &vise, interner)?;
        total.absorber(r);
    }
    total.chunks_absents = absents0;
    total.chunks_presents = presents0 + touchees.len() as u64;
    Ok(())
}

// ── le document ─────────────────────────────────────────────────────────────

/// Le nom qu'on donne : sans ses espaces de bord, et « Type » s'il ne reste
/// rien.
fn nom_de_base(nom: &str) -> &str {
    match nom.trim() {
        "" => "Type",
        n => n,
    }
}

/// Le document des éléments d'un monde.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    /// Le prochain identifiant. Jamais réutilisé : l'élément n° 37 reste le
    /// 37, et son rang dans le composite avec lui.
    pub prochain: u64,
    /// Triés par identifiant.
    pub types: Vec<TypeElement>,
    /// Triés par identifiant — c'est l'ordre du composite.
    pub elements: Vec<Element>,
}

impl Document {
    pub fn type_(&self, id: u64) -> Option<&TypeElement> {
        self.types.iter().find(|t| t.id == id)
    }

    pub fn element(&self, id: u64) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }

    pub fn elements_de(&self, type_id: u64) -> impl Iterator<Item = &Element> {
        self.elements.iter().filter(move |e| e.type_id == type_id)
    }

    pub fn types_de(&self, c: Categorie) -> impl Iterator<Item = &TypeElement> {
        self.types
            .iter()
            .filter(move |t| t.gabarit.categorie() == c)
    }

    /// **L'élément qui montre cette case** : le DERNIER posé qui la couvre —
    /// la règle du composite. `None` : aucun élément de cette dimension n'y
    /// passe.
    pub fn element_en(&self, dim: &Dimension, p: BlockPos) -> Option<&Element> {
        self.elements
            .iter()
            .rev()
            .find(|e| &e.dim == dim && self.contient(e, p))
    }

    /// **Le dernier MUR posé qui couvre cette case** — ce qu'une ouverture
    /// vise : une porte déjà posée devant lui ne le cache pas.
    pub fn mur_en(&self, dim: &Dimension, p: BlockPos) -> Option<&Element> {
        self.elements.iter().rev().find(|e| {
            &e.dim == dim
                && matches!(e.implantation, Implantation::Mur { .. })
                && self.contient(e, p)
        })
    }

    /// Les ouvertures que ce mur porte, dans l'ordre du composite.
    pub fn ouvertures_de(&self, hote: u64) -> impl Iterator<Item = &Element> {
        self.elements
            .iter()
            .filter(move |e| e.implantation.hote() == Some(hote))
    }

    /// Le mur d'une ouverture, et son gabarit.
    fn hote_de(&self, hote: u64) -> Result<(&Element, &GabaritMur), ErreurElement> {
        let h = self
            .element(hote)
            .ok_or_else(|| ErreurElement::Ouverture(format!("aucun mur n° {hote}")))?;
        match self.type_(h.type_id).map(|t| &t.gabarit) {
            Some(Gabarit::Mur(m)) => Ok((h, m)),
            Some(_) => Err(ErreurElement::Ouverture(format!(
                "l'élément n° {hote} n'est pas un mur"
            ))),
            None => Err(ErreurElement::TypeInconnu(h.type_id)),
        }
    }

    /// La baie d'une ouverture du document (ou qu'on s'apprête à y poser),
    /// serrée à son mur — `strict` : refusée si elle n'y tient pas.
    fn baie_de(
        &self,
        g: &GabaritOuverture,
        implantation: &Implantation,
        strict: bool,
    ) -> Result<Option<Baie>, ErreurElement> {
        let Implantation::Ouverture {
            hote,
            segment,
            debut,
            ..
        } = implantation
        else {
            return Ok(None);
        };
        let (h, m) = self.hote_de(*hote)?;
        baie(m, h, g, *segment, *debut, strict).map_err(ErreurElement::Ouverture)
    }

    /// **Le rendu d'un élément** — celui d'une ouverture se calcule depuis son
    /// mur, tel que le document le porte.
    pub fn rendu(&self, e: &Element) -> Result<Rendu, ErreurElement> {
        let t = self
            .type_(e.type_id)
            .ok_or(ErreurElement::TypeInconnu(e.type_id))?;
        match (&t.gabarit, &e.implantation) {
            (Gabarit::Ouverture(g), Implantation::Ouverture { hote, .. }) => {
                let (h, m) = self.hote_de(*hote)?;
                rendre_ouverture(g, &e.implantation, m, h)
            }
            _ => rendre(t, e),
        }
    }

    /// **Une boîte qui contient tout ce que l'élément dessine**, sans le
    /// rendre ([`Element::emprise`]) — ouvertures comprises.
    pub fn emprise(&self, e: &Element) -> Option<BBox> {
        let t = self.type_(e.type_id)?;
        match &t.gabarit {
            Gabarit::Ouverture(g) => Some(self.baie_de(g, &e.implantation, false).ok()??.boite),
            _ => e.emprise(t),
        }
    }

    /// **L'élément couvre-t-il cette case ?** Une ouverture couvre toute sa
    /// baie : l'air qu'elle perce est à elle autant que sa porte.
    pub fn contient(&self, e: &Element, p: BlockPos) -> bool {
        match self.type_(e.type_id) {
            Some(TypeElement {
                gabarit: Gabarit::Ouverture(_),
                ..
            }) => self.emprise(e).is_some_and(|b| b.contains(p)),
            Some(t) => contient(t, e, p),
            None => false,
        }
    }

    /// [`debuts_possibles`] pour une ouverture de ce document — dans son mur,
    /// avec le gabarit `g` : celui qu'on s'apprête à lui donner.
    pub fn debuts_de(
        &self,
        g: &GabaritOuverture,
        implantation: &Implantation,
    ) -> Option<(u32, u32)> {
        let Implantation::Ouverture { hote, segment, .. } = implantation else {
            return None;
        };
        let (h, m) = self.hote_de(*hote).ok()?;
        debuts_possibles(m, h, g, *segment)
    }

    /// **Ce qu'une modification de l'élément n° `element` demande au
    /// document** — tout ce qui se juge sans le monde, et sans rien rendre :
    /// le type existe et il est de la catégorie de l'élément, l'implantation
    /// aussi, son tracé se tient. Une ouverture se vérifie comme une pose dès
    /// que sa BAIE change (sa place, son type) ; la retourner seulement ne
    /// bute pas sur un mur abaissé depuis, qui la serre. Elle ne change
    /// jamais de MUR : posée avant son nouvel hôte, ou dans une autre
    /// dimension, elle rendrait le document illisible.
    ///
    /// Rend l'élément tel qu'il deviendrait. [`modifier`] commence par là, et
    /// la coque aussi, pour dire un refus AVANT d'envoyer : les deux ne
    /// peuvent pas se contredire. Ce qui demande le monde — du terrain jamais
    /// généré — ou un rendu entier — un tracé qui ne dessinerait rien — reste
    /// au moteur.
    pub fn verifier_modification(
        &self,
        element: u64,
        type_id: u64,
        implantation: &Implantation,
    ) -> Result<Element, ErreurElement> {
        let avant = self
            .element(element)
            .ok_or(ErreurElement::ElementInconnu(element))?;
        let t = self
            .type_(type_id)
            .ok_or(ErreurElement::TypeInconnu(type_id))?;
        let categorie = avant.implantation.categorie();
        for c in [t.gabarit.categorie(), implantation.categorie()] {
            if c != categorie {
                return Err(ErreurElement::Categorie {
                    type_: c,
                    element: categorie,
                });
            }
        }
        implantation
            .valider()
            .map_err(ErreurElement::Implantation)?;
        if let (Some(h0), Some(h1)) = (avant.implantation.hote(), implantation.hote()) {
            if h0 != h1 {
                return Err(ErreurElement::Ouverture(format!(
                    "une ouverture reste dans son mur (n° {h0}) : la retirer, puis la percer \
                     dans le n° {h1}"
                )));
            }
        }
        if let (Gabarit::Ouverture(g), Implantation::Ouverture { segment, debut, .. }) =
            (&t.gabarit, implantation)
        {
            let meme_baie = avant.type_id == type_id
                && matches!(&avant.implantation, Implantation::Ouverture {
                    segment: s, debut: d, ..
                } if s == segment && d == debut);
            if !meme_baie {
                self.verifier_ouverture(&avant.dim, g, implantation)?;
            }
        }
        Ok(Element {
            type_id,
            implantation: implantation.clone(),
            ..avant.clone()
        })
    }

    /// **Vérifie la pose d'une ouverture** avant de l'envoyer : son mur
    /// existe, est dans cette dimension, et elle y tient — pan droit,
    /// jambages, hauteur. Rend la boîte qu'elle percera : ce que la coque
    /// dessine sous le curseur, et ce que [`tracer`] refuserait sinon.
    pub fn verifier_ouverture(
        &self,
        dim: &Dimension,
        g: &GabaritOuverture,
        implantation: &Implantation,
    ) -> Result<BBox, ErreurElement> {
        let Implantation::Ouverture { hote, .. } = implantation else {
            return Err(ErreurElement::Categorie {
                type_: Categorie::Ouverture,
                element: implantation.categorie(),
            });
        };
        let (h, _) = self.hote_de(*hote)?;
        if &h.dim != dim {
            return Err(ErreurElement::Ouverture(format!(
                "le mur n° {hote} est dans une autre dimension"
            )));
        }
        match self.baie_de(g, implantation, true)? {
            Some(b) => Ok(b.boite),
            None => Err(ErreurElement::Vide),
        }
    }

    /// **Le type qu'un [`Choix::Nouveau`] désigne déjà** : même nom, même
    /// gabarit — `gabarit` NORMALISÉ, comme ceux du document. C'est la règle
    /// de [`tracer`], et celle d'une coque qui attend de connaître le numéro
    /// du type qu'elle vient de faire créer : partagée, elle ne peut pas
    /// diverger. Un modèle tracé deux fois ne fait donc pas deux types.
    pub fn type_identique(&self, nom: &str, gabarit: &Gabarit) -> Option<&TypeElement> {
        let nom = nom_de_base(nom);
        self.types
            .iter()
            .find(|t| t.nom == nom && &t.gabarit == gabarit)
    }

    fn nouvel_id(&mut self) -> u64 {
        self.prochain = self.prochain.max(1);
        let id = self.prochain;
        self.prochain += 1;
        id
    }

    /// **Un nom qu'aucun type ne porte** — « Colombage (2) » si « Colombage »
    /// existe. Le nom est une étiquette et l'identité un numéro ; mais deux
    /// types homonymes dans une liste, c'est un choix qu'on ne peut plus
    /// faire à l'œil.
    pub fn nom_libre(&self, nom: &str) -> String {
        let base = nom_de_base(nom);
        let pris = |n: &str| self.types.iter().any(|t| t.nom == n);
        if !pris(base) {
            return base.to_string();
        }
        (2u64..)
            .map(|k| format!("{base} ({k})"))
            .find(|n| !pris(n))
            .unwrap_or_else(|| base.to_string())
    }

    /// **Lit le document du monde** tel que la copie de travail le montre.
    /// Rend aussi ses octets : c'est l'état d'AVANT que le correctif de
    /// journal gardera. Absent vaut vide.
    pub fn lire<S: RegionSource, O: RegionStore>(
        staging: &Staging<S, O>,
    ) -> Result<(Vec<u8>, Document), ErreurElement> {
        let octets = match staging.lire_fichier(FICHIER) {
            Ok(b) => b,
            Err(SourceError::NotFound) => Vec::new(),
            Err(e) => return Err(ErreurElement::Edition(e.into())),
        };
        let d = Document::decoder(&octets).map_err(ErreurElement::Document)?;
        Ok((octets, d))
    }

    /// **Un extrait** : des types et des éléments, avec un compteur juste
    /// au-delà de leurs identifiants — ce qu'une entrée de journal porte pour
    /// être rejouable, au format du document.
    fn extrait(mut types: Vec<TypeElement>, mut elements: Vec<Element>) -> Document {
        types.sort_by_key(|t| t.id);
        types.dedup_by_key(|t| t.id);
        elements.sort_by_key(|e| e.id);
        elements.dedup_by_key(|e| e.id);
        let max = types
            .iter()
            .map(|t| t.id)
            .chain(elements.iter().map(|e| e.id))
            .max()
            .unwrap_or(0);
        Document {
            prochain: max + 1,
            types,
            elements,
        }
    }

    // ── le format ───────────────────────────────────────────────────────────

    /// **Encode le document.** Types et éléments ENVELOPPÉS — chacun un blob —
    /// pour qu'une version future y ajoute des champs à la fin sans rendre
    /// les documents d'aujourd'hui illisibles.
    pub fn encoder(&self) -> Vec<u8> {
        if self.types.is_empty() && self.elements.is_empty() && self.prochain == 0 {
            return Vec::new();
        }
        let opt = |c: &mut W, v: &Option<String>| {
            match v {
                Some(b) => c.u8(1).texte(b),
                None => c.u8(0),
            };
        };
        let avec_ouvertures = self
            .types
            .iter()
            .any(|t| t.gabarit.categorie() == Categorie::Ouverture)
            || self
                .elements
                .iter()
                .any(|e| e.implantation.categorie() == Categorie::Ouverture);
        let avec = |c: Categorie| {
            self.types.iter().any(|t| t.gabarit.categorie() == c)
                || self
                    .elements
                    .iter()
                    .any(|e| e.implantation.categorie() == c)
        };
        let en_formes = self
            .types
            .iter()
            .any(|t| matches!(&t.gabarit, Gabarit::Toit(g) if g.formes.is_some()));
        let version = if en_formes {
            VERSION_TOITS_EN_FORMES
        } else if avec(Categorie::Toit) {
            VERSION_TOITS
        } else if avec_ouvertures {
            VERSION_OUVERTURES
        } else {
            1
        };
        let mut w = W(Vec::new());
        w.octets(MAGIE).u16(version).u64(self.prochain);
        w.u32(self.types.len() as u32);
        for t in &self.types {
            let mut c = W(Vec::new());
            c.u64(t.id).texte(&t.nom).u8(t.gabarit.categorie().code());
            match &t.gabarit {
                Gabarit::Mur(m) => {
                    c.texte(&m.remplissage);
                    opt(&mut c, &m.cadre);
                    c.u32(m.entraxe).u32(m.epaisseur).u32(m.hauteur);
                }
                Gabarit::Dalle(d) => {
                    c.texte(&d.remplissage);
                    opt(&mut c, &d.bordure);
                    c.u32(d.epaisseur);
                }
                Gabarit::Ouverture(o) => {
                    c.u8(o.genre.code());
                    opt(&mut c, &o.remplissage);
                    c.u8(o.relier as u8)
                        .u32(o.largeur)
                        .u32(o.hauteur)
                        .u32(o.allege);
                }
                Gabarit::Toit(t) => {
                    c.u8(t.forme.code()).texte(&t.couverture).texte(&t.faitage);
                    opt(&mut c, &t.pignons);
                    c.u32(t.debord);
                    if version >= VERSION_TOITS_EN_FORMES {
                        ecrire_habit(&mut c, t.formes.as_ref());
                    }
                }
            }
            w.blob(&c.0);
        }
        w.u32(self.elements.len() as u32);
        for e in &self.elements {
            let mut c = W(Vec::new());
            c.u64(e.id)
                .u64(e.type_id)
                .texte(&e.dim.id())
                .i32(e.monde.min_y)
                .i32(e.monde.max_y)
                .u8(e.implantation.categorie().code());
            match &e.implantation {
                Implantation::Mur {
                    points,
                    ferme,
                    base,
                } => {
                    c.u8(*ferme as u8).i32(*base);
                    ecrire_points(&mut c, points);
                }
                Implantation::Dalle { points, haut } => {
                    c.i32(*haut);
                    ecrire_points(&mut c, points);
                }
                Implantation::Ouverture {
                    hote,
                    segment,
                    debut,
                    retourne,
                    miroir,
                } => {
                    c.u64(*hote)
                        .u32(*segment)
                        .u32(*debut)
                        .u8(*retourne as u8)
                        .u8(*miroir as u8);
                }
                Implantation::Toit {
                    points,
                    base,
                    orientation,
                } => {
                    c.i32(*base).u8(orientation.code());
                    ecrire_points(&mut c, points);
                }
            }
            w.blob(&c.0);
        }
        w.0
    }

    /// **Décode un document.** Vide : aucun élément. Sinon, refuse AU MOINDRE
    /// DOUTE — et surtout ne rend jamais un document vide à la place d'un
    /// document illisible : le premier geste suivant l'écraserait, et les
    /// types de l'utilisateur partiraient avec.
    pub fn decoder(octets: &[u8]) -> Result<Document, String> {
        if octets.is_empty() {
            return Ok(Document::default());
        }
        let tronque = || "document des éléments tronqué ou abîmé".to_string();
        let mut r = R { b: octets, p: 0 };
        if r.octets(4) != Some(MAGIE.as_slice()) {
            return Err("ce fichier n'est pas un document d'éléments titiforge".into());
        }
        let version = r.u16().ok_or_else(tronque)?;
        if version > VERSION {
            return Err(format!(
                "document des éléments d'une version plus récente ({version}) : \
                 il n'est ni lu, ni réécrit"
            ));
        }
        let prochain = r.u64().ok_or_else(tronque)?;
        let n = r.u32().ok_or_else(tronque)? as usize;
        let mut types = Vec::new();
        for _ in 0..n {
            let corps = r.blob().ok_or_else(tronque)?;
            types.push(lire_type(corps, version).ok_or_else(tronque)?);
        }
        let n = r.u32().ok_or_else(tronque)? as usize;
        let mut elements = Vec::new();
        for _ in 0..n {
            let corps = r.blob().ok_or_else(tronque)?;
            elements.push(lire_element(corps, version).ok_or_else(tronque)?);
        }
        if r.p != octets.len() {
            return Err(tronque());
        }
        let d = Document {
            prochain,
            types,
            elements,
        };
        // Un identifiant ne figure qu'une fois et ne peut pas revenir ; les
        // deux listes sont triées — l'ordre des éléments EST celui du
        // composite, un document qui le contredit ne se lit pas.
        let mut ids: Vec<u64> = d
            .types
            .iter()
            .map(|t| t.id)
            .chain(d.elements.iter().map(|e| e.id))
            .collect();
        let tries = d.types.windows(2).all(|w| w[0].id < w[1].id)
            && d.elements.windows(2).all(|w| w[0].id < w[1].id);
        ids.sort_unstable();
        let max = ids.last().copied().unwrap_or(0);
        if !tries
            || ids.first() == Some(&0)
            || max >= d.prochain
            || ids.windows(2).any(|w| w[0] == w[1])
        {
            return Err(tronque());
        }
        // Chaque élément désigne un type de SA catégorie.
        for e in &d.elements {
            match d.type_(e.type_id) {
                Some(t) if t.gabarit.categorie() == e.implantation.categorie() => {}
                _ => return Err(tronque()),
            }
        }
        // Une ouverture désigne un MUR posé AVANT elle — sinon elle ne gagnerait
        // pas sur lui dans le composite —, dans sa dimension, et un pan droit
        // de ce mur. Ce que l'écrivain garantit ; un document qui le contredit
        // ne vient pas de lui.
        for e in &d.elements {
            let Implantation::Ouverture {
                hote,
                segment,
                debut,
                ..
            } = &e.implantation
            else {
                continue;
            };
            let Some(h) = d.element(*hote) else {
                return Err(tronque());
            };
            let Implantation::Mur { points, ferme, .. } = &h.implantation else {
                return Err(tronque());
            };
            let pan = trace::segments(points, *ferme)
                .get(*segment as usize)
                .copied();
            let droit = pan.is_some_and(|(a, b)| a != b && (a[0] == b[0] || a[1] == b[1]));
            let dans_le_pan = pan.is_some_and(|(a, b)| {
                let l = (a[0] as i64 - b[0] as i64).abs() + (a[1] as i64 - b[1] as i64).abs();
                (*debut as i64) <= l
            });
            if h.id >= e.id || h.dim != e.dim || !droit || !dans_le_pan {
                return Err(tronque());
            }
        }
        Ok(d)
    }
}

fn ecrire_points(c: &mut W, points: &[[i32; 2]]) {
    c.u32(points.len() as u32);
    for p in points {
        c.i32(p[0]).i32(p[1]);
    }
}

fn lire_points(r: &mut R) -> Option<Vec<[i32; 2]>> {
    let n = r.u32()? as usize;
    if n == 0 || n > POINTS_MAX {
        return None;
    }
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push([r.i32()?, r.i32()?]);
    }
    Some(v)
}

fn lire_option(r: &mut R) -> Option<Option<String>> {
    match r.u8()? {
        0 => Some(None),
        1 => Some(Some(r.texte()?)),
        _ => None,
    }
}

/// L'habit d'un toit : 0, ou 1 puis la matière, la pente, les genres en un
/// octet et la famille figée — bloc par bloc, état par état avec son
/// occupation.
fn ecrire_habit(c: &mut W, h: Option<&HabitToit>) {
    let Some(h) = h else {
        c.u8(0);
        return;
    };
    let genres = [
        h.escaliers,
        h.escaliers_verticaux,
        h.dalles,
        h.dalles_verticales,
        h.quarts,
    ]
    .iter()
    .enumerate()
    .fold(0u8, |a, (i, &b)| a | (u8::from(b) << i));
    c.u8(1).texte(&h.matiere).u32(h.pente).u8(genres);
    c.u32(h.famille.blocs.len() as u32);
    for (nom, etats) in &h.famille.blocs {
        c.texte(nom).u32(etats.len() as u32);
        for (cle, o) in etats {
            c.texte(cle).u8(*o);
        }
    }
}

fn lire_habit(r: &mut R) -> Option<Option<HabitToit>> {
    match r.u8()? {
        0 => return Some(None),
        1 => {}
        _ => return None,
    }
    let matiere = r.texte()?;
    let pente = r.u32()?;
    let genres = r.u8()?;
    if genres >> 5 != 0 {
        return None;
    }
    let bit = |i: u8| genres & (1 << i) != 0;
    let n = r.u32()? as usize;
    // Chaque bloc coûte au moins cinq octets : un compte démesuré se refuse
    // avant de réserver.
    if n > r.b.len().saturating_sub(r.p) / 5 {
        return None;
    }
    let mut blocs = Vec::with_capacity(n);
    for _ in 0..n {
        let nom = r.texte()?;
        let k = r.u32()? as usize;
        if k > r.b.len().saturating_sub(r.p) / 5 {
            return None;
        }
        let mut etats = Vec::with_capacity(k);
        for _ in 0..k {
            etats.push((r.texte()?, r.u8()?));
        }
        blocs.push((nom, etats));
    }
    Some(Some(HabitToit {
        matiere,
        pente,
        escaliers: bit(0),
        escaliers_verticaux: bit(1),
        dalles: bit(2),
        dalles_verticales: bit(3),
        quarts: bit(4),
        famille: FamilleFigee { blocs },
    }))
}

/// Un booléen écrit sur un octet : 0 ou 1, rien d'autre.
fn lire_bool(r: &mut R) -> Option<bool> {
    match r.u8()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// La catégorie d'un blob, refusée si la version du document ne la connaît
/// pas encore : un document de version 1 qui porterait une ouverture ne vient
/// d'aucun écrivain.
fn lire_categorie(r: &mut R, version: u16) -> Option<Categorie> {
    let c = Categorie::depuis_code(r.u8()?)?;
    let depuis = match c {
        Categorie::Mur | Categorie::Dalle => 1,
        Categorie::Ouverture => VERSION_OUVERTURES,
        Categorie::Toit => VERSION_TOITS,
    };
    (version >= depuis).then_some(c)
}

fn lire_type(corps: &[u8], version: u16) -> Option<TypeElement> {
    let mut r = R { b: corps, p: 0 };
    let id = r.u64()?;
    let nom = r.texte()?;
    let gabarit = match lire_categorie(&mut r, version)? {
        Categorie::Mur => Gabarit::Mur(GabaritMur {
            remplissage: r.texte()?,
            cadre: lire_option(&mut r)?,
            entraxe: r.u32()?,
            epaisseur: r.u32()?,
            hauteur: r.u32()?,
        }),
        Categorie::Dalle => Gabarit::Dalle(GabaritDalle {
            remplissage: r.texte()?,
            bordure: lire_option(&mut r)?,
            epaisseur: r.u32()?,
        }),
        Categorie::Ouverture => Gabarit::Ouverture(GabaritOuverture {
            genre: GenreOuverture::depuis_code(r.u8()?)?,
            remplissage: lire_option(&mut r)?,
            relier: lire_bool(&mut r)?,
            largeur: r.u32()?,
            hauteur: r.u32()?,
            allege: r.u32()?,
        }),
        Categorie::Toit => Gabarit::Toit(GabaritToit {
            forme: FormeToit::depuis_code(r.u8()?)?,
            couverture: r.texte()?,
            faitage: r.texte()?,
            pignons: lire_option(&mut r)?,
            debord: r.u32()?,
            formes: if version >= VERSION_TOITS_EN_FORMES {
                lire_habit(&mut r)?
            } else {
                None
            },
        }),
    };
    // Ce que l'écrivain écrit est canonique : un gabarit qui ne l'est pas ne
    // vient pas de lui, et le lire ferait dessiner des murs que personne
    // n'a demandés.
    if gabarit.normaliser().ok()? != gabarit {
        return None;
    }
    Some(TypeElement { id, nom, gabarit })
}

fn lire_element(corps: &[u8], version: u16) -> Option<Element> {
    let mut r = R { b: corps, p: 0 };
    let id = r.u64()?;
    let type_id = r.u64()?;
    let dim = Dimension::depuis_id(&r.texte()?);
    let monde = Height {
        min_y: r.i32()?,
        max_y: r.i32()?,
    };
    if monde.min_y > monde.max_y {
        return None;
    }
    let implantation = match lire_categorie(&mut r, version)? {
        Categorie::Mur => {
            let ferme = lire_bool(&mut r)?;
            let base = r.i32()?;
            Implantation::Mur {
                points: lire_points(&mut r)?,
                ferme,
                base,
            }
        }
        Categorie::Dalle => {
            let haut = r.i32()?;
            Implantation::Dalle {
                points: lire_points(&mut r)?,
                haut,
            }
        }
        Categorie::Ouverture => Implantation::Ouverture {
            hote: r.u64()?,
            segment: r.u32()?,
            debut: r.u32()?,
            retourne: lire_bool(&mut r)?,
            miroir: lire_bool(&mut r)?,
        },
        Categorie::Toit => {
            let base = r.i32()?;
            let orientation = Orientation::depuis_code(r.u8()?)?;
            Implantation::Toit {
                points: lire_points(&mut r)?,
                base,
                orientation,
            }
        }
    };
    Some(Element {
        id,
        type_id,
        dim,
        monde,
        implantation,
    })
}

// ── les actions ─────────────────────────────────────────────────────────────

/// Pourquoi une action sur les éléments n'a pas eu lieu.
#[derive(Debug)]
pub enum ErreurElement {
    Edition(Erreur),
    /// Le document ne se lit pas. Rien n'est écrit par-dessus.
    Document(String),
    TypeInconnu(u64),
    ElementInconnu(u64),
    /// Un mur posé avec un type de dalle, ou l'inverse.
    Categorie {
        type_: Categorie,
        element: Categorie,
    },
    /// Un paramètre de type refusé — la phrase dit lequel.
    Gabarit(String),
    /// Un tracé refusé : sans point, ou trop de points.
    Implantation(String),
    /// Une ouverture refusée : pas de mur, un pan en biais, pas la place —
    /// la phrase dit laquelle.
    Ouverture(String),
    /// Le tracé coûterait plus qu'on ne l'accepte — dit AVANT de construire.
    Refus(Refus),
    /// Rien à dessiner : le tracé tombe entièrement hors du monde.
    Vide,
    /// L'action écrirait, au moins en partie, dans du terrain jamais généré :
    /// une passe n'y écrit rien, et le document mentirait. Rien n'a été écrit.
    HorsTerrain {
        absents: usize,
        exemple: ChunkPos,
    },
    /// Un type qui porte encore des éléments ne se supprime pas.
    TypeEmploye {
        type_id: u64,
        elements: usize,
    },
    /// L'action a échoué en route, ET ce qu'elle avait écrit n'a pas pu être
    /// défait.
    AMoitie {
        cause: Box<ErreurElement>,
        defaire: Erreur,
    },
}

impl From<Erreur> for ErreurElement {
    fn from(e: Erreur) -> Self {
        ErreurElement::Edition(e)
    }
}

impl std::fmt::Display for ErreurElement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErreurElement::Edition(e) => write!(f, "{e}"),
            ErreurElement::Document(e) => write!(f, "{e} — rien n'a été écrit"),
            ErreurElement::TypeInconnu(id) => write!(f, "aucun type n° {id} dans le document"),
            ErreurElement::ElementInconnu(id) => {
                write!(f, "aucun élément n° {id} dans le document")
            }
            ErreurElement::Categorie { type_, element } => write!(
                f,
                "{} {} ne se pose pas avec un type de {}",
                element.article(),
                element.nom(),
                type_.nom()
            ),
            ErreurElement::Gabarit(e) => write!(f, "type refusé — {e}"),
            ErreurElement::Implantation(e) => write!(f, "tracé refusé — {e}"),
            ErreurElement::Ouverture(e) => write!(f, "ouverture refusée — {e}"),
            ErreurElement::Refus(r) => write!(f, "{r}"),
            ErreurElement::Vide => write!(
                f,
                "rien à dessiner : le tracé tombe hors du monde (plan au plafond ou \
                 au fond ?)"
            ),
            ErreurElement::HorsTerrain { absents, exemple } => write!(
                f,
                "le tracé tomberait dans {absents} chunk(s) jamais générés (dont le chunk \
                 {}, {}) : rien n'y serait écrit, et le mur n'existerait qu'à moitié. Rien \
                 n'a été écrit — générer le terrain en jeu, ou tracer ailleurs",
                exemple.x, exemple.z
            ),
            ErreurElement::TypeEmploye { type_id, elements } => write!(
                f,
                "le type n° {type_id} porte encore {elements} élément(s) : les supprimer \
                 d'abord"
            ),
            ErreurElement::AMoitie { cause, defaire } => write!(
                f,
                "{cause} — et ce qui avait déjà été écrit n'a pas pu être défait \
                 ({defaire}) : la copie de travail garde une partie de l'action, sans \
                 entrée d'annulation — la vérifier avant d'écrire dans la save"
            ),
        }
    }
}

impl std::error::Error for ErreurElement {}

/// Ce qu'une action a fait, en DONNÉES : le moteur ne parle pas à
/// l'utilisateur.
#[derive(Debug, Default)]
pub struct Action {
    /// Les correctifs des chunks.
    pub rapport: RapportRegion,
    /// Le document d'après.
    pub doc: Document,
    pub type_id: u64,
    pub element: Option<u64>,
    /// Le type a été CRÉÉ par cette action (le premier mur d'un modèle).
    pub type_cree: bool,
    /// Les cases ÉCRITES : celles de l'élément posé ; pour une modification
    /// ou un retrait, celles dont le composite a changé.
    pub cases: u64,
    /// Les éléments redessinés par une modification de type — ou par celle
    /// d'UN élément : lui, et les ouvertures qu'il porte.
    pub redessines: usize,
    /// Parmi eux, ceux d'une AUTRE dimension que celle de l'appelant :
    /// redessinés aussi, mais invisibles d'ici — le compte rendu le dit.
    pub ailleurs: usize,
    /// Les ouvertures qu'un mur retiré a EMPORTÉES : une porte sans mur
    /// n'aurait plus rien à percer.
    pub emportes: usize,
    /// De quoi REJOUER l'action : le type et l'élément concernés, au format
    /// du document ([`Document::decoder`] les relit). La couture `params` du
    /// journal.
    pub params: Vec<u8>,
}

/// Le type d'un élément qu'on pose : un type du document, ou un type NEUF,
/// créé dans la même action — le premier mur tracé avec un modèle. Un type
/// « neuf » qui existe déjà sous ce nom et ce gabarit est REPRIS
/// ([`Document::type_identique`]) : deux tracés partis avant que la coque
/// connaisse le numéro du premier ne font pas « Colombage (2) ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choix {
    Existant(u64),
    Nouveau { nom: String, gabarit: Gabarit },
}

/// **Pose un élément**, et l'estampe EN ENTIER : il est le dernier posé, donc
/// il gagne partout où il passe.
///
/// Le coût se dit avant de construire (`Refus`) et rien n'est écrit si le
/// tracé tombe hors du monde. Le document ne reçoit l'élément que si
/// l'écriture a réussi — sinon ce qu'elle avait écrit est défait.
#[allow(clippy::too_many_arguments)]
pub fn tracer<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    doc: &Document,
    choix: Choix,
    implantation: Implantation,
    monde: Height,
    interner: &mut Interner,
) -> Result<Action, ErreurElement> {
    implantation
        .valider()
        .map_err(ErreurElement::Implantation)?;
    let mut d = doc.clone();
    let (type_id, type_cree) = match choix {
        Choix::Existant(id) => {
            d.type_(id).ok_or(ErreurElement::TypeInconnu(id))?;
            (id, false)
        }
        Choix::Nouveau { nom, gabarit } => {
            let gabarit = gabarit.normaliser().map_err(ErreurElement::Gabarit)?;
            match d.type_identique(&nom, &gabarit) {
                Some(t) => (t.id, false),
                None => {
                    let nom = d.nom_libre(&nom);
                    let id = d.nouvel_id();
                    d.types.push(TypeElement { id, nom, gabarit });
                    (id, true)
                }
            }
        }
    };
    let t = d
        .type_(type_id)
        .cloned()
        .ok_or(ErreurElement::TypeInconnu(type_id))?;
    if t.gabarit.categorie() != implantation.categorie() {
        return Err(ErreurElement::Categorie {
            type_: t.gabarit.categorie(),
            element: implantation.categorie(),
        });
    }
    // Une ouverture se vérifie contre son mur AVANT tout : elle prend les
    // bornes de son monde, et sa dimension doit être la sienne.
    let (monde, hote) = match (&t.gabarit, &implantation) {
        (Gabarit::Ouverture(g), Implantation::Ouverture { hote, .. }) => {
            d.verifier_ouverture(dim, g, &implantation)?;
            let h = d.hote_de(*hote)?.0.clone();
            (h.monde, Some(h))
        }
        _ => (monde, None),
    };
    let id = d.nouvel_id();
    let e = Element {
        id,
        type_id,
        dim: dim.clone(),
        monde,
        implantation,
    };
    let rendu = d.rendu(&e)?;
    if rendu.est_vide() {
        return Err(ErreurElement::Vide);
    }
    let cases = rendu.cases();
    let mut rapport = RapportRegion::default();
    if let Err(err) = ecrire(staging, dim, rendu.couches, interner, &mut rapport) {
        return Err(abandonner(staging, &rapport, err));
    }
    // Une ouverture ne se rejoue qu'avec son mur : l'extrait le porte, avec
    // son type, pour que le document qu'il forme se relise.
    let mut types = vec![t];
    let mut elements = vec![e.clone()];
    if let Some(h) = hote {
        types.extend(d.type_(h.type_id).cloned());
        elements.push(h);
    }
    let params = Document::extrait(types, elements).encoder();
    d.elements.push(e);
    Ok(Action {
        rapport,
        doc: d,
        type_id,
        element: Some(id),
        type_cree,
        cases,
        params,
        ..Default::default()
    })
}

/// **Crée un type** sans rien poser. Le monde n'est pas touché : c'est le
/// document qui change.
pub fn creer_type(doc: &Document, nom: &str, gabarit: &Gabarit) -> Result<Action, ErreurElement> {
    let gabarit = gabarit.normaliser().map_err(ErreurElement::Gabarit)?;
    let mut d = doc.clone();
    let nom = d.nom_libre(nom);
    let id = d.nouvel_id();
    let t = TypeElement { id, nom, gabarit };
    let params = Document::extrait(vec![t.clone()], Vec::new()).encoder();
    d.types.push(t);
    Ok(Action {
        doc: d,
        type_id: id,
        type_cree: true,
        params,
        ..Default::default()
    })
}

/// **Modifie un type, et redessine TOUS ses éléments** — dans toutes les
/// dimensions, en une seule action, donc un seul Ctrl+Z. N'écrit que la
/// différence des composites (voir l'en-tête). Un nom seul ne redessine
/// rien.
///
/// `dim` est la dimension de l'appelant : les éléments des autres sont
/// redessinés aussi, et COMPTÉS à part pour que ça se dise.
pub fn modifier_type<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    doc: &Document,
    type_id: u64,
    nom: &str,
    gabarit: &Gabarit,
    interner: &mut Interner,
) -> Result<Action, ErreurElement> {
    let ancien = doc
        .type_(type_id)
        .cloned()
        .ok_or(ErreurElement::TypeInconnu(type_id))?;
    let gabarit = gabarit.normaliser().map_err(ErreurElement::Gabarit)?;
    if gabarit.categorie() != ancien.gabarit.categorie() {
        return Err(ErreurElement::Categorie {
            type_: gabarit.categorie(),
            element: ancien.gabarit.categorie(),
        });
    }
    let nom = match nom.trim() {
        "" => ancien.nom.clone(),
        n => n.to_string(),
    };
    let mut apres = doc.clone();
    if let Some(t) = apres.types.iter_mut().find(|t| t.id == type_id) {
        t.nom = nom;
        t.gabarit = gabarit.clone();
    }
    // Les éléments du type, et les ouvertures que ses murs portent : leur
    // rendu dépend du mur, donc de son type — rendues avant ET après.
    let mut concernes: Vec<u64> = doc.elements_de(type_id).map(|e| e.id).collect();
    let hebergees: Vec<u64> = concernes
        .iter()
        .flat_map(|&m| doc.ouvertures_de(m).map(|o| o.id))
        .collect();
    concernes.extend(hebergees);
    concernes.sort_unstable();
    concernes.dedup();
    let mut action = Action {
        type_id,
        params: Document::extrait(
            apres.type_(type_id).cloned().into_iter().collect(),
            Vec::new(),
        )
        .encoder(),
        ..Default::default()
    };
    if gabarit != ancien.gabarit {
        (action.rapport, action.cases) = redessiner(staging, doc, &apres, &concernes, interner)?;
        action.redessines = concernes.len();
        action.ailleurs = concernes
            .iter()
            .filter(|&&id| doc.element(id).is_some_and(|e| &e.dim != dim))
            .count();
    }
    action.doc = apres;
    Ok(action)
}

/// **Modifie UN élément** — son type, dans sa catégorie, et son
/// implantation : la palette « Propriétés » de Revit. Il garde son numéro,
/// donc son RANG dans le composite : déplacé, un mur passe toujours sous ce
/// qui a été posé après lui, et sur ce qui l'a été avant. Les ouvertures
/// d'un mur le suivent — leur place se compte depuis son tracé —, dans la
/// même entrée de journal.
///
/// N'écrit que ce qui change entre le composite d'avant et celui d'après :
/// la règle de [`modifier_type`]. Refuse ce que
/// [`Document::verifier_modification`] refuse, puis un élément qui sortirait
/// du monde ou tomberait dans du terrain jamais généré — et rien n'est écrit.
pub fn modifier<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    doc: &Document,
    element: u64,
    type_id: u64,
    implantation: Implantation,
    interner: &mut Interner,
) -> Result<Action, ErreurElement> {
    let neuf = doc.verifier_modification(element, type_id, &implantation)?;
    let mut apres = doc.clone();
    if let Some(e) = apres.elements.iter_mut().find(|e| e.id == element) {
        *e = neuf.clone();
    }
    if apres.rendu(&neuf)?.est_vide() {
        return Err(ErreurElement::Vide);
    }
    // L'élément, et les ouvertures qu'il porte : leur rendu dépend de lui —
    // rendues avant ET après.
    let mut concernes = vec![element];
    concernes.extend(doc.ouvertures_de(element).map(|o| o.id));
    let (rapport, cases) = redessiner(staging, doc, &apres, &concernes, interner)?;
    // De quoi rejouer : l'élément tel qu'il devient, son type, et le mur
    // d'une ouverture — sans lui, l'extrait ne se relirait pas.
    let mut elements = vec![neuf];
    if let Some(h) = elements[0].implantation.hote().and_then(|h| doc.element(h)) {
        elements.push(h.clone());
    }
    let types = elements
        .iter()
        .filter_map(|x| apres.type_(x.type_id).cloned())
        .collect();
    let params = Document::extrait(types, elements).encoder();
    Ok(Action {
        rapport,
        doc: apres,
        type_id,
        element: Some(element),
        cases,
        redessines: concernes.len(),
        params,
        ..Default::default()
    })
}

/// **Retire un élément** : ses cases rendent ce que les autres éléments y
/// montrent, ou de l'air. Son identifiant n'est jamais redonné.
pub fn supprimer<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    doc: &Document,
    element: u64,
    interner: &mut Interner,
) -> Result<Action, ErreurElement> {
    let e = doc
        .element(element)
        .cloned()
        .ok_or(ErreurElement::ElementInconnu(element))?;
    // Un mur emporte ses ouvertures : sans lui, elles n'auraient plus rien à
    // percer — et le document refuserait de se relire.
    let emportes: Vec<u64> = doc.ouvertures_de(element).map(|o| o.id).collect();
    let mut retires = vec![element];
    retires.extend(&emportes);
    let mut apres = doc.clone();
    apres.elements.retain(|x| !retires.contains(&x.id));
    let (rapport, cases) = redessiner(staging, doc, &apres, &retires, interner)?;
    // De quoi rejouer : les éléments retirés, leurs types, et le mur d'une
    // ouverture retirée seule — sans lui, l'extrait ne se relirait pas.
    let mut elements: Vec<Element> = retires
        .iter()
        .filter_map(|&id| doc.element(id).cloned())
        .collect();
    if let Some(h) = e.implantation.hote().and_then(|h| doc.element(h)) {
        elements.push(h.clone());
    }
    let types = elements
        .iter()
        .filter_map(|x| doc.type_(x.type_id).cloned())
        .collect();
    let params = Document::extrait(types, elements).encoder();
    Ok(Action {
        rapport,
        doc: apres,
        type_id: e.type_id,
        element: Some(element),
        cases,
        emportes: emportes.len(),
        params,
        ..Default::default()
    })
}

/// **Supprime un type** que plus aucun élément n'emploie. Le document seul
/// change.
pub fn supprimer_type(doc: &Document, type_id: u64) -> Result<Action, ErreurElement> {
    doc.type_(type_id)
        .ok_or(ErreurElement::TypeInconnu(type_id))?;
    let n = doc.elements_de(type_id).count();
    if n > 0 {
        return Err(ErreurElement::TypeEmploye {
            type_id,
            elements: n,
        });
    }
    let mut d = doc.clone();
    let t = d.type_(type_id).cloned().into_iter().collect();
    d.types.retain(|t| t.id != type_id);
    Ok(Action {
        doc: d,
        type_id,
        params: Document::extrait(t, Vec::new()).encoder(),
        ..Default::default()
    })
}

/// **Redessine des éléments** : la différence entre le composite d'`avant` et
/// celui d'`apres`, sur les cases qu'ils couvrent dans l'un ou l'autre.
///
/// Les éléments `concernes` sont ceux dont le rendu peut changer ; les autres
/// n'entrent dans le composite que s'ils les TOUCHENT — reconnus à leur
/// emprise, sans être rendus — et sont alors rendus une fois, identiques des
/// deux côtés. Dimension par dimension : un composite ne traverse pas les
/// mondes.
fn redessiner<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    avant: &Document,
    apres: &Document,
    concernes: &[u64],
    interner: &mut Interner,
) -> Result<(RapportRegion, u64), ErreurElement> {
    // Les rendus d'avant et d'après des éléments concernés, et leurs
    // dimensions — dans l'ordre où elles apparaissent, pour que l'action soit
    // la même d'une fois à l'autre.
    let mut vieux: BTreeMap<u64, (Element, Rendu)> = BTreeMap::new();
    let mut neufs: BTreeMap<u64, (Element, Rendu)> = BTreeMap::new();
    let mut dims: Vec<Dimension> = Vec::new();
    for &id in concernes {
        for (d, table) in [(avant, &mut vieux), (apres, &mut neufs)] {
            if let Some((e, r)) = rendu_de(d, id)? {
                if !dims.contains(&e.dim) {
                    dims.push(e.dim.clone());
                }
                table.insert(id, (e, r));
            }
        }
    }

    let mut total = RapportRegion::default();
    let mut cases = 0u64;
    for dim in dims {
        // La zone : tout ce que les concernés couvrent, avant ou après.
        let mut zone = Ensemble::new();
        let mut boites: Vec<BBox> = Vec::new();
        for (e, r) in vieux.values().chain(neufs.values()) {
            if e.dim != dim {
                continue;
            }
            let tout = r.tout();
            boites.extend(tout.bornes());
            zone.unir(&tout);
        }
        if zone.is_empty() {
            continue;
        }
        // Les autres, s'ils touchent.
        let mut autres: BTreeMap<u64, Rendu> = BTreeMap::new();
        for e in &apres.elements {
            if e.dim != dim || concernes.contains(&e.id) {
                continue;
            }
            let touche = apres
                .emprise(e)
                .is_some_and(|b| boites.iter().any(|z| z.intersects(&b)));
            if touche {
                if let Some((_, r)) = rendu_de(apres, e.id)? {
                    autres.insert(e.id, r);
                }
            }
        }
        let ca = composer(dans_l_ordre(&vieux, &autres, &dim), &zone);
        let cb = composer(dans_l_ordre(&neufs, &autres, &dim), &zone);
        let ecart = difference(&ca, &cb);
        cases += ecart.iter().map(|(_, e)| e.len()).sum::<u64>();
        if let Err(err) = ecrire(staging, &dim, ecart, interner, &mut total) {
            return Err(abandonner(staging, &total, err));
        }
    }
    Ok((total, cases))
}

/// Le rendu d'un élément du document, avec l'élément ; `None` s'il n'y est
/// pas — un élément retiré n'a pas de rendu « après ».
fn rendu_de(d: &Document, id: u64) -> Result<Option<(Element, Rendu)>, ErreurElement> {
    let Some(e) = d.element(id) else {
        return Ok(None);
    };
    Ok(Some((e.clone(), d.rendu(e)?)))
}

/// Les rendus d'une dimension dans l'ordre des identifiants — l'ordre du
/// composite —, concernés et voisins mêlés.
fn dans_l_ordre<'a>(
    concernes: &'a BTreeMap<u64, (Element, Rendu)>,
    autres: &'a BTreeMap<u64, Rendu>,
    dim: &Dimension,
) -> impl Iterator<Item = &'a Rendu> {
    let mut v: Vec<(u64, &Rendu)> = concernes
        .iter()
        .filter(|(_, (e, _))| &e.dim == dim)
        .map(|(id, (_, r))| (*id, r))
        .chain(autres.iter().map(|(id, r)| (*id, r)))
        .collect();
    v.sort_unstable_by_key(|(id, _)| *id);
    v.into_iter().map(|(_, r)| r)
}

/// Ce qu'une action a déjà écrit est DÉFAIT avant que l'erreur ne remonte :
/// resté là sans entrée de journal, aucun Ctrl+Z ne l'atteindrait.
fn abandonner<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    rapport: &RapportRegion,
    cause: ErreurElement,
) -> ErreurElement {
    if rapport.patches.is_empty() {
        return cause;
    }
    match defaire_rapport(staging, rapport) {
        Ok(_) => cause,
        Err(defaire) => ErreurElement::AMoitie {
            cause: Box::new(cause),
            defaire,
        },
    }
}

/// **La jonction : lire le document, faire l'action, l'enregistrer** — en une
/// fois, et UNE entrée de journal : les correctifs des chunks, puis celui du
/// document. Un Ctrl+Z défait la modification d'un type ET les vingt murs
/// qu'elle a redessinés.
///
/// Rend l'action et les enregistrements à ranger dans la séance ; `None`
/// quand rien n'a changé — une entrée qui ne défait rien serait un Ctrl+Z
/// pour rien.
pub fn faire<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    journal: &mut Journal,
    label: &str,
    horodatage: i64,
    action: impl FnOnce(&Document) -> Result<Action, ErreurElement>,
) -> Result<(Action, Option<Vec<Record>>), ErreurElement> {
    let (avant, doc) = Document::lire(staging)?;
    let a = action(&doc)?;
    let records = enregistrer(staging, &a, &avant, journal, label, horodatage)?;
    Ok((a, records))
}

/// Le document d'après est écrit dans la copie de travail ici — les chunks
/// l'ont déjà été par l'action. S'il ne s'écrit pas, les chunks sont DÉFAITS :
/// un mur posé que le document ne connaîtrait pas ne suivrait jamais son type.
fn enregistrer<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    action: &Action,
    avant: &[u8],
    journal: &mut Journal,
    label: &str,
    horodatage: i64,
) -> Result<Option<Vec<Record>>, ErreurElement> {
    let apres = action.doc.encoder();
    let patch = FichierPatch::entre(FICHIER, avant, &apres);
    if patch.is_some() {
        if let Err(e) = staging.ecrire_fichier(FICHIER, &apres) {
            return Err(abandonner(
                staging,
                &action.rapport,
                ErreurElement::Edition(e.into()),
            ));
        }
    }
    let mut genre = action.rapport.genre("element", action.params.clone());
    let vide = match &mut genre {
        Genre::Operation { corrections, .. } => {
            if let Some(p) = patch {
                corrections.push(Correction::Fichier(p));
            }
            corrections.is_empty()
        }
        Genre::Reprise => true,
    };
    if vide {
        return Ok(None);
    }
    Ok(Some(journal.pousser(label, horodatage, genre)))
}
