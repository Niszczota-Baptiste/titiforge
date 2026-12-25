//! Le bruit : ce qu'il doit VOULOIR DIRE, puis sa jonction avec le reste.
//!
//! Un champ de bruit se trompe sans rien casser : un Perlin qui saute d'une
//! case du réseau à l'autre, des parts qui ne sont pas celles demandées, un
//! étirement appliqué au mauvais axe — chaque image reste plausible, puisque
//! c'est du bruit. Les propriétés se disent donc par ce qu'elles VEULENT
//! DIRE (un nœud du réseau vaut zéro, une part se mesure, une colonne à plat
//! est d'un seul bloc), et les valeurs se figent à part : un arrondi déplacé
//! ne casse aucune propriété, il change seulement des blocs.

use tf_anvil::{bits_for, Interner, Packing, Section, StateId, VOL};
use tf_bench::{region, Terrain};
use tf_ops::bruit::{
    blanc2, blanc3, germes2, germes3, perlin2, perlin3, Bruit, Champ, GenreBruit, TirageBruit,
    DESORDRE_MAX, ECHELLE_MAX, ETIREMENT_MAX, GAIN_MAX, LACUNARITE_MAX, LACUNARITE_MIN,
    OCTAVES_MAX, QUANTILES, VARIANTE_MAX,
};
use tf_ops::catalogue::{bruit_de, construire, Erreur, Params, Valeur, GENRES_DE_BRUIT};
use tf_ops::degrade::{Passage, BANDES_MAX, RAMPE};
use tf_ops::edition::copier;
use tf_ops::executer::{executer, Options};
use tf_ops::hash::hash3;
use tf_ops::plan::{Etage, Plan};
use tf_ops::{Masque, Motif, Travail};
use tf_world::coords::{BBox, BlockPos, RegionPos, SectionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const A: StateId = 11;
const B: StateId = 12;
const C: StateId = 13;
const D: StateId = 14;

fn bruit(bandes: &[(u32, StateId)], champ: Champ, passage: Passage) -> Bruit {
    Bruit::nouveau(bandes.to_vec(), champ, passage).unwrap()
}

fn champ(genre: GenreBruit, echelle: u32) -> Champ {
    Champ {
        genre,
        echelle,
        ..Champ::default()
    }
}

/// Un flottant dans [0, 1[ tiré de l'indice `i` — pour semer des points sans
/// état.
fn alea(i: i32, sel: u64) -> f64 {
    (hash3(i, 0, 0, sel) >> 11) as f64 / (1u64 << 53) as f64
}

/// Les cases d'une boîte, en YZX.
fn cases(min: [i32; 3], taille: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (0..taille[1]).flat_map(move |y| {
        (0..taille[2])
            .flat_map(move |z| (0..taille[0]).map(move |x| [min[0] + x, min[1] + y, min[2] + z]))
    })
}

/// La part des couples de voisines, axe par axe, qui tombent dans le même
/// bloc.
fn accords(t: &TirageBruit, seed: u64) -> [f64; 3] {
    let mut oui = [0u32; 3];
    let mut n = 0u32;
    for [x, y, z] in cases([-48, -16, -48], [96, 32, 96]) {
        let ici = t.indice(x, y, z, seed);
        oui[0] += (t.indice(x + 1, y, z, seed) == ici) as u32;
        oui[1] += (t.indice(x, y + 1, z, seed) == ici) as u32;
        oui[2] += (t.indice(x, y, z + 1, seed) == ici) as u32;
        n += 1;
    }
    oui.map(|o| o as f64 / n as f64)
}

// ── les champs ──────────────────────────────────────────────────────────────

/// **Le Perlin s'annule sur chaque nœud du réseau**, ne saute pas d'une case
/// à l'autre, reste dans sa borne analytique — √(N/4) fois la longueur d'un
/// gradient — et se centre sur zéro sans être plat.
#[test]
fn le_perlin_s_annule_sur_les_noeuds_et_ne_saute_pas() {
    for graine in [0u64, 7, u64::MAX] {
        for i in -3..=3 {
            for j in -3..=3 {
                for k in -3..=3 {
                    let n = [i as f64, j as f64, k as f64];
                    assert_eq!(perlin3(n, graine), 0.0, "{n:?}");
                    assert_eq!(perlin2([n[0], n[2]], graine), 0.0, "{n:?}");
                }
            }
        }
    }
    const N: i32 = 30_000;
    let (mut somme, mut carres) = ([0.0f64; 2], [0.0f64; 2]);
    for i in 0..N {
        let p = [
            alea(3 * i, 1) * 64.0 - 32.0,
            alea(3 * i + 1, 1) * 64.0 - 32.0,
            alea(3 * i + 2, 1) * 64.0 - 32.0,
        ];
        let (v3, v2) = (perlin3(p, 42), perlin2([p[0], p[2]], 42));
        // Les gradients 3D sont des ARÊTES du cube (longueur √2), ceux du
        // plan sont unitaires.
        assert!(v3.abs() <= 6f64.sqrt() / 2.0, "{p:?} : {v3}");
        assert!(v2.abs() <= 0.5f64.sqrt() + 1e-12, "{p:?} : {v2}");
        somme[0] += v3;
        somme[1] += v2;
        carres[0] += v3 * v3;
        carres[1] += v2 * v2;
        // De part et d'autre d'une face du réseau, la même valeur : c'est là
        // qu'un coin mal indexé ferait une marche.
        let axe = (i % 3) as usize;
        let face = p[axe].round();
        let (mut a, mut b) = (p, p);
        a[axe] = face - 1e-9;
        b[axe] = face + 1e-9;
        assert!(
            (perlin3(a, 42) - perlin3(b, 42)).abs() < 1e-7,
            "marche en {a:?}"
        );
        if axe != 1 {
            let (a2, b2) = ([a[0], a[2]], [b[0], b[2]]);
            assert!(
                (perlin2(a2, 42) - perlin2(b2, 42)).abs() < 1e-7,
                "marche en {a2:?}"
            );
        }
    }
    for d in 0..2 {
        let moyenne = somme[d] / N as f64;
        let ecart = (carres[d] / N as f64).sqrt();
        assert!(moyenne.abs() < 0.01, "{}D : moyenne {moyenne}", 3 - d);
        assert!(ecart > 0.15, "{}D : écart {ecart}", 3 - d);
    }
}

/// **Les germes** : F1 ≤ F2 ; chaque case du réseau porte le sien, donc la
/// distance au plus proche y descend à zéro ; sans désordre il est au CENTRE
/// de la case, et une face entre deux cases est à égale distance de deux
/// germes — F2 − F1 y vaut zéro, c'est la fissure.
#[test]
fn chaque_case_porte_son_germe_et_les_fissures_sont_a_egale_distance() {
    for graine in [3u64, 99] {
        for i in -2..=2 {
            for j in -2..=2 {
                for k in -2..=2 {
                    let (x, y, z) = (i as f64, j as f64, k as f64);
                    assert_eq!(germes3([x + 0.5, y + 0.5, z + 0.5], graine, 0.0).0, 0.0);
                    assert_eq!(germes3([x, y + 0.5, z + 0.5], graine, 0.0), (0.5, 0.5));
                    assert_eq!(germes2([x + 0.5, z + 0.5], graine, 0.0).0, 0.0);
                    assert_eq!(germes2([x, z + 0.5], graine, 0.0), (0.5, 0.5));
                }
            }
        }
    }
    // Au plus grand désordre, le germe est QUELQUE PART dans sa case, et
    // plus au centre : balayée finement, la distance au plus proche y
    // descend presque à zéro, et le centre en est loin le plus souvent.
    const PAS: usize = 24;
    let mut centres_vides = 0;
    let cellules = [[0i32, 0, 0], [-5, 3, 7], [11, -2, -9], [40, 40, -40]];
    for c in cellules {
        let mut min3 = f64::INFINITY;
        let mut min2 = f64::INFINITY;
        for a in 0..PAS {
            for b in 0..PAS {
                for d in 0..PAS {
                    let f = |n: usize| (n as f64 + 0.5) / PAS as f64;
                    let p = [c[0] as f64 + f(a), c[1] as f64 + f(b), c[2] as f64 + f(d)];
                    let (f1, f2) = germes3(p, 5, 1.0);
                    assert!(f1 <= f2, "{p:?}");
                    min3 = min3.min(f1);
                    if b == 0 {
                        let (g1, g2) = germes2([p[0], p[2]], 5, 1.0);
                        assert!(g1 <= g2, "{p:?}");
                        min2 = min2.min(g1);
                    }
                }
            }
        }
        assert!(min3 < 3f64.sqrt() / PAS as f64, "{c:?} : {min3}");
        assert!(min2 < 2f64.sqrt() / PAS as f64, "{c:?} : {min2}");
        let centre = [c[0] as f64 + 0.5, c[1] as f64 + 0.5, c[2] as f64 + 0.5];
        centres_vides += (germes3(centre, 5, 1.0).0 > 0.02) as u32;
    }
    assert!(centres_vides >= 3, "le désordre ne déplace rien");
}

/// **Le bruit blanc est une valeur par case du réseau**, dans [0, 1[, sans
/// lien d'une case à l'autre.
#[test]
fn le_bruit_blanc_est_une_valeur_par_case_du_reseau() {
    let mut somme = 0.0;
    const N: i32 = 20_000;
    for i in 0..N {
        let c = [(i % 41) - 20, (i / 41 % 37) - 18, i / 1517 - 6];
        let base = blanc3([c[0] as f64, c[1] as f64, c[2] as f64], 8);
        assert!((0.0..1.0).contains(&base));
        for d in [0.25, 0.5, 0.999] {
            let p = [
                c[0] as f64 + d,
                c[1] as f64 + d * 0.5,
                c[2] as f64 + (0.999 - d),
            ];
            assert_eq!(blanc3(p, 8), base, "{c:?}");
        }
        let plan = blanc2([c[0] as f64 + 0.3, c[2] as f64 + 0.7], 8);
        assert_eq!(blanc2([c[0] as f64, c[2] as f64], 8), plan);
        somme += base;
    }
    let moyenne = somme / N as f64;
    assert!((moyenne - 0.5).abs() < 0.01, "{moyenne}");
}

/// **La répartition est MESURÉE**, et elle mesure juste : celle d'un champ
/// uniforme — le bruit blanc à l'échelle 1 — est la diagonale, au grain de
/// l'échantillon près ; celle d'un Perlin se centre sur zéro.
#[test]
fn la_repartition_mesuree_est_celle_du_champ() {
    let blanc = bruit(&[(1, A), (1, B)], champ(GenreBruit::Blanc, 1), Passage::Net);
    let t = blanc.repartition();
    assert_eq!(t.len(), QUANTILES + 1);
    let mut ecart: f64 = 0.0;
    for (j, v) in t.iter().enumerate() {
        ecart = ecart.max((v - j as f64 / QUANTILES as f64).abs());
    }
    assert!(
        ecart < 0.015,
        "le blanc s'écarte de la diagonale de {ecart}"
    );
    for genre in GenreBruit::TOUS {
        let b = bruit(&[(1, A), (1, B)], champ(genre, 9), Passage::Net);
        let t = b.repartition();
        assert!(
            t.windows(2).all(|w| w[0] <= w[1]),
            "{genre:?} : pas croissante"
        );
        assert!(t[0] < t[QUANTILES], "{genre:?} : plate");
    }
    let perlin = bruit(
        &[(1, A), (1, B)],
        champ(GenreBruit::Perlin, 9),
        Passage::Net,
    );
    let mediane = perlin.repartition()[QUANTILES / 2];
    assert!(mediane.abs() < 0.02, "médiane du Perlin : {mediane}");
}

// ── ce que voit l'utilisateur ───────────────────────────────────────────────

/// **En net, chaque bloc couvre sa PART des cases** — sa largeur sur la
/// somme des largeurs —, quel que soit le genre, en trois dimensions comme à
/// plat, à une octave ou à plusieurs. C'est ce que l'égalisation achète :
/// sans elle un Perlin se masse au milieu, et le bloc du milieu prendrait
/// tout. L'échelle 1 est le cas DUR : le Perlin n'y prend que dix-sept
/// valeurs, et seules les égalités départagées tiennent les parts.
#[test]
fn en_net_chaque_bloc_couvre_sa_part_quel_que_soit_le_bruit() {
    let bandes = [(1, A), (2, B), (3, C), (4, D)];
    for genre in GenreBruit::TOUS {
        for (echelle, etirement, octaves) in [(1, 100, 1), (2, 100, 1), (3, 0, 3)] {
            let c = Champ {
                genre,
                echelle,
                etirement,
                octaves,
                ..Champ::default()
            };
            let t = bruit(&bandes, c, Passage::Net).compiler();
            let (min, taille) = if etirement == 0 {
                ([-300, 5, -300], [600, 1, 600])
            } else {
                ([-32, -20, -32], [64, 64, 64])
            };
            let mut n = [0u64; 4];
            for [x, y, z] in cases(min, taille) {
                n[t.indice(x, y, z, 12_345).unwrap()] += 1;
            }
            let total: u64 = n.iter().sum();
            for (k, &(l, _)) in bandes.iter().enumerate() {
                let part = n[k] as f64 / total as f64;
                let voulu = l as f64 / 10.0;
                assert!(
                    (part - voulu).abs() < 0.02,
                    "{genre:?} échelle {echelle}, étirement {etirement}, {octaves} octave(s) : \
                     bloc {k} à {part:.3}, voulu {voulu}"
                );
            }
        }
    }
}

/// **Les passages tramés gardent les parts** : un passage linéaire ou doux
/// rend à chaque bloc autant qu'il lui prend, puisqu'il est symétrique
/// autour du BORD — même à largeurs inégales, le cas que des parts « à poids
/// égaux » ne verraient jamais.
#[test]
fn les_passages_trames_gardent_les_parts() {
    let bandes = [(1, A), (2, B), (3, C), (4, D)];
    for genre in [GenreBruit::Perlin, GenreBruit::Fissures] {
        for passage in [Passage::Lineaire, Passage::Doux] {
            let t = bruit(&bandes, champ(genre, 2), passage).compiler();
            let mut n = [0u64; 4];
            for [x, y, z] in cases([-32, -20, -32], [64, 64, 64]) {
                n[t.indice(x, y, z, 99).unwrap()] += 1;
            }
            let total: u64 = n.iter().sum();
            for (k, &(l, _)) in bandes.iter().enumerate() {
                let part = n[k] as f64 / total as f64;
                let voulu = l as f64 / 10.0;
                assert!(
                    (part - voulu).abs() < 0.02,
                    "{genre:?} {passage:?} : bloc {k} à {part:.3}, voulu {voulu}"
                );
            }
        }
    }
}

/// **Du creux à la crête** : en net, la bande ne descend jamais quand la
/// valeur du champ monte. Les valeurs ÉGALES sont départagées au hasard et
/// n'ont donc pas d'ordre — on compare d'une valeur à la suivante.
#[test]
fn en_net_les_blocs_suivent_l_ordre_du_champ() {
    let bandes = [(2, A), (1, B), (3, C), (1, D), (2, A)];
    for genre in GenreBruit::TOUS {
        for echelle in [1, 5] {
            let t = bruit(&bandes, champ(genre, echelle), Passage::Net).compiler();
            let mut v: Vec<(f64, usize)> = cases([-20, 0, -20], [40, 24, 40])
                .map(|[x, y, z]| (t.valeur(x, y, z, 9), t.indice(x, y, z, 9).unwrap()))
                .collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut vus = [false; 5];
            let mut plafond = 0;
            let mut i = 0;
            while i < v.len() {
                let j = i + v[i..].iter().take_while(|e| e.0 == v[i].0).count();
                let bas = v[i..j].iter().map(|e| e.1).min().unwrap();
                let haut = v[i..j].iter().map(|e| e.1).max().unwrap();
                assert!(
                    bas >= plafond,
                    "{genre:?} échelle {echelle} : la valeur {} tombe dans la bande {bas} \
                     après une valeur plus basse en {plafond}",
                    v[i].0
                );
                for e in &v[i..j] {
                    vus[e.1] = true;
                }
                plafond = haut;
                i = j;
            }
            assert!(
                vus.iter().all(|&b| b),
                "{genre:?} échelle {echelle} : {vus:?}"
            );
        }
    }
}

/// **La bande « nette » est celle de l'aperçu** : en net elle est la bande
/// posée ; tramée, elle est celle que le même bruit poserait en net.
#[test]
fn la_bande_nette_est_celle_du_passage_net() {
    let bandes = [(1, A), (2, B), (1, C)];
    for genre in GenreBruit::TOUS {
        let net = bruit(&bandes, champ(genre, 4), Passage::Net).compiler();
        let doux = bruit(&bandes, champ(genre, 4), Passage::Doux).compiler();
        for [x, y, z] in cases([-10, 0, -10], [20, 10, 20]) {
            let k = net.indice(x, y, z, 3);
            assert_eq!(net.bande_nette(x, y, z, 3), k, "{genre:?} en {x},{y},{z}");
            assert_eq!(doux.bande_nette(x, y, z, 3), k, "{genre:?} en {x},{y},{z}");
        }
        let debuts = net.debuts_de_bande();
        assert_eq!(debuts.len(), 3);
        for (d, voulu) in debuts.iter().zip([0.0f32, 0.25, 0.75]) {
            assert!((d - voulu).abs() < 1e-4, "{genre:?} : {debuts:?}");
        }
    }
}

/// **Le tramage se hache sur la CASE, pas sur le niveau.** Le bruit blanc
/// à l'échelle 4 donne la même valeur aux 64 cases d'une case du réseau :
/// hachées sur le niveau, elles trameraient toutes pareil, et un passage
/// doux dessinerait des cubes au lieu d'un mélange.
#[test]
fn le_tramage_melange_les_cases_d_un_meme_niveau() {
    let t = bruit(
        &[(1, A), (1, B)],
        champ(GenreBruit::Blanc, 4),
        Passage::Doux,
    )
    .compiler();
    let mut melangees = 0;
    let mut cellules = 0;
    for i in -6..6 {
        for k in -6..6 {
            let bandes: Vec<_> = cases([4 * i, 0, 4 * k], [4, 4, 4])
                .map(|[x, y, z]| t.indice(x, y, z, 21).unwrap())
                .collect();
            let niveaux: Vec<_> = cases([4 * i, 0, 4 * k], [4, 4, 4])
                .map(|[x, y, z]| t.niveau(x, y, z, 21))
                .collect();
            assert!(
                niveaux.iter().all(|&n| n == niveaux[0]),
                "un niveau par case"
            );
            melangees += bandes.iter().any(|&b| b != bandes[0]) as u32;
            cellules += 1;
        }
    }
    assert!(
        melangees * 10 >= cellules * 3,
        "{melangees} cases mélangées sur {cellules}"
    );
}

/// **L'échelle est la taille des motifs** : plus elle grandit, plus deux
/// cases voisines tombent dans le même bloc — sur chaque axe et pour chaque
/// genre. Et le bruit blanc à l'échelle 1 n'a AUCUNE mémoire : deux voisines
/// y concordent comme deux tirages indépendants, une fois sur deux.
#[test]
fn plus_l_echelle_grandit_plus_les_voisines_se_ressemblent() {
    for genre in GenreBruit::TOUS {
        let mut avant = [0.0f64; 3];
        for echelle in [1, 4, 16] {
            let t = bruit(&[(1, A), (1, B)], champ(genre, echelle), Passage::Net).compiler();
            let a = accords(&t, 4);
            for axe in 0..3 {
                assert!(
                    a[axe] > avant[axe] + 0.02,
                    "{genre:?} échelle {echelle}, axe {axe} : {} après {}",
                    a[axe],
                    avant[axe]
                );
            }
            if genre == GenreBruit::Blanc && echelle == 1 {
                for v in a {
                    assert!((v - 0.5).abs() < 0.01, "le blanc a une mémoire : {a:?}");
                }
            }
            avant = a;
        }
    }
}

/// **Le bruit blanc dessine des PAVÉS** : l'échelle en largeur, l'échelle
/// fois l'étirement en hauteur, alignés sur la grille du monde — division
/// PLANCHER comprise, de l'autre côté de zéro.
#[test]
fn le_bruit_blanc_dessine_des_paves_de_l_echelle_et_de_la_hauteur() {
    let t = bruit(
        &[(1, A), (1, B)],
        Champ {
            genre: GenreBruit::Blanc,
            echelle: 4,
            etirement: 250,
            ..Champ::default()
        },
        Passage::Net,
    )
    .compiler();
    for [x, y, z] in cases([-12, -30, -12], [24, 60, 24]) {
        let pave = [
            x.div_euclid(4) * 4,
            y.div_euclid(10) * 10,
            z.div_euclid(4) * 4,
        ];
        assert_eq!(
            t.valeur(x, y, z, 6).to_bits(),
            t.valeur(pave[0], pave[1], pave[2], 6).to_bits(),
            "({x}, {y}, {z}) n'est pas du pavé {pave:?}"
        );
    }
    // Et deux pavés voisins diffèrent.
    assert_ne!(t.valeur(0, 0, 0, 6), t.valeur(4, 0, 0, 6));
    assert_ne!(t.valeur(0, 0, 0, 6), t.valeur(0, 10, 0, 6));
    assert_ne!(t.valeur(0, 0, 0, 6), t.valeur(0, 0, -1, 6));
}

/// **Les cellules : le premier bloc en leur cœur.** Sans désordre et à une
/// échelle impaire, la case du centre de chaque cellule tombe EXACTEMENT
/// sur son germe : la plus basse valeur du champ, donc le premier bloc.
#[test]
fn le_premier_bloc_des_cellules_tient_leur_coeur() {
    let t = bruit(
        &[(1, A), (19, B)],
        Champ {
            genre: GenreBruit::Cellules,
            echelle: 5,
            desordre: 0,
            ..Champ::default()
        },
        Passage::Net,
    )
    .compiler();
    let mut premiers = 0u32;
    let mut n = 0u32;
    for [x, y, z] in cases([-20, -10, -20], [40, 20, 40]) {
        let k = t.indice(x, y, z, 8).unwrap();
        if [x, y, z].iter().all(|c| c.rem_euclid(5) == 2) {
            assert_eq!(
                t.valeur(x, y, z, 8),
                0.0,
                "({x}, {y}, {z}) est sur son germe"
            );
            assert_eq!(k, 0, "le cœur de la cellule en ({x}, {y}, {z})");
        }
        premiers += (k == 0) as u32;
        n += 1;
    }
    let part = premiers as f64 / n as f64;
    assert!((part - 0.05).abs() < 0.01, "le premier bloc couvre {part}");
}

/// **L'étirement est la HAUTEUR des motifs**, en pour cent de leur largeur :
/// à 300 % deux voisines se ressemblent plus en hauteur qu'en largeur, à
/// 25 % moins. À 0 % le champ ne lit plus la hauteur : chaque colonne est
/// d'un seul bloc, au bit près — en net. Tramée, une colonne garde son
/// niveau, et le tramage reste par CASE, comme partout.
#[test]
fn l_etirement_allonge_les_motifs_en_hauteur() {
    for genre in GenreBruit::TOUS {
        let b = |etirement, passage| {
            bruit(
                &[(1, A), (1, B), (1, C)],
                Champ {
                    genre,
                    echelle: 4,
                    etirement,
                    ..Champ::default()
                },
                passage,
            )
            .compiler()
        };
        let haut = accords(&b(300, Passage::Net), 7);
        assert!(
            haut[1] > haut[0] + 0.03 && haut[1] > haut[2] + 0.03,
            "{genre:?} à 300 % : {haut:?}"
        );
        let bas = accords(&b(25, Passage::Net), 7);
        assert!(
            bas[1] + 0.03 < bas[0] && bas[1] + 0.03 < bas[2],
            "{genre:?} à 25 % : {bas:?}"
        );
        let (net, doux) = (b(0, Passage::Net), b(0, Passage::Doux));
        for [x, _, z] in cases([-24, 0, -24], [48, 1, 48]) {
            let v = net.valeur(x, -64, z, 7).to_bits();
            let k = net.indice(x, -64, z, 7);
            let u = doux.niveau(x, -64, z, 7);
            for y in [-63, -1, 0, 100, 319] {
                assert_eq!(net.valeur(x, y, z, 7).to_bits(), v, "{genre:?}");
                assert_eq!(net.indice(x, y, z, 7), k, "{genre:?} en ({x}, {y}, {z})");
                assert_eq!(doux.niveau(x, y, z, 7), u, "{genre:?} en ({x}, {y}, {z})");
            }
        }
    }
}

/// **Le numéro de motif change le motif, pas les parts — et le motif 0
/// est le champ d'avant.** Un autre numéro tire un autre motif du même
/// champ, comme une autre graine, mais sans toucher à celle du projet ; le
/// 0 ne change pas un bit — sans quoi chaque bruit déjà posé changerait.
#[test]
fn un_autre_motif_change_le_motif_pas_les_parts() {
    for genre in GenreBruit::TOUS {
        let c = |variante| Champ {
            variante,
            ..champ(genre, 3)
        };
        let zero = bruit(&[(1, A), (3, B)], c(0), Passage::Net).compiler();
        let defaut = bruit(&[(1, A), (3, B)], champ(genre, 3), Passage::Net).compiler();
        let autre = bruit(&[(1, A), (3, B)], c(7), Passage::Net).compiler();
        let mut differentes = 0u32;
        let mut premiers = 0u32;
        let mut n = 0u32;
        for [x, y, z] in cases([-30, 0, -30], [60, 24, 60]) {
            assert_eq!(
                zero.valeur(x, y, z, 5).to_bits(),
                defaut.valeur(x, y, z, 5).to_bits()
            );
            let (a, b) = (
                zero.indice(x, y, z, 5).unwrap(),
                autre.indice(x, y, z, 5).unwrap(),
            );
            differentes += (a != b) as u32;
            premiers += (b == 0) as u32;
            n += 1;
        }
        assert!(differentes * 4 > n, "{genre:?} : {differentes} sur {n}");
        let part = premiers as f64 / n as f64;
        assert!((part - 0.25).abs() < 0.02, "{genre:?} : {part}");
    }
}

/// **La graine change le motif, pas les parts** : même graine, mêmes blocs
/// au bit près, même après une reconstruction ; autre graine, un autre
/// motif — et les mêmes parts, puisque la répartition ne dépend pas de la
/// graine.
#[test]
fn la_graine_change_le_motif_pas_les_parts() {
    for genre in GenreBruit::TOUS {
        let b = bruit(&[(1, A), (3, B)], champ(genre, 3), Passage::Net);
        let (t, encore) = (
            b.compiler(),
            bruit(b.bandes(), b.champ(), b.passage()).compiler(),
        );
        assert_eq!(t, encore);
        let mut differentes = 0u32;
        let mut premiers = [0u32; 2];
        let mut n = 0u32;
        for [x, y, z] in cases([-30, 0, -30], [60, 24, 60]) {
            let a = t.indice(x, y, z, 1).unwrap();
            assert_eq!(encore.indice(x, y, z, 1), Some(a));
            let c = t.indice(x, y, z, 2).unwrap();
            differentes += (a != c) as u32;
            premiers[0] += (a == 0) as u32;
            premiers[1] += (c == 0) as u32;
            n += 1;
        }
        // Deux tirages indépendants à 25 / 75 diffèrent 37,5 % du temps.
        assert!(differentes * 4 > n, "{genre:?} : {differentes} sur {n}");
        for p in premiers {
            let part = p as f64 / n as f64;
            assert!((part - 0.25).abs() < 0.02, "{genre:?} : {part}");
        }
    }
}

/// **Les veines sont |Perlin|, plié APRÈS la somme des octaves.** Un bloc
/// sur deux en veine équivaut, sur le Perlin, à la moitié du milieu d'un
/// côté et aux deux quarts des bouts de l'autre. Plier chaque octave avant
/// de sommer donnerait un autre champ — la valeur l'exclut au bit près, et
/// la concordance des blocs dit que l'égalisation suit.
#[test]
fn les_veines_sont_le_perlin_plie() {
    for octaves in [1, 3] {
        let c = |genre| Champ {
            genre,
            echelle: 6,
            octaves,
            ..Champ::default()
        };
        let veines = bruit(&[(1, A), (1, B)], c(GenreBruit::Veines), Passage::Net).compiler();
        let perlin = bruit(
            &[(1, B), (2, A), (1, B)],
            c(GenreBruit::Perlin),
            Passage::Net,
        )
        .compiler();
        let mut accord = 0u32;
        let mut n = 0u32;
        for [x, y, z] in cases([-40, 0, -40], [80, 30, 80]) {
            assert_eq!(
                veines.valeur(x, y, z, 5).to_bits(),
                perlin.valeur(x, y, z, 5).abs().to_bits()
            );
            let en_veine = veines.indice(x, y, z, 5) == Some(0);
            let au_milieu = perlin.indice(x, y, z, 5) == Some(1);
            accord += (en_veine == au_milieu) as u32;
            n += 1;
        }
        let part = accord as f64 / n as f64;
        assert!(part > 0.97, "{octaves} octave(s) : {part}");
    }
}

/// **Un gain nul, c'est une seule octave** — au bit près, valeurs et blocs :
/// les octaves suivantes sont multipliées par zéro. Avec un gain, elles
/// comptent.
#[test]
fn un_gain_nul_ne_garde_que_la_premiere_octave() {
    let bandes = [(1, A), (1, B), (1, C)];
    for genre in GenreBruit::TOUS {
        let c = |octaves, gain| Champ {
            genre,
            echelle: 5,
            octaves,
            gain,
            ..Champ::default()
        };
        let un = bruit(&bandes, c(1, 50), Passage::Doux).compiler();
        let huit = bruit(&bandes, c(8, 0), Passage::Doux).compiler();
        let fort = bruit(&bandes, c(8, 60), Passage::Doux).compiler();
        let mut ecarts = 0u32;
        for [x, y, z] in cases([-15, 0, -15], [30, 10, 30]) {
            assert_eq!(
                un.valeur(x, y, z, 4).to_bits(),
                huit.valeur(x, y, z, 4).to_bits(),
                "{genre:?}"
            );
            assert_eq!(un.indice(x, y, z, 4), huit.indice(x, y, z, 4), "{genre:?}");
            ecarts += (un.indice(x, y, z, 4) != fort.indice(x, y, z, 4)) as u32;
        }
        assert!(
            ecarts > 500,
            "{genre:?} : les octaves ne changent rien ({ecarts})"
        );
    }
}

// ── les bornes ──────────────────────────────────────────────────────────────

/// **Ce qui sort des bornes est refusé, et nommé par son paramètre** — pour
/// que l'interface désigne le bon champ. Les bornes elles-mêmes passent.
#[test]
fn un_champ_hors_bornes_est_refuse_et_nomme() {
    let ok = Champ::default();
    let refuses = [
        (Champ { echelle: 0, ..ok }, "echelle"),
        (
            Champ {
                echelle: ECHELLE_MAX + 1,
                ..ok
            },
            "echelle",
        ),
        (
            Champ {
                etirement: ETIREMENT_MAX + 1,
                ..ok
            },
            "etirement",
        ),
        (Champ { octaves: 0, ..ok }, "octaves"),
        (
            Champ {
                octaves: OCTAVES_MAX + 1,
                ..ok
            },
            "octaves",
        ),
        (
            Champ {
                lacunarite: LACUNARITE_MIN - 1,
                ..ok
            },
            "lacunarite",
        ),
        (
            Champ {
                lacunarite: LACUNARITE_MAX + 1,
                ..ok
            },
            "lacunarite",
        ),
        (
            Champ {
                gain: GAIN_MAX + 1,
                ..ok
            },
            "gain",
        ),
        (
            Champ {
                desordre: DESORDRE_MAX + 1,
                ..ok
            },
            "desordre",
        ),
        (
            Champ {
                variante: VARIANTE_MAX + 1,
                ..ok
            },
            "variante",
        ),
    ];
    for (c, nom) in refuses {
        match Bruit::nouveau(vec![(1, A), (1, B)], c, Passage::Net) {
            Err(r) => {
                assert_eq!(r.champ, nom, "{c:?}");
                assert!(!r.raison.is_empty());
            }
            Ok(_) => panic!("{c:?} doit être refusé"),
        }
    }
    let r = Bruit::nouveau(vec![(1, A); BANDES_MAX + 1], ok, Passage::Net).unwrap_err();
    assert_eq!(r.champ, "blocs");
    for c in [
        Champ { echelle: 1, ..ok },
        Champ {
            echelle: ECHELLE_MAX,
            etirement: ETIREMENT_MAX,
            octaves: OCTAVES_MAX,
            lacunarite: LACUNARITE_MAX,
            gain: GAIN_MAX,
            desordre: DESORDRE_MAX,
            variante: VARIANTE_MAX,
            ..ok
        },
        Champ {
            etirement: 0,
            lacunarite: LACUNARITE_MIN,
            gain: 0,
            desordre: 0,
            ..ok
        },
    ] {
        assert!(
            Bruit::nouveau(vec![(1, A), (1, B)], c, Passage::Net).is_ok(),
            "{c:?}"
        );
    }
}

/// **Aux plafonds, rien ne déborde** : la plus petite échelle, la plus haute
/// fréquence, toutes les octaves, aux confins du monde — une valeur finie,
/// un niveau sur la rampe, un bloc.
#[test]
fn aux_plafonds_rien_ne_deborde() {
    for genre in GenreBruit::TOUS {
        for (echelle, etirement) in [(1, ETIREMENT_MAX), (ECHELLE_MAX, 1), (1, 0)] {
            let t = bruit(
                &[(1, A), (1, B)],
                Champ {
                    genre,
                    echelle,
                    etirement,
                    octaves: OCTAVES_MAX,
                    lacunarite: LACUNARITE_MAX,
                    gain: GAIN_MAX,
                    desordre: DESORDRE_MAX,
                    variante: VARIANTE_MAX,
                },
                Passage::Doux,
            )
            .compiler();
            for p in [
                [30_000_000, 320, 30_000_000],
                [-30_000_000, -64, -30_000_000],
                [i32::MAX, i32::MAX, i32::MAX],
                [i32::MIN, i32::MIN, i32::MIN],
            ] {
                let v = t.valeur(p[0], p[1], p[2], u64::MAX);
                assert!(v.is_finite(), "{genre:?} en {p:?}");
                let u = t.niveau(p[0], p[1], p[2], u64::MAX);
                assert!((0..RAMPE).contains(&u), "{genre:?} en {p:?} : {u}");
                assert!(t.indice(p[0], p[1], p[2], u64::MAX).is_some());
            }
        }
    }
}

// ── la jonction avec le motif et l'étage bloc ───────────────────────────────

#[test]
fn un_bruit_se_simplifie_comme_un_melange() {
    let m =
        |bandes: &[(u32, StateId)]| Motif::bruit(bruit(bandes, Champ::default(), Passage::Doux));
    assert!(matches!(m(&[]), Motif::Garder));
    assert!(matches!(m(&[(3, A)]), Motif::Bloc(A)));
    assert!(matches!(m(&[(0, A), (2, B)]), Motif::Bloc(B)));
    assert!(matches!(m(&[(1, A), (1, B)]), Motif::Bruit(_)));
    // Ses états, dans l'ORDRE — le rang que l'étage bloc indexe.
    assert_eq!(m(&[(1, C), (2, A), (1, C)]).etats(), vec![C, A, C]);
    assert!(
        m(&[(1, A), (1, B)]).tirage().is_none(),
        "un bruit n'a pas de poids"
    );
    assert!(m(&[(1, A), (1, B)]).uniforme().is_none());
}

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

fn etats(s: &Section) -> Vec<StateId> {
    s.unpack().iter().map(|&i| s.palette[i as usize]).collect()
}

/// **Le chemin rapide contre le chemin lent**, au bloc près : l'étage bloc
/// générique sur son tireur contre `Motif::choisir`, case par case, et le
/// compte exact.
#[test]
fn l_etage_bloc_rend_ce_que_le_chemin_lent_rend() {
    const AIR: StateId = 0;
    const PIERRE: StateId = 1;
    let mut n = 0x9E37_79B9u32;
    let idx: Vec<u16> = (0..VOL)
        .map(|_| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 16).is_multiple_of(3) as u16
        })
        .collect();
    let pos = SectionPos { x: -2, y: 4, z: 1 };
    let base = [pos.x * 16, pos.y * 16, pos.z * 16];
    for genre in GenreBruit::TOUS {
        for passage in Passage::TOUS {
            for etirement in [0, 100] {
                let b = bruit(
                    &[(2, A), (1, B), (3, C), (1, PIERRE)],
                    Champ {
                        genre,
                        echelle: 3,
                        etirement,
                        octaves: 2,
                        ..Champ::default()
                    },
                    passage,
                );
                let plan = Plan::nouveau(
                    Masque::Non(Box::new(Masque::parmi(vec![AIR]))),
                    Motif::bruit(b),
                )
                .avec_seed(42)
                .en_comptant();
                for sel in [
                    BBox::new(
                        BlockPos::new(base[0] + 1, base[1] + 2, base[2]),
                        BlockPos::new(base[0] + 14, base[1] + 15, base[2] + 11),
                    ),
                    BBox::new(
                        BlockPos::new(base[0], base[1], base[2]),
                        BlockPos::new(base[0] + 15, base[1] + 15, base[2] + 15),
                    ),
                ] {
                    let mut s = section(&idx, &[AIR, PIERRE]);
                    let avant = etats(&s);
                    let r = plan.appliquer(&mut s, &sel, pos);
                    assert_eq!(r.etage, Etage::Bloc, "un bruit voit chaque case");
                    let apres = etats(&s);
                    let mut changes = 0u64;
                    for y in 0..16 {
                        for z in 0..16 {
                            for x in 0..16 {
                                let i = (y << 8) | (z << 4) | x;
                                let p = BlockPos::new(
                                    base[0] + x as i32,
                                    base[1] + y as i32,
                                    base[2] + z as i32,
                                );
                                let voulu = if sel.contains(p) && avant[i] != AIR {
                                    plan.motif.choisir(p.x, p.y, p.z, 42, avant[i])
                                } else {
                                    avant[i]
                                };
                                assert_eq!(
                                    apres[i], voulu,
                                    "{genre:?} {passage:?} {etirement} en {p:?}"
                                );
                                changes += (voulu != avant[i]) as u64;
                            }
                        }
                    }
                    assert_eq!(r.blocs, Some(changes), "le compte est exact au bloc près");
                }
            }
        }
    }
}

// ── la jonction avec le catalogue et l'exécuteur ────────────────────────────

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

fn params(blocs: &str, choix: &[(&str, &str)], entiers: &[(&str, i64)]) -> Params {
    let mut p = Params::new();
    p.poser(
        "blocs",
        Valeur::Melange(tf_ops::catalogue::lire_melange(blocs).unwrap()),
    );
    for (nom, mot) in choix {
        p.poser(nom, Valeur::texte(mot));
    }
    for (nom, n) in entiers {
        p.poser(nom, Valeur::Entier(*n));
    }
    p
}

/// **Chaque genre a son mot**, et le mot mène à lui : la liste du catalogue
/// DÉRIVE des `nom`, et un mot inconnu est refusé en nommant le paramètre.
#[test]
fn chaque_genre_a_son_mot() {
    assert_eq!(GENRES_DE_BRUIT.len(), GenreBruit::TOUS.len());
    let mut i = Interner::new();
    for g in GenreBruit::TOUS {
        assert!(GENRES_DE_BRUIT.contains(&g.nom()), "{g:?}");
        assert_eq!(GenreBruit::depuis_nom(g.nom()), Some(g));
        assert!(!g.premier_bloc().is_empty());
        let p = params("1:stone,1:andesite", &[("genre", g.nom())], &[]);
        assert_eq!(bruit_de(&p, &mut i).unwrap().champ().genre, g);
    }
    let p = params("1:stone,1:andesite", &[("genre", "simplex")], &[]);
    match construire("bruit", &p, &mut i) {
        Err(Erreur::BlocInvalide { nom, raison, .. }) => {
            assert_eq!(nom, "genre");
            assert!(raison.contains("perlin"), "{raison}");
        }
        r => panic!("un genre inconnu doit être refusé : {r:?}"),
    }
}

/// **Les paramètres arrivent au champ**, chacun à sa place — et ce qui sort
/// des bornes du descripteur y est ramené, comme pour toute opération.
#[test]
fn les_parametres_arrivent_au_champ() {
    let mut i = Interner::new();
    let p = params(
        "1:stone,2:andesite,1:cobblestone",
        &[
            ("genre", "fissures"),
            ("passage", "lineaire"),
            ("cible", "tout"),
        ],
        &[
            ("echelle", 24),
            ("etirement", 0),
            ("octaves", 3),
            ("lacunarite", 250),
            ("gain", 35),
            ("desordre", 60),
            ("variante", 42),
        ],
    );
    let b = bruit_de(&p, &mut i).unwrap();
    assert_eq!(
        b.champ(),
        Champ {
            genre: GenreBruit::Fissures,
            echelle: 24,
            etirement: 0,
            octaves: 3,
            lacunarite: 250,
            gain: 35,
            desordre: 60,
            variante: 42,
        }
    );
    assert_eq!(b.passage(), Passage::Lineaire);
    assert_eq!(
        b.bandes().iter().map(|(l, _)| *l).collect::<Vec<_>>(),
        [1, 2, 1]
    );
    let Travail::Direct { id, plan } = construire("bruit", &p, &mut i).unwrap() else {
        panic!("un bruit est un plan")
    };
    assert_eq!(id, "bruit");
    assert!(matches!(plan.motif, Motif::Bruit(_)));
    assert!(
        plan.masque.accepte(i.intern("minecraft:air")),
        "« tout » peint l'air"
    );
    // Les défauts du descripteur : perlin, net, sur le bâti.
    let p = params("1:stone,1:andesite", &[], &[]);
    let b = bruit_de(&p, &mut i).unwrap();
    assert_eq!(b.champ(), Champ::default());
    assert_eq!(b.passage(), Passage::Net);
    let Travail::Direct { plan, .. } = construire("bruit", &p, &mut i).unwrap() else {
        panic!("un bruit est un plan")
    };
    assert!(
        !plan.masque.accepte(i.intern("minecraft:air")),
        "« bâti » par défaut"
    );
    assert!(!plan.masque.accepte(i.intern("minecraft:cave_air")));
    assert!(plan.masque.accepte(i.intern("minecraft:stone")));
    // Hors bornes : ramené dans les bornes du descripteur.
    let p = params("1:stone,1:dirt", &[], &[("echelle", 0), ("octaves", 99)]);
    let b = bruit_de(&p, &mut i).unwrap();
    assert_eq!((b.champ().echelle, b.champ().octaves), (1, OCTAVES_MAX));
}

fn noms(st: &Staging<MemorySource, MemorySource>, b: &BBox) -> Vec<(BlockPos, String)> {
    let mut i = Interner::new();
    let p = copier(st, &SURFACE, Folder::Region, b, &mut i).unwrap();
    let mut out = Vec::new();
    let mut k = 0;
    for y in b.min.y..=b.max.y {
        for z in b.min.z..=b.max.z {
            for x in b.min.x..=b.max.x {
                out.push((
                    BlockPos::new(x, y, z),
                    i.resolve(p.blocs[k]).unwrap().to_string(),
                ));
                k += 1;
            }
        }
    }
    out
}

/// **Sur un vrai monde, par le chemin d'un hôte** : le bâti prend le bloc
/// que le bruit désigne en chaque case, sous la graine de l'exécution ; l'air
/// reste de l'air — ou se peint aussi quand on le demande.
#[test]
fn sur_un_monde_le_bati_prend_le_bruit_et_l_air_reste() {
    let t = Terrain {
        side: 2,
        sections: 6,
        ..Terrain::default()
    };
    let sel = BBox::new(BlockPos::new(0, -64, 0), BlockPos::new(31, 31, 31));
    let laines = [
        "minecraft:white_wool",
        "minecraft:gray_wool",
        "minecraft:black_wool",
    ];
    for cible in ["bâti", "tout"] {
        let src = MemorySource::new();
        src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
        let st = Staging::new(src, MemorySource::new());
        let avant = noms(&st, &sel);
        let mut i = Interner::new();
        let p = params(
            "1:minecraft:white_wool,1:minecraft:gray_wool,1:minecraft:black_wool",
            &[("genre", "cellules"), ("cible", cible)],
            &[("echelle", 6)],
        );
        let travail = construire("bruit", &p, &mut i).unwrap();
        let opts = Options {
            seed: 77,
            ..Options::default()
        };
        executer(&travail, &st, &SURFACE, Folder::Region, &sel, &mut i, &opts).unwrap();
        let apres = noms(&st, &sel);
        let temoin = bruit_de(&p, &mut Interner::new()).unwrap().compiler();
        let mut vus = [0usize; 3];
        for ((c, a), (_, b)) in avant.iter().zip(&apres) {
            if a.ends_with("air") && cible == "bâti" {
                assert_eq!(a, b, "l'air reste de l'air en {c:?}");
                continue;
            }
            let k = temoin.indice(c.x, c.y, c.z, 77).unwrap();
            assert_eq!(b, laines[k], "en {c:?} ({cible})");
            vus[k] += 1;
        }
        assert!(vus.iter().all(|&n| n > 0), "{cible} : {vus:?}");
    }
}

/// **Figé.** Un arrondi déplacé — une addition réordonnée, un sel changé, un
/// quantile de plus — change des blocs sans casser une seule propriété : le
/// bruit reste du bruit. Ces empreintes sont celles du jour où le bruit est
/// né ; les changer, c'est changer tous les bruits déjà posés.
#[test]
fn les_bruits_sont_figes() {
    let voulu: [(GenreBruit, u32, u64); 10] = [
        (GenreBruit::Perlin, 150, 0xbc18_c4e5_f7cc_e8ac),
        (GenreBruit::Perlin, 0, 0x0fb3_fc66_2499_a70a),
        (GenreBruit::Veines, 150, 0xcef2_f5f9_45a1_0757),
        (GenreBruit::Veines, 0, 0xbcc6_b3aa_8a95_6201),
        (GenreBruit::Cellules, 150, 0x681b_3f8d_0a1d_68a1),
        (GenreBruit::Cellules, 0, 0x9f1e_8fda_c147_8c1a),
        (GenreBruit::Fissures, 150, 0xacc8_d634_d18d_adef),
        (GenreBruit::Fissures, 0, 0xbd18_7374_6a26_643e),
        (GenreBruit::Blanc, 150, 0x79d1_8a7a_e86e_6dca),
        (GenreBruit::Blanc, 0, 0xcb8a_518d_03ec_af63),
    ];
    let mut faux = Vec::new();
    // Le motif 0 de chaque genre, puis un motif numéroté : son sel est figé
    // aussi.
    let numerote = [(GenreBruit::Cellules, 150, 9, 0x016c_c27a_e95e_d4c4)];
    let voulu = voulu
        .into_iter()
        .map(|(g, e, h)| (g, e, 0, h))
        .chain(numerote);
    for (genre, etirement, variante, empreinte) in voulu {
        let c = Champ {
            genre,
            echelle: 7,
            etirement,
            octaves: 3,
            lacunarite: 230,
            gain: 45,
            desordre: 80,
            variante,
        };
        let t = bruit(&[(1, A), (2, B), (1, C)], c, Passage::Doux).compiler();
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for [x, y, z] in cases([-37, -10, 5], [24, 12, 24]) {
            h ^= t.valeur(x, y, z, 2024).to_bits();
            h = h.wrapping_mul(0x0100_0000_01b3);
            h ^= t.indice(x, y, z, 2024).unwrap() as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        if h != empreinte {
            faux.push(format!("({genre:?}, {etirement}, {variante}, {h:#018x})"));
        }
    }
    assert!(
        faux.is_empty(),
        "empreintes changées :\n{}",
        faux.join("\n")
    );
    // Quelques valeurs brutes, au bit près.
    let brutes = [
        perlin3([1.25, -2.5, 3.75], 11).to_bits(),
        perlin2([-7.125, 0.375], 11).to_bits(),
        germes3([0.3, 0.6, -0.9], 11, 0.8).0.to_bits(),
        germes3([0.3, 0.6, -0.9], 11, 0.8).1.to_bits(),
        germes2([5.5, -1.25], 11, 0.8).1.to_bits(),
        blanc3([2.0, 3.0, -4.0], 11).to_bits(),
        blanc2([2.0, -4.0], 11).to_bits(),
    ];
    assert_eq!(
        brutes,
        [
            0xbfb8_b598_0000_0000,
            0x3fd5_d300_a256_a57b,
            0x3fe2_a55a_b836_7387,
            0x3fe7_8bc3_cd63_58e9,
            0x3fe2_067f_e4bd_e571,
            0x3f76_4032_10d5_9680,
            0x3fe8_b367_a752_daad,
        ],
        "{brutes:#018x?}"
    );
}
