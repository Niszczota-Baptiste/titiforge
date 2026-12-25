//! Le BRUIT : des blocs tirés par un champ de bruit — le *Noise Painter*
//! d'Axiom.
//!
//! **Un dégradé dont la position vient d'un CHAMP.** Le dégradé tire ses
//! blocs selon la distance au départ ; le bruit, selon la valeur d'un champ
//! continu en chaque case — le Perlin, ses veines, des cellules, leurs
//! fissures, ou du bruit blanc. Le reste est le MÊME : des bandes dont la
//! largeur est le poids, le même passage (net, linéaire, doux), et le même
//! code (`degrade.rs`, par [`Degrade::rampe`]). Deux implémentations d'une
//! même règle finissent par diverger ; il n'y en a qu'une.
//!
//! **Égalisé.** Les valeurs d'un champ ne sont pas uniformes : un Perlin se
//! masse autour de zéro, des fissures près du fond. Couper aux largeurs
//! telles quelles donnerait à « 1 de mousse pour 9 de pierre » une part que
//! personne ne saurait dire. Le champ passe donc par sa RÉPARTITION, mesurée
//! une fois à la construction sur 32 768 cases tirées au hasard : sa valeur
//! devient un RANG, uniforme de 0 à 1, et un bloc de largeur 1 sur 10 couvre
//! un dixième des cases — exactement en « net ». C'est ce que montrent les
//! deux courbes de la fiche d'Axiom (répartition cumulée, densité), et c'est
//! ce qui rend un réglage transportable d'un genre de bruit à l'autre.
//!
//! **Les valeurs égales se départagent au hasard.** À petite échelle, un
//! champ ne prend qu'une poignée de valeurs : à l'échelle 1, le Perlin tombe
//! toujours au centre des cases du réseau, et n'en a que dix-sept. Donner
//! tout un plateau au même bloc ferait mentir les parts — un bloc demandé à
//! 10 % en couvrirait 30. Les cases d'un plateau se répartissent donc sur
//! toute sa plage de rangs, hachées sur leur position : deux valeurs égales
//! n'ont pas d'ordre à respecter, et l'ordre des autres reste intact.
//!
//! **Des flottants, mais exacts.** Le champ n'emploie que + − × ÷ √ et
//! `floor` — les opérations que l'IEEE 754 arrondit EXACTEMENT, et que Rust
//! ne fusionne jamais en FMA sans qu'on le lui demande : un bruit se rejoue
//! au bit près sur toute machine. Aucune fonction de bibliothèque (`sin`,
//! `exp`, `powf`), dont l'arrondi change d'un système à l'autre ; une
//! puissance se calcule par multiplications répétées. Un test fige quelques
//! valeurs : réordonner une addition changerait les arrondis, donc des
//! blocs, sans que rien d'autre ne le dise.
//!
//! **Haché sur la position** (invariant n° 5) : gradients et germes se
//! tirent par `hash3` sur les nœuds du réseau, avec un sel par octave. Pas
//! de table de permutation, donc pas de période — le Perlin d'origine se
//! répète tous les 256 nœuds, ce qui se VOIT sur un terrain de Minecraft.

use std::fmt;
use std::sync::Arc;

use tf_anvil::StateId;

use crate::degrade::{Degrade, Passage, Refus, TirageDegrade, RAMPE};
use crate::hash::hash3;

/// Le genre d'un champ de bruit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GenreBruit {
    /// Le bruit de gradient de Ken Perlin (2002) : des taches douces, sans
    /// direction privilégiée — le *Simplex* d'Axiom en est un cousin.
    Perlin,
    /// Là où le Perlin s'annule : des lignes sinueuses, les veines d'un
    /// marbre. La valeur est |Perlin|, donc le PREMIER bloc les dessine.
    Veines,
    /// La distance au germe le plus proche (Worley, F1) : des cellules
    /// rondes, le premier bloc en leur cœur.
    Cellules,
    /// L'écart entre les deux germes les plus proches (F2 − F1) : nul sur la
    /// frontière entre deux cellules — des fissures, des dalles, le premier
    /// bloc dans les joints.
    Fissures,
    /// Une valeur par case du réseau, sans lien avec ses voisines : du grain
    /// à l'échelle 1, une mosaïque de cubes au-delà.
    Blanc,
}

impl GenreBruit {
    pub const TOUS: [GenreBruit; 5] = [
        GenreBruit::Perlin,
        GenreBruit::Veines,
        GenreBruit::Cellules,
        GenreBruit::Fissures,
        GenreBruit::Blanc,
    ];

    /// Le mot qu'on tape et qu'on lit — celui du catalogue.
    pub const fn nom(self) -> &'static str {
        match self {
            GenreBruit::Perlin => "perlin",
            GenreBruit::Veines => "veines",
            GenreBruit::Cellules => "cellules",
            GenreBruit::Fissures => "fissures",
            GenreBruit::Blanc => "blanc",
        }
    }

    pub fn depuis_nom(nom: &str) -> Option<GenreBruit> {
        GenreBruit::TOUS.into_iter().find(|g| g.nom() == nom)
    }

    /// Ce que dessine le PREMIER bloc de la liste. L'ordre des blocs ne se
    /// devine pas d'un genre à l'autre : la fiche le dit.
    pub const fn premier_bloc(self) -> &'static str {
        match self {
            GenreBruit::Perlin => "le premier bloc tient les creux du bruit, le dernier ses crêtes",
            GenreBruit::Veines => "le premier bloc dessine les veines",
            GenreBruit::Cellules => "le premier bloc tient le cœur des cellules",
            GenreBruit::Fissures => "le premier bloc dessine les fissures",
            GenreBruit::Blanc => "chaque bloc tombe au hasard, à sa part",
        }
    }

    /// Le genre pose-t-il des GERMES, dont le désordre se règle ?
    pub const fn a_des_germes(self) -> bool {
        matches!(self, GenreBruit::Cellules | GenreBruit::Fissures)
    }
}

/// **Les plafonds d'un champ.** Ils tiennent les coordonnées du réseau dans
/// la précision d'un `f64` aux confins d'un monde, et la mesure de la
/// répartition sous quelques dizaines de millisecondes.
pub const ECHELLE_MAX: u32 = 4096;
/// En % de la largeur d'un motif.
pub const ETIREMENT_MAX: u32 = 1000;
pub const OCTAVES_MAX: u32 = 8;
/// La fréquence d'une octave à la suivante, en %.
pub const LACUNARITE_MIN: u32 = 100;
pub const LACUNARITE_MAX: u32 = 400;
/// L'amplitude d'une octave à la suivante, en %.
pub const GAIN_MAX: u32 = 100;
/// Le désordre des germes, en %.
pub const DESORDRE_MAX: u32 = 100;
/// Le plus grand numéro de motif. Assez pour ne jamais en manquer, assez
/// court pour se lire et se retaper.
pub const VARIANTE_MAX: u32 = 9_999;

/// Combien de cases on tire pour mesurer la répartition d'un champ.
const ECHANTILLONS: usize = 1 << 15;
/// Combien d'intervalles dans la répartition gardée : `QUANTILES + 1`
/// valeurs, de la plus basse à la plus haute.
pub const QUANTILES: usize = 1 << 10;

/// Le sel du champ : « bruitchp » en ASCII. **FIGÉ**, comme `hash3` — le
/// changer changerait tous les bruits déjà posés, sans que rien ne le dise.
const SEL_CHAMP: u64 = 0x6272_7569_7463_6870;
/// D'une octave à la suivante, le sel avance du nombre d'or sur 64 bits.
const PAS_DE_SEL: u64 = 0x9E37_79B9_7F4A_7C15;
/// D'un motif au suivant, le sel de chaque octave change de ce multiple —
/// impair, sans rien de commun avec le pas des octaves. Le motif 0 ne
/// change RIEN : c'est le champ d'avant que le motif existe. **FIGÉ**.
const PAS_DE_VARIANTE: u64 = 0xD6E8_FEB8_6659_FD93;
/// Le sel du tramage : « bruittrm ». Pas celui du dégradé : un dégradé et
/// un bruit de la même graine ne doivent pas tramer les mêmes cases.
const SEL_TRAME: u64 = 0x6272_7569_7474_726d;
/// Le sel du départage des valeurs ÉGALES : « bruitegl ». **FIGÉ**.
const SEL_EGALITE: u64 = 0x6272_7569_7465_676c;
/// Le sel des cases où l'on mesure la répartition : « repartit ».
const SEL_REPARTITION: u64 = 0x7265_7061_7274_6974;
/// La graine du champ qu'on mesure. La répartition d'un champ ne dépend pas
/// de sa graine — c'est le même champ, ailleurs —, donc on la mesure une
/// fois pour toutes les graines : le même réglage coupe aux mêmes seuils.
const GRAINE_REPARTITION: u64 = 0;
/// Le décalage d'une octave à la suivante, en nœuds du réseau. Sans lui, à
/// 200 %, les nœuds d'une octave tombent sur ceux de la suivante, où le
/// Perlin s'annule : au centre des cases de l'échelle 1, toutes les octaves
/// après la première vaudraient EXACTEMENT zéro.
const DECALAGE: [f64; 3] = [
    0.618_033_988_749_894_9,
    0.754_877_666_246_692_7,
    0.569_840_290_998_053_2,
];

/// **Un champ de bruit décrit** : son genre et la taille de ses motifs.
/// Des entiers, pour qu'un réglage se compare, se range et se rejoue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Champ {
    pub genre: GenreBruit,
    /// La largeur d'un motif, en blocs : l'écart entre deux nœuds du réseau.
    pub echelle: u32,
    /// Sa hauteur, en % de sa largeur. **0 : à plat** — le même bruit sur
    /// toute la hauteur, qui peint un sol comme une carte et un mur en
    /// bandes verticales.
    pub etirement: u32,
    /// Combien de couches de bruit s'additionnent, chacune plus fine.
    pub octaves: u32,
    /// La fréquence d'une octave à la suivante, en % (200 : le double).
    pub lacunarite: u32,
    /// L'amplitude d'une octave à la suivante, en % (50 : la moitié).
    pub gain: u32,
    /// Le désordre des germes, en % : 0 les pose au centre de leur case du
    /// réseau — une grille —, 100 n'importe où dedans.
    pub desordre: u32,
    /// **Le numéro du motif** : un autre numéro, un autre tirage du même
    /// champ — mêmes taille, mêmes parts —, sans toucher à la graine du
    /// projet, que les autres opérations partagent. C'est un paramètre de
    /// l'opération : il part au journal et se rejoue.
    pub variante: u32,
}

impl Default for Champ {
    fn default() -> Champ {
        Champ {
            genre: GenreBruit::Perlin,
            echelle: 16,
            etirement: 100,
            octaves: 1,
            lacunarite: 200,
            gain: 50,
            desordre: 100,
            variante: 0,
        }
    }
}

impl Champ {
    /// Ce qui empêche ce champ d'exister, nommé par le paramètre du
    /// catalogue — pour que l'interface désigne le bon champ.
    pub fn verifier(&self) -> Result<(), Refus> {
        let refus = |champ: &'static str, raison: String| Err(Refus { champ, raison });
        if !(1..=ECHELLE_MAX).contains(&self.echelle) {
            return refus(
                "echelle",
                format!(
                    "une échelle de {} : un motif fait de 1 à {ECHELLE_MAX} blocs",
                    self.echelle
                ),
            );
        }
        if self.etirement > ETIREMENT_MAX {
            return refus(
                "etirement",
                format!(
                    "un étirement de {} % : de 0 (à plat) à {ETIREMENT_MAX} %",
                    self.etirement
                ),
            );
        }
        if !(1..=OCTAVES_MAX).contains(&self.octaves) {
            return refus(
                "octaves",
                format!("{} octaves : de 1 à {OCTAVES_MAX}", self.octaves),
            );
        }
        if !(LACUNARITE_MIN..=LACUNARITE_MAX).contains(&self.lacunarite) {
            return refus(
                "lacunarite",
                format!(
                    "{} % : la fréquence d'une octave à la suivante va de {LACUNARITE_MIN} \
                     à {LACUNARITE_MAX} %",
                    self.lacunarite
                ),
            );
        }
        if self.gain > GAIN_MAX {
            return refus(
                "gain",
                format!(
                    "{} % : l'amplitude d'une octave à la suivante va de 0 à {GAIN_MAX} %",
                    self.gain
                ),
            );
        }
        if self.desordre > DESORDRE_MAX {
            return refus(
                "desordre",
                format!(
                    "{} % : le désordre des germes va de 0 à {DESORDRE_MAX} %",
                    self.desordre
                ),
            );
        }
        if self.variante > VARIANTE_MAX {
            return refus(
                "variante",
                format!(
                    "le motif n° {} : les motifs vont de 0 à {VARIANTE_MAX}",
                    self.variante
                ),
            );
        }
        Ok(())
    }

    /// À plat : le même bruit sur toute la hauteur.
    pub fn a_plat(&self) -> bool {
        self.etirement == 0
    }
}

/// **Un bruit décrit** : des bandes, un champ, un passage. Il ne se fabrique
/// que par [`Bruit::nouveau`], qui refuse ce qui ne se compilerait pas — et
/// qui MESURE la répartition du champ, une fois, pour toutes les sections
/// qui le compileront.
#[derive(Clone)]
pub struct Bruit {
    rampe: Degrade,
    champ: Champ,
    /// La répartition mesurée du champ, et son index. Une fonction du champ
    /// seul : deux bruits égaux ont la même, et la comparer serait redire
    /// le champ.
    repartition: Arc<Repartition>,
}

impl PartialEq for Bruit {
    fn eq(&self, autre: &Bruit) -> bool {
        self.rampe == autre.rampe && self.champ == autre.champ
    }
}
impl Eq for Bruit {}

impl fmt::Debug for Bruit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bruit")
            .field("bandes", &self.bandes())
            .field("champ", &self.champ)
            .field("passage", &self.passage())
            .finish_non_exhaustive()
    }
}

impl Bruit {
    /// Un bruit, ou ce qui l'en empêche. Les bandes de largeur nulle sont
    /// retirées, comme celles d'un dégradé.
    pub fn nouveau(
        bandes: Vec<(u32, StateId)>,
        champ: Champ,
        passage: Passage,
    ) -> Result<Bruit, Refus> {
        champ.verifier()?;
        let rampe = Degrade::rampe(bandes, passage)?;
        let repartition = mesurer(&ChampCompile::de(&champ));
        Ok(Bruit {
            rampe,
            champ,
            repartition,
        })
    }

    pub fn bandes(&self) -> &[(u32, StateId)] {
        self.rampe.bandes()
    }
    pub fn champ(&self) -> Champ {
        self.champ
    }
    pub fn passage(&self) -> Passage {
        self.rampe.passage()
    }
    /// La répartition mesurée du champ : `QUANTILES + 1` valeurs croissantes,
    /// la plus basse puis chaque millième (à peu près) jusqu'à la plus haute.
    pub fn repartition(&self) -> &[f64] {
        &self.repartition.quantiles
    }

    /// **Le bruit COMPILÉ** : ce que la boucle de l'étage bloc interroge. Il
    /// ne remesure rien — la répartition est PARTAGÉE, pas recopiée : une
    /// région compile le motif une fois par section.
    pub fn compiler(&self) -> TirageBruit {
        TirageBruit {
            rampe: self.rampe.compiler(),
            champ: ChampCompile::de(&self.champ),
            description: self.champ,
            repartition: Arc::clone(&self.repartition),
        }
    }
}

/// **Un bruit compilé.**
#[derive(Clone)]
pub struct TirageBruit {
    rampe: TirageDegrade,
    champ: ChampCompile,
    description: Champ,
    repartition: Arc<Repartition>,
}

impl PartialEq for TirageBruit {
    fn eq(&self, autre: &TirageBruit) -> bool {
        self.rampe == autre.rampe && self.description == autre.description
    }
}
impl Eq for TirageBruit {}

impl fmt::Debug for TirageBruit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TirageBruit")
            .field("rampe", &self.rampe)
            .field("champ", &self.description)
            .finish_non_exhaustive()
    }
}

impl TirageBruit {
    /// Le nombre de bandes — donc d'états que le motif peut poser.
    pub fn bandes(&self) -> usize {
        self.rampe.bandes()
    }

    /// La valeur BRUTE du champ en (x, y, z), avant égalisation.
    pub fn valeur(&self, x: i32, y: i32, z: i32, seed: u64) -> f64 {
        self.champ.valeur(x, y, z, seed)
    }

    /// **Le RANG de la case dans la répartition du champ**, de 0 à
    /// [`RAMPE`] − 1 : la position que lisent les bandes. Une valeur que la
    /// répartition partage avec d'autres se départage par la position — sans
    /// la hauteur quand le champ est à plat, puisque lui non plus ne la lit
    /// pas : une colonne reste d'un seul bloc.
    pub fn niveau(&self, x: i32, y: i32, z: i32, seed: u64) -> i32 {
        let v = self.champ.valeur(x, y, z, seed);
        let y = if self.champ.plat { 0 } else { y };
        egaliser(&self.repartition, v, || {
            (hash3(x, y, z, seed ^ SEL_EGALITE) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
        })
    }

    /// **Lequel des blocs tombe en (x, y, z)** — par son rang dans la liste.
    /// `None` : un bruit sans bande, qui ne touche à rien.
    ///
    /// **Cette règle est FIGÉE**, comme celle du mélange : un bruit posé
    /// avec une graine doit se rejouer à l'identique.
    #[inline]
    pub fn indice(&self, x: i32, y: i32, z: i32, seed: u64) -> Option<usize> {
        if self.rampe.bandes() == 0 {
            return None;
        }
        let u = self.niveau(x, y, z, seed);
        self.rampe.indice_le_long(u, [x, y, z], seed ^ SEL_TRAME)
    }

    /// La bande que la case verrait sans tramage — pour un aperçu.
    pub fn bande_nette(&self, x: i32, y: i32, z: i32, seed: u64) -> Option<usize> {
        self.rampe.bande_nette(self.niveau(x, y, z, seed), 0, 0)
    }

    /// La part du rang où commence chaque bande, de 0 à 1 : sa PART des
    /// cases, en « net ». Le premier vaut 0.
    pub fn debuts_de_bande(&self) -> Vec<f32> {
        self.rampe.debuts_de_bande()
    }
}

/// **La valeur rendue à son RANG** : où elle tombe dans la répartition
/// mesurée, interpolée entre deux quantiles voisins, puis portée sur la
/// rampe. La répartition est la ligne brisée qui passe par chaque quantile ;
/// une valeur que plusieurs quantiles partagent — un champ à valeurs
/// discrètes, comme le Perlin au centre des cases de l'échelle 1 — y est une
/// MARCHE, et ses cases se répartissent sur toute la hauteur de la marche
/// par `alea`, dans [0, 1[. Les mettre toutes en haut — ou toutes au milieu
/// — donnerait le plateau entier au même bloc.
fn egaliser(r: &Repartition, v: f64, alea: impl FnOnce() -> f64) -> i32 {
    let t = &r.quantiles[..];
    let k = t.len() - 1;
    let bas = r.rang(v);
    let q = if bas < t.len() && t[bas] == v {
        let haut = bas + t[bas..].partition_point(|&a| a <= v);
        // La marche va du rang `bas` au rang `haut − 1` ; un seul quantile
        // égal n'en est pas une, c'est un point de la ligne brisée.
        let marche = (haut - 1 - bas) as f64;
        if marche > 0.0 {
            bas as f64 + alea() * marche
        } else {
            bas as f64
        }
    } else if bas == 0 {
        0.0
    } else if bas == t.len() {
        k as f64
    } else {
        // t[bas − 1] < v < t[bas] : la fraction est dans ]0, 1[.
        let (a, b) = (t[bas - 1], t[bas]);
        (bas - 1) as f64 + (v - a) / (b - a)
    };
    // `q` n'est jamais négatif — un rang, plus une fraction de [0, 1[ —, donc
    // seul le HAUT se borne : au dernier quantile et au-delà, `q` vaut `k`,
    // et la rampe s'arrête un cran plus tôt.
    let u = (q * (RAMPE as f64 / k as f64)) as i64;
    u.min(RAMPE as i64 - 1) as i32
}

/// Le nombre de SEAUX de l'index d'une répartition : quatre par quantile,
/// donc rarement plus d'un quantile par seau, même là où un Perlin les
/// tasse. 8 Ko de rangs, à côté des 8 Ko de quantiles.
const SEAUX: usize = 1 << 12;

/// **La répartition mesurée d'un champ, et son INDEX.**
///
/// Le rang d'une valeur se cherchait par dichotomie sur les 1 025
/// quantiles : onze lectures dont chacune attend la précédente — 24 ns par
/// bloc mesurés (`couts_bruit`), plus que le champ blanc lui-même. L'index
/// pose une grille régulière sur [t₀, t_k] et retient, pour chaque bord de
/// seau, le rang du premier quantile qui n'est pas dessous. La recherche
/// part de là, et une marche d'un ou deux pas la TERMINE — exactement,
/// quel que soit l'arrondi qui a choisi le seau : elle s'arrête sur la
/// définition même du rang, tout ce qui précède sous la valeur et rien de
/// ce qui suit. Le rang est donc celui de la dichotomie au bit près, et un
/// test les croise ; l'index ne dit que par où commencer.
struct Repartition {
    /// `QUANTILES + 1` valeurs croissantes du champ.
    quantiles: Box<[f64]>,
    /// `SEAUX + 1` rangs croissants : celui du premier quantile qui n'est
    /// pas sous le bord du seau.
    seaux: Box<[u16]>,
    /// La plus basse valeur mesurée : le bord du premier seau.
    bas: f64,
    /// Les seaux par unité de valeur — 0 pour un champ constant, dont tout
    /// tombe dans le premier.
    par_unite: f64,
}

impl Repartition {
    fn nouvelle(quantiles: Vec<f64>) -> Repartition {
        let bas = quantiles[0];
        let haut = quantiles[quantiles.len() - 1];
        let par_unite = if haut > bas {
            SEAUX as f64 / (haut - bas)
        } else {
            0.0
        };
        let mut seaux = Vec::with_capacity(SEAUX + 1);
        let mut rang = 0usize;
        for s in 0..=SEAUX {
            let bord = if par_unite > 0.0 {
                bas + s as f64 / par_unite
            } else {
                bas
            };
            while rang < quantiles.len() && quantiles[rang] < bord {
                rang += 1;
            }
            seaux.push(u16::try_from(rang).expect("1 025 quantiles tiennent sur 16 bits"));
        }
        Repartition {
            quantiles: quantiles.into_boxed_slice(),
            seaux: seaux.into_boxed_slice(),
            bas,
            par_unite,
        }
    }

    /// **D'où la marche part** : le rang retenu au bord du seau de `v`.
    /// Une valeur sous le premier seau — ou `NaN` — tombe dans le premier,
    /// sans test : `as` SATURE un flottant négatif ou `NaN` à 0, et un
    /// infini au plafond, que `min` ramène au dernier bord.
    #[inline]
    fn depart(&self, v: f64) -> usize {
        let s = (v - self.bas) * self.par_unite;
        self.seaux[(s as usize).min(SEAUX)] as usize
    }

    /// **Le rang du premier quantile qui n'est pas sous `v`** — ce que
    /// rendrait `quantiles.partition_point(|&a| a < v)`.
    #[inline]
    fn rang(&self, v: f64) -> usize {
        let t = &self.quantiles[..];
        let mut r = self.depart(v);
        // L'arrondi a pu désigner le seau d'à côté : la marche finit le
        // travail dans un sens ou dans l'autre, jamais dans les deux.
        while r > 0 && t[r - 1] >= v {
            r -= 1;
        }
        while r < t.len() && t[r] < v {
            r += 1;
        }
        r
    }
}

/// **La répartition d'un champ, MESURÉE** : sa valeur en `ECHANTILLONS`
/// cases tirées sur un cube de deux millions de blocs de côté — assez loin
/// les unes des autres pour être indépendantes à toute échelle permise —,
/// triée, et réduite à ses quantiles.
fn mesurer(champ: &ChampCompile) -> Arc<Repartition> {
    const MASQUE: u64 = (1 << 21) - 1;
    let mut v: Vec<f64> = (0..ECHANTILLONS as i32)
        .map(|i| {
            let h = hash3(i, 0, 0, SEL_REPARTITION);
            let x = (h >> 43) as i32 - (1 << 20);
            let y = ((h >> 22) & MASQUE) as i32 - (1 << 20);
            let z = ((h >> 1) & MASQUE) as i32 - (1 << 20);
            champ.valeur(x, y, z, GRAINE_REPARTITION)
        })
        .collect();
    v.sort_by(f64::total_cmp);
    Arc::new(Repartition::nouvelle(
        (0..=QUANTILES)
            .map(|j| v[j * (ECHANTILLONS - 1) / QUANTILES])
            .collect(),
    ))
}

/// Une octave compilée.
#[derive(Debug, Clone)]
struct Octave {
    frequence: f64,
    amplitude: f64,
    decalage: [f64; 3],
    sel: u64,
}

/// Un champ compilé : ses facteurs, calculés une fois.
#[derive(Debug, Clone)]
struct ChampCompile {
    genre: GenreBruit,
    plat: bool,
    /// 1 / échelle : la coordonnée d'une case dans le réseau, en largeur.
    inv_h: f64,
    /// La même chose en hauteur, étirement compris ; inutile à plat.
    inv_v: f64,
    desordre: f64,
    octaves: Vec<Octave>,
}

impl ChampCompile {
    fn de(c: &Champ) -> ChampCompile {
        let s = c.echelle as f64;
        let lacunarite = c.lacunarite as f64 / 100.0;
        let gain = c.gain as f64 / 100.0;
        let (mut frequence, mut amplitude) = (1.0, 1.0);
        let mut octaves = Vec::with_capacity(c.octaves as usize);
        for k in 0..c.octaves {
            let kf = k as f64;
            octaves.push(Octave {
                frequence,
                amplitude,
                decalage: [kf * DECALAGE[0], kf * DECALAGE[1], kf * DECALAGE[2]],
                sel: SEL_CHAMP.wrapping_add((k as u64).wrapping_mul(PAS_DE_SEL))
                    ^ (c.variante as u64).wrapping_mul(PAS_DE_VARIANTE),
            });
            frequence *= lacunarite;
            amplitude *= gain;
        }
        ChampCompile {
            genre: c.genre,
            plat: c.a_plat(),
            inv_h: 1.0 / s,
            inv_v: if c.a_plat() {
                0.0
            } else {
                100.0 / (s * c.etirement as f64)
            },
            desordre: c.desordre as f64 / 100.0,
            octaves,
        }
    }

    /// **La valeur du champ en (x, y, z)** : la somme des octaves, prises au
    /// CENTRE de la case — `(x + ½) / échelle` ne tombe jamais sur un nœud
    /// du réseau pour une échelle entière, et le Perlin y vaudrait zéro.
    #[inline]
    fn valeur(&self, x: i32, y: i32, z: i32, seed: u64) -> f64 {
        let px = (x as f64 + 0.5) * self.inv_h;
        let py = (y as f64 + 0.5) * self.inv_v;
        let pz = (z as f64 + 0.5) * self.inv_h;
        let mut somme = 0.0;
        for o in &self.octaves {
            let q = [
                px * o.frequence + o.decalage[0],
                py * o.frequence + o.decalage[1],
                pz * o.frequence + o.decalage[2],
            ];
            let g = seed ^ o.sel;
            let v = if self.plat {
                let q = [q[0], q[2]];
                match self.genre {
                    GenreBruit::Perlin | GenreBruit::Veines => perlin2(q, g),
                    GenreBruit::Cellules => germes2(q, g, self.desordre).0,
                    GenreBruit::Fissures => {
                        let (f1, f2) = germes2(q, g, self.desordre);
                        f2 - f1
                    }
                    GenreBruit::Blanc => blanc2(q, g),
                }
            } else {
                match self.genre {
                    GenreBruit::Perlin | GenreBruit::Veines => perlin3(q, g),
                    GenreBruit::Cellules => germes3(q, g, self.desordre).0,
                    GenreBruit::Fissures => {
                        let (f1, f2) = germes3(q, g, self.desordre);
                        f2 - f1
                    }
                    GenreBruit::Blanc => blanc3(q, g),
                }
            };
            somme += o.amplitude * v;
        }
        if self.genre == GenreBruit::Veines {
            somme.abs()
        } else {
            somme
        }
    }
}

// ── les champs ──────────────────────────────────────────────────────────────

/// Les gradients du Perlin de 2002 : les douze ARÊTES du cube, et quatre
/// d'entre elles une seconde fois pour en faire seize — un tirage sur quatre
/// bits, sans modulo ni biais.
const GRADIENTS_3D: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

const R: f64 = std::f64::consts::FRAC_1_SQRT_2;
/// À plat : huit directions UNITAIRES, tous les huitièmes de tour.
const GRADIENTS_2D: [[f64; 2]; 8] = [
    [1.0, 0.0],
    [-1.0, 0.0],
    [0.0, 1.0],
    [0.0, -1.0],
    [R, R],
    [-R, R],
    [R, -R],
    [-R, -R],
];

/// La courbe de raccord du Perlin de 2002 : `6t⁵ − 15t⁴ + 10t³`. Dérivées
/// première et seconde nulles aux deux bouts — pas d'arête au bord des
/// cases du réseau.
#[inline]
fn fondu(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn mi(a: f64, b: f64, t: f64) -> f64 {
    a + t * (b - a)
}

/// Le nœud du réseau, haché. Les coordonnées se replient sur 32 bits : au-
/// delà, un réseau de quatre milliards de nœuds se répète, ce qui ne se voit
/// pas.
#[inline]
fn noeud(i: i64, j: i64, k: i64, graine: u64) -> u64 {
    hash3(i as i32, j as i32, k as i32, graine)
}

/// **Le bruit de gradient de Perlin**, en trois dimensions. Nul sur chaque
/// nœud du réseau ; sa pente en un nœud est le gradient que le hachage y a
/// tiré.
pub fn perlin3(p: [f64; 3], graine: u64) -> f64 {
    let i = [p[0].floor(), p[1].floor(), p[2].floor()];
    let f = [p[0] - i[0], p[1] - i[1], p[2] - i[2]];
    let c = [i[0] as i64, i[1] as i64, i[2] as i64];
    let mut coin = [0.0f64; 8];
    for (k, v) in coin.iter_mut().enumerate() {
        let d = [k & 1, (k >> 1) & 1, (k >> 2) & 1].map(|b| b as i64);
        let h = noeud(c[0] + d[0], c[1] + d[1], c[2] + d[2], graine);
        let g = GRADIENTS_3D[(h >> 60) as usize];
        *v =
            g[0] * (f[0] - d[0] as f64) + g[1] * (f[1] - d[1] as f64) + g[2] * (f[2] - d[2] as f64);
    }
    let u = [fondu(f[0]), fondu(f[1]), fondu(f[2])];
    let y0 = mi(mi(coin[0], coin[1], u[0]), mi(coin[2], coin[3], u[0]), u[1]);
    let y1 = mi(mi(coin[4], coin[5], u[0]), mi(coin[6], coin[7], u[0]), u[1]);
    mi(y0, y1, u[2])
}

/// Le bruit de gradient de Perlin, à plat.
pub fn perlin2(p: [f64; 2], graine: u64) -> f64 {
    let i = [p[0].floor(), p[1].floor()];
    let f = [p[0] - i[0], p[1] - i[1]];
    let c = [i[0] as i64, i[1] as i64];
    let mut coin = [0.0f64; 4];
    for (k, v) in coin.iter_mut().enumerate() {
        let d = [k & 1, (k >> 1) & 1].map(|b| b as i64);
        let h = noeud(c[0] + d[0], c[1] + d[1], 0, graine);
        let g = GRADIENTS_2D[(h >> 61) as usize];
        *v = g[0] * (f[0] - d[0] as f64) + g[1] * (f[1] - d[1] as f64);
    }
    let u = [fondu(f[0]), fondu(f[1])];
    mi(mi(coin[0], coin[1], u[0]), mi(coin[2], coin[3], u[0]), u[1])
}

/// Trois tirages de 21 bits dans un hachage, chacun dans [0, 1[.
#[inline]
fn tirages(h: u64) -> [f64; 3] {
    const MASQUE: u64 = (1 << 21) - 1;
    const PAS: f64 = 1.0 / (1u64 << 21) as f64;
    [
        (h >> 43) as f64 * PAS,
        ((h >> 22) & MASQUE) as f64 * PAS,
        ((h >> 1) & MASQUE) as f64 * PAS,
    ]
}

/// **Les deux germes les plus proches** (Worley) : un germe par case du
/// réseau, au centre décalé de `desordre` × un tirage, et les distances F1
/// ≤ F2 aux deux plus proches parmi les 27 cases voisines. La définition
/// EST ces 27 cases : un germe plus lointain qui serait plus proche — rare
/// au plus grand désordre — ne compte pas, et c'est la même règle partout.
pub fn germes3(p: [f64; 3], graine: u64, desordre: f64) -> (f64, f64) {
    let c = [
        p[0].floor() as i64,
        p[1].floor() as i64,
        p[2].floor() as i64,
    ];
    let (mut d1, mut d2) = (f64::INFINITY, f64::INFINITY);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                let t = tirages(noeud(n[0], n[1], n[2], graine));
                let e = [
                    n[0] as f64 + 0.5 + desordre * (t[0] - 0.5) - p[0],
                    n[1] as f64 + 0.5 + desordre * (t[1] - 0.5) - p[1],
                    n[2] as f64 + 0.5 + desordre * (t[2] - 0.5) - p[2],
                ];
                let d = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
                if d < d1 {
                    d2 = d1;
                    d1 = d;
                } else if d < d2 {
                    d2 = d;
                }
            }
        }
    }
    (d1.sqrt(), d2.sqrt())
}

/// Les deux germes les plus proches, à plat : neuf cases voisines.
pub fn germes2(p: [f64; 2], graine: u64, desordre: f64) -> (f64, f64) {
    let c = [p[0].floor() as i64, p[1].floor() as i64];
    let (mut d1, mut d2) = (f64::INFINITY, f64::INFINITY);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let n = [c[0] + dx, c[1] + dz];
            let t = tirages(noeud(n[0], n[1], 0, graine));
            let e = [
                n[0] as f64 + 0.5 + desordre * (t[0] - 0.5) - p[0],
                n[1] as f64 + 0.5 + desordre * (t[1] - 0.5) - p[1],
            ];
            let d = e[0] * e[0] + e[1] * e[1];
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1.sqrt(), d2.sqrt())
}

/// Le bruit blanc : une valeur par case du réseau, dans [0, 1[, sur
/// 53 bits — la précision d'un `f64`.
pub fn blanc3(p: [f64; 3], graine: u64) -> f64 {
    let h = noeud(
        p[0].floor() as i64,
        p[1].floor() as i64,
        p[2].floor() as i64,
        graine,
    );
    (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// Le bruit blanc, à plat.
pub fn blanc2(p: [f64; 2], graine: u64) -> f64 {
    let h = noeud(p[0].floor() as i64, p[1].floor() as i64, 0, graine);
    (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une répartition qui malmène l'index : ses valeurs tombent JUSTE
    /// autour des bords de seaux, là où l'arrondi choisit le voisin.
    fn au_ras_des_bords() -> Vec<f64> {
        let (bas, haut) = (0.1f64, 1.3f64);
        let par_unite = SEAUX as f64 / (haut - bas);
        let mut t: Vec<f64> = (0..=QUANTILES)
            .map(|j| {
                let bord = bas + (j * 4) as f64 / par_unite;
                match j % 3 {
                    0 => bord.next_down(),
                    1 => bord,
                    _ => bord.next_up(),
                }
            })
            .collect();
        t[0] = bas;
        t[QUANTILES] = haut;
        t.sort_by(f64::total_cmp);
        t
    }

    /// **L'index rend le rang de la dichotomie, au bit près** — sur des
    /// répartitions faites pour le prendre en défaut (des plateaux, un
    /// point isolé loin des autres, un champ constant, des valeurs au ras
    /// des bords de seaux) et pour des valeurs prises SUR les quantiles,
    /// juste à côté, entre deux, sur les bords de seaux, et hors de la
    /// plage.
    #[test]
    fn l_index_rend_le_rang_de_la_dichotomie() {
        let n = QUANTILES + 1;
        let mut isole: Vec<f64> = (0..n).map(|i| i as f64 * 1e-9).collect();
        isole[n - 1] = 1e6;
        let cas: Vec<Vec<f64>> = vec![
            (0..n).map(|i| i as f64 / QUANTILES as f64).collect(),
            (0..n)
                .map(|i| {
                    let x = i as f64 / QUANTILES as f64 * 2.0 - 1.0;
                    x * x * x
                })
                .collect(),
            (0..n).map(|i| (i / 64) as f64).collect(),
            vec![0.5; n],
            isole,
            au_ras_des_bords(),
        ];
        for t in cas {
            let r = Repartition::nouvelle(t.clone());
            let mut valeurs = Vec::new();
            for &q in &t {
                valeurs.extend([q, q.next_down(), q.next_up()]);
            }
            for w in t.windows(2) {
                valeurs.push(w[0] + (w[1] - w[0]) / 2.0);
            }
            if r.par_unite > 0.0 {
                for s in 0..=SEAUX {
                    let bord = r.bas + s as f64 / r.par_unite;
                    valeurs.extend([bord, bord.next_down(), bord.next_up()]);
                }
            }
            valeurs.extend([
                f64::NEG_INFINITY,
                f64::MIN,
                t[0] - 1.0,
                t[n - 1] + 1.0,
                f64::MAX,
                f64::INFINITY,
                f64::NAN,
            ]);
            for v in valeurs {
                assert_eq!(
                    r.rang(v),
                    t.partition_point(|&a| a < v),
                    "rang de {v:e} dans [{:e}, {:e}]",
                    t[0],
                    t[n - 1]
                );
            }
        }
    }

    /// **Hors des quantiles, le niveau reste sur la rampe** : une valeur au
    /// niveau du plus haut mesuré ou au-delà — une case sur 32 768 en
    /// moyenne — vaut le DERNIER niveau, pas un de plus ; au plus bas et
    /// en dessous, le premier. Aucun test sur des cases tirées n'est sûr
    /// d'en rencontrer une : on les donne.
    #[test]
    fn hors_des_quantiles_le_niveau_reste_sur_la_rampe() {
        let r = Repartition::nouvelle((0..=QUANTILES).map(|i| i as f64).collect());
        let k = QUANTILES as f64;
        for v in [k, k + 0.5, f64::MAX, f64::INFINITY] {
            assert_eq!(egaliser(&r, v, || 0.5), RAMPE - 1, "{v}");
        }
        for v in [0.0, -0.5, f64::MIN, f64::NEG_INFINITY] {
            assert_eq!(egaliser(&r, v, || 0.5), 0, "{v}");
        }
    }

    /// **L'index part de PRÈS** — sur les valeurs mêmes de chaque genre, à
    /// l'échelle la plus fine et à une échelle courante. Exact, le rang
    /// l'est quel que soit le départ : une marche partie de zéro rendrait
    /// le même, en cinq cents pas au lieu d'un quart. L'exactitude ne peut
    /// donc pas voir un index faux ; ce qui le voit, c'est le nombre de
    /// PAS. Mesuré : de 0,17 à 0,32 en moyenne selon le genre, 2 au pire.
    #[test]
    fn la_marche_part_de_pres() {
        const N: i32 = 20_000;
        for genre in GenreBruit::TOUS {
            for echelle in [1, 16] {
                let c = ChampCompile::de(&Champ {
                    genre,
                    echelle,
                    octaves: 3,
                    ..Champ::default()
                });
                let r = mesurer(&c);
                let (mut total, mut pire) = (0usize, 0usize);
                for i in 0..N {
                    let h = hash3(i, 1, 2, 0x7061_7300);
                    let (x, y, z) = ((h >> 44) as i32, (h >> 24) as i32 & 0xFFFF, h as i32);
                    let v = c.valeur(x, y, z, 9);
                    let pas = r.rang(v).abs_diff(r.depart(v));
                    total += pas;
                    pire = pire.max(pas);
                }
                let moyenne = total as f64 / N as f64;
                println!("{genre:?} à {echelle} : {moyenne:.3} pas en moyenne, {pire} au pire");
                assert!(
                    moyenne < 0.5,
                    "{genre:?} à {echelle} : {moyenne} pas en moyenne"
                );
                assert!(pire <= 4, "{genre:?} à {echelle} : {pire} pas au pire");
            }
        }
    }
}
