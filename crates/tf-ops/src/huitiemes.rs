//! **Une forme au huitième près.**
//!
//! Une case se coupe en deux dans chaque sens : huit huitièmes, rangés comme
//! l'occupation d'un état (`tf_assets::occupation` : bit `y·4 + z·2 + x`).
//! Une forme en huitièmes porte ses cases, et pour celles du BORD les
//! huitièmes qu'elle remplit ; une case qu'elle remplit entière n'a pas de
//! masque à garder. C'est ce qu'un hôte qui connaît la forme EXACTE — une
//! sphère, un tube, un pan de toit — donne au moteur pour qu'il l'habille de
//! dalles, d'escaliers et de quarts de bloc dans TOUTES leurs orientations :
//! le dessus, les flancs, le dessous.
//!
//! Le moteur ne devine rien : les huitièmes viennent de l'hôte, échantillonnés
//! au centre de chacun (`Forme::Huitiemes`). Pour toute autre opération, la
//! forme est simplement l'ensemble de ses cases.

use std::collections::HashMap;

use tf_world::coords::{BBox, BlockPos};

use crate::ensemble::Ensemble;

/// Les huit huitièmes.
pub const PLEINE: u8 = 0xFF;

/// Le bit du huitième `(x, y, z)` d'une case, chacun 0 ou 1.
pub const fn bit(x: u8, y: u8, z: u8) -> u8 {
    1 << (y * 4 + z * 2 + x)
}

/// Une forme au huitième près.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Huitiemes {
    /// Toutes les cases dont au moins un huitième est dans la forme.
    cases: Ensemble,
    /// Les masques des cases PARTIELLES ; une case absente d'ici est pleine.
    bord: HashMap<BlockPos, u8>,
}

impl Huitiemes {
    pub fn new() -> Huitiemes {
        Huitiemes::default()
    }

    /// Des cases pleines, rien de plus.
    pub fn depuis_cases(cases: Ensemble) -> Huitiemes {
        Huitiemes {
            cases,
            bord: HashMap::new(),
        }
    }

    /// **Pose le masque d'une case** : 0 la retire, [`PLEINE`] la remplit.
    pub fn poser(&mut self, p: BlockPos, masque: u8) {
        match masque {
            0 => {
                self.cases.retirer(p);
                self.bord.remove(&p);
            }
            PLEINE => {
                self.cases.inserer(p);
                self.bord.remove(&p);
            }
            m => {
                self.cases.inserer(p);
                self.bord.insert(p, m);
            }
        }
    }

    /// Les huitièmes que la forme remplit dans cette case : 0 hors d'elle.
    pub fn masque(&self, p: BlockPos) -> u8 {
        if !self.cases.contient(p) {
            return 0;
        }
        self.bord.get(&p).copied().unwrap_or(PLEINE)
    }

    /// Ses cases, pour tout ce qui ne lit que des cases.
    pub fn cases(&self) -> &Ensemble {
        &self.cases
    }

    /// Les cases du bord et leurs masques.
    pub fn bord(&self) -> impl Iterator<Item = (BlockPos, u8)> + '_ {
        self.bord.iter().map(|(p, m)| (*p, *m))
    }

    pub fn len(&self) -> u64 {
        self.cases.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cases.is_empty()
    }

    pub fn bornes(&self) -> Option<BBox> {
        self.cases.bornes()
    }

    /// **L'union de deux formes** : une case que les deux touchent prend les
    /// huitièmes de l'une ET de l'autre.
    pub fn unir(&mut self, o: &Huitiemes) {
        for p in o.cases.cases() {
            let m = self.masque(p) | o.masque(p);
            self.poser(p, m);
        }
    }
}
