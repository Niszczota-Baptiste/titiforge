//! **« Lisser en formes » dans la coque** : la fiche lit la famille dans les
//! règles du pack — par la règle du moteur —, refuse avant le clic ce que le
//! moteur refuserait, et le fil moteur passe le pack à l'opération.
//!
//! Un codex écrit à la volée : une pierre, sa dalle, ses escaliers — sans
//! forme verticale ni quart de bloc, que la fiche doit dire absents.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tf_anvil::Interner;
use tf_app::etat::{Etat, FamilleDeLissage};
use tf_app::moteur::{Commande, Moteur, Reponse};
use tf_app::regles::Regles;
use tf_bench::{region, Terrain};
use tf_ops::catalogue::Valeur;
use tf_ops::plan::Plan;
use tf_ops::{Forme, Masque, Motif};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::journal::Journal;
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

mod commun;
use commun::Jetable;

const SURFACE: Dimension = Dimension::Overworld;
type St = Staging<MemorySource, MemorySource>;

/// Le codex : `t:pierre`, `t:pierre_slab` (bas, haut, double) et
/// `t:pierre_stairs` droits dans les quatre directions.
fn table(dir: &Path) -> tf_blocks::Table {
    let ecrire = |chemin: &str, contenu: &str| {
        let p = dir.join(chemin);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, contenu).unwrap();
    };
    ecrire(
        "blockstates.json",
        r#"{
        "t:pierre": {"variants": {"": {"model": "t:block/pierre"}}},
        "t:pierre_slab": {"variants": {
            "type=bottom": {"model": "t:block/dalle"},
            "type=top": {"model": "t:block/dalle_haut"},
            "type=double": {"model": "t:block/pierre"}}},
        "t:pierre_stairs": {"variants": {
            "facing=east,half=bottom,shape=straight": {"model": "t:block/marche"},
            "facing=south,half=bottom,shape=straight": {"model": "t:block/marche", "y": 90},
            "facing=west,half=bottom,shape=straight": {"model": "t:block/marche", "y": 180},
            "facing=north,half=bottom,shape=straight": {"model": "t:block/marche", "y": 270}}}
        }"#,
    );
    let cube = |de: [i32; 3], a: [i32; 3]| {
        format!(
            r#"{{"from":[{},{},{}],"to":[{},{},{}],"faces":{{"up":{{"texture":"a"}}}}}}"#,
            de[0], de[1], de[2], a[0], a[1], a[2]
        )
    };
    let modele = |nom: &str, elements: &[String]| {
        ecrire(
            &format!("models/block_{nom}.json"),
            &format!(r#"{{"elements":[{}]}}"#, elements.join(",")),
        );
    };
    modele("pierre", &[cube([0, 0, 0], [16, 16, 16])]);
    modele("dalle", &[cube([0, 0, 0], [16, 8, 16])]);
    modele("dalle_haut", &[cube([0, 8, 0], [16, 16, 16])]);
    modele(
        "marche",
        &[cube([0, 0, 0], [16, 8, 16]), cube([8, 8, 0], [16, 16, 16])],
    );
    let (cat, _, _) = tf_assets::jeu::catalogue(dir.to_str().unwrap()).unwrap();
    tf_blocks::Table::deriver(&cat)
}

fn etat_lissage(r: Regles) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.regles = r;
    assert!(e.atelier.choisir("lisser-formes"));
    e.atelier.params.poser("matiere", Valeur::texte("t:pierre"));
    e
}

/// **La fiche lit la famille** que le moteur posera : la dalle et les
/// escaliers trouvés par le nom de la matière, les formes verticales et les
/// quarts de bloc dits ABSENTS ; un interrupteur éteint retire son genre.
#[test]
fn la_fiche_lit_la_famille_dans_le_pack() {
    let j = Jetable::neuf("lissage-famille");
    let e = etat_lissage(Regles::pretes(table(j.chemin())));
    let Some(FamilleDeLissage::Trouvee(f)) = e.famille_de_lissage() else {
        panic!("{:?}", e.famille_de_lissage())
    };
    assert_eq!(
        f.blocs,
        [
            ("plein", "t:pierre".to_string()),
            ("dalles", "t:pierre_slab".to_string()),
            ("escaliers", "t:pierre_stairs".to_string()),
        ]
    );
    assert_eq!(
        f.absents,
        ["dalles verticales", "escaliers verticaux", "quarts de bloc"]
    );
    assert_eq!(f.formes.len(), 5, "une dalle, quatre escaliers droits");
    assert!(e.famille_de_lissage().unwrap().laisse_partir());

    let mut e = e;
    e.atelier.params.poser("dalles", Valeur::texte("non"));
    let Some(FamilleDeLissage::Trouvee(f)) = e.famille_de_lissage() else {
        panic!()
    };
    assert!(f.blocs.iter().all(|(g, _)| *g != "dalles"), "{:?}", f.blocs);
    assert_eq!(f.formes.len(), 4);
}

/// **Le refus se dit avant le clic**, avec la phrase du moteur — et rien
/// n'attend : pendant la dérivation, la fiche le dit et laisse partir.
#[test]
fn la_fiche_refuse_ce_que_le_moteur_refuserait() {
    let j = Jetable::neuf("lissage-refus");
    let mut e = etat_lissage(Regles::pretes(table(j.chemin())));
    e.atelier
        .params
        .poser("matiere", Valeur::texte("t:pierre_slab"));
    let f = e.famille_de_lissage().unwrap();
    match &f {
        FamilleDeLissage::Refusee(m) => assert!(m.contains("t:pierre_slab"), "{m}"),
        autre => panic!("{autre:?}"),
    }
    assert!(!f.laisse_partir());
    e.atelier.params.poser("matiere", Valeur::texte(""));
    assert!(matches!(
        e.famille_de_lissage(),
        Some(FamilleDeLissage::Refusee(_))
    ));

    let e = etat_lissage(Regles::absentes());
    let f = e.famille_de_lissage().unwrap();
    assert_eq!(f, FamilleDeLissage::SansPack);
    assert!(!f.laisse_partir());

    let (r, _livraison) = Regles::en_attente();
    let e = etat_lissage(r);
    let f = e.famille_de_lissage().unwrap();
    assert_eq!(f, FamilleDeLissage::EnCours);
    assert!(f.laisse_partir(), "le moteur attendra les règles");

    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert!(e.atelier.choisir("lisser"));
    assert_eq!(
        e.famille_de_lissage(),
        None,
        "le lissage d'avant n'a pas de famille"
    );
}

fn attendre(m: &mut Moteur, delai: Duration) -> Option<Reponse> {
    let debut = Instant::now();
    loop {
        if let Some(r) = m.recevoir().into_iter().next() {
            return Some(r);
        }
        if debut.elapsed() > delai {
            return None;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn poser(st: &St, b: BBox, bloc: &str) {
    let mut i = Interner::new();
    let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(i.intern(bloc)));
    tf_ops::edition::appliquer(st, &SURFACE, Folder::Region, &b, &plan, &i).unwrap();
}

/// **Le fil moteur passe le pack** à l'opération qui le déclare : une
/// falaise de `t:pierre` se lisse en dalles et en escaliers de la famille.
#[test]
fn le_fil_moteur_lisse_en_formes_avec_le_pack() {
    let j = Jetable::neuf("lissage-moteur");
    let t = table(j.chemin());
    let src = MemorySource::new();
    let terrain = Terrain {
        side: 2,
        sections: 4,
        ..Terrain::default()
    };
    src.put_region(
        SURFACE,
        Folder::Region,
        RegionPos { x: 0, z: 0 },
        region(&terrain),
    );
    let st = Arc::new(Staging::new(src, MemorySource::new()));
    let tout = BBox::new(BlockPos::new(0, -64, 0), BlockPos::new(31, -1, 31));
    poser(&st, tout, "minecraft:air");
    poser(
        &st,
        BBox::new(BlockPos::new(0, -64, 0), BlockPos::new(15, -41, 31)),
        "t:pierre",
    );
    poser(
        &st,
        BBox::new(BlockPos::new(16, -64, 0), BlockPos::new(31, -37, 31)),
        "t:pierre",
    );
    let mut m = Moteur::lancer(st.clone(), SURFACE, Journal::new(), None);
    m.poser_regles(Regles::pretes(t));
    let mut params = tf_ops::catalogue::descripteur("lisser-formes")
        .unwrap()
        .defauts();
    params.poser("matiere", Valeur::texte("t:pierre"));
    m.envoyer(Commande::Appliquer {
        op: "lisser-formes",
        params,
        sel: BBox::new(BlockPos::new(4, -64, 4), BlockPos::new(27, -20, 27)),
        forme: Forme::Boite,
        compter: true,
        seed: 0,
    });
    match attendre(&mut m, Duration::from_secs(30)) {
        Some(Reponse::Fait { .. }) => {}
        autre => panic!("attendu Fait, reçu {autre:?}"),
    }
    let mut i = Interner::new();
    let p = tf_ops::edition::copier(&st, &SURFACE, Folder::Region, &tout, &mut i).unwrap();
    let noms: Vec<&str> = p.blocs.iter().map(|b| i.resolve(*b).unwrap()).collect();
    assert!(
        noms.iter().any(|n| n.starts_with("t:pierre_slab")),
        "pas de dalle"
    );
    assert!(
        noms.iter().any(|n| n.starts_with("t:pierre_stairs")),
        "pas d'escalier"
    );
}
