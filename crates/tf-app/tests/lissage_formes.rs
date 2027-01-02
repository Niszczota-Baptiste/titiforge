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
        "t:bois_planks": {"variants": {"": {"model": "t:block/pierre"}}},
        "t:bois_slab": {"variants": {
            "type=bottom": {"model": "t:block/dalle"},
            "type=top": {"model": "t:block/dalle_haut"},
            "type=double": {"model": "t:block/pierre"}}},
        "t:bois_stairs": {"variants": {
            "facing=east,half=bottom,shape=straight": {"model": "t:block/marche"},
            "facing=west,half=bottom,shape=straight": {"model": "t:block/marche", "y": 180}}},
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

/// Une falaise de `t:pierre` dans une copie de travail, le fil moteur qui a
/// le pack, la commande jouée ; rend les noms de tout ce que la zone porte.
fn falaise_lissee(commande: impl FnOnce(BBox) -> Commande) -> Vec<String> {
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
    m.envoyer(commande(BBox::new(
        BlockPos::new(4, -64, 4),
        BlockPos::new(27, -20, 27),
    )));
    match attendre(&mut m, Duration::from_secs(30)) {
        Some(Reponse::Fait { .. }) => {}
        autre => panic!("attendu Fait, reçu {autre:?}"),
    }
    let mut i = Interner::new();
    let p = tf_ops::edition::copier(&st, &SURFACE, Folder::Region, &tout, &mut i).unwrap();
    p.blocs
        .iter()
        .map(|b| i.resolve(*b).unwrap().to_string())
        .collect()
}

fn params_de_pierre() -> tf_ops::catalogue::Params {
    let mut params = tf_ops::catalogue::descripteur("lisser-formes")
        .unwrap()
        .defauts();
    params.poser("matiere", Valeur::texte("t:pierre"));
    params
}

fn dalles_et_escaliers(noms: &[String]) {
    assert!(
        noms.iter().any(|n| n.starts_with("t:pierre_slab")),
        "pas de dalle"
    );
    assert!(
        noms.iter().any(|n| n.starts_with("t:pierre_stairs")),
        "pas d'escalier"
    );
}

/// **Le fil moteur passe le pack** à l'opération qui le déclare : une
/// falaise de `t:pierre` se lisse en dalles et en escaliers de la famille.
#[test]
fn le_fil_moteur_lisse_en_formes_avec_le_pack() {
    dalles_et_escaliers(&falaise_lissee(|sel| Commande::Appliquer {
        op: "lisser-formes",
        params: params_de_pierre(),
        sel,
        forme: Forme::Boite,
        compter: true,
        seed: 0,
    }));
}

/// **Le pinceau de sculpture lisse en formes** : Ctrl + gauche, interrupteur
/// allumé, le trait part par « Lisser en formes » avec les réglages de la
/// fiche — et la fiche lit la même famille.
#[test]
fn le_pinceau_de_sculpture_lisse_en_formes() {
    let j = Jetable::neuf("lissage-pinceau");
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.regles = Regles::pretes(table(j.chemin()));
    e.sculpture_en_formes = true;
    e.lissage_formes = params_de_pierre();
    let FamilleDeLissage::Trouvee(f) = e.famille_du_pinceau() else {
        panic!("{:?}", e.famille_du_pinceau())
    };
    assert_eq!(f.blocs[0], ("plein", "t:pierre".to_string()));
    dalles_et_escaliers(&falaise_lissee(|sel| Commande::Sculpter {
        geste: tf_app::gestes::Sculpture::LisserFormes,
        params: e.lissage_formes.clone(),
        sel,
        forme: Forme::Boite,
        compter: true,
        seed: 0,
    }));
}

/// **La pente en formes passe par le fil moteur avec le pack** : la
/// falaise mise en pente raide, interrupteur allumé, porte des escaliers de
/// la famille ; éteint, le même geste ne pose que du bloc plein.
#[test]
fn la_pente_en_formes_passe_par_le_fil_moteur() {
    let pente = |en_formes: bool| {
        let mut params = tf_ops::catalogue::descripteur("pente").unwrap().defauts();
        params.poser("depuis", Valeur::Vecteur([8, -41, 16]));
        params.poser("vers", Valeur::Vecteur([16, -33, 16]));
        params.poser("attenuation", Valeur::Entier(0));
        params.poser(
            "en_formes",
            Valeur::texte(if en_formes { "oui" } else { "non" }),
        );
        params.poser("matiere", Valeur::texte("t:pierre"));
        falaise_lissee(|sel| Commande::Appliquer {
            op: "pente",
            params,
            sel,
            forme: Forme::Boite,
            compter: true,
            seed: 0,
        })
    };
    assert!(pente(true).iter().any(|n| n.starts_with("t:pierre_stairs")));
    assert!(!pente(false).iter().any(|n| n.contains("_stairs")));
}

/// **Le chemin en formes** : Entrée envoie « Poser en formes », la matière
/// étant le bloc EN MAIN ; le fil le pose — une route qui monte sur la
/// falaise s'habille de dalles. Creuser reste creuser.
#[test]
fn le_chemin_en_formes_pose_en_formes_le_bloc_en_main() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.bloc_tirage = "t:pierre".into();
    e.chemin_en_formes = true;
    e.reglage_chemin.section = tf_app::chemin::Section::APlat;
    e.reglage_chemin.rayon = 1;
    e.noeuds_chemin = vec![BlockPos::new(4, -40, 16), BlockPos::new(27, -36, 16)];
    let Some(Commande::Geste {
        op, params, trace, ..
    }) = e.poser_chemin()
    else {
        panic!("{}", e.message)
    };
    assert_eq!(op, "poser-formes");
    assert_eq!(params.get("matiere"), Some(&Valeur::texte("t:pierre")));
    assert_eq!(params.get("garder"), Some(&Valeur::texte("non")));
    let j = Jetable::neuf("chemin-formes");
    e.regles = Regles::pretes(table(j.chemin()));
    let FamilleDeLissage::Trouvee(_) = e.famille_de_pose() else {
        panic!("{:?}", e.famille_de_pose())
    };
    let noms = falaise_lissee(|_| Commande::Geste {
        libelle: "Poser un chemin en formes".into(),
        op,
        params,
        trace,
        compter: true,
        seed: 0,
    });
    assert!(
        noms.iter().any(|n| n.starts_with("t:pierre_slab")),
        "pas de dalle"
    );
    // Creuser n'a pas de formes : il peint de l'air.
    e.reglage_chemin.creuser = true;
    e.noeuds_chemin = vec![BlockPos::new(4, -40, 16), BlockPos::new(27, -36, 16)];
    let Some(Commande::Geste { op, .. }) = e.poser_chemin() else {
        panic!()
    };
    assert_eq!(op, "peindre");
}

/// **Une sphère en formes s'habille dessous comme dessus** : l'outil Forme,
/// « Habiller le dessus » allumé, envoie sa forme au HUITIÈME près, et le fil
/// pose des dalles du bas sur le haut de la boule ET des dalles du haut sous
/// elle — dans la famille du bloc en main.
#[test]
fn une_sphere_en_formes_s_habille_dessous_comme_dessus() {
    use tf_app::gestes::{GenreDeForme, ReglageForme};
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.bloc_tirage = "t:pierre".into();
    let params = e.params_de_pose(false);
    let noms = falaise_lissee(|_| Commande::Geste {
        libelle: "Poser une sphère en formes".into(),
        op: "poser-formes",
        params,
        trace: tf_app::moteur::Trace::Forme {
            reglage: ReglageForme {
                genre: GenreDeForme::Sphere,
                taille: [11, 11, 11],
                ..ReglageForme::default()
            },
            boite: BBox::new(BlockPos::new(8, -33, 8), BlockPos::new(18, -23, 18)),
            haut: [0, 1, 0],
            huitiemes: true,
        },
        compter: true,
        seed: 0,
    });
    assert!(
        noms.iter().any(|n| n == "t:pierre_slab|type=bottom"),
        "dessus"
    );
    assert!(
        noms.iter().any(|n| n == "t:pierre_slab|type=top"),
        "dessous"
    );
}

/// **Un tube en formes s'habille au huitième près, une route à plat par son
/// dessus** : ce que le Chemin envoie dépend de sa COUPE.
#[test]
fn le_chemin_rond_part_au_huitieme_et_la_route_par_son_dessus() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.bloc_tirage = "t:pierre".into();
    e.chemin_en_formes = true;
    e.reglage_chemin.rayon = 2;
    for (section, huitiemes) in [
        (tf_app::chemin::Section::Ronde, true),
        (tf_app::chemin::Section::APlat, false),
    ] {
        e.reglage_chemin.section = section;
        e.noeuds_chemin = vec![BlockPos::new(4, -30, 16), BlockPos::new(27, -26, 16)];
        let Some(Commande::Geste {
            trace: tf_app::moteur::Trace::Chemin { huitiemes: h, .. },
            ..
        }) = e.poser_chemin()
        else {
            panic!("{}", e.message)
        };
        assert_eq!(h, huitiemes, "{section:?}");
    }
}

/// **Un toit en formes se fige sur le pack, puis part au fil moteur** : sans
/// règles, la fiche attend ; avec elles, la famille de la matière se fige
/// dans le type — une matière inconnue est refusée avec la phrase du
/// moteur —, la matière proposée suit la couverture, et le toit tracé à
/// l'outil se pose en escaliers de la famille, sans un bloc d'ailleurs.
#[test]
fn un_toit_en_formes_se_fige_sur_le_pack_et_se_pose() {
    use tf_app::etat::Outil;
    use tf_app::gestes::ModeDeTrace;
    use tf_ops::elements::{Gabarit, HabitToit};
    let j = Jetable::neuf("toit-formes");
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.choisir_outil(Outil::Toit);
    e.plan.y = -30;
    e.bloc_tirage = "t:pierre".into();
    let Gabarit::Toit(g) = &mut e.type_toit.gabarit else {
        panic!("le toit en main n'est pas un toit")
    };
    g.formes = Some(HabitToit {
        matiere: "t:pierre".into(),
        pente: 2,
        escaliers: true,
        escaliers_verticaux: true,
        dalles: true,
        dalles_verticales: true,
        quarts: true,
        famille: Default::default(),
    });
    e.figer_famille_du_toit();
    assert!(
        matches!(
            e.famille_du_toit(),
            Some(FamilleDeLissage::EnCours | FamilleDeLissage::SansPack)
        ),
        "sans règles, la fiche attend le pack"
    );
    e.regles = Regles::pretes(table(j.chemin()));
    e.figer_famille_du_toit();
    let Some(FamilleDeLissage::Trouvee(f)) = e.famille_du_toit() else {
        panic!("{:?}", e.famille_du_toit().map(|_| ()))
    };
    assert!(f
        .blocs
        .iter()
        .any(|(genre, b)| *genre == "escaliers" && b == "t:pierre_stairs"));
    // Une matière que le pack ne connaît pas : la phrase du moteur.
    if let Gabarit::Toit(g) = &mut e.type_toit.gabarit {
        g.formes.as_mut().unwrap().matiere = "t:inconnue".into();
    }
    e.figer_famille_du_toit();
    match e.famille_du_toit() {
        Some(FamilleDeLissage::Refusee(m)) => assert!(m.contains("inconnu du pack"), "{m}"),
        _ => panic!("une matière inconnue n'est pas refusée"),
    }
    if let Gabarit::Toit(g) = &mut e.type_toit.gabarit {
        g.formes.as_mut().unwrap().matiere = "t:pierre".into();
        g.couverture = "t:pierre_stairs".into();
    }
    e.figer_famille_du_toit();
    assert_eq!(
        e.matiere_pour_le_toit(),
        "t:pierre",
        "la famille des escaliers"
    );
    // Des escaliers de planches : la matière est la planche.
    if let Gabarit::Toit(g) = &mut e.type_toit.gabarit {
        g.couverture = "t:bois_stairs".into();
    }
    assert_eq!(e.matiere_pour_le_toit(), "t:bois_planks");
    // Une couverture sans famille : le bloc en main.
    if let Gabarit::Toit(g) = &mut e.type_toit.gabarit {
        g.couverture = "t:pierre_slab".into();
    }
    assert_eq!(e.matiere_pour_le_toit(), "t:pierre");
    if let Gabarit::Toit(g) = &mut e.type_toit.gabarit {
        g.couverture = "t:pierre_stairs".into();
    }
    // Le tracé fige lui-même ce que la fiche n'a pas figé.
    if let Gabarit::Toit(g) = &mut e.type_toit.gabarit {
        g.formes.as_mut().unwrap().famille = Default::default();
    }
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Rectangle));
    e.vise.au_niveau = Some([4, 4]);
    assert!(e.cliquer_trace().is_none());
    e.vise.au_niveau = Some([15, 11]);
    let pignons = match &e.type_toit.gabarit {
        Gabarit::Toit(g) => g.pignons.clone(),
        _ => None,
    };
    let c = e.cliquer_trace().unwrap_or_else(|| panic!("{}", e.message));
    let noms = falaise_lissee(|_| c);
    assert!(
        noms.iter().any(|n| n.starts_with("t:pierre_stairs")),
        "pas d'escalier"
    );
    // Rien d'autre que la famille — et les pignons du type, qui restent.
    let autres: std::collections::BTreeSet<&String> = noms
        .iter()
        .filter(|n| !n.starts_with("t:pierre") && *n != "minecraft:air")
        .collect();
    assert!(
        autres.iter().all(|n| Some(*n) == pignons.as_ref()),
        "un bloc hors de la famille : {autres:?}"
    );
}
