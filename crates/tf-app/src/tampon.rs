//! **Le TAMPON** — le *Stamp* d'Axiom : poser d'un clic le presse-papiers, ou
//! un plan tiré parmi plusieurs, CONTRE la face visée et centré sur elle,
//! tourné et retourné au hasard. L'outil reste en main : on sème.
//!
//! **Le tirage est un NUMÉRO, pas un état.** Ce qu'un clic pose se hache sur
//! la graine du projet et le numéro du tirage (`tf_ops::hash3`, l'invariant
//! n° 5) ; chaque pose passe au numéro suivant, le clic droit aussi. Deux
//! conséquences, voulues :
//!
//! - **L'aperçu est ce qui sera posé.** Il appelle [`tirer`] sur les mêmes
//!   entrées que le clic ; aucun générateur ne peut avancer entre les deux.
//! - **L'aperçu ne bouge pas avec la souris.** Hacher la case visée aurait
//!   changé le plan et son orientation à chaque bloc survolé : on viserait
//!   un chêne et poserait un bouleau. Ici le tirage ne change que quand on
//!   le demande — on regarde ce qui vient, on va le poser où l'on veut.
//!
//! Ce que le journal garde n'est pas le tirage mais la pose (le plan, sa
//! case, son orientation) : rejouer ne retire rien au sort.
//!
//! Pur : rien ici ne lit de monde ni de fichier. Le fil moteur garde les plans
//! (`Commande::ChargerPlans`) et pose (`Commande::Tamponner`), l'état décide
//! quoi poser où.

use std::path::PathBuf;

use tf_blocks::Transfo;
use tf_ops::TransfoBoite;
use tf_world::coords::{BBox, BlockPos};
use tf_world::selection::Direction;

/// Les sels du tirage — FIGÉS : les changer changerait ce que chaque numéro
/// tire, et la suite qu'on a vue avec une graine ne reviendrait plus.
const SEL_PLAN: u64 = 0x7A4D_2C91_E3B5_0F68;
const SEL_ORIENTATION: u64 = 0x1F86_B3D4_9A02_C7E5;

/// Le plus grand poids d'un plan : neuf chênes pour un bouleau, et une
/// réglette qui reste lisible.
pub const POIDS_MAX: u32 = 9;

/// Le plus de plans qu'un tampon tient : de quoi semer une forêt variée, et
/// une fiche qui tient sans défiler sur un écran de portable.
pub const PLANS_MAX: usize = 16;

/// D'où vient ce que le tampon pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// Le presse-papiers, tel qu'il est.
    #[default]
    Presse,
    /// Un plan de la bibliothèque, tiré parmi ceux du tampon selon leur
    /// poids.
    Plans,
}

/// Un plan du tampon, et son poids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDuTampon {
    pub chemin: PathBuf,
    /// Ce que la fiche et l'historique en disent : son nom dans la
    /// bibliothèque.
    pub nom: String,
    /// De 1 à [`POIDS_MAX`] : combien de fois il compte dans le tirage.
    pub poids: u32,
}

/// **Les réglages du tampon.**
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReglageTampon {
    pub source: Source,
    pub plans: Vec<PlanDuTampon>,
    /// Tourner chaque pose d'un quart de tour tiré au hasard.
    pub tourner: bool,
    /// Retourner chaque pose au hasard (un des deux miroirs, ou non).
    pub retourner: bool,
    /// Poser aussi l'air du plan — non par défaut : on sème des arbres sur
    /// un terrain, on ne creuse pas une boîte autour de chacun.
    pub avec_air: bool,
    /// Le numéro du tirage.
    pub tirage: u32,
}

impl ReglageTampon {
    /// **Les orientations entre lesquelles ce réglage tire**, prises dans
    /// celles d'une pose (`etat::ORIENTATIONS` — les deux miroirs DIAGONAUX
    /// n'y sont pas : aucune règle d'état ne les dérive) : tourner tire les
    /// quarts de tour, retourner les miroirs, et « telle quelle » est
    /// toujours du nombre. `None` quand il ne tire rien — l'orientation est
    /// alors celle qu'on a choisie à la main.
    pub fn orientations(&self) -> Option<Vec<Option<Transfo>>> {
        if !self.tourner && !self.retourner {
            return None;
        }
        Some(
            crate::etat::ORIENTATIONS
                .into_iter()
                .filter(|t| match t {
                    None => true,
                    Some(t) if t.est_miroir() => self.retourner,
                    Some(_) => self.tourner,
                })
                .collect(),
        )
    }

    /// Ajoute un plan au tampon ; ce qu'il rend dit pourquoi il ne l'a pas
    /// fait.
    pub fn ajouter(&mut self, chemin: PathBuf, nom: String) -> Result<(), &'static str> {
        if self.plans.iter().any(|p| p.chemin == chemin) {
            return Err("déjà dans le tampon");
        }
        if self.plans.len() >= PLANS_MAX {
            return Err("le tampon est plein");
        }
        self.plans.push(PlanDuTampon {
            chemin,
            nom,
            poids: 1,
        });
        Ok(())
    }
}

/// Un nombre tiré dans `0..n` des bits HAUTS du hachage — sans modulo, donc
/// sans biais vers les premières cases.
fn parmi(h: u64, n: u64) -> u64 {
    ((h as u128 * n as u128) >> 64) as u64
}

/// Le hachage d'un tirage : un numéro, une graine, un sel.
fn hache(seed: u64, tirage: u32, sel: u64) -> u64 {
    tf_ops::hash3(tirage as i32, 0, 0, seed ^ sel)
}

/// **Quel plan, parmi des plans PESÉS** : chacun compte autant de fois que
/// son poids. `None` quand rien ne pèse.
pub fn choisir_plan(seed: u64, tirage: u32, poids: &[u32]) -> Option<usize> {
    let total: u64 = poids.iter().map(|&p| p as u64).sum();
    if total == 0 {
        return None;
    }
    // `t < total` : la position tombe toujours sur un plan.
    let mut t = parmi(hache(seed, tirage, SEL_PLAN), total);
    poids.iter().position(|&p| {
        let ici = t < p as u64;
        if !ici {
            t -= p as u64;
        }
        ici
    })
}

/// **Quelle orientation** — tirée parmi celles du réglage, ou celle qu'on a
/// choisie à la main quand il ne tire rien.
pub fn choisir_orientation(
    seed: u64,
    r: &ReglageTampon,
    a_la_main: Option<Transfo>,
) -> Option<Transfo> {
    match r.orientations() {
        None => a_la_main,
        Some(o) => o[parmi(hache(seed, r.tirage, SEL_ORIENTATION), o.len() as u64) as usize],
    }
}

/// Ce qu'un tirage donne : quel plan (son rang dans le tampon ; `None` pour
/// le presse-papiers), dans quelle orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tirage {
    pub plan: Option<usize>,
    pub transfo: Option<Transfo>,
}

/// **Le tirage du moment.** `None` quand la source n'a rien à poser — des
/// plans demandés, mais aucun qui pèse.
pub fn tirer(seed: u64, r: &ReglageTampon, a_la_main: Option<Transfo>) -> Option<Tirage> {
    let plan = match r.source {
        Source::Presse => None,
        Source::Plans => {
            let poids: Vec<u32> = r.plans.iter().map(|p| p.poids).collect();
            Some(choisir_plan(seed, r.tirage, &poids)?)
        }
    };
    Some(Tirage {
        plan,
        transfo: choisir_orientation(seed, r, a_la_main),
    })
}

/// La taille d'un plan une fois orienté — la règle du presse-papiers
/// (`TransfoBoite::taille_apres`), pas une seconde copie.
pub fn taille_orientee(taille: [u32; 3], t: Option<Transfo>) -> [u32; 3] {
    t.map_or(taille, |t| t.taille_apres(taille))
}

/// **Où un plan se pose** : CONTRE la face visée, centré sur elle. Le long de
/// l'axe de la face, il part de la case de pose et s'éloigne du bloc visé —
/// sur un sol, son pied est sur la case de pose ; sous un plafond, il pend ;
/// contre un mur, il s'y adosse. Sur les deux autres axes, il est centré sur
/// la case de pose ; quand sa largeur est paire, la case de trop va du côté
/// des coordonnées basses.
///
/// `None` quand il ne tiendrait pas dans les entiers — au bout des `i32`,
/// jamais dans un monde de Minecraft —, ou qu'il est vide.
pub fn boite(pose: BlockPos, face: Direction, taille: [u32; 3]) -> Option<BBox> {
    if taille.contains(&0) {
        return None;
    }
    let p = [pose.x as i64, pose.y as i64, pose.z as i64];
    let mut min = [0i64; 3];
    for k in 0..3 {
        let s = taille[k] as i64;
        min[k] = if k != face.axe() {
            p[k] - s / 2
        } else if face.positif() {
            p[k]
        } else {
            p[k] - s + 1
        };
    }
    let i = |x: i64| i32::try_from(x).ok();
    let max = [0, 1, 2].map(|k| min[k] + taille[k] as i64 - 1);
    Some(BBox {
        min: BlockPos::new(i(min[0])?, i(min[1])?, i(min[2])?),
        max: BlockPos::new(i(max[0])?, i(max[1])?, i(max[2])?),
    })
}

/// **Le repère d'une pose** : un « L » sur le dessus de sa boîte, qui dit
/// comment le plan est tourné ou retourné — un arbre carré a la même boîte
/// dans ses quatre quarts de tour. La barre longue suit la rangée NORD du
/// plan tel qu'on l'a rangé, d'ouest en est ; la courte part de son coin
/// nord-ouest vers le sud, d'une DEMI-case. Plus courte que la longue dès
/// que celle-ci existe, elle empêche le L de se confondre avec son reflet
/// sur la diagonale : à bras égaux, un plan de 2 × 2 tourné d'un quart et le
/// même retourné d'est en ouest montreraient le même L.
///
/// Deux orientations qui envoient chaque case au même endroit donnent le
/// même repère — un plan d'une case de large ne change pas sous le miroir
/// est-ouest, et son repère non plus ; deux qui ne le font pas en donnent
/// deux. Les cases viennent de la règle du presse-papiers
/// (`TransfoBoite::case_apres`) : le repère montre où ARRIVENT ces cases,
/// pas où une seconde formule croirait qu'elles arrivent.
///
/// Rend le coin, le bout de la barre longue et celui de la courte, à la
/// hauteur du dessus de la boîte ; une barre sans longueur rend le coin.
/// `taille` est celle du plan RANGÉ, avant l'orientation ; `None` quand elle
/// est vide.
pub fn repere(b: BBox, taille: [u32; 3], t: Option<Transfo>) -> Option<[[f32; 3]; 3]> {
    let [sx, _, sz] = taille;
    if sx == 0 || sz == 0 {
        return None;
    }
    let case = |x: u32, z: u32| -> [f32; 3] {
        let (ax, az) = match t {
            Some(t) => t.case_apres((x, z), (sx, sz)),
            None => (x, z),
        };
        [
            b.min.x as f32 + ax as f32 + 0.5,
            b.max.y as f32 + 1.0,
            b.min.z as f32 + az as f32 + 0.5,
        ]
    };
    let coin = case(0, 0);
    let court = if sz >= 2 {
        let suivante = case(0, 1);
        [
            (coin[0] + suivante[0]) / 2.0,
            coin[1],
            (coin[2] + suivante[2]) / 2.0,
        ]
    } else {
        coin
    };
    Some([coin, case(sx - 1, 0), court])
}
