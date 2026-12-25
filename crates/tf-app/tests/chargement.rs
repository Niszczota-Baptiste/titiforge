//! **La jonction entre le fil de chargement et la scène.**
//!
//! Chacune des deux moitiés est juste de son côté : le fil rend des sections,
//! la scène sait mailler. Ça ne dit rien de leur raccord, et c'est là que les
//! fautes se paient — la fusion des tables d'états, le retrait de ce qui
//! n'existe plus, la marge du remaillage. Ce dépôt a déjà payé deux fois « une
//! jonction que personne n'écrit est une jonction que chaque hôte réécrira ».
//!
//! La propriété porteuse est celle du dépôt : *toute stratégie rapide se
//! compare au résultat de la stratégie lente*. Charger cellule par cellule
//! doit donner exactement la scène qu'un chargement d'un bloc donne.

mod commun;

use std::time::{Duration, Instant};

use commun::{canon, codex, montre, montre_modeles, semer, semer_build, streamer, Jetable};
use tf_app::chargeur::{Chargeur, Reponse};
use tf_app::scene::{Arrivee, Ouvert};
use tf_world::coords::BlockPos;
use tf_world::demande::{par_region, voulues};
use tf_world::Niveau;

const EST: [f32; 3] = [1.0, 0.0, 0.0];
const HAUTEUR: (i32, i32) = (-64, 319);

/// **Charger cellule par cellule donne la MÊME scène qu'un chargement d'un
/// bloc.**
///
/// Le monde semé n'occupe que les chunks 0..7 de la région (0, 0) : les
/// cellules du disque qui tombent au-delà sont vides et n'ajoutent rien. Les
/// deux chemins couvrent donc exactement le même contenu, et la comparaison a
/// un sens.
///
/// Les deux `Ouvert` lisent la même SOURCE et personne n'édite : contrairement
/// au piège du témoin qui voyait le monde d'avant, il n'y a rien ici qui
/// puisse diverger entre les deux copies de travail.
#[test]
fn charger_cellule_par_cellule_donne_la_meme_scene() {
    let j = Jetable::neuf("codex");
    let pack = codex(j.chemin(), &[]);
    let m = Jetable::neuf("monde");
    semer(m.chemin(), 1, 8);

    // Le TÉMOIN : les 64 chunks d'un coup.
    let temoin = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 7, 7]).expect("témoin");
    assert!(
        temoin.monde.quads > 0,
        "le témoin doit porter de la géométrie"
    );

    // Le chemin streamé : on part d'UN chunk, le reste arrive par le fil.
    let mut o = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 0, 0]).expect("monde ouvert");
    let mut c = Chargeur::lancer(o.staging.clone().unwrap(), tf_world::Dimension::Overworld);

    // Un œil au milieu des 8 × 8 chunks, un disque qui les couvre tous.
    let lots = par_region(&voulues(
        BlockPos::new(56, 64, 56),
        EST,
        8,
        Niveau::Chunk,
        HAUTEUR,
    ));
    let n: usize = lots.iter().map(|l| l.cellules.len()).sum();
    c.demander(lots);
    assert_eq!(
        streamer(&mut o, &mut c, n),
        n,
        "toutes les cellules doivent arriver"
    );
    assert_eq!(
        o.rechargements, 0,
        "streamer ne doit JAMAIS recharger la zone"
    );

    let mut mots = Vec::new();
    let ct = canon(&temoin, &mut mots);
    let attendu = montre(&temoin, &ct);
    let cs = canon(&o, &mut mots);
    let obtenu = montre(&o, &cs);

    assert_eq!(
        obtenu.len(),
        attendu.len(),
        "pas le même nombre de quads : {} streamés contre {} d'un bloc",
        obtenu.len(),
        attendu.len()
    );
    if let Some(k) = (0..obtenu.len()).find(|&k| obtenu[k] != attendu[k]) {
        panic!(
            "quad {k} sur {} : streamé {:?} contre d'un bloc {:?}",
            obtenu.len(),
            obtenu[k],
            attendu[k]
        );
    }
    assert_eq!(
        o.monde.poses, temoin.monde.poses,
        "pas le même nombre de poses de blocs-modèles"
    );
    // Et ce que la passe de MODÈLES dessine, face par face : c'est là que les
    // arrivées remplissent des places et laissent des trous.
    assert!(
        montre_modeles(&o, &cs) == montre_modeles(&temoin, &ct),
        "les faces de modèles dessinées diffèrent d'un chargement d'un bloc"
    );
    println!(
        "streamé en {n} cellules : {} quads, identiques au chargement d'un bloc",
        o.monde.quads
    );
    c.arreter();
}

/// La même chose sur du BÂTI, où le maillage porte vraiment quelque chose.
///
/// `Terrain` se maille en presque rien — une section homogène rend six quads —
/// donc un test qui n'emploie que lui pourrait passer en ne posant presque
/// rien. C'est la leçon du codex qui ne couvrait pas `minefield:*` : une
/// fixture qui ne mesure pas ce qu'elle prétend mesurer est un test vert qui
/// ne dit rien.
#[test]
fn le_streaming_tient_aussi_sur_du_bati() {
    let j = Jetable::neuf("codex");
    let pack = codex(j.chemin(), &[]);
    let m = Jetable::neuf("monde");
    semer_build(m.chemin(), 8);

    let temoin = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 7, 7]).expect("témoin");
    assert!(
        temoin.monde.quads > 10_000,
        "la prémisse : du bâti doit porter beaucoup de quads, pas {}",
        temoin.monde.quads
    );
    assert!(temoin.monde.poses > 0, "et des blocs-modèles");

    let mut o = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 0, 0]).expect("monde ouvert");
    let mut c = Chargeur::lancer(o.staging.clone().unwrap(), tf_world::Dimension::Overworld);
    let lots = par_region(&voulues(
        BlockPos::new(56, 64, 56),
        EST,
        8,
        Niveau::Chunk,
        HAUTEUR,
    ));
    let n: usize = lots.iter().map(|l| l.cellules.len()).sum();
    c.demander(lots);
    assert_eq!(streamer(&mut o, &mut c, n), n);
    assert_eq!(o.rechargements, 0);

    let mut mots = Vec::new();
    let ct = canon(&temoin, &mut mots);
    let attendu = montre(&temoin, &ct);
    let cs = canon(&o, &mut mots);
    let obtenu = montre(&o, &cs);
    assert_eq!(obtenu.len(), attendu.len(), "pas le même nombre de quads");
    assert_eq!(
        obtenu, attendu,
        "le bâti streamé diffère du bâti chargé d'un bloc"
    );
    assert_eq!(o.monde.poses, temoin.monde.poses);
    let (a, b) = (montre_modeles(&o, &cs), montre_modeles(&temoin, &ct));
    assert!(
        !b.is_empty(),
        "la prémisse : du bâti porte des faces de modèles"
    );
    assert_eq!(
        a.len(),
        b.len(),
        "pas le même nombre de faces de modèles dessinées"
    );
    assert!(
        a == b,
        "les faces de modèles dessinées diffèrent d'un chargement d'un bloc"
    );
    println!(
        "bâti streamé : {} quads et {} poses, identiques",
        o.monde.quads, o.monde.poses
    );
    c.arreter();
}

/// **Ce qu'intégrer coûte, une cellule à la fois contre par LOT.**
///
/// Le remplacement de tranches recopie les deux arènes : son coût est en
/// O(scène), pas en O(cellules intégrées). Une par une, c'est donc cette
/// recopie qu'on paie N fois. Le test IMPRIME les deux, parce qu'un seuil
/// absolu dépendrait de la machine, et vérifie ce qui ne dépend de rien :
/// qu'aucun rechargement ne s'y glisse.
#[test]
fn integrer_par_lot_amortit_la_recopie_des_arenes() {
    let j = Jetable::neuf("codex");
    let pack = codex(j.chemin(), &[]);
    let m = Jetable::neuf("monde");
    semer_build(m.chemin(), 16);

    let mut o = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 0, 0]).expect("monde ouvert");
    let mut c = Chargeur::lancer(o.staging.clone().unwrap(), tf_world::Dimension::Overworld);
    let lots = par_region(&voulues(
        BlockPos::new(128, 64, 128),
        EST,
        8,
        Niveau::Chunk,
        HAUTEUR,
    ));
    let n: usize = lots.iter().map(|l| l.cellules.len()).sum();
    c.demander(lots);

    // `budget` = combien de cellules l'hôte prend dans une image.
    let mesurer = |o: &mut Ouvert, c: &mut Chargeur, budget: usize| -> (f64, usize) {
        let mut total = 0.0;
        let mut faites = 0;
        let debut = Instant::now();
        while faites < n && debut.elapsed() < Duration::from_secs(120) {
            let lot = c.recevoir(budget);
            if lot.is_empty() {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            let arrivees: Vec<Arrivee> = lot
                .into_iter()
                .filter_map(|r| match r {
                    Reponse::Prete {
                        cellule,
                        sections,
                        interner,
                    } => Some(Arrivee {
                        cellule,
                        sections,
                        interner,
                    }),
                    Reponse::Echec(_) => None,
                })
                .collect();
            faites += arrivees.len();
            let t = Instant::now();
            o.integrer(arrivees).expect("intégration");
            // Le coût d'une intégration COMPLÈTE, maillage et arènes compris :
            // c'est lui que le lot amortit, qu'il se fasse sur ce fil ou non.
            o.attendre_maillage().expect("maillage");
            total += t.elapsed().as_secs_f64() * 1e3;
        }
        (total, faites)
    };

    let (une_a_une, faites) = mesurer(&mut o, &mut c, 1);
    assert_eq!(faites, n);
    assert_eq!(
        o.rechargements, 0,
        "une cellule intégrée ne doit jamais recharger la zone"
    );
    let quads = o.monde.quads;
    c.arreter();

    // Le même chargement, mais par lots — ce que l'hôte fera.
    let mut o2 = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 0, 0]).expect("second monde");
    let mut c2 = Chargeur::lancer(o2.staging.clone().unwrap(), tf_world::Dimension::Overworld);
    c2.demander(par_region(&voulues(
        BlockPos::new(128, 64, 128),
        EST,
        8,
        Niveau::Chunk,
        HAUTEUR,
    )));
    let (par_lot, faites2) = mesurer(&mut o2, &mut c2, 0);
    assert_eq!(faites2, n);
    assert_eq!(o2.rechargements, 0);
    assert_eq!(
        o2.monde.quads, quads,
        "le lot et l'unité doivent donner la même scène"
    );
    println!(
        "intégrer {n} cellules ({quads} quads) : une par une {une_a_une:.0} ms, \
         par lot {par_lot:.0} ms — × {:.1}",
        une_a_une / par_lot.max(1e-6)
    );
    c2.arreter();
}

/// **Une cellule qui revient VIDE efface ce qu'elle portait.**
///
/// C'est ce que le retrait achète, et aucun autre test ne pouvait le dire :
/// tous chargent chaque cellule une seule fois, et `Grille::poser` remplace
/// l'adresse qu'on lui donne. Le cas se produit dès qu'une cellule est
/// évincée puis rechargée alors que son contenu a changé — c'est-à-dire tout
/// le temps, quand la résidence pilotera la caméra. Sans le retrait, les
/// blocs effacés resteraient à l'écran.
///
/// Mesuré par mutation : sans ce test, retirer le retrait passait au vert.
#[test]
fn une_cellule_qui_revient_vide_efface_ce_qu_elle_portait() {
    let j = Jetable::neuf("codex");
    let pack = codex(j.chemin(), &[]);
    let m = Jetable::neuf("monde");
    semer(m.chemin(), 1, 4);

    let mut o = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 0, 0]).expect("monde ouvert");
    let mut c = Chargeur::lancer(o.staging.clone().unwrap(), tf_world::Dimension::Overworld);
    let lots = par_region(&voulues(
        BlockPos::new(24, 64, 24),
        EST,
        2,
        Niveau::Chunk,
        HAUTEUR,
    ));
    let n: usize = lots.iter().map(|l| l.cellules.len()).sum();
    // On garde les cellules pour pouvoir en REDEMANDER une.
    let cellules: Vec<tf_world::Cellule> = lots
        .iter()
        .flat_map(|l| l.cellules.iter().map(|v| v.cellule.clone()))
        .collect();
    c.demander(lots);
    assert_eq!(streamer(&mut o, &mut c, n), n);
    // Ce que la scène DESSINE encore depuis la cellule (1, 1) : les quads dont
    // l'origine de section est dans son chunk.
    let dans_la_cellule = |o: &Ouvert| {
        let org = o.monde.arene.origines();
        let chunk = 16.0 * tf_render::SEIZIEMES_PAR_BLOC;
        o.monde
            .arene
            .visibles()
            .filter(|i| {
                let p = org[i.section as usize].position;
                p[0] == chunk && p[2] == chunk
            })
            .count()
    };
    let avant = dans_la_cellule(&o);
    assert!(avant > 0, "la prémisse : la cellule dessine quelque chose");
    let plein = o.monde.quads;
    c.arreter();

    // La cellule du milieu revient SANS contenu, comme si la save ne portait
    // plus rien là — ou comme si on l'avait évincée et que le monde avait
    // changé.
    let cible = cellules
        .iter()
        .find(|c| c.x == 1 && c.z == 1)
        .expect("une cellule au milieu")
        .clone();
    o.integrer(vec![Arrivee {
        cellule: cible,
        sections: Vec::new(),
        interner: tf_anvil::Interner::new(),
    }])
    .expect("intégration du vide");
    o.attendre_maillage().expect("maillage");

    assert_eq!(
        dans_la_cellule(&o),
        0,
        "la cellule vidée dessine encore {} de ses {avant} quads",
        dans_la_cellule(&o)
    );
    // Le TOTAL, lui, peut monter : un trou au milieu du terrain découvre les
    // parois de ses quatre voisines. Ce test exigeait qu'il baisse — il
    // baissait parce qu'une cellule vide se lisait comme un bloc plein
    // (l'état n° 0 de la table, du deepslate), et c'était le défaut.
    assert!(
        o.monde.quads > plein - avant,
        "les voisines montrent leurs parois dans le trou : {} quads, {plein} avant",
        o.monde.quads
    );
    assert_eq!(o.rechargements, 0);
    println!("cellule vidée : {plein} quads → {}", o.monde.quads);
}

/// **L'emprise du lasso couvre tout ce qui est plein**, et pas davantage
/// qu'une section de marge. Trop petite, le lasso raterait ce qui dépasse —
/// en silence, puisqu'il ne lirait jamais la case ; trop grande, elle ne
/// borne plus rien. Et le prédicat du lasso laisse passer l'herbe, que
/// `non_solides` reprend.
#[test]
fn l_emprise_du_lasso_couvre_tout_ce_qui_est_plein() {
    let j = Jetable::neuf("codex");
    let pack = codex(j.chemin(), &[]);
    let m = Jetable::neuf("monde");
    semer_build(m.chemin(), 2);
    let o = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 1, 1]).expect("monde ouvert");
    let (min, max) = o.monde.emprise_pleine().expect("du bâti");
    for k in 0..3 {
        assert_eq!(min[k].rem_euclid(16), 0, "par sections");
        assert_eq!(max[k].rem_euclid(16), 0, "par sections");
    }
    let plein = o.monde.plein(true);
    let solide = o.monde.solide();
    let (mut pleines, mut au_bord) = (0usize, [false; 6]);
    for y in HAUTEUR.0..=HAUTEUR.1 {
        for z in -4..36 {
            for x in -4..36 {
                let c = [x, y, z];
                if !solide(c) {
                    assert!(!plein(c), "{c:?} : de l'air n'est jamais plein");
                    continue;
                }
                pleines += 1;
                for k in 0..3 {
                    assert!(
                        (min[k]..max[k]).contains(&c[k]),
                        "{c:?} est plein et hors de l'emprise {min:?}..{max:?}"
                    );
                    au_bord[2 * k] |= c[k] < min[k] + 16;
                    au_bord[2 * k + 1] |= c[k] >= max[k] - 16;
                }
            }
        }
    }
    assert!(pleines > 1000, "{pleines}");
    assert!(
        au_bord.iter().all(|&b| b),
        "chaque face de l'emprise touche du plein à moins d'une section : {au_bord:?}"
    );
}

/// **La mémoire d'une section ne change rien à ce qu'on lit.** La visée et
/// le lasso gardent la dernière section lue : une même fermeture qui
/// parcourt les cases dans un ordre MÉLANGÉ — un saut de section presque à
/// chaque pas — doit rendre, case par case, ce qu'une fermeture neuve rend.
/// Et une case 4 096 blocs au-dessus d'un mur n'est pas un mur : une hauteur
/// de section tient sur un `i8`, et la conversion s'enroulait — la visée
/// s'arrêtait sur un mur fantôme, la pipette y lisait le vrai.
#[test]
fn la_memoire_d_une_section_ne_change_rien_a_ce_qu_on_lit() {
    let j = Jetable::neuf("codex");
    let pack = codex(j.chemin(), &[]);
    let m = Jetable::neuf("monde");
    semer_build(m.chemin(), 2);
    let o = Ouvert::ouvrir(&pack, Some(m.texte()), [0, 0, 1, 1]).expect("monde ouvert");
    // Une boîte à cheval sur des frontières de section dans les trois axes.
    let mut cases = Vec::new();
    for y in HAUTEUR.0..=HAUTEUR.1 {
        for z in 10..22 {
            for x in 10..22 {
                cases.push([x, y, z]);
            }
        }
    }
    // Mélangées par une graine fixe : l'ordre de lecture n'est jamais
    // celui des sections.
    let mut g: u64 = 0x9e37_79b9_7f4a_7c15;
    for i in (1..cases.len()).rev() {
        g = g
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        cases.swap(i, (g >> 33) as usize % (i + 1));
    }
    let solide = o.monde.solide();
    let plein = o.monde.plein(false);
    let (mut pleines, mut sauts) = (0usize, 0usize);
    let mut avant = None;
    for &c in &cases {
        assert_eq!(solide(c), (o.monde.solide())(c), "{c:?}");
        assert_eq!(plein(c), (o.monde.plein(false))(c), "{c:?}");
        pleines += usize::from(solide(c));
        let s = (
            c[0].div_euclid(16),
            c[1].div_euclid(16),
            c[2].div_euclid(16),
        );
        sauts += usize::from(avant.is_some_and(|a| a != s));
        avant = Some(s);
    }
    assert!(
        pleines > 100 && pleines < cases.len(),
        "témoin : du plein et du vide, {pleines} sur {}",
        cases.len()
    );
    assert!(sauts * 2 > cases.len(), "témoin : {sauts} sauts de section");

    // L'enroulement, sur DEUX mondes. Sur le bâti, l'état 0 de la table est
    // de l'air : une case hors adresse lue comme l'identifiant 0 au lieu
    // d'`ABSENT` ne s'y distinguerait de rien. Sur le terrain, comme sur une
    // vraie save, l'état 0 est la roche du fond.
    let t = Jetable::neuf("terrain");
    semer(t.chemin(), 1, 2);
    let terrain = Ouvert::ouvrir(&pack, Some(t.texte()), [0, 0, 1, 1]).expect("terrain ouvert");
    let premier = terrain.monde.etats().next().map(str::to_owned);
    assert!(
        premier.as_deref().is_some_and(|e| e != "minecraft:air"),
        "témoin : l'état 0 du terrain est {premier:?}"
    );
    for monde in [&o.monde, &terrain.monde] {
        let (solide, plein) = (monde.solide(), monde.plein(false));
        let mur = *cases
            .iter()
            .find(|&&c| plein(c))
            .expect("témoin : un bloc qui occupe sa case");
        for dy in [4096, -4096, 8192, -8192] {
            let fantome = [mur[0], mur[1] + dy, mur[2]];
            assert!(!solide(fantome), "la visée s'arrête en {fantome:?}");
            assert!(!plein(fantome), "le lasso prend {fantome:?}");
            assert_eq!(
                monde.etat_en(fantome[0], fantome[1], fantome[2]),
                "minecraft:air",
                "la pipette lit {fantome:?}"
            );
        }
    }
}
