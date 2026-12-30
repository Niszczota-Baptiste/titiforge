//! **Ce qui tourne autour d'un AXE vertical, d'un angle LIBRE** — le
//! *Modify* d'Axiom : des copies EN RÉSEAU autour d'un point, la RÉVOLUTION
//! d'un profil, la TORSION d'une sélection couche par couche.
//!
//! ## Un angle libre sur une grille
//!
//! Un quart de tour envoie une case sur une case ; 45° l'envoie entre quatre.
//! Pousser chaque bloc vers la case d'arrivée la plus proche laisserait des
//! TROUS — deux blocs sur une case, aucun sur sa voisine. On fait l'inverse :
//! chaque case d'ARRIVÉE demande d'où elle vient (l'image réciproque de son
//! centre) et prend le bloc de la case de départ qui contient ce point.
//! Aucune case d'arrivée n'est oubliée ; un bloc de départ peut servir deux
//! fois ou pas du tout, et c'est le prix de toute rotation libre sur une
//! grille.
//!
//! ## Le même monde sur toutes les machines
//!
//! `f64::sin` n'est pas tenu d'être le même partout : chaque bibliothèque
//! mathématique a le sien, et un dernier bit qui diffère suffit à faire
//! basculer une case — deux utilisateurs, deux mondes. Le sinus d'ici est une
//! série de Taylor sur [0, 45°] : des additions, multiplications et divisions
//! IEEE, chacune exactement arrondie, donc le même résultat au bit près
//! partout. L'angle se réduit AVANT tout flottant, exactement, en degrés
//! RATIONNELS ([`Angle`]) ; cosinus et sinus deviennent ensuite des entiers en
//! virgule fixe ([`UN`] = 2³⁰), et toute la suite est entière. Un quart de
//! tour y est donc exact — croisé à `Transfo::position`, le chemin des
//! rotations d'un quart.
//!
//! ## Les états
//!
//! Un escalier ne regarde que dans quatre directions : il tourne du quart de
//! tour le PLUS PROCHE de l'angle, par la règle dérivée du pack — 44° le
//! laisse, 46° le tourne. Ce que la règle ne sait pas tourner est NOMMÉ.
//!
//! ## Ce qui suit, et ce qui ne suit pas
//!
//! **Un coffre ne sert ni deux fois ni jamais.** Un bloc relu deux fois fait
//! un mur un peu plus épais ; un coffre relu deux fois DÉDOUBLE son contenu,
//! et un coffre que la rotation ne relit pas le PERD — dans une torsion, qui
//! efface avant de reposer, c'est le contenu d'un coffre parti sans un mot.
//! Les coffres ne passent donc pas par la réciproque : chacun va là où arrive
//! le CENTRE de sa case (l'image directe), avec son bloc, une fois. Deux
//! centres à un bloc l'un de l'autre peuvent tomber dans la même case ; le
//! second prend la plus proche qui est libre. Dans le réseau, chaque
//! exemplaire a donc exactement les coffres de l'original ; une case qui
//! relirait le bloc d'un coffre une seconde fois prend son bloc sans son
//! contenu — un coffre vide, ce que le jeu ferait d'un coffre posé à la main.
//!
//! La révolution est une copie d'une autre nature : chaque case du cercle
//! prend le bloc du profil, et son coffre avec. Les ENTITÉS (cadres,
//! porte-armures, bêtes) ne suivent pas une rotation libre : un cadre ne sait
//! regarder que dans quatre directions, et l'y forcer serait deviner.

use std::collections::{BTreeSet, HashMap, HashSet};

use tf_anvil::entites::Entite;
use tf_anvil::{Interner, StateId};
use tf_blocks::Transfo;
use tf_world::coords::{BBox, BlockPos};
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

use crate::edition::{
    appliquer, coller, echouer, extrait_de_forme, garder_l_arrivee, verifier_materialisable,
    Erreur, Pas, RapportRegion, HORS_FORME, OCTETS_COPIE,
};
use crate::forme::Forme;
use crate::masque::Masque;
use crate::motif::Motif;
use crate::plan::Plan;
use crate::presse::{Collage, Presse};

/// `p >> DECALAGE` vaut `floor(p / 2·UN)` : la case qui CONTIENT un point
/// donné en demi-blocs ×[`UN`]. Un décalage arithmétique arrondit vers le
/// bas, négatifs compris — la division plancher du dépôt, sans division.
const DECALAGE: u32 = 31;

/// L'unité de la virgule fixe : un cosinus de `UN` vaut 1.
pub const UN: i64 = 1 << (DECALAGE - 1);

/// Le plus grand angle qu'une torsion accepte, en degrés : deux tours.
pub const TORSION_MAX: i64 = 720;

// ── l'angle, et ce qu'il fait à un vecteur ─────────────────────────────────

/// Un angle en degrés, RATIONNEL : `num / den`, `den > 0`.
///
/// Rationnel parce que les angles de ces opérations le sont : la k-ième de N
/// copies sur un tour est à `360·k/N` degrés, la couche j d'une torsion à
/// `angle·j/(h − 1)`. Les passer en flottant d'abord, ce serait arrondir
/// AVANT de savoir dans quel quart on est ; en entiers, la réduction est
/// exacte et 90° vaut exactement 90°.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Angle {
    num: i64,
    den: i64,
}

impl Angle {
    pub const fn degres(d: i64) -> Angle {
        Angle { num: d, den: 1 }
    }

    /// `num / den` degrés. `None` pour un dénominateur nul, ou un signe qui
    /// ne se retourne pas (`i64::MIN`).
    pub fn fraction(num: i64, den: i64) -> Option<Angle> {
        match den {
            0 => None,
            d if d < 0 => Some(Angle {
                num: num.checked_neg()?,
                den: d.checked_neg()?,
            }),
            d => Some(Angle { num, den: d }),
        }
    }

    /// L'angle ramené dans [0°, 360°), en `reste / den` degrés : la seule
    /// forme sous laquelle deux angles qui font la même rotation se
    /// comparent.
    fn reduit(self) -> i128 {
        i128::from(self.num).rem_euclid(360 * i128::from(self.den))
    }

    /// **Le quart de tour le plus proche**, de 0 à 3. 44° en fait 0, 46° 1 ;
    /// 45° pile tombe sur le quart SUIVANT — un seul arrondi, vers le haut,
    /// partout ([`quart_entre`] suit la même règle).
    pub fn quart(self) -> u8 {
        let den = i128::from(self.den);
        ((self.reduit() + 45 * den).div_euclid(90 * den) % 4) as u8
    }

    /// Cosinus et sinus en virgule fixe, et le quart le plus proche.
    pub fn rotation(self) -> Rotation {
        let den = i128::from(self.den);
        let quart = 90 * den;
        let r = self.reduit();
        let q = r / quart;
        let reste = r - q * quart;
        // Au-delà de 45°, le complément : la série reste sur [0, 45°], là où
        // elle converge le mieux.
        let (c, s) = if 2 * reste <= quart {
            let (sn, cs) = sin_cos_petit(reste, den);
            (fixe(cs), fixe(sn))
        } else {
            let (sn, cs) = sin_cos_petit(quart - reste, den);
            (fixe(sn), fixe(cs))
        };
        let (cos, sin) = match q {
            0 => (c, s),
            1 => (-s, c),
            2 => (-c, -s),
            _ => (s, -c),
        };
        Rotation {
            cos,
            sin,
            quart: self.quart(),
        }
    }
}

/// Sinus et cosinus de `reste / den` degrés, pour un angle de [0°, 45°].
///
/// La série de Taylor jusqu'au terme en x¹³ (x¹² pour le cosinus) : à π/4,
/// le premier terme omis vaut 2·10⁻¹⁴ (4·10⁻¹³), moins d'un millième d'unité
/// de la virgule fixe — 45° y rend un cosinus et un sinus égaux. **Pas un
/// terme de plus** : en x¹⁵, une erreur de coefficient ne déplacerait aucun
/// arrondi, et un terme qu'aucun test ne sent est un terme qu'on peut écrire
/// faux. **Rien que des opérations IEEE de base, dans un ordre ÉCRIT** — Rust
/// ne fusionne pas `a * b + c` en un seul arrondi —, donc le même résultat au
/// bit près sur toute machine.
fn sin_cos_petit(reste: i128, den: i128) -> (f64, f64) {
    let x = (reste as f64) * (std::f64::consts::PI / 180.0) / (den as f64);
    let x2 = x * x;
    let mut s = 1.0;
    for d in [156.0, 110.0, 72.0, 42.0, 20.0, 6.0] {
        s = 1.0 - x2 / d * s;
    }
    let mut c = 1.0;
    for d in [132.0, 90.0, 56.0, 30.0, 12.0, 2.0] {
        c = 1.0 - x2 / d * c;
    }
    (x * s, c)
}

fn fixe(v: f64) -> i64 {
    (v * UN as f64).round() as i64
}

/// Une rotation autour d'un axe vertical : son cosinus et son sinus en
/// virgule fixe, et le quart de tour le plus proche, celui des ÉTATS.
///
/// Le sens est celui de `Transfo::Rot90` : l'est va vers le sud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rotation {
    pub cos: i64,
    pub sin: i64,
    pub quart: u8,
}

impl Rotation {
    /// L'image d'un vecteur, multipliée par [`UN`].
    pub fn image(self, x: i64, z: i64) -> (i128, i128) {
        let (x, z) = (i128::from(x), i128::from(z));
        let (c, s) = (i128::from(self.cos), i128::from(self.sin));
        (x * c - z * s, x * s + z * c)
    }

    /// L'image RÉCIPROQUE d'un vecteur, multipliée par [`UN`].
    pub fn antecedent(self, x: i64, z: i64) -> (i128, i128) {
        let (x, z) = (i128::from(x), i128::from(z));
        let (c, s) = (i128::from(self.cos), i128::from(self.sin));
        (x * c + z * s, z * c - x * s)
    }
}

/// **Le quart de tour le plus proche de l'angle qui mène de `p` à `v`**,
/// calculé sans un flottant : le signe et la taille relative du produit
/// scalaire et du produit vectoriel suffisent. Même arrondi qu'[`Angle::quart`]
/// — 45° pile tombe sur le quart suivant. Un vecteur nul ne tourne rien.
pub fn quart_entre(p: (i64, i64), v: (i64, i64)) -> u8 {
    if p == (0, 0) || v == (0, 0) {
        return 0;
    }
    let (px, pz) = (i128::from(p.0), i128::from(p.1));
    let (vx, vz) = (i128::from(v.0), i128::from(v.1));
    let d = px * vx + pz * vz; // |p|·|v|·cos
    let c = px * vz - pz * vx; // |p|·|v|·sin, positif dans le sens de Rot90
    if d > 0 && -d <= c && c < d {
        0 // [315°, 45°)
    } else if c > 0 && -c < d && d <= c {
        1 // [45°, 135°)
    } else if d < 0 && d < c && c <= -d {
        2 // [135°, 225°)
    } else {
        3 // [225°, 315°)
    }
}

/// La distance d'une colonne à l'axe, ARRONDIE au bloc, sans un flottant :
/// `d` arrondi vaut `k` ou `k + 1` selon que `d² > k² + k` — le milieu
/// `(k + ½)²` vaut `k² + k + ¼`, qu'aucun carré entier n'atteint, donc il n'y
/// a jamais d'égalité à départager.
pub fn rayon_arrondi(dx: i64, dz: i64) -> u64 {
    let d2 = u128::from(dx.unsigned_abs()).pow(2) + u128::from(dz.unsigned_abs()).pow(2);
    let k = d2.isqrt();
    (if d2 > k * k + k { k + 1 } else { k }) as u64
}

/// Le sens d'une rotation, VU DU DESSUS, le nord en haut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensDeRotation {
    /// Celui des aiguilles d'une montre : l'est vers le sud, comme `Rot90`.
    Horaire,
    Antihoraire,
}

impl SensDeRotation {
    pub const TOUS: [SensDeRotation; 2] = [SensDeRotation::Horaire, SensDeRotation::Antihoraire];

    /// Le mot du catalogue (`SENS_DE_ROTATION` en DÉRIVE).
    pub const fn nom(self) -> &'static str {
        match self {
            SensDeRotation::Horaire => "horaire",
            SensDeRotation::Antihoraire => "antihoraire",
        }
    }

    pub fn depuis_nom(s: &str) -> Option<SensDeRotation> {
        SensDeRotation::TOUS.into_iter().find(|v| v.nom() == s)
    }

    /// Le signe de l'angle : positif dans le sens de `Rot90`.
    pub const fn signe(self) -> i32 {
        match self {
            SensDeRotation::Horaire => 1,
            SensDeRotation::Antihoraire => -1,
        }
    }
}

// ── l'axe, en demi-blocs ────────────────────────────────────────────────────

/// Un axe vertical, en DEMI-blocs : `2x + 1` au milieu de la colonne `x`,
/// `2x` sur l'arête entre `x − 1` et `x`. Le centre d'une sélection de
/// largeur paire tombe entre deux colonnes ; en demi-blocs, il reste un
/// entier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axe {
    pub x2: i64,
    pub z2: i64,
}

impl Axe {
    /// L'axe qui passe par le MILIEU de la colonne `(x, z)`.
    pub fn colonne(x: i32, z: i32) -> Axe {
        Axe {
            x2: 2 * i64::from(x) + 1,
            z2: 2 * i64::from(z) + 1,
        }
    }

    /// L'axe qui passe par le centre d'une boîte, au demi-bloc près.
    pub fn centre(b: &BBox) -> Axe {
        Axe {
            x2: i64::from(b.min.x) + i64::from(b.max.x) + 1,
            z2: i64::from(b.min.z) + i64::from(b.max.z) + 1,
        }
    }

    /// **D'où viennent les colonnes d'arrivée `(x0, z), (x0 + 1, z), …`** :
    /// pour chacune, la colonne de départ qui contient l'image réciproque de
    /// son centre.
    ///
    /// La réciproque est LINÉAIRE à coefficients entiers : un pas d'une
    /// colonne vers l'est lui ajoute exactement `(2c, −2s)`, sans un arrondi
    /// de plus qu'en la recalculant — une rangée coûte deux additions par
    /// colonne au lieu de quatre multiplications et deux divisions.
    pub fn rangee(self, r: Rotation, x0: i64, z: i64) -> Rangee {
        let (vx, vz) = r.antecedent(2 * x0 + 1 - self.x2, 2 * z + 1 - self.z2);
        let un = i128::from(UN);
        Rangee {
            px: i128::from(self.x2) * un + vx,
            pz: i128::from(self.z2) * un + vz,
            dx: 2 * i128::from(r.cos),
            dz: -2 * i128::from(r.sin),
        }
    }

    /// Où va un point donné en demi-blocs ; rendu en demi-blocs ×[`UN`].
    pub fn image2(self, r: Rotation, x2: i64, z2: i64) -> (i128, i128) {
        let (vx, vz) = r.image(x2 - self.x2, z2 - self.z2);
        let un = i128::from(UN);
        (i128::from(self.x2) * un + vx, i128::from(self.z2) * un + vz)
    }

    /// Les quatre coins de la boîte `(x0..=x1, z0..=z1)` tournés, en
    /// demi-blocs ×[`UN`] — dans l'ordre du contour.
    pub fn coins(self, r: Rotation, x0: i32, x1: i32, z0: i32, z1: i32) -> [(i128, i128); 4] {
        let (a, b) = (2 * i64::from(x0), 2 * i64::from(x1) + 2);
        let (c, d) = (2 * i64::from(z0), 2 * i64::from(z1) + 2);
        [
            self.image2(r, a, c),
            self.image2(r, b, c),
            self.image2(r, b, d),
            self.image2(r, a, d),
        ]
    }

    /// **Les colonnes d'arrivée qu'une rotation de la boîte peut recevoir** :
    /// celles dont le centre tombe dans l'image EXACTE de la boîte par
    /// l'inverse de la rangée — pas par [`Rotation::image`], qui en diffère.
    /// Cosinus et sinus sont arrondis, `c² + s²` n'est pas `UN²`, et
    /// l'aller-retour s'écarte de l'axe d'un milliardième de la distance : un
    /// dixième de bloc à la bordure du monde, quatre colonnes au bout des
    /// entiers. La réciproque de la rangée est `(c, s ; −s, c) / UN` ; son
    /// inverse envoie le coin `v` (depuis l'axe) en `image(v) · UN / (c² + s²)`,
    /// en rationnels exacts. La rangée dit ensuite lesquelles reçoivent
    /// VRAIMENT.
    fn enveloppe(self, r: Rotation, sel: &BBox) -> Bornes {
        let n = i128::from(r.cos).pow(2) + i128::from(r.sin).pow(2);
        let un = i128::from(UN);
        let (x0, x1) = (2 * i64::from(sel.min.x), 2 * i64::from(sel.max.x) + 2);
        let (z0, z1) = (2 * i64::from(sel.min.z), 2 * i64::from(sel.max.z) + 2);
        // Les coins, en demi-blocs × n.
        let (mut bas, mut haut) = ([i128::MAX; 2], [i128::MIN; 2]);
        for (x, z) in [(x0, z0), (x1, z0), (x1, z1), (x0, z1)] {
            let (vx, vz) = r.image(x - self.x2, z - self.z2);
            let p = [
                i128::from(self.x2) * n + vx * un,
                i128::from(self.z2) * n + vz * un,
            ];
            for i in 0..2 {
                bas[i] = bas[i].min(p[i]);
                haut[i] = haut[i].max(p[i]);
            }
        }
        // La colonne `k` a son centre en `2k + 1` : de ⌈(bas/n − 1)/2⌉ à
        // ⌊(haut/n − 1)/2⌋.
        let premiere = |v: i128| -(n - v).div_euclid(2 * n) as i64;
        let derniere = |v: i128| (v - n).div_euclid(2 * n) as i64;
        Bornes([
            premiere(bas[0]),
            derniere(haut[0]),
            premiere(bas[1]),
            derniere(haut[1]),
        ])
    }
}

/// Les colonnes de départ d'une rangée de colonnes d'arrivée, d'ouest en est
/// ([`Axe::rangee`]). Sans fin : on en prend ce que la rangée a de colonnes.
#[derive(Debug, Clone)]
pub struct Rangee {
    px: i128,
    pz: i128,
    dx: i128,
    dz: i128,
}

impl Iterator for Rangee {
    type Item = (i64, i64);

    fn next(&mut self) -> Option<(i64, i64)> {
        let case = ((self.px >> DECALAGE) as i64, (self.pz >> DECALAGE) as i64);
        self.px += self.dx;
        self.pz += self.dz;
        Some(case)
    }
}

// ── l'extrait et ses états tournés ──────────────────────────────────────────

/// L'extrait lu, et ce qu'on lui demande à chaque case. Une colonne LOCALE
/// se désigne par `z·sx + x` : la case `(x, y, z)` est alors à
/// `y·sx·sz + colonne` dans la presse, rangée en YZX.
pub(crate) struct Extrait<'a> {
    presse: &'a Presse,
    coin: BlockPos,
    /// Ce qui ne s'écrit pas : l'air sauté, ou le dehors de la forme.
    vide: StateId,
    /// Les block entities, par case LOCALE.
    entites: HashMap<[i32; 3], usize>,
    /// Par colonne : porte-t-elle autre chose que du vide ? un coffre ?
    /// Calculé une fois — la seconde question, posée à chaque case,
    /// coûterait une table de hachage par bloc.
    pub(crate) pleine: Vec<bool>,
    habitee: Vec<bool>,
}

impl<'a> Extrait<'a> {
    pub(crate) fn nouveau(presse: &'a Presse, coin: BlockPos, vide: StateId) -> Extrait<'a> {
        let entites: HashMap<[i32; 3], usize> = presse
            .entites
            .iter()
            .enumerate()
            .map(|(i, e)| (e.case, i))
            .collect();
        let [sx, _, sz] = presse.taille;
        let aire = sx as usize * sz as usize;
        let mut pleine = vec![false; aire];
        for (i, &s) in presse.blocs.iter().enumerate() {
            if s != vide {
                pleine[i % aire] = true;
            }
        }
        let mut habitee = vec![false; aire];
        for c in entites.keys() {
            habitee[c[2] as usize * sx as usize + c[0] as usize] = true;
        }
        Extrait {
            presse,
            coin,
            vide,
            entites,
            pleine,
            habitee,
        }
    }

    pub(crate) fn aire(&self) -> usize {
        self.presse.taille[0] as usize * self.presse.taille[2] as usize
    }

    /// La colonne LOCALE de la colonne monde `(x, z)`, si l'extrait la porte.
    fn colonne(&self, x: i64, z: i64) -> Option<usize> {
        let [sx, _, sz] = self.presse.taille;
        let (lx, lz) = (x - i64::from(self.coin.x), z - i64::from(self.coin.z));
        (lx >= 0 && lz >= 0 && lx < i64::from(sx) && lz < i64::from(sz))
            .then(|| lz as usize * sx as usize + lx as usize)
    }

    pub(crate) fn etat(&self, colonne: usize, y: u32) -> StateId {
        self.presse.blocs[y as usize * self.aire() + colonne]
    }

    /// Le coffre de la case, s'il y en a un.
    pub(crate) fn entite(&self, colonne: usize, y: u32) -> Option<&Entite> {
        if !self.habitee[colonne] {
            return None;
        }
        let sx = self.presse.taille[0] as usize;
        let case = [(colonne % sx) as i32, y as i32, (colonne / sx) as i32];
        self.entites.get(&case).map(|&i| &self.presse.entites[i])
    }
}

/// Les états de l'extrait tournés d'un, deux, trois quarts — chaque table
/// calculée la première fois qu'on la demande, sur la PALETTE de l'extrait et
/// elle seule (`Presse::transformer` fait de même) : deux cents états à
/// tourner, pas un million de cases.
pub(crate) struct Tournes {
    palette: Vec<StateId>,
    tables: [Option<Vec<StateId>>; 4],
    pub(crate) intacts: BTreeSet<StateId>,
}

impl Tournes {
    pub(crate) fn nouveau(p: &Presse, vide: StateId) -> Tournes {
        let mut palette = p.palette();
        // Le vide ne s'écrit jamais, donc ne se tourne jamais — et quand c'est
        // le marqueur du dehors, `StateId::MAX`, sa table ferait seize
        // gigaoctets.
        palette.retain(|&s| s != vide);
        Tournes {
            palette,
            tables: [None, None, None, None],
            intacts: BTreeSet::new(),
        }
    }

    pub(crate) fn etat(
        &mut self,
        q: u8,
        s: StateId,
        interner: &mut Interner,
        regle: &dyn Fn(&str, Transfo) -> Option<String>,
    ) -> StateId {
        let t = match q {
            1 => Transfo::Rot90,
            2 => Transfo::Rot180,
            3 => Transfo::Rot270,
            _ => return s,
        };
        let i = usize::from(q);
        if self.tables[i].is_none() {
            let haut = self.palette.last().map_or(0, |&m| m as usize + 1);
            let mut table: Vec<StateId> = (0..haut as StateId).collect();
            for &id in &self.palette {
                let neuf = interner
                    .resolve(id)
                    .map(str::to_string)
                    .and_then(|cle| regle(&cle, t));
                match neuf {
                    Some(n) => table[id as usize] = interner.intern(&n),
                    None => {
                        self.intacts.insert(id);
                    }
                }
            }
            self.tables[i] = Some(table);
        }
        self.tables[i]
            .as_ref()
            .and_then(|t| t.get(s as usize).copied())
            .unwrap_or(s)
    }
}

/// Le vide de ce qu'on POSE : jamais le dehors d'une rotation, qu'aucune case
/// n'a demandé. Avec l'air, l'air de l'extrait s'écrit ; le marqueur du dehors
/// (`HORS_FORME`), jamais — c'est ce que la pose saute.
pub(crate) fn sauter(pas: Pas) -> (StateId, Pas) {
    if pas.avec_air {
        (
            HORS_FORME,
            Pas {
                avec_air: false,
                air: HORS_FORME,
                ..pas
            },
        )
    } else {
        (pas.air, pas)
    }
}

/// Des colonnes (x0, x1, z0, z1) en cours d'élargissement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bornes(pub(crate) [i64; 4]);

impl Bornes {
    pub(crate) const VIDES: Bornes = Bornes([i64::MAX, i64::MIN, i64::MAX, i64::MIN]);

    pub(crate) fn prendre(&mut self, x: i64, z: i64) {
        let b = &mut self.0;
        b[0] = b[0].min(x);
        b[1] = b[1].max(x);
        b[2] = b[2].min(z);
        b[3] = b[3].max(z);
    }

    fn union(self, o: Bornes) -> Bornes {
        let (a, b) = (self.0, o.0);
        Bornes([
            a[0].min(b[0]),
            a[1].max(b[1]),
            a[2].min(b[2]),
            a[3].max(b[3]),
        ])
    }

    fn vides(self) -> bool {
        self.0[0] > self.0[1]
    }

    /// La boîte monde de ces colonnes, sur la hauteur de `sel` — refusée si
    /// elle sort des coordonnées, ou ne se matérialiserait pas.
    pub(crate) fn boite(self, sel: &BBox) -> Result<BBox, Erreur> {
        self.boite_entre(i64::from(sel.min.y), i64::from(sel.max.y))
    }

    /// La boîte monde de ces colonnes, de la couche `bas` à la couche
    /// `haut` — refusée de même.
    pub(crate) fn boite_entre(self, bas: i64, haut: i64) -> Result<BBox, Erreur> {
        let c = |v: i64| i32::try_from(v).map_err(|_| Erreur::HorsDesCoordonnees);
        let b = BBox::new(
            BlockPos::new(c(self.0[0])?, c(bas)?, c(self.0[2])?),
            BlockPos::new(c(self.0[1])?, c(haut)?, c(self.0[3])?),
        );
        verifier_materialisable(&b, OCTETS_COPIE)?;
        Ok(b)
    }
}

/// Une arrivée : sa boîte monde, et l'extrait qu'on y posera.
pub(crate) struct Arrivee {
    pub(crate) coin: BlockPos,
    pub(crate) presse: Presse,
}

impl Arrivee {
    /// Une arrivée vide (tout au vide) sur cette boîte.
    pub(crate) fn vide(b: &BBox, vide: StateId) -> Arrivee {
        let (sx, sy, sz) = b.size();
        Arrivee {
            coin: b.min,
            presse: Presse::uniforme([sx, sy, sz], vide),
        }
    }

    /// La colonne d'arrivée de la colonne monde `(x, z)`, qui y est.
    pub(crate) fn colonne(&self, x: i64, z: i64) -> usize {
        let sx = self.presse.taille[0] as usize;
        (z - i64::from(self.coin.z)) as usize * sx + (x - i64::from(self.coin.x)) as usize
    }

    fn aire(&self) -> usize {
        self.presse.taille[0] as usize * self.presse.taille[2] as usize
    }

    pub(crate) fn poser(&mut self, colonne: usize, y: u32, s: StateId) {
        let i = y as usize * self.aire() + colonne;
        self.presse.blocs[i] = s;
    }

    /// Ce qui est déjà posé en `colonne`, `y`.
    pub(crate) fn lire(&self, colonne: usize, y: u32) -> StateId {
        self.presse.blocs[y as usize * self.aire() + colonne]
    }

    /// Un coffre posé en `colonne`, `y` : le même, à sa nouvelle case — à
    /// la place de celui qu'un bloc posé avant y avait mis : une case n'a
    /// qu'un coffre.
    pub(crate) fn suivre(&mut self, colonne: usize, y: u32, e: &Entite) {
        let sx = self.presse.taille[0] as usize;
        let case = [(colonne % sx) as i32, y as i32, (colonne / sx) as i32];
        self.presse.entites.retain(|f| f.case != case);
        self.presse.entites.push(Entite {
            case,
            nbt: e.nbt.clone(),
            champs: e.champs,
        });
    }
}

/// Un coffre de l'extrait, et la case d'arrivée qu'on lui donne.
struct Coffre {
    x: i64,
    z: i64,
    y: u32,
    /// Sa colonne dans l'extrait.
    colonne: usize,
    /// Son rang dans les entités de l'extrait.
    rang: usize,
}

/// **Où va chaque coffre** : la case qui contient l'image du centre de la
/// sienne, tournée par la rotation de SA couche — ou, prise par un coffre
/// placé avant lui, la plus proche qui est libre. Dans l'ordre de l'extrait,
/// donc le même partout.
fn placer_coffres(ext: &Extrait<'_>, axe: Axe, rotation: impl Fn(u32) -> Rotation) -> Vec<Coffre> {
    // Les entités d'une presse sont dans sa boîte (`copier`) et dans sa forme
    // (`Presse::restreindre`) : leur case se lit telle quelle, comme dans
    // `Extrait::nouveau`.
    let sx = ext.presse.taille[0] as usize;
    let mut pris: HashSet<(i64, u32, i64)> = HashSet::new();
    let mut coffres = Vec::new();
    for (rang, e) in ext.presse.entites.iter().enumerate() {
        let [lx, y, lz] = e.case.map(|v| v as u32);
        let colonne = lz as usize * sx + lx as usize;
        // Un coffre posé sur ce qui ne s'écrit pas — sur de l'air, ce qu'une
        // vieille save ou un outil fautif laisse derrière lui — n'a pas de
        // bloc pour le porter : le collage ne le poserait pas
        // (`Collage::entites_posees`), donc il ne prend pas de case, et ne
        // se compte pas.
        if ext.etat(colonne, y) == ext.vide {
            continue;
        }
        let centre = (
            2 * (i64::from(ext.coin.x) + i64::from(lx)) + 1,
            2 * (i64::from(ext.coin.z) + i64::from(lz)) + 1,
        );
        let (x, z) = case_libre(axe.image2(rotation(y), centre.0, centre.1), y, &pris);
        pris.insert((x, y, z));
        coffres.push(Coffre {
            x,
            z,
            y,
            colonne,
            rang,
        });
    }
    coffres
}

/// La case qui contient le point `p` (en demi-blocs ×[`UN`]) si elle est
/// libre ; sinon, anneau par anneau, la libre dont le centre est le plus
/// près de `p`. Une égalité se départage par `(dz, dx)` : jamais par l'ordre
/// d'une table de hachage.
fn case_libre(p: (i128, i128), y: u32, pris: &HashSet<(i64, u32, i64)>) -> (i64, i64) {
    let (cx, cz) = ((p.0 >> DECALAGE) as i64, (p.1 >> DECALAGE) as i64);
    let un = i128::from(UN);
    let ecart = |dx: i64, dz: i64| {
        let mx = (2 * i128::from(cx + dx) + 1) * un;
        let mz = (2 * i128::from(cz + dz) + 1) * un;
        (p.0 - mx).pow(2) + (p.1 - mz).pow(2)
    };
    // Le carré de côté `2·rayon + 1` : ses anneaux intérieurs sont tous pris
    // — sans quoi on serait déjà reparti —, donc ce qui reste libre est sur
    // le dernier.
    let mut rayon = 0i64;
    loop {
        let libre = (-rayon..=rayon)
            .flat_map(|dz| (-rayon..=rayon).map(move |dx| (dx, dz)))
            .filter(|&(dx, dz)| !pris.contains(&(cx + dx, y, cz + dz)))
            .min_by_key(|&(dx, dz)| (ecart(dx, dz), dz, dx));
        if let Some((dx, dz)) = libre {
            return (cx + dx, cz + dz);
        }
        rayon += 1;
    }
}

/// Les coffres, PAR-DESSUS ce que la rotation a posé : chacun sur sa case,
/// avec son bloc tourné.
fn poser_coffres(
    arr: &mut Arrivee,
    ext: &Extrait<'_>,
    coffres: &[Coffre],
    quart: impl Fn(u32) -> u8,
    tournes: &mut Tournes,
    interner: &mut Interner,
    regle: &dyn Fn(&str, Transfo) -> Option<String>,
) {
    for c in coffres {
        let d = arr.colonne(c.x, c.z);
        let s = ext.etat(c.colonne, c.y);
        arr.poser(d, c.y, tournes.etat(quart(c.y), s, interner, regle));
        arr.suivre(d, c.y, &ext.presse.entites[c.rang]);
    }
}

/// Appelle `f(x, z, colonne)` pour chaque colonne d'arrivée de `env` que la
/// rotation fait venir de l'extrait.
fn balayer(
    ext: &Extrait<'_>,
    axe: Axe,
    r: Rotation,
    env: Bornes,
    mut f: impl FnMut(i64, i64, usize),
) {
    let [x0, x1, z0, z1] = env.0;
    for z in z0..=z1 {
        for (x, (a, b)) in (x0..=x1).zip(axe.rangee(r, x0, z)) {
            if let Some(c) = ext.colonne(a, b) {
                f(x, z, c);
            }
        }
    }
}

// ── le réseau ───────────────────────────────────────────────────────────────

/// Ce qu'une opération autour d'un axe a fait.
#[derive(Debug, Default)]
pub struct Tour {
    pub rapport: RapportRegion,
    /// La taille de l'extrait lu : la sélection.
    pub taille: [u32; 3],
    /// Les block entities posées.
    pub entites: usize,
    /// Les états que la règle ne sait pas tourner, laissés tels quels.
    pub intacts: Vec<StateId>,
}

/// Les angles des copies d'un réseau de `nombre` exemplaires — l'original
/// compris, qui n'en a pas — sur `angle` degrés. **Un tour complet les
/// espace de 360/N** : le dernier ne retombe pas sur l'original. Moins d'un
/// tour pose le dernier AU BOUT de l'angle, donc les espace de
/// `angle/(N − 1)`. C'est la règle des réseaux polaires de la CAO.
pub fn angles_du_reseau(nombre: u32, angle: i32) -> Vec<Angle> {
    // Sous deux exemplaires, `1..nombre` est vide : aucune part n'est lue.
    let parts = if angle.unsigned_abs() >= 360 {
        nombre
    } else {
        nombre.saturating_sub(1)
    };
    (1..nombre)
        .map(|k| Angle {
            num: i64::from(angle) * i64::from(k),
            den: i64::from(parts),
        })
        .collect()
}

/// **Le contenu de la sélection, tourné, en `nombre` exemplaires** —
/// l'original compris — autour de la colonne `axe`.
///
/// Toutes les boîtes d'arrivée sont vérifiées AVANT de lire quoi que ce
/// soit ; puis une copie par passe, chacune posée comme un collage, et **une
/// entrée de journal** : qu'une passe échoue, celles d'avant sont défaites.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reseau<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    forme: &Forme,
    axe: [i32; 3],
    nombre: u32,
    angle: i32,
    pas: Pas,
    interner: &mut Interner,
    regle: &dyn Fn(&str, Transfo) -> Option<String>,
) -> Result<Tour, Erreur> {
    let axe = Axe::colonne(axe[0], axe[2]);
    let rotations: Vec<Rotation> = angles_du_reseau(nombre, angle)
        .into_iter()
        .map(Angle::rotation)
        .collect();
    for &r in &rotations {
        axe.enveloppe(r, sel).boite(sel)?;
    }
    let pas = Pas { d: [0; 3], ..pas };
    let (presse, pas) = extrait_de_forme(staging, dim, folder, sel, forme, pas, interner)?;
    let (vide, pas) = sauter(pas);
    let ext = Extrait::nouveau(&presse, sel.min, vide);
    let mut tournes = Tournes::nouveau(&presse, vide);
    let mut tour = Tour {
        taille: presse.taille,
        ..Tour::default()
    };
    for r in rotations {
        let copie = match copie_tournee(&ext, sel, axe, r, &mut tournes, interner, regle) {
            Ok(Some(c)) => c,
            Ok(None) => continue,
            Err(e) => return Err(echouer(staging, &tour.rapport, e)),
        };
        tour.entites += copie.presse.entites.len();
        match coller(
            staging,
            dim,
            folder,
            &copie.presse,
            copie.coin,
            pas,
            interner,
        ) {
            Ok(r) => tour.rapport.absorber(r),
            Err(e) => return Err(echouer(staging, &tour.rapport, e)),
        }
    }
    tour.intacts = tournes.intacts.into_iter().collect();
    Ok(tour)
}

/// Une copie de l'extrait tournée par `r` : chaque colonne d'arrivée prend
/// la colonne de départ que [`Axe::rangee`] lui désigne, ses états tournés du
/// quart le plus proche ; chaque coffre va où arrive le centre de sa case
/// ([`placer_coffres`]). `None` si rien n'arrive.
fn copie_tournee(
    ext: &Extrait<'_>,
    sel: &BBox,
    axe: Axe,
    r: Rotation,
    tournes: &mut Tournes,
    interner: &mut Interner,
    regle: &dyn Fn(&str, Transfo) -> Option<String>,
) -> Result<Option<Arrivee>, Erreur> {
    // ── 1. les colonnes qui reçoivent : une colonne de départ ne compte que
    // si elle porte quelque chose
    let mut bornes = Bornes::VIDES;
    balayer(ext, axe, r, axe.enveloppe(r, sel), |x, z, c| {
        if ext.pleine[c] {
            bornes.prendre(x, z);
        }
    });
    let coffres = placer_coffres(ext, axe, |_| r);
    for c in &coffres {
        bornes.prendre(c.x, c.z);
    }
    if bornes.vides() {
        return Ok(None);
    }
    // ── 2. d'où chacune prend ses blocs, sur la boîte resserrée
    let mut arr = Arrivee::vide(&bornes.boite(sel)?, ext.vide);
    let mut carte: Vec<(usize, usize)> = Vec::new();
    balayer(ext, axe, r, bornes, |x, z, c| {
        carte.push((arr.colonne(x, z), c))
    });
    // ── 3. la pose, couche par couche, puis les coffres. Une case d'arrivée
    // ne vient que d'une case de départ : y poser le vide n'y change rien.
    for y in 0..ext.presse.taille[1] {
        for &(d, c) in &carte {
            let s = ext.etat(c, y);
            arr.poser(d, y, tournes.etat(r.quart, s, interner, regle));
        }
    }
    poser_coffres(
        &mut arr,
        ext,
        &coffres,
        |_| r.quart,
        tournes,
        interner,
        regle,
    );
    Ok(Some(arr))
}

// ── la révolution ───────────────────────────────────────────────────────────

/// Une case du profil : son état, la direction d'où elle regarde l'axe — ce
/// dont son état tournera —, et sa colonne dans l'extrait (son coffre).
#[derive(Clone, Copy)]
pub(crate) struct CaseDuProfil {
    pub(crate) etat: StateId,
    pub(crate) bati: bool,
    pub(crate) depuis: (i64, i64),
    pub(crate) colonne: usize,
}

/// Le balayage d'une révolution : de `debut` à `fin` dans le sens de `Rot90`,
/// en virgule fixe.
struct Balayage {
    /// Plus d'un demi-tour. Un tour entier en est un cas : ses deux bouts se
    /// confondent, et « tout sauf l'intérieur strict de rien » est tout. À un
    /// demi-tour PILE, les deux lectures de [`Balayage::contient`] sont le
    /// même demi-plan — un demi-tour est exact, `fin` y vaut `−debut` — :
    /// la frontière est libre, et `> 180` plutôt que `>= 180` n'est qu'un
    /// choix, qu'aucun test ne peut départager.
    large: bool,
    debut: (i128, i128),
    fin: (i128, i128),
}

fn vectoriel(a: (i128, i128), b: (i128, i128)) -> i128 {
    a.0 * b.1 - a.1 * b.0
}

impl Balayage {
    /// `angle` degrés depuis la direction `u` (vers le profil), dans le sens
    /// de `Rot90` — l'autre pour un angle négatif.
    fn nouveau(u: (i64, i64), angle: i32) -> Balayage {
        let un = i128::from(UN);
        let depart = (i128::from(u.0) * un, i128::from(u.1) * un);
        let bout = Angle::degres(i64::from(angle)).rotation().image(u.0, u.1);
        let (debut, fin) = if angle >= 0 {
            (depart, bout)
        } else {
            (bout, depart)
        };
        Balayage {
            large: angle.unsigned_abs() > 180,
            debut,
            fin,
        }
    }

    /// Les colonnes, autour de l'axe, qu'un balayage de rayon `k` peut
    /// toucher : la boîte du secteur, axe compris — ses deux bouts, et chaque
    /// point cardinal qu'il franchit. Une colonne de rayon arrondi `k` est à
    /// moins de `k + ½` : le long d'un bout de direction `(cos, sin)`, son
    /// abscisse ne dépasse pas l'arrondi de `k·cos`, que le plafond contient
    /// — et le plancher, de l'autre côté. Les bouts se calculent en flottant
    /// (des opérations correctement arrondies, donc les mêmes partout) : une
    /// borne n'a pas à être exacte, seulement à CONTENIR, et une erreur d'un
    /// milliardième ne fait pas passer un plafond de l'autre côté d'un
    /// arrondi.
    fn boite(&self, k: i64) -> Bornes {
        let mut b = Bornes::VIDES;
        b.prendre(0, 0);
        for v in [(k, 0), (0, k), (-k, 0), (0, -k)] {
            if self.contient(v) {
                b.prendre(v.0, v.1);
            }
        }
        for (dx, dz) in [self.debut, self.fin] {
            let (dx, dz) = (dx as f64, dz as f64);
            let n = (dx * dx + dz * dz).sqrt();
            let (x, z) = (dx / n * k as f64, dz / n * k as f64);
            b.prendre(x.floor() as i64, z.floor() as i64);
            b.prendre(x.ceil() as i64, z.ceil() as i64);
        }
        b
    }

    /// La colonne qui regarde dans la direction `v` est-elle balayée ? Les
    /// deux bords en sont, et l'axe toujours : ses produits vectoriels sont
    /// nuls.
    fn contient(&self, v: (i64, i64)) -> bool {
        let v = (i128::from(v.0), i128::from(v.1));
        if self.large {
            // Plus d'un demi-tour : tout sauf l'intérieur strict du reste.
            !(vectoriel(self.fin, v) > 0 && vectoriel(v, self.debut) > 0)
        } else {
            vectoriel(self.debut, v) >= 0 && vectoriel(v, self.fin) >= 0
        }
    }
}

/// **Le profil qu'est la sélection, tourné autour de la colonne `axe`** :
/// chaque colonne prend le bloc du profil à SA distance de l'axe, arrondie au
/// bloc, à la même hauteur — un vase, un dôme, une tour ronde en un geste.
///
/// Le profil se lit comme sa SILHOUETTE : à distance et hauteur égales, une
/// case bâtie l'emporte sur l'air, et la première bâtie dans l'ordre YZX sur
/// les suivantes. Un état tourne du quart le plus proche de l'angle qui mène
/// de SA case du profil à la colonne qu'il remplit ; un coffre suit sa case,
/// sauf posé sur de l'air. Moins d'un tour part de la direction du profil —
/// du centre de la sélection vu de l'axe.
#[allow(clippy::too_many_arguments)]
pub(crate) fn revolution<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    forme: &Forme,
    axe: [i32; 3],
    angle: i32,
    pas: Pas,
    interner: &mut Interner,
    regle: &dyn Fn(&str, Transfo) -> Option<String>,
) -> Result<Tour, Erreur> {
    let (ax, az) = (i64::from(axe[0]), i64::from(axe[2]));
    let u = (
        i64::from(sel.min.x) + i64::from(sel.max.x) - 2 * ax,
        i64::from(sel.min.z) + i64::from(sel.max.z) - 2 * az,
    );
    let balayage = Balayage::nouveau(if u == (0, 0) { (1, 0) } else { u }, angle);
    let autour = |b: Bornes| {
        let [x0, x1, z0, z1] = b.0;
        Bornes([ax + x0, ax + x1, az + z0, az + z1])
    };
    // **Le plafond AVANT tout** : le secteur du profil le plus large que la
    // sélection permette — son coin le plus loin de l'axe. Un axe laissé loin
    // du profil (à l'origine du monde, par défaut) ferait sinon balayer des
    // milliards de colonnes avant que la boîte se refuse.
    let loin = |a: i32, b: i32, o: i64| (i64::from(a) - o).abs().max((i64::from(b) - o).abs());
    let kmax = rayon_arrondi(
        loin(sel.min.x, sel.max.x, ax),
        loin(sel.min.z, sel.max.z, az),
    );
    let kmax = i64::try_from(kmax).map_err(|_| Erreur::HorsDesCoordonnees)?;
    autour(balayage.boite(kmax)).boite(sel)?;

    let pas = Pas { d: [0; 3], ..pas };
    let (presse, pas) = extrait_de_forme(staging, dim, folder, sel, forme, pas, interner)?;
    let (vide, pas) = sauter(pas);
    let air = interner.intern("minecraft:air");
    let ext = Extrait::nouveau(&presse, sel.min, vide);
    let [sx, sy, _] = presse.taille;

    // ── 1. le profil : une case par (rayon, hauteur)
    let mut profil: Vec<Vec<Option<CaseDuProfil>>> = Vec::new();
    for y in 0..sy {
        for c in 0..ext.aire() {
            let s = ext.etat(c, y);
            if s == vide {
                continue;
            }
            let depuis = (
                i64::from(sel.min.x) + (c % sx as usize) as i64 - ax,
                i64::from(sel.min.z) + (c / sx as usize) as i64 - az,
            );
            let k = rayon_arrondi(depuis.0, depuis.1) as usize;
            if profil.len() <= k {
                profil.resize(k + 1, vec![None; sy as usize]);
            }
            let place = &mut profil[k][y as usize];
            // L'air ne tient jamais sa place : une case bâtie la prend, puis
            // la garde. Entre deux cases d'air, rien ne les distingue — pas
            // d'état qui tourne, pas de coffre qui suive (plus bas).
            if place.is_none_or(|p| !p.bati) {
                *place = Some(CaseDuProfil {
                    etat: s,
                    bati: s != air,
                    depuis,
                    colonne: c,
                });
            }
        }
    }
    let mut tour = Tour {
        taille: presse.taille,
        ..Tour::default()
    };
    // Le plus grand rayon que le profil porte. Vide, il n'en porte aucun : la
    // boîte de rayon 0 n'a que l'axe, qu'aucun rayon ne remplit, et l'on
    // repart plus bas sans rien poser.
    let k = profil.len().saturating_sub(1) as i64;

    // ── 2. les colonnes balayées, et leur rayon — seulement les rayons où le
    // profil porte quelque chose : la boîte d'arrivée ne s'étire pas jusqu'à
    // un axe que rien ne touche
    let porte: Vec<bool> = profil
        .iter()
        .map(|couches| couches.iter().any(Option::is_some))
        .collect();
    let mut carte: Vec<((i64, i64), usize)> = Vec::new();
    let mut bornes = Bornes::VIDES;
    let [x0, x1, z0, z1] = autour(balayage.boite(k)).0;
    for z in z0..=z1 {
        for x in x0..=x1 {
            let v = (x - ax, z - az);
            let r = rayon_arrondi(v.0, v.1) as usize;
            if porte.get(r) == Some(&true) && balayage.contient(v) {
                carte.push(((x, z), r));
                bornes.prendre(x, z);
            }
        }
    }
    if bornes.vides() {
        // Un balayage plus étroit que l'écart entre deux colonnes, à ce rayon.
        return Ok(tour);
    }

    // ── 3. la pose
    let mut tournes = Tournes::nouveau(&presse, vide);
    let mut arr = Arrivee::vide(&bornes.boite(sel)?, vide);
    for y in 0..sy {
        for &((x, z), r) in &carte {
            let Some(p) = profil[r][y as usize] else {
                continue;
            };
            let q = quart_entre(p.depuis, (x - ax, z - az));
            let d = arr.colonne(x, z);
            arr.poser(d, y, tournes.etat(q, p.etat, interner, regle));
            // Un coffre posé sur de l'air — ce qu'une vieille save ou un
            // outil fautif laisse derrière lui — n'a pas de bloc qui le
            // porte : le collage le garde, parce qu'il pose UNE fois ; un
            // tour le sèmerait sur chaque colonne de son rayon.
            if !p.bati {
                continue;
            }
            if let Some(e) = ext.entite(p.colonne, y) {
                arr.suivre(d, y, e);
            }
        }
    }
    tour.entites = arr.presse.entites.len();
    tour.rapport = coller(staging, dim, folder, &arr.presse, arr.coin, pas, interner)?;
    tour.intacts = tournes.intacts.into_iter().collect();
    Ok(tour)
}

// ── la torsion ──────────────────────────────────────────────────────────────

/// Les angles des couches d'une torsion de `hauteur` couches : zéro en bas,
/// `angle` en haut, proportionnels entre les deux. Rien sous deux couches —
/// il n'y a pas d'« entre ».
pub fn angles_de_torsion(hauteur: u32, angle: i32) -> Vec<Angle> {
    if hauteur < 2 {
        return Vec::new();
    }
    (0..hauteur)
        .map(|j| Angle {
            num: i64::from(angle) * i64::from(j),
            den: i64::from(hauteur - 1),
        })
        .collect()
}

/// **Tord la sélection autour de son axe vertical** : la couche du BAS reste,
/// celle du HAUT tourne de `angle`, chacune entre les deux d'autant plus
/// qu'elle est haute.
///
/// Comme la rotation sur place (`pivot.rs`) : lire, tourner en mémoire,
/// vérifier que tout peut ARRIVER — avant la moindre écriture —, effacer la
/// forme, reposer ; **une entrée de journal**, et la pose qui échoue défait
/// l'effacement. Chaque coffre arrive une fois, là où arrive le centre de sa
/// case ([`placer_coffres`]) : la torsion efface avant de reposer, et un
/// coffre que la rotation ne relirait pas partirait avec son contenu.
#[allow(clippy::too_many_arguments)]
pub(crate) fn torsion<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    forme: &Forme,
    angle: i32,
    pas: Pas,
    interner: &mut Interner,
    regle: &dyn Fn(&str, Transfo) -> Option<String>,
) -> Result<Tour, Erreur> {
    let (_, hauteur, _) = sel.size();
    if hauteur < 2 {
        return Err(Erreur::Refus {
            operation: "Torsion",
            pourquoi: "chaque couche y tourne un peu plus que celle du dessous : il en faut \
                       au moins deux. Agrandir la sélection vers le haut, ou « Tourner sur \
                       place » pour une seule couche",
        });
    }
    let axe = Axe::centre(sel);
    let rotations: Vec<Rotation> = angles_de_torsion(hauteur, angle)
        .into_iter()
        .map(Angle::rotation)
        .collect();
    let enveloppes: Vec<Bornes> = rotations.iter().map(|&r| axe.enveloppe(r, sel)).collect();
    enveloppes
        .iter()
        .fold(Bornes::VIDES, |a, &b| a.union(b))
        .boite(sel)?;

    let pas = Pas { d: [0; 3], ..pas };
    let (presse, pas) = extrait_de_forme(staging, dim, folder, sel, forme, pas, interner)?;
    let (vide, pas) = sauter(pas);
    let ext = Extrait::nouveau(&presse, sel.min, vide);

    // ── 1. où chaque couche arrive : l'union de leurs colonnes, et la case
    // de chaque coffre
    let mut bornes = Bornes::VIDES;
    for (y, (&r, &env)) in (0..).zip(rotations.iter().zip(&enveloppes)) {
        balayer(&ext, axe, r, env, |x, z, c| {
            if ext.etat(c, y) != vide {
                bornes.prendre(x, z);
            }
        });
    }
    let coffres = placer_coffres(&ext, axe, |y| rotations[y as usize]);
    for c in &coffres {
        bornes.prendre(c.x, c.z);
    }
    let mut tour = Tour {
        taille: presse.taille,
        ..Tour::default()
    };
    if bornes.vides() {
        return Ok(tour);
    }

    // ── 2. chaque couche tournée, en mémoire
    let mut tournes = Tournes::nouveau(&presse, vide);
    let mut arr = Arrivee::vide(&bornes.boite(sel)?, vide);
    for (y, &r) in (0..).zip(&rotations) {
        balayer(&ext, axe, r, bornes, |x, z, c| {
            let d = arr.colonne(x, z);
            arr.poser(d, y, tournes.etat(r.quart, ext.etat(c, y), interner, regle));
        });
    }
    let quart = |y: u32| rotations[y as usize].quart;
    poser_coffres(
        &mut arr,
        &ext,
        &coffres,
        quart,
        &mut tournes,
        interner,
        regle,
    );
    tour.entites = arr.presse.entites.len();

    // ── 3. la garde : tout doit pouvoir arriver, avant d'effacer quoi que ce soit
    garder_l_arrivee(
        staging,
        dim,
        folder,
        &Collage {
            presse: &arr.presse,
            coin: arr.coin,
            avec_air: pas.avec_air,
            air: pas.air,
            compter: false,
        },
    )?;

    // ── 4. effacer la forme, reposer
    // De l'air, et pas `pas.air` : celui-là est peut-être le marqueur du
    // dehors, qu'aucun fichier ne doit recevoir.
    let air = interner.intern("minecraft:air");
    let mut efface = Plan::nouveau(Masque::Tout, Motif::Bloc(air));
    if pas.compter {
        efface = efface.en_comptant();
    }
    let efface = match forme {
        Forme::Boite => efface,
        f => efface.dans(f.clone()),
    };
    tour.rapport = appliquer(staging, dim, folder, sel, &efface, interner)?;
    match coller(staging, dim, folder, &arr.presse, arr.coin, pas, interner) {
        Ok(r) => tour.rapport.absorber(r),
        Err(e) => return Err(echouer(staging, &tour.rapport, e)),
    }
    tour.intacts = tournes.intacts.into_iter().collect();
    Ok(tour)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un tirage rejouable, sans dépendance : xorshift.
    struct Tirage(u64);

    impl Tirage {
        fn sous(&mut self, n: u64) -> i64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n) as i64
        }
    }

    /// **La série est celle de Taylor, et rien d'autre** : son écart au sinus
    /// de la bibliothèque est le reste d'une série alternée, encadré par ses
    /// deux premiers termes omis — à quelques arrondis près. Un coefficient
    /// faux, un terme perdu ou de trop sortent de l'encadrement.
    #[test]
    fn la_serie_est_celle_de_taylor() {
        let terme = |x: f64, n: u32| x.powi(n as i32) / (1..=n).map(f64::from).product::<f64>();
        let tol = 8.0 * f64::EPSILON;
        for i in 0..=4500 {
            let (sn, cs) = sin_cos_petit(i, 100);
            let x = (i as f64) * (std::f64::consts::PI / 180.0) / 100.0;
            let (rs, rc) = (x.sin() - sn, x.cos() - cs);
            assert!(
                -terme(x, 15) - tol <= rs && rs <= -terme(x, 15) + terme(x, 17) + tol,
                "sinus de {i}/100° : reste {rs:e}"
            );
            assert!(
                -terme(x, 14) - tol <= rc && rc <= -terme(x, 14) + terme(x, 16) + tol,
                "cosinus de {i}/100° : reste {rc:e}"
            );
        }
    }

    /// Des bornes s'élargissent pour CONTENIR, et l'union contient les deux.
    #[test]
    fn des_bornes_contiennent_ce_qu_on_leur_donne() {
        let mut a = Bornes::VIDES;
        assert!(a.vides());
        a.prendre(3, -2);
        assert!(!a.vides(), "une seule colonne n'est pas rien");
        assert_eq!(a, Bornes([3, 3, -2, -2]));
        a.prendre(-1, 5);
        assert_eq!(a, Bornes([-1, 3, -2, 5]));
        let mut b = Bornes::VIDES;
        b.prendre(7, 0);
        assert_eq!(a.union(b), Bornes([-1, 7, -2, 5]));
        assert_eq!(b.union(a), a.union(b));
        assert_eq!(Bornes::VIDES.union(a), a);
    }

    /// **La boîte de bornes se refuse dès qu'elle ne tiendrait pas** — c'est
    /// le plafond que la révolution consulte AVANT tout : sans lui, un axe
    /// laissé loin du profil faisait balayer puis réserver des milliards de
    /// colonnes. Refusée exactement au-delà du plafond de matérialisation,
    /// sur la hauteur de la sélection ; ce qui sort des entiers est nommé à
    /// part.
    #[test]
    fn la_boite_de_bornes_se_refuse_au_plafond() {
        let sel = BBox::new(BlockPos::new(5, -64, 5), BlockPos::new(5, 63, 5));
        assert_eq!(
            Bornes([-3, 4, 10, 12]).boite(&sel).unwrap(),
            BBox::new(BlockPos::new(-3, -64, 10), BlockPos::new(4, 63, 12))
        );
        // Le plus grand carré de colonnes qui tient sur 128 de haut.
        let cote = (crate::edition::MAX_OCTETS_MATERIALISES / (128 * OCTETS_COPIE)).isqrt() as i64;
        assert!(Bornes([0, cote - 1, 0, cote - 1]).boite(&sel).is_ok());
        assert!(matches!(
            Bornes([0, cote, 0, cote]).boite(&sel),
            Err(Erreur::TropGros { .. })
        ));
        let bout = i64::from(i32::MAX);
        assert!(matches!(
            Bornes([bout, bout + 1, 0, 0]).boite(&sel),
            Err(Erreur::HorsDesCoordonnees)
        ));
    }

    /// **L'enveloppe contient toute colonne que la rangée fait venir de la
    /// boîte, et elle est exacte** : les colonnes dont le centre tombe dans
    /// l'image de la boîte, ni plus ni moins — près de l'axe comme au bout
    /// des entiers, où l'aller-retour arrondi s'écarte de quatre colonnes.
    /// L'exactitude se croise en flottants là où ils ont les chiffres.
    #[test]
    fn l_enveloppe_est_l_image_exacte_de_la_boite() {
        let mut t = Tirage(0x9e37_79b9_7f4a_7c15);
        let mut au_bord = 0;
        for essai in 0..2400 {
            let loin = [0, 3_000, 29_000_000, 1_000_000_000][essai % 4];
            let (ax, az) = (t.sous(41) - 20, t.sous(41) - 20);
            let (x, z) = (ax + loin + t.sous(30), az + t.sous(30) - 15);
            let sel = BBox::new(
                BlockPos::new(x as i32, 0, z as i32),
                BlockPos::new((x + t.sous(4)) as i32, 0, (z + t.sous(4)) as i32),
            );
            let axe = Axe::colonne(ax as i32, az as i32);
            let r = Angle::fraction(t.sous(720), 1 + t.sous(9))
                .unwrap()
                .rotation();
            let env = axe.enveloppe(r, &sel);
            let [x0, x1, z0, z1] = env.0;
            assert!(x1 - x0 < 16 && z1 - z0 < 16, "{essai} : {env:?}");
            let dedans = |a: i64, b: i64| {
                (i64::from(sel.min.x)..=i64::from(sel.max.x)).contains(&a)
                    && (i64::from(sel.min.z)..=i64::from(sel.max.z)).contains(&b)
            };
            for zz in z0 - 3..=z1 + 3 {
                for (xx, (a, b)) in (x0 - 3..=x1 + 3).zip(axe.rangee(r, x0 - 3, zz)) {
                    if dedans(a, b) {
                        let ici = (x0..=x1).contains(&xx) && (z0..=z1).contains(&zz);
                        assert!(ici, "{essai} : ({xx}, {zz}) reçoit hors de {env:?}");
                        au_bord += usize::from(xx == x0 || xx == x1 || zz == z0 || zz == z1);
                    }
                }
            }
            if loin > 3_000 {
                continue;
            }
            // Les coins de la boîte, ramenés par l'inverse de la réciproque.
            let (c, s) = (r.cos as f64, r.sin as f64);
            let n = c * c + s * s;
            let (mut bx, mut hx, mut bz, mut hz) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
            for (cx, cz) in [(sel.min.x, sel.min.z), (sel.max.x + 1, sel.max.z + 1)]
                .into_iter()
                .flat_map(|(a, _)| [(a, sel.min.z), (a, sel.max.z + 1)])
            {
                let (vx, vz) = (
                    f64::from(2 * cx) - axe.x2 as f64,
                    f64::from(2 * cz) - axe.z2 as f64,
                );
                let (px, pz) = (
                    axe.x2 as f64 + (vx * c - vz * s) * UN as f64 / n,
                    axe.z2 as f64 + (vx * s + vz * c) * UN as f64 / n,
                );
                (bx, hx, bz, hz) = (bx.min(px), hx.max(px), bz.min(pz), hz.max(pz));
            }
            let net = |v: f64| (v - v.round()).abs() > 1e-6;
            let (bx, hx, bz, hz) = (
                (bx - 1.0) / 2.0,
                (hx - 1.0) / 2.0,
                (bz - 1.0) / 2.0,
                (hz - 1.0) / 2.0,
            );
            if net(bx) && net(hx) && net(bz) && net(hz) {
                let voulu = [bx.ceil(), hx.floor(), bz.ceil(), hz.floor()].map(|v| v as i64);
                assert_eq!(env.0, voulu, "{essai}");
            }
        }
        assert!(
            au_bord > 100,
            "les colonnes du bord ne reçoivent jamais : {au_bord}"
        );
    }

    /// **La boîte d'un balayage contient chaque colonne qu'il touche, et pas
    /// plus loin que le secteur** : chaque colonne de rayon arrondi `k` au plus,
    /// dans le secteur, y est ; et aucun côté ne dépasse le secteur continu de
    /// rayon `k + ½`, en flottants.
    #[test]
    fn la_boite_d_un_balayage_tient_son_secteur() {
        let mut t = Tirage(0x2545_f491_4f6c_dd1d);
        for essai in 0..1500 {
            let u = (t.sous(201) - 100, t.sous(201) - 100);
            let u = if u == (0, 0) { (1, 0) } else { u };
            let angle = [
                t.sous(40) as i32 + 1,
                t.sous(400) as i32 - 200,
                360,
                -170,
                181,
            ][essai % 5];
            let bal = Balayage::nouveau(u, angle);
            let k = t.sous(40);
            let b = bal.boite(k);
            let [x0, x1, z0, z1] = b.0;
            for z in -k - 1..=k + 1 {
                for x in -k - 1..=k + 1 {
                    if rayon_arrondi(x, z) as i64 <= k && bal.contient((x, z)) {
                        let ici = (x0..=x1).contains(&x) && (z0..=z1).contains(&z);
                        assert!(ici, "{essai} : ({x}, {z}) hors de {b:?}");
                    }
                }
            }
            // Le secteur continu : l'axe, les bouts, les points cardinaux balayés.
            let rk = k as f64 + 0.5;
            let mut dirs: Vec<(f64, f64)> = vec![(0.0, 0.0)];
            for (dx, dz) in [bal.debut, bal.fin] {
                let n = ((dx as f64).powi(2) + (dz as f64).powi(2)).sqrt();
                dirs.push((dx as f64 / n * rk, dz as f64 / n * rk));
            }
            for (cx, cz) in [(1i32, 0i32), (0, 1), (-1, 0), (0, -1)] {
                if bal.contient((i64::from(cx), i64::from(cz))) {
                    dirs.push((f64::from(cx) * rk, f64::from(cz) * rk));
                }
            }
            let plus = |f: fn(&(f64, f64)) -> f64| dirs.iter().map(f).fold(f64::MIN, f64::max);
            let moins = |f: fn(&(f64, f64)) -> f64| dirs.iter().map(f).fold(f64::MAX, f64::min);
            assert!(x1 as f64 <= plus(|d| d.0).ceil(), "{essai} : {b:?}");
            assert!(z1 as f64 <= plus(|d| d.1).ceil(), "{essai} : {b:?}");
            assert!(x0 as f64 >= moins(|d| d.0).floor(), "{essai} : {b:?}");
            assert!(z0 as f64 >= moins(|d| d.1).floor(), "{essai} : {b:?}");
        }
    }

    /// Un point donné en blocs, en demi-blocs ×`UN` — exact pour ces valeurs.
    fn point(x: f64, z: f64) -> (i128, i128) {
        let f = |v: f64| (v * 2.0 * UN as f64).round() as i128;
        (f(x), f(z))
    }

    /// La case du point si elle est libre, sinon la plus proche qui l'est —
    /// anneau par anneau, à la même couche seulement, les égalités par
    /// `(dz, dx)` ; et la division plancher sous zéro.
    #[test]
    fn un_coffre_prend_la_case_libre_la_plus_proche() {
        let mut pris = HashSet::new();
        let p = point(0.9, 0.4); // dans (0, 0), près du bord est
        assert_eq!(case_libre(p, 5, &pris), (0, 0));
        pris.insert((0, 5, 0));
        assert_eq!(case_libre(p, 5, &pris), (1, 0));
        assert_eq!(case_libre(p, 6, &pris), (0, 0), "une autre couche");
        pris.insert((1, 5, 0));
        // (0, −1) : 0,16 + 0,81 ; (1, −1) : 0,36 + 0,81 ; (0, 1) : 0,16 + 1,21.
        assert_eq!(case_libre(p, 5, &pris), (0, -1));
        for dz in -1..=1 {
            for dx in -1..=1 {
                pris.insert((dx, 5, dz));
            }
        }
        assert_eq!(case_libre(p, 5, &pris), (2, 0), "l'anneau suivant");

        // Au centre de sa case, ses quatre voisines sont à égalité : le nord
        // d'abord (dz = −1), puis l'ouest, l'est, le sud.
        let mut pris = HashSet::new();
        let c = point(0.5, 0.5);
        for voulu in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            pris.insert((0, 0, 0));
            assert_eq!(case_libre(c, 0, &pris), voulu);
            pris.insert((voulu.0, 0, voulu.1));
        }
        assert_eq!(case_libre(point(-0.2, -1.7), 0, &HashSet::new()), (-1, -2));

        // ANNEAU PAR ANNEAU : la diagonale libre du premier anneau passe avant
        // la case du second, plus près du point (2,28 contre 3,22) — un
        // coffre s'écarte du moins de cases possible.
        let mut pris = HashSet::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                if (dx, dz) != (-1, -1) {
                    pris.insert((dx, 0, dz));
                }
            }
        }
        assert_eq!(case_libre(point(0.99, 0.5), 0, &pris), (-1, -1));
    }
}
