//! La BAGUETTE MAGIQUE — les blocs reliés à celui qu'on clique.
//!
//! La diffusion se croise à une diffusion LENTE écrite autrement (ensembles
//! de positions, voisins recalculés à chaque pas, distances tenues à part) ;
//! puis le clic entier se joue sur une vraie copie de travail, où l'on pose
//! d'abord ce qu'on va cliquer.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use tf_anvil::{Interner, StateId};
use tf_bench::{region, Terrain};
use tf_ops::baguette::{baguette, boite_lue, diffuser, Critere, Reglage, Voisinage};
use tf_ops::edition::appliquer;
use tf_ops::plan::Plan;
use tf_ops::presse::Presse;
use tf_ops::{Masque, Motif};
use tf_world::coords::{BBox, BlockPos, Height, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

struct Graine(u64);

impl Graine {
    fn suivant(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn entre(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.suivant() % (hi - lo + 1) as u64) as i32
    }
}

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(p(a.0, a.1, a.2), p(b.0, b.1, b.2))
}

fn poser(x: &mut Presse, c: (u32, u32, u32), id: StateId) {
    let i = x.index(c.0, c.1, c.2).unwrap();
    x.blocs[i] = id;
}

/// La diffusion lente : positions en ensemble, voisins recalculés, et la
/// DISTANCE de chaque case au départ.
fn diffusion_lente(
    x: &Presse,
    depart: (i32, i32, i32),
    accepte: &dyn Fn(StateId) -> bool,
    coins: bool,
) -> BTreeMap<(i32, i32, i32), u32> {
    let [sx, sy, sz] = x.taille;
    let lire = |c: (i32, i32, i32)| -> Option<StateId> {
        if c.0 < 0 || c.1 < 0 || c.2 < 0 {
            return None;
        }
        let (u, v, w) = (c.0 as u32, c.1 as u32, c.2 as u32);
        (u < sx && v < sy && w < sz).then(|| x.get(u, v, w).unwrap())
    };
    let mut dist = BTreeMap::new();
    if !lire(depart).is_some_and(accepte) {
        return dist;
    }
    dist.insert(depart, 0);
    let mut file = VecDeque::from([depart]);
    while let Some(c) = file.pop_front() {
        let d = dist[&c];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let pas = (dx != 0) as u8 + (dy != 0) as u8 + (dz != 0) as u8;
                    if pas == 0 || (!coins && pas > 1) {
                        continue;
                    }
                    let n = (c.0 + dx, c.1 + dy, c.2 + dz);
                    if !dist.contains_key(&n) && lire(n).is_some_and(accepte) {
                        dist.insert(n, d + 1);
                        file.push_back(n);
                    }
                }
            }
        }
    }
    dist
}

fn tirer_presse(g: &mut Graine, taille: [u32; 3], etats: u32, plein: u64) -> Presse {
    let mut x = Presse::uniforme(taille, 0);
    for b in x.blocs.iter_mut() {
        *b = if g.suivant() % 100 < plein {
            1 + (g.suivant() % etats as u64) as StateId
        } else {
            0
        };
    }
    x
}

// ─── La diffusion pure ───────────────────────────────────────────────────

#[test]
fn la_diffusion_suit_la_reference_dans_les_deux_voisinages() {
    let mut g = Graine(0xba6e77e);
    for essai in 0..200 {
        let taille = [
            g.entre(3, 14) as u32,
            g.entre(3, 10) as u32,
            g.entre(3, 14) as u32,
        ];
        let x = tirer_presse(&mut g, taille, 3, 30 + essai % 50);
        let cible = 1 + (essai % 3) as StateId;
        let accepte = move |id: StateId| id == cible || (essai % 4 == 0 && id != 0);
        let depart = (
            g.entre(0, taille[0] as i32 - 1),
            g.entre(0, taille[1] as i32 - 1),
            g.entre(0, taille[2] as i32 - 1),
        );
        // Un repère quelconque : l'extrait commence ailleurs qu'en zéro.
        let origine = p(-37, 12, 1000);
        for (voisinage, coins) in [(Voisinage::Faces, false), (Voisinage::Tout, true)] {
            let lent = diffusion_lente(&x, depart, &accepte, coins);
            let d = diffuser(
                &x,
                origine,
                p(
                    origine.x + depart.0,
                    origine.y + depart.1,
                    origine.z + depart.2,
                ),
                &accepte,
                voisinage,
                u64::MAX,
            );
            let vu: BTreeSet<(i32, i32, i32)> = d
                .cases
                .cases()
                .map(|c| (c.x - origine.x, c.y - origine.y, c.z - origine.z))
                .collect();
            let attendu: BTreeSet<(i32, i32, i32)> = lent.keys().copied().collect();
            assert_eq!(vu, attendu, "essai {essai}, {voisinage:?}");
            assert!(!d.tronquee);
            // Coupée ⟺ une case prise touche le bord de l'extrait.
            let au_bord = attendu.iter().any(|c| {
                c.0 == 0
                    || c.1 == 0
                    || c.2 == 0
                    || c.0 == taille[0] as i32 - 1
                    || c.1 == taille[1] as i32 - 1
                    || c.2 == taille[2] as i32 - 1
            });
            assert_eq!(d.coupee, au_bord, "essai {essai}, {voisinage:?}");
        }
    }
}

#[test]
fn deux_blocs_par_un_coin_ne_se_continuent_que_par_les_coins() {
    let mut x = Presse::uniforme([4, 4, 4], 0);
    poser(&mut x, (1, 1, 1), 7);
    poser(&mut x, (2, 2, 2), 7); // par un sommet seulement
    poser(&mut x, (1, 2, 0), 7); // par une arête de (1, 1, 1)
    let accepte = |id: StateId| id == 7;
    let n = |v| {
        diffuser(&x, p(0, 0, 0), p(1, 1, 1), &accepte, v, 100)
            .cases
            .len()
    };
    assert_eq!(n(Voisinage::Faces), 1);
    assert_eq!(n(Voisinage::Tout), 3);
}

#[test]
fn une_diffusion_tronquee_garde_les_cases_les_plus_proches() {
    let mut g = Graine(0x11a17e);
    for essai in 0..60 {
        let x = tirer_presse(&mut g, [12, 8, 12], 1, 75);
        let accepte = |id: StateId| id != 0;
        let depart = (g.entre(2, 9), g.entre(2, 5), g.entre(2, 9));
        let lent = diffusion_lente(&x, depart, &accepte, false);
        if lent.len() < 10 {
            continue;
        }
        let limite = (lent.len() / 3) as u64;
        let d = diffuser(
            &x,
            p(0, 0, 0),
            p(depart.0, depart.1, depart.2),
            &accepte,
            Voisinage::Faces,
            limite,
        );
        assert_eq!(d.cases.len(), limite, "essai {essai}");
        assert!(d.tronquee, "la limite a coupé, il faut le dire");
        let pris: BTreeSet<(i32, i32, i32)> = d.cases.cases().map(|c| (c.x, c.y, c.z)).collect();
        let loin_pris = pris.iter().map(|c| lent[c]).max().unwrap();
        let pres_laisse = lent
            .iter()
            .filter(|(c, _)| !pris.contains(c))
            .map(|(_, &d)| d)
            .min()
            .unwrap();
        assert!(
            loin_pris <= pres_laisse,
            "essai {essai} : une case à {loin_pris} prise, une à {pres_laisse} laissée"
        );
        // Pile à la taille de la composante : rien n'a été coupé.
        let entier = diffuser(
            &x,
            p(0, 0, 0),
            p(depart.0, depart.1, depart.2),
            &accepte,
            Voisinage::Faces,
            lent.len() as u64,
        );
        assert!(!entier.tronquee, "essai {essai}");
        assert_eq!(entier.cases.len(), lent.len() as u64);
    }
}

#[test]
fn un_clic_sur_ce_qui_ne_compte_pas_ne_selectionne_rien() {
    let mut x = Presse::uniforme([5, 5, 5], 0);
    poser(&mut x, (2, 2, 2), 3);
    let accepte = |id: StateId| id == 3;
    let f = Voisinage::Faces;
    // Sur une case refusée.
    assert!(diffuser(&x, p(0, 0, 0), p(0, 0, 0), &accepte, f, 10)
        .cases
        .is_empty());
    // Hors de l'extrait.
    assert!(diffuser(&x, p(0, 0, 0), p(9, 2, 2), &accepte, f, 10)
        .cases
        .is_empty());
    assert!(diffuser(&x, p(0, 0, 0), p(-1, 2, 2), &accepte, f, 10)
        .cases
        .is_empty());
    // Une limite nulle.
    assert!(diffuser(&x, p(0, 0, 0), p(2, 2, 2), &accepte, f, 0)
        .cases
        .is_empty());
    // Et la case seule, au milieu : ni tronquée, ni coupée.
    let d = diffuser(&x, p(0, 0, 0), p(2, 2, 2), &accepte, f, 10);
    assert_eq!(d.cases.len(), 1);
    assert!(!d.tronquee && !d.coupee);
}

#[test]
fn la_question_se_pose_une_fois_par_etat() {
    let mut g = Graine(77);
    let mut x = tirer_presse(&mut g, [16, 16, 16], 6, 90);
    poser(&mut x, (8, 8, 8), 1);
    let appels = Cell::new(0u32);
    let accepte = |id: StateId| {
        appels.set(appels.get() + 1);
        id != 0
    };
    let d = diffuser(
        &x,
        p(0, 0, 0),
        p(8, 8, 8),
        &accepte,
        Voisinage::Tout,
        u64::MAX,
    );
    assert!(d.cases.len() > 1000, "la prémisse : une grosse composante");
    assert!(
        appels.get() <= 7,
        "{} questions pour sept états distincts",
        appels.get()
    );
    // Deux clics au même endroit rendent la même sélection.
    let e = diffuser(
        &x,
        p(0, 0, 0),
        p(8, 8, 8),
        &accepte,
        Voisinage::Tout,
        u64::MAX,
    );
    assert_eq!(d, e);
}

#[test]
fn la_boite_lue_s_arrete_aux_bords_du_monde() {
    let h = Height::MODERNE;
    let b = boite_lue(p(0, 300, 0), 64, h);
    assert_eq!((b.min.y, b.max.y), (236, 319));
    assert_eq!((b.min.x, b.max.x), (-64, 64));
    let b = boite_lue(p(5, -60, 5), 10, h);
    assert_eq!((b.min.y, b.max.y), (-64, -50));
    // La portée est serrée.
    let b = boite_lue(p(0, 0, 0), 10_000, h);
    assert_eq!(b.max.x, tf_ops::baguette::PORTEE_MAX as i32);
    // Au bout de l'espace des cases, rien ne déborde.
    let b = boite_lue(p(i32::MAX, 0, i32::MIN), 64, h);
    assert_eq!((b.max.x, b.min.z), (i32::MAX, i32::MIN));
}

// ─── Le clic, sur une copie de travail ───────────────────────────────────

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;

struct Chantier {
    st: Staging<MemorySource, MemorySource>,
    i: Interner,
}

impl Chantier {
    /// Une région de terrain, un grand vide creusé dedans, et quelques
    /// pièces posées dans ce vide — ce qu'on va cliquer.
    fn nouveau() -> Chantier {
        let m = MemorySource::new();
        m.put_region(
            SURFACE,
            DOSSIER,
            RegionPos { x: 0, z: 0 },
            region(&Terrain::petite()),
        );
        let mut c = Chantier {
            st: Staging::new(m, MemorySource::new()),
            i: Interner::new(),
        };
        c.remplir(boite((90, 30, 90), (170, 110, 170)), "minecraft:air");
        // Un L d'or : dix blocs au sol, neuf de plus en colonne.
        c.remplir(
            boite((110, 50, 110), (119, 50, 110)),
            "minecraft:gold_block",
        );
        c.remplir(
            boite((110, 51, 110), (110, 59, 110)),
            "minecraft:gold_block",
        );
        // Du fer collé au bout du L, par une face.
        c.remplir(
            boite((120, 50, 110), (123, 50, 110)),
            "minecraft:iron_block",
        );
        // Deux escaliers posés sur l'or, côte à côte, tournés différemment.
        c.remplir(
            boite((111, 51, 110), (111, 51, 110)),
            "minecraft:oak_stairs|facing=east",
        );
        c.remplir(
            boite((112, 51, 110), (112, 51, 110)),
            "minecraft:oak_stairs|facing=west",
        );
        c
    }

    fn remplir(&mut self, b: BBox, bloc: &str) {
        let id = self.i.intern(bloc);
        let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(id));
        appliquer(&self.st, &SURFACE, DOSSIER, &b, &plan, &self.i).unwrap();
    }

    fn cliquer(&mut self, depart: BlockPos, reglage: Reglage) -> tf_ops::Diffusion {
        baguette(
            &self.st,
            &SURFACE,
            DOSSIER,
            depart,
            &reglage,
            Height::MODERNE,
            &mut self.i,
        )
        .unwrap()
    }
}

fn reglage(critere: Critere) -> Reglage {
    Reglage {
        critere,
        ..Reglage::default()
    }
}

fn cases_des(boites: &[BBox]) -> BTreeSet<BlockPos> {
    let mut s = BTreeSet::new();
    for b in boites {
        for y in b.min.y..=b.max.y {
            for z in b.min.z..=b.max.z {
                for x in b.min.x..=b.max.x {
                    s.insert(p(x, y, z));
                }
            }
        }
    }
    s
}

#[test]
fn un_clic_prend_le_bloc_et_ce_qui_s_y_relie() {
    let mut c = Chantier::nouveau();
    let or = cases_des(&[
        boite((110, 50, 110), (119, 50, 110)),
        boite((110, 51, 110), (110, 59, 110)),
    ]);
    let d = c.cliquer(p(115, 50, 110), reglage(Critere::MemeBloc));
    assert_eq!(d.cases.cases().collect::<BTreeSet<_>>(), or);
    assert!(!d.tronquee && !d.coupee, "{}", d.texte());

    // Tout sauf l'air : l'or, le fer et les escaliers — et rien du terrain,
    // que le vide creusé sépare.
    let d = c.cliquer(p(115, 50, 110), reglage(Critere::ToutSaufAir));
    assert_eq!(d.cases.len(), 19 + 4 + 2);

    // Même bloc : les deux escaliers, quelle que soit leur orientation.
    // Même état : celui qu'on a cliqué.
    let d = c.cliquer(p(111, 51, 110), reglage(Critere::MemeBloc));
    assert_eq!(d.cases.len(), 2);
    let d = c.cliquer(p(111, 51, 110), reglage(Critere::MemeEtat));
    assert_eq!(d.cases.cases().collect::<Vec<_>>(), vec![p(111, 51, 110)]);

    // Un clic dans le vide ne sélectionne pas le ciel — même avec « même
    // bloc », où l'air serait le même bloc que lui-même.
    for critere in Critere::TOUS {
        let d = c.cliquer(p(140, 80, 140), reglage(critere));
        assert!(d.cases.is_empty(), "{}", critere.nom());
    }
}

#[test]
fn la_portee_et_la_limite_coupent_et_le_disent() {
    let mut c = Chantier::nouveau();
    // Portée 3 autour du pied de la colonne : la colonne monte plus haut.
    let d = c.cliquer(
        p(110, 50, 110),
        Reglage {
            portee: 3,
            ..reglage(Critere::MemeBloc)
        },
    );
    assert!(d.coupee, "{}", d.texte());
    assert!(!d.tronquee);
    assert!(d
        .cases
        .cases()
        .all(|q| (q.y - 50).abs() <= 3 && (q.x - 110).abs() <= 3));
    assert_eq!(
        d.cases.len(),
        4 + 3,
        "le bout du L dans la boîte, et rien d'autre"
    );

    let d = c.cliquer(
        p(115, 50, 110),
        Reglage {
            limite: 5,
            ..reglage(Critere::MemeBloc)
        },
    );
    assert!(d.tronquee && !d.coupee, "{}", d.texte());
    assert_eq!(d.cases.len(), 5);
    // Les cinq plus proches du clic, à deux pas au plus.
    assert!(d.cases.cases().all(|q| (q.x - 115).abs() <= 2 && q.y == 50));
}

#[test]
fn le_plancher_du_monde_n_est_pas_une_coupure() {
    let mut c = Chantier::nouveau();
    let monde = Height {
        min_y: 50,
        max_y: 319,
    };
    let d = baguette(
        &c.st,
        &SURFACE,
        DOSSIER,
        p(115, 50, 110),
        &reglage(Critere::MemeBloc),
        monde,
        &mut c.i,
    )
    .unwrap();
    // L'or touche y = 50, qui est le plancher de ce monde-là : on sait qu'il
    // n'y a rien dessous.
    assert_eq!(d.cases.len(), 19);
    assert!(!d.coupee, "{}", d.texte());
}
