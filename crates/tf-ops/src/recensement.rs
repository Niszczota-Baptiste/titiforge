//! **Le recensement** : ce qu'une sélection PORTE, état par état — sans rien
//! écrire, et sans matérialiser la sélection.
//!
//! Copier puis compter serait juste, et plafonné : `//copy` réserve une case
//! par bloc (`OCTETS_COPIE`), et la sélection d'un build entier n'y tient
//! pas. Le recensement lit ce que `//copy` lit (`edition::chunk_lu`), et
//! compte SECTION par section, sur l'axe des trois étages :
//!
//! | Section | Coût |
//! |---|---|
//! | que la forme ne touche pas | rien : elle n'est même pas décodée |
//! | homogène, dans la forme | O(1) : 4 096 cases de son unique état |
//! | entièrement couverte | ses 4 096 indices, sans une coordonnée |
//! | bordée par la sélection ou coupée par la forme | case par case |
//!
//! Ce qu'il compte se croise, état par état, à ce que `//copy` copie
//! (`tests/recensement.rs`) : une stratégie rapide se compare au résultat de
//! la lente, au bloc près.
//!
//! Il compte des CASES. Ce qu'elles demandent d'OBJETS — une porte pour deux
//! cases, deux dalles pour une — est l'affaire de `nomenclature.rs`.

use tf_anvil::chunk::decode_section;
use tf_anvil::region::read;
use tf_anvil::{Interner, Section, StateId, VOL};
use tf_world::coords::{BBox, SectionPos};
use tf_world::source::{Dimension, Folder, RegionSource, SourceError};
use tf_world::staging::{RegionStore, Staging};

use crate::edition::{chunk_lu, chunks_de, Erreur};
use crate::forme::{Couverture, Forme};

/// **Comment une section a été comptée** — ce que coûte un recensement,
/// COMPTÉ plutôt que chronométré.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comptage {
    /// Ni la sélection ni la forme n'y entrent.
    Rien,
    /// Homogène, et dans la forme : O(1).
    Homogene,
    /// Entièrement couverte : ses indices, sans coordonnées.
    Entiere,
    /// Bordée par la sélection, ou coupée par la forme : case par case.
    Bordee,
}

/// Ce qu'une sélection porte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recensement {
    /// `(clé d'état, cases)`, par cases décroissantes puis par clé : l'ordre
    /// ne dépend que du CONTENU, jamais de l'ordre de lecture.
    pub etats: Vec<(String, u64)>,
    /// Les sections comptées, par manière : `[homogènes, entières, bordées]`.
    pub sections: [u64; 3],
    /// Les chunks de la sélection où il n'y a rien à lire : jamais générés,
    /// vides, ou pas finis. Le jeu y a de l'air ; on le DIT, parce qu'un
    /// recensement vide d'un monde qu'on croyait bâti se lirait « l'outil ne
    /// marche pas ».
    pub chunks_absents: u64,
}

impl Recensement {
    /// Les cases comptées, tous états confondus.
    pub fn cases(&self) -> u64 {
        self.etats.iter().map(|(_, n)| n).sum()
    }

    /// **Le recensement de cases DÉJÀ lues** — un presse-papiers, un plan :
    /// un état par case, dans l'interner qui les a lues. Un identifiant qu'il
    /// ne connaît pas — le marqueur des cases hors forme — n'est pas une case.
    pub fn des_cases(cases: impl IntoIterator<Item = StateId>, interner: &Interner) -> Self {
        let mut comptes = Vec::new();
        for id in cases {
            if (id as usize) < interner.len() {
                compter(&mut comptes, id, 1);
            }
        }
        Recensement {
            etats: nommer(&comptes, interner),
            ..Recensement::default()
        }
    }
}

/// Ajoute `n` cases de l'état `id`. La table est indexée par état : les
/// identifiants d'un interner sont DENSES, une table vaut mieux qu'un
/// hachage par section.
fn compter(comptes: &mut Vec<u64>, id: StateId, n: u64) {
    let i = id as usize;
    if i >= comptes.len() {
        comptes.resize(i + 1, 0);
    }
    comptes[i] += n;
}

/// Les comptes non nuls sous leurs NOMS, dans l'ordre du contenu.
fn nommer(comptes: &[u64], interner: &Interner) -> Vec<(String, u64)> {
    let mut etats: Vec<(String, u64)> = comptes
        .iter()
        .enumerate()
        .filter(|&(_, &n)| n > 0)
        .filter_map(|(id, &n)| Some((interner.resolve(id as StateId)?.to_string(), n)))
        .collect();
    etats.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    etats
}

/// **Compte une section**, pour la part que `sel` et `forme` en couvrent,
/// dans `comptes` (indexé par état). `tampon` reçoit ses indices : 4 096
/// cases au moins, réutilisé d'une section à l'autre.
///
/// Deux entrées de palette peuvent porter le même état — l'étage palette ne
/// dédoublonne pas — et comptent alors ensemble : c'est l'état qu'on compte,
/// jamais l'entrée. Un indice que la palette ne contient pas (un fichier
/// corrompu ou forgé) n'est pas une case : `//copy` y laisse de l'air, le
/// recensement ne le compte pas — et ne panique pas.
pub fn compter_section(
    section: &Section,
    pos: SectionPos,
    sel: &BBox,
    forme: &Forme,
    tampon: &mut [u16],
    comptes: &mut Vec<u64>,
) -> Comptage {
    let Some(c) = sel.clip_to_section(pos) else {
        return Comptage::Rien;
    };
    let couverture = forme.couverture(pos);
    if couverture == Couverture::Dehors {
        return Comptage::Rien;
    }
    let dans_la_forme = couverture == Couverture::Dedans;
    let o = pos.min_block();
    let dedans = |lx: usize, ly: usize, lz: usize| {
        dans_la_forme || forme.contient(o.x + lx as i32, o.y + ly as i32, o.z + lz as i32)
    };

    if section.is_uniform() {
        let Some(&id) = section.palette.first() else {
            return Comptage::Rien;
        };
        if dans_la_forme {
            let n = (c.x1 - c.x0 + 1) * (c.y1 - c.y0 + 1) * (c.z1 - c.z0 + 1);
            compter(comptes, id, n as u64);
            return Comptage::Homogene;
        }
        let mut n = 0u64;
        for ly in c.y0..=c.y1 {
            for lz in c.z0..=c.z1 {
                for lx in c.x0..=c.x1 {
                    n += u64::from(dedans(lx, ly, lz));
                }
            }
        }
        compter(comptes, id, n);
        return Comptage::Bordee;
    }

    section.unpack_into(tampon);
    // Par ENTRÉE de palette d'abord : la table par état ne se touche qu'une
    // fois par entrée, pas une fois par case.
    let mut parts = vec![0u64; section.palette.len()];
    let entiere =
        dans_la_forme && (c.x0, c.y0, c.z0) == (0, 0, 0) && (c.x1, c.y1, c.z1) == (15, 15, 15);
    if entiere {
        for &i in &tampon[..VOL] {
            if let Some(p) = parts.get_mut(i as usize) {
                *p += 1;
            }
        }
    } else {
        for ly in c.y0..=c.y1 {
            for lz in c.z0..=c.z1 {
                for lx in c.x0..=c.x1 {
                    if !dedans(lx, ly, lz) {
                        continue;
                    }
                    let i = tampon[(ly << 8) | (lz << 4) | lx];
                    if let Some(p) = parts.get_mut(i as usize) {
                        *p += 1;
                    }
                }
            }
        }
    }
    for (&id, &n) in section.palette.iter().zip(&parts) {
        compter(comptes, id, n);
    }
    if entiere {
        Comptage::Entiere
    } else {
        Comptage::Bordee
    }
}

/// **Recense `sel`, restreinte à `forme`** : ce que ses cases portent, état
/// par état, dans la dimension `dim`. Ne lit que les blocs — les entités
/// n'ont pas de place dans une liste de matériaux — et n'écrit rien.
///
/// Ce qui n'existe pas n'est pas compté : une région absente, un chunk
/// jamais généré ou pas fini. Leurs chunks sont comptés à part
/// (`chunks_absents`). Une charge illisible, elle, est une ERREUR : la
/// confondre avec du vide ferait manquer un mur à la liste, en silence.
pub fn recenser<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    sel: &BBox,
    forme: &Forme,
    interner: &mut Interner,
) -> Result<Recensement, Erreur> {
    let mut comptes: Vec<u64> = Vec::new();
    let mut tampon = vec![0u16; VOL];
    let mut r = Recensement::default();
    for pos in sel.regions() {
        let octets = match staging.read_region(dim, Folder::Region, pos) {
            Ok(b) => b,
            Err(SourceError::NotFound) => {
                r.chunks_absents += chunks_de(sel, pos).count() as u64;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let region = read(&octets, pos.x, pos.z)?;
        for cpos in chunks_de(sel, pos) {
            let Some((avant, balayage)) = chunk_lu(staging, dim, Folder::Region, &region, cpos)?
            else {
                r.chunks_absents += 1;
                continue;
            };
            for sc in &balayage.sections {
                let spos = SectionPos::new(cpos.x, sc.y as i32, cpos.z);
                // Ni la sélection ni la forme n'y entrent : pas même décodée.
                if sel.clip_to_section(spos).is_none()
                    || forme.couverture(spos) == Couverture::Dehors
                {
                    continue;
                }
                let Some(section) = decode_section(&avant, &balayage, sc, interner)? else {
                    continue;
                };
                match compter_section(&section, spos, sel, forme, &mut tampon, &mut comptes) {
                    Comptage::Rien => {}
                    Comptage::Homogene => r.sections[0] += 1,
                    Comptage::Entiere => r.sections[1] += 1,
                    Comptage::Bordee => r.sections[2] += 1,
                }
            }
        }
    }
    r.etats = nommer(&comptes, interner);
    Ok(r)
}
