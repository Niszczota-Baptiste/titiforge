//! Matérialiser les sections d'une **portion** de save.
//!
//! **Il n'existe aucun état « le monde est chargé »** (invariant n° 7), et ce
//! module ne l'introduit pas : il prend une emprise et ne lit que ce qui
//! tombe dedans. Une région pleine fait déjà 100 millions de blocs et un monde
//! Minefield 80 milliards ; une fonction qui accepterait « toute la save »
//! serait une promesse qu'on ne peut pas tenir.
//!
//! Ce qu'il apporte par rapport à un `read` + `scan` + `decode_section` écrit
//! sur place, c'est trois décisions qu'on ne veut pas voir se dédoubler :
//!
//! 1. **Les coordonnées viennent du CONTENU**, jamais du nom de fichier. Un
//!    nom peut mentir — Windows renomme un téléchargement en double
//!    `r.0.0 (16).mca`.
//! 2. **Un seul interner pour toute la lecture.** Un `StateId` n'a de sens que
//!    relativement au sien : deux lectures indépendantes du même monde
//!    numérotent dans l'ordre où elles rencontrent les états, et comparer
//!    leurs identifiants revient à comparer deux systèmes de coordonnées.
//! 3. **Une charge illisible est SAUTÉE, jamais devinée.** Un `.mca` abîmé
//!    existe ; il ne doit ni tuer le processus ni faire croire à de l'air.

use tf_anvil::{
    decode_section, external_file_name, inflate, read, scan, Interner, Section, StateId,
};

use crate::coords::{BBox, ChunkPos, RegionPos};
use crate::source::{Dimension, Folder, RegionSource};

/// Une section matérialisée, avec le chunk d'où elle vient.
#[derive(Debug, Clone)]
pub struct SectionLue {
    pub chunk: ChunkPos,
    pub section: Section,
    /// Les 64 cellules de biome, quand la section en porte.
    ///
    /// `None` veut dire « on ne sait pas » — 1.13–1.17, ou une palette d'un
    /// type inattendu — jamais « pas de biome ». L'appelant doit pouvoir
    /// retomber sur son réglage plutôt que de colorer au jugé.
    pub biomes: Option<Vec<tf_anvil::StateId>>,
}

/// Ce qu'une lecture a rencontré. Rendu d'office : un relevé qui ne dit pas ce
/// qu'il a sauté laisse croire qu'il n'a rien sauté.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Bilan {
    pub regions: usize,
    pub chunks: usize,
    pub sections: usize,
    /// Sections sans champ de blocs — elles existent (éclairage aux bords du
    /// monde) et il ne faut ni les décoder ni les réécrire.
    pub sans_blocs: usize,
    /// Charges qu'on n'a pas su lire. Zéro sur une save saine.
    pub illisibles: usize,
    /// **POURQUOI**, pour les premiers illisibles : le chunk et la cause.
    ///
    /// « Illisible » recouvre cinq défauts qui ne se réparent pas pareil — un
    /// fichier tronqué (copié pendant que le jeu l'écrivait), une compression
    /// que le format ne définit pas, un `.mca` qui renvoie à un `.mcc`
    /// absent, un NBT abîmé. Dire seulement « 1 chunk illisible » laissait
    /// l'utilisateur sans rien à regarder. Plafonné à [`RAISONS_MAX`] : dix
    /// raisons identiques n'en disent pas plus qu'une.
    pub raisons: Vec<String>,
    /// Chunks DÉCOMPRESSÉS — le coût d'une lecture, que le reste du bilan ne
    /// voit pas : un chunk décompressé pour rien ne pose aucune section.
    pub decompresses: usize,
    /// Sections dont on a su lire les biomes.
    pub avec_biomes: usize,
    /// Chunks que le jeu n'a pas fini de GÉNÉRER (`tf_anvil::statut_incomplet`),
    /// sautés : pour le jeu ils n'existent pas encore, et il les recouvrira.
    /// Ce n'est pas une anomalie — il y en a une couronne au bord de toute
    /// zone explorée —, donc ce n'est pas un illisible.
    pub incomplets: usize,
}

/// Au-delà, on compte sans décrire.
pub const RAISONS_MAX: usize = 4;

impl Bilan {
    /// **La suite d'un message « N illisible(s) »** : ` — ` puis les raisons,
    /// et ce qui n'a pas été décrit. Vide quand tout s'est lu.
    pub fn pourquoi(&self) -> String {
        if self.raisons.is_empty() {
            return String::new();
        }
        let mut t = format!(" — {}", self.raisons.join(" ; "));
        // Une raison peut couvrir plusieurs illisibles (les emplacements d'un
        // en-tête) : on ne compte « d'autres » que s'il en reste vraiment.
        let decrits = self.raisons.len();
        if self.illisibles > decrits && decrits == RAISONS_MAX {
            t.push_str(" ; et d'autres");
        }
        t
    }

    /// Compte un illisible, et dit pourquoi tant qu'il y a de la place.
    fn illisible(&mut self, n: usize, raison: impl FnOnce() -> String) {
        self.illisibles += n;
        if n > 0 && self.raisons.len() < RAISONS_MAX {
            self.raisons.push(raison());
        }
    }
}

/// Les sections d'une emprise, matérialisées.
///
/// `sel` borne le travail en X et Z **au chunk près** ; la hauteur n'est pas
/// filtrée, parce qu'une section est l'unité que le format livre et que la
/// découper coûterait plus que de la garder.
///
/// `poser` reçoit chaque section au fil de l'eau plutôt qu'un `Vec` : sur une
/// emprise large, tout accumuler avant de rendre la main doublerait la pointe
/// de mémoire pour rien.
pub fn sections_de<S: RegionSource + ?Sized>(
    src: &S,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    interner: &mut Interner,
    poser: impl FnMut(SectionLue),
) -> Bilan {
    sections_de_si(src, dim, folder, sel, |_| true, interner, poser)
}

/// La même lecture, restreinte aux chunks que `garder` retient — **avant**
/// d'en décompresser un seul.
///
/// Pour relire plusieurs endroits d'une même région sans payer ce qu'il y a
/// entre eux : un remaillage après un `//move` lointain a besoin de la source
/// et de la destination, et leur boîte commune contient tout le reste. La
/// boîte dit quelles régions ouvrir ; le filtre, quels chunks inflater.
///
/// **Décodée en PARALLÈLE, par lots de [`LOT`] chunks.** Une région bâtie
/// prenait 495 ms sur le seul fil du chargeur, dont 45 % à décompresser et
/// 40 % à décoder des palettes — tout ce qui se fait chunk par chunk. Chaque
/// fil de travail décode dans SON interner, chaud d'un chunk à l'autre (les
/// octets d'une entrée déjà vue ne se réanalysent pas), puis la fusion reprend
/// les chunks DANS L'ORDRE : elle interne dans la table de l'appelant au fil
/// des palettes posées, donc chaque état y prend le numéro que la lecture
/// séquentielle lui aurait donné, et `poser` reçoit les mêmes sections, dans
/// le même ordre. À une différence près, voulue : une section illisible
/// n'y laisse plus rien — la lecture séquentielle gardait le début de sa
/// palette, des états qu'aucune case ne désignait. Les lots bornent ce qui attend `poser` — une emprise large
/// ne tient pas en mémoire d'un coup.
pub fn sections_de_si<S: RegionSource + ?Sized>(
    src: &S,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    garder: impl Fn(ChunkPos) -> bool,
    interner: &mut Interner,
    mut poser: impl FnMut(SectionLue),
) -> Bilan {
    let mut bilan = Bilan::default();
    let (a, b) = (sel.min.chunk(), sel.max.chunk());
    // Les sections que la hauteur demandée touche, en division PLANCHER : le
    // bloc −1 est dans la section −1, pas la 0.
    let (ymin, ymax) = (sel.min.y.div_euclid(16), sel.max.y.div_euclid(16));
    let dans = |c: ChunkPos| c.x >= a.x && c.x <= b.x && c.z >= a.z && c.z <= b.z;
    for pos in sel.regions() {
        let Ok(octets) = src.read_region(dim, folder, pos) else {
            continue; // région absente : ce n'est pas une anomalie
        };
        let Ok(region) = read(&octets, pos.x, pos.z) else {
            bilan.illisible(1, || {
                format!("{} : plus court que son en-tête de 8 Kio", pos.file_name())
            });
            continue;
        };
        bilan.regions += 1;
        // Les emplacements que l'en-tête annonçait et qu'on n'a pas su
        // repérer : la région les laisse vides pour sauver les autres, le
        // bilan les dit.
        bilan.illisible(region.illisibles, || {
            format!(
                "{} : {} emplacement(s) de l'en-tête pointent hors du fichier \
                 — un fichier tronqué, copié pendant que le jeu l'écrivait ?",
                pos.file_name(),
                region.illisibles
            )
        });
        // ── Le ramassage, séquentiel : c'est lui qui touche à la source.
        let mut travaux: Vec<Travail<'_>> = Vec::new();
        for brut in region.iter() {
            // **On filtre AVANT d'inflater.** Le filtre était posé après le
            // scan : une région bâtie porte 256 chunks, donc lire UNE section
            // en décompressait 256. Mesuré sur la fixture de terrain, une
            // section décodée coûtait 17,5 ms là où les octets de la région
            // s'obtenaient en 0,2 — tout le reste était du travail jeté.
            //
            // L'index donne les coordonnées sans rien décompresser. Le
            // CONTENU reste juge — un `.mca` porte ses propres coordonnées, et
            // c'est ce qui rend lisible un fichier mal nommé — mais il ne peut
            // trancher que pour les chunks qu'on a ouverts. Un chunk rangé à
            // un index qui ment sur sa place serait donc sauté ; il serait
            // aussi illisible par le jeu.
            let approx = ChunkPos {
                x: pos.x * 32 + (brut.index % 32) as i32,
                z: pos.z * 32 + (brut.index / 32) as i32,
            };
            if !dans(approx) || !garder(approx) {
                continue;
            }
            bilan.decompresses += 1;
            // **Une charge DÉPORTÉE vit dans son `.mcc`** : l'en-tête ne porte
            // qu'un talon vide. Ce chemin-ci l'oubliait — le jeu déporte tout
            // chunk de plus d'un mégaoctet compressé, et il s'affichait
            // « illisible » pendant que les opérations, qui le résolvent, le
            // lisaient très bien. Le nom vient de la place du chunk, comme le
            // jeu le forme.
            let charge = if brut.needs_external() {
                let nom = external_file_name(approx.x, approx.z);
                match src.read_external(dim, folder, &nom) {
                    Ok(b) => Charge::Deportee(b),
                    Err(_) => {
                        bilan.illisible(1, || {
                            format!(
                                "chunk ({}, {}) : sa charge est déportée dans {nom}, \
                                 introuvable",
                                approx.x, approx.z
                            )
                        });
                        continue;
                    }
                }
            } else {
                Charge::EnPlace(&brut.payload)
            };
            travaux.push(Travail {
                approx,
                index: brut.index,
                compression: brut.compression,
                charge,
            });
        }
        // ── Le décodage, parallèle, et la fusion, dans l'ordre des chunks.
        for lot in travaux.chunks(LOT) {
            let (lus, fentes) = decoder_lot(lot, pos, (ymin, ymax));
            let mut tables: Vec<Vec<Option<StateId>>> = vec![Vec::new(); fentes.len()];
            for lu in lus {
                let ChunkLu { fente, issue } = lu;
                let (chunk, incomplet, sections) = match issue {
                    Issue::Illisible(raison) => {
                        bilan.illisible(1, || raison);
                        continue;
                    }
                    Issue::Lu {
                        chunk,
                        incomplet,
                        sections,
                    } => (chunk, incomplet, sections),
                };
                if !dans(chunk) || !garder(chunk) {
                    continue;
                }
                if incomplet {
                    bilan.incomplets += 1;
                    continue;
                }
                bilan.chunks += 1;
                let mut global = |id: StateId| -> StateId {
                    let table = &mut tables[fente];
                    if let Some(Some(g)) = table.get(id as usize) {
                        return *g;
                    }
                    let nom = fentes[fente]
                        .resolve(id)
                        .expect("un état décodé se résout dans sa table");
                    let g = interner.intern(nom);
                    if table.len() <= id as usize {
                        table.resize(id as usize + 1, None);
                    }
                    table[id as usize] = Some(g);
                    g
                };
                for s in sections {
                    match s {
                        SectionDecodee::SansBlocs => bilan.sans_blocs += 1,
                        SectionDecodee::HorsHauteur => {}
                        SectionDecodee::Illisible(y) => bilan.illisible(1, || {
                            format!(
                                "chunk ({}, {}), section {y} : blocs tronqués ou malformés",
                                chunk.x, chunk.z
                            )
                        }),
                        SectionDecodee::Lue {
                            mut section,
                            biomes,
                        } => {
                            bilan.sections += 1;
                            // Les états dans l'ordre où la lecture
                            // séquentielle les internait : la palette, puis
                            // les biomes de la même section.
                            for id in section.palette.iter_mut() {
                                *id = global(*id);
                            }
                            let biomes = biomes.map(|(palette, idx)| {
                                bilan.avec_biomes += 1;
                                let palette: Vec<StateId> =
                                    palette.into_iter().map(&mut global).collect();
                                idx.iter()
                                    .map(|&k| palette.get(k as usize).copied().unwrap_or(0))
                                    .collect()
                            });
                            poser(SectionLue {
                                chunk,
                                section,
                                biomes,
                            });
                        }
                    }
                }
            }
        }
    }
    bilan
}

/// Chunks décodés d'un coup, avant de passer la main à `poser` : assez pour
/// occuper les fils, assez peu pour que ce qui attend tienne en quelques
/// mégaoctets.
const LOT: usize = 64;

/// La charge compressée d'un chunk : dans le `.mca`, ou lue dans son `.mcc`.
enum Charge<'a> {
    EnPlace(&'a [u8]),
    Deportee(Vec<u8>),
}

struct Travail<'a> {
    approx: ChunkPos,
    index: u16,
    compression: tf_anvil::Compression,
    charge: Charge<'a>,
}

/// Une section, telle qu'un fil de travail l'a trouvée — ses états dans
/// l'interner de SA fente.
enum SectionDecodee {
    SansBlocs,
    HorsHauteur,
    Illisible(i8),
    Lue {
        section: Section,
        /// La palette des biomes et ses 64 indices, étalés à la fusion.
        biomes: Option<(Vec<StateId>, Box<[u16]>)>,
    },
}

enum Issue {
    Illisible(String),
    Lu {
        chunk: ChunkPos,
        incomplet: bool,
        sections: Vec<SectionDecodee>,
    },
}

struct ChunkLu {
    /// La fente — l'interner — où ses états sont numérotés.
    fente: usize,
    issue: Issue,
}

/// **Un lot de chunks, décodé sur tous les fils.** Chaque fil décode dans
/// l'interner de sa fente : aucun verrou n'est disputé, et ses tables restent
/// chaudes d'un chunk à l'autre. Rend les chunks dans l'ordre du lot, et les
/// interners où leurs états sont numérotés.
fn decoder_lot(
    lot: &[Travail<'_>],
    region: RegionPos,
    hauteur: (i32, i32),
) -> (Vec<ChunkLu>, Vec<Interner>) {
    use rayon::prelude::*;
    use std::sync::Mutex;
    // Un ou deux chunks — un remaillage après une édition — se décodent sur
    // place : réveiller les fils coûterait plus que le travail.
    if lot.len() <= 2 {
        let mut local = Interner::new();
        let lus = lot
            .iter()
            .map(|t| ChunkLu {
                fente: 0,
                issue: decoder_chunk(t, region, hauteur, &mut local),
            })
            .collect();
        return (lus, vec![local]);
    }
    let fentes: Vec<Mutex<Interner>> = (0..rayon::current_num_threads().max(1))
        .map(|_| Mutex::new(Interner::new()))
        .collect();
    let lus: Vec<ChunkLu> = lot
        .par_iter()
        .map(|t| {
            let fente = rayon::current_thread_index().unwrap_or(0) % fentes.len();
            let mut local = fentes[fente].lock().unwrap_or_else(|e| e.into_inner());
            ChunkLu {
                fente,
                issue: decoder_chunk(t, region, hauteur, &mut local),
            }
        })
        .collect();
    let fentes = fentes
        .into_iter()
        .map(|m| m.into_inner().unwrap_or_else(|e| e.into_inner()))
        .collect();
    (lus, fentes)
}

/// Ce qu'un chunk porte, décodé dans `interner` : rien n'est décidé ici que
/// la fusion ne puisse refaire — le filtre sur le contenu et le bilan se
/// tiennent là-bas, dans l'ordre.
fn decoder_chunk(
    t: &Travail<'_>,
    region: RegionPos,
    (ymin, ymax): (i32, i32),
    interner: &mut Interner,
) -> Issue {
    let charge: &[u8] = match &t.charge {
        Charge::EnPlace(c) => c,
        Charge::Deportee(c) => c,
    };
    let inflated = match inflate(charge, t.compression) {
        Ok(i) => i,
        Err(e) => return Issue::Illisible(format!("chunk ({}, {}) : {e}", t.approx.x, t.approx.z)),
    };
    let Ok(sc) = scan(&inflated) else {
        return Issue::Illisible(format!(
            "chunk ({}, {}) : NBT tronqué ou malformé",
            t.approx.x, t.approx.z
        ));
    };
    let chunk = coordonnees(&sc, region, t.index);
    if sc.incomplet {
        return Issue::Lu {
            chunk,
            incomplet: true,
            sections: Vec::new(),
        };
    }
    let sections = sc
        .sections
        .iter()
        .map(|s| {
            if s.spans.is_none() {
                return SectionDecodee::SansBlocs;
            }
            // **La HAUTEUR de la sélection compte aussi.** Elle était
            // ignorée : lire une section en décodait toutes celles de son
            // chunk, biomes compris. Sur un monde 1.18 c'est vingt-quatre
            // sections pour une.
            if (s.y as i32) < ymin || (s.y as i32) > ymax {
                return SectionDecodee::HorsHauteur;
            }
            match decode_section(&inflated, &sc, s, interner) {
                Ok(Some(section)) => {
                    // Les biomes sont une SECONDE palette. On les lit ici
                    // parce que le chunk est déjà inflaté et balayé : les
                    // relire plus tard coûterait un second passage complet
                    // sur la save.
                    let biomes = match tf_anvil::decode_biomes(&inflated, s, interner) {
                        Ok(Some(b)) => {
                            let idx = b.unpack();
                            Some((b.palette, idx))
                        }
                        _ => None,
                    };
                    SectionDecodee::Lue { section, biomes }
                }
                Ok(None) => SectionDecodee::SansBlocs,
                Err(_) => SectionDecodee::Illisible(s.y),
            }
        })
        .collect();
    Issue::Lu {
        chunk,
        incomplet: false,
        sections,
    }
}

/// Les coordonnées MONDE d'un chunk : celles de son contenu, et son index dans
/// l'en-tête en dernier recours.
///
/// Un `.mca` porte ses propres coordonnées ; le nom du fichier est une
/// métadonnée qui peut mentir. Mais un chunk d'avant 1.18 peut ne pas les
/// écrire — d'où le repli sur la position du chunk dans sa région, qui est
/// exacte tant que le fichier est à sa place.
fn coordonnees(sc: &tf_anvil::ChunkScan, region: RegionPos, index: u16) -> ChunkPos {
    ChunkPos {
        x: sc
            .x_pos
            .unwrap_or_else(|| region.x * 32 + (index % 32) as i32),
        z: sc
            .z_pos
            .unwrap_or_else(|| region.z * 32 + (index / 32) as i32),
    }
}
