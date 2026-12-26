//! Le REMPLISSAGE — le *Floodfill* d'Axiom, le `//fill` et le `//fillr` de
//! WorldEdit : ce qui est RELIÉ au départ et lui RESSEMBLE prend le bloc
//! choisi.
//!
//! ## La baguette, puis la pose
//!
//! Une diffusion ne se découpe ni par section ni par colonne : une salle
//! traverse tout. Même sortie que la baguette (`baguette.rs`) et le relief :
//! une passe de LECTURE (`copier_blocs`), un calcul PUR sur l'extrait —
//! [`region`], testable sans monde —, puis une écriture ordinaire : `poser`
//! dans la forme libre qu'est la région (`Forme::Cases`), donc l'étage
//! palette là où elle couvre des sections entières, et une seule entrée de
//! journal.
//!
//! ## Rognée, ou fermée
//!
//! La sélection borne la région. [`Bord::Rogner`] fait de son bord un mur —
//! le `//fill` de WorldEdit, borné par son rayon : on a DESSINÉ la sélection,
//! la remplir jusqu'à elle est ce qu'on a demandé. [`Bord::Refuser`] est pour
//! une boîte qu'on n'a pas dessinée — celle de l'outil, autour du clic : un
//! seau qui en atteint le bord s'est échappé par une porte, et le laisser
//! couler écrirait un cube de ciel. La lecture prend donc UNE CASE DE PLUS de
//! chaque côté ([`boite_lue`]) : si une case de la région touche, hors de la
//! sélection, une case qui lui ressemble, la région FUIT, et on la refuse en
//! nommant la case par où elle sort — c'est là qu'est le trou ([`Sortie`]).
//! Un mur juste derrière le bord, lui, ferme : la boîte n'a pas à épouser la
//! salle au bloc près.
//!
//! Le haut et le bas du monde ne font pas exception, et c'est voulu : ce qui
//! s'ouvre jusqu'à la limite de construction est du ciel, pas une cuve — et
//! le lecteur y rend de l'air, comme sous le monde d'un monde vide.
//!
//! ## Sous le départ, et le bassin : comme l'eau
//!
//! Au niveau `L`, la région est ce qui est relié au départ SANS passer
//! au-dessus de `L` — elle descend dans une poche voisine et en remonte,
//! tant qu'elle reste dessous : le `//fillr` de WorldEdit, au niveau du
//! départ. Le BASSIN monte ensuite d'une couche tant qu'elle ne fuit pas, et
//! garde la dernière qui tenait : l'eau jusqu'au bord le plus bas. Le dessus
//! de la sélection n'est pas une fuite — c'est la surface. Chaque montée ne
//! repart que des cases qui viennent d'être recouvertes : une case n'est vue
//! qu'une fois, quel que soit le nombre de couches. Une poche fermée
//! s'arrête d'elle-même quand plus rien ne l'attend au-dessus.
//!
//! ## Ce qui ressemble au départ
//!
//! L'opération le décide (`executer.rs`), ce module ne fait que le DEMANDER,
//! une fois par état distinct : les trois airs du jeu ne font qu'un vide —
//! une grotte est pleine de `cave_air`, ce qu'on y a creusé est de l'`air`,
//! et le seau ne doit pas s'arrêter entre les deux —, et ailleurs le même
//! bloc ou l'état exact, comme la baguette.

use tf_anvil::StateId;
use tf_world::coords::{BBox, BlockPos};
use tf_world::selection::{Direction, DIRECTIONS};

use crate::ensemble::Ensemble;
use crate::presse::Presse;

/// **Le nom de l'opération**, tel que le catalogue l'affiche et que ses
/// refus le disent — une seule écriture : une copie dans un message finirait
/// par nommer une opération que la palette ne montre plus.
pub const LIBELLE: &str = "Remplir par diffusion";

/// Jusqu'où la région s'étend depuis le départ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Etendue {
    /// Par les six faces : une salle, une grotte, l'intérieur d'une coque.
    #[default]
    Volume,
    /// Dans le PLAN que porte une face (le paramètre `face`) : un sol, un
    /// plafond, la paroi d'un mur — sans grimper sur ce qui les touche.
    APlat,
    /// Jamais au-dessus du départ : le `//fillr` de WorldEdit, une cuve
    /// remplie jusqu'au niveau où l'on clique.
    SousLeDepart,
    /// Jusqu'au bord, comme l'eau : le plus haut niveau où la région ne fuit
    /// pas encore.
    Bassin,
}

impl Etendue {
    pub const TOUTES: [Etendue; 4] = [
        Etendue::Volume,
        Etendue::APlat,
        Etendue::SousLeDepart,
        Etendue::Bassin,
    ];

    /// Le mot du catalogue (`ETENDUES` en DÉRIVE).
    pub const fn nom(self) -> &'static str {
        match self {
            Etendue::Volume => "volume",
            Etendue::APlat => "à plat",
            Etendue::SousLeDepart => "sous le départ",
            Etendue::Bassin => "bassin",
        }
    }

    pub fn depuis_nom(nom: &str) -> Option<Etendue> {
        Etendue::TOUTES.into_iter().find(|e| e.nom() == nom)
    }
}

/// Ce que vaut le bord de la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bord {
    /// Le bord de la sélection fait mur : on remplit jusqu'à lui.
    #[default]
    Rogner,
    /// Une région qui sort de la sélection est REFUSÉE, et la case par où
    /// elle sort est nommée.
    Refuser,
}

impl Bord {
    pub const TOUS: [Bord; 2] = [Bord::Rogner, Bord::Refuser];

    /// Le mot du catalogue (`BORDS` en DÉRIVE).
    pub const fn nom(self) -> &'static str {
        match self {
            Bord::Rogner => "rogner",
            Bord::Refuser => "refuser",
        }
    }

    pub fn depuis_nom(nom: &str) -> Option<Bord> {
        Bord::TOUS.into_iter().find(|b| b.nom() == nom)
    }
}

/// Ce qui CONTINUE la région, depuis un départ qui n'est pas de l'air —
/// depuis l'air, les trois airs, quoi qu'on choisisse. Les mots sont ceux de
/// la baguette : un seul vocabulaire pour « ce qui ressemble ». « Tout sauf
/// l'air » n'y est pas : depuis un bloc, il repeindrait d'un clic tout ce
/// que ce bloc touche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ressemblance {
    /// Le même nom, quel que soit l'état : tous les escaliers de chêne.
    #[default]
    MemeBloc,
    /// L'état exact : ceux qui regardent du même côté.
    MemeEtat,
}

impl Ressemblance {
    pub const TOUTES: [Ressemblance; 2] = [Ressemblance::MemeBloc, Ressemblance::MemeEtat];

    /// Le mot du catalogue — celui de la baguette.
    pub const fn nom(self) -> &'static str {
        match self {
            Ressemblance::MemeBloc => crate::baguette::Critere::MemeBloc.nom(),
            Ressemblance::MemeEtat => crate::baguette::Critere::MemeEtat.nom(),
        }
    }

    pub fn depuis_nom(nom: &str) -> Option<Ressemblance> {
        Ressemblance::TOUTES.into_iter().find(|r| r.nom() == nom)
    }
}

/// Par où une région sort de la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sortie {
    /// La case du DEHORS, qui ressemble au départ — le trou est là.
    pub case: BlockPos,
    /// Le pas qui y mène depuis la région.
    pub direction: Direction,
}

/// Ce qu'un remplissage prend.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Region {
    pub cases: Ensemble,
    /// En bassin, le dessus de l'eau : la plus haute couche prise.
    pub niveau: Option<i32>,
}

/// Ce qu'on demande à [`region`].
#[derive(Clone, Copy)]
pub struct Demande<'a> {
    /// Ce qui borne la région : la sélection.
    pub sel: BBox,
    pub depart: BlockPos,
    pub etendue: Etendue,
    /// Le plan d'« à plat » : celui que porte cette face. Ignoré ailleurs.
    pub face: Direction,
    pub bord: Bord,
    /// L'état (second) continue-t-il la région de l'état du départ
    /// (premier) ? Demandé une fois par état DISTINCT.
    pub accepte: &'a dyn Fn(StateId, StateId) -> bool,
}

/// Ce qu'un remplissage rend à son hôte, en données.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rempli {
    /// Les cases de la région — exactes, et gratuites : la diffusion les a
    /// comptées.
    pub cases: u64,
    /// En bassin, le dessus de l'eau.
    pub niveau: Option<i32>,
}

/// La boîte que le remplissage lit : la sélection et une case de plus de
/// chaque côté — celle qui dit si la région fuit. Au-delà de ±2³¹ il n'y a
/// rien, donc rien qui fuie : la marge s'y arrête.
pub fn boite_lue(sel: &BBox) -> BBox {
    let m = |c: i32, d: i32| c.saturating_add(d);
    BBox::new(
        BlockPos::new(m(sel.min.x, -1), m(sel.min.y, -1), m(sel.min.z, -1)),
        BlockPos::new(m(sel.max.x, 1), m(sel.max.y, 1), m(sel.max.z, 1)),
    )
}

/// **La région, sur un extrait déjà lu.**
///
/// `origine` est la position MONDE de la case (0, 0, 0) de l'extrait. La
/// sélection est rognée à l'extrait ; ce qui est dans l'extrait mais hors de
/// la sélection ne se prend jamais — c'est le témoin des fuites.
///
/// Rend une région vide si le départ n'est pas dans la sélection, ou si son
/// état ne se continue pas lui-même ; une [`Sortie`] si la région fuit et que
/// le bord vaut [`Bord::Refuser`] — en bassin, seulement si le niveau du
/// départ fuit déjà : plus haut, on garde la dernière couche qui tenait.
pub fn region(extrait: &Presse, origine: BlockPos, d: &Demande) -> Result<Region, Sortie> {
    let o = [origine.x as i64, origine.y as i64, origine.z as i64];
    let local = |p: BlockPos| [p.x as i64 - o[0], p.y as i64 - o[1], p.z as i64 - o[2]];
    let t = extrait.taille.map(i64::from);
    let (bas, haut) = (local(d.sel.min), local(d.sel.max));
    let lo = [bas[0].max(0), bas[1].max(0), bas[2].max(0)];
    let hi = [
        haut[0].min(t[0] - 1),
        haut[1].min(t[1] - 1),
        haut[2].min(t[2] - 1),
    ];
    let mut crue = Crue {
        extrait,
        o,
        lo,
        hi,
        accepte: d.accepte,
        id0: 0,
        table: Vec::new(),
        vus: vec![0u64; extrait.blocs.len().div_ceil(64)],
        liste: Vec::new(),
        tete: 0,
        monter: d.etendue == Etendue::Bassin,
        en_attente: Vec::new(),
        haut: 0,
    };
    let l0 = local(d.depart);
    if !crue.dans_la_selection(l0) {
        return Ok(Region::default());
    }
    let i0 = crue.index(l0);
    crue.id0 = extrait.blocs[i0];
    if !crue.juge(i0) {
        return Ok(Region::default());
    }
    crue.prendre(i0);
    let fuit = d.bord == Bord::Refuser;
    // Les pas dans l'ordre FIXE de `DIRECTIONS` : une région qui fuit sort
    // toujours par la même case.
    let plan: Vec<Direction> = DIRECTIONS
        .into_iter()
        .filter(|p| p.axe() != d.face.axe())
        .collect();
    let (pas, plafond): (&[Direction], _) = match d.etendue {
        Etendue::Volume => (&DIRECTIONS, None),
        Etendue::APlat => (&plan, None),
        Etendue::SousLeDepart | Etendue::Bassin => (&DIRECTIONS, Some(l0[1])),
    };
    if let Some(s) = crue.etendre(pas, plafond, fuit) {
        return Err(s);
    }
    let niveau = crue.monter.then(|| {
        let mut niveau = l0[1];
        let mut tenue = (crue.liste.len(), crue.haut);
        while !crue.en_attente.is_empty() {
            niveau += 1;
            for j in std::mem::take(&mut crue.en_attente) {
                crue.prendre(j);
            }
            if crue.etendre(&DIRECTIONS, Some(niveau), fuit).is_some() {
                break;
            }
            tenue = (crue.liste.len(), crue.haut);
        }
        // La couche qui a débordé ne reste pas : ses cases redeviennent
        // libres, et l'ensemble se lit dans `vus`.
        let (n, h) = tenue;
        for &j in &crue.liste[n..] {
            crue.vus[j >> 6] &= !(1u64 << (j & 63));
        }
        (o[1] + h) as i32
    });
    Ok(Region {
        cases: crue.ensemble(),
        niveau,
    })
}

/// Une CRUE en cours : les cases vues, et la file — qui est AUSSI la liste
/// des cases prises, dans l'ordre où elles l'ont été. Le bassin s'en sert
/// pour reprendre une couche qui a débordé.
struct Crue<'a> {
    extrait: &'a Presse,
    /// La position MONDE de la case (0, 0, 0) de l'extrait.
    o: [i64; 3],
    /// La sélection, en LOCAL, bornes incluses.
    lo: [i64; 3],
    hi: [i64; 3],
    accepte: &'a dyn Fn(StateId, StateId) -> bool,
    /// L'état du départ.
    id0: StateId,
    /// La réponse d'`accepte`, par état : la question se pose une fois.
    table: Vec<Option<bool>>,
    vus: Vec<u64>,
    liste: Vec<usize>,
    tete: usize,
    /// En bassin : l'eau montera, donc ce qui attend au-dessus se retient.
    monter: bool,
    /// Les cases juste au-dessus du niveau, qui attendent que l'eau monte.
    en_attente: Vec<usize>,
    /// Le `y` local le plus haut atteint — relevé par chaque case que la
    /// file rend, la première comprise.
    haut: i64,
}

impl Crue<'_> {
    fn index(&self, l: [i64; 3]) -> usize {
        let [sx, _, sz] = self.extrait.taille.map(|c| c as usize);
        (l[1] as usize * sz + l[2] as usize) * sx + l[0] as usize
    }

    fn coords(&self, i: usize) -> [i64; 3] {
        let [sx, _, sz] = self.extrait.taille.map(|c| c as usize);
        [
            (i % sx) as i64,
            (i / (sx * sz)) as i64,
            (i / sx % sz) as i64,
        ]
    }

    fn dans_la_selection(&self, l: [i64; 3]) -> bool {
        (0..3).all(|k| l[k] >= self.lo[k] && l[k] <= self.hi[k])
    }

    fn dans_l_extrait(&self, l: [i64; 3]) -> bool {
        let t = self.extrait.taille;
        (0..3).all(|k| l[k] >= 0 && l[k] < t[k] as i64)
    }

    fn juge(&mut self, i: usize) -> bool {
        let id = self.extrait.blocs[i];
        let k = id as usize;
        if k >= self.table.len() {
            self.table.resize(k + 1, None);
        }
        let (accepte, id0) = (self.accepte, self.id0);
        *self.table[k].get_or_insert_with(|| accepte(id0, id))
    }

    fn vu(&self, j: usize) -> bool {
        self.vus[j >> 6] & (1u64 << (j & 63)) != 0
    }

    fn prendre(&mut self, j: usize) {
        self.vus[j >> 6] |= 1u64 << (j & 63);
        self.liste.push(j);
    }

    /// **Étend la région** tant que la file a des cases à voir. Avec un
    /// `niveau`, rien ne se prend au-dessus — ce qui y attend est mis de côté
    /// pour la couche suivante, si l'eau doit monter —, et rien au-dessus ne
    /// fuit. Avec `fuit`, une case semblable HORS de la sélection arrête
    /// tout, et se rend.
    fn etendre(&mut self, pas: &[Direction], niveau: Option<i64>, fuit: bool) -> Option<Sortie> {
        while self.tete < self.liste.len() {
            let l = self.coords(self.liste[self.tete]);
            self.tete += 1;
            self.haut = self.haut.max(l[1]);
            for &dir in pas {
                let v = dir.pas();
                let n = [l[0] + v[0] as i64, l[1] + v[1] as i64, l[2] + v[2] as i64];
                if niveau.is_some_and(|y| n[1] > y) {
                    // Le dessus de la sélection n'attend rien : c'est la
                    // surface, pas une fuite.
                    if self.monter && self.dans_la_selection(n) {
                        let j = self.index(n);
                        if self.juge(j) {
                            self.en_attente.push(j);
                        }
                    }
                    continue;
                }
                if self.dans_la_selection(n) {
                    let j = self.index(n);
                    if !self.vu(j) && self.juge(j) {
                        self.prendre(j);
                    }
                } else if fuit && self.dans_l_extrait(n) {
                    let j = self.index(n);
                    if self.juge(j) {
                        let m = |k: usize| (self.o[k] + n[k]) as i32;
                        return Some(Sortie {
                            case: BlockPos::new(m(0), m(1), m(2)),
                            direction: dir,
                        });
                    }
                }
            }
        }
        None
    }

    /// Les cases vues dans la sélection, en MONDE, rangée par rangée.
    fn ensemble(&self) -> Ensemble {
        let mut e = Ensemble::new();
        for y in self.lo[1]..=self.hi[1] {
            for z in self.lo[2]..=self.hi[2] {
                let mut debut = None;
                for x in self.lo[0]..=self.hi[0] + 1 {
                    let pris = x <= self.hi[0] && self.vu(self.index([x, y, z]));
                    match (pris, debut) {
                        (true, None) => debut = Some(x),
                        (false, Some(x0)) => {
                            let m = |k: usize, c: i64| (self.o[k] + c) as i32;
                            e.inserer_rangee(m(1, y), m(2, z), m(0, x0), m(0, x - 1));
                            debut = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        e
    }
}
