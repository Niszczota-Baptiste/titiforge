//! Le REMPLISSAGE — ce qui est relié au départ et lui ressemble prend le bloc.
//!
//! La région se croise d'abord à une diffusion LENTE écrite autrement —
//! positions monde dans des ensembles, chaque niveau du bassin repris depuis
//! le départ, fuites relevées après coup sur la région entière —, sur des
//! extraits tirés au hasard. Viennent ensuite les cas qui disent ce que
//! l'outil VEUT dire : une salle fermée, une porte ouverte, une cuve et son
//! encoche. Puis l'opération entière, sur une copie de travail : les trois
//! airs, la ressemblance, une entrée de journal, l'annulation au bit près.

use std::cell::Cell;
use std::collections::{BTreeSet, VecDeque};

use tf_anvil::{chunk::scan, codec::inflate, region::read, Interner, StateId};
use tf_bench::{region as region_de_terrain, Terrain};
use tf_ops::catalogue::{construire, Params, Valeur};
use tf_ops::edition::{appliquer, copier, rejouer, Erreur, Sens};
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::plan::Plan;
use tf_ops::presse::Presse;
use tf_ops::remplissage::{boite_lue, region, Bord, Demande, Etendue, Region, Rempli, Sortie};
use tf_ops::{Masque, Motif};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::journal::Journal;
use tf_world::selection::{Direction, DIRECTIONS};
use tf_world::source::{Dimension, Folder, MemorySource, RegionSource};
use tf_world::Staging;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(p(a.0, a.1, a.2), p(b.0, b.1, b.2))
}

fn cases(b: &BBox) -> BTreeSet<BlockPos> {
    let mut s = BTreeSet::new();
    for y in b.min.y..=b.max.y {
        for z in b.min.z..=b.max.z {
            for x in b.min.x..=b.max.x {
                s.insert(p(x, y, z));
            }
        }
    }
    s
}

fn union(boites: &[BBox]) -> BTreeSet<BlockPos> {
    boites.iter().flat_map(cases).collect()
}

fn pris(r: &Region) -> BTreeSet<BlockPos> {
    r.cases.cases().collect()
}

// ─── Des extraits, sans monde ────────────────────────────────────────────

/// Quatre états, et la règle que l'exécuteur applique aux vrais : les deux
/// « airs » ne font qu'un vide, le reste ne ressemble qu'à lui-même.
const AIR: StateId = 0;
const CAVE: StateId = 1;
const PIERRE: StateId = 2;
const TERRE: StateId = 3;

fn semblable(id0: StateId, id: StateId) -> bool {
    let vide = |i: StateId| i <= CAVE;
    if vide(id0) {
        vide(id)
    } else {
        id == id0
    }
}

/// Un extrait posé dans le monde : `o` est la position de sa case (0, 0, 0).
struct Carte {
    x: Presse,
    o: BlockPos,
}

impl Carte {
    /// Ce que l'opération lirait pour `sel` — la sélection et sa marge —,
    /// plein de `id`.
    fn pour(sel: &BBox, id: StateId) -> Carte {
        let b = boite_lue(sel);
        let (sx, sy, sz) = b.size();
        Carte {
            x: Presse::uniforme([sx, sy, sz], id),
            o: b.min,
        }
    }

    fn fin(&self) -> BlockPos {
        let t = self.x.taille.map(|c| c as i32);
        p(
            self.o.x + t[0] - 1,
            self.o.y + t[1] - 1,
            self.o.z + t[2] - 1,
        )
    }

    fn lire(&self, q: BlockPos) -> Option<StateId> {
        BBox::new(self.o, self.fin()).contains(q).then(|| {
            let l = [q.x - self.o.x, q.y - self.o.y, q.z - self.o.z];
            self.x.get(l[0] as u32, l[1] as u32, l[2] as u32).unwrap()
        })
    }

    fn poser(&mut self, b: BBox, id: StateId) {
        for q in cases(&b) {
            let l = [q.x - self.o.x, q.y - self.o.y, q.z - self.o.z];
            let i = self.x.index(l[0] as u32, l[1] as u32, l[2] as u32).unwrap();
            self.x.blocs[i] = id;
        }
    }

    fn remplir(
        &self,
        sel: BBox,
        depart: BlockPos,
        etendue: Etendue,
        face: Direction,
        bord: Bord,
    ) -> Result<Region, Sortie> {
        let d = Demande {
            sel,
            depart,
            etendue,
            face,
            bord,
            accepte: &semblable,
        };
        region(&self.x, self.o, &d)
    }
}

/// Ce que `region` doit rendre, recalculé AUTREMENT. `Err` porte toutes les
/// fuites possibles — la case du dehors et le rang du pas qui y mène : la
/// diffusion rapide en nomme UNE, qui doit en être.
type Attendue = Result<(BTreeSet<BlockPos>, Option<i32>), BTreeSet<(BlockPos, usize)>>;

fn attendue(c: &Carte, d: &Demande) -> Attendue {
    let vide = (BTreeSet::new(), None);
    let Some(sel) = d.sel.intersection(&BBox::new(c.o, c.fin())) else {
        return Ok(vide);
    };
    if !sel.contains(d.depart) {
        return Ok(vide);
    }
    let id0 = c.lire(d.depart).unwrap();
    let ok = |q: BlockPos| c.lire(q).is_some_and(|id| (d.accepte)(id0, id));
    if !ok(d.depart) {
        return Ok(vide);
    }
    let rangs: Vec<usize> = (0..6)
        .filter(|&k| d.etendue != Etendue::APlat || DIRECTIONS[k].axe() != d.face.axe())
        .collect();
    let voisin = |q: BlockPos, k: usize| {
        let v = DIRECTIONS[k].pas();
        p(q.x + v[0], q.y + v[1], q.z + v[2])
    };
    let composante = |plafond: Option<i32>| {
        let mut r = BTreeSet::from([d.depart]);
        let mut file = VecDeque::from([d.depart]);
        while let Some(q) = file.pop_front() {
            for &k in &rangs {
                let n = voisin(q, k);
                if sel.contains(n) && ok(n) && !plafond.is_some_and(|y| n.y > y) && r.insert(n) {
                    file.push_back(n);
                }
            }
        }
        r
    };
    let fuites = |r: &BTreeSet<BlockPos>, plafond: Option<i32>| {
        let mut f = BTreeSet::new();
        if d.bord == Bord::Refuser {
            for &q in r {
                for &k in &rangs {
                    let n = voisin(q, k);
                    if !sel.contains(n) && ok(n) && !plafond.is_some_and(|y| n.y > y) {
                        f.insert((n, k));
                    }
                }
            }
        }
        f
    };
    let plafond = match d.etendue {
        Etendue::Volume | Etendue::APlat => None,
        Etendue::SousLeDepart | Etendue::Bassin => Some(d.depart.y),
    };
    let mut r = composante(plafond);
    let f = fuites(&r, plafond);
    if !f.is_empty() {
        return Err(f);
    }
    if d.etendue != Etendue::Bassin {
        return Ok((r, None));
    }
    // L'eau monte d'une couche tant qu'elle gagne des cases sans fuir.
    for niveau in d.depart.y + 1..=sel.max.y {
        let s = composante(Some(niveau));
        if s == r || !fuites(&s, Some(niveau)).is_empty() {
            break;
        }
        r = s;
    }
    let dessus = r.iter().map(|q| q.y).max();
    Ok((r, dessus))
}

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

/// **La diffusion rapide rend ce que la lente rend**, sur trois mille
/// extraits tirés au hasard : chaque étendue, chaque face, les deux bords,
/// des sélections qui débordent de l'extrait et d'autres qui n'en touchent
/// pas le bord, des départs dehors. Une fuite doit être l'une de celles que
/// la lente relève ; une région, la même case pour case, et le même dessus.
#[test]
fn la_region_est_celle_d_une_diffusion_lente() {
    let mut g = Graine(0x5EED_F111_2026);
    let (mut fuites, mut pleines, mut montees) = (0, 0, 0);
    for _ in 0..3000 {
        let o = p(g.entre(-40, 40), g.entre(-70, 70), g.entre(-40, 40));
        let t = [0; 3].map(|_| g.entre(3, 9) as u32);
        let mut x = Presse::uniforme(t, PIERRE);
        let part_du_vide = g.entre(30, 75) as u64;
        for b in x.blocs.iter_mut() {
            let r = g.suivant() % 100;
            *b = match r {
                _ if r < part_du_vide && r.is_multiple_of(3) => CAVE,
                _ if r < part_du_vide => AIR,
                _ if r.is_multiple_of(4) => TERRE,
                _ => PIERRE,
            };
        }
        let c = Carte { x, o };
        let fin = c.fin();
        // Une marge de −1 à 1 de chaque côté : −1, la sélection DÉBORDE de
        // l'extrait ; 0, elle en touche le bord, et rien n'y peut fuir.
        let mut m = || g.entre(-1, 1);
        let sel = BBox::new(
            p(o.x + m(), o.y + m(), o.z + m()),
            p(fin.x - m(), fin.y - m(), fin.z - m()),
        );
        let depart = if g.suivant().is_multiple_of(20) {
            p(sel.min.x - 1, sel.min.y, sel.min.z)
        } else {
            p(
                g.entre(sel.min.x.max(o.x), sel.max.x.min(fin.x)),
                g.entre(sel.min.y.max(o.y), sel.max.y.min(fin.y)),
                g.entre(sel.min.z.max(o.z), sel.max.z.min(fin.z)),
            )
        };
        let d = Demande {
            sel,
            depart,
            etendue: Etendue::TOUTES[(g.suivant() % 4) as usize],
            face: DIRECTIONS[(g.suivant() % 6) as usize],
            bord: Bord::TOUS[(g.suivant() % 2) as usize],
            accepte: &semblable,
        };
        match (region(&c.x, c.o, &d), attendue(&c, &d)) {
            (Ok(r), Ok((attendues, dessus))) => {
                assert_eq!(pris(&r), attendues, "{:?} depuis {depart:?}", d.etendue);
                assert_eq!(r.cases.len(), attendues.len() as u64);
                assert_eq!(r.niveau, dessus, "{:?}", d.etendue);
                pleines += usize::from(!attendues.is_empty());
                montees += usize::from(dessus.is_some_and(|y| y > depart.y));
            }
            (Err(s), Err(possibles)) => {
                let k = DIRECTIONS.iter().position(|v| *v == s.direction).unwrap();
                assert!(
                    possibles.contains(&(s.case, k)),
                    "{s:?} n'est pas une fuite : {possibles:?}"
                );
                fuites += 1;
            }
            (a, b) => panic!("{:?} depuis {depart:?} : {a:?} contre {b:?}", d.etendue),
        }
    }
    // Un croisement qui ne passerait jamais par l'un des cas ne prouverait
    // rien sur lui.
    assert!(
        fuites > 300 && pleines > 1000 && montees > 50,
        "{fuites} fuites, {pleines} régions, {montees} bassins montés"
    );
}

/// **Un état ne se juge qu'une fois.** Sur une salle de mille cases d'air et
/// de pierre, la question « ressemble-t-il au départ ? » se pose autant de
/// fois qu'il y a d'états DISTINCTS, pas de cases.
#[test]
fn chaque_etat_ne_se_juge_qu_une_fois() {
    let sel = boite((0, 0, 0), (11, 11, 11));
    let mut c = Carte::pour(&sel, PIERRE);
    c.poser(boite((1, 1, 1), (10, 10, 10)), AIR);
    c.poser(boite((1, 1, 1), (10, 3, 10)), CAVE);
    c.poser(boite((4, 4, 4), (5, 5, 5)), TERRE);
    let questions = Cell::new(0);
    let accepte = |a: StateId, b: StateId| {
        questions.set(questions.get() + 1);
        semblable(a, b)
    };
    let d = Demande {
        sel,
        depart: p(2, 2, 2),
        etendue: Etendue::Volume,
        face: Direction::PlusY,
        bord: Bord::Refuser,
        accepte: &accepte,
    };
    let r = region(&c.x, c.o, &d).unwrap();
    assert_eq!(r.cases.len(), 1000 - 8);
    assert_eq!(questions.get(), 4, "air, cave, pierre, terre");
}

/// La boîte lue est la sélection et une case autour — et au bout des
/// coordonnées, rien ne déborde.
#[test]
fn la_boite_lue_a_une_case_de_marge() {
    let b = boite_lue(&boite((3, -64, -7), (9, 40, 2)));
    assert_eq!(b, boite((2, -65, -8), (10, 41, 3)));
    let b = boite_lue(&BBox::new(p(i32::MIN, 0, 0), p(i32::MAX, 0, 0)));
    assert_eq!((b.min.x, b.max.x), (i32::MIN, i32::MAX));
}

/// Une salle fermée dans de la pierre — ce qu'on remplit le plus souvent.
fn salle() -> (BBox, Carte, BBox) {
    let sel = boite((0, 0, 0), (20, 12, 20));
    let mut c = Carte::pour(&sel, PIERRE);
    let interieur = boite((5, 2, 5), (9, 5, 8));
    c.poser(interieur, AIR);
    (sel, c, interieur)
}

#[test]
fn une_salle_fermee_se_remplit_exactement_de_son_interieur() {
    let (sel, c, interieur) = salle();
    let d = p(6, 3, 6);
    for bord in Bord::TOUS {
        for etendue in [Etendue::Volume, Etendue::Bassin] {
            let r = c.remplir(sel, d, etendue, Direction::PlusY, bord).unwrap();
            assert_eq!(pris(&r), cases(&interieur), "{etendue:?}, {bord:?}");
        }
    }
    // L'eau d'une poche fermée monte jusqu'au plafond, et s'y arrête.
    let r = c
        .remplir(sel, d, Etendue::Bassin, Direction::PlusY, Bord::Refuser)
        .unwrap();
    assert_eq!(r.niveau, Some(5));
    let r = c
        .remplir(sel, d, Etendue::Volume, Direction::PlusY, Bord::Refuser)
        .unwrap();
    assert_eq!(r.niveau, None, "seul le bassin a un dessus");
    // Sous le départ : jusqu'à sa hauteur, rien au-dessus.
    let r = c
        .remplir(
            sel,
            d,
            Etendue::SousLeDepart,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert_eq!(pris(&r), cases(&boite((5, 2, 5), (9, 3, 8))));
}

/// **À plat, la région reste dans le plan de la face cliquée** — un plan
/// par axe, et la face opposée donne le même.
#[test]
fn a_plat_la_region_reste_dans_le_plan_de_la_face() {
    let (sel, c, _) = salle();
    let d = p(6, 3, 6);
    let plat = |face| {
        pris(
            &c.remplir(sel, d, Etendue::APlat, face, Bord::Refuser)
                .unwrap(),
        )
    };
    let couche = cases(&boite((5, 3, 5), (9, 3, 8)));
    assert_eq!(plat(Direction::PlusY), couche);
    assert_eq!(plat(Direction::MoinsY), couche);
    assert_eq!(plat(Direction::PlusX), cases(&boite((6, 2, 5), (6, 5, 8))));
    assert_eq!(plat(Direction::MoinsX), cases(&boite((6, 2, 5), (6, 5, 8))));
    assert_eq!(plat(Direction::PlusZ), cases(&boite((5, 2, 6), (9, 5, 6))));
    assert_eq!(plat(Direction::MoinsZ), cases(&boite((5, 2, 6), (9, 5, 6))));
}

/// Depuis un BLOC : un sol, un pilier qui s'y dresse, un mur qui le
/// traverse. À plat, le plan de la face ; en volume, tout ce qui se touche.
#[test]
fn depuis_un_bloc_a_plat_ne_grimpe_pas_sur_ce_qui_se_dresse() {
    let sel = boite((0, 0, 0), (10, 10, 10));
    let mut c = Carte::pour(&sel, AIR);
    let sol = boite((0, 2, 0), (10, 2, 10));
    let pilier = boite((5, 3, 5), (5, 6, 5));
    let mur = boite((8, 3, 0), (8, 8, 10));
    for b in [sol, pilier, mur] {
        c.poser(b, PIERRE);
    }
    let d = p(2, 2, 2);
    let plat = |face| {
        pris(
            &c.remplir(sel, d, Etendue::APlat, face, Bord::Refuser)
                .unwrap(),
        )
    };
    assert_eq!(
        plat(Direction::PlusY),
        cases(&sol),
        "le dessus : le sol seul"
    );
    assert_eq!(plat(Direction::PlusX), cases(&boite((2, 2, 0), (2, 2, 10))));
    assert_eq!(
        plat(Direction::PlusZ),
        union(&[boite((0, 2, 2), (10, 2, 2)), boite((8, 3, 2), (8, 8, 2))]),
        "la tranche z = 2 : une rangée du sol, et le mur qui la croise"
    );
    let r = c
        .remplir(sel, d, Etendue::Volume, Direction::PlusY, Bord::Refuser)
        .unwrap();
    assert_eq!(pris(&r), union(&[sol, pilier, mur]));
}

/// **Une porte ouverte fait fuir la région**, et la case par où elle sort
/// est NOMMÉE : c'est là qu'est le trou.
#[test]
fn une_porte_ouverte_fait_fuir_la_region_et_nomme_la_case() {
    let (sel, mut c, interieur) = salle();
    // La porte, et un couloir qui file à l'est jusqu'au-delà du bord.
    c.poser(boite((10, 2, 6), (21, 3, 6)), AIR);
    let s = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Volume,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap_err();
    assert_eq!((s.case.x, s.case.z, s.direction), (21, 6, Direction::PlusX));
    assert!((2..=3).contains(&s.case.y), "{s:?}");

    // Rogner : le bord fait mur, et le couloir s'arrête à lui.
    let couloir = boite((10, 2, 6), (20, 3, 6));
    let r = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Volume,
            Direction::PlusY,
            Bord::Rogner,
        )
        .unwrap();
    assert_eq!(pris(&r), union(&[interieur, couloir]));

    // Un mur juste DERRIÈRE le bord ferme : la sélection n'a pas à épouser
    // la salle au bloc près.
    c.poser(boite((21, 2, 6), (21, 3, 6)), PIERRE);
    let r = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Volume,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert_eq!(pris(&r), union(&[interieur, couloir]));
}

/// **Sous le départ, la région descend dans un puits et REMONTE de l'autre
/// côté** — le `//fillr` de WorldEdit —, sans jamais dépasser la hauteur du
/// départ. « Ne jamais monter » aurait laissé vide l'autre branche du U.
#[test]
fn sous_le_depart_la_region_remonte_mais_jamais_plus_haut_que_lui() {
    let sel = boite((0, 0, 0), (12, 12, 4));
    let mut c = Carte::pour(&sel, PIERRE);
    let gauche = boite((2, 2, 2), (2, 7, 2));
    let fond = boite((2, 2, 2), (8, 2, 2));
    let droite = boite((8, 2, 2), (8, 7, 2));
    for b in [gauche, fond, droite] {
        c.poser(b, AIR);
    }
    let r = c
        .remplir(
            sel,
            p(2, 5, 2),
            Etendue::SousLeDepart,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert_eq!(
        pris(&r),
        union(&[
            boite((2, 2, 2), (2, 5, 2)),
            fond,
            boite((8, 2, 2), (8, 5, 2))
        ])
    );
    assert_eq!(r.niveau, None);
}

/// Une cuve creusée dans un sol plein, ouverte sur le ciel : la pierre
/// jusqu'à y = 6, le ciel au-dessus.
fn cuve(sel: &BBox) -> Carte {
    let mut c = Carte::pour(sel, PIERRE);
    let b = boite_lue(sel);
    c.poser(BBox::new(p(b.min.x, 7, b.min.z), b.max), AIR);
    c.poser(boite((4, 3, 4), (8, 6, 8)), AIR);
    c
}

const CUVE: BBox = BBox {
    min: BlockPos { x: 4, y: 3, z: 4 },
    max: BlockPos { x: 8, y: 6, z: 8 },
};

/// **Le bassin monte jusqu'au bord le plus bas**, et pas plus : au niveau
/// du sol, l'eau s'étalerait sur toute la sélection.
#[test]
fn le_bassin_monte_jusqu_au_bord_de_la_cuve() {
    let sel = boite((0, 0, 0), (14, 10, 14));
    let c = cuve(&sel);
    let r = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Bassin,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert_eq!(pris(&r), cases(&CUVE));
    assert_eq!(r.niveau, Some(6));
}

/// **Une encoche abaisse le bord** : l'eau qui l'atteint file au-delà de la
/// sélection, donc la couche qui a débordé ne reste pas — ni dans la cuve,
/// ni dans l'encoche.
#[test]
fn une_encoche_abaisse_le_bord_et_la_couche_qui_deborde_ne_reste_pas() {
    let sel = boite((0, 0, 0), (14, 10, 14));
    let mut c = cuve(&sel);
    c.poser(boite((9, 5, 6), (15, 6, 6)), AIR);
    let r = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Bassin,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert_eq!(pris(&r), cases(&boite((4, 3, 4), (8, 4, 8))));
    assert_eq!(r.niveau, Some(4));

    // Rogner : rien ne fuit, l'eau monte jusqu'au dessus de la sélection —
    // c'est le volume rogné, case pour case.
    let r = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Bassin,
            Direction::PlusY,
            Bord::Rogner,
        )
        .unwrap();
    let v = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Volume,
            Direction::PlusY,
            Bord::Rogner,
        )
        .unwrap();
    assert_eq!(pris(&r), pris(&v));
    assert_eq!(r.niveau, Some(10));
}

/// **L'eau qui monte redescend dans ce qu'elle rejoint** : un couloir percé
/// à mi-hauteur de la paroi mène à un puits, puis à une grotte plus basse
/// que la cuve — que l'eau remplit dès qu'elle atteint le couloir.
#[test]
fn l_eau_qui_monte_redescend_dans_ce_qu_elle_rejoint() {
    let sel = boite((0, 0, 0), (14, 10, 14));
    let mut c = cuve(&sel);
    let couloir = boite((9, 5, 6), (11, 5, 6));
    let puits = boite((11, 1, 6), (11, 4, 6));
    let grotte = boite((11, 1, 7), (12, 2, 9));
    for b in [couloir, puits, grotte] {
        c.poser(b, AIR);
    }
    let r = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Bassin,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert_eq!(pris(&r), union(&[CUVE, couloir, puits, grotte]));
    assert_eq!(r.niveau, Some(6));
}

/// Un bassin dont la PREMIÈRE couche fuit déjà est refusé : il n'y a rien
/// qui tienne l'eau.
#[test]
fn un_bassin_qui_fuit_des_le_depart_est_refuse() {
    let sel = boite((0, 0, 0), (14, 10, 14));
    let c = cuve(&sel);
    let s = c
        .remplir(
            sel,
            p(2, 7, 2),
            Etendue::Bassin,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap_err();
    assert_eq!(s.case.y, 7, "la nappe s'échappe à la hauteur du départ");
    assert!(!sel.contains(s.case));
}

/// **Le dessus de la sélection est une surface pour le bassin, et pour lui
/// seul.** Une sélection arrêtée au ras du sol : l'eau monte jusqu'à elle ;
/// le volume, lui, voit le ciel au-dessus et refuse.
#[test]
fn le_dessus_de_la_selection_n_est_une_surface_qu_en_bassin() {
    let sel = boite((0, 0, 0), (14, 6, 14));
    let c = cuve(&sel);
    let r = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Bassin,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert_eq!(pris(&r), cases(&CUVE));
    assert_eq!(r.niveau, Some(6));
    let s = c
        .remplir(
            sel,
            p(6, 3, 6),
            Etendue::Volume,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap_err();
    assert_eq!((s.case.y, s.direction), (7, Direction::PlusY));
}

/// Un départ hors de la sélection, ou qui ne se ressemble pas à lui-même,
/// ne prend rien.
#[test]
fn un_depart_hors_de_la_selection_ne_prend_rien() {
    let (sel, c, _) = salle();
    let r = c
        .remplir(
            sel,
            p(30, 3, 6),
            Etendue::Volume,
            Direction::PlusY,
            Bord::Refuser,
        )
        .unwrap();
    assert!(r.cases.is_empty());
    let jamais = |_: StateId, _: StateId| false;
    let d = Demande {
        sel,
        depart: p(6, 3, 6),
        etendue: Etendue::Bassin,
        face: Direction::PlusY,
        bord: Bord::Refuser,
        accepte: &jamais,
    };
    assert_eq!(region(&c.x, c.o, &d).unwrap(), Region::default());
}

/// Le message d'une fuite nomme le CÔTÉ avec son article, pour chacun des
/// six.
#[test]
fn une_fuite_se_dit_avec_son_cote() {
    let attendus = [
        "par l'ouest",
        "par l'est",
        "par le bas",
        "par le haut",
        "par le nord",
        "par le sud",
    ];
    for (sortie, mots) in DIRECTIONS.into_iter().zip(attendus) {
        let e = Erreur::Fuite {
            operation: "remplissage",
            case: p(1, -2, 3),
            sortie,
        };
        let texte = e.to_string();
        assert!(texte.contains(&format!("{mots}, en (1, -2, 3)")), "{texte}");
        assert!(texte.contains("« remplissage »") && texte.contains("Rien n'a été écrit"));
    }
}

// ─── L'opération, sur une copie de travail ───────────────────────────────

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

/// Le contenu d'une région, chunk par chunk : la vérité qu'on compare.
fn contenu(bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let r = read(bytes, 0, 0).unwrap();
    let mut out = Vec::new();
    for c in r.iter() {
        let brut = inflate(&c.payload, c.compression).unwrap();
        let _ = scan(&brut);
        out.push((c.index, brut));
    }
    out.sort_by_key(|(i, _)| *i);
    out
}

struct Chantier {
    st: Staging<MemorySource, MemorySource>,
    i: Interner,
}

impl Chantier {
    /// Une région de terrain, un bloc de pierre pleine dedans : ce qu'on y
    /// creuse, on le remplit.
    fn nouveau() -> Chantier {
        let m = MemorySource::new();
        m.put_region(
            SURFACE,
            DOSSIER,
            ZERO,
            region_de_terrain(&Terrain::petite()),
        );
        let mut c = Chantier {
            st: Staging::new(m, MemorySource::new()),
            i: Interner::new(),
        };
        c.poser(boite((32, 0, 32), (95, 40, 95)), "minecraft:stone");
        c
    }

    fn poser(&mut self, b: BBox, bloc: &str) {
        let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(self.i.intern(bloc)));
        appliquer(&self.st, &SURFACE, DOSSIER, &b, &plan, &self.i).unwrap();
    }

    fn noms(&mut self, b: BBox) -> BTreeSet<String> {
        let x = copier(&self.st, &SURFACE, DOSSIER, &b, &mut self.i).unwrap();
        x.blocs
            .iter()
            .map(|&id| self.i.resolve(id).unwrap().to_string())
            .collect()
    }

    fn octets(&self) -> Vec<(u16, Vec<u8>)> {
        contenu(&self.st.read_region(&SURFACE, DOSSIER, ZERO).unwrap())
    }

    fn remplir(
        &mut self,
        sel: BBox,
        depart: BlockPos,
        choix: &[(&str, &str)],
    ) -> Result<CompteRendu, Erreur> {
        let mut p = Params::new();
        p.poser("bloc", Valeur::texte("minecraft:glass"));
        p.poser("depart", Valeur::Vecteur([depart.x, depart.y, depart.z]));
        for (nom, mot) in choix {
            p.poser(nom, Valeur::texte(mot));
        }
        let t = construire("remplissage", &p, &mut self.i).unwrap();
        let opts = Options {
            compter: true,
            ..Options::default()
        };
        executer(&t, &self.st, &SURFACE, DOSSIER, &sel, &mut self.i, &opts)
    }
}

const SALLE: BBox = BBox {
    min: BlockPos {
        x: 40,
        y: 10,
        z: 40,
    },
    max: BlockPos {
        x: 45,
        y: 14,
        z: 46,
    },
};
const AUTOUR: BBox = BBox {
    min: BlockPos { x: 36, y: 6, z: 36 },
    max: BlockPos {
        x: 50,
        y: 18,
        z: 50,
    },
};

/// **De bout en bout** : la salle prend le verre, rien autour ne bouge, le
/// compte est exact, et UN Ctrl+Z rend le monde d'avant, au bit près.
#[test]
fn le_remplissage_ecrit_la_salle_et_s_annule_au_bit_pres() {
    let mut c = Chantier::nouveau();
    c.poser(SALLE, "minecraft:air");
    let avant = c.octets();
    let cr = c
        .remplir(AUTOUR, p(42, 11, 42), &[("bord", "refuser")])
        .unwrap();
    let n = SALLE.volume() as u64;
    assert_eq!(
        cr.rempli,
        Some(Rempli {
            cases: n,
            niveau: None
        })
    );
    assert_eq!(cr.rapport.blocs, Some(n), "le compte de la pose");
    assert_eq!(
        c.noms(SALLE),
        BTreeSet::from(["minecraft:glass".to_string()])
    );
    for peau in [
        boite((39, 10, 40), (39, 14, 46)),
        boite((46, 10, 40), (46, 14, 46)),
        boite((40, 9, 40), (45, 9, 46)),
        boite((40, 15, 40), (45, 15, 46)),
    ] {
        assert_eq!(
            c.noms(peau),
            BTreeSet::from(["minecraft:stone".to_string()])
        );
    }

    let mut journal = Journal::new();
    assert!(cr
        .rapport
        .journaliser(&mut journal, "Remplir", "remplissage", Vec::new(), 0)
        .is_some());
    let (entree, _) = journal.annuler().expect("une entrée");
    rejouer(&c.st, entree, Sens::Annuler).unwrap();
    assert_eq!(
        c.octets(),
        avant,
        "annuler rend EXACTEMENT le monde d'avant"
    );
}

/// **Le bassin rend sa hauteur jusqu'à l'hôte.** Une encoche dans le mur, à
/// y = 12, qui file hors de la sélection : l'eau monte de deux couches et
/// s'arrête dessous. Le compte rendu porte la hauteur — c'est elle que la
/// coque écrit, « l'eau jusqu'en y = 11 » —, et rien au-dessus n'est mouillé.
#[test]
fn le_bassin_rend_sa_hauteur_par_le_compte_rendu() {
    let mut c = Chantier::nouveau();
    c.poser(SALLE, "minecraft:air");
    c.poser(boite((46, 12, 43), (60, 12, 43)), "minecraft:air");
    let cr = c
        .remplir(
            AUTOUR,
            p(42, 10, 42),
            &[("etendue", "bassin"), ("bord", "refuser")],
        )
        .unwrap();
    let mouille = boite((40, 10, 40), (45, 11, 46));
    assert_eq!(
        cr.rempli,
        Some(Rempli {
            cases: mouille.volume() as u64,
            niveau: Some(11)
        })
    );
    assert_eq!(
        c.noms(mouille),
        BTreeSet::from(["minecraft:glass".to_string()])
    );
    assert_eq!(
        c.noms(boite((40, 12, 40), (45, 14, 46))),
        BTreeSet::from(["minecraft:air".to_string()])
    );
}

/// **Une fuite n'écrit rien, et dit où.** La salle percée d'un couloir qui
/// file à l'est au-delà de la sélection.
#[test]
fn une_fuite_n_ecrit_rien_et_dit_par_ou() {
    let mut c = Chantier::nouveau();
    c.poser(SALLE, "minecraft:air");
    c.poser(boite((46, 11, 43), (60, 12, 43)), "minecraft:air");
    let avant = c.octets();
    let e = c
        .remplir(AUTOUR, p(42, 11, 42), &[("bord", "refuser")])
        .unwrap_err();
    let Erreur::Fuite { case, sortie, .. } = e else {
        panic!("{e}")
    };
    assert_eq!((case.x, case.z, sortie), (51, 43, Direction::PlusX));
    assert!((11..=12).contains(&case.y));
    assert!(e.to_string().contains("par l'est, en (51, "), "{e}");
    assert!(
        e.to_string()
            .starts_with("« Remplir par diffusion » : la région n'est pas fermée"),
        "{e}"
    );
    assert_eq!(c.octets(), avant, "rien n'a été écrit");

    // Le défaut du catalogue rogne : on a DESSINÉ la sélection.
    let cr = c.remplir(AUTOUR, p(42, 11, 42), &[]).unwrap();
    let couloir = boite((46, 11, 43), (50, 12, 43));
    assert_eq!(
        cr.rempli.unwrap().cases,
        (SALLE.volume() + couloir.volume()) as u64
    );
}

/// **Les trois airs ne font qu'un vide** : une salle d'air, de `cave_air` et
/// de `void_air` se remplit entière, d'où qu'on parte.
#[test]
fn les_trois_airs_ne_font_qu_un_vide() {
    for depart in [p(42, 12, 42), p(40, 10, 40), p(45, 14, 46)] {
        let mut c = Chantier::nouveau();
        c.poser(SALLE, "minecraft:air");
        c.poser(boite((40, 10, 40), (45, 11, 46)), "minecraft:cave_air");
        c.poser(boite((44, 13, 40), (45, 14, 46)), "minecraft:void_air");
        let cr = c.remplir(AUTOUR, depart, &[("bord", "refuser")]).unwrap();
        assert_eq!(
            cr.rempli.unwrap().cases,
            SALLE.volume() as u64,
            "{depart:?}"
        );
        assert_eq!(
            c.noms(SALLE),
            BTreeSet::from(["minecraft:glass".to_string()])
        );
    }
}

/// **Même bloc ou même état** : une rangée d'escaliers tournés de deux
/// façons, murée dans la pierre. Le même bloc les prend tous ; le même état,
/// ceux qui regardent comme le départ ET s'y relient.
#[test]
fn meme_bloc_prend_tous_les_etats_meme_etat_le_sien() {
    let mut c = Chantier::nouveau();
    let est = "minecraft:oak_stairs|facing=east";
    c.poser(boite((40, 10, 40), (43, 10, 40)), est);
    c.poser(
        boite((44, 10, 40), (44, 10, 40)),
        "minecraft:oak_stairs|facing=west",
    );
    c.poser(boite((45, 10, 40), (47, 10, 40)), est);
    let depart = p(40, 10, 40);
    let cr = c
        .remplir(AUTOUR, depart, &[("critere", "même bloc")])
        .unwrap();
    assert_eq!(cr.rempli.unwrap().cases, 8);
    let mut c = Chantier::nouveau();
    c.poser(boite((40, 10, 40), (43, 10, 40)), est);
    c.poser(
        boite((44, 10, 40), (44, 10, 40)),
        "minecraft:oak_stairs|facing=west",
    );
    c.poser(boite((45, 10, 40), (47, 10, 40)), est);
    let cr = c
        .remplir(AUTOUR, depart, &[("critere", "même état exact")])
        .unwrap();
    assert_eq!(cr.rempli.unwrap().cases, 4);
    assert_eq!(
        c.noms(boite((44, 10, 40), (47, 10, 40))),
        BTreeSet::from([
            est.to_string(),
            "minecraft:oak_stairs|facing=west".to_string()
        ]),
        "l'escalier tourné coupe la rangée"
    );
}

/// Un départ hors de la sélection est refusé : c'est elle qui borne la
/// région.
#[test]
fn un_depart_hors_de_la_selection_est_refuse() {
    let mut c = Chantier::nouveau();
    let avant = c.octets();
    let e = c.remplir(AUTOUR, p(60, 11, 42), &[]).unwrap_err();
    assert!(matches!(e, Erreur::Refus { .. }), "{e}");
    assert!(
        e.to_string()
            .starts_with("« Remplir par diffusion » : le départ est hors de la sélection"),
        "le nom que la palette affiche : {e}"
    );
    assert_eq!(c.octets(), avant);
}

/// **Le fond du monde ne ferme rien** : un puits ouvert jusqu'au plancher de
/// construction fuit par le bas — au-delà, le lecteur rend de l'air, comme
/// au-dessus du plafond. Ce qui s'ouvre jusqu'à la limite n'est pas une cuve.
#[test]
fn le_fond_du_monde_ne_ferme_rien() {
    let mut c = Chantier::nouveau();
    let sel = boite((40, -64, 40), (50, -50, 50));
    c.poser(sel, "minecraft:stone");
    c.poser(boite((42, -64, 42), (45, -56, 45)), "minecraft:air");
    assert_eq!(
        c.noms(boite((40, -64, 40), (41, -50, 41))),
        BTreeSet::from(["minecraft:stone".to_string()])
    );
    let e = c
        .remplir(sel, p(43, -60, 43), &[("bord", "refuser")])
        .unwrap_err();
    let Erreur::Fuite { case, sortie, .. } = e else {
        panic!("{e}")
    };
    assert_eq!((case.y, sortie), (-65, Direction::MoinsY));
    assert!(e.to_string().contains("par le bas"), "{e}");
}
