//! **Extruder : faire avancer ou reculer une FACE** — le pousser-tirer de
//! SketchUp sur ce qui est BÂTI, l'*Extrude* d'Axiom.
//!
//! Le pousser-tirer de la sélection tire la face d'une BOÎTE et remplit une
//! dalle du bloc en main. Ici, la face est celle d'un mur, d'un sol, d'un toit
//! tels qu'ils sont — de n'importe quel contour — et chaque colonne prolonge
//! l'état de SA case : un mur de briques avance en briques, un rang
//! d'escaliers garde son `facing`, une façade mêlée avance mêlée.
//!
//! Trois morceaux purs, que la coque et l'exécuteur se partagent :
//!
//! - [`face`] : la face sous le curseur, par une diffusion DANS SON PLAN ;
//! - [`fronts`] : les cases d'une forme qui regardent vers la direction ;
//! - [`colonnes`] : ce qu'avancer ou reculer de N couches écrit.
//!
//! Aucun ne lit le monde : ils prennent des prédicats, comme `viser` et la
//! baguette. La coque les nourrit de la scène, l'exécuteur d'un extrait de la
//! copie de travail.
//!
//! ## Ce qui s'écrit
//!
//! **Avancer n'écrit que dans l'AIR**, et une colonne s'arrête à la première
//! case qui n'en est pas : une torche posée devant le mur arrête SA colonne
//! au lieu d'y laisser une marche flottante derrière elle. Elle s'arrête
//! aussi en rentrant dans la forme elle-même — sans ça, deux bras d'un U
//! extrudés vers le haut se marcheraient dessus.
//!
//! **Reculer vide la matière depuis la face**, couche par couche, jusqu'à la
//! première case d'air de la colonne : reculer de trois un mur d'une épaisseur
//! le perce, sans aller creuser le mobilier de la pièce derrière lui.
//!
//! Les block entities ne suivent pas, et c'est voulu : avancer un mur de
//! coffres pose des COFFRES, pas trois fois leur contenu.

use std::collections::{BTreeMap, VecDeque};

use tf_anvil::{Interner, StateId};
use tf_world::coords::{BBox, BlockPos};
use tf_world::selection::Direction;
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

use crate::edition::{appliquer, copier_blocs, echouer, Erreur, RapportRegion};
use crate::ensemble::Ensemble;
use crate::forme::Forme;
use crate::masque::Masque;
use crate::motif::Motif;
use crate::plan::Plan;

/// Au-delà, une face ne se lit plus et ne se pousse plus d'un geste — la
/// même borne que la baguette, pour la même raison.
pub const LIMITE_DEFAUT: u64 = crate::baguette::LIMITE_DEFAUT;

/// Le plus de couches qu'un geste fait avancer ou reculer. Le paramètre de
/// l'opération s'y borne, et la saisie de la coque aussi.
pub const COUCHES_MAX: i32 = 256;

/// La face trouvée sous un clic.
#[derive(Debug, Default, Clone)]
pub struct Face {
    pub cases: Ensemble,
    /// La LIMITE a coupé : la face continue au-delà. Le dire, sinon un mur à
    /// moitié avancé se lit « l'outil a un bug ».
    pub tronquee: bool,
}

/// La case à `k` pas de `c` dans la direction `pas`, si elle existe : un
/// monde s'arrête à `i32`, et un débordement ici serait une case prise à
/// l'autre bout du monde.
pub fn voisine(c: BlockPos, pas: [i32; 3], k: i32) -> Option<BlockPos> {
    let un = |a: i32, d: i32| a.checked_add(d.checked_mul(k)?);
    Some(BlockPos::new(
        un(c.x, pas[0])?,
        un(c.y, pas[1])?,
        un(c.z, pas[2])?,
    ))
}

/// Les quatre directions du PLAN d'une face, dans un ordre fixe.
pub fn dans_le_plan(sortie: Direction) -> [Direction; 4] {
    let a = sortie.axe();
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    [
        Direction::depuis(b, false),
        Direction::depuis(b, true),
        Direction::depuis(c, false),
        Direction::depuis(c, true),
    ]
}

/// **La face sous un clic** : depuis `depart`, les cases que `accepte`
/// prend, dont la voisine vers `sortie` est `expose`e — et qui restent DANS
/// LE PLAN du départ, reliées par leurs côtés.
///
/// Le plan, c'est ce qui fait une face au sens de SketchUp. Une diffusion
/// dans les trois dimensions grimperait du mur au toit par l'arête qu'ils
/// partagent, et pousser le mur pousserait le toit de travers. Et les côtés,
/// pas les coins : deux murs qui ne se touchent qu'en diagonale sont deux
/// faces.
///
/// `expose` reçoit la case DEVANT : c'est l'appelant qui sait ce qui cache
/// une face — la coque répond « tout ce qui n'occupe pas sa case », pour
/// qu'une fleur posée au pied du mur ne coupe pas la face en deux.
///
/// Rend une face vide si le départ ne compte pas : un clic sur une face
/// cachée ne sélectionne rien.
pub fn face(
    depart: BlockPos,
    sortie: Direction,
    accepte: &dyn Fn(BlockPos) -> bool,
    expose: &dyn Fn(BlockPos) -> bool,
    limite: u64,
) -> Face {
    let mut f = Face::default();
    let devant = sortie.pas();
    let en_est = |c: BlockPos| accepte(c) && voisine(c, devant, 1).is_some_and(expose);
    if limite == 0 || !en_est(depart) {
        return f;
    }
    let pas = dans_le_plan(sortie);
    let mut file = VecDeque::new();
    f.cases.inserer(depart);
    file.push_back(depart);
    while let Some(c) = file.pop_front() {
        for d in pas {
            let Some(n) = voisine(c, d.pas(), 1) else {
                continue;
            };
            if f.cases.contient(n) || !en_est(n) {
                continue;
            }
            if f.cases.len() >= limite {
                // Il reste au moins cette case-là : la limite a coupé.
                f.tronquee = true;
                return f;
            }
            f.cases.inserer(n);
            file.push_back(n);
        }
    }
    f
}

/// **Les cases de FRONT** d'une forme : dans la forme et dans la sélection,
/// et dont la voisine vers `sortie` n'y est pas. C'est la face qui avance.
///
/// Pour une boîte, sa tranche du côté de la direction ; pour un ensemble, ses
/// cases sans voisine devant — une face plate de l'outil y est entière, un U
/// y donne le haut de ses DEUX bras. Les autres volumes se parcourent case par
/// case, sur leurs bornes : l'appelant a vérifié que c'est raisonnable.
pub fn fronts(forme: &Forme, sel: &BBox, sortie: Direction) -> Vec<BlockPos> {
    let d = sortie.pas();
    let dedans = |p: BlockPos| sel.contains(p) && forme.contient(p.x, p.y, p.z);
    let devant = |p: BlockPos| voisine(p, d, 1).is_none_or(|n| !dedans(n));
    match forme {
        Forme::Boite => {
            let a = sortie.axe();
            let mut lo = [sel.min.x, sel.min.y, sel.min.z];
            let mut hi = [sel.max.x, sel.max.y, sel.max.z];
            if sortie.positif() {
                lo[a] = hi[a];
            } else {
                hi[a] = lo[a];
            }
            cases_de(&BBox::new(
                BlockPos::new(lo[0], lo[1], lo[2]),
                BlockPos::new(hi[0], hi[1], hi[2]),
            ))
            .collect()
        }
        Forme::Cases(e) => e.cases().filter(|&c| dedans(c) && devant(c)).collect(),
        _ => {
            let Some(b) = forme.bornes().and_then(|b| b.intersection(sel)) else {
                return Vec::new();
            };
            cases_de(&b).filter(|&c| dedans(c) && devant(c)).collect()
        }
    }
}

/// Les cases d'une boîte, en ordre YZX.
fn cases_de(b: &BBox) -> impl Iterator<Item = BlockPos> + '_ {
    (b.min.y..=b.max.y).flat_map(move |y| {
        (b.min.z..=b.max.z)
            .flat_map(move |z| (b.min.x..=b.max.x).map(move |x| BlockPos::new(x, y, z)))
    })
}

/// **La boîte à lire** pour extruder ces fronts : leurs bornes, prolongées
/// des couches dans le sens du geste. `None` sans front ou sans couche.
pub fn boite_lue(fronts: &[BlockPos], sortie: Direction, couches: i32) -> Option<BBox> {
    if couches == 0 {
        return None;
    }
    let mut it = fronts.iter();
    let p0 = it.next()?;
    let mut lo = [p0.x, p0.y, p0.z];
    let mut hi = lo;
    for p in it {
        for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
            lo[k] = lo[k].min(v);
            hi[k] = hi[k].max(v);
        }
    }
    let a = sortie.axe();
    // Avancer lit les couches DEVANT la face ; reculer lit la face et les
    // couches DERRIÈRE elle, la face comprise.
    let (vers_le_haut, n) = if couches > 0 {
        (sortie.positif(), couches)
    } else {
        (!sortie.positif(), -couches - 1)
    };
    if vers_le_haut {
        hi[a] = hi[a].saturating_add(n);
    } else {
        lo[a] = lo[a].saturating_sub(n);
    }
    Some(BBox::new(
        BlockPos::new(lo[0], lo[1], lo[2]),
        BlockPos::new(hi[0], hi[1], hi[2]),
    ))
}

/// Ce qu'une extrusion écrit.
#[derive(Debug, Default, Clone)]
pub struct Extrusion {
    /// Les cases à POSER, chacune avec l'état de la case de face qu'elle
    /// prolonge.
    pub poses: Vec<(BlockPos, StateId)>,
    /// Les cases à VIDER. Un ensemble : deux fronts d'une même colonne (les
    /// deux bras d'un U qu'on fait reculer) désigneraient sinon deux fois la
    /// même case.
    pub retraits: Ensemble,
}

impl Extrusion {
    /// Les poses rangées par ÉTAT, dans un ordre fixe : une passe d'écriture
    /// par état, et deux exécutions du même geste font les mêmes passes.
    pub fn par_etat(&self) -> BTreeMap<StateId, Ensemble> {
        let mut m: BTreeMap<StateId, Ensemble> = BTreeMap::new();
        for &(p, s) in &self.poses {
            m.entry(s).or_default().inserer(p);
        }
        m
    }

    pub fn est_vide(&self) -> bool {
        self.poses.is_empty() && self.retraits.is_empty()
    }
}

/// **Ce qu'avancer (couches > 0) ou reculer (couches < 0) écrit**, colonne
/// par colonne depuis chaque front.
///
/// `etat` lit le monde, `est_air` dit ce qui compte comme vide, `dedans` dit
/// ce qui appartient à la forme qu'on extrude. Un front d'air n'avance pas :
/// il n'a pas d'état à prolonger.
pub fn colonnes(
    fronts: &[BlockPos],
    sortie: Direction,
    couches: i32,
    etat: &dyn Fn(BlockPos) -> StateId,
    est_air: &dyn Fn(StateId) -> bool,
    dedans: &dyn Fn(BlockPos) -> bool,
) -> Extrusion {
    let mut e = Extrusion::default();
    let d = sortie.pas();
    let n = couches.clamp(-COUCHES_MAX, COUCHES_MAX);
    for &c in fronts {
        if n > 0 {
            let s = etat(c);
            if est_air(s) {
                continue;
            }
            for k in 1..=n {
                let Some(t) = voisine(c, d, k) else { break };
                // La forme elle-même arrête la colonne, comme ce qui est bâti.
                if dedans(t) || !est_air(etat(t)) {
                    break;
                }
                e.poses.push((t, s));
            }
        } else {
            for k in 0..-n {
                let Some(t) = voisine(c, d, -k) else { break };
                if est_air(etat(t)) {
                    break;
                }
                e.retraits.inserer(t);
            }
        }
    }
    e
}

/// **L'extrusion, sur la copie de travail** : les fronts, UNE lecture, les
/// colonnes, puis une passe par état posé et une passe de retrait — une seule
/// entrée de journal pour le tout. Rend aussi le nombre de cases lues.
#[allow(clippy::too_many_arguments)]
pub(crate) fn extruder<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    forme: &Forme,
    sortie: Direction,
    couches: i32,
    compter: bool,
    interner: &mut Interner,
) -> Result<(RapportRegion, u64), Erreur> {
    let couches = couches.clamp(-COUCHES_MAX, COUCHES_MAX);
    if couches == 0 {
        return Ok((RapportRegion::default(), 0));
    }
    // Un volume se parcourt case par case pour trouver son front : sa boîte
    // se borne comme un extrait, AVANT de la parcourir.
    if !matches!(forme, Forme::Boite | Forme::Cases(_)) {
        let b = forme
            .bornes()
            .and_then(|b| b.intersection(sel))
            .unwrap_or(*sel);
        crate::edition::verifier_materialisable(&b, crate::edition::OCTETS_COPIE)?;
    }
    let fr = fronts(forme, sel, sortie);
    let Some(boite) = boite_lue(&fr, sortie, couches) else {
        return Ok((RapportRegion::default(), 0));
    };
    let p = copier_blocs(staging, dim, folder, &boite, interner)?;
    let lues = boite.volume() as u64;
    let air = interner.intern("minecraft:air");
    let airs: Vec<StateId> = crate::catalogue::AIRS
        .iter()
        .map(|a| interner.intern(a))
        .collect();
    // Hors de la boîte lue, de l'air — ce qui n'arrive pas : `boite_lue`
    // couvre chaque case qu'une colonne peut atteindre.
    let etat = |b: BlockPos| {
        let l = |v: i32, o: i32| u32::try_from(i64::from(v) - i64::from(o)).ok();
        match (
            l(b.x, boite.min.x),
            l(b.y, boite.min.y),
            l(b.z, boite.min.z),
        ) {
            (Some(x), Some(y), Some(z)) => p.get(x, y, z).unwrap_or(air),
            _ => air,
        }
    };
    let est_air = |id: StateId| airs.contains(&id);
    let dedans = |b: BlockPos| sel.contains(b) && forme.contient(b.x, b.y, b.z);
    let ext = colonnes(&fr, sortie, couches, &etat, &est_air, &dedans);

    // **Le masque est TOUT, et c'est voulu.** `colonnes` n'a gardé que de
    // l'air pour avancer et du bâti pour reculer, lus dans cette copie un
    // instant plus tôt : un second filtre à l'écriture ne pourrait rien
    // changer — une mutation l'a montré, il ne faisait rougir aucun test.
    let mut total = RapportRegion::default();
    for (s, cases) in ext.par_etat() {
        let Some(portee) = cases.bornes() else {
            continue;
        };
        let mut plan = Plan::nouveau(Masque::Tout, Motif::Bloc(s)).dans(Forme::cases(cases));
        if compter {
            plan = plan.en_comptant();
        }
        match appliquer(staging, dim, folder, &portee, &plan, interner) {
            Ok(r) => total.absorber(r),
            Err(e) => return Err(echouer(staging, &total, e)),
        }
    }
    if let Some(portee) = ext.retraits.bornes() {
        let mut plan =
            Plan::nouveau(Masque::Tout, Motif::Bloc(air)).dans(Forme::cases(ext.retraits));
        if compter {
            plan = plan.en_comptant();
        }
        match appliquer(staging, dim, folder, &portee, &plan, interner) {
            Ok(r) => total.absorber(r),
            Err(e) => return Err(echouer(staging, &total, e)),
        }
    }
    Ok((total, lues))
}
