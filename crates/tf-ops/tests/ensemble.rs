//! Les ENSEMBLES de cases — la sélection qui n'est pas une boîte.
//!
//! Tout se croise à une référence LENTE et indépendante : un `BTreeSet` de
//! positions pour l'appartenance et les opérations d'ensemble, le parcours des
//! 4 096 cases pour la couverture, l'énumération brute de toutes les arêtes
//! d'une boîte pour le contour. Un ensemble rangé par bits ne se vérifie pas
//! en relisant ses bits.

use std::collections::BTreeSet;

use tf_anvil::Interner;
use tf_bench::{region, Terrain};
use tf_ops::edition::{appliquer, copier};
use tf_ops::ensemble::{Arete, Ensemble};
use tf_ops::forme::Couverture;
use tf_ops::plan::Plan;
use tf_ops::{Forme, Masque, Motif};
use tf_world::coords::{BBox, BlockPos, RegionPos, SectionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

/// Un tirage reproductible. Pas de `rand` : la graine suffit, et un test qui
/// change à chaque exécution ne se rejoue pas.
struct Graine(u64);

impl Graine {
    fn suivant(&mut self) -> u64 {
        // xorshift64*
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

fn cases_de(b: &BBox) -> impl Iterator<Item = BlockPos> + '_ {
    (b.min.y..=b.max.y).flat_map(move |y| {
        (b.min.z..=b.max.z).flat_map(move |z| (b.min.x..=b.max.x).map(move |x| p(x, y, z)))
    })
}

/// Un ensemble tiré au hasard AUTOUR DE ZÉRO — les coordonnées négatives sont
/// celles où une division tronquée se trompe de section — avec une section
/// entièrement pleine, pour que `Dedans` soit exercé et pas seulement supposé.
fn tire(g: &mut Graine, n: usize) -> (Ensemble, BTreeSet<BlockPos>) {
    let mut e = Ensemble::new();
    let mut r = BTreeSet::new();
    for _ in 0..n {
        let q = p(g.entre(-40, 40), g.entre(-40, 40), g.entre(-40, 40));
        assert_eq!(e.inserer(q), r.insert(q), "insertion de {q:?}");
    }
    let pleine = boite((-16, -16, 0), (-1, -1, 15));
    e.inserer_boite(&pleine);
    r.extend(cases_de(&pleine));
    (e, r)
}

#[test]
fn l_appartenance_et_le_compte_suivent_une_reference() {
    let mut g = Graine(0x5EED);
    let mut e = Ensemble::new();
    let mut r = BTreeSet::new();
    for tour in 0..20_000 {
        let q = p(g.entre(-20, 20), g.entre(-20, 20), g.entre(-20, 20));
        if g.suivant().is_multiple_of(3) {
            assert_eq!(e.retirer(q), r.remove(&q), "tour {tour}, retrait de {q:?}");
        } else {
            assert_eq!(e.inserer(q), r.insert(q), "tour {tour}, insertion de {q:?}");
        }
        assert_eq!(e.len(), r.len() as u64, "tour {tour}");
    }
    for q in cases_de(&boite((-21, -21, -21), (21, 21, 21))) {
        assert_eq!(e.contient(q), r.contains(&q), "{q:?}");
    }
    // Les cases rendues sont exactement celles de la référence, et dans un
    // ordre qui ne dépend que du contenu.
    let rendues: BTreeSet<BlockPos> = e.cases().collect();
    assert_eq!(rendues, r);
    assert_eq!(e.cases().count() as u64, e.len());
}

#[test]
fn une_section_videe_n_est_plus_rangee() {
    // L'invariant qui rend « absente = Dehors » vrai.
    let mut e = Ensemble::new();
    let a = p(-1, -1, -1);
    let b = p(-16, -16, -16);
    e.inserer(a);
    e.inserer(b);
    assert_eq!(
        e.nb_sections(),
        1,
        "les deux sont dans la section (-1, -1, -1)"
    );
    e.retirer(a);
    assert_eq!(e.nb_sections(), 1);
    e.retirer(b);
    assert_eq!(e.nb_sections(), 0, "la dernière case emporte la section");
    assert_eq!(
        e,
        Ensemble::new(),
        "et l'ensemble redevient l'ensemble vide"
    );
    assert_eq!(
        e.couverture(SectionPos::new(-1, -1, -1)),
        Couverture::Dehors
    );
}

#[test]
fn une_rangee_et_une_boite_valent_leurs_cases_une_par_une() {
    let mut g = Graine(42);
    for _ in 0..300 {
        let a = (g.entre(-50, 50), g.entre(-50, 50), g.entre(-50, 50));
        let b = (
            a.0 + g.entre(0, 40),
            a.1 + g.entre(0, 20),
            a.2 + g.entre(0, 40),
        );
        let bx = boite(a, b);
        let mut vite = Ensemble::new();
        // Un fond déjà occupé, pour que les cases NEUVES ne soient pas toutes
        // les cases : le compte rendu doit faire la différence.
        let fond = p(a.0, a.1, a.2);
        vite.inserer(fond);
        let neuves = vite.inserer_boite(&bx);
        let lent: Ensemble = cases_de(&bx).collect();
        let mut attendu = lent.clone();
        attendu.inserer(fond);
        assert_eq!(vite, attendu, "boîte {bx:?}");
        assert_eq!(neuves, bx.volume() as u64 - 1, "boîte {bx:?}");

        let mut rangee = Ensemble::new();
        let n = rangee.inserer_rangee(a.1, a.2, a.0, b.0);
        let lent: Ensemble = (a.0..=b.0).map(|x| p(x, a.1, a.2)).collect();
        assert_eq!(
            rangee, lent,
            "rangée y={} z={} x={}..={}",
            a.1, a.2, a.0, b.0
        );
        assert_eq!(n, (b.0 - a.0 + 1) as u64);
        assert_eq!(rangee.inserer_rangee(a.1, a.2, a.0, b.0), 0, "rien de neuf");
    }
}

#[test]
fn une_rangee_au_bout_de_l_espace_ne_deborde_pas() {
    let mut e = Ensemble::new();
    assert_eq!(e.inserer_rangee(0, 0, i32::MAX - 20, i32::MAX), 21);
    assert_eq!(e.inserer_rangee(0, 0, i32::MIN, i32::MIN + 20), 21);
    assert!(e.contient(p(i32::MAX, 0, 0)));
    assert!(e.contient(p(i32::MIN, 0, 0)));
    assert_eq!(
        e.inserer_rangee(0, 0, 5, 4),
        0,
        "une rangée retournée est vide"
    );
}

#[test]
fn union_difference_et_intersection_suivent_la_reference() {
    let mut g = Graine(7);
    for _ in 0..40 {
        let (a, ra) = tire(&mut g, 2_000);
        let (b, rb) = {
            let mut g2 = Graine(g.suivant());
            let (mut b, mut rb) = tire(&mut g2, 2_000);
            // Une section pleine de A en partie retirée de B : la différence
            // doit savoir rendre une section pleine partielle.
            for q in cases_de(&boite((-16, -16, 0), (-9, -1, 15))) {
                b.retirer(q);
                rb.remove(&q);
            }
            (b, rb)
        };
        let mut u = a.clone();
        u.unir(&b);
        let ru: BTreeSet<_> = ra.union(&rb).copied().collect();
        assert_eq!(u.cases().collect::<BTreeSet<_>>(), ru);
        assert_eq!(u.len(), ru.len() as u64);

        let mut d = a.clone();
        d.retrancher(&b);
        let rd: BTreeSet<_> = ra.difference(&rb).copied().collect();
        assert_eq!(d.cases().collect::<BTreeSet<_>>(), rd);
        assert_eq!(d.len(), rd.len() as u64);

        let mut i = a.clone();
        i.intersecter(&b);
        let ri: BTreeSet<_> = ra.intersection(&rb).copied().collect();
        assert_eq!(i.cases().collect::<BTreeSet<_>>(), ri);
        assert_eq!(i.len(), ri.len() as u64);

        // L'invariant tient après chaque opération : aucune section vide.
        for e in [&u, &d, &i] {
            assert!(e.sections().all(|(_, b)| !b.est_vide()));
        }
        // A − A est vide, sections comprises.
        let mut zero = a.clone();
        zero.retrancher(&a);
        assert_eq!(zero, Ensemble::new());
    }
}

#[test]
fn la_couverture_par_section_est_exacte_sur_les_4096_cases() {
    let mut g = Graine(0xC0DE);
    let (e, _) = tire(&mut g, 3_000);
    let f = Forme::cases(e.clone());
    let b = e.bornes().unwrap();
    let large = BBox::new(
        p(b.min.x - 16, b.min.y - 16, b.min.z - 16),
        p(b.max.x + 16, b.max.y + 16, b.max.z + 16),
    );
    let mut vus = [0usize; 3];
    for s in large.sections() {
        let o = s.min_block();
        let mut dedans = 0;
        for q in cases_de(&BBox::new(o, p(o.x + 15, o.y + 15, o.z + 15))) {
            if f.contient(q.x, q.y, q.z) {
                dedans += 1;
            }
        }
        match f.couverture(s) {
            Couverture::Dedans => {
                vus[0] += 1;
                assert_eq!(dedans, 4096, "« Dedans » à {s:?}");
            }
            Couverture::Dehors => {
                vus[1] += 1;
                assert_eq!(dedans, 0, "« Dehors » à {s:?}");
            }
            Couverture::Partielle => {
                vus[2] += 1;
                assert!(
                    dedans > 0 && dedans < 4096,
                    "« Partielle » à {s:?} : {dedans}"
                );
            }
        }
    }
    assert!(vus.iter().all(|&n| n > 0), "les trois verdicts : {vus:?}");
}

#[test]
fn la_couverture_d_une_boite_quelconque_compte_juste() {
    // Le chemin des formes COMPOSÉES — une coque dont l'extérieur est un
    // ensemble — et de toute boîte qui ne serait pas une section.
    let mut g = Graine(99);
    let (e, r) = tire(&mut g, 4_000);
    for _ in 0..400 {
        let a = [g.entre(-45, 45), g.entre(-45, 45), g.entre(-45, 45)];
        let h = [
            a[0] + g.entre(0, 12),
            a[1] + g.entre(0, 12),
            a[2] + g.entre(0, 12),
        ];
        let bx = BBox::new(p(a[0], a[1], a[2]), p(h[0], h[1], h[2]));
        let n = cases_de(&bx).filter(|q| r.contains(q)).count() as u128;
        let attendu = if n == 0 {
            Couverture::Dehors
        } else if n == bx.volume() {
            Couverture::Dedans
        } else {
            Couverture::Partielle
        };
        assert_eq!(e.couverture_boite(a, h), attendu, "{bx:?} : {n} cases");
    }
    // Une boîte DANS la section pleine, qui n'est pas la section : Dedans.
    assert_eq!(
        e.couverture_boite([-10, -10, 2], [-3, -2, 9]),
        Couverture::Dedans
    );
}

#[test]
fn une_section_pleine_a_une_case_pres_n_est_pas_pleine() {
    // Le chemin rapide d'une section ne vaut que pour une section PLEINE. Le
    // tirage aléatoire n'en approche jamais — quelques milliers de cases
    // semées sur des dizaines de sections — donc le cas limite s'écrit à la
    // main : « presque pleine » prise pour pleine ferait écrire la case qui
    // manque, et rien ne le verrait sur une capture.
    let s = SectionPos::new(1, -3, 2);
    let o = s.min_block();
    let section = BBox::new(o, p(o.x + 15, o.y + 15, o.z + 15));
    for trou in [
        o,
        p(o.x + 15, o.y + 15, o.z + 15),
        p(o.x + 7, o.y + 9, o.z + 3),
    ] {
        let mut e = Ensemble::depuis_boite(&section);
        assert_eq!(e.couverture(s), Couverture::Dedans);
        e.retirer(trou);
        assert_eq!(e.len(), 4095);
        assert_eq!(e.couverture(s), Couverture::Partielle, "trou en {trou:?}");
        // Une boîte qui n'est pas la section et qui contient le trou : à une
        // case près, elle n'est pas couverte non plus.
        let lo = [
            (trou.x - 2).max(o.x),
            (trou.y - 2).max(o.y),
            (trou.z - 2).max(o.z),
        ];
        let hi = [
            (trou.x + 2).min(o.x + 15),
            (trou.y + 2).min(o.y + 15),
            (trou.z + 2).min(o.z + 15),
        ];
        assert_eq!(
            e.couverture_boite(lo, hi),
            Couverture::Partielle,
            "{lo:?}..{hi:?} autour de {trou:?}"
        );
        // Et la moitié de section qui évite le trou l'est entièrement.
        let x0 = if trou.x < o.x + 8 { o.x + 8 } else { o.x };
        assert_eq!(
            e.couverture_boite([x0, o.y, o.z], [x0 + 7, o.y + 15, o.z + 15]),
            Couverture::Dedans
        );
    }
}

#[test]
fn une_coque_dont_l_exterieur_est_un_ensemble_reste_exacte() {
    let ext = Ensemble::depuis_boite(&boite((-20, -20, -20), (19, 19, 19)));
    let f = Forme::Coque {
        dehors: Box::new(Forme::cases(ext)),
        dedans: Box::new(Forme::sphere([0, 0, 0], 9.0)),
    };
    for s in boite((-36, -36, -36), (35, 35, 35)).sections() {
        let o = s.min_block();
        let dedans = cases_de(&BBox::new(o, p(o.x + 15, o.y + 15, o.z + 15)))
            .filter(|q| f.contient(q.x, q.y, q.z))
            .count();
        match f.couverture(s) {
            Couverture::Dedans => assert_eq!(dedans, 4096, "{s:?}"),
            Couverture::Dehors => assert_eq!(dedans, 0, "{s:?}"),
            Couverture::Partielle => {}
        }
    }
}

#[test]
fn les_bornes_sont_celles_des_cases_pas_des_sections() {
    let mut g = Graine(3);
    for _ in 0..200 {
        let mut e = Ensemble::new();
        let mut r = Vec::new();
        for _ in 0..g.entre(1, 30) {
            let q = p(g.entre(-70, 70), g.entre(-70, 70), g.entre(-70, 70));
            e.inserer(q);
            r.push(q);
        }
        let b = e.bornes().unwrap();
        let mn = p(
            r.iter().map(|q| q.x).min().unwrap(),
            r.iter().map(|q| q.y).min().unwrap(),
            r.iter().map(|q| q.z).min().unwrap(),
        );
        let mx = p(
            r.iter().map(|q| q.x).max().unwrap(),
            r.iter().map(|q| q.y).max().unwrap(),
            r.iter().map(|q| q.z).max().unwrap(),
        );
        assert_eq!((b.min, b.max), (mn, mx));
    }
    assert_eq!(Ensemble::new().bornes(), None);
    // Une case seule à −1 : la boîte est cette case, pas la section −1.
    let seule: Ensemble = [p(-1, -1, -1)].into_iter().collect();
    assert_eq!(seule.bornes(), Some(BBox::single(p(-1, -1, -1))));
}

#[test]
fn le_cout_d_une_boite_se_dit_sans_la_construire() {
    let b = boite((0, 0, 0), (15, 15, 15));
    assert_eq!(
        Ensemble::octets_d_une_boite(&b),
        Ensemble::depuis_boite(&b).octets() as u128
    );
    let b = boite((-1, -1, -1), (16, 16, 16));
    assert_eq!(
        Ensemble::octets_d_une_boite(&b),
        Ensemble::depuis_boite(&b).octets() as u128
    );
    // Tout le monde : la question ne coûte rien, et la réponse dépasse tout.
    let monde = boite(
        (-30_000_000, -64, -30_000_000),
        (30_000_000, 319, 30_000_000),
    );
    assert!(Ensemble::octets_d_une_boite(&monde) > tf_ops::ensemble::PLAFOND_OCTETS as u128);
}

// ── le contour ──────────────────────────────────────────────────────────────

/// La référence : TOUTES les arêtes de la boîte élargie d'un, jugées une par
/// une sur les quatre cases qui les entourent. Aucune case propriétaire,
/// aucune fusion, aucun ordre — rien de ce que la version rapide fait pour
/// aller vite.
fn aretes_lentes(r: &BTreeSet<BlockPos>) -> BTreeSet<(usize, [i64; 3])> {
    let mut sortie = BTreeSet::new();
    let (Some(lo), Some(hi)) = (
        r.iter()
            .map(|q| [q.x, q.y, q.z])
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]),
        r.iter()
            .map(|q| [q.x, q.y, q.z])
            .reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]),
    ) else {
        return sortie;
    };
    let dans = |v: [i64; 3]| r.contains(&p(v[0] as i32, v[1] as i32, v[2] as i32));
    for axe in 0..3 {
        let (ib, ic) = [(1, 2), (0, 2), (0, 1)][axe];
        for a in lo[axe] as i64..=hi[axe] as i64 {
            for b in lo[ib] as i64..=hi[ib] as i64 + 1 {
                for c in lo[ic] as i64..=hi[ic] as i64 + 1 {
                    let mut n = 0;
                    let mut occ = [false; 4];
                    for (q, o) in occ.iter_mut().enumerate() {
                        let mut v = [0i64; 3];
                        v[axe] = a;
                        v[ib] = b - 1 + (q & 1) as i64;
                        v[ic] = c - 1 + (q >> 1) as i64;
                        *o = dans(v);
                        n += *o as usize;
                    }
                    let vue = n == 1 || n == 3 || (n == 2 && occ[0] == occ[3]);
                    if vue {
                        let mut v = [0i64; 3];
                        v[axe] = a;
                        v[ib] = b;
                        v[ic] = c;
                        sortie.insert((axe, v));
                    }
                }
            }
        }
    }
    sortie
}

/// Les segments fusionnés, redécoupés en arêtes UNITAIRES.
fn unitaires(segs: &[Arete]) -> BTreeSet<(usize, [i64; 3])> {
    let mut sortie = BTreeSet::new();
    for [a, b] in segs {
        let axe = (0..3).find(|&k| a[k] != b[k]).expect("un segment non nul");
        for k in 0..3 {
            if k != axe {
                assert_eq!(a[k], b[k], "un segment suit un seul axe");
            }
        }
        assert!(b[axe] > a[axe], "un segment va dans le sens de l'axe");
        for t in a[axe]..b[axe] {
            let mut v = *a;
            v[axe] = t;
            assert!(sortie.insert((axe, v)), "arête {v:?} rendue deux fois");
        }
    }
    sortie
}

#[test]
fn une_boite_a_douze_aretes() {
    for b in [
        boite((0, 0, 0), (0, 0, 0)),
        boite((-3, 5, 2), (4, 5, 2)),
        boite((-20, -20, -20), (20, 7, 33)),
    ] {
        let e = Ensemble::depuis_boite(&b);
        let segs = e.aretes(1_000_000).unwrap();
        assert_eq!(segs.len(), 12, "{b:?} : {segs:?}");
    }
}

#[test]
fn le_contour_est_celui_de_la_reference() {
    let mut g = Graine(0xA4E7);
    for tour in 0..60 {
        let mut e = Ensemble::new();
        let mut r = BTreeSet::new();
        // Des petits amas, pour avoir des faces planes, des coins rentrants
        // et des contacts en diagonale — les quatre cas de la règle.
        for _ in 0..g.entre(1, 6) {
            let c = (g.entre(-20, 20), g.entre(-20, 20), g.entre(-20, 20));
            let d = (g.entre(0, 4), g.entre(0, 4), g.entre(0, 4));
            let b = boite(c, (c.0 + d.0, c.1 + d.1, c.2 + d.2));
            e.inserer_boite(&b);
            r.extend(cases_de(&b));
        }
        for _ in 0..g.entre(0, 30) {
            let q = p(g.entre(-22, 22), g.entre(-22, 22), g.entre(-22, 22));
            e.inserer(q);
            r.insert(q);
        }
        let segs = e.aretes(10_000_000).unwrap();
        assert_eq!(unitaires(&segs), aretes_lentes(&r), "tour {tour}");
        // FUSIONNÉS : aucun segment ne prolonge un autre sur le même axe.
        let mut fins = BTreeSet::new();
        for [a, b] in &segs {
            let axe = (0..3).find(|&k| a[k] != b[k]).unwrap();
            fins.insert((axe, *b));
        }
        for [a, b] in &segs {
            let axe = (0..3).find(|&k| a[k] != b[k]).unwrap();
            assert!(
                !fins.contains(&(axe, *a)),
                "tour {tour} : {a:?} prolonge un segment"
            );
        }
    }
}

#[test]
fn deux_cases_en_diagonale_partagent_une_arete_vue_une_fois() {
    let e: Ensemble = [p(0, 0, 0), p(1, 1, 0)].into_iter().collect();
    let u = unitaires(&e.aretes(1000).unwrap());
    // L'arête commune, le long de Z, au coin (1, 1).
    assert!(u.contains(&(2, [1, 1, 0])));
    // Deux cubes de douze arêtes, l'arête commune comptée UNE fois.
    assert_eq!(u.len(), 23);
}

#[test]
fn un_contour_trop_long_se_refuse() {
    let mut e = Ensemble::new();
    // Un damier : chaque case est isolée, douze arêtes chacune.
    for x in 0..40 {
        for z in 0..40 {
            if (x + z) % 2 == 0 {
                e.inserer(p(x * 2, 0, z * 2));
            }
        }
    }
    assert!(e.aretes(100).is_none(), "le plafond coupe");
    assert!(e.aretes(100_000).is_some());
    // Au bord près : une case seule a douze arêtes unitaires.
    let seule: Ensemble = [p(3, 4, 5)].into_iter().collect();
    assert!(seule.aretes(11).is_none());
    assert_eq!(seule.aretes(12).map(|a| a.len()), Some(12));
}

// ── branché au plan ─────────────────────────────────────────────────────────

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;

fn staging() -> Staging<MemorySource, MemorySource> {
    let m = MemorySource::new();
    m.put_region(
        SURFACE,
        DOSSIER,
        RegionPos { x: 0, z: 0 },
        region(&Terrain::petite()),
    );
    Staging::new(m, MemorySource::new())
}

#[test]
fn un_plan_dans_un_ensemble_n_ecrit_que_ses_cases() {
    let st = staging();
    let mut i = Interner::new();
    let marque = i.intern("minecraft:bedrock");
    // Une section pleine (le chemin rapide), une rangée qui traverse trois
    // sections, et des cases semées : les trois verdicts dans la même
    // opération.
    let mut e = Ensemble::new();
    e.inserer_boite(&boite((16, -48, 16), (31, -33, 31)));
    e.inserer_rangee(-40, 40, 5, 44);
    let mut g = Graine(11);
    for _ in 0..500 {
        e.inserer(p(g.entre(0, 60), g.entre(-60, -10), g.entre(0, 60)));
    }
    // Une seconde section pleine, à UNE case près — retirée après le semis
    // pour qu'il ne la rebouche pas : elle doit passer par l'étage bloc, et
    // la case manquante rester telle quelle.
    e.inserer_boite(&boite((32, -32, 32), (47, -17, 47)));
    e.retirer(p(40, -25, 37));
    let forme = Forme::cases(e.clone());
    let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(marque))
        .dans(forme.clone())
        .en_comptant();
    let tout = boite((0, -64, 0), (255, 127, 255));
    let portee = plan.portee(&tout);
    assert_eq!(Some(portee), e.bornes(), "on ne paie que l'ensemble");
    let r = appliquer(&st, &SURFACE, DOSSIER, &portee, &plan, &i).unwrap();

    // La section pleine a gardé le chemin rapide.
    assert!(
        r.etages[1] + r.etages[2] > 0,
        "aucune section rapide : {:?}",
        r.etages
    );

    // On RELIT, et chaque case est du bon côté.
    let relu = copier(&st, &SURFACE, DOSSIER, &portee, &mut i).unwrap();
    let mut marquees = 0u64;
    for q in cases_de(&portee) {
        let (x, y, z) = (
            (q.x - portee.min.x) as u32,
            (q.y - portee.min.y) as u32,
            (q.z - portee.min.z) as u32,
        );
        let vu = relu.get(x, y, z) == Some(marque);
        assert_eq!(vu, e.contient(q), "la case {q:?} est du mauvais côté");
        marquees += vu as u64;
    }
    assert_eq!(marquees, e.len());
    assert!(
        r.blocs.unwrap() <= e.len(),
        "le compte ne dépasse pas l'ensemble"
    );
}
