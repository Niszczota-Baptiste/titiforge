//! **Le recensement compte ce que `//copy` copie** — au bloc près.
//!
//! C'est une stratégie rapide (une section homogène en O(1), une section
//! couverte sans une coordonnée) : elle se croise au chemin LENT, sur les
//! mêmes données, et le compte doit être exact état par état. Deux chemins
//! lents servent : `Section::get` case par case pour une section, et
//! `copier_dans` pour un monde — qui lit les régions, les chunks déportés et
//! les chunks inachevés par sa propre route.

use std::collections::BTreeMap;

use tf_anvil::{bits_for, Interner, Packing, Section, StateId, VOL};
use tf_bench::{avec_statut, region, Terrain};
use tf_ops::edition::copier_dans;
use tf_ops::recensement::{compter_section, recenser, Comptage, Recensement};
use tf_ops::{Ensemble, Forme};
use tf_world::coords::{BBox, BlockPos, RegionPos, SectionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

/// Un générateur à congruence : déterministe, sans dépendance.
struct Lcg(u64);
impl Lcg {
    fn suivant(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn sous(&mut self, n: u64) -> u64 {
        self.suivant() % n
    }
}

// ── une section ─────────────────────────────────────────────────────────────

fn section(indices: &[u16], palette: &[StateId]) -> Section {
    let mut s = Section {
        y: 0,
        palette: palette.to_vec(),
        bits: bits_for(palette.len()),
        data: Box::new([]),
        packing: Packing::NoStraddle,
    };
    s.repack(indices);
    s
}

/// Le chemin LENT d'une section : chaque case par `Section::get`, qui lit
/// ses bits sans passer par le dépack du chemin rapide.
fn lent(s: &Section, pos: SectionPos, sel: &BBox, forme: &Forme) -> BTreeMap<StateId, u64> {
    let mut m = BTreeMap::new();
    let o = pos.min_block();
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                let p = BlockPos::new(o.x + x as i32, o.y + y as i32, o.z + z as i32);
                if !sel.contains(p) || !forme.contient(p.x, p.y, p.z) {
                    continue;
                }
                if let Some(id) = s.get(x, y, z) {
                    *m.entry(id).or_default() += 1;
                }
            }
        }
    }
    m
}

fn rapide(
    s: &Section,
    pos: SectionPos,
    sel: &BBox,
    forme: &Forme,
) -> (BTreeMap<StateId, u64>, Comptage) {
    let mut tampon = vec![0u16; VOL];
    let mut comptes = Vec::new();
    let c = compter_section(s, pos, sel, forme, &mut tampon, &mut comptes);
    let m = comptes
        .iter()
        .enumerate()
        .filter(|&(_, &n)| n > 0)
        .map(|(id, &n)| (id as StateId, n))
        .collect();
    (m, c)
}

/// Une section bariolée sur `palette`, déterministe.
fn bariolee(palette: &[StateId], graine: u64) -> Section {
    let mut g = Lcg(graine);
    let idx: Vec<u16> = (0..VOL)
        .map(|_| g.sous(palette.len() as u64) as u16)
        .collect();
    section(&idx, palette)
}

/// **Chaque section, chaque sélection, chaque forme : le même compte que le
/// chemin lent**, et chaque manière de compter au moins une fois — sans
/// quoi le croisement ne prouverait rien de la manière qui manque.
#[test]
fn une_section_se_compte_comme_case_par_case() {
    let pos = SectionPos::new(1, -2, 3);
    let o = pos.min_block();
    let mut g = Lcg(7);
    let mut vues = BTreeMap::new();
    for essai in 0..400u64 {
        // Homogène, bariolée, à doublons dans la palette.
        let s = match essai % 3 {
            0 => Section::uniform(0, 5),
            1 => bariolee(&[1, 2, 3, 4], essai),
            _ => bariolee(&[1, 2, 1, 3, 2], essai),
        };
        // Toute la section, une bordure, une boîte qui la déborde.
        let a = |g: &mut Lcg| g.sous(24) as i32 - 4;
        let sel = match essai % 4 {
            0 => boite((o.x, o.y, o.z), (o.x + 15, o.y + 15, o.z + 15)),
            1 => boite((o.x - 3, o.y - 9, o.z - 1), (o.x + 40, o.y + 30, o.z + 16)),
            _ => {
                let (x0, y0, z0) = (o.x + a(&mut g), o.y + a(&mut g), o.z + a(&mut g));
                boite(
                    (x0, y0, z0),
                    (
                        x0 + g.sous(20) as i32,
                        y0 + g.sous(20) as i32,
                        z0 + g.sous(20) as i32,
                    ),
                )
            }
        };
        let forme = match essai % 5 {
            0 | 1 => Forme::Boite,
            2 => Forme::Ellipsoide {
                centre: [o.x + 8, o.y + 8, o.z + 8],
                rayons: [3.0 + g.sous(14) as f64, 2.0 + g.sous(12) as f64, 30.0],
            },
            3 => Forme::Ellipsoide {
                centre: [o.x + 8, o.y + 8, o.z + 8],
                rayons: [40.0, 40.0, 40.0],
            },
            _ => {
                let cases: Ensemble = (0..300)
                    .map(|_| {
                        BlockPos::new(
                            o.x + g.sous(18) as i32 - 1,
                            o.y + g.sous(18) as i32 - 1,
                            o.z + g.sous(18) as i32 - 1,
                        )
                    })
                    .collect();
                Forme::cases(cases)
            }
        };
        let (m, c) = rapide(&s, pos, &sel, &forme);
        assert_eq!(m, lent(&s, pos, &sel, &forme), "essai {essai} ({c:?})");
        *vues.entry(format!("{c:?}")).or_insert(0) += 1;
    }
    for c in ["Homogene", "Entiere", "Bordee"] {
        assert!(vues.contains_key(c), "jamais compté en {c} : {vues:?}");
    }
}

/// **La manière de compter suit ce que la section et la sélection sont** :
/// homogène dans la forme, O(1) — même bordée par une boîte, puisque la boîte
/// se compte sans la parcourir ; couverte, ses indices ; coupée, case par
/// case ; hors de la sélection ou de la forme, rien.
#[test]
fn la_maniere_de_compter_suit_la_section() {
    let pos = SectionPos::new(0, 0, 0);
    let toute = boite((0, 0, 0), (15, 15, 15));
    let bord = boite((1, 0, 0), (15, 15, 15));
    let loin = boite((100, 0, 0), (120, 15, 15));
    let homogene = Section::uniform(0, 4);
    let bariolee = bariolee(&[1, 2, 3], 3);
    let coupee = Forme::Ellipsoide {
        centre: [8, 8, 8],
        rayons: [5.0, 5.0, 5.0],
    };
    let ailleurs = Forme::Ellipsoide {
        centre: [100, 100, 100],
        rayons: [2.0, 2.0, 2.0],
    };
    let c = |s: &Section, sel: &BBox, f: &Forme| rapide(s, pos, sel, f).1;
    assert_eq!(c(&homogene, &toute, &Forme::Boite), Comptage::Homogene);
    assert_eq!(c(&homogene, &bord, &Forme::Boite), Comptage::Homogene);
    assert_eq!(c(&homogene, &toute, &coupee), Comptage::Bordee);
    assert_eq!(c(&bariolee, &toute, &Forme::Boite), Comptage::Entiere);
    assert_eq!(c(&bariolee, &bord, &Forme::Boite), Comptage::Bordee);
    assert_eq!(c(&bariolee, &toute, &coupee), Comptage::Bordee);
    assert_eq!(c(&bariolee, &loin, &Forme::Boite), Comptage::Rien);
    assert_eq!(c(&bariolee, &toute, &ailleurs), Comptage::Rien);
    assert_eq!(c(&homogene, &loin, &Forme::Boite), Comptage::Rien);
    // Et ce qu'elle compte : 4 096 cases de l'état, puis une colonne de moins.
    assert_eq!(rapide(&homogene, pos, &toute, &Forme::Boite).0[&4], 4096);
    assert_eq!(
        rapide(&homogene, pos, &bord, &Forme::Boite).0[&4],
        4096 - 256
    );
}

/// **Deux entrées de palette du même état comptent ensemble** : c'est
/// l'état qu'on compte, jamais l'entrée — l'étage palette ne dédoublonne
/// pas, et une liste de matériaux qui donnerait deux lignes « pierre » de
/// moitié chacune serait fausse deux fois.
#[test]
fn deux_entrees_du_meme_etat_comptent_ensemble() {
    let mut idx = vec![0u16; VOL];
    for (i, v) in idx.iter_mut().enumerate() {
        *v = (i % 3) as u16;
    }
    let s = section(&idx, &[7, 9, 7]);
    let toute = boite((0, 0, 0), (15, 15, 15));
    let (m, c) = rapide(&s, SectionPos::new(0, 0, 0), &toute, &Forme::Boite);
    assert_eq!(c, Comptage::Entiere);
    assert_eq!(m.get(&7), Some(&(4096 - 1365)));
    assert_eq!(m.get(&9), Some(&1365));
    assert_eq!(m.len(), 2);
}

/// **Un indice hors palette n'est pas une case** — et ne tue pas le
/// processus. `bits` se déduit de la palette : deux entrées se lisent sur
/// quatre bits, seize valeurs pour deux valides, et un fichier corrompu en
/// porte. `//copy` y laisse de l'air ; le recensement ne le compte pas.
#[test]
fn un_indice_hors_palette_ne_se_compte_pas() {
    let mut s = section(&[0; VOL], &[1, 2]);
    let mut idx = vec![1u16; VOL];
    idx[100] = 7;
    idx[4000] = 3;
    s.repack(&idx);
    let pos = SectionPos::new(0, 0, 0);
    for sel in [
        boite((0, 0, 0), (15, 15, 15)),
        boite((0, 0, 0), (14, 15, 15)),
    ] {
        let (m, _) = rapide(&s, pos, &sel, &Forme::Boite);
        assert_eq!(m, lent(&s, pos, &sel, &Forme::Boite));
        let n: u64 = m.values().sum();
        assert_eq!(n, sel.volume() as u64 - 2, "{sel:?}");
    }
}

// ── un monde ────────────────────────────────────────────────────────────────

fn staging_de(octets: Vec<u8>) -> Staging<MemorySource, MemorySource> {
    let m = MemorySource::new();
    m.put_region(SURFACE, Folder::Region, ZERO, octets);
    // Une copie de travail en LECTURE SEULE : la moindre écriture ferait
    // échouer le recensement — c'est ce qui prouve qu'il n'en fait aucune.
    Staging::new(m, MemorySource::en_lecture_seule())
}

/// Le chemin LENT d'un monde : `//copy` de la sélection, puis chaque case
/// de la forme comptée sous son nom.
fn par_la_copie(
    st: &Staging<MemorySource, MemorySource>,
    sel: &BBox,
    forme: &Forme,
) -> BTreeMap<String, u64> {
    let mut i = Interner::new();
    let p = copier_dans(st, &SURFACE, Folder::Region, sel, forme, &mut i).unwrap();
    let [sx, sy, sz] = p.taille;
    let mut m = BTreeMap::new();
    for y in 0..sy {
        for z in 0..sz {
            for x in 0..sx {
                let (wx, wy, wz) = (
                    sel.min.x + x as i32,
                    sel.min.y + y as i32,
                    sel.min.z + z as i32,
                );
                if !forme.contient(wx, wy, wz) {
                    continue;
                }
                let id = p.get(x, y, z).unwrap();
                *m.entry(i.resolve(id).unwrap().to_string()).or_default() += 1;
            }
        }
    }
    m
}

/// Les cases d'une boîte.
fn cases_de(b: &BBox) -> impl Iterator<Item = BlockPos> + '_ {
    (b.min.y..=b.max.y).flat_map(move |y| {
        (b.min.z..=b.max.z)
            .flat_map(move |z| (b.min.x..=b.max.x).map(move |x| BlockPos::new(x, y, z)))
    })
}

fn en_table(r: &Recensement) -> BTreeMap<String, u64> {
    r.etats.iter().cloned().collect()
}

/// **Sur un vrai terrain, le recensement compte exactement ce que la copie
/// copie** — sélections alignées ou non, boîtes, sphères et cases libres,
/// qui traversent des chunks et les sections d'air du dessus.
#[test]
fn un_monde_se_recense_comme_il_se_copie() {
    let st = staging_de(region(&Terrain::petite()));
    let mut g = Lcg(11);
    let mut sections = [0u64; 3];
    for essai in 0..24 {
        // Dans le terrain de la fixture : x, z ∈ [0, 255], y ∈ [−64, 127].
        let (x0, z0) = (g.sous(200) as i32, g.sous(200) as i32);
        let y0 = -64 + g.sous(150) as i32;
        let sel = if essai % 4 == 0 {
            // Alignée sur les sections : l'étage entier et l'homogène.
            let (cx, cz) = (x0 / 16 * 16, z0 / 16 * 16);
            boite((cx, -64, cz), (cx + 31, 127, cz + 15))
        } else {
            boite(
                (x0, y0, z0),
                (
                    x0 + 1 + g.sous(40) as i32,
                    (y0 + 1 + g.sous(60) as i32).min(127),
                    z0 + 1 + g.sous(40) as i32,
                ),
            )
        };
        let centre = [
            (sel.min.x + sel.max.x) / 2,
            (sel.min.y + sel.max.y) / 2,
            (sel.min.z + sel.max.z) / 2,
        ];
        let forme = match essai % 3 {
            0 => Forme::Boite,
            1 => Forme::Ellipsoide {
                centre,
                rayons: [9.0, 7.0, 12.0],
            },
            _ => Forme::cases(
                cases_de(&sel)
                    .filter(|p| (p.x * 7 + p.y * 3 + p.z * 5).rem_euclid(4) == 0)
                    .collect::<Ensemble>(),
            ),
        };
        let mut i = Interner::new();
        let r = recenser(&st, &SURFACE, &sel, &forme, &mut i).unwrap();
        assert_eq!(
            en_table(&r),
            par_la_copie(&st, &sel, &forme),
            "essai {essai}"
        );
        assert_eq!(r.chunks_absents, 0);
        for (a, b) in sections.iter_mut().zip(r.sections) {
            *a += b;
        }
    }
    assert!(sections.iter().all(|&n| n > 0), "{sections:?}");
}

/// **Une section couverte de bout en bout ne se parcourt pas case par
/// case** : sur un chunk entier, de −64 à 127, trois sections d'air se
/// comptent en O(1) et les neuf de pierre par leurs indices. Décalée d'un
/// bloc, la pierre se compte case par case, et l'air toujours en O(1) :
/// une boîte se compte sans la parcourir.
#[test]
fn une_selection_alignee_ne_compte_rien_case_par_case() {
    let st = staging_de(region(&Terrain::petite()));
    let mut i = Interner::new();
    let alignee = recenser(
        &st,
        &SURFACE,
        &boite((0, -64, 0), (15, 127, 15)),
        &Forme::Boite,
        &mut i,
    )
    .unwrap();
    assert_eq!(alignee.sections, [3, 9, 0]);
    assert_eq!(alignee.cases(), 16 * 16 * 192);
    let decalee = recenser(
        &st,
        &SURFACE,
        &boite((1, -64, 0), (15, 127, 15)),
        &Forme::Boite,
        &mut i,
    )
    .unwrap();
    assert_eq!(decalee.sections, [3, 0, 9]);
    assert_eq!(decalee.cases(), 15 * 16 * 192);
}

/// **L'ordre ne dépend que du contenu** : par cases décroissantes, puis par
/// clé — jamais l'ordre dans lequel les sections ont été lues.
#[test]
fn les_etats_sont_ranges_par_ce_qu_ils_comptent() {
    let st = staging_de(region(&Terrain::petite()));
    let mut i = Interner::new();
    let r = recenser(
        &st,
        &SURFACE,
        &boite((3, -64, 3), (70, 100, 41)),
        &Forme::Boite,
        &mut i,
    )
    .unwrap();
    assert!(r.etats.len() > 3, "{:?}", r.etats);
    for w in r.etats.windows(2) {
        assert!(
            w[0].1 > w[1].1 || (w[0].1 == w[1].1 && w[0].0 < w[1].0),
            "{w:?}"
        );
    }
    // Un interner qui a déjà vu d'autres états numérote autrement, et range
    // pareil.
    let mut j = Interner::new();
    for k in [
        "minecraft:granite",
        "minecraft:diorite",
        "minecraft:air",
        "x:y",
    ] {
        j.intern(k);
    }
    let s = recenser(
        &st,
        &SURFACE,
        &boite((3, -64, 3), (70, 100, 41)),
        &Forme::Boite,
        &mut j,
    )
    .unwrap();
    assert_eq!(r, s);
}

/// **Ce qui n'existe pas n'est pas compté, et se COMPTE à part** : une
/// région absente, un chunk que le jeu n'a pas fini de générer. `//copy` y
/// met de l'air ; le recensement n'y compte rien, et dit combien de chunks
/// n'avaient rien à lire.
#[test]
fn ce_qui_n_existe_pas_se_dit_a_part() {
    // À cheval sur la région −1 (absente) et la région 0 : quatre chunks
    // de x < 0, deux de x ≥ 0.
    let st = staging_de(region(&Terrain::petite()));
    let mut i = Interner::new();
    let sel = boite((-64, -64, 0), (31, -60, 15));
    let r = recenser(&st, &SURFACE, &sel, &Forme::Boite, &mut i).unwrap();
    assert_eq!(r.chunks_absents, 4);
    assert_eq!(r.cases(), 32 * 5 * 16);

    // Un chunk à mi-génération : de l'air pour le jeu, rien pour la liste.
    let inacheve = avec_statut(
        &region(&Terrain::petite()),
        0,
        0,
        &[(1, 0)],
        "minecraft:features",
    );
    let st = staging_de(inacheve);
    let r = recenser(
        &st,
        &SURFACE,
        &boite((0, -64, 0), (31, 0, 15)),
        &Forme::Boite,
        &mut i,
    )
    .unwrap();
    assert_eq!(r.chunks_absents, 1);
    assert_eq!(r.cases(), 16 * 65 * 16);
    let copie = par_la_copie(&st, &boite((16, -64, 0), (31, 0, 15)), &Forme::Boite);
    assert_eq!(copie.keys().collect::<Vec<_>>(), ["minecraft:air"]);
}

/// **Une charge illisible est une ERREUR, jamais de l'air** — et seulement
/// si la sélection la touche. Comptée comme du vide, elle donnerait une liste
/// fausse que rien ne signale ; comptée comme absente, elle passerait pour
/// un chunk que le jeu n'a pas généré.
#[test]
fn une_charge_illisible_est_une_erreur() {
    let mut octets = region(&Terrain::petite());
    // L'en-tête dit où commence le chunk (0, 0) ; son cinquième octet est
    // sa compression — 99 n'en est aucune.
    let secteur = u32::from_be_bytes([0, octets[0], octets[1], octets[2]]) as usize;
    octets[secteur * 4096 + 4] = 99;
    let st = staging_de(octets);
    let mut i = Interner::new();
    let dessus = boite((0, -64, 0), (15, 0, 15));
    assert!(
        recenser(&st, &SURFACE, &dessus, &Forme::Boite, &mut i).is_err(),
        "le chunk abîmé, dans la sélection"
    );
    let a_cote = boite((16, -64, 0), (31, 0, 15));
    let r = recenser(&st, &SURFACE, &a_cote, &Forme::Boite, &mut i).unwrap();
    assert_eq!((r.cases(), r.chunks_absents), (16 * 65 * 16, 0), "à côté");
}

/// Une région dont le chunk (0, 0) porte, en plus de son terrain, un
/// tableau d'octets incompressible — assez pour que l'écrivain le DÉPORTE
/// dans un `c.0.0.mcc`, comme le jeu une ferme à objets.
fn avec_un_chunk_deporte() -> (Vec<u8>, Vec<(String, Vec<u8>)>) {
    use tf_anvil::region::{read, write};
    let octets = region(&Terrain::petite());
    let mut r = read(&octets, 0, 0).unwrap();
    let brut = r.slots[0].as_mut().unwrap();
    let mut nbt = tf_anvil::inflate(&brut.payload, brut.compression).unwrap();
    let fin = nbt.pop();
    assert_eq!(fin, Some(0), "le compound racine se termine par TAG_End");
    let mut g = Lcg(3);
    let lest: Vec<u8> = (0..1_300_000).map(|_| g.suivant() as u8).collect();
    nbt.push(7); // TAG_Byte_Array
    nbt.extend_from_slice(&4u16.to_be_bytes());
    nbt.extend_from_slice(b"lest");
    nbt.extend_from_slice(&(lest.len() as i32).to_be_bytes());
    nbt.extend_from_slice(&lest);
    nbt.push(0);
    brut.payload = std::borrow::Cow::Owned(tf_anvil::deflate(&nbt, brut.compression).unwrap());
    let out = write(&r).unwrap();
    let externes: Vec<(String, Vec<u8>)> = out
        .external
        .into_iter()
        .map(|f| (f.name, f.bytes))
        .collect();
    (out.region, externes)
}

/// **Un chunk DÉPORTÉ se lit dans son `.mcc`** — par le recensement comme
/// par la copie. Sa charge arrive vide dans la région : l'oublier ferait
/// lire de l'air à la place du plus gros chunk de la sélection.
#[test]
fn un_chunk_deporte_se_recense_et_se_copie_comme_les_autres() {
    let (octets, externes) = avec_un_chunk_deporte();
    assert_eq!(
        externes.len(),
        1,
        "le test ne prouve rien sans chunk déporté"
    );
    let m = MemorySource::new();
    m.put_region(SURFACE, Folder::Region, ZERO, octets);
    for (nom, b) in &externes {
        m.put_external(SURFACE, Folder::Region, nom, b.clone());
    }
    let deporte = Staging::new(m, MemorySource::en_lecture_seule());
    let en_ligne = staging_de(region(&Terrain::petite()));
    let sel = boite((0, -64, 0), (20, 30, 15));
    let mut i = Interner::new();
    let a = recenser(&deporte, &SURFACE, &sel, &Forme::Boite, &mut i).unwrap();
    let b = recenser(&en_ligne, &SURFACE, &sel, &Forme::Boite, &mut i).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.chunks_absents, 0);
    assert_eq!(
        par_la_copie(&deporte, &sel, &Forme::Boite),
        par_la_copie(&en_ligne, &sel, &Forme::Boite)
    );
}

/// **Des cases déjà lues se recensent par leurs noms**, et ce que l'interner
/// ne connaît pas — le marqueur des cases hors forme — n'est pas une case.
#[test]
fn des_cases_lues_se_recensent_par_leurs_noms() {
    let mut i = Interner::new();
    let pierre = i.intern("minecraft:stone");
    let terre = i.intern("minecraft:dirt");
    let r = Recensement::des_cases(
        [pierre, terre, StateId::MAX, pierre, 999, terre, pierre],
        &i,
    );
    assert_eq!(
        r.etats,
        [
            ("minecraft:stone".to_string(), 3),
            ("minecraft:dirt".to_string(), 2)
        ]
    );
    assert_eq!(r.cases(), 5);
    assert_eq!(r.sections, [0, 0, 0]);
}
