//! **Le navigateur de projet** — le *Project Browser* de Revit : ce qu'un
//! monde porte, en un arbre, et un clic qui y mène.
//!
//! Ce que ces tests tiennent : l'arbre dit ce que le monde porte — et
//! seulement la dimension qu'on regarde ; la recherche lit chaque mot sans
//! casse ni accent, dans la ligne ET dans ce qui l'englobe ; chaque
//! destination fait ce que son geste fait ailleurs (un niveau ouvre son plan
//! comme F5, une vue comme son onglet, un type passe en main comme sa lettre
//! d'outil) ; et ce qu'on MONTRE est vu — ses coins dans l'image
//! (`Camera::projeter`), rien de lui ôté par la coupe et la coupe juste
//! devant lui (`Coupe::ote`, `Coupe::laisse_voir`), le plan au niveau qui le
//! porte. Jamais croisé à des chiffres recopiés.

use std::sync::Arc;

use tf_app::etat::{
    Etat, Outil, PlanDeReference, VueElevation, VuePlan, CAP_NORD, PLAN_Y, SEUIL_QUART_DE_TOUR,
};
use tf_app::gestes::{Action, Niveau};
use tf_app::moteur::{Composants, Elements};
use tf_app::navigateur::{Destination, Entree, Rubrique, DEMI_CADRAGE_MIN, MARGE};
use tf_ops::composant::{Contenu, Definition, Instance, Projet};
use tf_ops::elements::{
    modeles, Categorie, Document, Element, Gabarit, GenreOuverture, Implantation, Orientation,
    TypeElement,
};
use tf_render::controles::{Mode, Vue};
use tf_render::{Camera, Coupe};
use tf_world::coords::{BBox, BlockPos, Height};
use tf_world::selection::{Direction, DIRECTIONS};
use tf_world::source::Dimension;

fn bp(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

/// Le modèle de caméra du vol, celui de la fenêtre.
fn modele() -> Camera {
    Camera {
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Camera::default()
    }
}

/// Les quatre regards d'une élévation.
const CARDINAUX: [Direction; 4] = [
    Direction::MoinsZ,
    Direction::PlusX,
    Direction::PlusZ,
    Direction::MoinsX,
];

/// Les huit coins du SOLIDE d'une boîte : ses bornes sont incluses.
fn coins(b: BBox) -> [[f32; 3]; 8] {
    let (lo, hi) = (
        [b.min.x, b.min.y, b.min.z].map(|v| v as f32),
        [b.max.x + 1, b.max.y + 1, b.max.z + 1].map(|v| v as f32),
    );
    std::array::from_fn(|i| {
        [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ]
    })
}

/// Toutes les cases d'une boîte.
fn cases(b: BBox) -> Vec<[i32; 3]> {
    let mut v = Vec::new();
    for x in b.min.x..=b.max.x {
        for y in b.min.y..=b.max.y {
            for z in b.min.z..=b.max.z {
                v.push([x, y, z]);
            }
        }
    }
    v
}

/// Les coins de la boîte tombent DANS l'image de cette caméra.
fn dans_l_image(cam: &Camera, b: BBox, aspect: f32) -> Result<(), String> {
    for c in coins(b) {
        let p = cam
            .projeter(c, aspect)
            .ok_or_else(|| format!("le coin {c:?} est derrière l'œil"))?;
        if !(p[0].abs() <= 1.0 && p[1].abs() <= 1.0) {
            return Err(format!("le coin {c:?} sort de l'image : {p:?}"));
        }
    }
    Ok(())
}

/// Le type n° `id`, tiré d'un modèle de sa catégorie.
fn type_(id: u64, nom: &str, c: Categorie, retouche: impl FnOnce(&mut Gabarit)) -> TypeElement {
    let mut gabarit = modeles(c)[0].1.clone();
    retouche(&mut gabarit);
    TypeElement {
        id,
        nom: nom.into(),
        gabarit,
    }
}

fn element(id: u64, type_id: u64, dim: Dimension, implantation: Implantation) -> Element {
    Element {
        id,
        type_id,
        dim,
        monde: Height::MODERNE,
        implantation,
    }
}

fn rectangle(x0: i32, z0: i32, x1: i32, z1: i32) -> Vec<[i32; 2]> {
    vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
}

// Les ÉLÉMENTS du bâtiment de test, nommés par ce qu'ils sont.
const MUR_DU_SOL: u64 = 10;
const MUR_DE_L_ETAGE: u64 = 11;
const PLANCHER_DE_L_ETAGE: u64 = 12;
const FENETRE_HAUTE: u64 = 13;
const PORTE: u64 = 14;
const TOIT: u64 = 15;
const MUR_DU_NETHER: u64 = 16;
const MUR_HORS_DU_MONDE: u64 = 17;

/// **Un bâtiment de deux étages et ses combles** : trois niveaux (Sol à 64,
/// Étage à 70, Combles à 76), un mur par étage, le plancher de l'étage pendu
/// sous lui, une porte et une fenêtre HAUTE dans le mur du sol (son allège
/// la met au-dessus de la coupe du sol, sous le plancher de l'étage), un
/// toit sur les combles — et deux murs qu'on ne doit pas lister : l'un au
/// Nether, l'autre hors des bornes du monde.
fn document() -> Document {
    let ow = Dimension::Overworld;
    let mur = |base| Implantation::Mur {
        points: vec![[0, 0], [10, 0]],
        ferme: false,
        base,
    };
    let ouverture = |debut| Implantation::Ouverture {
        hote: MUR_DU_SOL,
        segment: 0,
        debut,
        retourne: false,
        miroir: false,
    };
    Document {
        prochain: 18,
        types: vec![
            type_(1, "Mur de pierre", Categorie::Mur, |g| {
                if let Gabarit::Mur(m) = g {
                    m.hauteur = 6;
                }
            }),
            type_(2, "Dalle de pierre", Categorie::Dalle, |_| {}),
            type_(3, "Fenêtre haute", Categorie::Ouverture, |g| {
                if let Gabarit::Ouverture(o) = g {
                    o.genre = GenreOuverture::Fenetre;
                    o.remplissage = Some("minecraft:glass_pane".into());
                    o.hauteur = 1;
                    o.allege = 3;
                }
            }),
            type_(4, "Porte de chêne", Categorie::Ouverture, |_| {}),
            type_(5, "Toit à deux pans", Categorie::Toit, |_| {}),
        ],
        elements: vec![
            element(MUR_DU_SOL, 1, ow.clone(), mur(64)),
            element(MUR_DE_L_ETAGE, 1, ow.clone(), mur(70)),
            element(
                PLANCHER_DE_L_ETAGE,
                2,
                ow.clone(),
                Implantation::Dalle {
                    points: rectangle(0, 0, 10, 6),
                    haut: 69,
                },
            ),
            element(FENETRE_HAUTE, 3, ow.clone(), ouverture(3)),
            element(PORTE, 4, ow.clone(), ouverture(6)),
            element(
                TOIT,
                5,
                ow.clone(),
                Implantation::Toit {
                    points: rectangle(0, 0, 10, 6),
                    base: 76,
                    orientation: Orientation::Est,
                },
            ),
            element(MUR_DU_NETHER, 1, Dimension::Nether, mur(64)),
            element(MUR_HORS_DU_MONDE, 1, ow, mur(400)),
        ],
    }
}

/// Un banc posé dans la cour, et un autre au Nether.
fn projet() -> Projet {
    let instance = |id, dim, coin| Instance {
        id,
        definition: 1,
        dim,
        coin,
        transfo: None,
    };
    Projet {
        prochain: 4,
        definitions: vec![Definition {
            id: 1,
            nom: "Banc de chêne".into(),
            contenu: Contenu {
                taille: [3, 1, 1],
                palette: vec!["minecraft:oak_planks".into()],
                cases: vec![0; 3],
                entites: Vec::new(),
            },
        }],
        instances: vec![
            instance(2, Dimension::Overworld, bp(20, 64, 20)),
            instance(3, Dimension::Nether, bp(20, 64, 20)),
        ],
    }
}

fn niveau(nom: &str, y: i32) -> Niveau {
    Niveau { nom: nom.into(), y }
}

/// L'état de test : le bâtiment, ses niveaux, ses composants, deux notes et
/// deux vues de plus que la principale.
fn monde() -> Etat {
    let mut e = Etat::cadre([0.0, 60.0, 0.0], [32.0, 90.0, 32.0], 16.0 / 9.0);
    e.niveaux.liste = vec![
        niveau("Sol", 64),
        niveau("Étage", 70),
        niveau("Combles", 76),
    ];
    e.suivre_elements(Elements {
        doc: Arc::new(document()),
        erreur: None,
        version: 1,
    });
    e.suivre_composants(Composants {
        projet: Arc::new(projet()),
        erreur: None,
        version: 1,
    });
    e.notes
        .ajouter(
            bp(5, 66, 0),
            Direction::PlusZ,
            [0, 0],
            "Façade sud : enduit à refaire",
        )
        .unwrap();
    e.notes
        .ajouter(
            bp(5, 80, 3),
            Direction::PlusY,
            [0, 0],
            "Toit : faîtage à vérifier",
        )
        .unwrap();
    let ici = e.cadrage();
    let cour = e.vues.ajouter(ici).unwrap();
    e.vues.renommer(cour, "Cour").unwrap();
    e.vues.epingler(cour, ici);
    let tour = e.vues.ajouter(ici).unwrap();
    e.vues.renommer(tour, "Tour nord").unwrap();
    e
}

fn emprise(e: &Etat, id: u64) -> BBox {
    let doc = &e.elements.doc;
    doc.emprise(doc.element(id).unwrap())
        .unwrap_or_else(|| panic!("l'élément n° {id} a une emprise"))
}

fn rubrique(arbre: &[(Rubrique, Vec<Entree>)], r: Rubrique) -> &[Entree] {
    arbre
        .iter()
        .find(|(x, _)| *x == r)
        .map(|(_, v)| v.as_slice())
        .unwrap_or_else(|| panic!("la rubrique {r:?} manque : {arbre:#?}"))
}

fn textes(v: &[Entree]) -> Vec<&str> {
    v.iter().map(|x| x.texte.as_str()).collect()
}

/// Les identifiants que la destination d'une ligne désigne.
fn ids(v: &[Entree]) -> Vec<u64> {
    v.iter()
        .map(|x| match x.destination {
            Destination::Element(i) | Destination::Instance(i) | Destination::Type(i) => i,
            Destination::Definition(i) => i,
            d => panic!("pas un identifiant : {d:?}"),
        })
        .collect()
}

/// La fixture tient ce qu'elle annonce — sinon les tests de cadrage
/// prouveraient autre chose que ce qu'ils disent.
#[test]
fn le_batiment_de_test_est_celui_qu_on_croit() {
    let e = monde();
    let y = |id| {
        let b = emprise(&e, id);
        (b.min.y, b.max.y)
    };
    assert_eq!(y(MUR_DU_SOL), (64, 69), "un étage de six");
    assert_eq!(y(MUR_DE_L_ETAGE), (70, 75));
    assert_eq!(y(PLANCHER_DE_L_ETAGE), (69, 69), "pendu sous l'étage");
    assert_eq!(
        y(FENETRE_HAUTE),
        (67, 67),
        "allège de trois : au-dessus de la coupe du sol (65,5)"
    );
    assert_eq!(y(PORTE).0, 64);
    assert!(
        y(TOIT).0 <= 76 && y(TOIT).1 > 76,
        "le toit part des combles : {:?}",
        y(TOIT)
    );
    let doc = &e.elements.doc;
    assert!(
        doc.emprise(doc.element(MUR_HORS_DU_MONDE).unwrap())
            .is_none(),
        "le mur posé à 400 est hors du monde"
    );
}

// ── l'arbre ─────────────────────────────────────────────────────────────────

/// **L'arbre dit ce que le monde porte**, dans l'ordre de Revit — où l'on
/// travaille (niveaux, vues), puis ce qui est posé — et rien de la dimension
/// qu'on ne regarde pas : un clic qui mènerait au Nether ne montrerait rien.
#[test]
fn l_arbre_dit_ce_que_le_monde_porte() {
    let e = monde();
    let arbre = e.navigateur("");
    let ordre: Vec<Rubrique> = arbre.iter().map(|(r, _)| *r).collect();
    assert_eq!(ordre, Rubrique::toutes(), "toutes présentes, dans l'ordre");
    assert_eq!(
        Rubrique::toutes()[2..6],
        Categorie::TOUTES.map(Rubrique::Types),
        "les catégories dans l'ordre de `Categorie::TOUTES`"
    );

    let niveaux = rubrique(&arbre, Rubrique::Niveaux);
    assert_eq!(textes(niveaux), ["Sol", "Étage", "Combles"]);
    assert_eq!(niveaux[1].detail, "y = 70");
    assert_eq!(niveaux[2].destination, Destination::Niveau(2));

    let vues = rubrique(&arbre, Rubrique::Vues);
    assert_eq!(
        textes(vues),
        [tf_app::vues::PRINCIPALE, "Cour", "Tour nord"]
    );
    assert_eq!(vues[1].detail, "épinglée");
    assert_eq!(vues[2].detail, "");

    let murs = rubrique(&arbre, Rubrique::Types(Categorie::Mur));
    assert_eq!(textes(murs), ["Mur de pierre"]);
    assert_eq!(
        ids(&murs[0].enfants),
        [MUR_DU_SOL, MUR_DE_L_ETAGE, MUR_HORS_DU_MONDE],
        "le mur du Nether n'est pas dans ce qu'on regarde"
    );
    assert_eq!(murs[0].detail, "3 murs");
    let mur = &murs[0].enfants[0];
    assert_eq!(mur.texte, format!("n° {MUR_DU_SOL}"));
    let b = emprise(&e, MUR_DU_SOL);
    assert!(
        mur.detail.ends_with(&format!(
            "{} × {} × {} en {}, {}, {}",
            b.max.x - b.min.x + 1,
            b.max.y - b.min.y + 1,
            b.max.z - b.min.z + 1,
            b.min.x,
            b.min.y,
            b.min.z
        )),
        "sa taille et son coin : {}",
        mur.detail
    );
    assert_eq!(murs[0].enfants[2].detail, "hors des bornes du monde");

    let dalles = rubrique(&arbre, Rubrique::Types(Categorie::Dalle));
    assert_eq!(dalles[0].detail, "1 dalle", "au singulier");

    let ouvertures = rubrique(&arbre, Rubrique::Types(Categorie::Ouverture));
    assert_eq!(textes(ouvertures), ["Fenêtre haute", "Porte de chêne"]);
    for o in ouvertures {
        let enfant = &o.enfants[0];
        assert!(
            enfant
                .detail
                .starts_with(&format!("dans le mur n° {MUR_DU_SOL} · ")),
            "une ouverture dit son hôte : {}",
            enfant.detail
        );
    }
    assert_eq!(
        ids(&rubrique(&arbre, Rubrique::Types(Categorie::Toit))[0].enfants),
        [TOIT]
    );

    let composants = rubrique(&arbre, Rubrique::Composants);
    assert_eq!(textes(composants), ["Banc de chêne"]);
    assert_eq!(
        ids(&composants[0].enfants),
        [2],
        "l'instance du Nether n'y est pas"
    );
    assert_eq!(composants[0].detail, "3 × 1 × 1 · 1 instance");
    assert!(composants[0].enfants[0].detail.ends_with("en 20, 64, 20"));

    let notes = rubrique(&arbre, Rubrique::Notes);
    assert_eq!(
        textes(notes),
        ["Façade sud : enduit à refaire", "Toit : faîtage à vérifier"]
    );
    assert_eq!(
        notes[0].detail,
        format!("5, 66, 0 · {}", Direction::PlusZ.nom())
    );

    // Le plan éteint ne porte aucun niveau ; une seule vue est active — la
    // dernière ajoutée, où `Vues::ajouter` nous a menés ; une ligne de type
    // est courante si, et seulement si, c'est le type EN MAIN — un modèle en
    // main que le monde porte déjà, même nom et même gabarit, est ce type.
    assert!(niveaux.iter().all(|x| !x.courante));
    let actives: Vec<&str> = vues
        .iter()
        .filter(|x| x.courante)
        .map(|x| x.texte.as_str())
        .collect();
    assert_eq!(actives, ["Tour nord"]);
    for c in Categorie::TOUTES {
        for t in rubrique(&arbre, Rubrique::Types(c)) {
            let en_main = Destination::Type(e.type_en_main(c).id.unwrap_or(0)) == t.destination;
            assert_eq!(t.courante, en_main, "« {} »", t.texte);
            assert!(
                t.enfants.iter().all(|x| !x.courante),
                "un élément n'est jamais « en service »"
            );
        }
    }
    let en_main: Vec<&str> = arbre
        .iter()
        .flat_map(|(_, v)| v)
        .filter(|x| x.courante && matches!(x.destination, Destination::Type(_)))
        .map(|x| x.texte.as_str())
        .collect();
    assert_eq!(
        en_main,
        ["Dalle de pierre", "Porte de chêne", "Toit à deux pans"],
        "les modèles en main que le monde porte ; le mur de six n'est plus celui des modèles"
    );
}

/// **La ligne COURANTE est celle qui est en service** — le niveau du plan
/// (allumé), la vue active, le type en main, le composant et la note
/// choisis. C'est ce que la ligne choisie de l'arbre montre.
#[test]
fn la_ligne_courante_est_celle_qui_est_en_service() {
    let mut e = monde();
    e.activer_niveau(1);
    e.choisir_type(3);
    e.composant_choisi = Some(1);
    e.choisir_note(1);
    e.aller_a_la_vue(2);
    let arbre = e.navigateur("");
    let courante = |r| -> Vec<&str> {
        rubrique(&arbre, r)
            .iter()
            .filter(|x| x.courante)
            .map(|x| x.texte.as_str())
            .collect()
    };
    assert_eq!(courante(Rubrique::Niveaux), ["Étage"]);
    assert_eq!(courante(Rubrique::Vues), ["Tour nord"]);
    assert_eq!(
        courante(Rubrique::Types(Categorie::Ouverture)),
        ["Fenêtre haute"]
    );
    assert_eq!(
        courante(Rubrique::Types(Categorie::Mur)),
        Vec::<&str>::new(),
        "un type en main par catégorie"
    );
    assert_eq!(courante(Rubrique::Composants), ["Banc de chêne"]);
    assert_eq!(courante(Rubrique::Notes), ["Toit : faîtage à vérifier"]);

    // Le plan ÉTEINT ne porte aucun niveau, même à la bonne hauteur.
    e.plan.actif = false;
    let arbre = e.navigateur("");
    assert!(rubrique(&arbre, Rubrique::Niveaux)
        .iter()
        .all(|x| !x.courante));
}

/// **Une rubrique vide disparaît** — sauf les niveaux et les vues : un
/// monde en a toujours un (on ne retire pas le dernier niveau, la vue
/// principale reste).
#[test]
fn une_rubrique_vide_disparait() {
    let e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let arbre = e.navigateur("");
    let ordre: Vec<Rubrique> = arbre.iter().map(|(r, _)| *r).collect();
    assert_eq!(ordre, [Rubrique::Niveaux, Rubrique::Vues]);
}

/// **La recherche lit chaque mot, sans casse ni accent, dans la ligne ET
/// dans ce qui l'englobe** — la rubrique, la ligne parente. Une ligne reste
/// si elle répond, ou si l'un de ses enfants répond, et ne garde alors que
/// ceux-là.
#[test]
fn la_recherche_lit_chaque_mot_dans_la_ligne_et_ce_qui_l_englobe() {
    let e = monde();
    let rubriques =
        |r: &str| -> Vec<Rubrique> { e.navigateur(r).iter().map(|(x, _)| *x).collect() };

    // Sans accent ni casse, et un mot qui n'est QUE dans une ligne.
    let arbre = e.navigateur("ETAGE");
    assert_eq!(rubriques("ETAGE"), [Rubrique::Niveaux]);
    assert_eq!(textes(rubrique(&arbre, Rubrique::Niveaux)), ["Étage"]);

    // Deux mots : le type « Mur de pierre » répond, ses éléments avec lui —
    // leur texte porte celui de leur parent. La dalle de pierre n'a pas
    // « mur », la porte n'a pas « pierre ».
    let arbre = e.navigateur("mur  PIERRE");
    assert_eq!(rubriques("mur  PIERRE"), [Rubrique::Types(Categorie::Mur)]);
    let murs = rubrique(&arbre, Rubrique::Types(Categorie::Mur));
    assert_eq!(murs[0].enfants.len(), 3, "les éléments suivent leur type");

    // Le titre d'une rubrique répond : « toit » donne les toits — et la note
    // qui en parle.
    assert_eq!(
        rubriques("toit"),
        [Rubrique::Types(Categorie::Toit), Rubrique::Notes]
    );
    let arbre = e.navigateur("toit");
    assert_eq!(
        textes(rubrique(&arbre, Rubrique::Notes)),
        ["Toit : faîtage à vérifier"]
    );

    // Un titre qu'AUCUNE ligne ne dit : « vues » donne toutes les vues, dont
    // aucune ne s'appelle ainsi.
    assert_eq!(rubriques("vues"), [Rubrique::Vues]);
    let arbre = e.navigateur("vues");
    assert_eq!(rubrique(&arbre, Rubrique::Vues).len(), e.vues.len());

    // Un mot qui n'est que dans un ENFANT : le parent reste, avec lui seul.
    let b = emprise(&e, FENETRE_HAUTE);
    let coin = format!("{}, {}, {}", b.min.x, b.min.y, b.min.z);
    let arbre = e.navigateur(&coin);
    let ouvertures = rubrique(&arbre, Rubrique::Types(Categorie::Ouverture));
    assert_eq!(textes(ouvertures), ["Fenêtre haute"], "« {coin} »");
    assert_eq!(ids(&ouvertures[0].enfants), [FENETRE_HAUTE]);

    // Rien ne répond : rien. Des espaces seuls : tout.
    assert!(e.navigateur("zzz").is_empty());
    assert_eq!(e.navigateur("   "), e.navigateur(""));
}

// ── aller à ─────────────────────────────────────────────────────────────────

/// **Un niveau ouvre son plan** — exactement ce que F5 fait sur ce niveau,
/// d'où que l'on vienne : du vol (là où le regard coupe le niveau), d'une
/// élévation (le même endroit, vu d'en haut) ; déjà en plan, il ne change
/// que le niveau, au même cadrage.
#[test]
fn un_niveau_ouvre_son_plan_comme_f5() {
    let vol = monde();
    let mut elevation = monde();
    elevation.en_elevation = VueElevation::nouvelle([5.0, 70.0, -8.0], 20.0, Direction::PlusZ);
    let mut plan = monde();
    plan.activer_niveau(0);
    plan.agir(Action::VueEnPlan);
    for depart in [vol, elevation, plan] {
        let mut e = depart.clone();
        e.aller_a(Destination::Niveau(1));
        assert!(e.en_plan.is_some() && e.en_elevation.is_none());
        assert_eq!(e.plan, PlanDeReference { actif: true, y: 70 });
        assert_eq!(e.niveaux.actif, 1);
        assert!(e.message.contains("« Étage »"), "{}", e.message);
        assert!(
            e.message.contains("71.5"),
            "il dit où il coupe : {}",
            e.message
        );

        let mut f5 = depart.clone();
        f5.activer_niveau(1);
        if f5.en_plan.is_none() {
            f5.agir(Action::VueEnPlan);
        }
        assert_eq!(e.cadrage(), f5.cadrage(), "comme F5 sur ce niveau");
        if let Some(p) = depart.en_plan {
            assert_eq!(e.en_plan, Some(p), "déjà en plan : le même cadrage");
        }
    }
}

/// **Une vue y ramène comme son onglet** — `aller_a_la_vue`, épingle
/// comprise.
#[test]
fn une_vue_y_ramene_comme_son_onglet() {
    let mut depart = monde();
    depart.vue = Vue::nouvelle([40.0, 90.0, 40.0], 1.0, -0.4);
    for i in [1, 2, 0] {
        let mut a = depart.clone();
        a.aller_a(Destination::Vue(i));
        let mut b = depart.clone();
        b.aller_a_la_vue(i);
        assert_eq!(a.cadrage(), b.cadrage(), "vue {i}");
        assert_eq!(a.vues.active(), b.vues.active());
        assert_eq!(a.message, b.message);
    }
}

/// **Un type passe en main, avec l'outil qui le pose, en Conception** —
/// d'où que l'on parte, Édition comprise : sa ligne devient la courante.
#[test]
fn un_type_passe_en_main_avec_son_outil() {
    for (id, c) in [
        (1, Categorie::Mur),
        (2, Categorie::Dalle),
        (3, Categorie::Ouverture),
        (5, Categorie::Toit),
    ] {
        let mut e = monde();
        e.mode = Mode::Edition;
        e.aller_a(Destination::Type(id));
        assert_eq!(e.mode, Mode::Conception, "type n° {id}");
        assert_eq!(e.outil, Etat::outil_de(c));
        assert_eq!(e.type_en_main(c).id, Some(id));
        assert!(
            e.message.contains(&e.elements.doc.type_(id).unwrap().nom),
            "{}",
            e.message
        );
        let arbre = e.navigateur("");
        let ligne = rubrique(&arbre, Rubrique::Types(c))
            .iter()
            .find(|x| x.destination == Destination::Type(id))
            .unwrap();
        assert!(ligne.courante, "la ligne du type en main est la courante");
    }
}

/// **Un composant passe en main, avec l'outil Composant, en Conception.**
#[test]
fn un_composant_passe_en_main_avec_l_outil_composant() {
    let mut e = monde();
    e.mode = Mode::Edition;
    e.aller_a(Destination::Definition(1));
    assert_eq!(e.mode, Mode::Conception);
    assert_eq!(e.outil, Outil::Composant);
    assert_eq!(e.composant_choisi, Some(1));
    assert!(e.message.contains("Banc de chêne"), "{}", e.message);
}

/// Les éléments posés dans la dimension vue, qui ont une emprise.
const MONTRABLES: [u64; 6] = [
    MUR_DU_SOL,
    MUR_DE_L_ETAGE,
    PLANCHER_DE_L_ETAGE,
    FENETRE_HAUTE,
    PORTE,
    TOIT,
];

/// **En vol, un élément montré est DANS l'image** — ses huit coins, à
/// toutes les proportions de fenêtre —, l'œil hors de lui, et sans toucher
/// au plan : en vol non coupé, aucune hauteur n'est en jeu. Deux vols ne
/// sont pas coupés : un plan posé sans la coupe 3D, et la coupe 3D sans
/// plan posé — le premier garde son niveau, le second n'en allume aucun.
#[test]
fn en_vol_un_element_montre_est_dans_l_image() {
    let non_coupes = [(Some(2), false), (None, true)];
    for aspect in [16.0 / 9.0, 0.6] {
        let cas = MONTRABLES
            .into_iter()
            .flat_map(|id| non_coupes.map(|c| (id, c)));
        for (id, (niveau, coupe_3d)) in cas {
            let mut e = monde();
            e.aspect_de_l_image = aspect;
            if let Some(i) = niveau {
                e.activer_niveau(i);
            }
            e.coupe_3d = coupe_3d;
            assert!(e.camera(&modele()).coupe.is_none(), "un vol non coupé");
            let plan = e.plan;
            e.aller_a(Destination::Element(id));
            assert!(e.en_plan.is_none() && e.en_elevation.is_none());
            let b = emprise(&e, id);
            let cam = e.camera(&modele());
            dans_l_image(&cam, b, aspect).unwrap_or_else(|m| panic!("n° {id}, {aspect} : {m}"));
            let o = cam.oeil;
            let dedans = (0..3).all(|k| {
                let (lo, hi) = (
                    [b.min.x, b.min.y, b.min.z][k],
                    [b.max.x, b.max.y, b.max.z][k],
                );
                o[k] >= lo as f32 && o[k] <= hi as f32 + 1.0
            });
            assert!(!dedans, "l'œil n'est pas DANS l'élément n° {id} : {o:?}");
            assert_eq!(e.plan, plan, "le vol non coupé ne touche pas au plan");
            // Le message nomme l'élément par sa catégorie, en tête de phrase.
            let c = document().element(id).unwrap().implantation.categorie();
            let m = &e.message;
            assert!(m.starts_with(char::is_uppercase), "en tête de phrase : {m}");
            assert!(
                m.to_lowercase()
                    .starts_with(&format!("{} n° {id}", c.nom())),
                "{m}"
            );
        }
    }
    // Une petite chose est vue AVEC ce qui l'entoure : la fenêtre d'un bloc
    // est cadrée comme une boîte d'au moins deux fois DEMI_CADRAGE_MIN.
    let mut e = monde();
    e.aller_a(Destination::Element(FENETRE_HAUTE));
    let b = emprise(&e, FENETRE_HAUTE);
    let c = coins(b);
    let centre: [f32; 3] = std::array::from_fn(|k| (c[0][k] + c[7][k]) / 2.0);
    let d = (0..3)
        .map(|k| (e.vue.position[k] - centre[k]).powi(2))
        .sum::<f32>()
        .sqrt();
    let r = (3.0f32).sqrt() * DEMI_CADRAGE_MIN;
    assert!(
        d > r * 1.5,
        "l'œil recule pour voir autour : {d} contre {r}"
    );
}

/// **En orbite, un élément montré devient le PIVOT** : on tourne autour de
/// ce qu'on vient de montrer, cadré entier comme en vol — la caméra garde le
/// pilotage qu'on avait choisi.
#[test]
fn en_orbite_un_element_montre_devient_le_pivot() {
    use tf_render::controles::Orbite;
    for id in MONTRABLES {
        let mut e = monde();
        e.aspect_de_l_image = 1.5;
        let (o, v) = Orbite::autour(&e.vue, [5.0, 70.0, 5.0]).unwrap();
        e.orbite = Some(o);
        e.vue = v;
        e.aller_a(Destination::Element(id));
        let b = emprise(&e, id);
        let c = coins(b);
        let centre: [f32; 3] = std::array::from_fn(|k| (c[0][k] + c[7][k]) / 2.0);
        let o = e.orbite.expect("toujours en orbite");
        assert_eq!(o.pivot, centre, "n° {id} : son centre est le pivot");
        assert_eq!(e.vue, o.vue(e.vue.cap, e.vue.pente));
        let cam = e.camera(&modele());
        dans_l_image(&cam, b, 1.5).unwrap_or_else(|m| panic!("n° {id} : {m}"));
    }
}

/// **En plan, un élément se montre au plan du niveau qui le PORTE** : un
/// mur au niveau où il est posé, le plancher de l'étage à l'étage (il est sa
/// dalle), la porte au sol, le toit aux combles — et la fenêtre haute, que
/// la coupe du sol ôterait et que le plancher de l'étage cacherait, à un plan
/// posé à sa base, sans niveau. Dans tous les cas, la coupe laisse voir sa
/// couche du bas (`Coupe::laisse_voir`), et ses coins sont dans l'image, à
/// toutes les proportions et sous un plan tourné.
#[test]
fn en_plan_un_element_se_montre_au_niveau_qui_le_porte() {
    let attendus = [
        (MUR_DU_SOL, Some("Sol")),
        (MUR_DE_L_ETAGE, Some("Étage")),
        (PLANCHER_DE_L_ETAGE, Some("Étage")),
        (FENETRE_HAUTE, None),
        (PORTE, Some("Sol")),
        (TOIT, Some("Combles")),
    ];
    for cap in [CAP_NORD, 0.3] {
        for aspect in [16.0 / 9.0, 0.6] {
            for (id, niveau) in attendus {
                let mut e = monde();
                e.aspect_de_l_image = aspect;
                e.activer_niveau(2);
                e.en_plan = Some(VuePlan {
                    centre: [100.0, -50.0],
                    demi: 300.0,
                    cap,
                });
                e.aller_a(Destination::Element(id));
                let b = emprise(&e, id);
                let au_niveau = e.niveau_du_plan().map(|i| e.niveaux.liste[i].nom.as_str());
                assert_eq!(au_niveau, niveau, "élément n° {id}");
                match niveau {
                    Some(n) => assert!(
                        e.message.contains(&format!("au plan de « {n} »")),
                        "{}",
                        e.message
                    ),
                    None => {
                        assert_eq!(e.plan.y, b.min.y, "le plan se pose à sa base");
                        assert!(e.message.contains("aucun niveau"), "{}", e.message);
                    }
                }
                let coupe = Coupe::horizontale(e.hauteur_de_coupe().unwrap());
                assert!(
                    coupe.laisse_voir([b.min.x, b.min.y, b.min.z]),
                    "la coupe laisse voir le bas de l'élément n° {id}"
                );
                let cam = e.camera(&modele());
                dans_l_image(&cam, b, aspect)
                    .unwrap_or_else(|m| panic!("n° {id}, cap {cap}, {aspect} : {m}"));
                let p = e.en_plan.unwrap();
                assert_eq!(p.cap, cap, "le plan garde son orientation");
                assert!(p.demi < 300.0, "et zoome sur lui : {}", p.demi);
            }
        }
    }
}

/// **Le vol COUPÉ suit la même règle que le plan** — la coupe 3D est la
/// coupe du plan, appliquée au vol : sans elle, un élément de l'étage serait
/// ôté par la coupe du sol.
#[test]
fn le_vol_coupe_suit_la_regle_du_plan() {
    let mut e = monde();
    e.activer_niveau(0);
    e.coupe_3d = true;
    e.aller_a(Destination::Element(MUR_DE_L_ETAGE));
    assert!(e.en_plan.is_none(), "on reste en vol");
    assert_eq!(e.niveau_du_plan(), Some(1), "au niveau de l'étage");
    assert!(
        e.message.contains("au plan de « Étage »"),
        "le message dit quel plan la montre : {}",
        e.message
    );
    let b = emprise(&e, MUR_DE_L_ETAGE);
    dans_l_image(&e.camera(&modele()), b, e.aspect_de_l_image).unwrap();
}

/// **En élévation, un élément se montre ENTIER, et rien devant lui** : la
/// coupe passe une demi-couche devant sa face la plus proche — elle n'ôte
/// aucun point de lui, et ôte tout ce qui est plus près de l'œil. Le regard
/// ne change pas (c'est la façade qu'on a choisie), les niveaux non plus, et
/// ses coins sont dans l'image. Coupe 3D allumée ou non : l'élévation est sa
/// PROPRE coupe, et le message ne nomme aucun plan.
#[test]
fn en_elevation_un_element_se_montre_entier_et_rien_devant() {
    let avec_et_sans = CARDINAUX.into_iter().flat_map(|r| [(r, false), (r, true)]);
    for (regard, coupe_3d) in avec_et_sans {
        for id in MONTRABLES {
            let mut e = monde();
            e.activer_niveau(1);
            e.coupe_3d = coupe_3d;
            e.en_elevation = VueElevation::nouvelle([500.0, 0.0, 500.0], 1000.0, regard);
            let plan = e.plan;
            e.aller_a(Destination::Element(id));
            assert!(
                !e.message.contains("plan"),
                "n° {id} vers {} : aucun plan ne la montre — {}",
                regard.nom(),
                e.message
            );
            let el = e.en_elevation.expect("toujours en élévation");
            assert_eq!(el.regard(), regard, "le regard ne change pas");
            assert_eq!(e.plan, plan, "les niveaux ne bougent pas");
            let b = emprise(&e, id);
            let cam = e.camera(&modele());
            let coupe = cam.coupe.expect("une élévation est coupée");
            for c in coins(b) {
                assert!(
                    !coupe.ote(c),
                    "n° {id} vers {} : le coin {c:?} est ôté",
                    regard.nom()
                );
            }
            assert!(
                cases(b).into_iter().all(|q| coupe.laisse_voir(q)),
                "n° {id} vers {} : une case est ôtée",
                regard.nom()
            );
            // La coupe est à une demi-couche de la face la plus proche.
            let k = regard.axe();
            let pas = regard.pas()[k] as f32;
            let proche = if pas > 0.0 {
                [b.min.x, b.min.y, b.min.z][k] as f32
            } else {
                [b.max.x, b.max.y, b.max.z][k] as f32 + 1.0
            };
            assert!(
                ((proche - cam.oeil[k]) * pas - 0.5).abs() < 1e-4,
                "n° {id} vers {} : coupe en {} pour une face en {proche}",
                regard.nom(),
                cam.oeil[k]
            );
            dans_l_image(&cam, b, e.aspect_de_l_image)
                .unwrap_or_else(|m| panic!("n° {id} vers {} : {m}", regard.nom()));
        }
    }
}

/// **Une note se montre de SON côté** : en vol, l'œil est du côté de sa
/// face et sa pointe près du centre de l'image ; en élévation, une note sur
/// une face verticale se regarde en face — c'est fait pour être lu de là —,
/// sans que la coupe ôte sa pointe ; une note sur un dessus laisse
/// l'élévation regarder où elle regardait. Et elle est CHOISIE, outil Note
/// en main, son texte dans la fiche.
#[test]
fn une_note_se_montre_de_son_cote() {
    for i in 0..2 {
        let mut e = monde();
        e.mode = Mode::Edition;
        e.aller_a(Destination::Note(i));
        let n = e.notes.liste()[i].clone();
        assert_eq!(e.note_choisie, Some(i));
        assert_eq!((e.mode, e.outil), (Mode::Conception, Outil::Note));
        assert_eq!(e.saisie_de_note, n.texte);
        let cam = e.camera(&modele());
        let pointe = n.pointe();
        let normale = n.face.pas().map(|v| v as f32);
        let vers_l_oeil: f32 = (0..3).map(|k| (cam.oeil[k] - pointe[k]) * normale[k]).sum();
        assert!(
            vers_l_oeil > 0.0,
            "l'œil est du côté de la face {}",
            n.face.nom()
        );
        let p = cam.projeter(pointe, e.aspect_de_l_image).unwrap();
        assert!(
            p[0].abs() < 0.35 && p[1].abs() < 0.35,
            "la pointe près du centre : {p:?}"
        );
    }

    // En élévation : une face verticale se regarde en face, d'où qu'on
    // regardait.
    for regard in CARDINAUX {
        let mut e = monde();
        e.en_elevation = VueElevation::nouvelle([0.0, 70.0, 0.0], 30.0, regard);
        e.aller_a(Destination::Note(0));
        let n = e.notes.liste()[0].clone();
        let el = e.en_elevation.unwrap();
        assert_eq!(el.regard(), n.face.opposee(), "depuis {}", regard.nom());
        let cam = e.camera(&modele());
        assert!(
            !cam.coupe.unwrap().ote(n.pointe()),
            "la coupe n'ôte pas la pointe"
        );
        let p = cam.projeter(n.pointe(), e.aspect_de_l_image).unwrap();
        assert!(p[0].abs() < 0.35 && p[1].abs() < 0.35, "{p:?}");

        // Une note sur un dessus : le regard reste.
        let mut e = monde();
        e.en_elevation = VueElevation::nouvelle([0.0, 70.0, 0.0], 30.0, regard);
        e.aller_a(Destination::Note(1));
        assert_eq!(e.en_elevation.unwrap().regard(), regard);
        // … et elle se montre quand même : devant la coupe, près du centre.
        let n = e.notes.liste()[1].clone();
        let cam = e.camera(&modele());
        assert!(
            !cam.coupe.unwrap().ote(n.pointe()),
            "depuis {} : la coupe n'ôte pas la pointe",
            regard.nom()
        );
        let p = cam.projeter(n.pointe(), e.aspect_de_l_image).unwrap();
        assert!(
            p[0].abs() < 0.25 && p[1].abs() < 0.25,
            "depuis {} : {p:?}",
            regard.nom()
        );
    }
}

/// **Une note se lit de SON côté, quelle que soit sa face — et l'on voit
/// aussi le bloc qui la porte.** De trois quarts seulement, une note posée
/// sur une face nord se verrait par le dos du bloc ; de face seulement, on
/// ne verrait que la face, rien qui dise à quoi elle tient. Les six faces,
/// chacune croisée à la position de l'œil : il est du côté de la face de la
/// note, et d'au moins une autre face de la case.
#[test]
fn une_note_se_lit_de_son_cote_sur_chaque_face() {
    let case = bp(5, 66, 0);
    for face in DIRECTIONS {
        let mut e = monde();
        let i = e.notes.ajouter(case, face, [0, 0], "ici").unwrap();
        e.aller_a(Destination::Note(i));
        let cam = e.camera(&modele());
        // L'œil voit une face de la case s'il est du côté où elle regarde,
        // au-delà de son plan.
        let voit = |f: Direction| {
            let k = f.axe();
            let s = f.pas()[k] as f32;
            let plan = [case.x, case.y, case.z][k] as f32 + if s > 0.0 { 1.0 } else { 0.0 };
            s * (cam.oeil[k] - plan) > 0.0
        };
        assert!(voit(face), "la face {} se voit", face.nom());
        let autres: Vec<&str> = DIRECTIONS
            .into_iter()
            .filter(|&f| f != face && voit(f))
            .map(Direction::nom)
            .collect();
        assert!(
            !autres.is_empty(),
            "note sur la face {} : on voit aussi le bloc, pas la face seule",
            face.nom()
        );
        let pointe = e.notes.liste()[i].pointe();
        let p = cam.projeter(pointe, e.aspect_de_l_image).unwrap();
        assert!(
            p[0].abs() < 0.35 && p[1].abs() < 0.35,
            "{}, {p:?}",
            face.nom()
        );
    }
}

/// **Une rubrique de types porte le nom de sa catégorie, au pluriel, en
/// tête de phrase** — la catégorie la nomme : une catégorie de plus aura son
/// titre, ou ce test dira laquelle n'en a pas.
#[test]
fn une_rubrique_de_types_porte_le_nom_de_sa_categorie() {
    for c in Categorie::TOUTES {
        let titre = Rubrique::Types(c).titre();
        assert_eq!(titre.to_lowercase(), format!("{}s", c.nom()), "{c:?}");
        assert!(titre.starts_with(char::is_uppercase), "{titre}");
    }
}

/// Deux éléments assez GRANDS pour qu'aucun cadrage ne bute sur le zoom le
/// plus serré (`DEMI_PLAN`) : un mur de vingt et un blocs sur huit de haut,
/// une dalle de vingt et un sur treize.
fn grands() -> (Etat, [u64; 2]) {
    let mut e = monde();
    let ow = Dimension::Overworld;
    let doc = Document {
        prochain: 3,
        types: vec![
            type_(1, "Grand mur", Categorie::Mur, |g| {
                if let Gabarit::Mur(m) = g {
                    m.hauteur = 8;
                }
            }),
            type_(2, "Grande dalle", Categorie::Dalle, |_| {}),
        ],
        elements: vec![
            element(
                1,
                1,
                ow.clone(),
                Implantation::Mur {
                    points: vec![[0, 0], [20, 0]],
                    ferme: false,
                    base: 64,
                },
            ),
            element(
                2,
                2,
                ow,
                Implantation::Dalle {
                    points: rectangle(0, 0, 20, 12),
                    haut: 63,
                },
            ),
        ],
    };
    e.suivre_elements(Elements {
        doc: Arc::new(doc),
        erreur: None,
        version: 2,
    });
    (e, [1, 2])
}

/// **Ce qui se montre est AU CENTRE, et tient les quatre cinquièmes de
/// l'image** — en plan et en élévation, où la projection est exacte : la
/// boîte agrandie à `DEMI_CADRAGE_MIN` autour de son centre (on la voit avec
/// ce qui l'entoure) va jusqu'à `1 / MARGE` sur l'axe de l'image qui la
/// serre le plus, et pas au-delà sur l'autre. Un mur large, une dalle
/// profonde, deux proportions d'image, un plan tourné, quatre façades :
/// l'axe qui serre change — le test exige qu'il ait été la largeur ET la
/// hauteur —, la règle non. En vol, le centre de la boîte est celui de
/// l'image.
#[test]
fn ce_qui_se_montre_est_au_centre_et_tient_les_quatre_cinquiemes() {
    // Le centre de la boîte, et les coins de celle que le cadrage tient.
    let cadre = |b: BBox| {
        let c = coins(b);
        let centre: [f32; 3] = std::array::from_fn(|k| (c[0][k] + c[7][k]) / 2.0);
        let demi: [f32; 3] =
            std::array::from_fn(|k| ((c[7][k] - c[0][k]) / 2.0).max(DEMI_CADRAGE_MIN));
        let tenus: [[f32; 3]; 8] = std::array::from_fn(|i| {
            std::array::from_fn(|k| {
                let s = if (i >> k) & 1 == 1 { 1.0 } else { -1.0 };
                centre[k] + s * demi[k]
            })
        });
        (centre, tenus)
    };
    // Où la caméra met ce centre, et jusqu'où vont ces coins sur chaque axe
    // de l'image.
    let mesure = |e: &Etat, b: BBox| {
        let cam = e.camera(&modele());
        let (centre, tenus) = cadre(b);
        let c = cam.projeter(centre, e.aspect_de_l_image).unwrap();
        let mut loin = [0f32; 2];
        for q in tenus {
            let p = cam.projeter(q, e.aspect_de_l_image).unwrap();
            for k in 0..2 {
                loin[k] = loin[k].max(p[k].abs());
            }
        }
        (c, loin)
    };
    let (base, ids) = grands();
    let mut serre = std::collections::BTreeSet::new();
    for aspect in [16.0 / 9.0, 0.6] {
        for id in ids {
            let b = emprise(&base, id);
            let mut vues: Vec<(String, Etat)> = Vec::new();
            for cap in [CAP_NORD, 0.3] {
                let mut e = base.clone();
                e.activer_niveau(0);
                e.en_plan = Some(VuePlan {
                    centre: [100.0, -50.0],
                    demi: 300.0,
                    cap,
                });
                vues.push((format!("plan au cap {cap}"), e));
            }
            for regard in CARDINAUX {
                let mut e = base.clone();
                e.en_elevation = VueElevation::nouvelle([500.0, 0.0, 500.0], 1000.0, regard);
                vues.push((format!("élévation vers {}", regard.nom()), e));
            }
            for (vue, mut e) in vues {
                e.aspect_de_l_image = aspect;
                e.aller_a(Destination::Element(id));
                let (c, loin) = mesure(&e, b);
                assert!(
                    c[0].abs() < 1e-3 && c[1].abs() < 1e-3,
                    "n° {id}, {vue}, {aspect} : le centre tombe en {c:?}"
                );
                assert!(
                    (loin[0].max(loin[1]) - 1.0 / MARGE).abs() < 1e-3,
                    "n° {id}, {vue}, {aspect} : la boîte va jusqu'à {loin:?}"
                );
                serre.insert(if loin[0] >= loin[1] {
                    "largeur"
                } else {
                    "hauteur"
                });
            }
        }
    }
    assert_eq!(
        serre.len(),
        2,
        "la largeur ET la hauteur ont serré : {serre:?}"
    );

    for aspect in [16.0 / 9.0, 0.6] {
        for id in MONTRABLES {
            let mut e = monde();
            e.aspect_de_l_image = aspect;
            e.aller_a(Destination::Element(id));
            let (c, _) = mesure(&e, emprise(&e, id));
            assert!(
                c[0].abs() < 1e-3 && c[1].abs() < 1e-3,
                "n° {id} en vol, {aspect} : le centre tombe en {c:?}"
            );
        }
    }
}

/// **Une image sans proportions cadre comme un carré** — une fenêtre
/// réduite rend une image de zéro pixel, dont le rapport n'est pas un
/// nombre (0/0), est infini (w/0) ou nul (0/h). Le cadrage ne s'en sert
/// pas : en vol, en plan comme en élévation, la caméra reste FINIE et la
/// boîte tient dans une image carrée.
#[test]
fn une_image_sans_proportions_cadre_comme_un_carre() {
    for aspect in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        for vue in ["vol", "plan", "élévation"] {
            let mut e = monde();
            match vue {
                "plan" => {
                    e.activer_niveau(0);
                    e.agir(Action::VueEnPlan);
                }
                "élévation" => {
                    e.en_elevation =
                        VueElevation::nouvelle([500.0, 0.0, 500.0], 1000.0, Direction::PlusZ)
                }
                _ => {}
            }
            e.aspect_de_l_image = aspect;
            e.aller_a(Destination::Element(MUR_DU_SOL));
            let cam = e.camera(&modele());
            assert!(
                cam.oeil.iter().all(|v| v.is_finite()),
                "{vue}, {aspect} : l'œil en {:?}",
                cam.oeil
            );
            dans_l_image(&cam, emprise(&e, MUR_DU_SOL), 1.0)
                .unwrap_or_else(|m| panic!("{vue}, {aspect} : {m}"));
        }
    }
}

/// **Un quart de tour entamé ne s'achève pas sur la vue montrée** : la
/// molette enfoncée accumule jusqu'au seuil, et un clic du navigateur qui
/// montre autre chose repart de zéro — le geste visait l'autre façade.
/// Un geste ENTIER, lui, tourne toujours.
#[test]
fn un_quart_de_tour_entame_ne_s_acheve_pas_sur_la_vue_montree() {
    let presque = SEUIL_QUART_DE_TOUR * 0.6;
    for d in [Destination::Element(MUR_DU_SOL), Destination::Note(1)] {
        let mut e = monde();
        e.en_elevation = VueElevation::nouvelle([0.0, 70.0, 0.0], 30.0, Direction::PlusZ);
        e.tourner_vue(presque, 0.0);
        let regard = e.en_elevation.unwrap().regard();
        assert_eq!(regard, Direction::PlusZ, "pas encore un quart");
        e.aller_a(d);
        assert_eq!(
            e.en_elevation.unwrap().regard(),
            regard,
            "{d:?} garde la façade"
        );
        e.tourner_vue(presque, 0.0);
        assert_eq!(
            e.en_elevation.unwrap().regard(),
            regard,
            "{d:?} : le geste d'avant ne s'achève pas"
        );
        e.tourner_vue(presque, 0.0);
        assert_ne!(
            e.en_elevation.unwrap().regard(),
            regard,
            "{d:?} : un geste entier tourne"
        );
    }
}

/// **Le plan ne descend à un niveau que si la boîte atteint sa dalle** —
/// une fondation qui s'arrête deux blocs sous l'étage serait cachée sous
/// son plancher : elle se montre à un plan posé à sa base. Un bloc de plus,
/// et elle EST la dalle de l'étage. Un niveau tapé sous le fond du monde
/// porte ce qui est au fond, comme quand on l'active, et s'y reconnaît ; une
/// boîte sous le monde pose le plan au fond — là où il coupe, pas plus bas.
#[test]
fn le_plan_descend_au_niveau_dont_la_boite_atteint_la_dalle() {
    let boite = |y0, y1| BBox::new(bp(0, y0, 0), bp(3, y1, 3));
    // L'étage est à 70 : sa dalle, à 69.
    let mut e = monde();
    e.porter_le_plan_a(boite(66, 68));
    assert_eq!(
        e.niveau_du_plan(),
        None,
        "deux sous l'étage : sous son plancher"
    );
    assert_eq!((e.plan.actif, e.plan.y), (true, 66), "posé à sa base");
    let mut e = monde();
    e.porter_le_plan_a(boite(66, 69));
    assert_eq!(e.niveau_du_plan(), Some(1), "jusqu'à la dalle de l'étage");

    let mut e = monde();
    e.niveaux.liste.insert(0, niveau("Fond", -100));
    e.activer_niveau(1);
    e.porter_le_plan_a(boite(-64, -62));
    assert_eq!(e.niveaux.actif, 0, "le fond porte ce qui est au fond");
    assert_eq!(
        (e.plan.actif, e.plan.y),
        (true, PLAN_Y.0),
        "le plan au fond"
    );
    assert_eq!(e.niveau_du_plan(), Some(0), "qui s'y reconnaît");

    let mut e = monde();
    e.porter_le_plan_a(boite(-100, -90));
    assert_eq!(
        Some(e.plan.y),
        e.plan.hauteur(),
        "le plan posé est celui qui coupe"
    );
}

/// **Une instance de composant se montre comme un élément** — dans l'image,
/// au niveau qui la porte en plan.
#[test]
fn une_instance_se_montre() {
    let p = projet();
    let b = p.instances[0].boite(&p.definitions[0]);
    let mut e = monde();
    e.aller_a(Destination::Instance(2));
    dans_l_image(&e.camera(&modele()), b, e.aspect_de_l_image).unwrap();
    assert!(e.message.contains("Banc de chêne"), "{}", e.message);

    let mut e = monde();
    e.activer_niveau(2);
    e.agir(Action::VueEnPlan);
    e.aller_a(Destination::Instance(2));
    assert_eq!(e.niveau_du_plan(), Some(0), "posé à 64 : au sol");
    dans_l_image(&e.camera(&modele()), b, e.aspect_de_l_image).unwrap();
}

/// **Ce qui n'existe plus ne bouge rien, et le dit** — un numéro périmé
/// (le document a changé entre l'image et le clic), un élément d'une autre
/// dimension, un mur hors du monde.
#[test]
fn ce_qui_n_existe_plus_ne_bouge_rien_et_le_dit() {
    for d in [
        Destination::Niveau(9),
        Destination::Vue(9),
        Destination::Type(99),
        Destination::Element(99),
        Destination::Element(MUR_DU_NETHER),
        Destination::Element(MUR_HORS_DU_MONDE),
        Destination::Definition(99),
        Destination::Instance(99),
        Destination::Instance(3),
        Destination::Note(9),
    ] {
        let mut e = monde();
        e.message.clear();
        let avant = e.clone();
        e.aller_a(d);
        assert_eq!(e.cadrage(), avant.cadrage(), "{d:?}");
        assert_eq!((e.mode, e.outil), (avant.mode, avant.outil), "{d:?}");
        assert_eq!(e.composant_choisi, avant.composant_choisi, "{d:?}");
        assert_eq!(e.note_choisie, avant.note_choisie, "{d:?}");
        for c in Categorie::TOUTES {
            assert_eq!(e.type_en_main(c).id, avant.type_en_main(c).id, "{d:?}");
        }
        assert!(!e.message.is_empty(), "{d:?} : le message le dit");
    }
}

/// **Le cadrage lit les proportions de la dernière image** : la visée les
/// relève à chaque image, et un cadrage demandé hors d'elle — un clic du
/// navigateur — s'y règle.
#[test]
fn le_cadrage_lit_les_proportions_de_la_derniere_image() {
    let mut e = monde();
    let cam = e.camera(&modele());
    e.relever_vise(&cam, 0.5, None, 64.0, &|_| false);
    assert_eq!(e.aspect_de_l_image, 0.5);
    e.agir(Action::VueEnPlan);
    e.aller_a(Destination::Element(MUR_DU_SOL));
    // Un mur de onze blocs d'est en ouest, nord en haut, dans une image
    // deux fois plus haute que large : c'est la LARGEUR qui décide.
    let b = emprise(&e, MUR_DU_SOL);
    let cam = e.camera(&modele());
    dans_l_image(&cam, b, 0.5).unwrap();
    let p = e.en_plan.unwrap();
    assert!(
        p.demi * 0.5 >= 5.5,
        "le mur tient en largeur : demi {}",
        p.demi
    );
}
