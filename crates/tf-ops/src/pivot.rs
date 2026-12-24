//! **Tourner ou retourner la sélection SUR PLACE** — Ctrl+R et Ctrl+M dans
//! la coque, le *Rotate* et le *Flip* d'Axiom, un `//rotate` suivi d'un
//! `//paste` au même endroit pour qui vient de WorldEdit.
//!
//! Le presse-papiers savait tourner un extrait ; il manquait de le reposer LÀ
//! OÙ IL ÉTAIT, sans détour par un clic de collage, et en UNE entrée de
//! journal : lire, transformer en mémoire, effacer la source, reposer, faire
//! suivre les entités.
//!
//! ## Où atterrit le résultat
//!
//! La boîte tourne autour de son CENTRE. Un quart de tour échange largeur et
//! profondeur ; quand leur différence est impaire, le centre tombe entre deux
//! blocs et il faut choisir un côté. La division TRONQUE vers zéro, et c'est
//! ce qui rend les gestes réversibles : deux quarts de tour, ou un quart et
//! son inverse, ramènent la boîte EXACTEMENT où elle était. Une division
//! plancher la ferait glisser d'un bloc à chaque paire — une tour tournée
//! quatre fois aurait voyagé.
//!
//! ## Ce qui suit
//!
//! Les blocs et leurs états (par les règles DÉRIVÉES du pack — sans elles, les
//! cases tournent et les orientations restent, et l'hôte le dit), les block
//! entities avec leur case, les entités avec leur position, leur lacet et leur
//! `UUID` : c'est la même entité, qui a tourné. Une forme libre (lasso,
//! baguette) tourne pour ce qu'elle est : son dehors n'est ni effacé ni écrit.

use tf_anvil::{Interner, StateId};
use tf_blocks::Transfo;
use tf_world::coords::{BBox, BlockPos};
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

use crate::edition::{
    appliquer, coller, echouer, extrait_de_forme, garder_l_arrivee, Erreur, Pas, RapportRegion,
    HORS_FORME,
};
use crate::ensemble::Ensemble;
use crate::forme::Forme;
use crate::masque::Masque;
use crate::mobiles::Approche;
use crate::motif::Motif;
use crate::plan::Plan;
use crate::presse::{Collage, TransfoBoite};

/// **La boîte d'arrivée** : même centre, largeur et profondeur échangées par
/// un quart de tour. Un miroir et un demi-tour la laissent où elle est.
///
/// `None` si elle sortait des coordonnées qu'un bloc peut avoir.
pub fn boite_apres(sel: &BBox, t: Transfo) -> Option<BBox> {
    let (sx, sy, sz) = sel.size();
    let [nx, _, nz] = t.taille_apres([sx, sy, sz]);
    // En `i64` : une différence de deux tailles `u32` ne tient pas en `i32`,
    // et la division doit TRONQUER (voir l'en-tête), ce que `/` fait sur un
    // entier signé.
    let x0 = i64::from(sel.min.x) + (i64::from(sx) - i64::from(nx)) / 2;
    let z0 = i64::from(sel.min.z) + (i64::from(sz) - i64::from(nz)) / 2;
    let c = |v: i64| i32::try_from(v).ok();
    Some(BBox::new(
        BlockPos::new(c(x0)?, sel.min.y, c(z0)?),
        BlockPos::new(
            c(x0 + i64::from(nx) - 1)?,
            sel.max.y,
            c(z0 + i64::from(nz) - 1)?,
        ),
    ))
}

/// La case où arrive `c`, une case de `sel`, la boîte d'arrivée connue.
///
/// La formule est celle des blocs d'un extrait tourné
/// (`TransfoBoite::case_apres`) : écrite ailleurs une seconde fois, elle
/// finirait par envoyer la sélection d'un côté et les blocs de l'autre.
fn arrivee_de(c: BlockPos, sel: &BBox, arrivee: &BBox, t: Transfo) -> BlockPos {
    let (sx, _, sz) = sel.size();
    // `c` est dans `sel` : la différence est positive et tient en `u32`.
    let local = |v: i32, o: i32| (i64::from(v) - i64::from(o)) as u32;
    let (ax, az) = t.case_apres((local(c.x, sel.min.x), local(c.z, sel.min.z)), (sx, sz));
    // `ax < nx` et la boîte d'arrivée tient en `i32` : la somme aussi.
    BlockPos::new(
        (i64::from(arrivee.min.x) + i64::from(ax)) as i32,
        c.y,
        (i64::from(arrivee.min.z) + i64::from(az)) as i32,
    )
}

/// **Où arrive une case** de la sélection. `None` pour une case qui n'en est
/// pas, ou une arrivée hors des coordonnées.
pub fn case_apres(c: BlockPos, sel: &BBox, t: Transfo) -> Option<BlockPos> {
    if !sel.contains(c) {
        return None;
    }
    Some(arrivee_de(c, sel, &boite_apres(sel, t)?, t))
}

/// **Les cases d'une forme libre, transformées** — la sélection de la coque
/// SUIT ce qu'elle contient, sans attendre le moteur. Une case hors de `sel`
/// n'a pas d'arrivée, et part.
pub fn cases_apres(e: &Ensemble, sel: &BBox, t: Transfo) -> Option<Ensemble> {
    let arrivee = boite_apres(sel, t)?;
    let mut n = Ensemble::new();
    for c in e.cases().filter(|&c| sel.contains(c)) {
        n.inserer(arrivee_de(c, sel, &arrivee, t));
    }
    Some(n)
}

/// Ce qu'une rotation sur place a fait.
#[derive(Debug, Default)]
pub struct Pivot {
    pub rapport: RapportRegion,
    /// La taille de l'extrait AVANT la transformation.
    pub taille: [u32; 3],
    /// Les block entities qui ont suivi leurs blocs.
    pub entites: usize,
    /// Les états que la règle ne sait pas transformer, laissés tels quels.
    pub intacts: Vec<StateId>,
    /// Les entités transformées à peu près — NOMMÉES, jamais devinées.
    pub approches: Vec<Approche>,
}

/// **Tourne ou retourne le contenu de la forme, sur place.**
///
/// Trois passes, **une entrée de journal** : effacer la forme, reposer
/// l'extrait transformé sur la boîte d'arrivée, faire suivre les entités. Rien
/// n'est écrit avant que la garde ait vérifié que tout peut arriver — une
/// source effacée dont la copie tomberait dans un chunk jamais généré serait
/// un build PERDU. Qu'une passe échoue ensuite, et celles d'avant sont
/// défaites.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pivoter<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    forme: &Forme,
    t: Transfo,
    pas: Pas,
    interner: &mut Interner,
    regle: &dyn Fn(&str, Transfo) -> Option<String>,
) -> Result<Pivot, Erreur> {
    let arrivee = boite_apres(sel, t).ok_or(Erreur::HorsDesCoordonnees)?;
    let pas = Pas { d: [0; 3], ..pas };

    // ── lire et transformer, en mémoire : rien n'est écrit
    let (extrait, pas) = extrait_de_forme(staging, dim, folder, sel, forme, pas, interner)?;
    let taille = extrait.taille;
    let entites = extrait.entites.len();
    let tourne = extrait.transformer(t, interner, regle);
    let presse = tourne.presse;
    // Le marqueur du dehors n'est pas un état que la règle ignore : le
    // compter parmi les « intacts » annoncerait un trou qui n'existe pas.
    let intacts = tourne
        .intacts
        .into_iter()
        .filter(|&s| s != HORS_FORME)
        .collect();
    // L'extrait n'emporte pas les entités : elles suivent par leur propre
    // chemin, qui les RETIRE de la source et garde leur `UUID`.
    let mut approches = tourne.approches;

    // ── la garde : tout doit pouvoir arriver, avant d'effacer quoi que ce soit
    garder_l_arrivee(
        staging,
        dim,
        folder,
        &Collage {
            presse: &presse,
            coin: arrivee.min,
            avec_air: pas.avec_air,
            air: pas.air,
            compter: false,
        },
    )?;

    // ── effacer, reposer, faire suivre
    let mut total = RapportRegion::default();
    // De l'air, et pas `pas.air` : celui-là est peut-être le marqueur du
    // dehors, qu'aucun fichier ne doit recevoir.
    let air = interner.intern("minecraft:air");
    let mut efface = Plan::nouveau(Masque::Tout, Motif::Bloc(air));
    if pas.compter {
        efface = efface.en_comptant();
    }
    // Ne s'efface que ce qui tourne : la forme, pas sa boîte.
    let efface = match forme {
        Forme::Boite => efface,
        f => efface.dans(f.clone()),
    };
    total.absorber(appliquer(staging, dim, folder, sel, &efface, interner)?);
    match coller(staging, dim, folder, &presse, arrivee.min, pas, interner) {
        Ok(r) => total.absorber(r),
        Err(e) => return Err(echouer(staging, &total, e)),
    }
    if folder == Folder::Region {
        match crate::mobiles::transformer_mobiles_dans(
            staging,
            dim,
            sel,
            forme,
            t,
            arrivee.min,
            &mut approches,
        ) {
            Ok(r) => total.absorber(r),
            Err(e) => return Err(echouer(staging, &total, e)),
        }
    }
    Ok(Pivot {
        rapport: total,
        taille,
        entites,
        intacts,
        approches,
    })
}
