//! **Tourner sur place** — Ctrl+R et Ctrl+M dans la coque.
//!
//! Trois choses à tenir, et chacune se casse sans bruit : la boîte tourne
//! autour de son CENTRE (et deux gestes inverses la ramènent au bloc près),
//! chaque bloc arrive sur la case que la formule des extraits lui donne, et
//! une passe qui refuse ne laisse rien derrière elle.
//!
//! Le monde se compare par NOMS, jamais par identifiants : chaque lecture a
//! son interner, et deux numérotations ne se comparent pas.

use std::collections::{BTreeMap, BTreeSet};

use tf_anvil::Interner;
use tf_bench::mobiles::{region_entites, Occupant, DV_1_18_2};
use tf_bench::{region, region_en, Terrain};
use tf_blocks::transfo::TOUTES;
use tf_blocks::Transfo;
use tf_ops::catalogue::{construire, Erreur as Refus, Params, Valeur};
use tf_ops::edition::{appliquer, copier, rejouer, Erreur, Sens};
use tf_ops::executer::{executer, CompteRendu, Options};
use tf_ops::pivot::{boite_apres, case_apres, cases_apres};
use tf_ops::plan::Plan;
use tf_ops::{Ensemble, Forme, Masque, Motif, TransfoBoite};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::journal::Journal;
use tf_world::source::{Dimension, Folder, MemorySource, Panne};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };
const R1: RegionPos = RegionPos { x: 1, z: 0 };
type St = Staging<MemorySource, MemorySource>;

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

fn cases(b: &BBox) -> Vec<BlockPos> {
    let mut v = Vec::new();
    for y in b.min.y..=b.max.y {
        for z in b.min.z..=b.max.z {
            for x in b.min.x..=b.max.x {
                v.push(BlockPos::new(x, y, z));
            }
        }
    }
    v
}

/// Des boîtes de toutes les parités, de part et d'autre de zéro.
fn boites() -> Vec<BBox> {
    vec![
        boite((0, 0, 0), (0, 0, 0)),
        boite((0, -5, 0), (2, 3, 6)),        // 3 × 7 : écart pair
        boite((10, 0, -4), (13, 0, 1)),      // 4 × 6 : écart pair
        boite((-7, 60, -3), (-3, 62, 0)),    // 5 × 4 : écart IMPAIR, négatif
        boite((100, 0, 100), (100, 0, 109)), // 1 × 10 : écart impair
        boite((-1, 0, -1), (0, 0, 1)),       // 2 × 3, à cheval sur zéro
    ]
}

// ── la géométrie, pure ──────────────────────────────────────────────────────

/// **Quatre quarts de tour ramènent la boîte EXACTEMENT.** Une division
/// plancher la ferait glisser d'un bloc à chaque paire d'écart impair : une
/// tour tournée quatre fois aurait voyagé.
#[test]
fn quatre_quarts_de_tour_ramenent_la_boite_exactement() {
    for b in boites() {
        let mut c = b;
        for _ in 0..4 {
            c = boite_apres(&c, Transfo::Rot90).unwrap();
        }
        assert_eq!(c, b);
    }
}

#[test]
fn un_geste_puis_son_inverse_ramenent_la_boite() {
    for b in boites() {
        for t in TOUTES {
            let c = boite_apres(&boite_apres(&b, t).unwrap(), t.inverse()).unwrap();
            assert_eq!(c, b, "{t:?} sur {b:?}");
        }
    }
}

/// La boîte d'arrivée a la taille de l'extrait tourné, garde sa hauteur, et
/// son centre au demi-bloc près — le demi-bloc qu'un écart impair impose.
#[test]
fn la_boite_tourne_autour_de_son_centre() {
    for b in boites() {
        for t in TOUTES {
            let c = boite_apres(&b, t).unwrap();
            let (sx, sy, sz) = b.size();
            let (nx, ny, nz) = c.size();
            assert_eq!([nx, ny, nz], t.taille_apres([sx, sy, sz]), "{t:?}");
            assert_eq!((c.min.y, c.max.y), (b.min.y, b.max.y));
            // Deux fois le centre : min + max, pour rester entier.
            let dx = (c.min.x + c.max.x) - (b.min.x + b.max.x);
            let dz = (c.min.z + c.max.z) - (b.min.z + b.max.z);
            assert!(dx.abs() <= 1 && dz.abs() <= 1, "{t:?} {b:?} → {c:?}");
            if (sx as i32 - sz as i32) % 2 == 0 {
                assert_eq!((dx, dz), (0, 0), "écart pair : centre exact");
            }
        }
    }
}

/// Chaque case arrive DANS la boîte d'arrivée, et deux cases jamais au même
/// endroit : la rotation d'un build ne perd pas de bloc.
#[test]
fn chaque_case_a_une_arrivee_a_elle() {
    for b in boites() {
        for t in TOUTES {
            let arrivee = boite_apres(&b, t).unwrap();
            let mut vues = BTreeSet::new();
            for c in cases(&b) {
                let a = case_apres(c, &b, t).unwrap();
                assert!(arrivee.contains(a), "{c:?} → {a:?} hors de {arrivee:?}");
                assert!(vues.insert(a), "{a:?} reçue deux fois");
            }
        }
    }
}

/// Le SENS : un quart de tour envoie l'est vers le sud (`Transfo`), donc le
/// coin nord-ouest d'une boîte vers son coin nord-EST.
#[test]
fn un_quart_de_tour_envoie_le_nord_ouest_au_nord_est() {
    let b = boite((0, 0, 0), (4, 0, 2)); // 5 de large, 3 de profondeur
    let c = boite_apres(&b, Transfo::Rot90).unwrap();
    assert_eq!(c, boite((1, 0, -1), (3, 0, 3)));
    assert_eq!(
        case_apres(b.min, &b, Transfo::Rot90),
        Some(BlockPos::new(3, 0, -1))
    );
    // Un miroir est-ouest échange l'ouest et l'est, rien d'autre.
    assert_eq!(
        case_apres(b.min, &b, Transfo::MiroirX),
        Some(BlockPos::new(4, 0, 0))
    );
}

#[test]
fn une_case_hors_de_la_selection_n_a_pas_d_arrivee() {
    let b = boite((0, 0, 0), (3, 0, 5));
    assert_eq!(case_apres(BlockPos::new(4, 0, 0), &b, Transfo::Rot90), None);
    assert_eq!(case_apres(BlockPos::new(0, 1, 0), &b, Transfo::Rot90), None);
}

/// **La sélection de la coque suit ce qu'elle contient** : les cases d'une
/// forme libre prennent l'arrivée de la formule, et le geste inverse les
/// ramène.
#[test]
fn les_cases_d_une_forme_suivent_la_formule() {
    let b = boite((10, 5, 20), (14, 6, 22));
    let mut e = Ensemble::new();
    for (x, y, z) in [
        (10, 5, 20),
        (11, 5, 20),
        (12, 5, 20),
        (10, 5, 21),
        (10, 6, 22),
        (14, 6, 22),
    ] {
        e.inserer(BlockPos::new(x, y, z));
    }
    let de = |e: &Ensemble| e.cases().collect::<BTreeSet<_>>();
    for t in TOUTES {
        let n = cases_apres(&e, &b, t).unwrap();
        let voulues: BTreeSet<_> = e.cases().map(|c| case_apres(c, &b, t).unwrap()).collect();
        assert_eq!(de(&n), voulues, "{t:?}");
        let retour = cases_apres(&n, &boite_apres(&b, t).unwrap(), t.inverse()).unwrap();
        assert_eq!(de(&retour), de(&e), "{t:?} puis son inverse");
    }
    // Une case hors de la boîte n'a pas d'arrivée : elle part.
    e.inserer(BlockPos::new(40, 5, 20));
    assert_eq!(cases_apres(&e, &b, Transfo::Rot90).unwrap().len(), 6);
}

/// Au bord des coordonnées, l'arrivée se REFUSE au lieu de s'enrouler à
/// l'autre bout du monde. Un miroir, qui ne bouge pas la boîte, passe.
#[test]
fn une_boite_au_bord_des_coordonnees_se_refuse() {
    let b = BBox::new(
        BlockPos::new(i32::MAX - 1, 0, 0),
        BlockPos::new(i32::MAX, 0, 9),
    );
    assert_eq!(boite_apres(&b, Transfo::Rot90), None);
    assert_eq!(boite_apres(&b, Transfo::MiroirX), Some(b));
}

// ── le moteur ───────────────────────────────────────────────────────────────

/// Deux régions CONTIGUËS de terrain, basses : x ∈ [0, 1024), y ∈ [−64, 0).
fn monde() -> St {
    let t = Terrain {
        side: 32,
        sections: 4,
        ..Terrain::default()
    };
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
    src.put_region(SURFACE, Folder::Region, R1, region_en(&t, 1, 0));
    Staging::new(src, MemorySource::new())
}

fn poser(st: &St, b: BBox, bloc: &str) {
    let mut i = Interner::new();
    let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(i.intern(bloc)));
    appliquer(st, &SURFACE, Folder::Region, &b, &plan, &i).unwrap();
}

/// Le monde d'une boîte, PAR NOMS.
fn noms(st: &St, b: &BBox) -> BTreeMap<BlockPos, String> {
    let mut i = Interner::new();
    let p = copier(st, &SURFACE, Folder::Region, b, &mut i).unwrap();
    cases(b)
        .into_iter()
        .zip(&p.blocs)
        .map(|(c, s)| (c, i.resolve(*s).unwrap().to_string()))
        .collect()
}

fn pivoter(st: &St, sel: &BBox, forme: Forme, t: Transfo) -> Result<CompteRendu, Erreur> {
    pivoter_avec(
        st,
        sel,
        &Options {
            forme,
            ..Options::default()
        },
        t,
    )
}

fn pivoter_avec(st: &St, sel: &BBox, o: &Options, t: Transfo) -> Result<CompteRendu, Erreur> {
    let mut i = Interner::new();
    let mut p = Params::new();
    p.poser("transformation", Valeur::Transformation(Some(t)));
    let travail = construire("pivoter", &p, &mut i).unwrap();
    executer(&travail, st, &SURFACE, Folder::Region, sel, &mut i, o)
}

/// **Ce qu'une rotation sur place doit rendre, calculé à part** : chaque
/// bloc plein de la source sur son arrivée ; ce qui reste de la source, de
/// l'air ; le reste de la boîte d'arrivée, intact — l'air de l'extrait n'y
/// écrase rien.
fn attendu(
    avant: &BTreeMap<BlockPos, String>,
    sel: &BBox,
    dedans: &dyn Fn(BlockPos) -> bool,
    t: Transfo,
) -> BTreeMap<BlockPos, String> {
    attendu_selon(avant, sel, dedans, t, false)
}

/// La même chose, et AVEC l'air : l'air de la forme écrase alors son
/// arrivée — l'air de la forme, jamais son dehors.
fn attendu_selon(
    avant: &BTreeMap<BlockPos, String>,
    sel: &BBox,
    dedans: &dyn Fn(BlockPos) -> bool,
    t: Transfo,
    avec_air: bool,
) -> BTreeMap<BlockPos, String> {
    let mut apres = avant.clone();
    for c in cases(sel).into_iter().filter(|&c| dedans(c)) {
        apres.insert(c, "minecraft:air".into());
    }
    for c in cases(sel).into_iter().filter(|&c| dedans(c)) {
        let s = &avant[&c];
        if avec_air || s != "minecraft:air" {
            apres.insert(case_apres(c, sel, t).unwrap(), s.clone());
        }
    }
    apres
}

/// L'union de la sélection et de son arrivée, plus un bloc tout autour :
/// rien ne doit bouger au-delà.
fn emprise(sel: &BBox, t: Transfo) -> BBox {
    let a = boite_apres(sel, t).unwrap();
    boite(
        (
            sel.min.x.min(a.min.x) - 1,
            sel.min.y - 1,
            sel.min.z.min(a.min.z) - 1,
        ),
        (
            sel.max.x.max(a.max.x) + 1,
            sel.max.y + 1,
            sel.max.z.max(a.max.z) + 1,
        ),
    )
}

/// **Chaque bloc sur son arrivée, pour chaque transformation**, sur une
/// boîte non carrée — l'arrivée déborde donc de la source, et l'air de
/// l'extrait doit y laisser le terrain en place.
#[test]
fn chaque_bloc_arrive_sur_sa_case() {
    let sel = boite((100, -60, 10), (102, -58, 16)); // 3 × 3 × 7
    for t in TOUTES {
        let st = monde();
        // Des repères qui ne se ressemblent pas, et une colonne d'AIR.
        poser(&st, BBox::single(sel.min), "minecraft:gold_block");
        poser(
            &st,
            BBox::single(BlockPos::new(102, -60, 16)),
            "minecraft:diamond_block",
        );
        poser(
            &st,
            BBox::single(BlockPos::new(101, -59, 12)),
            "minecraft:emerald_block",
        );
        poser(&st, boite((102, -60, 11), (102, -58, 11)), "minecraft:air");
        let zone = emprise(&sel, t);
        let avant = noms(&st, &zone);

        let cr = pivoter(&st, &sel, Forme::Boite, t).unwrap();
        assert_eq!(cr.extrait, Some([3, 3, 7]));
        assert!(
            cr.sans_regle,
            "aucune règle fournie : l'hôte doit le savoir"
        );
        assert_eq!(
            noms(&st, &zone),
            attendu(&avant, &sel, &|_| true, t),
            "{t:?}"
        );
    }
}

/// **Un seul Ctrl+Z défait la rotation entière** — effacer, reposer, et
/// leurs chunks communs se défont dans le bon ordre.
#[test]
fn annuler_rend_le_monde_d_avant_et_refaire_celui_d_apres() {
    let st = monde();
    let sel = boite((100, -60, 10), (102, -58, 16));
    poser(&st, BBox::single(sel.min), "minecraft:gold_block");
    let zone = emprise(&sel, Transfo::Rot90);
    let avant = noms(&st, &zone);
    let cr = pivoter(&st, &sel, Forme::Boite, Transfo::Rot90).unwrap();
    let apres = noms(&st, &zone);
    assert_ne!(apres, avant);

    let mut journal = Journal::new();
    cr.rapport
        .journaliser(&mut journal, "Tourner", "pivoter", Vec::new(), 0)
        .unwrap();
    let (e, _) = journal.annuler().unwrap();
    rejouer(&st, e, Sens::Annuler).unwrap();
    assert_eq!(noms(&st, &zone), avant);
    let (e, _) = journal.refaire().unwrap();
    rejouer(&st, e, Sens::Refaire).unwrap();
    assert_eq!(noms(&st, &zone), apres);
}

/// **Tourner un lasso ne tourne que lui.** Le terrain de la boîte qui n'est
/// pas dans la forme n'est ni effacé ni écrasé — ni à la source, ni à
/// l'arrivée.
#[test]
fn une_forme_libre_tourne_pour_ce_qu_elle_est() {
    let st = monde();
    let sel = boite((200, -60, 30), (204, -58, 32)); // 5 × 3 × 3
    let mut e = Ensemble::new();
    for (x, y, z) in [
        (200, -60, 30),
        (201, -60, 30),
        (202, -60, 30),
        (200, -59, 30),
    ] {
        e.inserer(BlockPos::new(x, y, z));
    }
    poser(
        &st,
        boite((200, -60, 30), (202, -60, 30)),
        "minecraft:bricks",
    );
    poser(
        &st,
        BBox::single(BlockPos::new(200, -59, 30)),
        "minecraft:gold_block",
    );
    let forme = Forme::cases(e.clone());
    let zone = emprise(&sel, Transfo::Rot90);
    let avant = noms(&st, &zone);

    pivoter(&st, &sel, forme, Transfo::Rot90).unwrap();
    assert_eq!(
        noms(&st, &zone),
        attendu(&avant, &sel, &|c| e.contient(c), Transfo::Rot90)
    );
}

/// **Avec l'air, un lasso tourné écrase son arrivée — et SEULEMENT elle.**
/// L'air de la forme s'écrit là où elle arrive ; son dehors voyage sous un
/// marqueur que la pose saute, et qu'aucun fichier ne doit recevoir — ni à
/// l'effacement, ni à la pose. Une règle qui connaît TOUT est fournie : le
/// marqueur n'est pas un état qu'elle ignore, et ne doit pas apparaître
/// parmi les intacts.
#[test]
fn un_lasso_avec_son_air_n_ecrase_que_son_arrivee() {
    let st = monde();
    let sel = boite((200, -60, 30), (204, -58, 32)); // 5 × 3 × 3
    let mut e = Ensemble::new();
    for (x, y, z) in [
        (200, -60, 30),
        (201, -60, 30),
        (202, -60, 30),
        (200, -59, 30),
        // Une case VIDE de la forme : c'est son air qui doit voyager.
        (201, -59, 30),
    ] {
        e.inserer(BlockPos::new(x, y, z));
    }
    poser(
        &st,
        boite((200, -60, 30), (202, -60, 30)),
        "minecraft:bricks",
    );
    poser(
        &st,
        BBox::single(BlockPos::new(200, -59, 30)),
        "minecraft:gold_block",
    );
    poser(
        &st,
        BBox::single(BlockPos::new(201, -59, 30)),
        "minecraft:air",
    );
    let t = Transfo::Rot90;
    let zone = emprise(&sel, t);
    let avant = noms(&st, &zone);
    let dedans = |c: BlockPos| e.contient(c);
    let voulu = attendu_selon(&avant, &sel, &dedans, t, true);
    assert_ne!(
        voulu,
        attendu_selon(&avant, &sel, &dedans, t, false),
        "l'air de la forme doit tomber sur du plein, sinon le test ne prouve rien"
    );

    let identite = |cle: &str, _: Transfo| Some(cle.to_string());
    let o = Options {
        forme: Forme::cases(e.clone()),
        avec_air: true,
        regle: Some(&identite),
        ..Options::default()
    };
    let cr = pivoter_avec(&st, &sel, &o, t).unwrap();
    assert_eq!(noms(&st, &zone), voulu);
    assert!(!cr.sans_regle);
    assert!(cr.intacts.is_empty(), "{:?}", cr.intacts);
}

/// **Compter, c'est compter les DEUX passes** — ce que l'effacement change à
/// la source, puis ce que la pose change à l'arrivée, comme le `//move`.
/// Calculé à part, case par case, sur un monde où les deux sont non nuls.
#[test]
fn compter_compte_l_effacement_et_la_pose() {
    let st = monde();
    let sel = boite((100, -60, 10), (102, -58, 16)); // 3 × 3 × 7
    poser(&st, BBox::single(sel.min), "minecraft:gold_block");
    poser(&st, boite((102, -60, 11), (102, -58, 11)), "minecraft:air");
    let t = Transfo::Rot90;
    let avant = noms(&st, &emprise(&sel, t));
    let air = "minecraft:air";
    let source = cases(&sel);
    let efface = source.iter().filter(|c| avant[c] != air).count();
    let mut vide = avant.clone();
    for c in &source {
        vide.insert(*c, air.into());
    }
    let pose = source
        .iter()
        .filter(|c| avant[c] != air && vide[&case_apres(**c, &sel, t).unwrap()] != avant[c])
        .count();
    assert!(efface > 0 && pose > 0, "les deux passes doivent écrire");

    let o = Options {
        compter: true,
        ..Options::default()
    };
    let cr = pivoter_avec(&st, &sel, &o, t).unwrap();
    assert_eq!(cr.rapport.blocs, Some((efface + pose) as u64));
    let sans = pivoter(&st, &sel, Forme::Boite, t).unwrap();
    assert_eq!(sans.rapport.blocs, None, "compter n'est pas rendu d'office");
}

/// **Les coffres suivent leur case** : un quart de tour sur un chunk peuplé
/// laisse chaque block entity sur la case où son bloc est arrivé.
#[test]
fn les_coffres_suivent_leur_case() {
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::peuplee(3)));
    let st: St = Staging::new(src, MemorySource::new());
    let sel = boite((0, -64, 0), (15, 127, 15));
    let mut i = Interner::new();
    let avant = copier(&st, &SURFACE, Folder::Region, &sel, &mut i).unwrap();
    assert_eq!(avant.entites.len(), 3);

    let cr = pivoter(&st, &sel, Forme::Boite, Transfo::Rot90).unwrap();
    assert_eq!(cr.entites_copiees, 3);
    let apres = copier(&st, &SURFACE, Folder::Region, &sel, &mut i).unwrap();
    let ou =
        |p: &tf_ops::Presse| -> BTreeSet<[i32; 3]> { p.entites.iter().map(|e| e.case).collect() };
    let voulues: BTreeSet<[i32; 3]> = avant
        .entites
        .iter()
        .map(|e| Transfo::Rot90.point_apres(e.case, avant.taille))
        .collect();
    assert_eq!(ou(&apres), voulues);
}

/// Avec une règle, les états tournent ; sans elle, ils restent et le compte
/// rendu le dit.
#[test]
fn une_regle_tourne_les_etats() {
    let st = monde();
    let sel = boite((300, -60, 40), (302, -60, 44));
    poser(
        &st,
        BBox::single(sel.min),
        "minecraft:oak_stairs|facing=east",
    );
    let regle = |cle: &str, t: Transfo| -> Option<String> {
        (cle == "minecraft:oak_stairs|facing=east" && t == Transfo::Rot90)
            .then(|| "minecraft:oak_stairs|facing=south".to_string())
    };
    let mut i = Interner::new();
    let mut p = Params::new();
    p.poser(
        "transformation",
        Valeur::Transformation(Some(Transfo::Rot90)),
    );
    let travail = construire("pivoter", &p, &mut i).unwrap();
    let cr = executer(
        &travail,
        &st,
        &SURFACE,
        Folder::Region,
        &sel,
        &mut i,
        &Options {
            regle: Some(&regle),
            ..Options::default()
        },
    )
    .unwrap();
    assert!(!cr.sans_regle);
    let arrivee = case_apres(sel.min, &sel, Transfo::Rot90).unwrap();
    assert_eq!(
        noms(&st, &BBox::single(arrivee))[&arrivee],
        "minecraft:oak_stairs|facing=south"
    );
    // Le reste du terrain n'a pas de règle : il est intact, et NOMMÉ.
    assert!(!cr.intacts.is_empty());
}

/// « Aucune » transformation n'est pas une rotation : refusée à la
/// construction, plutôt qu'effacer et reposer pour rien.
#[test]
fn sans_transformation_rien_ne_se_construit() {
    let mut i = Interner::new();
    let mut p = Params::new();
    p.poser("transformation", Valeur::Transformation(None));
    assert!(matches!(
        construire("pivoter", &p, &mut i),
        Err(Refus::ParamManquant { .. })
    ));
}

// ── tout ou rien ────────────────────────────────────────────────────────────

/// **La pose refuse APRÈS l'effacement** : la source effacée est rendue. La
/// sélection est au bout de r.0.0 ; tournée, elle déborde dans r.1.0, qui
/// refuse.
#[test]
fn une_pose_qui_refuse_ne_perd_pas_le_build() {
    let st = monde();
    let sel = boite((509, -60, 10), (511, -58, 16)); // 3 × 7, arrivée 7 × 3
    assert!(boite_apres(&sel, Transfo::Rot90).unwrap().max.x >= 512);
    poser(&st, BBox::single(sel.min), "minecraft:gold_block");
    let zone = emprise(&sel, Transfo::Rot90);
    let avant = noms(&st, &zone);
    // La mise en place a déjà écrit r.0.0 : c'est CE qui doit rester.
    let touchees = st.touched();
    st.overlay().tomber_en_panne(Panne {
        region: Some(R1),
        ..Default::default()
    });
    let r = pivoter(&st, &sel, Forme::Boite, Transfo::Rot90);
    assert!(matches!(r, Err(Erreur::Source(_))), "{r:?}");
    st.overlay().tomber_en_panne(Panne::default());
    assert_eq!(noms(&st, &zone), avant, "la source effacée est restée");
    assert_eq!(st.touched(), touchees);
}

/// **Les entités refusent APRÈS les blocs** : effacement et pose sont
/// défaits tous les deux.
#[test]
fn des_entites_qui_refusent_ne_laissent_rien() {
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::petite()));
    src.put_region(
        SURFACE,
        Folder::Entities,
        ZERO,
        region_entites(
            0,
            0,
            &[(
                0,
                0,
                DV_1_18_2,
                vec![Occupant::nouveau(
                    "minecraft:armor_stand",
                    [5.5, 64.0, 5.5],
                    0.0,
                    [1, 2, 3, 4],
                )],
            )],
        ),
    );
    let st: St = Staging::new(src, MemorySource::new());
    let sel = boite((2, 60, 2), (6, 64, 6));
    poser(&st, BBox::single(sel.min), "minecraft:gold_block");
    let zone = emprise(&sel, Transfo::Rot90);
    let avant = noms(&st, &zone);
    let touchees = st.touched();
    st.overlay().tomber_en_panne(Panne {
        region: Some(ZERO),
        dossier: Some(Folder::Entities),
        ..Default::default()
    });
    let r = pivoter(&st, &sel, Forme::Boite, Transfo::Rot90);
    // L'échec vient bien de la passe des entités, pas des blocs.
    assert!(
        matches!(&r, Err(e @ Erreur::Source(_)) if e.to_string().contains("(Entities)")),
        "{r:?}"
    );
    st.overlay().tomber_en_panne(Panne::default());
    assert_eq!(noms(&st, &zone), avant);
    assert_eq!(st.touched(), touchees);
}

/// **Rien n'est effacé tant que tout ne peut pas arriver** : une arrivée qui
/// tombe dans un chunk jamais généré se refuse AVANT d'écrire.
#[test]
fn une_arrivee_dans_du_terrain_absent_se_refuse_avant_d_ecrire() {
    let t = Terrain {
        side: 32,
        sections: 4,
        ..Terrain::default()
    };
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
    let st: St = Staging::new(src, MemorySource::new());
    // Au bout de r.0.0, et r.1.0 n'existe pas.
    let sel = boite((509, -60, 10), (511, -58, 16));
    let r = pivoter(&st, &sel, Forme::Boite, Transfo::Rot90);
    assert!(matches!(r, Err(Erreur::TerrainAbsent { .. })), "{r:?}");
    assert!(st.touched().is_empty(), "{:?}", st.touched());
}
