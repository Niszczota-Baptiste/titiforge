//! **La coupe, vérifiée sans GPU** : ce qu'elle ôte, ce qu'elle laisse voir
//! d'un bloc, et l'emprise qu'elle resserre — chacun croisé à la FORCE BRUTE,
//! jamais à la formule qui l'a produit.
//!
//! Le rendu au pixel est dans `tests/plan.rs` ; ici, la règle que la souris
//! et le lasso lisent pour ne pas viser ce que l'image ne montre pas.

use tf_render::Coupe;

fn normaliser(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

fn scalaire(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Les six normales d'axe — une coupe de plan, d'élévation, ou leur envers.
fn normales_d_axe() -> Vec<[f32; 3]> {
    let mut n = Vec::new();
    for k in 0..3 {
        for s in [1.0f32, -1.0] {
            let mut v = [0.0f32; 3];
            v[k] = s;
            n.push(v);
        }
    }
    n
}

/// Des normales PENCHÉES : des coupes verticales en biais — celles qu'une
/// élévation ne prend jamais, mais que la règle doit tenir — et deux
/// quelconques.
fn normales_penchees() -> Vec<[f32; 3]> {
    let presque = normaliser([1e-8, 0.0, 1.0]);
    // Une normale PRESQUE d'axe : sa composante z vaut 1 tout rond en f32,
    // et elle n'en est pas moins penchée — à trente millions de blocs, un
    // cent-millionième de pente déplace la coupe d'un tiers de bloc.
    assert_eq!(presque[2], 1.0);
    vec![
        normaliser([1.0, 0.0, 1.0]),
        normaliser([-1.0, 0.0, 1.0]),
        normaliser([1.0, 0.0, -2.0]),
        normaliser([1.0, 2.0, -3.0]),
        normaliser([-0.3, 0.9, 0.1]),
        presque,
    ]
}

/// Des distances entières — la coupe pile sur une face, le cas qui hésite —,
/// demi-entières et quelconques, des deux signes.
const DISTANCES: [f32; 10] = [-7.5, -2.0, -0.25, 0.0, 0.5, 1.0, 3.3, 8.0, 11.0, -11.5];

/// **La force brute** : un morceau du bloc, d'épaisseur non nulle, est-il du
/// côté que la coupe GARDE ? On essaie 125 points de la case, coins compris.
/// `n · p` est linéaire, donc son minimum sur la case est à un coin — et un
/// coin est parmi les points essayés.
fn un_morceau_reste(c: &Coupe, q: [i32; 3]) -> bool {
    (0..=4).any(|i| {
        (0..=4).any(|j| {
            (0..=4).any(|k| {
                let p = [
                    q[0] as f32 + i as f32 * 0.25,
                    q[1] as f32 + j as f32 * 0.25,
                    q[2] as f32 + k as f32 * 0.25,
                ];
                scalaire(c.normale, p) < c.distance
            })
        })
    })
}

/// **`laisse_voir` dit ce que la force brute dit**, pour toute coupe : une
/// case dont il reste un morceau se voit, une case entièrement ôtée non — et
/// une case qui ne TOUCHE la coupe que par une face, d'épaisseur nulle, est
/// ôtée. Et ce qu'elle dit s'accorde au shader (`ote`) : d'une case qu'elle
/// cache, aucun point n'est gardé ; d'une case qu'elle montre, au moins un.
#[test]
fn laisse_voir_dit_ce_que_dit_la_force_brute() {
    let mut vus = 0u32;
    let mut caches = 0u32;
    for normale in normales_d_axe().into_iter().chain(normales_penchees()) {
        for distance in DISTANCES {
            let c = Coupe { normale, distance };
            for x in -6..=6 {
                for y in -6..=6 {
                    for z in -6..=6 {
                        let q = [x, y, z];
                        let attendu = un_morceau_reste(&c, q);
                        assert_eq!(
                            c.laisse_voir(q),
                            attendu,
                            "{normale:?}, {distance} : la case {q:?}"
                        );
                        // Le shader : `ote(p)` sur les coins.
                        let coins_gardes = (0..8).any(|b| {
                            let p = [
                                (x + (b & 1)) as f32,
                                (y + ((b >> 1) & 1)) as f32,
                                (z + ((b >> 2) & 1)) as f32,
                            ];
                            !c.ote(p)
                        });
                        if attendu {
                            vus += 1;
                            assert!(coins_gardes, "{normale:?}, {distance} : {q:?}");
                        } else {
                            caches += 1;
                        }
                    }
                }
            }
        }
    }
    // La boucle a vu les deux cas, en nombre.
    assert!(
        vus > 50_000 && caches > 50_000,
        "{vus} vues, {caches} cachées"
    );
}

/// Pile sur une face, la règle tranche toujours du même côté : la case qui
/// ne touche la coupe que par sa face est ÔTÉE, sa voisine gardée — sinon
/// le clic hésiterait entre deux cases sur le bord de chaque tranche.
#[test]
fn pile_sur_une_face_la_case_d_au_dela_est_otee() {
    // Rien au-dessus de y = 4 : la case 3 (de 3 à 4) reste, la 4 (de 4 à 5)
    // part.
    let c = Coupe::horizontale(4.0);
    assert!(c.laisse_voir([0, 3, 0]));
    assert!(!c.laisse_voir([0, 4, 0]));
    // Le regard vers l'ouest (−X), la coupe en x = 4 : ce qui est à l'est
    // de x = 4 est derrière l'œil. La case 4 (de 4 à 5) part, la 3 reste.
    let c = Coupe::verticale([4.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    assert!(c.laisse_voir([3, 0, 0]));
    assert!(!c.laisse_voir([4, 0, 0]));
    // Vers l'est : l'inverse.
    let c = Coupe::verticale([4.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    assert!(!c.laisse_voir([3, 0, 0]));
    assert!(c.laisse_voir([4, 0, 0]));
}

/// **`resserrer` garde EXACTEMENT ce que la coupe laisse voir** quand elle
/// suit un axe — ni une case de plus, ni une de moins —, sans jamais
/// retourner l'emprise ni toucher aux deux autres axes, et sans jamais en
/// sortir. Penchée, la coupe la laisse telle quelle : plus large que
/// nécessaire, jamais fausse.
#[test]
fn resserrer_garde_exactement_ce_que_la_coupe_laisse_voir() {
    let emprises = [
        ([-4, -4, -4], [6, 6, 6]),
        ([0, 2, -3], [1, 9, 5]),
        ([2, 2, 2], [2, 7, 3]), // déjà vide sur x
    ];
    let mut resserres = 0u32;
    for (min, max) in emprises {
        for normale in normales_d_axe() {
            for distance in DISTANCES.into_iter().chain([-100.0, 100.0, 1e30, -1e30]) {
                let c = Coupe { normale, distance };
                let (m, n) = c.resserrer(min, max);
                let k = (0..3).find(|&k| normale[k] != 0.0).unwrap();
                for j in 0..3 {
                    assert!(
                        m[j] <= n[j],
                        "{normale:?}, {distance} : retournée {m:?} {n:?}"
                    );
                    assert!(min[j] <= m[j] && n[j] <= max[j], "{normale:?} : sortie");
                    if j != k {
                        assert_eq!((m[j], n[j]), (min[j], max[j]), "l'axe {j} a bougé");
                    }
                }
                if (m, n) != (min, max) {
                    resserres += 1;
                }
                for x in min[0]..max[0] {
                    for y in min[1]..max[1] {
                        for z in min[2]..max[2] {
                            let q = [x, y, z];
                            let garde = (0..3).all(|j| m[j] <= q[j] && q[j] < n[j]);
                            assert_eq!(
                                garde,
                                c.laisse_voir(q),
                                "{normale:?}, {distance}, emprise {min:?}..{max:?} : {q:?}"
                            );
                        }
                    }
                }
            }
        }
        // Penchée : rien ne bouge, et rien de visible n'est hors de l'emprise
        // (elle est rendue entière).
        for normale in normales_penchees() {
            for distance in DISTANCES {
                let c = Coupe { normale, distance };
                assert_eq!(c.resserrer(min, max), (min, max), "{normale:?}");
            }
        }
    }
    assert!(resserres > 50, "{resserres} emprises resserrées");
}

/// **Une coupe verticale passe par l'œil** et ôte ce qui est DERRIÈRE lui :
/// sa normale est horizontale et unitaire, même pour un regard penché vers
/// le bas ; ce que l'œil regarde reste, et ce qu'il a dans le dos part. Elle
/// n'a pas de hauteur — ce n'est pas une coupe de plan.
#[test]
fn une_coupe_verticale_ote_ce_qui_est_derriere_l_oeil() {
    let oeil = [3.5, 70.0, -12.25];
    for regard in [
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
        [0.6, -0.5, 0.8],
        [-2.0, 1.0, -0.5],
    ] {
        let c = Coupe::verticale(oeil, regard);
        assert_eq!(c.normale[1], 0.0, "{regard:?} : une normale horizontale");
        let l = scalaire(c.normale, c.normale);
        assert!((l - 1.0).abs() < 1e-6, "{regard:?} : unitaire ({l})");
        assert!((scalaire(c.normale, oeil) - c.distance).abs() < 1e-3);
        let h = normaliser([regard[0], 0.0, regard[2]]);
        for t in [0.5f32, 3.0, 40.0] {
            let devant = [oeil[0] + h[0] * t, oeil[1] + 9.0, oeil[2] + h[2] * t];
            let derriere = [oeil[0] - h[0] * t, oeil[1] - 9.0, oeil[2] - h[2] * t];
            assert!(!c.ote(devant), "{regard:?} : devant l'œil, à {t}");
            assert!(c.ote(derriere), "{regard:?} : dans le dos, à {t}");
        }
        assert_eq!(c.hauteur(), None);
    }
    assert_eq!(Coupe::horizontale(7.5).hauteur(), Some(7.5));
}
