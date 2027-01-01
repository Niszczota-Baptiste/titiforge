//! La section 16³ **packée** : palette d'états internés + indices bit-packés.
//!
//! C'est la réponse au mur qui a tué `we-engine` et MCEdit2 avant lui : un
//! `{Name, Properties}` par bloc coûte 154 octets mesurés, donc 15 Go pour
//! pivoter 100 millions de blocs. Ici une section, c'est une palette de
//! quelques dizaines d'entiers et 4096 indices de 4 à 12 bits.
//!
//! Repère Minecraft : `i = y*256 + z*16 + x` (ordre **YZX**), x,y,z ∈ [0,15].
//! +X = Est, +Z = Sud, +Y = Haut.
//!
//! Format 1.16+ : un indice ne chevauche **jamais** deux longs — les bits de
//! poids fort inutilisés de chaque long sont à zéro. (Litematica, elle, packe
//! AVEC chevauchement : ne pas confondre les deux.)

use crate::format::{self, Packing};
use crate::state::StateId;

/// Nombre de blocs dans une section.
pub const VOL: usize = 4096;

/// Palette maximale du format : 4096 entrées, soit 12 bits par indice.
pub const MAX_PALETTE: usize = 4096;

/// Bits par indice pour une palette de `len` entrées — règle Minecraft.
///
/// Plancher à 4, même pour une palette de 2. **Plafond à 12**, parce qu'une
/// section ne contient que 4096 blocs : elle ne peut pas porter plus de 4096
/// états distincts, et le jeu ne lit pas au-delà.
///
/// Sans le plafond, une palette de 5000 entrées produisait 13 bits et un
/// fichier qu'aucun Minecraft ne relit — sans la moindre erreur. Au-delà de
/// 16 bits, les indices ne tenaient même plus dans le `u16` du dépack et
/// sortaient tronqués à 65535.
#[inline]
pub fn bits_for(len: usize) -> u8 {
    let n = len.max(2);
    let mut b = 0u32;
    while (1usize << b) < n {
        b += 1;
    }
    (b as u8).clamp(4, MAX_BITS)
}

/// Bits par indice au maximum du format : 12, soit 4096 entrées de palette.
pub const MAX_BITS: u8 = 12;

/// Au-delà de tant d'entrées marquées, `compter_marquees` dépacke : chaque
/// entrée coûte un passage sur les mots, et quatre passages valent à peu près
/// un dépack suivi d'un filtre.
pub const MARQUEES_PACKEES: usize = 4;

/// Index local d'un bloc dans une section, en ordre YZX.
///
/// Les trois coordonnées doivent être dans `[0, 15]`. Au-delà, les bits
/// débordent sur l'axe voisin et l'index désigne une AUTRE case sans rien
/// signaler : `local_index(16, 0, 0)` vaut 16, c'est-à-dire `(0, 0, 1)`. Le
/// `debug_assert` attrape l'erreur dans les tests ; `Section::get` la borne
/// aussi en production, pour ne jamais rendre le bloc du voisin.
#[inline]
pub fn local_index(x: usize, y: usize, z: usize) -> usize {
    debug_assert!(
        x < 16 && y < 16 && z < 16,
        "coordonnées locales hors [0,15] : ({x},{y},{z})"
    );
    (y << 8) | (z << 4) | x
}

/// Vraie si les trois coordonnées tiennent dans une section.
#[inline]
pub fn in_section(x: usize, y: usize, z: usize) -> bool {
    x < 16 && y < 16 && z < 16
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Hauteur de la section, en pas de 16 blocs. Peut être négative.
    pub y: i8,
    pub palette: Vec<StateId>,
    pub bits: u8,
    /// Vide pour une section homogène (palette d'une entrée), comme Minecraft.
    pub data: Box<[u64]>,
    /// Comment `data` est rangé. Portée par la section et non déduite d'une
    /// version : on réécrit une section dans le packing du fichier d'où elle
    /// vient, sinon un monde 1.15 ressortirait illisible pour son propre jeu.
    pub packing: Packing,
}

impl Section {
    /// Section homogène d'un seul état, au packing moderne.
    pub fn uniform(y: i8, id: StateId) -> Self {
        Section {
            y,
            palette: vec![id],
            bits: bits_for(1),
            data: Box::new([]),
            packing: Packing::NoStraddle,
        }
    }

    /// Octets occupés par la forme packée.
    pub fn packed_bytes(&self) -> usize {
        self.data.len() * 8 + self.palette.len() * 4 + std::mem::size_of::<Section>()
    }

    /// Vraie si la section ne porte qu'un seul état.
    pub fn is_uniform(&self) -> bool {
        self.palette.len() <= 1 || self.data.is_empty()
    }

    /// Dépacke les 4096 indices de palette.
    pub fn unpack(&self) -> Box<[u16]> {
        let mut out = vec![0u16; VOL].into_boxed_slice();
        self.unpack_into(&mut out);
        out
    }

    /// Dépacke dans un tampon fourni — permet de réutiliser une zone de
    /// travail au lieu d'allouer par section.
    pub fn unpack_into(&self, out: &mut [u16]) {
        debug_assert!(out.len() >= VOL);
        out[..VOL].fill(0);
        if self.is_uniform() {
            return;
        }
        format::unpack_into(&self.data, VOL, self.bits as usize, self.packing, out);
    }

    /// Repacke depuis 4096 indices, en recalculant `bits` d'après la palette.
    ///
    /// **Compacte d'abord si la palette dépasse 4096 entrées.** Ce n'est pas
    /// une précaution : c'est ce qui garantit qu'un `repack` produit toujours
    /// une section que le jeu sait relire. Et le compactage ne peut pas
    /// échouer — une section n'a que 4096 blocs, donc au plus 4096 états
    /// distincts y sont référencés ; tout le reste est mort et se retire.
    pub fn repack(&mut self, idx: &[u16]) {
        assert_eq!(idx.len(), VOL, "repack attend exactement {VOL} indices");
        if self.palette.len() > MAX_PALETTE {
            let idx = self.compacter(idx);
            return self.repack_brut(&idx);
        }
        self.repack_brut(idx);
    }

    fn repack_brut(&mut self, idx: &[u16]) {
        if self.palette.len() <= 1 {
            self.bits = bits_for(1);
            self.data = Box::new([]);
            return;
        }
        debug_assert!(
            self.palette.len() <= MAX_PALETTE,
            "palette de {} entrées : au-delà de ce que le format peut porter",
            self.palette.len()
        );
        let bits = bits_for(self.palette.len()) as usize;
        self.bits = bits as u8;
        self.data = format::pack(idx, bits, self.packing).into_boxed_slice();
    }

    /// Réduit la palette à ses entrées RÉELLEMENT référencées, dédoublonnées,
    /// et rend les indices remappés. Le cœur commun de `compact_palette` et du
    /// garde-fou de `repack`.
    fn compacter(&mut self, idx: &[u16]) -> Vec<u16> {
        let mut newpal: Vec<StateId> = Vec::with_capacity(self.palette.len().min(MAX_PALETTE));
        let mut lut: Vec<u16> = vec![0; self.palette.len()];
        let mut vus: std::collections::HashMap<StateId, u16> = std::collections::HashMap::new();

        let mut used = vec![false; self.palette.len()];
        for &v in idx {
            if let Some(u) = used.get_mut(v as usize) {
                *u = true;
            }
        }
        for (i, &e) in self.palette.iter().enumerate() {
            if !used[i] {
                continue; // laissé à 0 : aucun indice ne le désigne
            }
            let pos = *vus.entry(e).or_insert_with(|| {
                newpal.push(e);
                (newpal.len() - 1) as u16
            });
            lut[i] = pos;
        }
        if newpal.is_empty() {
            newpal.push(self.palette.first().copied().unwrap_or(0));
        }
        self.palette = newpal;
        // Un indice que la palette ne contient pas vient d'un fichier corrompu
        // ou forgé : `bits` se déduit de la longueur de palette, donc deux
        // entrées se lisent sur quatre bits et seize valeurs sont
        // représentables. On ne peut pas le conserver — la palette vient de
        // changer de numérotation — mais on ne peut pas non plus paniquer
        // dessus. Il retombe sur la première entrée.
        idx.iter()
            .map(|&o| lut.get(o as usize).copied().unwrap_or(0))
            .collect()
    }

    /// État à une position locale, ou `None` hors de la section.
    ///
    /// La borne est explicite : sans elle, `get(16, 0, 0)` rendait le bloc de
    /// `(0, 0, 1)` — un résultat plausible, et faux.
    pub fn get(&self, x: usize, y: usize, z: usize) -> Option<StateId> {
        if !in_section(x, y, z) {
            return None;
        }
        let n = local_index(x, y, z);
        if self.is_uniform() {
            return self.palette.first().copied();
        }
        let bits = self.bits as usize;
        let mask = (1u64 << bits) - 1;
        let i = match self.packing {
            Packing::NoStraddle => {
                let per_long = 64 / bits;
                let w = *self.data.get(n / per_long)?;
                ((w >> ((n % per_long) * bits)) & mask) as usize
            }
            Packing::Straddle => {
                let off = n * bits;
                let low = *self.data.get(off / 64)?;
                let b = off % 64;
                let v = if b + bits <= 64 {
                    (low >> b) & mask
                } else {
                    let high = self.data.get(off / 64 + 1).copied().unwrap_or(0);
                    ((low >> b) | (high << (64 - b))) & mask
                };
                v as usize
            }
        };
        self.palette.get(i).copied()
    }

    /// **Les états de plusieurs cases d'un coup** : `out[k]` reçoit celui de
    /// la case d'indice local `cases[k]` (ordre YZX, `local_index`), et
    /// `defaut` là où [`Section::get`] rendrait `None` — un indice que la
    /// palette ne porte pas, un tableau d'indices trop court, une case hors de
    /// la section.
    ///
    /// C'est `get` sans ses deux divisions par une largeur connue seulement à
    /// l'exécution : la largeur est instanciée (`etats_en`), comme au dépack.
    /// La peau d'un voisinage de maillage lisait ainsi 1 736 cases une par une
    /// chez ses voisines — mesuré, les deux tiers des 23 µs qu'il coûtait par
    /// section, plus que toute la passe gloutonne d'un terrain.
    pub fn etats_des_cases(&self, cases: &[u16], defaut: StateId, out: &mut [StateId]) {
        debug_assert_eq!(cases.len(), out.len(), "une sortie par case");
        if self.is_uniform() {
            let etat = self.palette.first().copied().unwrap_or(defaut);
            for (o, &n) in out.iter_mut().zip(cases) {
                *o = if usize::from(n) < VOL { etat } else { defaut };
            }
            return;
        }
        if self.packing == Packing::NoStraddle {
            macro_rules! largeurs {
                ($($b:literal)*) => {
                    match self.bits {
                        $($b => return etats_en::<$b>(&self.data, &self.palette, cases, defaut, out),)*
                        _ => {}
                    }
                };
            }
            largeurs!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16);
        }
        // L'ancien packing, ou une largeur hors du format : case par case.
        for (o, &n) in out.iter_mut().zip(cases) {
            let n = usize::from(n);
            *o = self.get(n & 15, n >> 8, (n >> 4) & 15).unwrap_or(defaut);
        }
    }

    /// Compte les blocs valant `id`.
    ///
    /// Cherche **toutes** les occurrences dans la palette, jamais la première :
    /// l'étage palette ne dédoublonne pas, donc un état peut y figurer
    /// plusieurs fois. Voir `replace_state`.
    pub fn count_of(&self, id: StateId) -> usize {
        // Une TABLE indexée sur la palette, pas une recherche par bloc. La
        // version en `contains()` coûtait O(palette × 4096) : mesuré à 340 µs
        // pour une section à grosse palette, soit 8,4 s pour une région.
        let cible: Vec<bool> = self.palette.iter().map(|&e| e == id).collect();
        self.compter_marquees(&cible) as usize
    }

    /// **Combien de cases portent une entrée MARQUÉE** (`marquees[i]` pour
    /// l'entrée `i` ; au-delà de la table, non marquée). Un indice hors de la
    /// palette n'est jamais compté.
    ///
    /// Sur les MOTS PACKÉS quand peu d'entrées sont marquées — seize cases à
    /// la fois par entrée, sans dépacker (`swar::compter_entree`) : c'est le
    /// comptage exact de tout remplacement, que la coque demande d'office, et
    /// qui coûtait vingt-sept fois l'opération à l'étage palette. Au-delà de
    /// [`MARQUEES_PACKEES`] entrées, dépacker une fois redevient moins cher.
    pub fn compter_marquees(&self, marquees: &[bool]) -> u64 {
        let marquee = |i: usize| marquees.get(i).copied().unwrap_or(false);
        let entrees: Vec<u16> = (0..self.palette.len())
            .filter(|&i| marquee(i))
            .map(|i| i as u16)
            .collect();
        if entrees.is_empty() {
            return 0;
        }
        if self.is_uniform() {
            return if marquee(0) { VOL as u64 } else { 0 };
        }
        let en_mots = entrees.len() <= MARQUEES_PACKEES
            && self.packing == format::Packing::NoStraddle
            && self.data.len()
                == format::longs_for(VOL, usize::from(self.bits), format::Packing::NoStraddle);
        if en_mots {
            macro_rules! largeurs {
                ($($b:literal)*) => {
                    match self.bits {
                        $($b => return entrees
                            .iter()
                            .map(|&e| u64::from(swar::compter_entree::<$b>(&self.data, e)))
                            .sum(),)*
                        _ => {}
                    }
                };
            }
            largeurs!(4 5 6 7 8 9 10 11 12);
        }
        let idx = self.unpack();
        idx.iter().filter(|&&v| marquee(v as usize)).count() as u64
    }

    // ── ÉTAGE SECTION ───────────────────────────────────────────────────────

    /// Toute la section devient `id` : palette d'une entrée, aucun indice.
    /// O(1), et le fichier rétrécit.
    pub fn set_uniform(&mut self, id: StateId) {
        self.palette.clear();
        self.palette.push(id);
        self.bits = bits_for(1);
        self.data = Box::new([]);
    }

    // ── ÉTAGE PALETTE ───────────────────────────────────────────────────────

    /// Remplace `from` par `to` **sans toucher un seul indice de bloc**, et
    /// **sans dédoublonner**.
    ///
    /// Le dédoublonnage est ce qui annulait tout le gain. Mesuré sur du vrai
    /// terrain : une section qui contient de la pierre contient presque
    /// toujours de la terre, donc fusionner les deux entrées obligeait à
    /// remapper les 4096 indices — 9 216 sections sur 9 216 prenaient le
    /// chemin lent, et l'étage palette retombait au niveau de l'étage bloc
    /// (23,3 ms contre 26,8). Sans fusion : **0,26 ms**.
    ///
    /// Le format l'autorise : Anvil n'interdit pas deux entrées identiques, le
    /// jeu lit `palette[indice]` et obtient un état valide dans les deux cas.
    /// La longueur de la palette ne bouge pas, donc `bits` non plus.
    ///
    /// **Corollaire, et c'est la partie dangereuse :** tout ce qui cherche un
    /// état dans une palette doit chercher TOUTES les occurrences. Un
    /// `position()` au lieu d'un filtre ferait rater la moitié d'un `//replace`
    /// suivant, en silence.
    ///
    /// Rend le nombre d'entrées de palette réécrites.
    pub fn replace_state(&mut self, from: StateId, to: StateId) -> usize {
        let mut n = 0;
        for e in self.palette.iter_mut() {
            if *e == from {
                *e = to;
                n += 1;
            }
        }
        n
    }

    /// Vraie si la palette contient `id` — le test rapide qui permet de sauter
    /// une section sans la dépacker.
    pub fn contains_state(&self, id: StateId) -> bool {
        self.palette.contains(&id)
    }

    /// Compacte la palette : fusionne les entrées identiques et retire celles
    /// qui ne sont plus référencées. Coûte un dépack + repack, donc ne
    /// s'appelle **qu'à l'écriture**, jamais dans une boucle chaude.
    ///
    /// Rend le nombre d'entrées supprimées.
    pub fn compact_palette(&mut self) -> usize {
        let before = self.palette.len();
        if before <= 1 {
            return 0;
        }
        let idx = self.unpack();
        let avant_pal = self.palette.clone();
        let next = self.compacter(&idx);

        // Déjà compacte : ne rien réécrire. Un repack inutile coûte le prix
        // d'un repack, et `compact_palette` tourne sur chaque section à
        // l'écriture.
        if self.palette.len() == before && self.palette == avant_pal {
            return 0;
        }
        self.repack_brut(&next);
        before - self.palette.len()
    }

    // ── ÉTAGE BLOC ──────────────────────────────────────────────────────────

    /// Applique `f` à chaque bloc. Rend le nombre de blocs changés.
    /// Réservé aux opérations qui lisent vraiment chaque case.
    pub fn map_blocks(&mut self, mut f: impl FnMut(StateId) -> StateId) -> usize {
        if self.is_uniform() {
            let old = match self.palette.first() {
                Some(&v) => v,
                None => return 0,
            };
            let new = f(old);
            if new == old {
                return 0;
            }
            self.palette[0] = new;
            return VOL;
        }
        // La palette est petite : on transforme les ENTRÉES, pas les blocs,
        // puis on ne compte que ce qui a bougé.
        let mut changed_ids = vec![false; self.palette.len()];
        let mut any = false;
        for (i, e) in self.palette.iter_mut().enumerate() {
            let new = f(*e);
            if new != *e {
                *e = new;
                changed_ids[i] = true;
                any = true;
            }
        }
        if !any {
            return 0;
        }
        let idx = self.unpack();
        idx.iter()
            .filter(|&&v| changed_ids.get(v as usize).copied().unwrap_or(false))
            .count()
    }

    // ── ÉTAGE COMPLÉMENT ────────────────────────────────────────────────────

    /// **Les entrées `change` deviennent `cible` DANS la boîte `dedans`
    /// seulement** — bornes incluses, de 0 à 15 — sans dépacker la section.
    ///
    /// C'est l'étage palette d'une section que la sélection ne couvre qu'en
    /// partie : les entrées changent dans la PALETTE, et seules les cases
    /// HORS de la boîte qui portaient l'une d'elles sont repointées, sur
    /// place, vers un DOUBLON qui garde l'ancien état. Une sélection décalée
    /// d'un bloc ne laisse hors d'une section que 256 cases sur 4 096 : on
    /// paie celles-là, pas les 3 840 autres, et ni dépack ni repack.
    ///
    /// Le compte est EXACT et rendu d'office : chaque entrée se compte sur les
    /// mots packés, seize cases à la fois (`compter_entree`), puis on ôte ce
    /// que le complément en porte. Une entrée sans case dans la boîte ne
    /// change pas — ni la palette, ni un octet : une opération qui ne change
    /// rien ne salit pas la section.
    ///
    /// `None`, et la section INTACTE, quand l'étage ne s'applique pas
    /// (`complement_possible`) : l'appelant prend alors l'étage bloc. Rien à
    /// changer n'est pas un refus : `Some(0)`, sur n'importe quelle section.
    pub fn changer_dans(
        &mut self,
        change: &[bool],
        cible: StateId,
        dedans: [[usize; 3]; 2],
    ) -> Option<u64> {
        // Les entrées qui CHANGENT : demandées, et pas déjà la cible.
        let entrees: Vec<u16> = (0..self.palette.len())
            .filter(|&i| change.get(i).copied().unwrap_or(false) && self.palette[i] != cible)
            .map(|i| i as u16)
            .collect();
        if entrees.is_empty() {
            return Some(0);
        }
        if !self.complement_possible(entrees.len()) {
            return None;
        }
        macro_rules! largeurs {
            ($($b:literal)*) => {
                match self.bits {
                    $($b => complement::changer::<$b>(self, &entrees, cible, dedans),)*
                    _ => None,
                }
            };
        }
        largeurs!(4 5 6 7 8 9 10 11 12)
    }

    /// **Ce que l'étage complément exige de la section**, pour `changent`
    /// entrées qui changent : le format 1.16+, une section qui n'est pas
    /// homogène, un tableau de la longueur du format, une largeur qui est
    /// celle que le jeu déduit de la palette, et assez de place dans cette
    /// largeur pour `changent` doublons de plus — le pire cas, un par entrée.
    /// La palette finit entre les deux longueurs, donc sa largeur déduite
    /// reste la même et chaque indice y tient.
    ///
    /// La place se compte en ENTRÉES, pas en largeur déduite : `bits_for`
    /// plafonne à 12 bits, donc `bits_for(4097)` vaut encore 12 — une palette
    /// pleine de 4 096 entrées acceptait un doublon d'indice 4 096, qui ne
    /// tient pas dans 12 bits et débordait sur la case voisine.
    ///
    /// C'est la SEULE règle : le verdict de l'étage la lit sans rien
    /// dépacker, `changer_dans` la relit, et ils ne peuvent pas se
    /// contredire.
    pub fn complement_possible(&self, changent: usize) -> bool {
        !self.is_uniform()
            && self.packing == format::Packing::NoStraddle
            && bits_for(self.palette.len()) == self.bits
            && self.palette.len() + changent <= 1usize << self.bits
            && self.data.len()
                == format::longs_for(VOL, usize::from(self.bits), format::Packing::NoStraddle)
    }
}

/// [`Section::etats_des_cases`] à la largeur `B`, connue à la compilation :
/// la place d'une case dans son long est une division par une CONSTANTE.
fn etats_en<const B: usize>(
    data: &[u64],
    palette: &[StateId],
    cases: &[u16],
    defaut: StateId,
    out: &mut [StateId],
) {
    let par_long = 64 / B;
    let masque = (1u64 << B) - 1;
    for (o, &n) in out.iter_mut().zip(cases) {
        let n = usize::from(n);
        *o = match data.get(n / par_long) {
            Some(&w) if n < VOL => palette
                .get(((w >> ((n % par_long) * B)) & masque) as usize)
                .copied()
                .unwrap_or(defaut),
            _ => defaut,
        };
    }
}

/// **Compter sur les mots packés**, une largeur par instanciation — le
/// comptage exact et l'étage complément s'en servent.
mod swar {
    use super::VOL;

    /// Le motif « `v` dans chaque champ » d'un long de `B` bits, et les
    /// champs valides : le dernier long d'une section peut en avoir moins.
    pub(super) fn champs<const B: usize>(nb: usize) -> u64 {
        (0..nb).fold(0u64, |m, k| m | (1u64 << (k * B)))
    }

    /// **Combien de cases portent l'entrée `v`**, seize à la fois : un champ
    /// est nul après le XOR avec le motif de `v`, et la somme `(x & L) + L`
    /// allume le bit haut de chaque champ non nul sans que la retenue ne
    /// passe au voisin — `L` est la moitié basse de chaque champ, et deux
    /// moitiés basses ne débordent jamais du champ. Les champs vides du
    /// dernier long ne comptent pas.
    pub(super) fn compter_entree<const B: usize>(data: &[u64], v: u16) -> u32 {
        let par_long = 64 / B;
        let un = champs::<B>(par_long);
        let motif = un * u64::from(v);
        let bas = un * ((1u64 << (B - 1)) - 1);
        let haut = un << (B - 1);
        let mut n = 0u32;
        for (l, &w) in data.iter().enumerate() {
            let valides = VOL.saturating_sub(l * par_long).min(par_long);
            let haut = if valides == par_long {
                haut
            } else {
                champs::<B>(valides) << (B - 1)
            };
            let x = w ^ motif;
            let y = (x & bas) + bas;
            n += (!(y | x | bas) & haut).count_ones();
        }
        n
    }
}

/// L'étage complément, une largeur par instanciation : la place d'une case
/// dans son long est une division par une CONSTANTE.
mod complement {
    use super::swar::compter_entree;
    use super::{Section, StateId};

    fn lire<const B: usize>(data: &[u64], i: usize) -> u16 {
        let par_long = 64 / B;
        ((data[i / par_long] >> ((i % par_long) * B)) & ((1u64 << B) - 1)) as u16
    }

    fn ecrire<const B: usize>(data: &mut [u64], i: usize, v: u16) {
        let par_long = 64 / B;
        let decalage = (i % par_long) * B;
        let w = &mut data[i / par_long];
        *w = (*w & !(((1u64 << B) - 1) << decalage)) | (u64::from(v) << decalage);
    }

    /// `entrees` changent, et `complement_possible` a dit oui.
    pub(super) fn changer<const B: usize>(
        s: &mut Section,
        entrees: &[u16],
        cible: StateId,
        [d0, d1]: [[usize; 3]; 2],
    ) -> Option<u64> {
        let mut place = vec![usize::MAX; s.palette.len()];
        for (k, &e) in entrees.iter().enumerate() {
            place[e as usize] = k;
        }
        // Le complément : les cases hors de la boîte qui portent une entrée
        // qui change.
        let mut dehors = vec![0u32; entrees.len()];
        let mut a_repointer: Vec<(u16, usize)> = Vec::new();
        for y in 0..16 {
            for z in 0..16 {
                let rangee_dedans = (d0[1]..=d1[1]).contains(&y) && (d0[2]..=d1[2]).contains(&z);
                for x in 0..16 {
                    if rangee_dedans && (d0[0]..=d1[0]).contains(&x) {
                        continue;
                    }
                    let i = (y << 8) | (z << 4) | x;
                    let v = lire::<B>(&s.data, i) as usize;
                    if let Some(&k) = place.get(v).filter(|&&k| k != usize::MAX) {
                        dehors[k] += 1;
                        a_repointer.push((i as u16, k));
                    }
                }
            }
        }
        let dedans: Vec<u32> = entrees
            .iter()
            .zip(&dehors)
            .map(|(&e, &h)| compter_entree::<B>(&s.data, e) - h)
            .collect();
        let n: u64 = dedans.iter().map(|&c| u64::from(c)).sum();
        // Un doublon pour chaque entrée qui change dedans ET garde des cases
        // dehors ; celles qui n'ont rien dedans ne bougent pas — si aucune
        // n'a rien dedans, rien ne bouge, et pas un octet n'est écrit.
        let mut doublon = vec![u16::MAX; entrees.len()];
        for (k, &e) in entrees.iter().enumerate() {
            if dedans[k] > 0 && dehors[k] > 0 {
                doublon[k] = s.palette.len() as u16;
                s.palette.push(s.palette[e as usize]);
            }
        }
        for &(i, k) in &a_repointer {
            if doublon[k] != u16::MAX {
                ecrire::<B>(&mut s.data, i as usize, doublon[k]);
            }
        }
        for (k, &e) in entrees.iter().enumerate() {
            if dedans[k] > 0 {
                s.palette[e as usize] = cible;
            }
        }
        Some(n)
    }
}
