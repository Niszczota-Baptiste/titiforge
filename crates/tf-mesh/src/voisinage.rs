//! Ce que le mailleur lit : une section **avec sa peau**.
//!
//! Un mailleur qui ne verrait que ses 16³ cases ne saurait pas si la face de
//! bord doit être dessinée : elle dépend du bloc d'à côté, qui est dans le
//! chunk voisin. D'où une couche de padding d'UNE case sur les six faces.
//!
//! C'est aussi ce qui rend le remaillage local juste : poser un bloc au bord
//! d'un chunk change les faces visibles du chunk d'à côté. Sans la marge, un
//! trait au bord laisse un mur de faces fantômes le long de la frontière, et il
//! faut tout remailler pour le faire disparaître.

use std::sync::OnceLock;
use tf_anvil::{Section, StateId, VOL};

pub const COTE: usize = 16;
pub const PAD: usize = 1;
pub const COTE_PAD: usize = COTE + 2 * PAD;
pub const VOL_PAD: usize = COTE_PAD * COTE_PAD * COTE_PAD;

/// Une section et sa peau, à plat. 18³ × 4 octets = 23 Ko : ça tient au chaud
/// dans le cache, ce qui est tout l'intérêt de la copier plutôt que d'aller
/// chercher chaque voisin dans sa propre section.
#[derive(Clone)]
pub struct Voisinage {
    ids: Box<[StateId; VOL_PAD]>,
    /// Les 64 cellules de biome de la section — 4 × 4 × 4, une pour
    /// 4 × 4 × 4 blocs.
    ///
    /// **Sans peau.** La teinte d'une face se prend dans la case qui la
    /// porte, pas chez son voisin : un biome de bordure n'a rien à dire de ce
    /// côté-ci de la frontière, et lui donner une peau ferait déborder sa
    /// couleur d'un bloc.
    biomes: Box<[StateId; VOL_BIOME]>,
    /// Les indices de palette du cœur, dépackés ici plutôt que dans une
    /// allocation par section (`remplir_depuis`).
    indices: Box<[u16]>,
}

/// Cellules de biome dans une section.
pub const VOL_BIOME: usize = 64;

/// La cellule de biome qui porte ce bloc, en coordonnées LOCALES.
///
/// Ordre YZX sur quatre, comme le format. Zéro hors de la section : une face
/// de peau n'a pas de biome à elle, et lui en donner un ferait déborder une
/// couleur d'un bloc au bord de chaque section.
#[inline]
pub const fn cellule(x: i32, y: i32, z: i32) -> usize {
    if x < 0 || y < 0 || z < 0 || x >= COTE as i32 || y >= COTE as i32 || z >= COTE as i32 {
        return 0;
    }
    (((y as usize) >> 2) << 4) | (((z as usize) >> 2) << 2) | ((x as usize) >> 2)
}

impl Default for Voisinage {
    fn default() -> Self {
        Voisinage {
            ids: Box::new([0; VOL_PAD]),
            biomes: Box::new([0; VOL_BIOME]),
            indices: vec![0; VOL].into_boxed_slice(),
        }
    }
}

/// Une bande de la peau : ce qu'on lit chez UNE voisine — son rang dans
/// `autour`, les cases lues (indices LOCAUX de la voisine, ordre YZX) et leur
/// place dans le tampon paddé.
struct Bande {
    rang: usize,
    cases: Vec<u16>,
    pad: Vec<u16>,
}

/// Les vingt-six bandes de la peau — six faces de 256 cases, douze arêtes de
/// seize, huit coins —, calculées une fois.
fn peau() -> &'static [Bande] {
    static PEAU: OnceLock<Vec<Bande>> = OnceLock::new();
    PEAU.get_or_init(|| {
        let b = COTE as i32;
        // Sur un axe : les coordonnées paddées que la bande couvre, et la
        // coordonnée LOCALE qu'elles ont chez la voisine.
        let axe = |d: i32| -> Vec<(i32, i32)> {
            match d {
                -1 => vec![(-1, b - 1)],
                0 => (0..b).map(|k| (k, k)).collect(),
                _ => vec![(b, 0)],
            }
        };
        let mut bandes = Vec::with_capacity(26);
        for dy in -1..=1i32 {
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    if (dx, dy, dz) == (0, 0, 0) {
                        continue;
                    }
                    let mut bande = Bande {
                        rang: ((dy + 1) * 9 + (dz + 1) * 3 + (dx + 1)) as usize,
                        cases: Vec::new(),
                        pad: Vec::new(),
                    };
                    for &(y, ly) in &axe(dy) {
                        for &(z, lz) in &axe(dz) {
                            for &(x, lx) in &axe(dx) {
                                bande.cases.push((ly * b * b + lz * b + lx) as u16);
                                bande.pad.push(index_pad(x, y, z) as u16);
                            }
                        }
                    }
                    bandes.push(bande);
                }
            }
        }
        bandes
    })
}

/// Index dans le tampon paddé, pour des coordonnées locales de `-1` à `16`.
///
/// Ordre YZX, le même que le format : une boucle qui parcourt dans cet ordre
/// avance d'une case en mémoire à chaque pas.
#[inline]
pub const fn index_pad(x: i32, y: i32, z: i32) -> usize {
    let x = (x + PAD as i32) as usize;
    let y = (y + PAD as i32) as usize;
    let z = (z + PAD as i32) as usize;
    y * COTE_PAD * COTE_PAD + z * COTE_PAD + x
}

impl Voisinage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Vrai si la case est DANS la section, peau exclue.
    #[inline]
    pub const fn dedans(x: i32, y: i32, z: i32) -> bool {
        x >= 0 && y >= 0 && z >= 0 && x < COTE as i32 && y < COTE as i32 && z < COTE as i32
    }

    /// Vrai si la case est dans le tampon, peau comprise.
    #[inline]
    pub const fn adressable(x: i32, y: i32, z: i32) -> bool {
        let b = COTE as i32;
        x >= -1 && y >= -1 && z >= -1 && x <= b && y <= b && z <= b
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> StateId {
        debug_assert!(
            Self::adressable(x, y, z),
            "lecture hors du voisinage : ({x}, {y}, {z}). Une lecture qui \
             déborde rendrait le bloc d'une autre rangée — un résultat \
             parfaitement plausible, et faux."
        );
        self.ids[index_pad(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, z: i32, id: StateId) {
        debug_assert!(Self::adressable(x, y, z), "écriture hors du voisinage");
        self.ids[index_pad(x, y, z)] = id;
    }

    /// Remplit depuis une fonction de position, peau comprise.
    pub fn remplir(&mut self, mut f: impl FnMut(i32, i32, i32) -> StateId) {
        let b = COTE as i32;
        for y in -1..=b {
            for z in -1..=b {
                for x in -1..=b {
                    self.ids[index_pad(x, y, z)] = f(x, y, z);
                }
            }
        }
    }

    pub fn ids(&self) -> &[StateId; VOL_PAD] {
        &self.ids
    }

    /// **Le cœur et la peau depuis les sections, d'un coup.** `autour` range
    /// les vingt-sept sections par `(dy + 1) * 9 + (dz + 1) * 3 + (dx + 1)`,
    /// la sienne au rang 13 ; `None` là où rien n'est posé, et ce qui manque
    /// vaut `absent`, comme une case dont l'indice sort de la palette.
    ///
    /// Le cœur se dépacke d'un coup et se recopie rangée par rangée : seize
    /// cases contiguës de part et d'autre. La peau se lit bande par bande —
    /// une par voisine, ses cases tirées d'une table calculée une fois
    /// (`peau`) —, chacune en un appel à [`Section::etats_des_cases`], qui ne
    /// divise pas par une largeur connue seulement à l'exécution. Lire ses
    /// 1 736 cases une par une, par `Section::get`, coûtait les deux tiers
    /// des 23 µs de ce remplissage.
    pub fn remplir_depuis(&mut self, autour: &[Option<&Section>; 27], absent: StateId) {
        match autour[13] {
            Some(s) if !s.is_uniform() => {
                s.unpack_into(&mut self.indices);
                for y in 0..COTE {
                    for z in 0..COTE {
                        let b = index_pad(0, y as i32, z as i32);
                        let i = y * COTE * COTE + z * COTE;
                        for (case, &k) in self.ids[b..b + COTE]
                            .iter_mut()
                            .zip(&self.indices[i..i + COTE])
                        {
                            *case = s.palette.get(usize::from(k)).copied().unwrap_or(absent);
                        }
                    }
                }
            }
            centre => {
                let id = centre
                    .and_then(|s| s.palette.first().copied())
                    .unwrap_or(absent);
                for y in 0..COTE as i32 {
                    for z in 0..COTE as i32 {
                        let b = index_pad(0, y, z);
                        self.ids[b..b + COTE].fill(id);
                    }
                }
            }
        }
        let mut etats = [absent; COTE * COTE];
        for bande in peau() {
            let etats = &mut etats[..bande.cases.len()];
            match autour[bande.rang] {
                Some(s) => s.etats_des_cases(&bande.cases, absent, etats),
                None => etats.fill(absent),
            }
            for (&i, &e) in bande.pad.iter().zip(etats.iter()) {
                self.ids[usize::from(i)] = e;
            }
        }
    }
    /// Le biome de la cellule qui porte ce bloc.
    #[inline]
    pub fn biome(&self, x: i32, y: i32, z: i32) -> StateId {
        self.biomes[cellule(x, y, z)]
    }

    /// Le biome d'une cellule, par son rang.
    #[inline]
    pub fn biome_cellule(&self, c: usize) -> StateId {
        self.biomes[c.min(VOL_BIOME - 1)]
    }

    /// Pose les 64 cellules d'un coup. Une longueur inattendue est ignorée
    /// plutôt que tronquée : un biome posé de travers est un sol de la
    /// mauvaise couleur, et rien ne le dirait.
    pub fn poser_biomes(&mut self, cells: &[StateId]) {
        if cells.len() == VOL_BIOME {
            self.biomes.copy_from_slice(cells);
        } else {
            self.biomes.fill(0);
        }
    }
}
