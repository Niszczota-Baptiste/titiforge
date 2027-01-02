//! **Les TOITS** : une emprise cliquée sur le niveau, une forme, et des
//! escaliers posés comme le JEU les poserait.
//!
//! Un toit n'est pas une extrusion : chaque colonne a sa hauteur, et chaque
//! escalier son orientation et sa forme. Le calcul se fait en trois temps,
//! tous purs — des points en entrée, des pièces en sortie, rien qui lise le
//! monde.
//!
//! 1. **Le RANG de chaque colonne** : combien de marches la séparent du bord
//!    bas. L'emprise est d'abord élargie du DÉBORD — le toit dépasse des
//!    murs —, puis :
//!    - à CROUPE, le rang est la distance de TCHEBYCHEV au dehors. C'est la
//!      seule mesure qui donne des arêtiers à 45° aux angles saillants ET des
//!      noues à 45° aux angles rentrants, sur n'importe quel polygone : la
//!      distance de Manhattan ferait un losange au fond de chaque noue ;
//!    - à DEUX PANS, la distance au bord le long d'un seul axe, colonne par
//!      colonne : les deux bouts restent droits, ce sont les pignons ;
//!    - en APPENTIS, un plan : la distance au bord bas de la boîte. Sur une
//!      emprise en L, le pan reste UN plan, et ce qui dépasse sous lui est
//!      fermé par les pignons.
//! 2. **Le `facing` de chaque escalier** : vers l'AMONT — le côté haut de la
//!    marche, celui par lequel on monte. Une colonne qu'aucune voisine ne
//!    domine regarde à l'opposé de la pente ; une arête d'une case de large,
//!    qu'aucun escalier ne peut coiffer des deux côtés, prend le bloc de
//!    FAÎTAGE (une dalle : elle prolonge la pente d'une demi-case).
//! 3. **Le `shape`** : par la règle du jeu (`StairBlock.getStairsShape`),
//!    appliquée aux escaliers du toit lui-même. Un toit dont chaque marche
//!    porte déjà la forme que le jeu lui recalculerait est STABLE : le
//!    premier voisin qui change en jeu ne le redessine pas. Un test le
//!    vérifie contre une transcription INDÉPENDANTE de la règle — sans elle,
//!    les arêtiers sortiraient justes ici et se retourneraient au premier
//!    bloc posé à côté.
//!
//! ## Le coût
//!
//! Une grille couvre la boîte de l'emprise élargie : un rang (`u32`) et une
//! pièce (`u8`) par colonne, rien de plus. La FORME d'une marche se calcule à
//! la lecture — elle ne dépend que de quatre voisines. La boîte est plafonnée
//! ([`COLONNES_MAX`]) et l'ensemble qu'elle donnera se borne AVANT de le
//! construire, comme celui d'un mur.

use tf_world::coords::{BBox, BlockPos};

use crate::ensemble::{OCTETS_PAR_SECTION, PLAFOND_OCTETS};
use crate::trace::{self, Refus};

/// Le plus grand débord : quatre blocs de saillie, celle d'un grand chalet.
pub const DEBORD_MAX: u32 = 4;

/// La pente la plus raide d'un toit en formes, en demi-blocs de montée par
/// bloc : quatre blocs pour un — un clocher.
pub const PENTE_MAX: u32 = 8;

/// Les colonnes de la boîte d'un toit, au plus : deux millions — un carré de
/// 1 448 de côté. Un toit couvre un bâtiment ; à croupe, il aurait déjà
/// percé le plafond du monde à 768 de large.
pub const COLONNES_MAX: u64 = 1 << 21;

/// Les quatre directions du sol, dans l'ordre horaire vu d'en haut — celui du
/// jeu (`Direction.getClockWise`) : un rang ici est un rang là-bas.
pub const HORAIRE: [&str; 4] = ["north", "east", "south", "west"];

/// Le pas d'un bloc dans chaque direction de [`HORAIRE`] : +X = est, +Z = sud.
const PAS: [(i64, i64); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// La pièce d'une colonne de faîtage, dans la grille.
const FAITAGE: u8 = 4;
/// Le rang d'une colonne hors de l'emprise.
const DEHORS: u32 = u32::MAX;

const fn oppose(f: usize) -> usize {
    (f + 2) % 4
}

/// Le quart de tour horaire.
const fn horaire(f: usize) -> usize {
    (f + 1) % 4
}

/// Le quart de tour antihoraire (`Direction.getCounterClockWise`).
const fn antihoraire(f: usize) -> usize {
    (f + 3) % 4
}

/// Deux directions du même axe : nord-sud (rangs pairs) ou est-ouest.
const fn meme_axe(a: usize, b: usize) -> bool {
    a % 2 == b % 2
}

/// **La forme des pans.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormeToit {
    /// Deux pans qui se rejoignent au faîtage ; les deux bouts restent
    /// droits — les PIGNONS.
    DeuxPans,
    /// Quatre pans : chaque bord de l'emprise monte vers l'intérieur —
    /// arêtiers aux angles saillants, noues aux angles rentrants.
    Croupe,
    /// Un seul pan, adossé : il monte de son bord bas jusqu'au bord opposé.
    Appentis,
}

impl FormeToit {
    pub const TOUTES: [FormeToit; 3] =
        [FormeToit::DeuxPans, FormeToit::Croupe, FormeToit::Appentis];

    pub const fn nom(self) -> &'static str {
        match self {
            FormeToit::DeuxPans => "deux pans",
            FormeToit::Croupe => "croupe",
            FormeToit::Appentis => "appentis",
        }
    }

    /// Le code écrit dans le document — à la main : le discriminant d'un
    /// `enum` n'est pas un format de fichier.
    pub const fn code(self) -> u8 {
        match self {
            FormeToit::DeuxPans => 1,
            FormeToit::Croupe => 2,
            FormeToit::Appentis => 3,
        }
    }

    pub fn depuis_code(c: u8) -> Option<FormeToit> {
        FormeToit::TOUTES.into_iter().find(|f| f.code() == c)
    }

    /// L'orientation change-t-elle le toit ? Pas à croupe : tous ses bords
    /// montent.
    pub const fn oriente(self) -> bool {
        !matches!(self, FormeToit::Croupe)
    }
}

/// **Vers où regarde un pan** : le côté BAS d'un appentis ; pour deux pans,
/// l'un des deux — `Sud` et `Nord` y font le même toit, faîtage est-ouest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Orientation {
    Nord,
    Est,
    Sud,
    Ouest,
}

impl Orientation {
    pub const TOUTES: [Orientation; 4] = [
        Orientation::Nord,
        Orientation::Est,
        Orientation::Sud,
        Orientation::Ouest,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            Orientation::Nord => "nord",
            Orientation::Est => "est",
            Orientation::Sud => "sud",
            Orientation::Ouest => "ouest",
        }
    }

    /// Écrit à la main, comme celui des formes.
    pub const fn code(self) -> u8 {
        match self {
            Orientation::Nord => 1,
            Orientation::Est => 2,
            Orientation::Sud => 3,
            Orientation::Ouest => 4,
        }
    }

    pub fn depuis_code(c: u8) -> Option<Orientation> {
        Orientation::TOUTES.into_iter().find(|o| o.code() == c)
    }

    /// Son rang dans [`HORAIRE`].
    const fn rang(self) -> usize {
        match self {
            Orientation::Nord => 0,
            Orientation::Est => 1,
            Orientation::Sud => 2,
            Orientation::Ouest => 3,
        }
    }

    /// **L'orientation qu'un toit prend sans qu'on la choisisse** : ses pans
    /// regardent de part et d'autre du plus LONG côté de l'emprise — le
    /// faîtage court dans la longueur, comme sur toute maison. À égalité,
    /// est-ouest.
    pub fn naturelle(points: &[[i32; 2]]) -> Orientation {
        let etendue = |k: usize| {
            let lo = points.iter().map(|p| p[k] as i64).min().unwrap_or(0);
            let hi = points.iter().map(|p| p[k] as i64).max().unwrap_or(0);
            hi - lo
        };
        if etendue(0) >= etendue(1) {
            Orientation::Sud
        } else {
            Orientation::Est
        }
    }
}

/// **La forme d'une marche** : la valeur `shape` d'un escalier du jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Marche {
    Droite,
    InterieureGauche,
    InterieureDroite,
    ExterieureGauche,
    ExterieureDroite,
}

impl Marche {
    pub const TOUTES: [Marche; 5] = [
        Marche::Droite,
        Marche::InterieureGauche,
        Marche::InterieureDroite,
        Marche::ExterieureGauche,
        Marche::ExterieureDroite,
    ];

    /// La valeur de la propriété, telle que le jeu l'écrit.
    pub const fn etat(self) -> &'static str {
        match self {
            Marche::Droite => "straight",
            Marche::InterieureGauche => "inner_left",
            Marche::InterieureDroite => "inner_right",
            Marche::ExterieureGauche => "outer_left",
            Marche::ExterieureDroite => "outer_right",
        }
    }
}

/// **Ce qu'une colonne du toit porte.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Piece {
    /// Un escalier : `facing` au rang de [`HORAIRE`], et sa forme.
    Escalier { facing: u8, marche: Marche },
    /// Le bloc de faîtage : une arête d'une case de large, ou un sommet.
    Faitage,
}

/// **Un toit à calculer** : ce que son type et son instance en disent.
#[derive(Debug, Clone, Copy)]
pub struct Toit<'a> {
    /// L'emprise : un polygone cliqué, comme celui d'une dalle.
    pub points: &'a [[i32; 2]],
    pub forme: FormeToit,
    pub orientation: Orientation,
    /// La case des escaliers posés SUR le contour de l'emprise — sur le haut
    /// des murs ; ceux du débord descendent d'une case par rangée.
    pub base: i32,
    pub debord: u32,
    /// Fermer sous le toit le contour de l'emprise — les pignons.
    pub pignons: bool,
}

/// **Un toit calculé** : une pièce par colonne, et les colonnes de pignon.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Toiture {
    x0: i64,
    z0: i64,
    w: usize,
    d: usize,
    /// La case des escaliers de rang 0 — le bord bas du débord.
    bas: i64,
    min_y: i32,
    max_y: i32,
    /// Par colonne de la boîte, ligne par ligne (z, puis x) ; [`DEHORS`] hors
    /// de l'emprise.
    rangs: Vec<u32>,
    /// Par colonne : le `facing` de l'escalier (rang de [`HORAIRE`]), ou
    /// [`FAITAGE`].
    pieces: Vec<u8>,
    /// `(z, x, y0, y1)`, triées : du pied du toit au-dessous de sa pièce.
    pignons: Vec<(i32, i32, i32, i32)>,
}

impl Toit<'_> {
    /// **Le toit**, ou son refus — AVANT toute réservation qui le dépasserait.
    ///
    /// `min_y` et `max_y` sont les bornes du monde : ce qui tombe dehors
    /// n'existe pas, et ne compte pas non plus pour la forme des marches
    /// voisines — le jeu ne verrait rien là non plus.
    pub fn calculer(&self, min_y: i32, max_y: i32) -> Result<Toiture, Refus> {
        let vide = Toiture {
            min_y,
            max_y,
            ..Toiture::default()
        };
        if self.points.is_empty() || min_y > max_y {
            return Ok(vide);
        }
        let debord = self.debord.min(DEBORD_MAX) as i64;
        // L'emprise : l'intérieur et le contour, comme une dalle — un toit et
        // une dalle tracés sur les mêmes points couvrent les mêmes colonnes.
        let emprise = trace::dalle(self.points, 0, 1)?;
        let rangees = emprise.rangees();
        let (Some(premiere), Some(derniere)) = (rangees.first(), rangees.last()) else {
            return Ok(vide);
        };
        let xmin = rangees.iter().map(|r| r.1).min().unwrap_or(0) as i64;
        let xmax = rangees.iter().map(|r| r.2).max().unwrap_or(0) as i64;
        let (x0, x1) = (xmin - debord, xmax + debord);
        let (z0, z1) = (premiere.0 as i64 - debord, derniere.0 as i64 + debord);
        if x0 < i32::MIN as i64
            || z0 < i32::MIN as i64
            || x1 > i32::MAX as i64
            || z1 > i32::MAX as i64
        {
            return Ok(vide);
        }
        let (w, d) = ((x1 - x0 + 1) as u64, (z1 - z0 + 1) as u64);
        let colonnes = w.saturating_mul(d);
        if colonnes > COLONNES_MAX {
            return Err(Refus::TropLarge {
                colonnes,
                plafond: COLONNES_MAX,
            });
        }
        let (w, d) = (w as usize, d as usize);
        // L'emprise élargie du débord, en TCHEBYCHEV : chaque rangée s'étale
        // de `debord` de chaque côté et sur `debord` rangées de part et
        // d'autre — un débord fait le tour des angles.
        let mut rangs = vec![DEHORS; w * d];
        for &(z, a, b) in rangees {
            let (xa, xb) = (
                (a as i64 - debord - x0) as usize,
                (b as i64 + debord - x0) as usize,
            );
            for zz in (z as i64 - debord)..=(z as i64 + debord) {
                let ligne = (zz - z0) as usize * w;
                rangs[ligne + xa..=ligne + xb].fill(0);
            }
        }
        match self.forme {
            FormeToit::Croupe => tchebychev(&mut rangs, w, d),
            FormeToit::DeuxPans => {
                le_long(&mut rangs, w, d, meme_axe(self.orientation.rang(), 0));
            }
            FormeToit::Appentis => plan(&mut rangs, w, d, self.orientation),
        }
        let pieces = (0..w * d)
            .map(|i| match rangs[i] {
                DEHORS => FAITAGE,
                _ => self.piece_de(&rangs, w, d, i),
            })
            .collect();
        let mut t = Toiture {
            x0,
            z0,
            w,
            d,
            bas: self.base as i64 - debord,
            min_y,
            max_y,
            rangs,
            pieces,
            pignons: Vec::new(),
        };
        if self.pignons {
            t.pignons = t.pignons_sous(self.points, self.base);
        }
        let octets = t.octets();
        if octets > PLAFOND_OCTETS as u64 {
            return Err(Refus::TropGros {
                octets,
                plafond: PLAFOND_OCTETS as u64,
            });
        }
        Ok(t)
    }

    /// **Le toit au HUITIÈME près, à une pente libre** — `pente` en
    /// demi-blocs de montée par bloc : 2, les 45° des escaliers ; 1, un toit
    /// bas en dalles alternées ; 4, un toit raide. Les rangs se calculent
    /// comme ceux du toit d'escaliers, par les mêmes fonctions, sur une
    /// grille DEUX FOIS plus fine — une demi-case par colonne, le débord
    /// compris —, donc arêtiers, noues et pignons droits sont les mêmes.
    /// Chaque demi-colonne porte sa couche de demi-bloc, `2·base +
    /// ⌊(r − 2·débord)·pente / 2⌋` — la marche posée sur le contour reste sur
    /// le haut des murs —, et descend jusqu'à la plus basse de sa case, ou
    /// jusqu'au-dessus de sa voisine d'aval : le pan est ÉTANCHE à toute
    /// pente. Ni pignons ni faîtage à part : l'habit du pan les donne.
    pub fn huitiemes(
        &self,
        pente: u32,
        min_y: i32,
        max_y: i32,
    ) -> Result<crate::huitiemes::Huitiemes, Refus> {
        use crate::huitiemes::{bit, Huitiemes};
        let mut h = Huitiemes::new();
        if self.points.is_empty() || min_y > max_y {
            return Ok(h);
        }
        let pente = i64::from(pente.clamp(1, PENTE_MAX));
        let debord = self.debord.min(DEBORD_MAX) as i64;
        let emprise = trace::dalle(self.points, 0, 1)?;
        let rangees = emprise.rangees();
        let (Some(premiere), Some(derniere)) = (rangees.first(), rangees.last()) else {
            return Ok(h);
        };
        let xmin = rangees.iter().map(|r| r.1).min().unwrap_or(0) as i64;
        let xmax = rangees.iter().map(|r| r.2).max().unwrap_or(0) as i64;
        // La grille FINE : deux demi-colonnes par colonne, sur chaque axe.
        let (x0, x1) = (2 * (xmin - debord), 2 * (xmax + debord) + 1);
        let (z0, z1) = (
            2 * (premiere.0 as i64 - debord),
            2 * (derniere.0 as i64 + debord) + 1,
        );
        let (w, d) = ((x1 - x0 + 1) as u64, (z1 - z0 + 1) as u64);
        let colonnes = w.saturating_mul(d);
        if colonnes > 4 * COLONNES_MAX {
            return Err(Refus::TropLarge {
                colonnes: colonnes / 4,
                plafond: COLONNES_MAX,
            });
        }
        let (w, d) = (w as usize, d as usize);
        let mut rangs = vec![DEHORS; w * d];
        for &(z, a, b) in rangees {
            let (xa, xb) = (
                (2 * (a as i64 - debord) - x0) as usize,
                (2 * (b as i64 + debord) + 1 - x0) as usize,
            );
            for zz in (2 * (z as i64 - debord))..=(2 * (z as i64 + debord) + 1) {
                let ligne = (zz - z0) as usize * w;
                rangs[ligne + xa..=ligne + xb].fill(0);
            }
        }
        match self.forme {
            FormeToit::Croupe => tchebychev(&mut rangs, w, d),
            FormeToit::DeuxPans => {
                le_long(&mut rangs, w, d, meme_axe(self.orientation.rang(), 0));
            }
            FormeToit::Appentis => plan(&mut rangs, w, d, self.orientation),
        }
        let couche =
            |r: u32| 2 * self.base as i64 + ((r as i64 - 2 * debord) * pente).div_euclid(2);
        let rang = |x: i64, z: i64| {
            if x < 0 || z < 0 || x >= w as i64 || z >= d as i64 {
                return DEHORS;
            }
            rangs[z as usize * w + x as usize]
        };
        let mut masques: std::collections::HashMap<BlockPos, u8> = std::collections::HashMap::new();
        for fz in 0..d as i64 {
            for fx in 0..w as i64 {
                let r = rang(fx, fz);
                if r == DEHORS {
                    continue;
                }
                let haut = couche(r);
                // La plus basse couche de sa CASE — les quatre demi-colonnes
                // d'une case ont le même fond : une marche, pas un zigzag.
                let (cx, cz) = (fx - fx.rem_euclid(2), fz - fz.rem_euclid(2));
                let mut bas = haut;
                for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let v = rang(cx + dx, cz + dz);
                    if v != DEHORS {
                        bas = bas.min(couche(v));
                    }
                }
                // Jusqu'au-dessus de sa voisine d'aval : une pente raide
                // monte de plus d'une couche par demi-colonne.
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let v = rang(fx + dx, fz + dz);
                    if v != DEHORS && v < r {
                        bas = bas.min(couche(v) + 1);
                    }
                }
                let (mx, mz) = (x0 + fx, z0 + fz);
                for l in bas..=haut {
                    let y = l.div_euclid(2);
                    if y < min_y as i64 || y > max_y as i64 {
                        continue;
                    }
                    let c =
                        BlockPos::new(mx.div_euclid(2) as i32, y as i32, mz.div_euclid(2) as i32);
                    *masques.entry(c).or_insert(0) |= bit(
                        mx.rem_euclid(2) as u8,
                        l.rem_euclid(2) as u8,
                        mz.rem_euclid(2) as u8,
                    );
                }
            }
        }
        for (c, m) in masques {
            h.poser(c, m);
        }
        Ok(h)
    }

    /// **Les PIGNONS d'un toit au huitième près** : sur le contour de
    /// l'emprise, du niveau jusqu'à la case sous la plus basse que le toit
    /// occupe dans la colonne — `(z, x, y0, y1)`, bornes incluses, triées,
    /// comme ceux d'un toit d'escaliers. `toit` est ce que l'habit a posé.
    pub fn pignons_sous_l_habit(
        &self,
        toit: &crate::ensemble::Ensemble,
        min_y: i32,
        max_y: i32,
    ) -> Vec<(i32, i32, i32, i32)> {
        let mut dessous: std::collections::HashMap<(i32, i32), i32> =
            std::collections::HashMap::new();
        for p in toit.cases() {
            let y = dessous.entry((p.x, p.z)).or_insert(p.y);
            *y = (*y).min(p.y);
        }
        let mut v = Vec::new();
        for (a, b) in trace::segments(self.points, true) {
            for [x, z] in trace::ligne_sol(a, b) {
                let Some(&y) = dessous.get(&(x, z)) else {
                    continue;
                };
                let haut = (y as i64 - 1).min(max_y as i64);
                let bas = (self.base as i64).max(min_y as i64);
                if bas <= haut {
                    v.push((z, x, bas as i32, haut as i32));
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    /// **Le `facing` d'une colonne, ou le faîtage.**
    ///
    /// Vers l'amont s'il y en a un ; sinon à l'opposé de la pente ; sinon —
    /// une arête qui descend des deux côtés, un sommet —, le faîtage. Deux
    /// choix sont arbitraires et se départagent EN TOURNANT : deux directions
    /// perpendiculaires `a` et `horaire(a)` donnent `a` vers l'amont, et
    /// l'opposé de `a` vers l'aval. C'est ce qui fait d'un sommet de croupe
    /// à quatre cases une pointe (chaque marche regarde sa voisine horaire,
    /// et les quatre prennent la forme extérieure) au lieu d'une arête.
    fn piece_de(&self, rangs: &[u32], w: usize, d: usize, i: usize) -> u8 {
        let (xi, zi) = ((i % w) as i64, (i / w) as i64);
        let r = rangs[i];
        let voisin = |f: usize| {
            let (x, z) = (xi + PAS[f].0, zi + PAS[f].1);
            if x < 0 || z < 0 || x >= w as i64 || z >= d as i64 {
                return None;
            }
            match rangs[z as usize * w + x as usize] {
                DEHORS => None,
                v => Some(v),
            }
        };
        let directions: &[usize] = match self.forme {
            // Un seul pan : tout regarde l'amont, le haut compris — sa marche
            // s'adosse au mur qui le porte.
            FormeToit::Appentis => return oppose(self.orientation.rang()) as u8,
            // La pente ne court que sur un axe : un voisin plus haut le long
            // du faîtage n'est pas un amont, c'est une autre rangée.
            FormeToit::DeuxPans if meme_axe(self.orientation.rang(), 0) => &[0, 2],
            FormeToit::DeuxPans => &[1, 3],
            FormeToit::Croupe => &[0, 1, 2, 3],
        };
        let amont: Vec<usize> = directions
            .iter()
            .copied()
            .filter(|&f| voisin(f).is_some_and(|v| v > r))
            .collect();
        let aval: Vec<usize> = directions
            .iter()
            .copied()
            .filter(|&f| voisin(f).is_none_or(|v| v < r))
            .collect();
        let tournant = |a: usize, b: usize| if horaire(a) == b { a } else { b };
        match (amont.as_slice(), aval.as_slice()) {
            ([f], _) => *f as u8,
            ([a, b], _) if !meme_axe(*a, *b) => tournant(*a, *b) as u8,
            // Deux amonts OPPOSÉS ne se rencontrent pas : une distance de
            // Tchebychev ne peut pas croître des deux côtés d'une case (son
            // dehors le plus proche serait à la fois à l'est et à l'ouest), et
            // une distance le long d'un axe monte puis descend, sans creux.
            // Une branche totale plutôt qu'une panique, au cas où une forme
            // future aurait d'autres rangs.
            ([premier, ..], _) => *premier as u8,
            ([], [f]) => oppose(*f) as u8,
            ([], [a, b]) if !meme_axe(*a, *b) => oppose(tournant(*a, *b)) as u8,
            _ => FAITAGE,
        }
    }
}

/// **La distance de Tchebychev au dehors**, moins un : 0 sur le bord. Deux
/// passes de masque 3 × 3 suffisent, et elles sont EXACTES pour cette
/// distance (Rosenfeld et Pfaltz) — aucune approximation de chanfrein.
fn tchebychev(rangs: &mut [u32], w: usize, d: usize) {
    const INFINI: u32 = DEHORS - 1;
    for v in rangs.iter_mut() {
        if *v != DEHORS {
            *v = INFINI;
        }
    }
    let lire = |rangs: &[u32], x: i64, z: i64| -> u32 {
        if x < 0 || z < 0 || x >= w as i64 || z >= d as i64 {
            return 0;
        }
        match rangs[z as usize * w + x as usize] {
            DEHORS => 0,
            v => v,
        }
    };
    let avant: [(i64, i64); 4] = [(-1, 0), (-1, -1), (0, -1), (1, -1)];
    let arriere: [(i64, i64); 4] = [(1, 0), (1, 1), (0, 1), (-1, 1)];
    for z in 0..d as i64 {
        for x in 0..w as i64 {
            let i = z as usize * w + x as usize;
            if rangs[i] == DEHORS {
                continue;
            }
            let m = avant
                .iter()
                .map(|&(dx, dz)| lire(rangs, x + dx, z + dz))
                .min()
                .unwrap_or(0);
            rangs[i] = rangs[i].min(m.saturating_add(1));
        }
    }
    for z in (0..d as i64).rev() {
        for x in (0..w as i64).rev() {
            let i = z as usize * w + x as usize;
            if rangs[i] == DEHORS {
                continue;
            }
            let m = arriere
                .iter()
                .map(|&(dx, dz)| lire(rangs, x + dx, z + dz))
                .min()
                .unwrap_or(0);
            rangs[i] = rangs[i].min(m.saturating_add(1));
        }
    }
    for v in rangs.iter_mut() {
        if *v != DEHORS {
            *v -= 1;
        }
    }
}

/// **La distance au bord le long d'UN axe** : `selon_z` pour des pans qui
/// regardent le nord et le sud. Chaque course de colonnes contiguës monte
/// de ses deux bouts vers son milieu.
fn le_long(rangs: &mut [u32], w: usize, d: usize, selon_z: bool) {
    let (lignes, long) = if selon_z { (w, d) } else { (d, w) };
    let indice = |ligne: usize, k: usize| {
        if selon_z {
            k * w + ligne
        } else {
            ligne * w + k
        }
    };
    for ligne in 0..lignes {
        let mut k = 0;
        while k < long {
            if rangs[indice(ligne, k)] == DEHORS {
                k += 1;
                continue;
            }
            let debut = k;
            while k < long && rangs[indice(ligne, k)] != DEHORS {
                k += 1;
            }
            let fin = k - 1;
            for j in debut..=fin {
                rangs[indice(ligne, j)] = (j - debut).min(fin - j) as u32;
            }
        }
    }
}

/// **Un plan** : le rang est la distance au bord BAS de la boîte — celui vers
/// lequel le pan regarde.
fn plan(rangs: &mut [u32], w: usize, d: usize, o: Orientation) {
    for z in 0..d {
        for x in 0..w {
            let i = z * w + x;
            if rangs[i] == DEHORS {
                continue;
            }
            rangs[i] = match o {
                Orientation::Sud => d - 1 - z,
                Orientation::Nord => z,
                Orientation::Est => w - 1 - x,
                Orientation::Ouest => x,
            } as u32;
        }
    }
}

impl Toiture {
    fn indice(&self, x: i64, z: i64) -> Option<usize> {
        let (xi, zi) = (x - self.x0, z - self.z0);
        if xi < 0 || zi < 0 || xi >= self.w as i64 || zi >= self.d as i64 {
            return None;
        }
        let i = zi as usize * self.w + xi as usize;
        (self.rangs[i] != DEHORS).then_some(i)
    }

    /// La case de la pièce d'une colonne, si elle est dans le monde.
    fn hauteur(&self, i: usize) -> Option<i32> {
        let y = self.bas + self.rangs[i] as i64;
        (self.min_y as i64..=self.max_y as i64)
            .contains(&y)
            .then_some(y as i32)
    }

    /// Le `facing` de l'escalier du toit qui occupe EXACTEMENT cette case.
    fn escalier_en(&self, x: i64, y: i32, z: i64) -> Option<usize> {
        let i = self.indice(x, z)?;
        let f = self.pieces[i];
        (f != FAITAGE && self.hauteur(i) == Some(y)).then_some(f as usize)
    }

    /// **La forme d'une marche, par la règle du jeu**
    /// (`StairBlock.getStairsShape`), sur les seuls escaliers du toit — tous
    /// en moitié basse : devant, un escalier perpendiculaire fait une marche
    /// EXTÉRIEURE ; sinon derrière, une marche INTÉRIEURE ; sinon droite.
    /// `peut` est le `canTakeShape` du jeu : la forme ne se prend pas si le
    /// voisin de ce côté est un escalier tourné comme celui-ci.
    fn marche(&self, x: i64, y: i32, z: i64, f: usize) -> Marche {
        let (dx, dz) = PAS[f];
        let peut = |cote: usize| self.escalier_en(x + PAS[cote].0, y, z + PAS[cote].1) != Some(f);
        if let Some(d1) = self.escalier_en(x + dx, y, z + dz) {
            if !meme_axe(d1, f) && peut(oppose(d1)) {
                return if d1 == antihoraire(f) {
                    Marche::ExterieureGauche
                } else {
                    Marche::ExterieureDroite
                };
            }
        }
        if let Some(d2) = self.escalier_en(x - dx, y, z - dz) {
            if !meme_axe(d2, f) && peut(d2) {
                return if d2 == antihoraire(f) {
                    Marche::InterieureGauche
                } else {
                    Marche::InterieureDroite
                };
            }
        }
        Marche::Droite
    }

    fn piece_en(&self, i: usize) -> Option<(BlockPos, Piece)> {
        let y = self.hauteur(i)?;
        let (x, z) = (self.x0 + (i % self.w) as i64, self.z0 + (i / self.w) as i64);
        let p = BlockPos::new(x as i32, y, z as i32);
        let piece = match self.pieces[i] {
            FAITAGE => Piece::Faitage,
            f => Piece::Escalier {
                facing: f,
                marche: self.marche(x, y, z, f as usize),
            },
        };
        Some((p, piece))
    }

    /// Toutes les pièces, une par colonne, triées par `(z, x)`.
    pub fn pieces(&self) -> impl Iterator<Item = (BlockPos, Piece)> + '_ {
        (0..self.rangs.len()).filter_map(|i| {
            if self.rangs[i] == DEHORS {
                None
            } else {
                self.piece_en(i)
            }
        })
    }

    /// Les colonnes de pignon : `(z, x, y0, y1)`, bornes incluses, triées.
    pub fn pignons(&self) -> &[(i32, i32, i32, i32)] {
        &self.pignons
    }

    /// **Les pignons** : sous la pièce de chaque colonne du CONTOUR de
    /// l'emprise — pas du débord, qui reste en l'air —, de `base` jusqu'à la
    /// case d'en dessous. Sur un toit à deux pans, ce sont les deux
    /// triangles des bouts ; en appentis, le mur haut aussi ; à croupe, rien,
    /// tout le contour étant au pied des pans.
    fn pignons_sous(&self, points: &[[i32; 2]], base: i32) -> Vec<(i32, i32, i32, i32)> {
        let mut v = Vec::new();
        for (a, b) in trace::segments(points, true) {
            for [x, z] in trace::ligne_sol(a, b) {
                let Some(i) = self.indice(x as i64, z as i64) else {
                    continue;
                };
                let haut = (self.bas + self.rangs[i] as i64 - 1).min(self.max_y as i64);
                let bas = (base as i64).max(self.min_y as i64);
                if bas <= haut {
                    v.push((z, x, bas as i32, haut as i32));
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn est_vide(&self) -> bool {
        self.cases() == 0
    }

    /// Le nombre exact de cases : une pièce par colonne, et les pignons.
    pub fn cases(&self) -> u64 {
        let pieces = (0..self.rangs.len())
            .filter(|&i| self.rangs[i] != DEHORS && self.hauteur(i).is_some())
            .count() as u64;
        let pignons: u64 = self
            .pignons
            .iter()
            .map(|&(_, _, a, b)| (b as i64 - a as i64 + 1) as u64)
            .sum();
        pieces + pignons
    }

    /// **La case est-elle au toit ?** Sans rien construire : la colonne dit
    /// sa pièce, et un pignon se trouve par dichotomie.
    pub fn contient(&self, p: BlockPos) -> bool {
        if let Some(i) = self.indice(p.x as i64, p.z as i64) {
            if self.hauteur(i) == Some(p.y) {
                return true;
            }
        }
        let k = self
            .pignons
            .partition_point(|&(z, x, _, _)| (z, x) < (p.z, p.x));
        self.pignons
            .get(k)
            .is_some_and(|&(z, x, a, b)| (z, x) == (p.z, p.x) && (a..=b).contains(&p.y))
    }

    /// La boîte englobante de tout ce que le toit pose, ou `None`.
    pub fn bornes(&self) -> Option<BBox> {
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        let mut etendre = |x: i32, y0: i32, y1: i32, z: i32| {
            lo = [lo[0].min(x), lo[1].min(y0), lo[2].min(z)];
            hi = [hi[0].max(x), hi[1].max(y1), hi[2].max(z)];
        };
        for i in 0..self.rangs.len() {
            if self.rangs[i] == DEHORS {
                continue;
            }
            if let Some(y) = self.hauteur(i) {
                let (x, z) = (self.x0 + (i % self.w) as i64, self.z0 + (i / self.w) as i64);
                etendre(x as i32, y, y, z as i32);
            }
        }
        for &(z, x, a, b) in &self.pignons {
            etendre(x, a, b, z);
        }
        (lo[0] <= hi[0]).then(|| {
            BBox::new(
                BlockPos::new(lo[0], lo[1], lo[2]),
                BlockPos::new(hi[0], hi[1], hi[2]),
            )
        })
    }

    /// **Ce que l'ensemble du toit coûtera, au plus** — une borne SUPÉRIEURE,
    /// sans le construire : par colonne de sections, tous les étages entre la
    /// plus basse et la plus haute case qu'elle porte. Un pan monte de seize
    /// cases au plus sur seize colonnes : la borne est serrée.
    pub fn octets(&self) -> u64 {
        if self.rangs.is_empty() {
            return 0;
        }
        let sx0 = self.x0 >> 4;
        let sz0 = self.z0 >> 4;
        let ws = ((self.x0 + self.w as i64 - 1) >> 4) - sx0 + 1;
        let ds = ((self.z0 + self.d as i64 - 1) >> 4) - sz0 + 1;
        let mut etendue = vec![(i32::MAX, i32::MIN); (ws * ds) as usize];
        let mut noter = |x: i64, z: i64, y0: i32, y1: i32| {
            let k = (((z >> 4) - sz0) * ws + ((x >> 4) - sx0)) as usize;
            let e = &mut etendue[k];
            *e = (e.0.min(y0), e.1.max(y1));
        };
        for i in 0..self.rangs.len() {
            if self.rangs[i] == DEHORS {
                continue;
            }
            if let Some(y) = self.hauteur(i) {
                noter(
                    self.x0 + (i % self.w) as i64,
                    self.z0 + (i / self.w) as i64,
                    y,
                    y,
                );
            }
        }
        for &(z, x, a, b) in &self.pignons {
            noter(x as i64, z as i64, a, b);
        }
        let sections: u64 = etendue
            .iter()
            .filter(|e| e.0 <= e.1)
            .map(|&(a, b)| ((b >> 4) as i64 - (a >> 4) as i64 + 1) as u64)
            .sum();
        sections.saturating_mul(OCTETS_PAR_SECTION as u64)
    }
}
