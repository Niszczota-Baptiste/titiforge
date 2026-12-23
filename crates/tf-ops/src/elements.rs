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
    appliquer, chunks_absents, defaire_rapport, peut_creer, Erreur, RapportRegion,
};
use crate::ensemble::Ensemble;
use crate::forme::Forme;
use crate::masque::Masque;
use crate::motif::Motif;
use crate::plan::Plan;
use crate::trace::{self, etalement, Refus, EPAISSEUR_MAX};

/// Le fichier du monde qui porte le document : `titiforge-elements`, à la
/// racine de la save — à côté de celui des composants.
pub const FICHIER: &str = "elements";

/// Magie du format. Un format se reconnaît à ses OCTETS.
const MAGIE: &[u8; 4] = b"TFE1";
/// La version écrite. Un document d'une version PLUS RÉCENTE est refusé : le
/// réécrire le tronquerait de ce qu'on n'en comprend pas.
const VERSION: u16 = 1;

/// La plus grande hauteur d'un type de mur : toute celle d'un monde 1.18.
/// Au-delà, le rendu serrerait de toute façon au plafond.
pub const HAUTEUR_MAX: u32 = 384;
/// Le plus grand entraxe de poteaux. Au-delà, un poteau intermédiaire ne
/// tombe sur aucun mur raisonnable.
pub const ENTRAXE_MAX: u32 = 1024;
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
}

impl Categorie {
    pub const TOUTES: [Categorie; 2] = [Categorie::Mur, Categorie::Dalle];

    pub const fn nom(self) -> &'static str {
        match self {
            Categorie::Mur => "mur",
            Categorie::Dalle => "dalle",
        }
    }

    /// Le code écrit dans le document — à la main : le discriminant d'un
    /// `enum` n'est pas un format de fichier.
    const fn code(self) -> u8 {
        match self {
            Categorie::Mur => 1,
            Categorie::Dalle => 2,
        }
    }

    fn depuis_code(c: u8) -> Option<Categorie> {
        match c {
            1 => Some(Categorie::Mur),
            2 => Some(Categorie::Dalle),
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

impl Gabarit {
    pub fn categorie(&self) -> Categorie {
        match self {
            Gabarit::Mur(_) => Categorie::Mur,
            Gabarit::Dalle(_) => Categorie::Dalle,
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
}

impl Implantation {
    pub fn categorie(&self) -> Categorie {
        match self {
            Implantation::Mur { .. } => Categorie::Mur,
            Implantation::Dalle { .. } => Categorie::Dalle,
        }
    }

    pub fn points(&self) -> &[[i32; 2]] {
        match self {
            Implantation::Mur { points, .. } | Implantation::Dalle { points, .. } => points,
        }
    }

    fn valider(&self) -> Result<(), String> {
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
        _ => Err(ErreurElement::Categorie {
            type_: t.gabarit.categorie(),
            element: e.implantation.categorie(),
        }),
    }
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

/// **La boîte que l'instance couvrira, sans la construire** — ou le refus.
/// De quoi refuser AVANT d'envoyer : un tracé démesuré, ou tombé hors du
/// monde, se dit tout de suite à qui le trace, et ses points restent.
/// `None` : rien à dessiner.
pub fn bornes(t: &TypeElement, e: &Element) -> Result<Option<BBox>, ErreurElement> {
    Ok(trace_de(t, e)?.and_then(|tr| tr.bornes()))
}

/// **L'instance couvre-t-elle cette case ?** Sans la rendre : son emprise
/// d'abord, ses rangées ensuite. Ce que la coque demande à chaque image pour
/// dire quel mur est sous le curseur.
pub fn contient(t: &TypeElement, e: &Element, p: BlockPos) -> bool {
    e.emprise(t).is_some_and(|b| b.contains(p))
        && matches!(trace_de(t, e), Ok(Some(tr)) if tr.contient(p))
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
/// (`peut_creer`, la seule règle).
fn garder_du_terrain<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    couches: &[(String, Ensemble)],
    colonnes: &BTreeSet<ChunkPos>,
) -> Result<(), ErreurElement> {
    let Some(bornes) = couches
        .iter()
        .filter_map(|(_, e)| e.bornes())
        .reduce(|a, b| {
            BBox::new(
                BlockPos::new(
                    a.min.x.min(b.min.x),
                    a.min.y.min(b.min.y),
                    a.min.z.min(b.min.z),
                ),
                BlockPos::new(
                    a.max.x.max(b.max.x),
                    a.max.y.max(b.max.y),
                    a.max.z.max(b.max.z),
                ),
            )
        })
    else {
        return Ok(());
    };
    if peut_creer(staging, dim, Folder::Region, &bornes).is_some() {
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
    garder_du_terrain(staging, dim, &couches, &touchees)?;
    let (absents0, presents0) = (total.chunks_absents, total.chunks_presents);
    for (bloc, cases) in couches {
        let Some(sel) = cases.bornes() else {
            continue;
        };
        let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(interner.intern(&bloc)))
            .dans(Forme::cases(cases));
        let r = appliquer(staging, dim, Folder::Region, &sel, &plan, interner)?;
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
            .find(|e| &e.dim == dim && self.type_(e.type_id).is_some_and(|t| contient(t, e, p)))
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
    fn extrait(types: Vec<TypeElement>, elements: Vec<Element>) -> Document {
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
        let mut w = W(Vec::new());
        w.octets(MAGIE).u16(VERSION).u64(self.prochain);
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
            types.push(lire_type(corps).ok_or_else(tronque)?);
        }
        let n = r.u32().ok_or_else(tronque)? as usize;
        let mut elements = Vec::new();
        for _ in 0..n {
            let corps = r.blob().ok_or_else(tronque)?;
            elements.push(lire_element(corps).ok_or_else(tronque)?);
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

fn lire_type(corps: &[u8]) -> Option<TypeElement> {
    let mut r = R { b: corps, p: 0 };
    let id = r.u64()?;
    let nom = r.texte()?;
    let gabarit = match Categorie::depuis_code(r.u8()?)? {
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
    };
    // Ce que l'écrivain écrit est canonique : un gabarit qui ne l'est pas ne
    // vient pas de lui, et le lire ferait dessiner des murs que personne
    // n'a demandés.
    if gabarit.normaliser().ok()? != gabarit {
        return None;
    }
    Some(TypeElement { id, nom, gabarit })
}

fn lire_element(corps: &[u8]) -> Option<Element> {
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
    let implantation = match Categorie::depuis_code(r.u8()?)? {
        Categorie::Mur => {
            let ferme = match r.u8()? {
                0 => false,
                1 => true,
                _ => return None,
            };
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
                "un {} ne se pose pas avec un type de {}",
                element.nom(),
                type_.nom()
            ),
            ErreurElement::Gabarit(e) => write!(f, "type refusé — {e}"),
            ErreurElement::Implantation(e) => write!(f, "tracé refusé — {e}"),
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
    /// Les éléments redessinés par une modification de type.
    pub redessines: usize,
    /// Parmi eux, ceux d'une AUTRE dimension que celle de l'appelant :
    /// redessinés aussi, mais invisibles d'ici — le compte rendu le dit.
    pub ailleurs: usize,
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
    let id = d.nouvel_id();
    let e = Element {
        id,
        type_id,
        dim: dim.clone(),
        monde,
        implantation,
    };
    let rendu = rendre(&t, &e)?;
    if rendu.est_vide() {
        return Err(ErreurElement::Vide);
    }
    let cases = rendu.cases();
    let mut rapport = RapportRegion::default();
    if let Err(err) = ecrire(staging, dim, rendu.couches, interner, &mut rapport) {
        return Err(abandonner(staging, &rapport, err));
    }
    let params = Document::extrait(vec![t], vec![e.clone()]).encoder();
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
    let concernes: Vec<u64> = doc.elements_de(type_id).map(|e| e.id).collect();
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
        action.ailleurs = doc.elements_de(type_id).filter(|e| &e.dim != dim).count();
    }
    action.doc = apres;
    Ok(action)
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
    let mut apres = doc.clone();
    apres.elements.retain(|x| x.id != element);
    let (rapport, cases) = redessiner(staging, doc, &apres, &[element], interner)?;
    let params = Document::extrait(
        doc.type_(e.type_id).cloned().into_iter().collect(),
        vec![e.clone()],
    )
    .encoder();
    Ok(Action {
        rapport,
        doc: apres,
        type_id: e.type_id,
        element: Some(element),
        cases,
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
                .type_(e.type_id)
                .and_then(|t| e.emprise(t))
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
    let t = d
        .type_(e.type_id)
        .ok_or(ErreurElement::TypeInconnu(e.type_id))?;
    Ok(Some((e.clone(), rendre(t, e)?)))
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
