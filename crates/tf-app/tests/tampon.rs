//! **Le tampon, sans monde** : ce qu'un numéro de tirage donne, où un plan se
//! pose contre une face, et le repère qui dit comment il est tourné.
//!
//! Le croisement avec ce que le fil moteur POSE vraiment est dans
//! `tests/moteur.rs` ; ce que l'état en fait, dans `tests/outils.rs`.

use std::path::PathBuf;

use tf_app::etat::ORIENTATIONS;
use tf_app::tampon::{self, ReglageTampon, Source, PLANS_MAX, POIDS_MAX};
use tf_blocks::Transfo;
use tf_ops::TransfoBoite;
use tf_world::coords::{BBox, BlockPos};
use tf_world::selection::{Direction, DIRECTIONS};

/// Assez de tirages pour qu'une part se mesure à ±0,012 : l'écart type d'une
/// fréquence y vaut au plus 0,002, la tolérance en fait six.
const TIRAGES: u32 = 60_000;
const TOLERANCE: f64 = 0.012;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

/// Un tampon de `n` plans de poids 1.
fn reglage(n: usize, tourner: bool, retourner: bool) -> ReglageTampon {
    let mut r = ReglageTampon {
        source: Source::Plans,
        tourner,
        retourner,
        ..Default::default()
    };
    for i in 0..n {
        r.ajouter(PathBuf::from(format!("plans/p{i}.schem")), format!("p{i}"))
            .unwrap();
    }
    r
}

/// **Un numéro de tirage se rejoue à l'identique** — c'est ce qui fait que
/// l'aperçu montre ce que le clic posera — et deux numéros, ou deux graines,
/// tirent autre chose : sur trente couples possibles, le suivant ne redonne
/// le même qu'une fois sur trente.
#[test]
fn un_tirage_se_rejoue_a_l_identique() {
    let mut r = reglage(5, true, true);
    let (mut autre_numero, mut autre_graine) = (0, 0);
    for t in 0..2_000u32 {
        r.tirage = t;
        let ici = tampon::tirer(7, &r, None).unwrap();
        assert_eq!(tampon::tirer(7, &r, None), Some(ici), "le même numéro");
        assert!(ici.plan.unwrap() < 5);
        assert!(ORIENTATIONS.contains(&ici.transfo));
        autre_graine += usize::from(tampon::tirer(8, &r, None) != Some(ici));
        r.tirage = t + 1;
        autre_numero += usize::from(tampon::tirer(7, &r, None) != Some(ici));
    }
    assert!(autre_numero > 1_800, "{autre_numero} sur 2 000");
    assert!(autre_graine > 1_800, "{autre_graine} sur 2 000");
}

/// **Un plan tombe selon son poids** : neuf fois plus souvent que celui qui
/// pèse un, jamais s'il ne pèse rien. Rien à tirer quand rien ne pèse.
#[test]
fn un_plan_tombe_selon_son_poids() {
    let poids = [POIDS_MAX, 1, 3, 0, 2];
    let total: u32 = poids.iter().sum();
    let mut vus = [0u32; 5];
    for t in 0..TIRAGES {
        vus[tampon::choisir_plan(3, t, &poids).unwrap()] += 1;
    }
    for (i, (&n, &w)) in vus.iter().zip(&poids).enumerate() {
        let part = n as f64 / TIRAGES as f64;
        let voulue = w as f64 / total as f64;
        assert!(
            (part - voulue).abs() < TOLERANCE,
            "plan {i} : {part} pour {voulue}"
        );
    }
    assert_eq!(vus[3], 0, "un poids nul ne tombe jamais");
    assert_eq!(tampon::choisir_plan(3, 0, &[]), None);
    assert_eq!(tampon::choisir_plan(3, 0, &[0, 0]), None);
    assert!((0..100).all(|t| tampon::choisir_plan(3, t, &[4]) == Some(0)));
    // Un plan seul, au poids de départ : c'est lui, à chaque fois.
    assert!((0..100).all(|t| tampon::choisir_plan(3, t, &[1]) == Some(0)));
    assert!((0..100).all(|t| tampon::choisir_plan(3, t, &[0, 1]) == Some(1)));
    // Des plans demandés sans aucun qui pèse : rien à poser.
    let mut r = reglage(2, false, false);
    r.plans.iter_mut().for_each(|p| p.poids = 0);
    assert_eq!(tampon::tirer(3, &r, None), None);
    // Le presse-papiers n'a rien à tirer : il est toujours là.
    r.source = Source::Presse;
    assert_eq!(
        tampon::tirer(3, &r, Some(Transfo::Rot90)),
        Some(tampon::Tirage {
            plan: None,
            transfo: Some(Transfo::Rot90)
        })
    );
}

/// **Les orientations tombent à parts égales**, parmi celles que le réglage
/// demande : tourner ne retourne jamais, retourner ne tourne jamais, les
/// deux tirent les six — et « telle quelle » est toujours du nombre. Sans
/// hasard, l'orientation est celle qu'on a choisie à la main, quel que soit
/// le numéro.
#[test]
fn les_orientations_tombent_a_parts_egales() {
    for (tourner, retourner) in [(true, false), (false, true), (true, true)] {
        let mut r = reglage(1, tourner, retourner);
        let permises: Vec<Option<Transfo>> = ORIENTATIONS
            .into_iter()
            .filter(|t| match t {
                None => true,
                Some(t) if t.est_miroir() => retourner,
                Some(_) => tourner,
            })
            .collect();
        assert_eq!(r.orientations().as_deref(), Some(&permises[..]));
        let mut vus = vec![0u32; permises.len()];
        for t in 0..TIRAGES {
            r.tirage = t;
            let o = tampon::choisir_orientation(11, &r, Some(Transfo::MiroirZ));
            let i = permises.iter().position(|&x| x == o);
            vus[i.unwrap_or_else(|| panic!("{o:?} n'est pas permise"))] += 1;
        }
        for (o, n) in permises.iter().zip(&vus) {
            let part = *n as f64 / TIRAGES as f64;
            let voulue = 1.0 / permises.len() as f64;
            assert!(
                (part - voulue).abs() < TOLERANCE,
                "{o:?} ({tourner}, {retourner}) : {part}"
            );
        }
    }
    let mut r = reglage(1, false, false);
    assert_eq!(r.orientations(), None);
    for main in ORIENTATIONS {
        for t in 0..50 {
            r.tirage = t;
            assert_eq!(tampon::choisir_orientation(11, &r, main), main);
        }
    }
}

/// **Le plan et l'orientation ne se tirent pas l'un l'autre** : deux plans,
/// quatre quarts de tour, huit couples à un huitième chacun. Un même sel
/// pour les deux tirages les lierait — un plan tomberait toujours tourné
/// pareil.
#[test]
fn le_plan_et_l_orientation_sont_independants() {
    let mut r = reglage(2, true, false);
    let mut couples = std::collections::HashMap::new();
    for t in 0..TIRAGES {
        r.tirage = t;
        let tir = tampon::tirer(5, &r, None).unwrap();
        *couples.entry((tir.plan, tir.transfo)).or_insert(0u32) += 1;
    }
    assert_eq!(couples.len(), 8, "{couples:?}");
    for (c, n) in couples {
        let part = n as f64 / TIRAGES as f64;
        assert!((part - 0.125).abs() < TOLERANCE, "{c:?} : {part}");
    }
}

/// **La taille d'un plan tourné est la boîte de ses cases tournées** — ce
/// que le presse-papiers fait de chaque case, pas une règle à part.
#[test]
fn la_taille_orientee_couvre_les_cases_orientees() {
    for taille in [[1, 1, 1], [4, 2, 1], [3, 5, 7], [2, 9, 6]] {
        let [sx, sy, sz] = taille;
        for t in ORIENTATIONS {
            let o = tampon::taille_orientee(taille, t);
            assert_eq!(o[1], sy, "la hauteur ne bouge pas");
            let (mut mx, mut mz) = (0, 0);
            for x in 0..sx {
                for z in 0..sz {
                    let (ax, az) = t.map_or((x, z), |t| t.case_apres((x, z), (sx, sz)));
                    assert!(ax < o[0] && az < o[2], "{t:?} sort de {o:?}");
                    (mx, mz) = (mx.max(ax), mz.max(az));
                }
            }
            assert_eq!([mx + 1, sy, mz + 1], o, "{t:?} : rien de vide autour");
        }
    }
}

/// **Un plan se pose CONTRE la face visée, centré sur elle** : il contient
/// la case de pose et pas le bloc visé, son bout côté face est sur la case de
/// pose, et sur les deux autres axes il déborde d'autant de chaque côté — la
/// case de trop d'une largeur paire du côté bas.
#[test]
fn le_plan_se_pose_contre_la_face_centre_sur_elle() {
    let pose = p(10, 64, -7);
    for face in DIRECTIONS {
        let [dx, dy, dz] = face.pas();
        let vise = p(pose.x - dx, pose.y - dy, pose.z - dz);
        for taille in [[1, 1, 1], [3, 5, 7], [4, 2, 6], [2, 9, 1]] {
            let b = tampon::boite(pose, face, taille).unwrap();
            let (sx, sy, sz) = b.size();
            assert_eq!([sx, sy, sz], taille);
            assert!(b.contains(pose), "{face:?} {taille:?}");
            assert!(!b.contains(vise), "{face:?} {taille:?} : dans le bloc visé");
            let (min, max) = ([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]);
            let ici = [pose.x, pose.y, pose.z];
            for k in 0..3 {
                if k == face.axe() {
                    let bout = if face.positif() { min[k] } else { max[k] };
                    assert_eq!(bout, ici[k], "{face:?} {taille:?} : collé à la face");
                } else {
                    let (bas, haut) = (ici[k] - min[k], max[k] - ici[k]);
                    assert_eq!(bas, taille[k] as i32 / 2, "{face:?} {taille:?} axe {k}");
                    assert!(
                        haut == bas || haut == bas - 1,
                        "{face:?} {taille:?} axe {k}"
                    );
                }
            }
        }
    }
    // Sur un sol : le pied sur la case, centré.
    assert_eq!(
        tampon::boite(p(0, 65, 0), Direction::PlusY, [5, 9, 5]),
        Some(BBox::new(p(-2, 65, -2), p(2, 73, 2)))
    );
}

/// **Ce qui ne tient pas ne se pose pas** : une taille vide, ou une boîte
/// qui sortirait des entiers — jamais un débordement.
#[test]
fn un_plan_qui_ne_tient_pas_ne_se_pose_pas() {
    for k in 0..3 {
        let mut t = [3, 3, 3];
        t[k] = 0;
        assert_eq!(tampon::boite(p(0, 0, 0), Direction::PlusY, t), None);
    }
    let (max, min) = (i32::MAX, i32::MIN);
    for (pose, face) in [
        (p(0, max, 0), Direction::PlusY),
        (p(0, min, 0), Direction::MoinsY),
        (p(max, 0, 0), Direction::PlusX),
        (p(min, 0, 0), Direction::MoinsX),
        (p(0, 0, max), Direction::PlusZ),
        (p(0, 0, min), Direction::MoinsZ),
        // Centré : la moitié déborde des deux côtés.
        (p(max, 0, 0), Direction::PlusY),
        (p(min, 0, 0), Direction::PlusY),
    ] {
        assert_eq!(
            tampon::boite(pose, face, [3, 3, 3]),
            None,
            "{pose:?} {face:?}"
        );
        assert_eq!(
            tampon::boite(pose, face, [1, 1, 1]),
            Some(BBox::single(pose)),
            "une case tient toujours"
        );
    }
    assert_eq!(
        tampon::boite(p(0, max - 2, 0), Direction::PlusY, [1, 3, 1]),
        Some(BBox::new(p(0, max - 2, 0), p(0, max, 0))),
        "jusqu'au bout exact"
    );
}

/// **Le repère dit comment le plan arrive** : deux orientations qui
/// envoient chaque case au même endroit donnent le même repère, et deux qui
/// ne le font pas en donnent deux — un plan de 2 × 2 tourné d'un quart et le
/// même retourné compris, que des bras égaux confondraient. Il est posé sur
/// le dessus de la boîte, dedans.
#[test]
fn le_repere_distingue_ce_qui_bouge_les_cases() {
    let pose = p(3, 70, -4);
    for taille in [
        [1, 1, 1],
        [1, 3, 4],
        [4, 2, 1],
        [2, 1, 2],
        [2, 5, 2],
        [3, 1, 5],
        [5, 2, 3],
    ] {
        let [sx, _, sz] = taille;
        let cases = |t: Option<Transfo>| -> Vec<(u32, u32)> {
            let mut v = Vec::new();
            for x in 0..sx {
                for z in 0..sz {
                    v.push(t.map_or((x, z), |t| t.case_apres((x, z), (sx, sz))));
                }
            }
            v
        };
        let repere = |t: Option<Transfo>| {
            let b =
                tampon::boite(pose, Direction::PlusY, tampon::taille_orientee(taille, t)).unwrap();
            let r = tampon::repere(b, taille, t).unwrap();
            for q in r {
                assert_eq!(q[1], b.max.y as f32 + 1.0, "sur le dessus");
                assert!(q[0] > b.min.x as f32 && q[0] < b.max.x as f32 + 1.0);
                assert!(q[2] > b.min.z as f32 && q[2] < b.max.z as f32 + 1.0);
            }
            r
        };
        for a in ORIENTATIONS {
            for b in ORIENTATIONS {
                assert_eq!(
                    cases(a) == cases(b),
                    repere(a) == repere(b),
                    "{taille:?} : {a:?} contre {b:?}"
                );
            }
        }
    }
    // Tel quel : le coin nord-ouest, le bout nord-est, une demi-case au sud.
    let b = BBox::new(p(0, 0, 0), p(4, 1, 2));
    assert_eq!(
        tampon::repere(b, [5, 2, 3], None),
        Some([[0.5, 2.0, 0.5], [4.5, 2.0, 0.5], [0.5, 2.0, 1.0]])
    );
    assert_eq!(tampon::repere(b, [0, 2, 3], None), None);
    assert_eq!(tampon::repere(b, [5, 2, 0], None), None);
}

/// **Un plan n'entre qu'une fois, et le tampon a un fond** — ce qu'il rend
/// dit pourquoi il refuse ; un plan neuf pèse un.
#[test]
fn le_tampon_refuse_un_doublon_et_le_trop_plein() {
    let mut r = ReglageTampon::default();
    r.ajouter("a.schem".into(), "a".into()).unwrap();
    assert_eq!(r.plans[0].poids, 1);
    assert_eq!(
        r.ajouter("a.schem".into(), "a encore".into()),
        Err("déjà dans le tampon")
    );
    for i in 1..PLANS_MAX {
        r.ajouter(format!("p{i}.schem").into(), format!("p{i}"))
            .unwrap();
    }
    assert_eq!(
        r.ajouter("un de trop.schem".into(), "un de trop".into()),
        Err("le tampon est plein")
    );
    assert_eq!(r.plans.len(), PLANS_MAX);
}

/// **Les tirages sont FIGÉS** : la même graine redonne la même suite d'une
/// version à l'autre — le plan et l'orientation de chaque numéro. Changer un
/// sel, le hachage ou la règle des bits hauts change cette suite, et c'est ce
/// test qui le dit : la forêt qu'on a vue avec une graine reviendrait autre.
#[test]
fn les_tirages_sont_figes() {
    let mut r = reglage(3, true, true);
    for (p, poids) in r.plans.iter_mut().zip([1, 2, 3]) {
        p.poids = poids;
    }
    let vus: Vec<(usize, &str)> = (0..16)
        .map(|t| {
            r.tirage = t;
            let x = tampon::tirer(42, &r, None).unwrap();
            (x.plan.unwrap(), tf_app::etat::nom_orientation(x.transfo))
        })
        .collect();
    assert_eq!(
        vus,
        [
            (2, "miroir est-ouest"),
            (2, "telle quelle"),
            (1, "trois quarts de tour"),
            (0, "trois quarts de tour"),
            (2, "telle quelle"),
            (1, "miroir est-ouest"),
            (0, "trois quarts de tour"),
            (0, "trois quarts de tour"),
            (2, "demi-tour"),
            (2, "quart de tour"),
            (2, "quart de tour"),
            (0, "telle quelle"),
            (2, "trois quarts de tour"),
            (2, "telle quelle"),
            (0, "telle quelle"),
            (2, "miroir est-ouest"),
        ]
    );
}
