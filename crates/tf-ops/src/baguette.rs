//! La BAGUETTE MAGIQUE d'Axiom : les blocs RELIÉS à celui qu'on clique.
//!
//! Un clic sur une façade sélectionne la façade, pas la boîte qui l'englobe :
//! c'est le geste qui rend une sélection quelconque atteignable sans la
//! dessiner case par case.
//!
//! ## Deux passes, comme le lissage
//!
//! Une diffusion ne se découpe ni par section ni par colonne : un mur traverse
//! tout. Elle ne peut donc pas être une opération du plan, et la faire lire
//! le monde case par case reviendrait au piège `cold_read`. Même sortie que
//! `relief.rs` : une passe de LECTURE (`copier_blocs`, qui sait traverser
//! régions, chunks et sections) sur la boîte de la portée, puis un calcul PUR
//! sur l'extrait — [`diffuser`], testable sans monde.
//!
//! ## Bornée deux fois, et elle le DIT
//!
//! Par la PORTÉE — la boîte lue autour du clic — et par la LIMITE, le nombre
//! de cases rendues (100 000 par défaut, comme Axiom). Un clic sur la mer
//! sans l'une ni l'autre lirait l'océan entier. Les deux coupures se
//! signalent séparément (`coupee`, `tronquee`) : une façade tronquée et une
//! façade entière se ressemblent à l'écran, et la suivante qu'on remplira
//! n'aura pas la même forme.
//!
//! La diffusion est en LARGEUR d'abord, dans un ordre de voisins fixe : une
//! diffusion tronquée garde les cases les plus PROCHES du clic, et deux clics
//! au même endroit rendent la même sélection.

use std::collections::VecDeque;

use tf_anvil::{Interner, StateId};
use tf_world::coords::{BBox, BlockPos, Height};
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

use crate::edition::Erreur;
use crate::ensemble::Ensemble;
use crate::presse::Presse;

/// Ce qui fait qu'une case voisine « continue » la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Critere {
    /// Le même bloc, quel que soit son état : un escalier tourné continue un
    /// escalier. Le défaut, parce que c'est ce qu'on veut en cliquant un toit.
    #[default]
    MemeBloc,
    /// L'état EXACT — `oak_stairs[facing=east]` ne continue pas
    /// `oak_stairs[facing=west]`.
    MemeEtat,
    /// Tout ce qui n'est pas de l'air : un bâtiment entier, quels que soient
    /// ses matériaux, tant qu'il se tient.
    ToutSaufAir,
}

impl Critere {
    pub const TOUS: [Critere; 3] = [Critere::MemeBloc, Critere::MemeEtat, Critere::ToutSaufAir];

    pub const fn nom(self) -> &'static str {
        match self {
            Critere::MemeBloc => "même bloc",
            Critere::MemeEtat => "même état exact",
            Critere::ToutSaufAir => "tout sauf l'air",
        }
    }
}

/// Qui est voisin de qui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Voisinage {
    /// Par les six FACES. Deux blocs qui ne se touchent que par un coin ne se
    /// continuent pas — le bon défaut pour une façade.
    #[default]
    Faces,
    /// Par les vingt-six voisins, coins compris : un escalier de blocs posés
    /// en diagonale, une branche d'arbre.
    Tout,
}

/// Les réglages d'un clic de baguette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reglage {
    pub critere: Critere,
    pub voisinage: Voisinage,
    /// Demi-côté de la boîte lue autour du clic, en blocs.
    pub portee: u32,
    /// Le nombre de cases au-delà duquel on s'arrête.
    pub limite: u64,
}

impl Default for Reglage {
    fn default() -> Self {
        Reglage {
            critere: Critere::default(),
            voisinage: Voisinage::default(),
            portee: PORTEE_DEFAUT,
            limite: LIMITE_DEFAUT,
        }
    }
}

/// La portée par défaut : 64 blocs de part et d'autre, soit une boîte de 129
/// de côté — huit mégaoctets d'extrait, lus en quelques dizaines de
/// millisecondes.
pub const PORTEE_DEFAUT: u32 = 64;
/// Au-delà, l'extrait se compterait en centaines de mégaoctets : 257³ cases
/// à quatre octets font 68 Mo, et le double de portée en ferait plus de 400,
/// même rogné à la hauteur du monde.
pub const PORTEE_MAX: u32 = 128;
/// La limite d'Axiom.
pub const LIMITE_DEFAUT: u64 = 100_000;
/// Au-delà, l'ensemble rendu ne se dessine plus et ne se lit plus.
pub const LIMITE_MAX: u64 = 2_000_000;

/// Ce qu'un clic a sélectionné, et pourquoi il s'est arrêté.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Diffusion {
    pub cases: Ensemble,
    /// La LIMITE a coupé : il restait des cases reliées à prendre.
    pub tronquee: bool,
    /// La PORTÉE a peut-être coupé : une case prise touche le bord de la
    /// boîte lue, et ce qu'il y a au-delà, on ne l'a pas lu. « Peut-être »,
    /// parce que le savoir demanderait de lire plus loin — c'est justement ce
    /// que la portée interdit. Les bords du MONDE ne comptent pas : là, on
    /// sait qu'il n'y a rien.
    pub coupee: bool,
}

impl Diffusion {
    /// Ce que l'interface affiche.
    pub fn texte(&self) -> String {
        let mut t = format!("{} bloc(s) reliés", self.cases.len());
        if self.tronquee {
            t.push_str(" — limite atteinte, il en reste");
        }
        if self.coupee {
            t.push_str(" — la portée a coupé la sélection");
        }
        t
    }
}

/// Les voisins, dans un ordre FIXE : les six faces d'abord, puis le reste.
fn voisins(v: Voisinage) -> Vec<[i32; 3]> {
    let mut faces = vec![
        [-1, 0, 0],
        [1, 0, 0],
        [0, -1, 0],
        [0, 1, 0],
        [0, 0, -1],
        [0, 0, 1],
    ];
    if v == Voisinage::Tout {
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let n = (dx != 0) as i32 + (dy != 0) as i32 + (dz != 0) as i32;
                    if n >= 2 {
                        faces.push([dx, dy, dz]);
                    }
                }
            }
        }
    }
    faces
}

/// **La diffusion pure**, sur un extrait déjà lu.
///
/// `origine` est la position MONDE de la case (0, 0, 0) de l'extrait ;
/// `depart` est la case cliquée, en MONDE. `accepte` dit si un état continue
/// la sélection — la question est posée une fois par ÉTAT DISTINCT de
/// l'extrait, jamais par case.
///
/// Rend une diffusion vide si le départ n'est pas dans l'extrait ou n'est pas
/// accepté : un clic sur ce qui ne compte pas ne sélectionne rien, il ne
/// sélectionne pas l'air autour.
pub fn diffuser(
    extrait: &Presse,
    origine: BlockPos,
    depart: BlockPos,
    accepte: &dyn Fn(StateId) -> bool,
    voisinage: Voisinage,
    limite: u64,
) -> Diffusion {
    let [sx, sy, sz] = extrait.taille;
    let local = |p: [i64; 3]| -> Option<usize> {
        let l = [
            p[0] - origine.x as i64,
            p[1] - origine.y as i64,
            p[2] - origine.z as i64,
        ];
        if l.iter().any(|&c| c < 0) || l[0] >= sx as i64 || l[1] >= sy as i64 || l[2] >= sz as i64 {
            return None;
        }
        extrait.index(l[0] as u32, l[1] as u32, l[2] as u32)
    };
    // La question « cet état continue-t-il ? » une fois par état distinct.
    let mut table: Vec<Option<bool>> = Vec::new();
    let mut juge = |id: StateId| -> bool {
        let i = id as usize;
        if i >= table.len() {
            table.resize(i + 1, None);
        }
        *table[i].get_or_insert_with(|| accepte(id))
    };

    let mut d = Diffusion::default();
    let d0 = [depart.x as i64, depart.y as i64, depart.z as i64];
    let Some(i0) = local(d0) else {
        return d;
    };
    if !juge(extrait.blocs[i0]) || limite == 0 {
        return d;
    }
    let mut vus = vec![0u64; extrait.blocs.len().div_ceil(64)];
    let voir = |vus: &mut Vec<u64>, i: usize| -> bool {
        let (w, m) = (i >> 6, 1u64 << (i & 63));
        let neuf = vus[w] & m == 0;
        vus[w] |= m;
        neuf
    };
    let pas = voisins(voisinage);
    let mut file = VecDeque::new();
    voir(&mut vus, i0);
    file.push_back(d0);
    while let Some(c) = file.pop_front() {
        if d.cases.len() >= limite {
            // Il reste au moins cette case-là : la limite a coupé.
            d.tronquee = true;
            break;
        }
        d.cases
            .inserer(BlockPos::new(c[0] as i32, c[1] as i32, c[2] as i32));
        for v in &pas {
            let n = [c[0] + v[0] as i64, c[1] + v[1] as i64, c[2] + v[2] as i64];
            match local(n) {
                // Hors de la boîte lue : on ne sait pas ce qu'il y a. Si la
                // case est dans le MONDE, la portée vient de couper.
                None => {
                    if n.iter()
                        .all(|&c| c >= i32::MIN as i64 && c <= i32::MAX as i64)
                    {
                        d.coupee = true;
                    }
                }
                Some(i) => {
                    if juge(extrait.blocs[i]) && voir(&mut vus, i) {
                        file.push_back(n);
                    }
                }
            }
        }
    }
    d
}

/// La boîte lue autour d'un clic : la portée de part et d'autre, bornée à la
/// hauteur du MONDE — au-dessus et au-dessous il n'y a rien à lire, et le
/// dire « coupé » serait faux.
pub fn boite_lue(depart: BlockPos, portee: u32, hauteur: Height) -> BBox {
    let r = portee.min(PORTEE_MAX) as i64;
    let borne = |c: i32, d: i64| (c as i64 + d).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let y0 = borne(depart.y, -r).max(hauteur.min_y);
    let y1 = borne(depart.y, r).min(hauteur.max_y);
    BBox::new(
        BlockPos::new(borne(depart.x, -r), y0.min(depart.y), borne(depart.z, -r)),
        BlockPos::new(borne(depart.x, r), y1.max(depart.y), borne(depart.z, r)),
    )
}

/// **Le clic de baguette**, sur la copie de travail : la lecture, puis la
/// diffusion.
///
/// `hauteur` est celle du MONDE (`Height::MODERNE` pour un 1.18+) : la
/// lecture s'y borne, et la diffusion ne « coupe » pas au plafond du monde,
/// elle s'y arrête.
pub fn baguette<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    depart: BlockPos,
    reglage: &Reglage,
    hauteur: Height,
    interner: &mut Interner,
) -> Result<Diffusion, Erreur> {
    let boite = boite_lue(depart, reglage.portee, hauteur);
    let extrait = crate::edition::copier_blocs(staging, dim, folder, &boite, interner)?;
    // Les trois airs du jeu, par la liste que « peindre » écarte aussi : deux
    // listes finiraient par ne pas dire la même chose de `cave_air`.
    let airs: Vec<StateId> = crate::catalogue::AIRS
        .iter()
        .filter_map(|a| interner.get(a))
        .collect();
    let est_air = |id: StateId| airs.contains(&id);
    let l0 = [
        (depart.x - boite.min.x) as u32,
        (depart.y - boite.min.y) as u32,
        (depart.z - boite.min.z) as u32,
    ];
    let Some(id0) = extrait.get(l0[0], l0[1], l0[2]) else {
        return Ok(Diffusion::default());
    };
    // Le nom seul, avant le `|` des propriétés : la clé d'identité du dépôt.
    let nom_de = |id: StateId| {
        interner
            .resolve(id)
            .map(|k| k.split('|').next().unwrap_or(k))
    };
    let nom0 = nom_de(id0);
    let limite = reglage.limite.min(LIMITE_MAX);
    let critere = reglage.critere;
    // Un clic dans l'air ne sélectionne pas le ciel.
    let dans_l_air = est_air(id0);
    let accepte = |id: StateId| -> bool {
        !dans_l_air
            && match critere {
                Critere::MemeEtat => id == id0,
                Critere::MemeBloc => id == id0 || (nom0.is_some() && nom_de(id) == nom0),
                Critere::ToutSaufAir => !est_air(id),
            }
    };
    let mut d = diffuser(
        &extrait,
        boite.min,
        depart,
        &accepte,
        reglage.voisinage,
        limite,
    );
    // Au plafond et au plancher du monde, la boîte s'arrête parce que le
    // monde s'arrête : ce n'est pas la portée qui coupe. On ne garde le
    // signal que si une case prise touche une face LATÉRALE, ou une face
    // verticale qui n'est pas un bord du monde.
    if d.coupee {
        d.coupee = touche_un_bord_de_portee(&d.cases, &boite, hauteur);
    }
    Ok(d)
}

/// Une case de l'ensemble touche-t-elle un bord de la boîte qui n'est pas un
/// bord du monde ?
fn touche_un_bord_de_portee(e: &Ensemble, boite: &BBox, hauteur: Height) -> bool {
    let bas_libre = boite.min.y > hauteur.min_y;
    let haut_libre = boite.max.y < hauteur.max_y;
    e.cases().any(|c| {
        c.x == boite.min.x
            || c.x == boite.max.x
            || c.z == boite.min.z
            || c.z == boite.max.z
            || (bas_libre && c.y == boite.min.y)
            || (haut_libre && c.y == boite.max.y)
    })
}
