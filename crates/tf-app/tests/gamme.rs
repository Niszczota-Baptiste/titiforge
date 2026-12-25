//! **L'assistant de dégradé** (`gamme.rs`) : ce qu'une rangée DONNE, et ce
//! que l'état en fait.
//!
//! La table des couleurs est écrite ici, à la main, en octets sRGB : les
//! propriétés se disent sur ce que les couleurs VEULENT DIRE — le milieu du
//! noir et du blanc, le plus proche d'une cible, l'ordre des suivants —,
//! jamais sur une liste de blocs recopiée d'une exécution.

use std::sync::Arc;

use tf_app::etat::Etat;
use tf_app::gamme::{
    bandes, couleur_de, nom_de_cle, pour_la_barre, resoudre, Case, Filtres, Gamme, CASES_MAX,
    CASES_MIN, CASES_PAR_DEFAUT,
};
use tf_assets::couleur::{ecart, oklab, table_lineaire, CouleurDeBloc, Couleurs};
use tf_ops::catalogue::Valeur;

fn bloc(nom: &str, srgb: [u8; 3], cube: bool, opaque: bool, une_texture: bool) -> CouleurDeBloc {
    let lineaire = srgb.map(|v| table_lineaire()[v as usize]);
    CouleurDeBloc {
        nom: format!("minecraft:{nom}"),
        lineaire,
        oklab: oklab(lineaire),
        cube,
        opaque,
        une_texture,
    }
}

fn cube(nom: &str, srgb: [u8; 3]) -> CouleurDeBloc {
    bloc(nom, srgb, true, true, true)
}

fn gris(v: u8) -> CouleurDeBloc {
    cube(&format!("gris_{v:03}"), [v; 3])
}

/// Du noir au blanc, par pas de 4 sur les octets : 65 gris.
fn les_gris() -> Couleurs {
    Couleurs::depuis((0..=64).map(|k| gris((k * 4).min(255) as u8)).collect())
}

fn cle(nom: &str) -> String {
    format!("minecraft:{nom}")
}

fn libres(n: usize) -> Vec<Case> {
    vec![Case::Libre { rang: 0 }; n]
}

fn rangee(cases: Vec<Case>) -> Gamme {
    Gamme {
        cases,
        filtres: Filtres::default(),
    }
}

/// Les candidats d'une cible, du plus proche au plus loin — à la force
/// brute, sans `select_nth` : l'ordre que la résolution doit honorer.
fn classement(couleurs: &Couleurs, f: Filtres, cible: [f32; 3]) -> Vec<String> {
    let mut v: Vec<(f32, &str)> = couleurs
        .blocs()
        .iter()
        .filter(|b| f.admet(b))
        .map(|b| (ecart(cible, b.oklab), b.nom.as_str()))
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
    v.into_iter().map(|(_, n)| n.to_string()).collect()
}

fn entre(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

// ── la résolution ───────────────────────────────────────────────────────────

#[test]
fn chaque_case_libre_prend_le_plus_proche_de_sa_cible() {
    let t = les_gris();
    let mut cases = libres(9);
    cases[0] = Case::Epinglee(cle("gris_000"));
    cases[8] = Case::Epinglee(cle("gris_252"));
    let g = rangee(cases);
    let r = resoudre(&g, &t);
    let (a, b) = (
        t.de(&cle("gris_000")).unwrap().oklab,
        t.de(&cle("gris_252")).unwrap().oklab,
    );
    for (i, c) in r.iter().enumerate() {
        let attendue = entre(a, b, i as f32 / 8.0);
        let cible = c.cible.expect("deux ancres : toute case a sa cible");
        assert!(
            (0..3).all(|k| (cible[k] - attendue[k]).abs() < 1e-6),
            "case {i} : {cible:?} contre {attendue:?}"
        );
        if c.epinglee {
            assert_eq!(c.ecart, Some(0.0));
            continue;
        }
        let premier = &classement(&t, g.filtres, cible)[0];
        assert_eq!(c.bloc.as_ref(), Some(premier), "case {i}");
        let e = ecart(cible, t.de(premier).unwrap().oklab);
        assert_eq!(c.ecart, Some(e), "case {i}");
        assert_eq!((c.rang, c.candidats), (0, t.len()));
    }
    // La clarté monte d'une case à l'autre, sans jamais redescendre.
    let clarte: Vec<f32> = r
        .iter()
        .map(|c| t.de(c.bloc.as_ref().unwrap()).unwrap().oklab[0])
        .collect();
    assert!(clarte.windows(2).all(|w| w[0] < w[1]), "{clarte:?}");
}

/// Le milieu du noir et du blanc est le gris de CLARTÉ moitié : ni le 128
/// des octets, ni le 188 de la lumière moyenne. C'est ce que mêler en OKLab
/// veut dire — et ce qui fait qu'un dégradé ne s'éclaircit pas trop vite.
#[test]
fn le_milieu_du_noir_et_du_blanc_est_le_gris_de_clarte_moitie() {
    let t = Couleurs::depuis(vec![
        cube("noir", [0; 3]),
        cube("blanc", [255; 3]),
        gris(99),
        gris(128),
        gris(188),
    ]);
    let mut cases = libres(3);
    cases[0] = Case::Epinglee(cle("noir"));
    cases[2] = Case::Epinglee(cle("blanc"));
    let r = resoudre(&rangee(cases), &t);
    assert_eq!(r[1].bloc.as_deref(), Some("minecraft:gris_099"));
    assert!((r[1].cible.unwrap()[0] - 0.5).abs() < 1e-4);
}

/// Un bloc, et le geste qui bascule le filtre qui le concerne.
type CasDeFiltre = (&'static str, CouleurDeBloc, fn(&mut Filtres));

#[test]
fn les_filtres_ne_trient_que_ce_qui_est_propose() {
    // Le milieu du noir et du blanc vise le gris 99 : un bloc EXACT, mais
    // qu'un filtre peut écarter, et un cube un peu plus loin.
    let cas: [CasDeFiltre; 3] = [
        ("dalle", bloc("dalle", [99; 3], false, true, true), |f| {
            f.cube = false
        }),
        ("verre", bloc("verre", [99; 3], true, false, true), |f| {
            f.opaque = false
        }),
        ("buche", bloc("buche", [99; 3], true, true, false), |f| {
            f.une_texture = true
        }),
    ];
    for (nom, exact, basculer) in cas {
        let t = Couleurs::depuis(vec![
            cube("noir", [0; 3]),
            cube("blanc", [255; 3]),
            exact,
            cube("pres", [104; 3]),
        ]);
        let mut g = rangee(vec![
            Case::Epinglee(cle("noir")),
            Case::Libre { rang: 0 },
            Case::Epinglee(cle("blanc")),
        ]);
        let choix = |g: &Gamme| resoudre(g, &t)[1].bloc.clone().unwrap();
        let par_defaut = choix(&g);
        basculer(&mut g.filtres);
        let bascule = choix(&g);
        let admis = Filtres::default().admet(t.de(&cle(nom)).unwrap());
        let (oui, non) = (cle(nom), cle("pres"));
        assert_eq!(par_defaut, if admis { &oui } else { &non }.clone(), "{nom}");
        assert_eq!(bascule, if admis { &non } else { &oui }.clone(), "{nom}");
    }
}

#[test]
fn une_epinglee_passe_les_filtres_et_guide_quand_meme() {
    // Une dalle épinglée n'est pas un cube : elle ne serait jamais
    // PROPOSÉE, mais un choix n'a pas à passer les filtres.
    let t = Couleurs::depuis(vec![
        bloc("dalle", [200, 40, 40], false, true, true),
        cube("rouge", [190, 45, 45]),
        cube("bleu", [40, 40, 200]),
    ]);
    let mut cases = libres(2);
    cases[0] = Case::Epinglee(cle("dalle"));
    let r = resoudre(&rangee(cases), &t);
    assert_eq!(r[0].bloc.as_deref(), Some("minecraft:dalle"));
    assert!(r[0].epinglee);
    assert_eq!(r[1].cible, Some(t.de(&cle("dalle")).unwrap().oklab));
    assert_eq!(r[1].bloc.as_deref(), Some("minecraft:rouge"));
    assert_eq!(r[1].candidats, 2, "la dalle n'est pas candidate");
}

#[test]
fn une_epinglee_sans_couleur_ne_guide_rien() {
    let t = les_gris();
    let mut cases = libres(5);
    cases[0] = Case::Epinglee(cle("inconnu"));
    cases[4] = Case::Epinglee(cle("gris_200"));
    let r = resoudre(&rangee(cases.clone()), &t);
    assert_eq!(r[0].bloc.as_deref(), Some("minecraft:inconnu"));
    assert_eq!((r[0].cible, r[0].ecart), (None, None));
    // La seule ancre connue est la dernière : toutes les libres la visent.
    let ancre = t.de(&cle("gris_200")).unwrap().oklab;
    for c in &r[1..4] {
        assert_eq!(c.cible, Some(ancre));
        assert_eq!(c.bloc.as_deref(), Some("minecraft:gris_200"));
    }
    // Sans ancre connue : rien à viser, rien à proposer.
    cases[4] = Case::Epinglee(cle("inconnu_aussi"));
    let r = resoudre(&rangee(cases), &t);
    for c in &r[1..4] {
        assert_eq!((c.bloc.as_ref(), c.cible), (None, None));
    }
    // Et sans table du tout, pareil — les épinglées restent.
    let r = resoudre(
        &rangee(vec![Case::Epinglee(cle("x")), libres(1)[0].clone()]),
        &Couleurs::default(),
    );
    assert_eq!(r[0].bloc.as_deref(), Some("minecraft:x"));
    assert_eq!(r[1].bloc, None);
}

#[test]
fn hors_des_ancres_la_cible_est_la_voisine() {
    let t = les_gris();
    let mut cases = libres(7);
    cases[2] = Case::Epinglee(cle("gris_040"));
    cases[4] = Case::Epinglee(cle("gris_200"));
    let r = resoudre(&rangee(cases), &t);
    let (a, b) = (
        t.de(&cle("gris_040")).unwrap().oklab,
        t.de(&cle("gris_200")).unwrap().oklab,
    );
    assert_eq!([r[0].cible, r[1].cible], [Some(a); 2], "avant la première");
    assert_eq!([r[5].cible, r[6].cible], [Some(b); 2], "après la dernière");
    let m = r[3].cible.unwrap();
    assert!((0..3).all(|k| (m[k] - entre(a, b, 0.5)[k]).abs() < 1e-6));
}

#[test]
fn suivant_donne_le_bloc_d_apres_dans_l_ordre_des_ecarts() {
    let t = les_gris();
    let mut g = rangee(vec![
        Case::Epinglee(cle("gris_000")),
        Case::Libre { rang: 0 },
        Case::Epinglee(cle("gris_252")),
    ]);
    let cible = resoudre(&g, &t)[1].cible.unwrap();
    let attendu = classement(&t, g.filtres, cible);
    let n = attendu.len();
    for k in 0..n + 2 {
        let r = resoudre(&g, &t);
        assert_eq!(r[1].bloc.as_ref(), Some(&attendu[k % n]), "pas {k}");
        assert_eq!(r[1].rang, k % n);
        assert!(g.tourner(1, 1, r[1].candidats));
    }
    // Le précédent du plus proche est le plus lointain : on boucle.
    g.cases[1] = Case::Libre { rang: 0 };
    assert!(g.tourner(1, -1, n));
    assert_eq!(g.cases[1], Case::Libre { rang: n - 1 });
    // Un rang laissé trop grand par un filtre plus serré se lit modulo.
    g.cases[1] = Case::Libre { rang: n + 3 };
    let r = resoudre(&g, &t);
    assert_eq!(r[1].rang, 3);
    assert_eq!(r[1].bloc.as_ref(), Some(&attendu[3]));
    // Rien à faire tourner : une épinglée, une case hors rangée, aucun candidat.
    assert!(!g.tourner(0, 1, n));
    assert!(!g.tourner(9, 1, n));
    assert!(!g.tourner(1, 1, 0));
}

#[test]
fn deux_couleurs_egales_se_departagent_par_le_nom() {
    let jumeaux = |ordre: [&str; 2]| {
        Couleurs::depuis(vec![
            cube("ancre", [10, 10, 10]),
            cube(ordre[0], [100, 120, 140]),
            cube(ordre[1], [100, 120, 140]),
        ])
    };
    let g = |rang| {
        rangee(vec![
            Case::Epinglee(cle("ancre")),
            Case::Libre { rang },
            Case::Epinglee(cle("b_jumeau")),
        ])
    };
    for t in [
        jumeaux(["a_jumeau", "b_jumeau"]),
        jumeaux(["b_jumeau", "a_jumeau"]),
    ] {
        // La case du milieu vise entre l'ancre et le jumeau ; les deux
        // jumeaux sont à égale distance : le nom tranche.
        let noms: Vec<String> = (0..3)
            .map(|rang| resoudre(&g(rang), &t)[1].bloc.clone().unwrap())
            .collect();
        let jum: Vec<&String> = noms.iter().filter(|n| n.contains("jumeau")).collect();
        assert_eq!(jum.len(), 2, "{noms:?}");
        assert!(jum[0] < jum[1], "a avant b : {noms:?}");
    }
}

// ── les bandes, la barre ────────────────────────────────────────────────────

fn resolue(blocs: &[Option<&str>]) -> Vec<tf_app::gamme::Resolue> {
    blocs
        .iter()
        .map(|b| tf_app::gamme::Resolue {
            bloc: b.map(String::from),
            cible: None,
            ecart: None,
            epinglee: false,
            rang: 0,
            candidats: 0,
        })
        .collect()
}

#[test]
fn les_bandes_fusionnent_les_suites() {
    let b = |v: &[Option<&str>]| bandes(&resolue(v));
    assert_eq!(
        b(&[Some("a"), Some("a"), Some("b"), Some("a")]),
        vec![(2, "a".into()), (1, "b".into()), (1, "a".into())]
    );
    // Une case vide ne donne rien, et ne coupe pas la suite qu'elle sépare.
    assert_eq!(b(&[Some("a"), None, Some("a")]), vec![(2, "a".into())]);
    assert!(b(&[None, None]).is_empty());
}

#[test]
fn la_barre_prend_les_deux_bouts_et_repartit_le_reste() {
    let bandes: Vec<(u32, String)> = (0..12).map(|k| (1, format!("b{k:02}"))).collect();
    assert_eq!(pour_la_barre(&bandes[..3], 9), ["b00", "b01", "b02"]);
    // Juste assez de places : toutes, dans l'ordre — rien n'est réparti.
    let neuf: Vec<String> = bandes[..9].iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(pour_la_barre(&bandes[..9], 9), neuf);
    let pris = pour_la_barre(&bandes, 9);
    assert_eq!(pris.len(), 9);
    assert_eq!((pris[0].as_str(), pris[8].as_str()), ("b00", "b11"));
    let rangs: Vec<usize> = pris.iter().map(|b| b[1..].parse().unwrap()).collect();
    let pas: Vec<usize> = rangs.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        pas.iter().all(|&p| p >= 1),
        "strictement croissants : {rangs:?}"
    );
    let (min, max) = (pas.iter().min().unwrap(), pas.iter().max().unwrap());
    assert!(max - min <= 1, "répartis également : {pas:?}");
}

// ── la forme de la rangée ───────────────────────────────────────────────────

fn places(g: &Gamme) -> Vec<(usize, String)> {
    g.epinglees()
        .into_iter()
        .map(|(i, b)| (i, b.to_string()))
        .collect()
}

#[test]
fn une_liste_de_blocs_se_repartit_du_premier_au_dernier() {
    let blocs: Vec<String> = ["a", "b", "c"].map(cle).to_vec();
    let g = Gamme::repartie(&blocs, 8, Filtres::default());
    assert_eq!(g.cases.len(), 8);
    let p = places(&g);
    assert_eq!(p.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 4, 7]);
    assert_eq!(p.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>(), blocs);
    // Plus de blocs que de cases : la rangée monte à leur nombre…
    let cinq: Vec<String> = (0..5).map(|k| cle(&format!("x{k}"))).collect();
    let g = Gamme::repartie(&cinq, 2, Filtres::default());
    assert_eq!(g.cases.len(), 5);
    assert_eq!(g.epinglees().len(), 5);
    // … jusqu'au plafond, et les premiers seulement au-delà.
    let trop: Vec<String> = (0..40).map(|k| cle(&format!("y{k:02}"))).collect();
    let g = Gamme::repartie(&trop, 8, Filtres::default());
    assert_eq!((g.cases.len(), g.epinglees().len()), (CASES_MAX, CASES_MAX));
    assert_eq!(g.epinglees()[CASES_MAX - 1].1, cle("y31"));
    // Un seul bloc : il prend la première case, la rangée garde son plancher.
    let g = Gamme::repartie(&[cle("seul")], 1, Filtres::default());
    assert_eq!(g.cases.len(), CASES_MIN);
    assert_eq!(places(&g), [(0, cle("seul"))]);
}

#[test]
fn redimensionner_garde_les_epinglees_a_leur_place_relative() {
    let ep = |b: &str| Case::Epinglee(cle(b));
    let l = || Case::Libre { rang: 3 };
    // Les bouts restent aux bouts.
    let mut g = rangee(vec![ep("a"), l(), l(), ep("b")]);
    g.redimensionner(7);
    assert_eq!(places(&g), [(0, cle("a")), (6, cle("b"))]);
    // Les rangs repartent de zéro : ils désignaient d'autres voisins.
    assert!(g
        .cases
        .iter()
        .all(|c| matches!(c, Case::Epinglee(_) | Case::Libre { rang: 0 })));
    // Deux épinglées qui tomberaient sur la même case s'écartent.
    let mut g = rangee(vec![ep("a"), ep("b"), ep("c"), l(), l(), l(), l(), ep("d")]);
    g.redimensionner(4);
    assert_eq!(
        places(&g),
        [(0, cle("a")), (1, cle("b")), (2, cle("c")), (3, cle("d"))]
    );
    // Jamais moins de cases que d'épinglées.
    let mut g = rangee(vec![ep("a"), ep("b"), ep("c"), l(), ep("d")]);
    g.redimensionner(2);
    assert_eq!(g.cases.len(), 4);
    assert_eq!(g.epinglees().len(), 4);
    // Ce qui déborde à droite revient depuis la droite.
    let mut g = rangee(vec![l(), l(), l(), l(), l(), ep("a"), ep("b"), ep("c")]);
    g.redimensionner(3);
    assert_eq!(places(&g), [(0, cle("a")), (1, cle("b")), (2, cle("c"))]);
    // Au plafond, pas au-delà.
    let mut g = rangee(vec![ep("a"), ep("b")]);
    g.redimensionner(500);
    assert_eq!(g.cases.len(), CASES_MAX);
    assert_eq!(places(&g), [(0, cle("a")), (CASES_MAX - 1, cle("b"))]);
}

/// Sur toutes les rangées de quelques cases et toutes les tailles : l'ordre
/// des épinglées tient, aucune ne se perd, et une épinglée à un bout y
/// reste.
#[test]
fn redimensionner_ne_perd_ni_ne_melange_rien() {
    for ancien in CASES_MIN..=9usize {
        for motif in 0u32..(1 << ancien) {
            let cases: Vec<Case> = (0..ancien)
                .map(|i| {
                    if motif >> i & 1 == 1 {
                        Case::Epinglee(cle(&format!("p{i}")))
                    } else {
                        Case::Libre { rang: 0 }
                    }
                })
                .collect();
            let avant = places(&rangee(cases.clone()));
            for n in CASES_MIN..=12 {
                let mut g = rangee(cases.clone());
                g.redimensionner(n);
                let apres = places(&g);
                assert_eq!(
                    g.cases.len(),
                    n.max(avant.len()).clamp(CASES_MIN, CASES_MAX)
                );
                let noms =
                    |v: &[(usize, String)]| v.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>();
                assert_eq!(noms(&apres), noms(&avant), "{motif:b} → {n}");
                if avant.first().is_some_and(|(i, _)| *i == 0) {
                    assert_eq!(apres[0].0, 0, "{motif:b} → {n} : le premier bout");
                }
                if avant.last().is_some_and(|(i, _)| *i == ancien - 1) {
                    assert_eq!(
                        apres.last().unwrap().0,
                        g.cases.len() - 1,
                        "{motif:b} → {n} : le dernier bout"
                    );
                }
            }
        }
    }
}

#[test]
fn le_nom_d_une_cle_porte_la_couleur() {
    assert_eq!(nom_de_cle("minecraft:oak_log|axis=x"), "minecraft:oak_log");
    assert_eq!(
        nom_de_cle("minecraft:oak_stairs[facing=east]"),
        "minecraft:oak_stairs"
    );
    assert_eq!(nom_de_cle("minecraft:stone"), "minecraft:stone");
    let t = Couleurs::depuis(vec![cube("oak_log", [100, 80, 50])]);
    assert!(couleur_de(&t, "minecraft:oak_log|axis=x").is_some());
    assert!(couleur_de(&t, "minecraft:oak_log[axis=z]").is_some());
    assert!(couleur_de(&t, "minecraft:oak_lo").is_none());
}

#[test]
fn une_rangee_se_tape() {
    let g = Gamme::depuis_texte("12 deepslate calcite").unwrap();
    assert_eq!(g.cases.len(), 12);
    assert_eq!(places(&g), [(0, cle("deepslate")), (11, cle("calcite"))]);
    assert_eq!(g.filtres, Filtres::default());
    let g = Gamme::depuis_texte("  deepslate   tuff minefield:marbre ").unwrap();
    assert_eq!(g.cases.len(), CASES_PAR_DEFAUT);
    assert_eq!(
        places(&g),
        [
            (0, cle("deepslate")),
            (4, cle("tuff")),
            (7, "minefield:marbre".to_string())
        ]
    );
    // Neuf blocs sans nombre : la rangée en prend neuf.
    let neuf = (0..9)
        .map(|k| format!("b{k}"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(Gamme::depuis_texte(&neuf).unwrap().cases.len(), 9);
    // Les deux bornes se prennent ; juste au-delà, non.
    for n in [CASES_MIN, CASES_MAX] {
        let g = Gamme::depuis_texte(&format!("{n} stone dirt")).unwrap();
        assert_eq!(g.cases.len(), n);
    }
    for (texte, attendu) in [
        ("", "aucun bloc"),
        ("5", "aucun bloc"),
        ("1 stone", "de 2 à 32"),
        ("33 stone", "de 2 à 32"),
        ("2 a b c", "3 blocs ne tiennent pas dans 2 cases"),
        ("stone[facing=east", "« [ » sans « ] »"),
    ] {
        let e = Gamme::depuis_texte(texte).unwrap_err();
        assert!(e.contains(attendu), "« {texte} » : {e}");
    }
}

// ── l'état ──────────────────────────────────────────────────────────────────

fn etat_avec(t: Couleurs) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.poser_couleurs(Arc::new(t));
    e
}

#[test]
fn la_rangee_ne_se_resout_que_si_elle_ou_la_table_change() {
    let mut e = etat_avec(les_gris());
    let avant = e.calculs_de_gamme();
    let a = e.gamme_resolue();
    let b = e.gamme_resolue();
    assert!(Arc::ptr_eq(&a, &b), "la même résolution, gardée");
    assert_eq!(e.calculs_de_gamme(), avant + 1);
    e.gamme.filtres.une_texture = true;
    e.gamme_resolue();
    assert_eq!(e.calculs_de_gamme(), avant + 2, "un filtre change tout");
    e.gamme_resolue();
    assert_eq!(e.calculs_de_gamme(), avant + 2);
    // Une table reposée, même identique, est une table neuve.
    e.poser_couleurs(Arc::new(les_gris()));
    e.gamme_resolue();
    assert_eq!(e.calculs_de_gamme(), avant + 3);
    // Un aller-retour entre deux images ne coûte rien.
    e.gamme.filtres.cube = false;
    e.gamme.filtres.cube = true;
    e.gamme_resolue();
    assert_eq!(e.calculs_de_gamme(), avant + 3);
}

#[test]
fn la_rangee_de_depart_va_du_debut_a_la_fin_du_degrade() {
    let e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert_eq!(e.gamme.cases.len(), CASES_PAR_DEFAUT);
    let p = places(&e.gamme);
    assert_eq!(p.len(), 2);
    assert_eq!((p[0].0, p[1].0), (0, CASES_PAR_DEFAUT - 1));
    // Ce sont les deux bouts du dégradé que le peintre a par défaut.
    let Some(Valeur::Melange(v)) = e.degrade.params.get("blocs") else {
        panic!("le dégradé a des blocs");
    };
    assert_eq!(p[0].1, v[0].1);
    assert_eq!(p[1].1, v[v.len() - 1].1);
}

#[test]
fn epingler_lit_le_bloc_tape_et_dit_ce_qui_ne_va_pas() {
    let mut e = etat_avec(les_gris());
    assert!(e.epingler_case(3, "Gris_100"));
    assert_eq!(e.gamme.cases[3], Case::Epinglee(cle("gris_100")));
    assert!(e.message.contains("épinglé, case 4"), "{}", e.message);
    // Ce qui ne se lit pas comme un bloc est refusé, et la case ne bouge pas.
    assert!(!e.epingler_case(3, "stone[facing=east"));
    assert!(e.message.contains("« [ » sans « ] »"), "{}", e.message);
    assert_eq!(e.gamme.cases[3], Case::Epinglee(cle("gris_100")));
    // Un bloc dont le pack ne dit pas la couleur s'épingle, et le message
    // dit qu'il ne guidera pas.
    assert!(e.epingler_case(2, "minefield:mystere"));
    assert!(e.message.contains("ne dit pas sa couleur"), "{}", e.message);
    assert!(!e.epingler_case(99, "stone"), "hors de la rangée");
}

#[test]
fn le_champ_de_la_case_s_epingle_en_le_quittant() {
    let mut e = etat_avec(les_gris());
    e.choisir_case_de_gamme(2);
    assert_eq!(e.saisie_de_gamme, "", "une case libre : un champ vide");
    e.saisie_de_gamme = "gris_120".into();
    e.valider_saisie_de_gamme();
    assert_eq!(e.gamme.cases[2], Case::Epinglee(cle("gris_120")));
    assert_eq!(e.saisie_de_gamme, cle("gris_120"), "l'écriture canonique");
    // Le même bloc écrit autrement : rien ne change, pas même le message.
    e.message.clear();
    e.saisie_de_gamme = "GRIS_120".into();
    e.valider_saisie_de_gamme();
    assert_eq!(e.saisie_de_gamme, cle("gris_120"));
    assert!(e.message.is_empty(), "{}", e.message);
    // Refusé : le champ reprend le bloc d'avant, le message dit pourquoi.
    e.saisie_de_gamme = "gris[".into();
    e.valider_saisie_de_gamme();
    assert_eq!(e.saisie_de_gamme, cle("gris_120"));
    assert_eq!(e.gamme.cases[2], Case::Epinglee(cle("gris_120")));
    assert!(!e.message.is_empty());
    // Choisir une épinglée remplit le champ de son bloc ; un champ vide
    // n'épingle rien.
    e.choisir_case_de_gamme(0);
    assert_eq!(e.saisie_de_gamme, e.gamme.epinglees()[0].1);
    e.choisir_case_de_gamme(4);
    e.valider_saisie_de_gamme();
    assert!(matches!(e.gamme.cases[4], Case::Libre { .. }));
    // Libérer la case choisie vide son champ.
    e.choisir_case_de_gamme(2);
    assert!(e.liberer_case(2));
    assert_eq!(e.saisie_de_gamme, "");
    assert!(!e.liberer_case(2), "déjà libre");
}

#[test]
fn une_case_libre_tourne_s_epingle_et_se_prend_en_main() {
    let mut e = etat_avec(les_gris());
    e.gamme = rangee(vec![
        Case::Epinglee(cle("gris_000")),
        Case::Libre { rang: 0 },
        Case::Epinglee(cle("gris_252")),
    ]);
    let premier = e.gamme_resolue()[1].bloc.clone().unwrap();
    assert!(e.tourner_case(1, 1));
    let second = e.gamme_resolue()[1].bloc.clone().unwrap();
    assert_ne!(premier, second);
    assert!(e.tourner_case(1, -1));
    assert_eq!(e.gamme_resolue()[1].bloc.as_ref(), Some(&premier));
    assert!(!e.tourner_case(0, 1), "une épinglée ne tourne pas");
    // Ce qu'elle montre s'épingle — et ne bouge plus quand les ancres bougent.
    assert!(e.epingler_le_choix(1));
    assert_eq!(e.gamme.cases[1], Case::Epinglee(premier.clone()));
    assert!(!e.epingler_le_choix(1), "déjà épinglée");
    e.epingler_case(2, "gris_100");
    assert_eq!(e.gamme_resolue()[1].bloc.as_ref(), Some(&premier));
    // Le bloc d'une case passe en main ; le bloc en main s'épingle.
    assert!(e.prendre_case_en_main(2));
    assert_eq!(e.bloc_tirage, cle("gris_100"));
    e.bloc_tirage = cle("gris_200");
    assert!(e.epingler_en_main(1));
    assert_eq!(e.gamme.cases[1], Case::Epinglee(cle("gris_200")));
}

#[test]
fn redimensionner_oublie_une_case_choisie_qui_n_existe_plus() {
    let mut e = etat_avec(les_gris());
    e.choisir_case_de_gamme(7);
    e.redimensionner_gamme(4);
    assert_eq!(e.gamme.cases.len(), 4);
    assert_eq!(e.case_de_gamme, None);
    e.choisir_case_de_gamme(1);
    e.redimensionner_gamme(6);
    assert_eq!(e.case_de_gamme, Some(1));
    // La dernière case d'avant n'existe plus quand la rangée perd une case.
    e.choisir_case_de_gamme(5);
    e.redimensionner_gamme(5);
    assert_eq!(e.case_de_gamme, None);
}

#[test]
fn la_rangee_part_au_degrade_et_il_la_compile() {
    let mut e = etat_avec(les_gris());
    let mut cases = libres(6);
    cases[0] = Case::Epinglee(cle("gris_000"));
    cases[5] = Case::Epinglee(cle("gris_252"));
    e.gamme = rangee(cases);
    let attendu = bandes(&e.gamme_resolue());
    assert!(e.gamme_vers_degrade());
    assert_eq!(
        e.degrade.params.get("blocs"),
        Some(&Valeur::Melange(attendu.clone()))
    );
    assert!(
        e.message.contains("de gris 000 à gris 252"),
        "{}",
        e.message
    );
    use tf_world::coords::BlockPos;
    let d = e
        .degrade
        .compiler(BlockPos::new(0, 0, 0), BlockPos::new(20, 0, 0))
        .expect("le dégradé accepte la rangée");
    assert_eq!(d.bandes().len(), attendu.len());
    // Et au bruit : chaque bloc une part de la largeur de sa suite.
    assert!(e.gamme_vers_bruit());
    assert_eq!(e.bruit.params.get("blocs"), Some(&Valeur::Melange(attendu)));
    e.bruit.compiler().expect("le bruit accepte la rangée");
}

#[test]
fn une_rangee_vide_ne_part_nulle_part() {
    let mut e = etat_avec(Couleurs::default());
    e.gamme = rangee(libres(4));
    let avant = (
        e.degrade.params.clone(),
        e.bruit.params.clone(),
        e.barre.cases.clone(),
    );
    assert!(!e.gamme_vers_degrade());
    assert!(e.message.contains("la rangée est vide"), "{}", e.message);
    assert!(!e.gamme_vers_bruit());
    assert!(!e.gamme_vers_barre());
    assert_eq!(
        (
            e.degrade.params.clone(),
            e.bruit.params.clone(),
            e.barre.cases.clone()
        ),
        avant
    );
}

#[test]
fn la_rangee_entre_dans_la_barre_et_le_premier_en_main() {
    let mut e = etat_avec(les_gris());
    let douze: Vec<String> = (0..12)
        .map(|k| cle(&format!("gris_{:03}", k * 20)))
        .collect();
    e.gamme = Gamme::repartie(&douze, 12, Filtres::default());
    assert!(e.gamme_vers_barre());
    assert_eq!(e.barre.cases[0], douze[0]);
    assert_eq!(e.barre.cases[8], douze[11]);
    assert_eq!(
        (e.barre.active, e.bloc_tirage.clone()),
        (0, douze[0].clone())
    );
    assert!(e.message.contains("9 des 12"), "{}", e.message);
    // La case active retient le bloc en main : il ne revient pas en arrière.
    e.retenir_en_main();
    assert_eq!(e.barre.cases[0], douze[0]);
    // Moins de neuf : les cases d'après ne bougent pas.
    let neuvieme = e.barre.cases[8].clone();
    e.gamme = Gamme::repartie(&douze[..3], 3, Filtres::default());
    assert!(e.gamme_vers_barre());
    assert_eq!(&e.barre.cases[..3], &douze[..3]);
    assert_eq!(e.barre.cases[8], neuvieme);
    assert!(e.message.contains("touches 1 à 3"), "{}", e.message);
}

#[test]
fn la_rangee_reprend_les_blocs_d_un_peintre() {
    let mut e = etat_avec(les_gris());
    // La rangée garde SON nombre de cases, et ses filtres.
    e.redimensionner_gamme(10);
    let filtres = Filtres {
        cube: false,
        opaque: true,
        une_texture: true,
    };
    e.gamme.filtres = filtres;
    assert!(e.gamme_depuis_degrade());
    assert_eq!(e.gamme.cases.len(), 10);
    assert_eq!(e.gamme.filtres, filtres);
    let Some(Valeur::Melange(v)) = e.degrade.params.get("blocs").cloned() else {
        panic!()
    };
    let p = places(&e.gamme);
    assert_eq!(p.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 3, 6, 9]);
    assert_eq!(
        p.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>(),
        v.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>()
    );
    // Le bruit : l'ordre de ses blocs, sans leurs parts.
    assert!(e.gamme_depuis_bruit());
    let Some(Valeur::Melange(v)) = e.bruit.params.get("blocs").cloned() else {
        panic!()
    };
    assert_eq!(e.gamme.epinglees().len(), v.len());
    // Un peintre sans bloc : rien ne change, et le message le dit.
    let avant = e.gamme.clone();
    e.degrade.params.poser("blocs", Valeur::Melange(Vec::new()));
    assert!(!e.gamme_depuis_degrade());
    assert_eq!(e.gamme, avant);
    assert!(e.message.contains("aucun bloc"), "{}", e.message);
}
