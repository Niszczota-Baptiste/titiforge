//! **Le VOLUME** : le pousser-tirer de SketchUp sur une face qu'on TRACE —
//! sur un mur, un sol, un plafond, ou sur le plan de référence. Des points
//! dans le plan de la face, fermés en polygone, puis la face TIRÉE hors de
//! la matière (un volume posé du bloc en main) ou POUSSÉE dedans (un volume
//! creusé).
//!
//! Ce module est PUR : le plan d'une face, ses cases, ses couches. Les
//! gestes sont dans l'état — les points se posent par la machinerie des
//! tracés, que le mur, la dalle et le toit partagent (`Etat::cliquer_trace`,
//! le rectangle, la longueur tapée) —, les cases se rangent dans le fil
//! (`moteur::Trace::Prisme`), par la règle que la coque lit aussi pour
//! refuser avant d'envoyer (`tf_ops::trace::prisme`).

use tf_ops::trace::dans_le_plan;
use tf_world::coords::BlockPos;
use tf_world::selection::Direction;

/// **Le plafond des couches d'un volume**, dans un sens comme dans l'autre.
/// Plus que la hauteur d'un monde (384) : une tour tirée du fond du monde
/// jusqu'au plafond doit passer. Le plafond qui protège vraiment est celui
/// de la MÉMOIRE du prisme (`Refus::TropGros`), qui refuse avant de
/// construire.
pub const COUCHES_MAX: i32 = 1024;

/// **Le plan d'une face de volume** : une frontière entre deux couches de
/// cases, perpendiculaire à un axe, et le côté vers lequel la face regarde —
/// celui où un volume TIRÉ commence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanDeVolume {
    /// Le côté vers lequel la face regarde : on en sort pour tirer, on y
    /// entre pour pousser.
    pub face: Direction,
    /// Le plan `coordonnée = frontiere`, entre la case `frontiere − 1` et la
    /// case `frontiere`.
    pub frontiere: i32,
}

impl PlanDeVolume {
    /// **Le plan de la face `face` de la case `case`** — la case qu'on vise :
    /// sa frontière avec la case où l'on poserait. Le plan de référence en
    /// est un cas : venu d'au-dessus, la case sous lui et sa face du haut.
    pub fn de_la_face(case: BlockPos, face: Direction) -> PlanDeVolume {
        let c = [case.x, case.y, case.z][face.axe()];
        PlanDeVolume {
            face,
            frontiere: if face.positif() {
                c.saturating_add(1)
            } else {
                c
            },
        }
    }

    /// L'axe perpendiculaire au plan : 0 = X, 1 = Y, 2 = Z.
    pub fn axe(self) -> usize {
        self.face.axe()
    }

    /// La case du plan sous `p` : ses deux coordonnées DANS le plan, par le
    /// repère que le générateur lit (`tf_ops::trace::dans_le_plan`).
    pub fn dans_le_plan(self, p: BlockPos) -> [i32; 2] {
        dans_le_plan(self.axe(), p).0
    }

    /// Les noms des deux coordonnées du plan, dans l'ordre du repère : ce que
    /// la ligne d'état et la fiche écrivent.
    pub fn noms(self) -> [&'static str; 2] {
        match self.axe() {
            0 => ["z", "y"],
            1 => ["x", "z"],
            _ => ["x", "y"],
        }
    }

    /// **Les couches d'un volume de `n` couches**, première et dernière le
    /// long de l'axe : tiré (`n > 0`), il commence DEVANT la face, du côté où
    /// elle regarde ; poussé (`n < 0`), il entre dans la matière derrière
    /// elle, en commençant par la case qui porte la face. Zéro n'en a aucune.
    pub fn couches(self, n: i32) -> Option<(i32, i32)> {
        if n == 0 {
            return None;
        }
        let f = self.frontiere as i64;
        // Le volume le long de l'axe, compté depuis la frontière vers les
        // coordonnées CROISSANTES.
        let e = if self.face.positif() {
            n as i64
        } else {
            -(n as i64)
        };
        let (a, b) = if e > 0 {
            (f, f + e - 1)
        } else {
            (f + e, f - 1)
        };
        let serrer = |v: i64| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        Some((serrer(a), serrer(b)))
    }

    /// **La case du plan que vise un rayon**, à portée : là où il le coupe,
    /// de quelque côté qu'il vienne — la règle de la visée
    /// (`viser_frontiere`), pas une seconde formule.
    pub fn viser(self, origine: [f32; 3], direction: [f32; 3], portee: f32) -> Option<[i32; 2]> {
        let t = tf_render::viser::viser_frontiere(
            origine,
            direction,
            portee,
            self.axe(),
            self.frontiere,
        )?;
        Some(self.dans_le_plan(BlockPos::new(t.case[0], t.case[1], t.case[2])))
    }

    /// **Un point du plan, en coordonnées du monde** : `u` et `v` dans le
    /// plan, `w` le long de l'axe — le même repère que les cases, en
    /// flottants, pour dessiner.
    pub fn coin(self, u: f32, v: f32, w: f32) -> [f32; 3] {
        match self.axe() {
            0 => [w, v, u],
            1 => [u, w, v],
            _ => [u, v, w],
        }
    }

    /// **Où un rayon coupe le plan**, devant lui : `None` s'il lui est
    /// parallèle ou si le plan est derrière l'œil.
    pub fn couper(self, origine: [f32; 3], direction: [f32; 3]) -> Option<[f32; 3]> {
        let a = self.axe();
        let t = (self.frontiere as f32 - origine[a]) / direction[a];
        (t.is_finite() && t > 0.0).then(|| {
            [
                origine[0] + direction[0] * t,
                origine[1] + direction[1] * t,
                origine[2] + direction[2] * t,
            ]
        })
    }
}

/// Un segment du plan d'une face, entre deux COINS de cases : `[u, v]`
/// au coin bas de la case, en `i64` comme les arêtes d'un ensemble — le
/// coin après la dernière case peut valoir `i32::MAX + 1`.
pub type Segment = ([i64; 2], [i64; 2]);

/// **Le contour d'une face** : le bord de l'union de ses cases, en segments
/// du plan — ce que le volume occupera au bloc près, et non le polygone
/// cliqué, qui passe par le CENTRE des cases.
///
/// Depuis des rangées CANONIQUES `(v, u0, u1)` — triées, ni chevauchantes
/// ni contiguës dans une rangée (`Prisme::rangees`). Un côté droit est UN
/// segment, quelle que soit sa longueur : les bords se fusionnent. Le coût
/// est celui des rangées, jamais celui des cases : une face d'un million de
/// cases se contourne comme un carré.
pub fn contour(rangees: &[(i32, i32, i32)]) -> Vec<Segment> {
    let mut sortie = Vec::new();
    // Les bords le long de v : chaque bout de rangée en porte un, haut d'une
    // case ; ceux qui se suivent à la même abscisse n'en font qu'un.
    let mut montants: Vec<(i64, i64)> = Vec::with_capacity(rangees.len() * 2);
    for &(v, u0, u1) in rangees {
        montants.push((u0 as i64, v as i64));
        montants.push((u1 as i64 + 1, v as i64));
    }
    montants.sort_unstable();
    let mut i = 0;
    while i < montants.len() {
        let (u, v0) = montants[i];
        let mut v1 = v0 + 1;
        i += 1;
        while i < montants.len() && montants[i] == (u, v1) {
            v1 += 1;
            i += 1;
        }
        sortie.push(([u, v0], [u, v1]));
    }
    // Les bords le long de u : à la ligne v, ce qui n'est couvert que d'un
    // côté — par la rangée v − 1 OU par la rangée v, pas les deux.
    let mut dessous: Vec<(i64, i64)> = Vec::new();
    let mut v_dessous: Option<i64> = None;
    let mut i = 0;
    while i < rangees.len() {
        let v = rangees[i].0 as i64;
        let mut ici = Vec::new();
        while i < rangees.len() && rangees[i].0 as i64 == v {
            ici.push((rangees[i].1 as i64, rangees[i].2 as i64 + 1));
            i += 1;
        }
        let contigue = v_dessous == Some(v - 1);
        if let (Some(vd), false) = (v_dessous, contigue) {
            // La rangée d'avant n'a rien au-dessus d'elle : son haut est un
            // bord tout entier.
            sortie.extend(dessous.iter().map(|&(a, b)| ([a, vd + 1], [b, vd + 1])));
        }
        let bas: &[(i64, i64)] = if contigue { &dessous } else { &[] };
        sortie.extend(
            ou_exclusif(bas, &ici)
                .into_iter()
                .map(|(a, b)| ([a, v], [b, v])),
        );
        dessous = ici;
        v_dessous = Some(v);
    }
    if let Some(vd) = v_dessous {
        sortie.extend(dessous.iter().map(|&(a, b)| ([a, vd + 1], [b, vd + 1])));
    }
    sortie
}

/// Ce que couvre UNE seule des deux listes d'intervalles demi-ouverts —
/// chacune triée, sans chevauchement. Deux bornes qui tombent au même point
/// s'annulent : là, la couverture ne change pas de parité.
fn ou_exclusif(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut bornes: Vec<i64> = a.iter().chain(b).flat_map(|&(d, f)| [d, f]).collect();
    bornes.sort_unstable();
    let mut sortie = Vec::new();
    let mut debut = None;
    let mut i = 0;
    while i < bornes.len() {
        let x = bornes[i];
        let mut n = 0;
        while i < bornes.len() && bornes[i] == x {
            n += 1;
            i += 1;
        }
        if n % 2 == 1 {
            match debut.take() {
                Some(d) => sortie.push((d, x)),
                None => debut = Some(x),
            }
        }
    }
    sortie
}

/// **Le pousser-tirer d'une face FERMÉE.**
#[derive(Debug, Clone, PartialEq)]
pub struct Poussee {
    /// Le point du plan d'où le glissement se mesure (`glissement`) : là où
    /// la souris coupe le plan à son PREMIER mouvement après la fermeture.
    /// Le geste part donc de zéro, quel que soit ce qui a fermé la face —
    /// un clic, Entrée, des dimensions tapées.
    pub ancre: Option<[f32; 3]>,
    /// Les couches du volume — tiré au-dessus de zéro, poussé en dessous.
    pub couches: i32,
    /// Le contour de la face, au bloc près (`contour`) : l'aperçu le pose à
    /// la face et à l'arrivée.
    pub contour: std::sync::Arc<Vec<Segment>>,
    /// Ses cases dans UNE couche : la fiche les multiplie par les couches.
    pub cases: u64,
    /// Le premier point d'une FIGURE — son coin ou son centre : rouverte,
    /// la face y revient, ses sommets n'étant pas ce qu'on a cliqué. `None`
    /// pour une face tracée point par point.
    pub premier_point: Option<[i32; 2]>,
}

/// **Le volume en main** : le plan de sa face, fixé au premier point, et son
/// pousser-tirer une fois la face fermée. Les POINTS vivent dans la
/// polyligne de l'état, que le mur, la dalle et le toit partagent : un seul
/// outil trace à la fois, et le rectangle, la longueur tapée et le retrait
/// d'un point servent tels quels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Volume {
    /// Le plan de la face : fixé au premier point, rendu quand le dernier
    /// s'en va.
    pub plan: Option<PlanDeVolume>,
    /// La face fermée, qu'on tire ou qu'on pousse : la seconde phase.
    pub poussee: Option<Poussee>,
    /// Ne poser QUE dans l'air : un volume tiré contre un mur garde le mur.
    pub garder: bool,
    /// La DERNIÈRE distance envoyée, en couches — tirée au-dessus de zéro,
    /// poussée en dessous : une face fermée qui n'a pas bougé la refait d'un
    /// clic ou d'Entrée, le double-clic de SketchUp. Elle se compte le long
    /// de la normale de SA face : une fenêtre creusée de deux dans un mur en
    /// creuse une autre de deux dans le mur d'en face. Elle survit au volume
    /// lâché, comme le réglage.
    pub derniere: Option<i32>,
}

impl Volume {
    /// Rien en main : ni face commencée, ni face fermée.
    pub fn vide(&self) -> bool {
        self.plan.is_none() && self.poussee.is_none()
    }

    /// Lâche la face — commencée ou fermée —, le réglage reste.
    pub fn lacher(&mut self) {
        self.plan = None;
        self.poussee = None;
    }
}
