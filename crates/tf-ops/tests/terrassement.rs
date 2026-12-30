//! Élever, aplanir, mettre en pente — le calcul pur, puis le monde.
//!
//! Le calcul du milieu (emprise, distance au bord, hauteur visée) se croise à
//! une voie INDÉPENDANTE : la recherche exhaustive pour la distance, la case
//! par case pour l'emprise, `f64::round` pour l'arrondi exact. Puis la
//! jonction : un monde plat construit à la volée par le moteur lui-même, et
//! ce que l'opération en fait se RELIT — la surface, sa peau, ce qui n'a pas
//! le droit de bouger.

use std::sync::Arc;

use tf_anvil::Interner;
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{construire, Erreur as ErreurCatalogue, Params, Valeur};
use tf_ops::edition::copier;
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::forme::Couverture;
use tf_ops::relief::{Carte, SANS_SOL};
use tf_ops::terrassement::{
    arrondi, boite_d_ecriture, distances_au_bord, emprise, Cible, FormePente, Profil, Sens,
    Terrassement,
};
use tf_ops::{Ensemble, Forme};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

/// Un générateur déterministe, pour des grilles qu'aucune main n'a choisies.
fn suite(graine: u64) -> impl FnMut() -> u64 {
    let mut s = graine.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    }
}

// ── l'arrondi exact ─────────────────────────────────────────────────────────

#[test]
fn l_arrondi_entier_est_celui_de_f64_round() {
    // La règle des moitiés qui s'éloignent de zéro, des deux côtés de zéro :
    // c'est là qu'une division qui tronque se tromperait.
    for d in 1..=24i128 {
        for n in -200..=200i128 {
            let attendu = (n as f64 / d as f64).round() as i128;
            assert_eq!(arrondi(n, d), attendu, "{n} / {d}");
        }
    }
}

// ── la distance au bord ─────────────────────────────────────────────────────

/// La voie lente : pour chaque colonne de l'emprise, le plus proche dehors,
/// hors de la grille compris.
fn distances_exhaustives(dedans: &[bool], l: usize, p: usize) -> Vec<u64> {
    let mut out = vec![0u64; l * p];
    for z in 0..p as i64 {
        for x in 0..l as i64 {
            let i = z as usize * l + x as usize;
            if !dedans[i] {
                continue;
            }
            let mut best = u64::MAX;
            for zz in -1..=p as i64 {
                for xx in -1..=l as i64 {
                    let hors = xx < 0 || zz < 0 || xx >= l as i64 || zz >= p as i64;
                    if hors || !dedans[zz as usize * l + xx as usize] {
                        let d = ((x - xx).pow(2) + (z - zz).pow(2)) as u64;
                        best = best.min(d);
                    }
                }
            }
            out[i] = best;
        }
    }
    out
}

#[test]
fn la_distance_au_bord_est_celle_de_la_recherche_exhaustive() {
    let mut r = suite(7);
    for essai in 0..300 {
        let l = 1 + (r() % 23) as usize;
        let p = 1 + (r() % 23) as usize;
        // Des densités variées : presque vide, presque plein, et entre les
        // deux — c'est sur les grandes plages pleines que l'enveloppe
        // travaille vraiment.
        let densite = r() % 100;
        let dedans: Vec<bool> = (0..l * p).map(|_| r() % 100 < densite).collect();
        assert_eq!(
            distances_au_bord(&dedans, l, p),
            distances_exhaustives(&dedans, l, p),
            "essai {essai} : {l} × {p}, densité {densite} %"
        );
    }
}

#[test]
fn un_disque_a_son_coeur_au_centre() {
    // Une emprise toute pleine : le bord de la GRILLE est le dehors.
    let dedans = vec![true; 9 * 9];
    let d = distances_au_bord(&dedans, 9, 9);
    assert_eq!(d[4 * 9 + 4], 25, "le centre est à cinq cases du dehors");
    assert_eq!(d[0], 1, "un coin touche le dehors");
    assert_eq!(d.iter().max(), Some(&25));
}

// ── l'emprise ───────────────────────────────────────────────────────────────

/// La voie lente : une colonne est dans l'emprise si une de ses cases de la
/// sélection est dans la forme.
fn emprise_case_par_case(f: &Forme, sel: &BBox) -> Vec<bool> {
    let mut out = Vec::new();
    for z in sel.min.z..=sel.max.z {
        for x in sel.min.x..=sel.max.x {
            out.push((sel.min.y..=sel.max.y).any(|y| f.contient(x, y, z)));
        }
    }
    out
}

#[test]
fn l_emprise_par_sections_est_celle_des_cases() {
    // Des sélections qui ne s'alignent pas sur seize : les sections y sont
    // Dedans, Dehors ET Partielle.
    let sel = boite((-21, -40, -7), (37, 25, 44));
    let mut cases = Ensemble::new();
    for x in -10..30 {
        cases.inserer(BlockPos::new(x, 3, (x * 7).rem_euclid(40) - 5));
    }
    cases.inserer(BlockPos::new(36, 25, 44));
    let formes = [
        Forme::Boite,
        Forme::sphere([8, -3, 18], 19.5),
        Forme::cylindre([0, 0, 0], 12.0, 6.0),
        Forme::pyramide([20, -30, 30], 9.0, 14.0, false),
        Forme::pave(boite((-40, -100, 10), (100, 100, 20))),
        Forme::cases(cases),
        Forme::sphere([500, 0, 500], 3.0), // tout dehors
    ];
    for f in &formes {
        assert_eq!(
            emprise(f, &sel).dedans,
            emprise_case_par_case(f, &sel),
            "{f:?}"
        );
    }
}

#[test]
fn une_forme_hors_des_hauteurs_de_la_selection_n_a_pas_d_emprise() {
    // Dans les mêmes sections que la sélection, mais au-dessus ou en dessous
    // d'elle : les colonnes se jugent sur les hauteurs de la SÉLECTION.
    let sel = boite((-5, -40, -5), (20, 25, 20));
    for f in [
        Forme::pave(boite((0, -46, 0), (5, -41, 5))),
        Forme::pave(boite((0, 26, 0), (5, 31, 5))),
    ] {
        assert!(emprise(&f, &sel).dedans.iter().all(|d| !d), "{f:?}");
    }
}

#[test]
fn le_chemin_rapide_de_l_emprise_ne_juge_aucune_case() {
    // Une boîte est `Dedans` partout, une forme lointaine `Dehors` partout :
    // ni l'une ni l'autre ne juge une seule case. C'est le compte qui le dit
    // — le résultat serait le même par le chemin lent.
    let sel = boite((-21, -40, -7), (37, 25, 44));
    let tout = emprise(&Forme::Boite, &sel);
    assert!(tout.dedans.iter().all(|&d| d));
    assert_eq!(tout.cases_jugees, 0);
    assert_eq!(
        emprise(&Forme::sphere([500, 0, 500], 3.0), &sel).cases_jugees,
        0
    );
    // Une boule : les cases des sections PARTIELLES seulement, chaque
    // colonne jusqu'à sa première case dans la forme — ce que le compte
    // promet, relu par l'API publique de la forme.
    let f = Forme::sphere([8, -8, 24], 26.0);
    let mut attendu = 0u64;
    let mut sections = [0usize; 3];
    for s in sel.sections() {
        let c = f.couverture(s);
        sections[c as usize] += 1;
        if c != Couverture::Partielle {
            continue;
        }
        let o = s.min_block();
        for z in o.z.max(sel.min.z)..=(o.z + 15).min(sel.max.z) {
            for x in o.x.max(sel.min.x)..=(o.x + 15).min(sel.max.x) {
                for y in o.y.max(sel.min.y)..=(o.y + 15).min(sel.max.y) {
                    attendu += 1;
                    if f.contient(x, y, z) {
                        break;
                    }
                }
            }
        }
    }
    assert!(
        sections.iter().all(|&n| n > 0),
        "la prémisse : les trois cas {sections:?}"
    );
    assert_eq!(emprise(&f, &sel).cases_jugees, attendu);
}

#[test]
fn une_forme_haute_ne_compte_que_dans_la_selection() {
    // Une sphère au-dessus de la sélection n'y a aucune colonne : l'emprise
    // se lit DANS la sélection, pas dans la colonne entière du monde.
    let sel = boite((0, 0, 0), (15, 10, 15));
    let haut = Forme::sphere([8, 40, 8], 5.0);
    assert!(emprise(&haut, &sel).dedans.iter().all(|d| !d));
}

// ── le profil ───────────────────────────────────────────────────────────────

#[test]
fn chaque_profil_va_de_zero_a_un_sans_redescendre() {
    for p in Profil::TOUS {
        assert_eq!(p.poids(0.0), 0.0, "{p:?} au bord");
        assert_eq!(p.poids(1.0), 1.0, "{p:?} au cœur");
        assert_eq!(p.poids(-3.0), 0.0, "{p:?} serré en deçà");
        assert_eq!(p.poids(7.0), 1.0, "{p:?} serré au-delà");
        let mut avant = 0.0;
        for k in 0..=100 {
            let w = p.poids(k as f64 / 100.0);
            assert!(w >= avant, "{p:?} redescend à {k} %");
            avant = w;
        }
        assert_eq!(Profil::depuis_nom(p.nom()), Some(p));
    }
}

#[test]
fn les_profils_disent_ce_que_leur_nom_promet() {
    for k in 1..100 {
        let t = k as f64 / 100.0;
        // Rond : un QUART DE CERCLE — le point (t, w) est à un du pied (1, 0).
        let w = Profil::Rond.poids(t);
        assert!(
            ((1.0 - t).powi(2) + w * w - 1.0).abs() < 1e-12,
            "rond à {t}"
        );
        // Doux : symétrique autour du milieu — aussi plat au pied qu'au sommet.
        let d = Profil::Doux.poids(t) + Profil::Doux.poids(1.0 - t);
        assert!((d - 1.0).abs() < 1e-12, "doux n'est pas symétrique à {t}");
        // Rond : au-dessus de la pente droite — il monte vite, puis s'étale.
        assert!(
            Profil::Rond.poids(t) > Profil::Lineaire.poids(t),
            "rond à {t}"
        );
    }
    assert!(
        Profil::Doux.poids(0.1) < Profil::Lineaire.poids(0.1),
        "doux part à plat"
    );
}

// ── la hauteur visée ────────────────────────────────────────────────────────

fn pente(depuis: [i32; 3], vers: [i32; 3], forme: FormePente) -> Terrassement {
    Terrassement {
        cible: Cible::Pente {
            depuis,
            vers,
            forme,
        },
        sens: Sens::Niveler,
        attenuation: 0,
        profil: Profil::Lineaire,
    }
}

#[test]
fn la_rampe_passe_par_ses_deux_bouts_et_s_y_arrete() {
    let t = pente([3, 10, -2], [23, 30, 8], FormePente::Plan);
    assert_eq!(t.hauteur_visee(3, -2, 0), 10);
    assert_eq!(t.hauteur_visee(23, 8, 0), 30);
    // Au-delà des bouts, la hauteur du bout.
    assert_eq!(t.hauteur_visee(-40, -30, 0), 10);
    assert_eq!(t.hauteur_visee(60, 30, 0), 30);
    // Le milieu exact.
    assert_eq!(t.hauteur_visee(13, 3, 0), 20);
}

#[test]
fn la_rampe_est_constante_en_travers() {
    // Toute colonne d'une perpendiculaire à la rampe a la même hauteur : la
    // direction (2, 1) a pour perpendiculaire (−1, 2).
    let t = pente([0, 0, 0], [20, 17, 10], FormePente::Plan);
    for k in -5..=5 {
        let (x, z) = (8 - k, 4 + 2 * k);
        assert_eq!(
            t.hauteur_visee(x, z, 0),
            t.hauteur_visee(8, 4, 0),
            "k = {k}"
        );
    }
}

#[test]
fn la_rampe_est_la_fraction_exacte_arrondie() {
    // La voie indépendante : la projection en rationnels, arrondie par
    // `f64::round` sur des valeurs assez petites pour être exactes.
    let (a, b) = ([5, -7, 2], [-9, 12, 11]);
    let t = pente(a, b, FormePente::Plan);
    let (dx, dz, dy) = (
        (b[0] - a[0]) as f64,
        (b[2] - a[2]) as f64,
        (b[1] - a[1]) as f64,
    );
    for z in -20..30 {
        for x in -30..20 {
            let num =
                ((x - a[0]) as f64 * dx + (z - a[2]) as f64 * dz).clamp(0.0, dx * dx + dz * dz);
            let attendu = a[1] as f64 + (num * dy / (dx * dx + dz * dz)).round();
            assert_eq!(t.hauteur_visee(x, z, 0), attendu as i64, "({x}, {z})");
        }
    }
}

#[test]
fn le_cone_tourne_autour_du_depart() {
    let t = pente([0, 40, 0], [10, 20, 0], FormePente::Cone);
    assert_eq!(t.hauteur_visee(0, 0, 0), 40, "le sommet");
    assert_eq!(
        t.hauteur_visee(0, 10, 0),
        20,
        "le pied, dans une autre direction"
    );
    assert_eq!(t.hauteur_visee(-30, 25, 0), 20, "au-delà du pied");
    assert_eq!(
        t.hauteur_visee(3, 4, 0),
        t.hauteur_visee(-4, 3, 0),
        "même rayon, même hauteur"
    );
    assert_eq!(t.hauteur_visee(5, 0, 0), 30, "à mi-rayon, mi-hauteur");
    // Partout, l'entier le PLUS PROCHE de la pente droite le long du rayon —
    // une troncature s'en écarterait de presque un bloc.
    for z in -14..=14 {
        for x in -14..=14 {
            let r = ((x * x + z * z) as f64).sqrt();
            let exacte = 40.0 - 20.0 * (r / 10.0).min(1.0);
            let h = t.hauteur_visee(x, z, 0) as f64;
            assert!((h - exacte).abs() <= 0.5, "({x}, {z}) : {h} pour {exacte}");
        }
    }
}

#[test]
fn deux_bouts_sur_une_colonne_ne_divisent_pas_par_zero() {
    // Refusé par le catalogue ; mais la structure est publique, et une
    // division par zéro tuerait le fil moteur.
    for forme in FormePente::TOUTES {
        let t = pente([4, 12, 4], [4, 70, 4], forme);
        for (x, z) in [(4, 4), (0, 0), (-30, 9)] {
            assert_eq!(t.hauteur_visee(x, z, 99), 12, "{forme:?}");
        }
    }
}

#[test]
fn elever_et_aplanir_visent_ce_que_leur_nom_dit() {
    let d = Terrassement {
        cible: Cible::Decalage(-7),
        ..elever(0, 0, Profil::Doux)
    };
    assert_eq!(
        d.hauteur_visee(3, 9, 40),
        33,
        "un décalage part de la surface"
    );
    let n = Terrassement {
        cible: Cible::Niveau(12),
        ..d
    };
    assert_eq!(n.hauteur_visee(3, 9, 40), 12, "un niveau n'en dépend pas");
}

#[test]
fn chaque_mot_du_catalogue_arrive_jusqu_au_terrassement() {
    use tf_ops::catalogue::{Composee, Travail};
    let lire = |op: &str, reglages: &[(&str, &str)]| -> Terrassement {
        let mut p = Params::new();
        if op == "pente" {
            p.poser("depuis", Valeur::Vecteur([0, 0, 0]));
            p.poser("vers", Valeur::Vecteur([9, 4, 0]));
        }
        for (n, mot) in reglages {
            p.poser(n, Valeur::texte(mot));
        }
        match construire(op, &p, &mut Interner::new()).unwrap() {
            Travail::Composee(Composee::Relief(t)) => t,
            autre => panic!("{op} : {autre:?}"),
        }
    };
    for profil in Profil::TOUS {
        assert_eq!(lire("elever", &[("profil", profil.nom())]).profil, profil);
    }
    for sens in Sens::TOUS {
        assert_eq!(lire("aplanir", &[("sens", sens.nom())]).sens, sens);
    }
    for forme in FormePente::TOUTES {
        match lire("pente", &[("forme", forme.nom())]).cible {
            Cible::Pente { forme: f, .. } => assert_eq!(f, forme),
            autre => panic!("{autre:?}"),
        }
        assert_eq!(FormePente::depuis_nom(forme.nom()), Some(forme));
    }
}

#[test]
fn une_pente_sur_une_seule_colonne_est_refusee() {
    let mut p = Params::new();
    p.poser("depuis", Valeur::Vecteur([4, 10, 4]));
    p.poser("vers", Valeur::Vecteur([4, 60, 4]));
    let e = construire("pente", &p, &mut Interner::new()).unwrap_err();
    let ErreurCatalogue::BlocInvalide { nom, raison, .. } = e else {
        panic!("{e:?}");
    };
    assert_eq!(nom, "vers");
    assert!(raison.contains("colonne"), "{raison}");
}

// ── la carte visée ──────────────────────────────────────────────────────────

fn carte_plate(l: u32, p: u32, h: i32) -> Carte {
    let mut c = Carte::vide(0, 0, l, p);
    c.h.iter_mut().for_each(|v| *v = h);
    c
}

fn elever(hauteur: i32, attenuation: u32, profil: Profil) -> Terrassement {
    Terrassement {
        cible: Cible::Decalage(hauteur),
        sens: Sens::Niveler,
        attenuation,
        profil,
    }
}

#[test]
fn sans_attenuation_toute_l_emprise_bouge_d_autant() {
    let lue = carte_plate(7, 5, 10);
    let mut dedans = vec![true; 35];
    dedans[0] = false;
    let v = elever(4, 0, Profil::Doux).visee(&lue, &dedans, (-64, 319));
    assert_eq!(v.h[0], SANS_SOL, "hors de l'emprise, rien");
    assert!(v.h[1..].iter().all(|&h| h == 14), "{:?}", v.h);
    // Et le plat à une hauteur, de même.
    let a = Terrassement {
        cible: Cible::Niveau(3),
        ..elever(0, 0, Profil::Doux)
    };
    let v = a.visee(&lue, &dedans, (-64, 319));
    assert!(v.h[1..].iter().all(|&h| h == 3));
}

#[test]
fn le_relief_monte_en_s_eloignant_du_bord() {
    // Une emprise ronde, une atténuation pleine : plus une colonne est loin du
    // bord, plus elle monte — et le cœur monte de tout.
    let (l, p) = (21usize, 21usize);
    let lue = carte_plate(l as u32, p as u32, 0);
    let dedans: Vec<bool> = (0..l * p)
        .map(|i| {
            let (x, z) = ((i % l) as i32 - 10, (i / l) as i32 - 10);
            x * x + z * z <= 100
        })
        .collect();
    let d2 = distances_au_bord(&dedans, l, p);
    for profil in Profil::TOUS {
        let v = elever(30, 100, profil).visee(&lue, &dedans, (-64, 319));
        assert_eq!(v.h[10 * l + 10], 30, "{profil:?} : le cœur monte de tout");
        for i in 0..l * p {
            for j in 0..l * p {
                if dedans[i] && dedans[j] && d2[i] < d2[j] {
                    assert!(
                        v.h[i] <= v.h[j],
                        "{profil:?} : plus loin du bord, plus haut"
                    );
                }
            }
        }
        let bord = (0..l * p).filter(|&i| dedans[i] && d2[i] == 1);
        assert!(
            bord.map(|i| v.h[i]).all(|h| h < 30),
            "{profil:?} : le bord s'adoucit"
        );
    }
}

#[test]
fn une_levee_lineaire_monte_par_marches_egales() {
    // Une bande de sept colonnes, longue : en travers, ses colonnes sont à
    // 1, 2, 3, 4, 3, 2, 1 case du dehors — et le BORD est le trait entre
    // deux cases, une demi-case avant. La levée monte donc par marches
    // égales, la première d'une demi-marche : 10, 30, 50, 70.
    let (l, p) = (7usize, 30usize);
    let lue = carte_plate(l as u32, p as u32, 0);
    let dedans = vec![true; l * p];
    let rangee = |hauteur: i32| -> Vec<i32> {
        let v = elever(hauteur, 100, Profil::Lineaire).visee(&lue, &dedans, (-64, 319));
        v.h[15 * l..16 * l].to_vec()
    };
    assert_eq!(rangee(70), vec![10, 30, 50, 70, 50, 30, 10]);
    // Et chaque colonne à l'entier le plus PROCHE de sa part exacte.
    for (k, h) in rangee(11).into_iter().enumerate() {
        let b = (k.min(l - 1 - k) as f64) + 0.5;
        let exacte = 11.0 * b / 3.5;
        assert!(
            (h as f64 - exacte).abs() <= 0.5,
            "colonne {k} : {h} pour {exacte}"
        );
    }
}

#[test]
fn au_dela_de_cent_l_attenuation_est_pleine() {
    let lue = carte_plate(15, 15, 0);
    let dedans = vec![true; 225];
    let cent = elever(20, 100, Profil::Doux).visee(&lue, &dedans, (-64, 319));
    let trop = elever(20, 250, Profil::Doux).visee(&lue, &dedans, (-64, 319));
    assert_eq!(cent.h, trop.h);
}

#[test]
fn le_sens_dit_ce_qui_a_le_droit_de_bouger() {
    // Une rampe de hauteurs lues de 0 à 9 ; on aplanit à 5.
    let mut lue = Carte::vide(0, 0, 10, 1);
    for x in 0..10 {
        lue.set(x, 0, x);
    }
    let dedans = vec![true; 10];
    let plat = |sens| {
        Terrassement {
            cible: Cible::Niveau(5),
            sens,
            attenuation: 0,
            profil: Profil::Doux,
        }
        .visee(&lue, &dedans, (-64, 319))
        .h
    };
    assert_eq!(plat(Sens::Niveler), vec![5; 10]);
    assert_eq!(plat(Sens::Remblayer), vec![5, 5, 5, 5, 5, 5, 6, 7, 8, 9]);
    assert_eq!(plat(Sens::Araser), vec![0, 1, 2, 3, 4, 5, 5, 5, 5, 5]);
    for s in Sens::TOUS {
        assert_eq!(Sens::depuis_nom(s.nom()), Some(s));
    }
}

#[test]
fn la_visee_reste_dans_la_selection() {
    let lue = carte_plate(3, 3, 60);
    let dedans = vec![true; 9];
    let v = elever(100, 0, Profil::Lineaire).visee(&lue, &dedans, (50, 70));
    assert!(
        v.h.iter().all(|&h| h == 70),
        "plafonnée au haut de la sélection"
    );
    let v = elever(-100, 0, Profil::Lineaire).visee(&lue, &dedans, (50, 70));
    assert!(
        v.h.iter().all(|&h| h == 49),
        "« tout est parti » : le bas moins un"
    );
    // Une colonne sans sol ne reçoit rien.
    let mut trouee = lue.clone();
    trouee.h[4] = SANS_SOL;
    let v = elever(3, 0, Profil::Lineaire).visee(&trouee, &dedans, (-64, 319));
    assert_eq!(v.h[4], SANS_SOL);
}

#[test]
fn la_boite_d_ecriture_ne_couvre_que_ce_qui_change() {
    let lue = carte_plate(40, 40, 10);
    let mut visee = Carte::vide(0, 0, 40, 40);
    assert_eq!(
        boite_d_ecriture(&lue, &visee, &boite((0, 0, 0), (39, 30, 39))),
        None
    );
    visee.set(5, 7, 14); // monte : de la peau (8) au sommet (14)
    visee.set(20, 9, 10); // ne change pas
    visee.set(12, 30, 6); // descend : de 4 à l'ancienne surface
    let b = boite_d_ecriture(&lue, &visee, &boite((0, 0, 0), (39, 30, 39))).unwrap();
    assert_eq!(b, boite((5, 4, 7), (12, 14, 30)));
    // Jamais sous la sélection, même quand la peau s'y lirait.
    let b = boite_d_ecriture(&lue, &visee, &boite((0, 5, 0), (39, 30, 39))).unwrap();
    assert_eq!(b.min.y, 5);
    // Une colonne qui descend seule : de sa cible moins deux à son ANCIENNE
    // surface, qui est à vider.
    let mut seule = Carte::vide(0, 0, 40, 40);
    seule.set(3, 3, 6);
    let b = boite_d_ecriture(&lue, &seule, &boite((0, 0, 0), (39, 30, 39))).unwrap();
    assert_eq!(b, boite((3, 4, 3), (3, 10, 3)));
}

// ── le monde ────────────────────────────────────────────────────────────────

/// Un monde PLAT, bâti par le moteur lui-même : de la pierre jusqu'à −3, de
/// la terre à −2 et −1, l'herbe à 0, l'air au-dessus. Plus trois cas posés
/// exprès : un coquelicot sur l'herbe en (5, 1, 5) ; de l'air de grotte sous
/// l'herbe en (10, −1, 10) ; un pilier de pierre qui monte à 30 en (20, 20).
fn monde_plat() -> (Staging<MemorySource, MemorySource>, Interner) {
    let m = MemorySource::new();
    m.put_region(SURFACE, DOSSIER, ZERO, region(&Terrain::petite()));
    let st = Staging::new(m, MemorySource::new());
    let mut i = Interner::new();
    let tout = |y0, y1| boite((0, y0, 0), (47, y1, 47));
    for (sel, bloc) in [
        (tout(-64, -3), "minecraft:stone"),
        (tout(-2, -1), "minecraft:dirt"),
        (tout(0, 0), "minecraft:grass_block"),
        (tout(1, 127), "minecraft:air"),
        (boite((5, 1, 5), (5, 1, 5)), "minecraft:poppy"),
        (boite((10, -1, 10), (10, -1, 10)), "minecraft:cave_air"),
        (boite((20, 1, 20), (20, 30, 20)), "minecraft:stone"),
    ] {
        poser(&st, &sel, bloc, &mut i);
    }
    (st, i)
}

fn poser(st: &Staging<MemorySource, MemorySource>, sel: &BBox, bloc: &str, i: &mut Interner) {
    let mut p = Params::new();
    p.poser("bloc", Valeur::texte(bloc));
    let t = construire("poser", &p, i).unwrap();
    executer(&t, st, &SURFACE, DOSSIER, sel, i, &Options::default()).unwrap();
}

fn faire(
    st: &Staging<MemorySource, MemorySource>,
    op: &str,
    reglages: &[(&str, Valeur)],
    sel: &BBox,
    forme: Forme,
    i: &mut Interner,
) -> CompteRendu {
    let mut p = Params::new();
    for (n, v) in reglages {
        p.poser(n, v.clone());
    }
    let t = construire(op, &p, i).unwrap();
    let opts = Options {
        compter: true,
        forme,
        ..Options::default()
    };
    executer(&t, st, &SURFACE, DOSSIER, sel, i, &opts).unwrap()
}

/// La colonne (x, z) de y0 à y1, en NOMS — de bas en haut.
fn colonne(
    st: &Staging<MemorySource, MemorySource>,
    x: i32,
    z: i32,
    (y0, y1): (i32, i32),
    i: &mut Interner,
) -> Vec<String> {
    let e = copier(st, &SURFACE, DOSSIER, &boite((x, y0, z), (x, y1, z)), i).unwrap();
    (0..=(y1 - y0) as u32)
        .map(|y| i.resolve(e.get(0, y, 0).unwrap()).unwrap().to_string())
        .collect()
}

fn surface(st: &Staging<MemorySource, MemorySource>, x: i32, z: i32, i: &mut Interner) -> i32 {
    let c = colonne(st, x, z, (-10, 60), i);
    let k = c
        .iter()
        .rposition(|n| !n.ends_with(":air") && !n.ends_with("cave_air"))
        .unwrap();
    -10 + k as i32
}

const S: (i32, i32) = (-6, 8);

#[test]
fn elever_monte_la_surface_avec_sa_peau() {
    let (st, mut i) = monde_plat();
    let sel = boite((0, -10, 0), (15, 20, 15));
    let cr = faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(3)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::Boite,
        &mut i,
    );
    assert_eq!(surface(&st, 2, 2, &mut i), 3);
    // La peau monte : l'herbe dessus, la terre dessous — jamais une tour
    // d'herbe.
    assert_eq!(
        colonne(&st, 2, 2, S, &mut i),
        [
            "stone",
            "stone",
            "stone",
            "stone",
            "dirt",
            "dirt",
            "dirt",
            "dirt",
            "dirt",
            "grass_block",
            "air",
            "air",
            "air",
            "air",
            "air"
        ]
        .map(|n| format!("minecraft:{n}"))
    );
    // Le coquelicot reste DESSUS, l'herbe sous lui : c'est la peau qui monte,
    // pas le bloc de surface qu'on recopierait.
    let c = colonne(&st, 5, 5, (0, 5), &mut i);
    assert_eq!(
        c,
        ["dirt", "dirt", "dirt", "grass_block", "poppy", "air"].map(|n| format!("minecraft:{n}"))
    );
    // Le compte annoncé est celui des cases écrites, et les bornes les tiennent.
    let b = cr.rapport.bornes.unwrap();
    assert!(b.min.y >= sel.min.y && b.max.y <= sel.max.y);
    assert_eq!(b.min.x, 0);
    assert_eq!(b.max.z, 15);
    assert!(cr.rapport.blocs.unwrap() > 0);
}

#[test]
fn l_air_de_grotte_n_est_pas_une_peau() {
    // Sous l'herbe de (10, 10), de l'air de grotte : la peau se lit en le
    // sautant — il ne devient ni le dessous de la surface ni le remplissage.
    let (st, mut i) = monde_plat();
    let sel = boite((8, -10, 8), (12, 20, 12));
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(4)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::Boite,
        &mut i,
    );
    let c = colonne(&st, 10, 10, (-1, 5), &mut i);
    assert!(!c.iter().any(|n| n.contains("cave_air")), "{c:?}");
    // La surface en haut, et sous elle la TERRE d'en dessous de la grotte —
    // pas une seconde herbe faute de mieux.
    assert_eq!(c[5], "minecraft:grass_block");
    assert_eq!(c[4], "minecraft:dirt");
}

#[test]
fn descendre_repose_la_peau_plus_bas() {
    let (st, mut i) = monde_plat();
    let sel = boite((0, -10, 0), (15, 20, 15));
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(-3)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::Boite,
        &mut i,
    );
    assert_eq!(surface(&st, 2, 2, &mut i), -3);
    assert_eq!(
        colonne(&st, 2, 2, (-6, 1), &mut i),
        [
            "stone",
            "stone",
            "dirt",
            "grass_block",
            "air",
            "air",
            "air",
            "air"
        ]
        .map(|n| format!("minecraft:{n}"))
    );
    // Le coquelicot descend avec son herbe.
    assert_eq!(
        colonne(&st, 5, 5, (-4, -1), &mut i),
        ["stone", "grass_block", "poppy", "air"].map(|n| format!("minecraft:{n}"))
    );
}

#[test]
fn une_colonne_qui_depasse_la_selection_ne_bouge_pas() {
    // Le pilier monte à 30, la sélection s'arrête à 20 : sa surface n'est
    // pas à nous. On ne le creuse pas par en dessous, on ne le rehausse pas.
    let (st, mut i) = monde_plat();
    let avant = colonne(&st, 20, 20, (-10, 40), &mut i);
    let sel = boite((16, -10, 16), (24, 20, 24));
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(-5)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::Boite,
        &mut i,
    );
    assert_eq!(colonne(&st, 20, 20, (-10, 40), &mut i), avant);
    assert_eq!(
        surface(&st, 18, 18, &mut i),
        -5,
        "ses voisines, elles, descendent"
    );
}

#[test]
fn une_forme_ne_dit_que_quelles_colonnes_bougent() {
    // Un cylindre bas de rayon 4 : son emprise est un disque, et l'élévation
    // monte au-dessus de lui, bien plus haut que sa propre hauteur.
    let (st, mut i) = monde_plat();
    let sel = boite((0, -10, 0), (31, 30, 31));
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(12)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::cylindre([16, 0, 16], 4.0, 1.0),
        &mut i,
    );
    assert_eq!(
        surface(&st, 16, 16, &mut i),
        12,
        "le centre, bien au-dessus du cylindre"
    );
    assert_eq!(surface(&st, 20, 16, &mut i), 12, "le bord du disque");
    assert_eq!(surface(&st, 21, 16, &mut i), 0, "juste dehors : rien");
    assert_eq!(surface(&st, 2, 2, &mut i), 0);
}

#[test]
fn l_operation_ne_paie_que_sa_portee() {
    // Une petite bosse dans un coin d'une grande sélection : ce qui est
    // écrit tient dans le coin.
    let (st, mut i) = monde_plat();
    let sel = boite((0, -10, 0), (47, 40, 47));
    let cr = faire(
        &st,
        "elever",
        &[("hauteur", Valeur::Entier(5))],
        &sel,
        Forme::sphere([4, 0, 4], 3.0),
        &mut i,
    );
    let b = cr.rapport.bornes.unwrap();
    assert!(b.max.x <= 7 && b.max.z <= 7, "{b:?}");
    assert!(b.min.y >= -2 && b.max.y <= 5, "{b:?}");
}

#[test]
fn aplanir_et_mettre_en_pente_atteignent_leur_hauteur() {
    let (st, mut i) = monde_plat();
    let sel = boite((0, -10, 0), (15, 30, 15));
    faire(
        &st,
        "aplanir",
        &[
            ("niveau", Valeur::Entier(6)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::Boite,
        &mut i,
    );
    for (x, z) in [(0, 0), (7, 3), (15, 15)] {
        assert_eq!(surface(&st, x, z, &mut i), 6);
    }
    // Une rampe de 0 à 12 le long de x, de 30 à 42.
    let sel = boite((30, -10, 0), (45, 30, 15));
    faire(
        &st,
        "pente",
        &[
            ("depuis", Valeur::Vecteur([30, 0, 0])),
            ("vers", Valeur::Vecteur([42, 12, 0])),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::Boite,
        &mut i,
    );
    for x in 30..=45 {
        assert_eq!(surface(&st, x, 9, &mut i), (x - 30).min(12), "x = {x}");
    }
}

/// Le contenu d'une région, chunk par chunk, INFLATÉ : la vérité qu'on
/// compare — la recompression n'a pas à rendre les mêmes octets.
fn contenu(st: &Staging<MemorySource, MemorySource>) -> Vec<(u16, Vec<u8>)> {
    use tf_anvil::{codec::inflate, region::read};
    use tf_world::source::RegionSource;
    let octets = st.read_region(&SURFACE, DOSSIER, ZERO).unwrap();
    let r = read(&octets, 0, 0).unwrap();
    let mut out: Vec<_> = r
        .iter()
        .map(|c| (c.index, inflate(&c.payload, c.compression).unwrap()))
        .collect();
    out.sort_by_key(|(i, _)| *i);
    out
}

#[test]
fn un_relief_s_annule_et_se_refait_a_l_octet() {
    use tf_ops::edition::{rejouer, Sens as SensDuJournal};
    use tf_world::journal::Journal;
    let (st, mut i) = monde_plat();
    let avant = contenu(&st);
    let sel = boite((0, -10, 0), (15, 30, 15));
    let cr = faire(
        &st,
        "elever",
        &[("hauteur", Valeur::Entier(9))],
        &sel,
        Forme::cylindre([7, 0, 7], 6.0, 2.0),
        &mut i,
    );
    let apres = contenu(&st);
    assert_ne!(apres, avant, "rien n'a bougé");
    let mut journal = Journal::new();
    assert!(cr
        .rapport
        .journaliser(&mut journal, "Élever", "elever", Vec::new(), 0)
        .is_some());
    let (entree, _) = journal.annuler().unwrap();
    rejouer(&st, entree, SensDuJournal::Annuler).unwrap();
    assert_eq!(contenu(&st), avant, "annuler rend le monde d'avant");
    let (entree, _) = journal.refaire().unwrap();
    rejouer(&st, entree, SensDuJournal::Refaire).unwrap();
    assert_eq!(contenu(&st), apres, "refaire rend celui d'après");
}

#[test]
fn rien_a_faire_n_ecrit_rien() {
    // Loin du coquelicot et du pilier : tout est déjà à 0.
    let (st, mut i) = monde_plat();
    let sel = boite((30, -10, 30), (45, 30, 45));
    let cr = faire(
        &st,
        "aplanir",
        &[("niveau", Valeur::Entier(0))],
        &sel,
        Forme::Boite,
        &mut i,
    );
    assert!(cr.rapport.bornes.is_none());
    assert_eq!(cr.rapport.blocs.unwrap_or(0), 0);
}

#[test]
fn une_forme_libre_s_adoucit_selon_sa_forme() {
    // Un lasso en L : son coude est plus loin du bord que ses bras.
    let mut e = Ensemble::new();
    for x in 0..24 {
        for z in 0..8 {
            e.inserer(BlockPos::new(x, 0, z));
            e.inserer(BlockPos::new(z, 0, x));
        }
    }
    let (st, mut i) = monde_plat();
    let sel = boite((0, -10, 0), (31, 30, 31));
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(8)),
            ("attenuation", Valeur::Entier(100)),
            ("profil", Valeur::texte("linéaire")),
        ],
        &sel,
        Forme::Cases(Arc::new(e)),
        &mut i,
    );
    assert!(surface(&st, 4, 4, &mut i) >= surface(&st, 20, 4, &mut i));
    assert_eq!(surface(&st, 28, 28, &mut i), 0, "hors du lasso");
    assert!(surface(&st, 3, 3, &mut i) > 0);
}

/// Les cases de la sélection, par NOM : deux lectures ne numérotent pas
/// leurs états pareil, les noms se comparent.
fn cases(
    st: &Staging<MemorySource, MemorySource>,
    sel: &BBox,
    i: &mut Interner,
) -> Vec<(BlockPos, String)> {
    let e = copier(st, &SURFACE, DOSSIER, sel, i).unwrap();
    let (sx, sy, sz) = sel.size();
    let mut out = Vec::new();
    for y in 0..sy {
        for z in 0..sz {
            for x in 0..sx {
                let p = BlockPos::new(
                    sel.min.x + x as i32,
                    sel.min.y + y as i32,
                    sel.min.z + z as i32,
                );
                out.push((p, i.resolve(e.get(x, y, z).unwrap()).unwrap().to_string()));
            }
        }
    }
    out
}

#[test]
fn le_compte_et_les_bornes_sont_ceux_des_cases_changees() {
    // Ce que l'opération annonce doit être la différence MESURÉE case par
    // case — avec une atténuation, pour des hauteurs de toutes sortes ; une
    // bosse qui monte, puis une pente qui monte d'un côté et descend de
    // l'autre.
    let (st, mut i) = monde_plat();
    let sel = boite((0, -12, 0), (20, 25, 20));
    // L'opération, ses paramètres, la forme du trait.
    type Essai = (&'static str, Vec<(&'static str, Valeur)>, Forme);
    let essais: [Essai; 2] = [
        (
            "elever",
            vec![("hauteur", Valeur::Entier(6))],
            Forme::sphere([9, 0, 9], 7.0),
        ),
        (
            "pente",
            vec![
                ("depuis", Valeur::Vecteur([0, -6, 0])),
                ("vers", Valeur::Vecteur([20, 7, 0])),
            ],
            Forme::Boite,
        ),
    ];
    for (op, reglages, forme) in essais {
        let avant = cases(&st, &sel, &mut i);
        let cr = faire(&st, op, &reglages, &sel, forme, &mut i);
        let apres = cases(&st, &sel, &mut i);
        let changees: Vec<BlockPos> = avant
            .iter()
            .zip(&apres)
            .filter(|(a, b)| a.1 != b.1)
            .map(|(a, _)| a.0)
            .collect();
        assert!(changees.len() > 50, "{op} : la prémisse, de quoi compter");
        assert_eq!(cr.rapport.blocs, Some(changees.len() as u64), "{op}");
        let mut b = BBox::single(changees[0]);
        changees.iter().for_each(|&p| b.extend(p));
        assert_eq!(cr.rapport.bornes, Some(b), "{op}");
        assert_eq!(
            cr.colonnes_relevees,
            21 * 21,
            "la carte couvre la sélection"
        );
    }
}

#[test]
fn sans_comptage_le_rapport_ne_compte_pas() {
    let (st, mut i) = monde_plat();
    let mut p = Params::new();
    p.poser("hauteur", Valeur::Entier(3));
    let t = construire("elever", &p, &mut i).unwrap();
    let sel = boite((0, -10, 0), (15, 20, 15));
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel,
        &mut i,
        &Options::default(),
    )
    .unwrap();
    assert!(cr.rapport.bornes.is_some(), "la prémisse : il a écrit");
    assert_eq!(cr.rapport.blocs, None);
}

#[test]
fn une_colonne_deja_a_sa_hauteur_ne_bouge_pas() {
    // Aplanir à 0 : le coquelicot descend, donc la boîte d'écriture couvre
    // aussi la colonne de la grotte — déjà à 0. Elle ne doit pas bouger, et
    // surtout pas « réparer » sa peau en comblant l'air de grotte.
    let (st, mut i) = monde_plat();
    let sel = boite((5, -10, 5), (12, 20, 12));
    let cr = faire(
        &st,
        "aplanir",
        &[
            ("niveau", Valeur::Entier(0)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &sel,
        Forme::Boite,
        &mut i,
    );
    assert!(
        cr.rapport.blocs.unwrap() > 0,
        "la prémisse : le coquelicot descend"
    );
    assert_eq!(
        colonne(&st, 10, 10, (-2, 1), &mut i),
        ["dirt", "cave_air", "grass_block", "air"].map(|n| format!("minecraft:{n}"))
    );
}

#[test]
fn rien_ne_se_lit_ni_ne_s_ecrit_sous_la_selection() {
    let (st, mut i) = monde_plat();
    // Du gravier sous la terre, juste sous la sélection : la peau ne s'y lit
    // pas — sinon elle dépendrait de l'endroit où la sélection commence.
    poser(
        &st,
        &boite((0, -2, 0), (15, -2, 15)),
        "minecraft:gravel",
        &mut i,
    );
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(3)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &boite((0, -1, 0), (15, 20, 15)),
        Forme::Boite,
        &mut i,
    );
    assert_eq!(
        colonne(&st, 2, 2, (-3, 4), &mut i),
        [
            "stone",
            "gravel",
            "dirt",
            "dirt",
            "dirt",
            "dirt",
            "grass_block",
            "air"
        ]
        .map(|n| format!("minecraft:{n}"))
    );
    // Tout descendre : la sélection se vide, rien ne se repose dessous.
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(-100)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &boite((16, -5, 0), (31, 20, 15)),
        Forme::Boite,
        &mut i,
    );
    assert_eq!(
        colonne(&st, 18, 3, (-7, 1), &mut i),
        ["stone", "stone", "air", "air", "air", "air", "air", "air", "air"]
            .map(|n| format!("minecraft:{n}"))
    );
    // Monter depuis le fond de la sélection : la case du dessous n'est pas à
    // nous. Faute de peau lisible, la surface fait la colonne.
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(2)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &boite((32, 0, 0), (47, 20, 15)),
        Forme::Boite,
        &mut i,
    );
    assert_eq!(
        colonne(&st, 40, 3, (-1, 3), &mut i),
        ["dirt", "grass_block", "grass_block", "grass_block", "air"]
            .map(|n| format!("minecraft:{n}"))
    );
}

#[test]
fn une_surface_au_ras_du_haut_de_la_selection_est_a_nous() {
    let (st, mut i) = monde_plat();
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(-2)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &boite((16, -10, 16), (19, 0, 19)),
        Forme::Boite,
        &mut i,
    );
    assert_eq!(surface(&st, 17, 17, &mut i), -2);
}

#[test]
fn une_selection_jusqu_au_plafond_se_releve() {
    // La lecture monte d'une case au-dessus de la sélection : au plafond du
    // monde, cette case n'existe pas, et ce n'est pas une erreur.
    let (st, mut i) = monde_plat();
    poser(
        &st,
        &boite((3, 1, 3), (3, 127, 3)),
        "minecraft:stone",
        &mut i,
    );
    poser(
        &st,
        &boite((4, 1, 4), (4, 90, 4)),
        "minecraft:stone",
        &mut i,
    );
    faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(-5)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &boite((0, 60, 0), (15, 127, 15)),
        Forme::Boite,
        &mut i,
    );
    let haut = |x, z, i: &mut Interner| {
        let c = colonne(&st, x, z, (60, 127), i);
        59 + c
            .iter()
            .rposition(|n| n != "minecraft:air")
            .map_or(0, |k| k as i32 + 1)
    };
    assert_eq!(haut(3, 3, &mut i), 122);
    assert_eq!(haut(4, 4, &mut i), 85);
    assert_eq!(haut(2, 2, &mut i), 59, "sans sol dans la sélection : rien");
}

#[test]
fn un_chunk_que_rien_ne_change_n_est_pas_reecrit() {
    // Deux colonnes, à deux chunks d'écart : la boîte d'écriture traverse le
    // chunk du milieu, qui ne doit RIEN écrire — un correctif pour rien est
    // une annulation qui ne défait rien.
    let mut e = Ensemble::new();
    e.inserer(BlockPos::new(2, 0, 2));
    e.inserer(BlockPos::new(40, 0, 2));
    let (st, mut i) = monde_plat();
    let cr = faire(
        &st,
        "elever",
        &[
            ("hauteur", Valeur::Entier(2)),
            ("attenuation", Valeur::Entier(0)),
        ],
        &boite((0, -10, 0), (47, 20, 15)),
        Forme::Cases(Arc::new(e)),
        &mut i,
    );
    assert_eq!(cr.rapport.patches.len(), 2, "deux chunks écrits");
    assert_eq!(
        cr.rapport.etages,
        [1, 0, 0, 2, 0],
        "rien, section, palette, bloc, complément"
    );
    assert_eq!(surface(&st, 2, 2, &mut i), 2);
    assert_eq!(surface(&st, 40, 2, &mut i), 2);
    assert_eq!(surface(&st, 20, 2, &mut i), 0);
}
