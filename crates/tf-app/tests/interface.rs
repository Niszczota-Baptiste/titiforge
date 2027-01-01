//! **Que l'interface sache dessiner ce que le moteur déclare.**
//!
//! Aucune fenêtre : egui tourne sans surface, et c'est ce qui rend ces
//! propriétés vérifiables. Elles portent toutes sur la MÊME couture — le
//! formulaire se génère depuis le descripteur — et sur la faute qui la ruine :
//! *un type de paramètre déclaré sans champ pour le saisir*. Dans
//! `ExeWorldEdit`, `blocklist`, `pattern` et `mask` retombaient sur la case de
//! texte par défaut ; « Remplacer » et « Mélange » ne pouvaient pas
//! fonctionner, et rien à l'écran ne le disait.

use tf_app::etat::{Atelier, Etat, Note};
use tf_app::interface::{champ, Aide};
use tf_app::nuancier::Nuancier;
use tf_ops::catalogue::{descripteur, Param, Saisie, Valeur, OPS};
use tf_world::coords::BlockPos;

/// Fait tourner une image d'interface sans surface ni GPU.
fn dessiner(f: impl FnOnce(&mut egui::Ui)) {
    dessiner_avec(egui::RawInput::default(), f);
}

/// La même, avec une entrée donnée — des touches, du texte tapé.
fn dessiner_avec(entree: egui::RawInput, f: impl FnOnce(&mut egui::Ui)) {
    // `run` prend un `FnMut` — il peut rendre plusieurs images. La fermeture
    // de l'appelant, elle, ne sert qu'une fois : on la met dans une `Option`
    // plutôt que de la lui faire cloner.
    let mut une_fois = Some(f);
    let ctx = egui::Context::default();
    // La sortie décrit ce qu'il faudrait afficher ; ici on ne dessine pas.
    let _ = ctx.run(entree, |ctx| {
        if let Some(g) = une_fois.take() {
            egui::CentralPanel::default().show(ctx, g);
        }
    });
}

/// Une valeur du bon genre pour chaque saisie.
///
/// Le `match` est EXHAUSTIF : ajouter une variante à `Saisie` casse la
/// compilation de ce fichier, donc personne ne peut en ajouter une sans
/// passer par le test qui exige son champ.
fn valeur_neutre(s: Saisie) -> Valeur {
    match s {
        Saisie::Bloc | Saisie::Biome => Valeur::Texte(String::new()),
        Saisie::Melange | Saisie::Bandes => Valeur::Melange(vec![(1, "minecraft:stone".into())]),
        Saisie::Entier { min, .. } => Valeur::Entier(min.max(0)),
        Saisie::Vecteur | Saisie::Point => Valeur::Vecteur([0; 3]),
        Saisie::Direction => Valeur::Direction(tf_world::selection::Direction::PlusX),
        Saisie::Transformation => Valeur::Transformation(None),
        Saisie::Choix(mots) => Valeur::texte(mots.first().copied().unwrap_or("")),
        Saisie::Directrice => Valeur::Directrice(Default::default()),
    }
}

/// **Chaque genre de paramètre a son champ.** Un repli muet sur une case de
/// texte est pire qu'un refus visible : la chaîne part telle quelle vers une
/// opération qui attend autre chose.
#[test]
fn chaque_saisie_a_son_champ() {
    for s in Saisie::TOUTES {
        let p = Param {
            nom: "essai",
            label: "Essai",
            saisie: s,
            defaut: None,
        };
        let mut v = valeur_neutre(s);
        let mut dessine = false;
        let n = Nuancier::default();
        let aide = Aide {
            nuancier: &n,
            vise: None,
            vignettes: &Default::default(),
            couleurs: &Default::default(),
            points: Default::default(),
        };
        dessiner(|ui| dessine = champ(ui, &p, &mut v, aide));
        assert!(dessine, "la saisie {s:?} n'a pas de champ");
    }
}

/// Et le même contrôle sur les paramètres RÉELS du catalogue, avec la valeur
/// que l'atelier leur donne : c'est le chemin que l'utilisateur emprunte.
#[test]
fn chaque_parametre_du_catalogue_se_dessine() {
    let mut a = Atelier::default();
    for d in OPS {
        assert!(a.choisir(d.id));
        for p in d.params {
            let mut v = a.valeur(p.nom);
            let mut dessine = false;
            let n = Nuancier::default();
            let aide = Aide {
                nuancier: &n,
                vise: None,
                vignettes: &Default::default(),
                couleurs: &Default::default(),
                points: Default::default(),
            };
            dessiner(|ui| dessine = champ(ui, p, &mut v, aide));
            assert!(dessine, "« {} » / {} ne se dessine pas", d.id, p.nom);
        }
    }
}

/// **Une valeur du mauvais genre ne se dessine pas, et surtout ne se réécrit
/// pas.** Convertir en silence est ce qui a fait planter « Naturaliser →
/// Personnalisé » : l'inspecteur envoyait un objet là où l'opération attendait
/// une chaîne.
#[test]
fn une_valeur_du_mauvais_genre_ne_se_dessine_pas() {
    let p = Param {
        nom: "bloc",
        label: "Bloc",
        saisie: Saisie::Bloc,
        defaut: None,
    };
    let mut v = Valeur::Entier(42);
    let mut dessine = true;
    let n = Nuancier::default();
    let aide = Aide {
        nuancier: &n,
        vise: None,
        vignettes: &Default::default(),
        couleurs: &Default::default(),
        points: Default::default(),
    };
    dessiner(|ui| dessine = champ(ui, &p, &mut v, aide));
    assert!(!dessine);
    assert_eq!(v, Valeur::Entier(42), "la valeur a été réécrite en silence");
}

/// **Une opération qui n'appartient pas à l'outil affiché.** Dans
/// `ExeWorldEdit`, l'état de départ était `tool: 'select'` et
/// `operation: 'set'`, deux constantes indépendantes : la liste a fini par
/// afficher « Copier » pendant que le bouton disait « Remplir ». L'atelier
/// s'ouvre donc sur une opération DU catalogue, jamais sur un nom recopié.
#[test]
fn l_atelier_s_ouvre_sur_une_operation_du_catalogue() {
    let a = Atelier::default();
    assert_eq!(a.op(), OPS[0].id);
    assert_eq!(a.descripteur().id, a.op());
    // Et ses paramètres sont ceux de CETTE opération.
    for (nom, _) in a.params.iter() {
        assert!(a.descripteur().param(nom).is_some());
    }
}

/// Changer d'opération repart des défauts : garder les valeurs de la
/// précédente donnerait un formulaire qui ment, et `normaliser` refuserait de
/// toute façon ce qui ne lui appartient pas.
#[test]
fn choisir_une_operation_repart_de_ses_defauts() {
    let mut a = Atelier::default();
    assert!(a.choisir("lisser"));
    a.params.poser("rayon", Valeur::Entier(9));
    assert!(a.choisir("creuser"));
    assert_eq!(a.op(), "creuser");
    assert!(
        a.params.get("rayon").is_none(),
        "un paramètre étranger a survécu"
    );
    assert_eq!(a.params.get("epaisseur"), Some(&Valeur::Entier(1)));
    // Un identifiant inconnu ne change RIEN — l'atelier reste valide.
    assert!(!a.choisir("pousser-tirer"));
    assert_eq!(a.op(), "creuser");
}

/// Le verdict dit ce qui manque plutôt que de griser un bouton sans raison.
#[test]
fn le_verdict_nomme_ce_qui_bloque() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert!(e.atelier.choisir("remplacer"));

    // Pas de sélection, et deux paramètres obligatoires vides.
    let notes = e.atelier.verdict(None);
    assert!(notes.iter().any(|n| n.bloque()));
    assert!(
        notes.iter().any(|n| n.texte().contains("sélection")),
        "{notes:?}"
    );

    // Avec la sélection et les blocs, plus rien ne bloque.
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(15, 15, 15));
    e.atelier
        .params
        .poser("de", Valeur::texte("minecraft:stone"));
    e.atelier
        .params
        .poser("vers", Valeur::texte("minecraft:dirt"));
    let resume = e.resume_selection();
    let notes = e.atelier.verdict(resume.as_ref());
    assert!(!notes.iter().any(|n| n.bloque()), "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.texte().contains("sections entières")),
        "le coût doit être annoncé : {notes:?}"
    );
}

/// **Ce qui matérialise toute la sélection l'ANNONCE avant de commencer.**
/// `vec![]` n'échoue pas gentiment : une allocation refusée ABANDONNE le
/// processus, et l'éditeur disparaîtrait avec le travail en cours.
#[test]
fn creuser_annonce_ce_qu_il_materialise_et_refuse_l_impossible() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert!(e.atelier.choisir("//hollow"));
    assert_eq!(e.atelier.op(), "creuser");

    // Gros mais tenable : 128³ cases à 12 octets.
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(127, 127, 127));
    let r = e.resume_selection();
    let notes = e.atelier.verdict(r.as_ref());
    assert!(!notes.iter().any(|n| n.bloque()), "{notes:?}");
    let att = notes
        .iter()
        .find(|n| matches!(n, Note::Attention(_)))
        .expect("le coût doit être annoncé");
    assert!(att.texte().contains("matérialise"), "{}", att.texte());
    assert!(att.texte().contains("Mo") || att.texte().contains("Go"));

    // Démesuré : refusé, en disant le plafond — jamais tenté.
    e.selection.poser_coin2(BlockPos::new(2047, 2047, 2047));
    let r = e.resume_selection();
    let notes = e.atelier.verdict(r.as_ref());
    assert!(
        notes.iter().any(|n| n.bloque()),
        "une sélection de 8 milliards de cases doit être refusée : {notes:?}"
    );
}

/// Une opération à portée `Colonne` ne peut pas promettre l'étage palette. Le
/// panneau doit le dire au lieu d'afficher un compte de sections qui ne
/// s'appliquera pas.
#[test]
fn une_operation_par_colonne_ne_promet_pas_l_etage_palette() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(15, 15, 15));
    let r = e.resume_selection();

    assert!(e.atelier.choisir("naturaliser"));
    let notes = e.atelier.verdict(r.as_ref());
    assert!(
        notes.iter().any(|n| n.texte().contains("COLONNE")),
        "{notes:?}"
    );
    // Et surtout, PAS le compte de sections : il ne s'appliquera pas, et un
    // chiffre juste au mauvais endroit est un chiffre faux.
    assert!(
        !notes
            .iter()
            .any(|n| n.texte().contains("sections entières")),
        "promesse intenable : {notes:?}"
    );

    assert!(e.atelier.choisir("poser"));
    let notes = e.atelier.verdict(r.as_ref());
    assert!(
        notes
            .iter()
            .any(|n| n.texte().contains("sections entières")),
        "{notes:?}"
    );
}

/// La palette montre bien quelque chose, et le descripteur porte de quoi
/// l'afficher. Un bouton sans texte est un bouton qu'on ne clique pas.
#[test]
fn la_palette_a_de_quoi_s_afficher() {
    for d in OPS {
        assert!(!d.label.is_empty());
        assert!(!d.resume.is_empty());
        assert!(d.resume.len() > 20, "« {} » : résumé trop court", d.id);
        assert!(descripteur(d.id).is_some());
    }
}

/// Un champ de bloc qui a le focus, puis « Entrée » : ce qu'il contient après.
fn taper_entree(texte: &str, n: &Nuancier, vise: Option<&str>) -> String {
    use tf_app::interface::champ_de_bloc;
    let ctx = egui::Context::default();
    let id = egui::Id::new("essai-bloc");
    let mut s = texte.to_string();
    let aide = Aide {
        nuancier: n,
        vise,
        vignettes: &Default::default(),
        couleurs: &Default::default(),
        points: Default::default(),
    };
    let image = |entree: egui::RawInput, s: &mut String| {
        let _ = ctx.run(entree, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                champ_de_bloc(ui, id, s, aide, 200.0);
            });
        });
    };
    ctx.memory_mut(|m| m.request_focus(id));
    image(egui::RawInput::default(), &mut s);
    let mut entree = egui::RawInput::default();
    entree.events.push(egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    });
    image(entree, &mut s);
    s
}

/// **Entrée complète ce qui n'est pas encore un bloc** — et ne remplace pas
/// un identifiant exact tapé à la main par un voisin mieux classé.
#[test]
fn entree_complete_sans_remplacer_ce_qui_est_deja_un_bloc() {
    let mut n = Nuancier::new([
        "minecraft:stone",
        "minecraft:oak_stairs",
        "minecraft:stone_bricks",
    ]);
    n.suivre_monde(
        0,
        ["minecraft:oak_stairs|facing=east,half=bottom,shape=straight,waterlogged=false"]
            .into_iter(),
        1,
    );
    assert_eq!(
        taper_entree("oak_st", &n, None),
        "minecraft:oak_stairs[facing=east,half=bottom,shape=straight,waterlogged=false]",
        "l'état que le jeu a écrit d'abord"
    );
    assert_eq!(
        taper_entree("stone", &n, None),
        "stone",
        "déjà un bloc connu"
    );
    assert_eq!(
        taper_entree("", &n, Some("minecraft:stone_bricks")),
        "minecraft:stone_bricks",
        "un champ vide prend le bloc visé"
    );
    assert_eq!(
        taper_entree("rien_de_tel", &n, None),
        "rien_de_tel",
        "sans proposition, le texte reste — et le champ dit qu'il est inconnu"
    );
}

/// **La fiche de l'outil Composant se dessine** — avec un document, une
/// définition choisie et une instance sous le réticule, et avec un document
/// illisible. Sans fenêtre : c'est l'interface entière qui passe.
#[test]
fn la_fiche_des_composants_se_dessine() {
    use tf_app::etat::{Etat, Outil};
    use tf_ops::composant::{Contenu, Definition, Instance, Projet};
    use tf_world::coords::BlockPos;
    let p = Projet {
        prochain: 3,
        definitions: vec![Definition {
            id: 1,
            nom: "fenêtre".into(),
            contenu: Contenu {
                taille: [3, 2, 1],
                palette: vec!["minecraft:glass".into()],
                cases: vec![0; 6],
                entites: Vec::new(),
            },
        }],
        instances: vec![Instance {
            id: 2,
            definition: 1,
            dim: tf_world::source::Dimension::Overworld,
            coin: BlockPos::new(0, 0, 0),
            transfo: Some(tf_blocks::Transfo::Rot90),
        }],
    };
    for erreur in [None, Some("document abîmé".to_string())] {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.mode = tf_render::controles::Mode::Conception;
        e.outil = Outil::Composant;
        e.editable = true;
        e.composant_choisi = Some(1);
        e.vise.case = Some(BlockPos::new(0, 0, 1));
        e.suivre_composants(tf_app::moteur::Composants {
            projet: std::sync::Arc::new(p.clone()),
            erreur,
            version: 1,
        });
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            tf_app::interface::dessiner(ctx, &mut e);
        });
        assert!(e.demande.is_none(), "dessiner n'envoie rien tout seul");
    }
}

/// **Les échanges et la fiche de l'outil Coller se dessinent** — vide, puis
/// avec un presse-papiers dont la lecture a des remarques, venu d'un
/// Minecraft plus récent que le monde, et une liste de fichiers trouvés.
#[test]
fn les_echanges_et_la_fiche_coller_se_dessinent() {
    use tf_app::etat::{Etat, Outil, Trouve};
    use tf_app::moteur::PressePapiers;
    for plein in [false, true] {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.mode = tf_render::controles::Mode::Conception;
        e.outil = Outil::Coller;
        e.editable = true;
        e.selection.poser_coin1(BlockPos::new(0, 0, 0));
        e.selection.poser_coin2(BlockPos::new(4, 4, 4));
        let i = std::path::PathBuf::from("/jeu");
        e.situer_echanges(Some(i.clone()), None, Some(2975), Some("Ville"));
        e.echanges.trouves = vec![Trouve {
            chemin: i.join("schematics").join("porte.litematic"),
            nom: "porte.litematic".into(),
            octets: 12_345,
        }];
        if plein {
            e.suivre_presse(PressePapiers {
                taille: Some([5, 5, 5]),
                ancre: [0, 0, 0],
                source: "porte.litematic".into(),
                data_version: Some(3465),
                remarques: vec!["3 régions fusionnées en une boîte".into()],
                version: 1,
            });
        }
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            tf_app::interface::dessiner(ctx, &mut e);
        });
        assert!(e.demande.is_none(), "dessiner n'envoie rien tout seul");
        assert!(e.presse_plus_recente().is_some() == plein);
    }
}

/// **La fiche du type de mur se dessine, et DIT où en est le type** — sans
/// document, avec des types et un mur sous le curseur, avec des modifications
/// en attente, avec un document illisible. Dessiner n'envoie jamais rien.
#[test]
fn la_fiche_du_type_de_mur_se_dessine_et_dit_ou_en_est_le_type() {
    use tf_app::etat::Outil;
    use tf_ops::elements::{Document, Element, Gabarit, GabaritMur, Implantation, TypeElement};
    let colombage = Gabarit::Mur(GabaritMur {
        remplissage: "minecraft:oak_planks".into(),
        cadre: Some("minecraft:oak_log".into()),
        entraxe: 4,
        epaisseur: 1,
        hauteur: 4,
    });
    let mur = |id: u64, z: i32| Element {
        id,
        type_id: 1,
        dim: tf_world::source::Dimension::Overworld,
        monde: tf_world::coords::Height::MODERNE,
        implantation: Implantation::Mur {
            points: vec![[0, z], [10, z]],
            ferme: false,
            base: 64,
        },
    };
    let doc = Document {
        prochain: 4,
        types: vec![TypeElement {
            id: 1,
            nom: "Colombage".into(),
            gabarit: colombage.clone(),
        }],
        elements: vec![mur(2, 0), mur(3, 9)],
    };
    let neuf = || {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.mode = tf_render::controles::Mode::Conception;
        e.choisir_outil(Outil::Mur);
        e.editable = true;
        e
    };

    let mut e = neuf();
    let t = texte_affiche(&mut e);
    for attendu in [
        "Type de mur",
        "Mur de pierre · pas encore posé",
        "le premier tracé le crée",
        "aucun élément typé",
    ] {
        assert!(t.contains(attendu), "« {attendu} » manque : {t}");
    }
    assert!(e.demande.is_none(), "dessiner n'envoie rien tout seul");

    let mut e = neuf();
    e.suivre_elements(tf_app::moteur::Elements {
        doc: std::sync::Arc::new(doc.clone()),
        erreur: None,
        version: 1,
    });
    e.choisir_type(1);
    e.vise.case = Some(BlockPos::new(5, 65, 0));
    let t = texte_affiche(&mut e);
    for attendu in [
        "Colombage · 2 murs",
        "sous le curseur : mur n° 2 « Colombage »",
        "Prendre son type",
        "Dupliquer",
    ] {
        assert!(t.contains(attendu), "« {attendu} » manque : {t}");
    }
    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.hauteur = 6;
    }
    let t = texte_affiche(&mut e);
    for attendu in ["Mettre à jour · 2 murs", "2 murs à redessiner"] {
        assert!(t.contains(attendu), "« {attendu} » manque : {t}");
    }
    assert!(e.demande.is_none(), "dessiner n'envoie rien tout seul");

    let mut e = neuf();
    e.suivre_elements(tf_app::moteur::Elements {
        doc: std::sync::Arc::default(),
        erreur: Some("document des murs et dalles illisible : abîmé".into()),
        version: 1,
    });
    let t = texte_affiche(&mut e);
    assert!(t.contains("rien n'y sera écrit"), "{t}");
}

/// Le TEXTE que l'interface affiche, image faite — ce que l'œil lirait.
fn texte_affiche(e: &mut Etat) -> String {
    fn recueillir(s: &egui::Shape, t: &mut String) {
        match s {
            egui::Shape::Text(x) => {
                t.push_str(x.galley.text());
                t.push('\n');
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| recueillir(s, t)),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    let sortie = ctx.run(egui::RawInput::default(), |ctx| {
        tf_app::interface::dessiner(ctx, e);
    });
    let mut t = String::new();
    for s in &sortie.shapes {
        recueillir(&s.shape, &mut t);
    }
    t
}

/// **Sur le plan de référence, l'inspecteur dit la hauteur du PLAN** — pas une
/// hauteur déduite de la case visée : vue d'en dessous, la case est AU-DESSUS
/// du plan, et la déduire donnerait un plan d'un bloc trop haut. Il ne
/// propose pas non plus de casser : sous le plan, il n'y a que de l'air.
#[test]
fn l_inspecteur_dit_la_hauteur_du_plan_vu_d_en_dessous() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.plan = tf_app::etat::PlanDeReference { actif: true, y: 64 };
    let d_en_dessous = tf_render::Camera {
        oeil: [0.5, 40.0, 0.5],
        cible: [1.5, 41.0, 0.5],
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    };
    e.relever_vise(&d_en_dessous, 1.0, Some([0.0, 0.0]), 256.0, &|_| false);
    assert!(e.vise.sur_le_plan);
    assert_eq!(
        e.vise.case.map(|c| c.y),
        Some(64),
        "d'en dessous, la case est au-dessus"
    );
    let t = texte_affiche(&mut e);
    assert!(t.contains("plan de référence, y = 64"), "{t}");
    assert!(!t.contains("casser :"), "{t}");
    // Et son réglage reste à portée de main, dans la barre d'état — sans
    // ouvrir de menu : dans un monde vide, c'est lui qu'on vise.
    assert!(t.contains("plan  y 64"), "le réglage du plan : {t}");
}

/// Le texte affiché, avec l'endroit où il s'affiche — image faite.
fn textes_places(
    ctx: &egui::Context,
    e: &mut Etat,
    entree: egui::RawInput,
) -> Vec<(String, egui::Rect)> {
    fn recueillir(s: &egui::Shape, v: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Text(x) => v.push((x.galley.text().to_string(), s.visual_bounding_rect())),
            egui::Shape::Vec(l) => l.iter().for_each(|s| recueillir(s, v)),
            _ => {}
        }
    }
    let sortie = ctx.run(entree, |ctx| tf_app::interface::dessiner(ctx, e));
    let mut v = Vec::new();
    for s in &sortie.shapes {
        recueillir(&s.shape, &mut v);
    }
    v
}

/// **Les titres de section suivent l'allure du thème** : en casse de phrase
/// chez Apple, en capitales sur le site — la même phrase, écrite une fois à
/// l'appel. Un titre écrit en capitales à la source ne pourrait pas
/// redevenir « Sélection ».
#[test]
fn les_titres_de_section_suivent_l_allure_du_theme() {
    use tf_app::habit::Theme;
    for (theme, attendu, refuse) in [
        (Theme::Ardoise, "Sélection", "SÉLECTION"),
        (Theme::Graphite, "Sélection", "SÉLECTION"),
        (Theme::Nuit, "SÉLECTION", "Sélection"),
    ] {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.habit = theme;
        let t = texte_affiche(&mut e);
        assert!(t.lines().any(|l| l == attendu), "{theme:?} : {t}");
        assert!(!t.lines().any(|l| l == refuse), "{theme:?} : {t}");
    }
}

/// **Un clic sur la rangée du titre replie et déplie une section** — la
/// rangée entière, pas seulement le chevron : c'est la cible que la main
/// vise. « Échanges » est repliée d'abord : on ne l'ouvre pas à chaque geste.
#[test]
fn un_clic_sur_le_titre_deplie_puis_replie_la_section() {
    let ctx = egui::Context::default();
    // Sans animation : le dépliage est complet à l'image même du clic.
    ctx.style_mut(|s| s.animation_time = 0.0);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let format = ".schem (Sponge v2)";
    let montre = |v: &[(String, egui::Rect)]| v.iter().any(|(t, _)| t == format);

    let avant = textes_places(&ctx, &mut e, egui::RawInput::default());
    assert!(!montre(&avant), "Échanges est repliée d'abord");
    let (_, titre) = avant
        .iter()
        .find(|(t, _)| t == "Échanges")
        .expect("le titre de la section est affiché");
    let pos = titre.center();
    let cliquer = |ctx: &egui::Context, e: &mut Etat| {
        for presse in [true, false] {
            let entree = egui::RawInput {
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: presse,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            textes_places(ctx, e, entree);
        }
        textes_places(ctx, e, egui::RawInput::default())
    };
    assert!(
        montre(&cliquer(&ctx, &mut e)),
        "un clic sur le titre la déplie"
    );
    assert!(!montre(&cliquer(&ctx, &mut e)), "un second la replie");
    assert!(e.demande.is_none(), "replier n'envoie rien au moteur");
}

/// **Ce qui est choisi se lit** — la case active de la barre de blocs, sur
/// chaque thème, devant une scène claire comme sombre. `tests/habit.rs`
/// mesure « texte sur élément choisi » ; ceci vérifie que c'est bien la
/// paire que l'interface DESSINE. Elle écrivait l'ACCENT sur le voile
/// d'accent : 3,0:1 en Graphite, une paire que rien ne mesurait — vue sur
/// une capture, pas par un test.
#[test]
fn la_case_active_de_la_barre_se_lit_sur_chaque_theme() {
    use tf_app::habit::{composer, contraste, Theme};
    fn couleurs(s: &egui::Shape, v: &mut Vec<(String, egui::Color32)>) {
        match s {
            egui::Shape::Text(x) => {
                for section in &x.galley.job.sections {
                    v.push((x.galley.text().to_string(), section.format.color));
                }
            }
            egui::Shape::Vec(l) => l.iter().for_each(|s| couleurs(s, v)),
            _ => {}
        }
    }
    for theme in Theme::TOUS {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.habit = theme;
        assert_eq!(e.barre.active, 0);
        let ctx = egui::Context::default();
        // Deux images : une `Area` d'egui — la barre de blocs en est une —
        // passe sa PREMIÈRE à se mesurer, invisible.
        let mut sortie = None;
        for _ in 0..2 {
            sortie = Some(ctx.run(egui::RawInput::default(), |ctx| {
                tf_app::interface::dessiner(ctx, &mut e)
            }));
        }
        let sortie = sortie.expect("deux images");
        let mut v = Vec::new();
        for s in &sortie.shapes {
            couleurs(&s.shape, &mut v);
        }
        // La case 1 : son numéro, et le nom de son bloc.
        let nom = tf_app::gestes::nom_court(&e.barre.cases[0]);
        let p = e.palette();
        for texte in ["1", nom.as_str()] {
            let (_, couleur) = v
                .iter()
                .find(|(t, _)| t == texte)
                .unwrap_or_else(|| panic!("« {texte} » : la case 1 de la barre de blocs"));
            for derriere in [egui::Color32::WHITE, egui::Color32::BLACK] {
                let choisi = composer(p.voile(60), composer(p.panneau, derriere));
                let c = contraste(*couleur, choisi);
                assert!(
                    c >= 4.5,
                    "{theme:?} : « {texte} » de la case active = {c:.2}:1 (scène {derriere:?})"
                );
            }
        }
    }
}

/// **La fiche « Type d'ouverture » se dessine** : porte ou fenêtre, son bloc,
/// ses dimensions — et l'outil dit ce qu'il viserait. Une porte en pierre,
/// d'après le pack, se signale dans la fiche avant tout clic.
#[test]
fn la_fiche_du_type_d_ouverture_se_dessine() {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(tf_app::etat::Outil::Ouverture);
    e.editable = true;
    let t = texte_affiche(&mut e);
    for attendu in [
        "Porte ou fenêtre",
        "Type d'ouverture",
        "Porte de chêne · pas encore posé",
        "la première posée le crée",
        "bouchée par un bloc",
        "allège",
        "viser un mur typé",
        "aucun élément typé",
    ] {
        assert!(t.contains(attendu), "« {attendu} » manque : {t}");
    }
    assert!(e.demande.is_none(), "dessiner n'envoie rien tout seul");

    use std::collections::{BTreeMap, BTreeSet};
    let porte: BTreeMap<String, BTreeSet<String>> = [("half", "lower"), ("hinge", "left")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), BTreeSet::from([v.to_string()])))
        .collect();
    e.familles = tf_app::etat::Familles::depuis([("minecraft:oak_door", porte)]);
    if let tf_ops::elements::Gabarit::Ouverture(g) = &mut e.type_ouverture.gabarit {
        g.remplissage = Some("minecraft:stone".into());
    }
    let t = texte_affiche(&mut e);
    assert!(t.contains("n'est pas une porte d'après le pack"), "{t}");
}

/// **La bibliothèque se dessine, et DIT ce qu'elle montre** — vide, pleine,
/// une recherche qui ne trouve rien, une liste tronquée, et le rangement
/// ouvert avec le chemin où le plan ira. Dessiner n'envoie rien, et n'ouvre
/// aucun dossier.
#[test]
fn la_bibliotheque_se_dessine_et_dit_ce_qu_elle_montre() {
    use tf_app::bibliotheque::{Plan, Rayonnage};
    use tf_app::gestes::Action;
    use tf_app::moteur::PressePapiers;
    let plein = Rayonnage {
        plans: vec![Plan {
            relatif: "tours/donjon.schem".into(),
            chemin: "/biblio/tours/donjon.schem".into(),
            octets: 2048,
            modifie: std::time::UNIX_EPOCH,
        }],
        tronque: false,
    };
    let tronque = Rayonnage {
        tronque: true,
        ..plein.clone()
    };
    let cas: [(Rayonnage, &str, bool, &[&str]); 5] = [
        (
            Rayonnage::default(),
            "",
            false,
            &["aucun plan : Ctrl+P range"],
        ),
        (
            plein.clone(),
            "",
            false,
            &["donjon", "tours", "2 Ko", "1 plan"],
        ),
        (
            plein.clone(),
            "zzz",
            false,
            &["aucun plan ne répond à « zzz »", "0 sur 1"],
        ),
        (tronque, "", false, &["liste tronquée"]),
        (
            plein,
            "",
            true,
            &["Ranger le presse-papiers", "porte.schem", "5 × 4 × 3 blocs"],
        ),
    ];
    for (rayonnage, recherche, ranger, attendus) in cas {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.editable = true;
        e.dialogues_natifs = ranger;
        e.plans.racine = Some("/biblio".into());
        e.plans.rayonnage = rayonnage;
        e.plans.recherche = recherche.into();
        if ranger {
            e.suivre_presse(PressePapiers {
                taille: Some([5, 4, 3]),
                ancre: [0, 0, 0],
                source: "porte.litematic".into(),
                data_version: None,
                remarques: Vec::new(),
                version: 1,
            });
            e.agir(Action::RangerPlan);
        } else {
            // La section est repliée d'abord : la déplier comme Ctrl+P.
            e.plans.montrer = true;
        }
        let t = texte_affiche(&mut e);
        for a in attendus {
            assert!(t.contains(a), "« {a} » absent :\n{t}");
        }
        assert!(e.demande.is_none(), "dessiner n'envoie rien");
        assert!(e.ouvrir_dossier.is_none(), "dessiner n'ouvre rien");
        assert!(!e.plans.montrer, "le dépli se consomme");
    }
}

/// **La fiche du Texte dit ce qu'elle va poser AVANT le clic** — la taille
/// du texte en blocs et le nombre de blocs — ou ce qui l'empêche, dans les
/// mots de la police. Et taper dans son champ ne prend aucun outil : la
/// lettre « f » est un raccourci ailleurs.
#[test]
fn la_fiche_du_texte_dit_ce_qu_elle_va_poser() {
    use tf_app::etat::Outil;
    use tf_app::texte::Police;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Texte);
    e.reglage_texte.texte = "H".into();
    e.reglage_texte.hauteur = 12;
    e.reglage_texte.profondeur = 2;
    let r = e.raster_texte().unwrap().raster.clone();
    let t = texte_affiche(&mut e);
    let attendu = format!(
        "{} × 12 blocs · {} bloc(s) posé(s)",
        r.largeur,
        2 * r.compte()
    );
    assert!(t.contains(&attendu), "« {attendu} » absent :\n{t}");
    for a in [
        "Pretendard",
        "Space Mono",
        "hauteur",
        "épaisseur",
        "lettres creuses",
    ] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    assert!(t.contains("viser une face"), "rien n'est visé :\n{t}");
    e.reglage_texte.police = Police::SpaceMono;
    e.reglage_texte.texte = "한옥".into();
    let t = texte_affiche(&mut e);
    assert!(t.contains("Space Mono n'a pas « 한옥 »"), "{t}");
    assert!(e.demande.is_none(), "dessiner n'envoie rien");

    // Taper « fy » dans le champ : du texte, pas des outils.
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Texte);
    e.reglage_texte.texte.clear();
    let ctx = egui::Context::default();
    ctx.memory_mut(|m| m.request_focus(egui::Id::new(tf_app::interface::ID_TEXTE_DE_L_OUTIL)));
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            tf_app::interface::dessiner(ctx, &mut e)
        });
    }
    let entree = egui::RawInput {
        events: vec![egui::Event::Text("fy".into())],
        ..Default::default()
    };
    let _ = ctx.run(entree, |ctx| tf_app::interface::dessiner(ctx, &mut e));
    assert_eq!(e.reglage_texte.texte, "fy");
    assert_eq!(e.outil, Outil::Texte);
}

/// **La fiche du Chemin dit ce qu'elle va poser AVANT Entrée** — combien
/// de nœuds, combien de blocs de long, la courbe suivant le curseur — ou ce
/// qui l'empêche ; ses réglages de chaînette n'apparaissent qu'avec elle,
/// ceux de la coupe qu'avec un rayon.
#[test]
fn la_fiche_du_chemin_dit_ce_qu_elle_va_poser() {
    use tf_app::chemin::Courbe;
    use tf_app::etat::Outil;
    use tf_world::coords::BlockPos;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Chemin);
    let t = texte_affiche(&mut e);
    assert!(t.contains("cliquer le premier nœud"), "{t}");
    for a in [
        "droite",
        "Catmull-Rom",
        "Bézier",
        "chaînette",
        "rayon",
        "bouclé",
    ] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    assert!(!t.contains("mou"), "le mou n'est qu'à la chaînette :\n{t}");
    assert!(
        !t.contains("à plat"),
        "la coupe n'est qu'avec un rayon :\n{t}"
    );

    e.noeuds_chemin = vec![BlockPos::new(0, 64, 0), BlockPos::new(30, 64, 0)];
    e.vise = Default::default();
    let t = texte_affiche(&mut e);
    assert!(t.contains("2 nœud(s) · ≈ 30 blocs de long"), "{t}");
    assert!(!t.contains("jusqu'au curseur"), "rien n'est visé :\n{t}");
    e.vise.case = Some(BlockPos::new(30, 63, 40));
    e.vise.pose = Some(BlockPos::new(30, 64, 40));
    e.vise.sur_le_plan = false;
    e.reglage_chemin.courbe = Courbe::Droite;
    let t = texte_affiche(&mut e);
    assert!(
        t.contains("2 nœud(s) · ≈ 70 blocs de long jusqu'au curseur"),
        "{t}"
    );

    e.reglage_chemin.courbe = Courbe::Chainette;
    e.reglage_chemin.rayon = 2;
    let t = texte_affiche(&mut e);
    for a in ["mou", "en arche", "ronde", "à plat"] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    // Un chemin trop long le dit, et rien ne part.
    e.reglage_chemin.courbe = Courbe::Droite;
    e.noeuds_chemin = vec![BlockPos::new(0, 64, 0), BlockPos::new(20_000, 64, 0)];
    e.vise = Default::default();
    let t = texte_affiche(&mut e);
    assert!(t.contains("chemin trop long"), "{t}");
    assert!(e.demande.is_none(), "dessiner n'envoie rien");
}

/// **La fiche du Relief se dessine depuis les DESCRIPTEURS** : la hauteur,
/// l'atténuation et le profil d'« elever », puis le niveau et le sens
/// d'« aplanir » — l'atténuation une seule fois, elle est partagée —, et
/// les trois gestes sur la sélection, éteints sans elle. Dessiner n'envoie
/// rien.
#[test]
fn la_fiche_du_relief_se_dessine_depuis_les_descripteurs() {
    use tf_app::etat::Outil;
    use tf_world::coords::BlockPos;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Relief);
    let t = texte_affiche(&mut e);
    for a in [
        "Hauteur (en blocs ; négatif : descendre)",
        "Profil",
        "Hauteur du sol",
        "Sens",
        "Élever",
        "Abaisser",
        "Aplanir",
        "ÉLÈVE le terrain",
    ] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    assert_eq!(
        t.matches("Atténuation (%)").count(),
        1,
        "l'atténuation est partagée :\n{t}"
    );
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(4, 4, 4));
    texte_affiche(&mut e);
    assert!(e.demande.is_none(), "dessiner n'envoie rien");
}

/// **La fiche de la Pente dit ce qu'elle va faire AVANT le trait** — sans
/// départ, comment le poser ; avec les deux points, la hauteur gravie et la
/// longueur de la rampe (le rayon d'un cône) ; sur la colonne du départ, le
/// refus du MOTEUR, avec ses mots. Les points ne s'y règlent pas en champs :
/// ce sont les clics qui les posent.
#[test]
fn la_fiche_de_la_pente_dit_ce_qu_elle_va_faire() {
    use tf_app::etat::Outil;
    use tf_ops::catalogue::Valeur;
    use tf_world::coords::BlockPos;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Pente);
    let t = texte_affiche(&mut e);
    assert!(t.contains("gauche : poser le départ"), "{t}");
    for a in ["Forme", "Sens", "Atténuation (%)", "Profil"] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    for a in ["Départ (x, y, z)", "Arrivée (x, y, z)"] {
        assert!(
            !t.contains(a),
            "« {a} » : les points se posent au clic :\n{t}"
        );
    }

    e.pente.depart = Some(BlockPos::new(0, 64, 0));
    e.pente.arrivee = Some(BlockPos::new(30, 70, 40));
    e.pente.tenue = true;
    let t = texte_affiche(&mut e);
    assert!(t.contains("+6 bloc(s) de haut · ≈ 50 blocs de long"), "{t}");
    assert!(t.contains("(tenue)"), "{t}");
    e.pente.params.poser("forme", Valeur::texte("cône"));
    let t = texte_affiche(&mut e);
    assert!(t.contains("≈ 50 blocs de rayon"), "{t}");

    e.pente.arrivee = Some(BlockPos::new(0, 70, 0));
    let refus = e
        .pente
        .verifier(BlockPos::new(0, 64, 0), BlockPos::new(0, 70, 0))
        .unwrap_err();
    let t = texte_affiche(&mut e);
    assert!(
        t.contains(&refus),
        "le refus du moteur, mot pour mot :\n{t}"
    );
    assert!(e.demande.is_none(), "dessiner n'envoie rien");
}

/// **La fiche du pot dit ce qu'il va remplir** : ses quatre étendues et la
/// phrase de celle qui est prise, la portée sous le curseur — en blocs,
/// celle que le clic lira — ou, sans face visée, où elle se montrera ; et la
/// FUITE du dernier remplissage, avec son côté et sa case, tant que la
/// marque est là. Une portée réglée au-delà du plafond s'y lit serrée,
/// comme le moteur la lira.
#[test]
fn la_fiche_du_pot_dit_ce_qu_elle_va_remplir() {
    use tf_app::etat::Outil;
    use tf_ops::remplissage::{Etendue, Sortie};
    use tf_world::selection::Direction;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::PotDePeinture);
    e.vise.case = None;
    e.vise.pose = None;
    let t = texte_affiche(&mut e);
    for x in Etendue::TOUTES {
        assert!(t.contains(x.nom()), "« {} » absent :\n{t}", x.nom());
    }
    assert!(
        t.contains("Tout ce qui est relié, dans les six directions."),
        "{t}"
    );
    assert!(t.contains("viser une face : la portée s'y montre"), "{t}");
    assert!(
        !t.contains("portée : "),
        "rien de visé, aucune portée :\n{t}"
    );
    assert!(!t.contains("la dernière région sortait"), "{t}");

    e.vise.case = Some(BlockPos::new(10, 64, 10));
    e.vise.pose = Some(BlockPos::new(10, 65, 10));
    e.vise.sur_le_plan = false;
    e.reglage_remplissage.portee = 6;
    e.reglage_remplissage.etendue = Etendue::Bassin;
    let t = texte_affiche(&mut e);
    assert!(t.contains("portée : 13 × 13 × 13 blocs"), "{t}");
    assert!(!t.contains("viser une face"), "{t}");
    assert!(t.contains("Comme l'eau : elle monte d'une couche"), "{t}");
    assert!(
        !t.contains("dans les six directions"),
        "une phrase : celle de l'étendue prise :\n{t}"
    );

    // Au-delà du plafond, la portée se serre ; près du fond du monde, la
    // boîte s'y arrête : sous y = −64, rien ne se pose.
    e.reglage_remplissage.portee = 10_000;
    e.vise.case = Some(BlockPos::new(10, -1, 10));
    e.vise.pose = Some(BlockPos::new(10, 0, 10));
    let t = texte_affiche(&mut e);
    let c = 2 * tf_app::gestes::PORTEE_POT_MAX + 1;
    let haut = tf_app::gestes::PORTEE_POT_MAX as i32 - -64 + 1;
    assert!(
        t.contains(&format!("portée : {c} × {haut} × {c} blocs")),
        "{t}"
    );

    e.fuite = Some(Sortie {
        case: BlockPos::new(51, 11, 43),
        direction: Direction::PlusX,
    });
    let t = texte_affiche(&mut e);
    assert!(
        t.contains("la dernière région sortait par l'est, en (51, 11, 43) — marquée en rouge"),
        "{t}"
    );
    assert!(e.demande.is_none(), "dessiner n'envoie rien");
}

/// **Ctrl+P amène la bibliothèque sous les yeux.** Sous l'historique et la
/// fiche d'une opération, elle est sous le pli de l'écran, et un champ qui
/// prend la main sans se montrer reçoit un nom tapé à l'aveugle. Le TÉMOIN —
/// le même écran sans Ctrl+P — prouve qu'elle y était bien cachée : sans
/// lui, un écran trop grand ferait passer le test sans rien prouver. Les
/// animations sont celles de la fenêtre, laissées finir.
#[test]
fn ctrl_p_fait_defiler_l_inspecteur_jusqu_a_la_bibliotheque() {
    use tf_app::gestes::Action;
    use tf_app::moteur::PressePapiers;
    let hauteur = 700.0;
    let ecran = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, hauteur),
        )),
        ..Default::default()
    };
    for ctrl_p in [false, true] {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.editable = true;
        e.plans.racine = Some("/biblio".into());
        e.suivre_presse(PressePapiers {
            taille: Some([5, 4, 3]),
            ancre: [0, 0, 0],
            source: "porte.litematic".into(),
            data_version: None,
            remarques: Vec::new(),
            version: 1,
        });
        if ctrl_p {
            e.agir(Action::RangerPlan);
        }
        let ctx = egui::Context::default();
        let mut vus = Vec::new();
        // Une demi-seconde d'images : le pli s'ouvre en un douzième de
        // seconde, le défilement en trois dixièmes au plus.
        for _ in 0..30 {
            vus = textes_places(&ctx, &mut e, ecran());
        }
        let ou = |cherche: &str| {
            vus.iter()
                .find(|(t, _)| t.contains(cherche))
                .map(|(_, r)| *r)
        };
        let titre = ou("Bibliothèque");
        if !ctrl_p {
            assert!(
                titre.is_none(),
                "témoin : la bibliothèque se voit déjà ({titre:?}) — l'écran ne prouve rien"
            );
            continue;
        }
        for cherche in ["Bibliothèque", "porte.schem"] {
            let r = ou(cherche).unwrap_or_else(|| panic!("« {cherche} » reste sous le pli"));
            assert!(
                r.min.y >= 0.0 && r.max.y <= hauteur,
                "« {cherche} » hors de l'écran : {r:?}"
            );
        }
        assert!(e.plans.a_ranger.is_some(), "le rangement reste ouvert");
    }
}

/// **À l'aise, le rail garde sa taille ; serré, il tient dans sa hauteur ;
/// trop serré, il défile — jamais il ne déborde.** Balayé au point près,
/// sur les nombres de boutons des deux modes et au-delà, et sur quatre
/// planchers : boutons et écarts rétrécissent ENSEMBLE et en proportion,
/// l'écart ne passe jamais sous deux points, le bouton jamais sous le
/// plancher, rien ne grandit quand l'écran rapetisse — et le rail ne défile
/// que quand le plancher et l'écart minimal ne tiennent plus, pas avant :
/// défiler alors qu'il y avait la place cachait la pipette pour rien.
#[test]
fn la_mesure_du_rail_tient_dans_sa_hauteur() {
    use tf_app::interface::{MesureRail, BOUTON_RAIL, ICONE_RAIL_MIN, RESERVE_RAIL};
    let (ecart_normal, ecart_min) = (6.0f32, 2.0f32);
    assert_eq!(
        MesureRail::pour(4000.0, 22, 18.0),
        MesureRail {
            bouton: BOUTON_RAIL,
            ecart: ecart_normal,
            icone: 19.0,
            defiler: false
        }
    );
    for n in [9, 22, 30] {
        // 40 : un plancher au-dessus de la taille normale n'est QUE la
        // taille normale — sinon l'écart prendrait toute la place laissée.
        for brut in [10.0f32, 18.0, 24.0, 27.0, 40.0] {
            let plancher = brut.min(BOUTON_RAIL);
            let mut avant = (0.0f32, 0.0f32);
            for h in 100..1800 {
                let h = h as f32;
                let m = MesureRail::pour(h, n, brut);
                let tient = n as f32 * (plancher + ecart_min) + RESERVE_RAIL <= h;
                assert_eq!(
                    m.defiler, !tient,
                    "{n} boutons, plancher {plancher}, {h} : {m:?}"
                );
                if m.defiler {
                    assert_eq!(
                        (m.bouton, m.ecart, m.icone),
                        (plancher, ecart_min, ICONE_RAIL_MIN)
                    );
                    continue;
                }
                let total = n as f32 * (m.bouton + m.ecart) + RESERVE_RAIL;
                assert!(total <= h + 1e-3, "{n} boutons à {h} : {total} — {m:?}");
                assert!(
                    m.bouton >= plancher && m.bouton <= BOUTON_RAIL,
                    "{h} : {m:?}"
                );
                assert!(
                    m.ecart >= ecart_min && m.ecart <= ecart_normal,
                    "{h} : {m:?}"
                );
                assert!((ICONE_RAIL_MIN..=19.0).contains(&m.icone), "{h} : {m:?}");
                if m.bouton > plancher && m.ecart > ecart_min {
                    assert!(
                        (m.ecart * BOUTON_RAIL - m.bouton * ecart_normal).abs() < 1e-3,
                        "{h} : ils ne rétrécissent pas ensemble — {m:?}"
                    );
                }
                assert!(
                    m.bouton >= avant.0 - 1e-4 && m.ecart >= avant.1 - 1e-4,
                    "{n} boutons, plancher {plancher} : il rapetisse à {h} en grandissant — {m:?}"
                );
                avant = (m.bouton, m.ecart);
            }
        }
    }
}

/// Les icônes du RAIL, chacune rognée à ce qu'elle laisse voir — image
/// faite.
fn icones_du_rail(
    ctx: &egui::Context,
    e: &mut Etat,
    entree: egui::RawInput,
) -> Vec<(String, egui::Rect)> {
    fn recueillir(s: &egui::Shape, clip: egui::Rect, v: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Text(x) => {
                let r = s.visual_bounding_rect().intersect(clip);
                if r.is_positive() {
                    v.push((x.galley.text().to_string(), r));
                }
            }
            egui::Shape::Vec(l) => l.iter().for_each(|s| recueillir(s, clip, v)),
            _ => {}
        }
    }
    let sortie = ctx.run(entree, |ctx| tf_app::interface::dessiner(ctx, e));
    let rail = egui::containers::panel::PanelState::load(ctx, egui::Id::new("outils"))
        .expect("le rail est un panneau")
        .rect;
    let mut v = Vec::new();
    for s in &sortie.shapes {
        recueillir(&s.shape, s.clip_rect, &mut v);
    }
    v.retain(|(_, r)| rail.contains(r.center()));
    v
}

/// **Le rail ne se chevauche jamais, et sur l'écran d'un portable il
/// montre TOUT.** À 900 points de haut, les dix-sept outils de Conception
/// passaient sous les boutons de vue — le mètre et la pipette dessous, les
/// quadrillages dessus — et aucun test ne le voyait : un écran de test
/// egui fait dix mille points. Le rail se mesure maintenant avant de se
/// dessiner (`MesureRail`) ; ici on regarde ce qu'il DESSINE : aucune icône
/// n'en recouvre une autre, les boutons de vue sont toujours là, et dès 600
/// points de haut aucun outil n'est hors d'atteinte et rien ne s'ajoute,
/// dans les deux thèmes et les deux modes — bien en deçà d'un écran de
/// 1366 × 768. « Hors d'atteinte » : un groupe d'outils est déplié (toutes
/// ses icônes) ou replié (une seule) ; et sur un grand écran, rien ne se
/// replie. « Rien ne s'ajoute » : un bouton que la mesure ignore est un
/// bouton de trop — c'est ce qui est arrivé au premier bouton d'élévation.
#[test]
fn le_rail_ne_se_chevauche_jamais() {
    use egui_phosphor::regular as icone;
    use tf_app::etat::GroupeOutils;
    use tf_app::gestes::OutilSelection;
    use tf_app::habit::Theme;
    use tf_app::interface::{icone_outil, icone_selection, BoutonDeVue};
    use tf_render::controles::Mode;
    let vues = BoutonDeVue::TOUS.map(BoutonDeVue::icone);
    for theme in Theme::TOUS {
        for mode in [Mode::Edition, Mode::Conception] {
            // Les groupes du mode — au Monde, d'abord chaque outil de
            // sélection, seul : il ne se replie pas.
            let mut groupes: Vec<Vec<&str>> = Vec::new();
            if mode == Mode::Edition {
                groupes.extend(
                    OutilSelection::TOUS
                        .iter()
                        .map(|&o| vec![icone_selection(o)]),
                );
            }
            groupes.extend(GroupeOutils::du_mode(mode).iter().map(|g| {
                g.outils()
                    .iter()
                    .map(|&o| icone_outil(o))
                    .collect::<Vec<_>>()
            }));
            let mut autres = vec![icone::EYEDROPPER];
            autres.extend(vues);
            for hauteur in [
                480.0, 520.0, 560.0, 600.0, 640.0, 700.0, 760.0, 864.0, 900.0, 1080.0,
            ] {
                let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
                e.habit = theme;
                e.mode = mode;
                let ctx = egui::Context::default();
                let ecran = || egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400.0, hauteur),
                    )),
                    ..Default::default()
                };
                // Les panneaux se mesurent à la première image.
                let mut icones = Vec::new();
                for _ in 0..3 {
                    icones = icones_du_rail(&ctx, &mut e, ecran());
                }
                let cas = format!("{theme:?}, {mode:?}, {hauteur} points");
                icones.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
                for p in icones.windows(2) {
                    assert!(
                        p[0].1.max.y <= p[1].1.min.y + 0.5,
                        "{cas} : {:?} recouvre {:?}",
                        p[0].1,
                        p[1].1
                    );
                }
                for v in vues {
                    assert!(
                        icones.iter().any(|(t, _)| t == v),
                        "{cas} : un bouton de vue manque"
                    );
                }
                if hauteur >= 600.0 {
                    let vue = |a: &str| icones.iter().filter(|(t, _)| t == a).count();
                    for a in &autres {
                        assert_eq!(vue(a), 1, "{cas} : {a:?} manque ou se répète");
                    }
                    let mut attendu = autres.len();
                    let mut replies = 0;
                    for g in &groupes {
                        let n: usize = g.iter().map(|a| vue(a)).sum();
                        assert!(
                            n == g.len() || n == 1,
                            "{cas} : un groupe de {} outils en montre {n}",
                            g.len()
                        );
                        if n < g.len() {
                            replies += 1;
                        }
                        attendu += n;
                    }
                    assert_eq!(
                        icones.len(),
                        attendu,
                        "{cas} : le rail dessine des icônes qu'on n'attend pas"
                    );
                    if hauteur >= 900.0 {
                        assert_eq!(replies, 0, "{cas} : un grand écran ne replie rien");
                    }
                }
            }
        }
    }
}

/// **Les groupes d'outils couvrent chaque outil, une fois, dans l'ordre** :
/// déplié, le rail de chaque mode est exactement la suite de SES outils. Un
/// groupe n'a qu'un mode — celui de tous ses outils —, les groupes d'un mode
/// sont ceux qui portent ce mode, et l'ordre de repli d'un mode nomme chacun
/// de ses groupes qui a quelque chose à replier — une fois —, et aucun autre.
#[test]
fn les_groupes_d_outils_redonnent_le_rail() {
    use tf_app::etat::{GroupeOutils, Outil};
    use tf_render::controles::Mode;
    let a_plat: Vec<Outil> = GroupeOutils::TOUS
        .iter()
        .flat_map(|g| g.outils().iter().copied())
        .collect();
    assert_eq!(a_plat, Outil::TOUS);
    for o in Outil::TOUS {
        let g = GroupeOutils::de(o);
        assert!(g.outils().contains(&o), "{o:?}");
        assert_eq!(
            g.mode(),
            o.mode(),
            "{o:?} n'est pas dans le mode de son groupe"
        );
    }
    let rang = |g: &GroupeOutils| GroupeOutils::TOUS.iter().position(|x| x == g);
    for mode in [Mode::Edition, Mode::Conception] {
        let du_mode: Vec<GroupeOutils> = GroupeOutils::TOUS
            .into_iter()
            .filter(|g| g.mode() == mode)
            .collect();
        assert_eq!(GroupeOutils::du_mode(mode), du_mode, "{mode:?}");
        let mut a_replier: Vec<GroupeOutils> = du_mode
            .into_iter()
            .filter(|g| g.outils().len() > 1)
            .collect();
        let mut repli = GroupeOutils::repli(mode).to_vec();
        a_replier.sort_by_key(rang);
        repli.sort_by_key(rang);
        assert_eq!(repli, a_replier, "{mode:?}");
    }
    // Les deux modes ont chacun de quoi travailler.
    for mode in [Mode::Edition, Mode::Conception] {
        assert!(GroupeOutils::du_mode(mode).len() >= 3, "{mode:?}");
    }
}

/// **Le rail ne replie que ce qu'il faut** : rien tant qu'il tient sans
/// défiler, puis le moins de groupes possible — un de moins, et il
/// défilerait. Et la mesure rendue est celle des boutons qui restent.
#[test]
fn le_rail_ne_replie_que_ce_qu_il_faut() {
    use tf_app::etat::{GroupeOutils, Outil};
    use tf_app::gestes::OutilSelection;
    use tf_app::interface::{boutons_du_mode, replis_du_rail, MesureRail};
    use tf_render::controles::Mode;
    let autres = 6;
    for mode in [Mode::Edition, Mode::Conception] {
        // Les boutons d'un mode, tout déplié, recomptés à la main : ses
        // outils, et au Monde les outils de sélection.
        let outils = Outil::TOUS.iter().filter(|o| o.mode() == mode).count();
        let selection = match mode {
            Mode::Edition => OutilSelection::TOUS.len(),
            Mode::Conception => 0,
        };
        assert_eq!(boutons_du_mode(mode), outils + selection, "{mode:?}");
        let repli = GroupeOutils::repli(mode);
        let boutons = |k: usize| {
            outils + selection + autres
                - repli[..k]
                    .iter()
                    .map(|g| g.outils().len() - 1)
                    .sum::<usize>()
        };
        let mut vus = std::collections::BTreeSet::new();
        for h in (120..1300).step_by(3) {
            let h = h as f32;
            for plancher in [14.0, 18.5, 22.0, 30.0] {
                let (n, m) = replis_du_rail(mode, h, autres, plancher);
                vus.insert(n);
                let cas = format!("{mode:?}, {h}, {plancher}");
                assert_eq!(m, MesureRail::pour(h, boutons(n), plancher), "{cas}");
                if n > 0 {
                    assert!(
                        MesureRail::pour(h, boutons(n - 1), plancher).defiler,
                        "{cas} : {n} replis, un de trop"
                    );
                }
                if n < repli.len() {
                    assert!(!m.defiler, "{cas} : il défile, un repli restait");
                }
            }
        }
        assert!(
            (0..=repli.len()).all(|n| vus.contains(&n)),
            "{mode:?} : chaque nombre de replis a été vu : {vus:?}"
        );
    }
}

/// **Un groupe replié montre son outil du moment, et s'ouvre au clic
/// droit** : le choix fait dans la liste devient l'outil en main ET l'icône
/// du groupe — comme un outil pris par sa lettre. Sur un écran bas, en
/// thème Nuit — là où le rail replie.
#[test]
fn un_groupe_replie_s_ouvre_au_clic_droit() {
    use egui_phosphor::regular as icone;
    use tf_app::etat::Outil;
    use tf_app::habit::Theme;
    use tf_render::controles::Mode;
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.habit = Theme::Nuit;
    // Les blocs sont au MONDE : c'est son rail qui les replie.
    e.choisir_outil(Outil::Peindre);
    assert_eq!(e.mode, Mode::Edition);
    let ecran = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 520.0),
        )),
        ..Default::default()
    };
    let mut v = Vec::new();
    for _ in 0..3 {
        v = icones_du_rail(&ctx, &mut e, ecran());
    }
    let ou =
        |v: &[(String, egui::Rect)], ic: &str| v.iter().find(|(t, _)| t == ic).map(|(_, r)| *r);
    let poser = ou(&v, icone::CUBE).expect("le groupe Blocs, replié sur Poser");
    assert!(
        ou(&v, icone::HAMMER).is_none(),
        "Casser est dans le groupe replié"
    );

    // Le clic droit ouvre le groupe : ses deux outils, nommés.
    let mut menu = Vec::new();
    for presse in [true, false] {
        let mut entree = ecran();
        entree.events = vec![
            egui::Event::PointerMoved(poser.center()),
            egui::Event::PointerButton {
                pos: poser.center(),
                button: egui::PointerButton::Secondary,
                pressed: presse,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        textes_places(&ctx, &mut e, entree);
    }
    for _ in 0..2 {
        menu = textes_places(&ctx, &mut e, ecran());
    }
    let entree_du_menu = |ic: &str, nom: &str| {
        let t = format!("{ic}  {nom}");
        menu.iter().find(|(x, _)| *x == t).map(|(_, r)| *r)
    };
    assert!(
        entree_du_menu(icone::CUBE, "Poser").is_some(),
        "« Poser » au menu du groupe"
    );
    let casser = entree_du_menu(icone::HAMMER, "Casser").expect("« Casser » au menu du groupe");
    assert_eq!(
        e.outil,
        Outil::Peindre,
        "ouvrir le groupe ne change pas d'outil"
    );

    for presse in [true, false] {
        let mut entree = ecran();
        entree.events = vec![
            egui::Event::PointerMoved(casser.center()),
            egui::Event::PointerButton {
                pos: casser.center(),
                button: egui::PointerButton::Primary,
                pressed: presse,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        textes_places(&ctx, &mut e, entree);
    }
    assert_eq!(e.outil, Outil::Casser, "le choix devient l'outil en main");
    // Et même un autre outil pris ensuite, le groupe garde Casser.
    e.choisir_outil(Outil::Peindre);
    for _ in 0..2 {
        v = icones_du_rail(&ctx, &mut e, ecran());
    }
    assert!(ou(&v, icone::HAMMER).is_some(), "le groupe montre Casser");
    assert!(ou(&v, icone::CUBE).is_none());

    // Un outil pris AILLEURS que dans le menu — sa lettre, un menu de la
    // barre — devient aussi celui du groupe, et le reste quand on en prend
    // un autre.
    e.agir(tf_app::gestes::Action::Outil(Outil::Poser));
    for _ in 0..2 {
        v = icones_du_rail(&ctx, &mut e, ecran());
    }
    assert!(ou(&v, icone::CUBE).is_some(), "en main, Poser");
    e.agir(tf_app::gestes::Action::Outil(Outil::Peindre));
    for _ in 0..2 {
        v = icones_du_rail(&ctx, &mut e, ecran());
    }
    assert!(
        ou(&v, icone::CUBE).is_some(),
        "le groupe se souvient de Poser"
    );
    assert!(ou(&v, icone::HAMMER).is_none());
}

/// **La fiche de la Symétrie dit ce qu'elle répète** — sans nœud, comment le
/// poser ; avec, le nœud en blocs, les miroirs, la rotation et ce que ça
/// donne, et de quoi le retirer ; sans rien envoyer d'elle-même. Et la barre
/// d'état la RAPPELLE d'un outil à l'autre, en disant quand l'outil en main
/// ne se répète pas : sans elle, on peindrait en double sans le savoir.
#[test]
fn la_fiche_de_la_symetrie_dit_ce_qu_elle_repete() {
    use tf_app::etat::Outil;
    use tf_app::gestes::ReglageSymetrie;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Symetrie);
    let t = texte_affiche(&mut e);
    assert!(t.contains("poser le NŒUD"), "{t}");
    assert!(!t.contains("Retirer le nœud"), "rien à retirer :\n{t}");
    for a in [
        "miroir est-ouest",
        "miroir nord-sud",
        "rotation",
        "quart de tour",
    ] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    assert!(
        !t.contains("symétrie ×"),
        "sans nœud, rien ne se répète :\n{t}"
    );

    assert!(e.regler_symetrie(ReglageSymetrie {
        centre: Some([21, 128, -1]),
        active: true,
        miroir_x: true,
        miroir_z: false,
        ordre: 4,
    }));
    let t = texte_affiche(&mut e);
    for a in [
        "10,5 · 64 · -0,5",
        "miroir est-ouest + quart de tour · ×8",
        "Retirer le nœud",
        "symétrie ×8",
    ] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    assert!(e.demande.is_none(), "dessiner n'envoie rien");

    e.choisir_outil(Outil::Mur);
    let t = texte_affiche(&mut e);
    assert!(t.contains("symétrie ×8 · pas cet outil"), "{t}");
    e.choisir_outil(Outil::Peindre);
    let t = texte_affiche(&mut e);
    assert!(t.contains("symétrie ×8"), "{t}");
    assert!(!t.contains("pas cet outil"), "peindre se répète :\n{t}");
}

/// **Une phrase de l'interface n'a pas de TROU.** Une phrase longue se coupe
/// sur plusieurs lignes de source par un `\`, qui mange le saut ET
/// l'indentation qui suit. Perdu en route — un outil d'édition l'avait pris
/// pour lui —, il laissait une vingtaine d'espaces au milieu de cinq phrases
/// de l'interface, dont une bulle d'aide qu'aucun rendu sans survol ne
/// montre : d'où un test qui lit la SOURCE, tous les fichiers de la coque,
/// ceux de demain compris. Un alignement voulu (« départ   ») ne passe pas
/// trois espaces, et un libellé complété à droite (`"poser    "`) finit sur
/// son guillemet.
#[test]
fn aucune_phrase_de_la_coque_n_a_de_trou() {
    let dossier = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut lus = 0;
    for f in std::fs::read_dir(&dossier).unwrap() {
        let chemin = f.unwrap().path();
        if chemin.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        lus += 1;
        let source = std::fs::read_to_string(&chemin).unwrap();
        for (i, ligne) in source.lines().enumerate() {
            if ligne.trim_start().starts_with("//") {
                continue;
            }
            let Some(k) = ligne.find('"') else { continue };
            // Un trou ENTRE deux mots : quatre espaces ou plus, avec un mot
            // de chaque côté — ni au bord du texte, ni contre un guillemet.
            let o = &ligne.as_bytes()[k..];
            let mot = |c: Option<&u8>| c.is_some_and(|&c| c != b' ' && c != b'"');
            let mut trou = false;
            let mut j = 0;
            while j < o.len() {
                let debut = j;
                while j < o.len() && o[j] == b' ' {
                    j += 1;
                }
                if j - debut >= 4 && debut > 0 && mot(o.get(debut - 1)) && mot(o.get(j)) {
                    trou = true;
                }
                j = j.max(debut + 1);
            }
            assert!(
                !trou,
                "{}:{} — un trou dans une phrase :\n{ligne}",
                chemin.display(),
                i + 1
            );
        }
    }
    assert!(lus >= 10, "la coque a été lue ({lus} fichiers)");
}

/// Un clic — appuyé puis relâché — à cet endroit, de ce bouton ; rend ce que
/// l'image d'après affiche.
fn cliquer_en(
    ctx: &egui::Context,
    e: &mut Etat,
    pos: egui::Pos2,
    bouton: egui::PointerButton,
) -> Vec<(String, egui::Rect)> {
    for presse in [true, false] {
        let entree = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: bouton,
                    pressed: presse,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        textes_places(ctx, e, entree);
    }
    textes_places(ctx, e, egui::RawInput::default())
}

fn place(v: &[(String, egui::Rect)], fin: &str) -> Option<egui::Rect> {
    v.iter().find(|(t, _)| t.ends_with(fin)).map(|(_, r)| *r)
}

/// Trois vues : la principale, « Tour », « Pont » épinglée — chacune à son
/// endroit.
fn trois_vues() -> Etat {
    use tf_render::controles::Vue;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.nouvelle_vue();
    e.vues.renommer(1, "Tour").unwrap();
    e.vue = Vue::nouvelle([3.0, 70.0, 3.0], 1.0, -0.3);
    e.nouvelle_vue();
    e.vues.renommer(2, "Pont").unwrap();
    e.epingler_vue(2);
    e
}

/// **Les onglets des vues se dessinent au coin de la vue**, dans l'ordre et
/// sur une rangée, l'épinglée avec son épingle — et un clic sur un onglet
/// MÈNE à sa vue, image comprise : déclaré, branché, et atteignable.
#[test]
fn les_onglets_de_vues_se_dessinent_et_menent_aux_vues() {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let mut e = trois_vues();
    let tour = e.vues.liste()[1].cadrage;
    // Une `Area` neuve se MESURE à sa première image, sans se montrer.
    textes_places(&ctx, &mut e, egui::RawInput::default());
    let v = textes_places(&ctx, &mut e, egui::RawInput::default());
    let principale = place(&v, "Principale").expect("l'onglet de la principale");
    let r_tour = place(&v, "Tour").expect("l'onglet Tour");
    let pont = format!("{} Pont", egui_phosphor::regular::PUSH_PIN);
    let r_pont = place(&v, &pont).expect("l'onglet épinglé porte son épingle");
    assert!(principale.max.x <= r_tour.min.x && r_tour.max.x <= r_pont.min.x);
    assert!(
        (principale.center().y - r_pont.center().y).abs() < 2.0,
        "une rangée"
    );
    // Au coin haut-gauche de la VUE : sous la barre de menus, à droite du
    // rail d'outils.
    let menu = place(&v, "Fichier").expect("la barre de menus");
    assert!(principale.min.y > menu.max.y, "sous la barre de menus");
    assert!(principale.min.x > 56.0, "à droite du rail");
    assert!(principale.min.y < menu.max.y + 40.0, "en haut de la vue");

    cliquer_en(&ctx, &mut e, r_tour.center(), egui::PointerButton::Primary);
    assert_eq!(e.vues.active(), 1, "un clic sur l'onglet y mène");
    assert_eq!(e.cadrage(), tour, "l'image comprise");
}

/// **Le clic droit dit ce qu'on peut faire d'une vue**, et le fait.
#[test]
fn le_clic_droit_sur_un_onglet_retire_la_vue() {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let mut e = trois_vues();
    textes_places(&ctx, &mut e, egui::RawInput::default());
    let v = textes_places(&ctx, &mut e, egui::RawInput::default());
    let r_tour = place(&v, "Tour").unwrap();
    let menu = cliquer_en(
        &ctx,
        &mut e,
        r_tour.center(),
        egui::PointerButton::Secondary,
    );
    for item in [
        "Épingler",
        "Renommer",
        "Déplacer à gauche",
        "Déplacer à droite",
    ] {
        assert!(place(&menu, item).is_some(), "« {item} » manque au menu");
    }
    let retirer = place(&menu, "Retirer la vue").expect("« Retirer la vue »");
    cliquer_en(&ctx, &mut e, retirer.center(), egui::PointerButton::Primary);
    assert_eq!(e.vues.len(), 2);
    assert_eq!(e.message, "vue « Tour » retirée");
}

/// **Renommer au clavier** : l'onglet devient un champ qui prend le clavier
/// tout seul ; Entrée valide, Échap annule.
#[test]
fn un_onglet_se_renomme_au_clavier() {
    let ctx = egui::Context::default();
    let mut e = trois_vues();
    let touche = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let taper = |ctx: &egui::Context, e: &mut Etat, texte: &str, fin: egui::Key| {
        // Une image pour que le champ apparaisse et prenne le clavier.
        textes_places(ctx, e, egui::RawInput::default());
        let entree = egui::RawInput {
            events: vec![
                touche(egui::Key::A, egui::Modifiers::COMMAND),
                egui::Event::Text(texte.into()),
            ],
            ..Default::default()
        };
        textes_places(ctx, e, entree);
        assert_eq!(
            e.renommage_vue.as_ref().map(|(_, t)| t.as_str()),
            Some(texte),
            "le champ a pris le texte"
        );
        // La touche de fin à l'image SUIVANTE, comme sous des doigts. Dans
        // la même image, Échap ôterait le clavier au champ avant qu'il ne
        // lise le texte — egui le fait au début de l'image —, et un Échap
        // qui VALIDERAIT validerait l'ancien nom : le test ne verrait rien.
        let entree = egui::RawInput {
            events: vec![touche(fin, egui::Modifiers::NONE)],
            ..Default::default()
        };
        textes_places(ctx, e, entree);
    };
    e.commencer_renommage(1);
    taper(&ctx, &mut e, "Donjon", egui::Key::Enter);
    assert_eq!(e.vues.liste()[1].nom, "Donjon", "Entrée valide");
    assert!(e.renommage_vue.is_none());

    e.commencer_renommage(1);
    taper(&ctx, &mut e, "Oubliette", egui::Key::Escape);
    assert_eq!(e.vues.liste()[1].nom, "Donjon", "Échap annule");
    assert!(e.renommage_vue.is_none());
}

/// **Les têtes de niveau se posent SUR leur ligne, et répondent à la main.**
/// En élévation, la tête de chaque niveau de l'image s'écrit au bout droit
/// de la vue — à gauche de l'inspecteur, jamais dessous — à la hauteur où la
/// caméra met ce niveau. Un clic sur une tête y bâtit ; la glisser déplace
/// le niveau de ce que la souris a parcouru — pas jusqu'à la souris : on
/// l'attrape rarement pile sur la ligne.
#[test]
fn les_tetes_de_niveau_se_posent_sur_leur_ligne() {
    use tf_app::etat::VueElevation;
    use tf_world::selection::Direction;
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let (larg, haut) = (1400.0_f32, 900.0_f32);
    let ecran = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(larg, haut),
        )),
        ..Default::default()
    };
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let (niveaux, _) =
        tf_app::gestes::Niveaux::depuis_texte("Sol:60;Étage 1:65;Étage 2:70").unwrap();
    e.niveaux = niveaux;
    e.en_elevation = VueElevation::nouvelle([3.25, 66.0, -2.75], 16.0, Direction::MoinsZ);
    let relever = |e: &mut Etat| {
        let c = e.camera(&tf_render::Camera {
            fov: 50f32.to_radians(),
            proche: 0.1,
            loin: 4096.0,
            ..Default::default()
        });
        e.relever_vise(&c, larg / haut, None, 256.0, &|_: [i32; 3]| false);
    };
    relever(&mut e);
    assert_eq!(e.lignes_de_niveau.len(), 3);
    let mut v = Vec::new();
    for _ in 0..2 {
        v = textes_places(&ctx, &mut e, ecran());
    }
    let inspecteur = egui::containers::panel::PanelState::load(&ctx, egui::Id::new("inspecteur"))
        .expect("l'inspecteur est un panneau")
        .rect;
    let tete = |v: &[(String, egui::Rect)], t: &str| {
        v.iter()
            .find(|(x, _)| x == t)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("pas de tête « {t} »"))
    };
    // La BOÎTE de la tête — le texte seul se mesure à ses glyphes, qu'un
    // jambage de « y » tire vers le bas.
    let boite = |i: usize| {
        egui::AreaState::load(&ctx, egui::Id::new(("tête de niveau", i)))
            .expect("une tête est une zone d'egui")
            .rect()
    };
    for l in &e.lignes_de_niveau {
        let texte = tete(&v, &format!("{} · y {}", l.nom, l.y));
        let r = boite(l.niveau);
        assert!(
            r.contains(texte.center()),
            "{} : le texte est dans sa tête",
            l.nom
        );
        let y = (1.0 - l.ndc_y) * 0.5 * haut;
        assert!(
            (r.center().y - y).abs() <= 1.0,
            "{} : la tête centrée à {} pour une ligne à {y}",
            l.nom,
            r.center().y
        );
        assert!(
            r.right() <= inspecteur.left(),
            "{} : pas sous l'inspecteur",
            l.nom
        );
        assert!(
            r.right() >= inspecteur.left() - 40.0,
            "{} : au bout DROIT",
            l.nom
        );
    }

    // Un clic sur la tête de l'étage 2 y bâtit.
    let r = tete(&v, "Étage 2 · y 70");
    for presse in [true, false] {
        let mut entree = ecran();
        entree.events = vec![
            egui::Event::PointerMoved(r.center()),
            egui::Event::PointerButton {
                pos: r.center(),
                button: egui::PointerButton::Primary,
                pressed: presse,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        textes_places(&ctx, &mut e, entree);
    }
    assert_eq!((e.plan.actif, e.plan.y, e.niveaux.actif), (true, 70, 2));
    relever(&mut e);

    // La tête du sol, attrapée douze points SOUS sa ligne et glissée de
    // quatre-vingt-dix points vers le bas : un bloc fait 900 / 32 points,
    // donc 3,2 blocs — 56,8, la frontière la plus proche est 57. Jusqu'à la
    // souris, ce serait 102 points, 56 ; mesuré depuis l'endroit où egui
    // reconnaît le glisser, 59.
    let r = boite(0);
    let prise = r.center() + egui::vec2(0.0, 12.0);
    assert!(r.contains(prise), "témoin : on attrape bien la tête");
    let etapes = [
        (prise, Some(true)),
        (prise + egui::vec2(0.0, 40.0), None),
        (prise + egui::vec2(0.0, 90.0), None),
        (prise + egui::vec2(0.0, 90.0), Some(false)),
    ];
    for (ou, bouton) in etapes {
        let mut entree = ecran();
        entree.events = vec![egui::Event::PointerMoved(ou)];
        if let Some(presse) = bouton {
            entree.events.push(egui::Event::PointerButton {
                pos: ou,
                button: egui::PointerButton::Primary,
                pressed: presse,
                modifiers: egui::Modifiers::NONE,
            });
        }
        textes_places(&ctx, &mut e, entree);
        relever(&mut e);
    }
    assert_eq!(e.niveaux.liste[0].y, 57, "de ce que la souris a parcouru");
    assert_eq!(
        (e.plan.y, e.niveaux.actif),
        (70, 2),
        "glisser le sol ne bâtit pas dessus"
    );
}

/// **L'assistant de dégradé se dessine sous le peintre, et répond à la
/// main** : un clic choisit une case, le clic droit donne à une case libre
/// le bloc suivant — rien à une épinglée —, « Vers le dégradé » remplit le
/// peintre. Les pastilles n'ont pas de texte : leur boîte se relit sous
/// `ID_RANGEE_DE_GAMME`.
#[test]
fn l_assistant_de_degrade_se_dessine_et_repond() {
    use std::sync::Arc;
    use tf_app::gamme::{bandes, Case, Filtres, Gamme};
    use tf_app::interface::ID_RANGEE_DE_GAMME;
    use tf_assets::couleur::{oklab, table_lineaire, CouleurDeBloc, Couleurs};
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let ecran = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        ..Default::default()
    };
    let gris = |v: u8| {
        let l = [table_lineaire()[v as usize]; 3];
        CouleurDeBloc {
            nom: format!("minecraft:gris_{v:03}"),
            lineaire: l,
            oklab: oklab(l),
            cube: true,
            opaque: true,
            une_texture: true,
        }
    };
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.poser_couleurs(Arc::new(Couleurs::depuis(
        (0..=51).map(|k| gris((k * 5) as u8)).collect(),
    )));
    e.mode = tf_render::controles::Mode::Conception;
    e.outil = tf_app::etat::Outil::Degrade;
    let bouts = ["minecraft:gris_000", "minecraft:gris_255"].map(String::from);
    e.gamme = Gamme::repartie(&bouts, 6, Filtres::default());
    // Sous la fiche du peintre, il est sous le pli : on le fait amener —
    // une demi-seconde d'images, le défilement s'anime.
    e.montrer_gamme = true;
    let mut v = Vec::new();
    for _ in 0..30 {
        v = textes_places(&ctx, &mut e, ecran());
    }
    assert!(
        v.iter().any(|(t, _)| t == "Assistant de dégradé"),
        "{:?}",
        v.iter()
            .map(|(t, r)| (t.as_str(), r.top() as i32))
            .collect::<Vec<_>>()
    );
    assert!(
        !e.montrer_gamme,
        "la demande retombe une fois servie — sinon elle disputerait la molette"
    );
    let boite = ctx
        .data(|d| d.get_temp::<egui::Rect>(egui::Id::new(ID_RANGEE_DE_GAMME)))
        .expect("la rangée range sa boîte");
    let inspecteur = egui::containers::panel::PanelState::load(&ctx, egui::Id::new("inspecteur"))
        .expect("l'inspecteur est un panneau")
        .rect;
    assert!(
        inspecteur.contains_rect(boite) && boite.bottom() < 900.0,
        "amenée à l'écran : {boite:?} dans {inspecteur:?}"
    );
    let centre = |i: usize| {
        let pas = boite.width() / 6.0;
        egui::pos2(boite.left() + pas * (i as f32 + 0.5), boite.center().y)
    };
    let v = cliquer_en(&ctx, &mut e, centre(2), egui::PointerButton::Primary);
    assert_eq!(e.case_de_gamme, Some(2));
    assert!(
        v.iter().any(|(t, _)| t == "Case 3"),
        "la case choisie se règle"
    );
    let avant = e.gamme_resolue()[2].bloc.clone();
    cliquer_en(&ctx, &mut e, centre(2), egui::PointerButton::Secondary);
    assert_eq!(e.gamme.cases[2], Case::Libre { rang: 1 });
    assert_ne!(e.gamme_resolue()[2].bloc, avant, "le bloc suivant");
    cliquer_en(&ctx, &mut e, centre(0), egui::PointerButton::Secondary);
    assert_eq!(e.gamme.cases[0], Case::Epinglee(bouts[0].clone()));
    let v = textes_places(&ctx, &mut e, ecran());
    let b = place(&v, "Vers le dégradé").expect("le bouton d'envoi");
    cliquer_en(&ctx, &mut e, b.center(), egui::PointerButton::Primary);
    assert_eq!(
        e.degrade.params.get("blocs"),
        Some(&Valeur::Melange(bandes(&e.gamme_resolue())))
    );
}

/// Un mur plein en x = 20, et deux notes sur sa face ouest, l'œil à vingt
/// blocs vers l'est — relevées pour une image de `larg × haut`.
fn deux_notes(larg: f32, haut: f32) -> Etat {
    use tf_world::selection::Direction;
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.vue = tf_render::controles::Vue::nouvelle([0.5, 70.5, 0.5], 0.0, 0.0);
    e.notes
        .ajouter(
            BlockPos::new(20, 70, 0),
            Direction::MoinsX,
            [60, -40],
            "Porte du donjon",
        )
        .unwrap();
    e.notes
        .ajouter(
            BlockPos::new(20, 74, -5),
            Direction::MoinsX,
            [-80, 30],
            "Tour",
        )
        .unwrap();
    relever_les_notes(&mut e, larg, haut);
    e
}

fn relever_les_notes(e: &mut Etat, larg: f32, haut: f32) {
    relever_les_notes_dans(e, larg, haut, &|_| false);
}

fn relever_les_notes_dans(e: &mut Etat, larg: f32, haut: f32, solide: &dyn Fn([i32; 3]) -> bool) {
    let c = e.camera(&tf_render::Camera {
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Default::default()
    });
    e.relever_vise(&c, larg / haut, None, 256.0, solide);
}

/// **Les étiquettes des notes se posent à leur décalage, et répondent à la
/// main** — le CENTRE de l'étiquette est la pointe plus le décalage, la
/// pointe là où la caméra la met ; glisser déplace l'étiquette de ce que la
/// souris a parcouru, pas jusqu'à la souris ; un clic la choisit, le clic
/// droit propose de la retirer — et la retire.
#[test]
fn les_etiquettes_des_notes_se_posent_et_repondent() {
    use tf_app::etat::Outil;
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let (larg, haut) = (1400.0_f32, 900.0_f32);
    let ecran = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(larg, haut),
        )),
        ..Default::default()
    };
    let mut e = deux_notes(larg, haut);
    assert_eq!(e.reperes_de_notes.len(), 2, "témoin : les deux à l'écran");
    let mut v = Vec::new();
    for _ in 0..2 {
        v = textes_places(&ctx, &mut e, ecran());
    }
    let boite = |i: usize| {
        egui::AreaState::load(&ctx, egui::Id::new(("note", i)))
            .expect("une étiquette est une zone d'egui")
            .rect()
    };
    for r in &e.reperes_de_notes {
        let pointe = egui::pos2((r.ndc[0] + 1.0) * 0.5 * larg, (1.0 - r.ndc[1]) * 0.5 * haut);
        let attendu = pointe + egui::vec2(r.decalage[0] as f32, r.decalage[1] as f32);
        let b = boite(r.note);
        assert!(
            (b.center() - attendu).length() <= 1.0,
            "{} : centrée en {:?}, attendue en {attendu:?}",
            r.texte,
            b.center()
        );
        let texte = place(&v, &r.texte).expect("le texte s'affiche");
        assert!(
            b.contains(texte.center()),
            "{} : le texte dans sa boîte",
            r.texte
        );
    }

    // Glisser « Porte du donjon », attrapée à droite de son centre, de
    // (50, 30) : son décalage passe de (60, −40) à (110, −10).
    let prise = boite(0).center() + egui::vec2(12.0, 2.0);
    let etapes = [
        (prise, Some(true)),
        (prise + egui::vec2(20.0, 10.0), None),
        (prise + egui::vec2(50.0, 30.0), None),
        (prise + egui::vec2(50.0, 30.0), Some(false)),
    ];
    for (ou, bouton) in etapes {
        let mut entree = ecran();
        entree.events = vec![egui::Event::PointerMoved(ou)];
        if let Some(presse) = bouton {
            entree.events.push(egui::Event::PointerButton {
                pos: ou,
                button: egui::PointerButton::Primary,
                pressed: presse,
                modifiers: egui::Modifiers::NONE,
            });
        }
        textes_places(&ctx, &mut e, entree);
        relever_les_notes(&mut e, larg, haut);
    }
    assert_eq!(
        e.notes.liste()[0].decalage,
        [110, -10],
        "de ce que la souris a parcouru"
    );
    assert_eq!(e.note_choisie, None, "glisser ne choisit pas");
    assert!(e.notes_a_garder().is_some());

    // Un clic sur « Tour » la choisit : l'outil Note en main.
    textes_places(&ctx, &mut e, ecran());
    let tour = boite(1).center();
    for presse in [true, false] {
        let mut entree = ecran();
        entree.events = vec![
            egui::Event::PointerMoved(tour),
            egui::Event::PointerButton {
                pos: tour,
                button: egui::PointerButton::Primary,
                pressed: presse,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        textes_places(&ctx, &mut e, entree);
    }
    assert_eq!(e.note_choisie, Some(1));
    assert_eq!(
        (e.mode, e.outil),
        (tf_render::controles::Mode::Conception, Outil::Note)
    );

    // Le clic droit sur « Porte du donjon » : son menu, puis « Retirer ».
    relever_les_notes(&mut e, larg, haut);
    textes_places(&ctx, &mut e, ecran());
    let porte = boite(0).center();
    let menu = cliquer_en(&ctx, &mut e, porte, egui::PointerButton::Secondary);
    assert!(
        place(&menu, "Modifier le texte").is_some(),
        "le menu propose de changer le texte"
    );
    let retirer = menu
        .iter()
        .filter(|(t, r)| t.ends_with("Retirer") && r.center().x < 1000.0)
        .map(|(_, r)| *r)
        .next()
        .expect("« Retirer » dans le menu de l'étiquette");
    cliquer_en(&ctx, &mut e, retirer.center(), egui::PointerButton::Primary);
    assert_eq!(e.notes.len(), 1);
    assert_eq!(e.notes.liste()[0].texte, "Tour");
    assert_eq!(
        e.note_choisie,
        Some(0),
        "toujours « Tour », un rang plus bas"
    );
}

/// **La fiche de la Note dit ce qu'un clic posera** — le texte de la
/// prochaine note, ce qui ne va pas avec lui, la note choisie et son lieu,
/// la liste des notes du monde ; sans rien poser d'elle-même.
#[test]
fn la_fiche_de_la_note_dit_ce_qu_un_clic_posera() {
    use tf_app::etat::Outil;
    let mut e = deux_notes(1400.0, 900.0);
    e.agir(tf_app::gestes::Action::Outil(Outil::Note));
    let t = texte_affiche(&mut e);
    for a in [
        "Texte de la prochaine note",
        "Tapez le texte",
        "2 notes dans ce monde",
        "Porte du donjon",
        "Tour",
        "Montrer les notes dans la vue",
    ] {
        assert!(t.contains(a), "« {a} » absent :\n{t}");
    }
    assert!(!t.contains("Note choisie"), "rien de choisi :\n{t}");

    e.texte_de_note = "à\tfinir".into();
    let t = texte_affiche(&mut e);
    assert!(
        t.contains("sans tabulation"),
        "le refus se lit avant le clic :\n{t}"
    );
    e.texte_de_note = "À finir".into();
    let t = texte_affiche(&mut e);
    assert!(t.contains("Clic gauche sur une face"), "{t}");

    e.choisir_note(0);
    let t = texte_affiche(&mut e);
    assert!(t.contains("Note choisie · 20, 70, 0 · face ouest"), "{t}");
    assert_eq!(e.notes.len(), 2, "dessiner ne pose rien");
    assert!(e.notes_a_garder().is_none(), "ni n'écrit");
}

/// **Une note dont la pointe tombe sous un panneau n'a pas d'étiquette** :
/// elle désignerait ce qu'on ne voit pas. La pointe est DANS l'image — c'est
/// l'inspecteur qui la couvre, pas le bord de la vue —, donc le relevé la
/// garde et c'est le dessin qui doit la taire.
#[test]
fn une_note_sous_l_inspecteur_n_a_pas_d_etiquette() {
    use tf_world::selection::Direction;
    let (larg, haut) = (1400.0_f32, 900.0_f32);
    let mut e = deux_notes(larg, haut);
    // Vers le sud, donc à droite de l'image quand on regarde l'est : à 13
    // blocs de l'axe pour 19,5 de profondeur, ndc x ≈ 0,92.
    e.notes
        .ajouter(
            BlockPos::new(20, 70, 13),
            Direction::MoinsX,
            [0, -30],
            "Sous l'inspecteur",
        )
        .unwrap();
    relever_les_notes(&mut e, larg, haut);
    let r = e
        .reperes_de_notes
        .iter()
        .find(|r| r.texte == "Sous l'inspecteur")
        .expect("dans l'image, le relevé la garde")
        .clone();
    let ctx = egui::Context::default();
    let entree = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(larg, haut),
        )),
        ..Default::default()
    };
    let _ = ctx.run(entree(), |ctx| tf_app::interface::dessiner(ctx, &mut e));
    let mut zone = egui::Rect::NOTHING;
    let sortie = ctx.run(entree(), |ctx| {
        tf_app::interface::dessiner(ctx, &mut e);
        zone = ctx.available_rect();
    });
    let pointe = egui::pos2((r.ndc[0] + 1.0) * 0.5 * larg, (1.0 - r.ndc[1]) * 0.5 * haut);
    assert!(
        pointe.x < larg && !zone.contains(pointe),
        "témoin : la pointe {pointe:?} est dans l'image et hors de la vue libre {zone:?}"
    );
    fn textes(s: &egui::Shape, v: &mut Vec<String>) {
        match s {
            egui::Shape::Text(t) => v.push(t.galley.text().to_string()),
            egui::Shape::Vec(l) => l.iter().for_each(|s| textes(s, v)),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for s in &sortie.shapes {
        textes(&s.shape, &mut v);
    }
    assert!(v.iter().any(|t| t == "Porte du donjon"), "témoin : {v:?}");
    assert!(v.iter().any(|t| t == "Tour"), "témoin : {v:?}");
    assert!(
        !v.iter().any(|t| t == "Sous l'inspecteur"),
        "une étiquette pour une pointe qu'on ne voit pas : {v:?}"
    );
    assert!(
        egui::AreaState::load(&ctx, egui::Id::new(("note", r.note))).is_none(),
        "ni de zone qui répondrait à la main"
    );
}

/// **Une note CACHÉE pâlit, et sa flèche passe en tirets** — l'étiquette
/// reste, elle dit où est la note ; mais un trait plein désignerait une face
/// qu'on ne voit pas d'ici. Mesuré contre un TÉMOIN : la même image, rien
/// devant.
#[test]
fn une_note_cachee_palit_et_sa_fleche_passe_en_tirets() {
    use egui::Color32;
    type Traits = Vec<(f32, Color32)>;
    type Textes = Vec<(String, Color32)>;
    /// Ce qu'une image dessine : chaque trait (épaisseur, couleur), et la
    /// couleur de chaque texte.
    fn image(e: &mut Etat, larg: f32, haut: f32) -> (Traits, Textes) {
        fn recueillir(s: &egui::Shape, traits: &mut Traits, textes: &mut Textes) {
            match s {
                egui::Shape::LineSegment { stroke, .. } => {
                    if let egui::epaint::ColorMode::Solid(c) = stroke.color {
                        traits.push((stroke.width, c));
                    }
                }
                egui::Shape::Text(t) => {
                    let c = t
                        .galley
                        .job
                        .sections
                        .first()
                        .map_or(t.fallback_color, |s| s.format.color);
                    textes.push((t.galley.text().to_string(), c));
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| recueillir(s, traits, textes)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let entree = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(larg, haut),
            )),
            ..Default::default()
        };
        // La première image mesure les zones sans les montrer.
        let _ = ctx.run(entree(), |ctx| tf_app::interface::dessiner(ctx, e));
        let sortie = ctx.run(entree(), |ctx| tf_app::interface::dessiner(ctx, e));
        let (mut traits, mut textes) = (Vec::new(), Vec::new());
        for s in &sortie.shapes {
            recueillir(&s.shape, &mut traits, &mut textes);
        }
        (traits, textes)
    }
    let (larg, haut) = (1400.0_f32, 900.0_f32);
    let mut e = deux_notes(larg, haut);
    let (traits0, textes0) = image(&mut e, larg, haut);
    // Un bloc sur la ligne de l'œil à la pointe de « Tour », (20 ; 74,5 ;
    // −4,5) : à 45 % du chemin, le rayon passe en (9,3 ; 72,3 ; −1,75).
    relever_les_notes_dans(&mut e, larg, haut, &|q| q == [9, 72, -2]);
    assert_eq!(
        e.reperes_de_notes
            .iter()
            .map(|r| r.cachee)
            .collect::<Vec<_>>(),
        [false, true],
        "témoin : « Tour » seule est cachée"
    );
    let (traits, textes) = image(&mut e, larg, haut);
    let p = e.palette();
    let pale = |c: Color32| c.gamma_multiply(0.55);
    let compte =
        |t: &Traits, l: f32, c: Color32| t.iter().filter(|(w, k)| *w == l && *k == c).count();
    assert_eq!(
        compte(&traits0, 1.5, pale(p.texte)),
        0,
        "témoin : rien de pâle sans rien devant"
    );
    assert_eq!(
        compte(&traits, 1.5, p.texte) + 1,
        compte(&traits0, 1.5, p.texte),
        "un trait plein de moins"
    );
    assert_eq!(
        compte(&traits, 3.5, p.fenetre) + 1,
        compte(&traits0, 3.5, p.fenetre),
        "et son liseré"
    );
    assert!(
        compte(&traits, 1.5, pale(p.texte)) >= 3,
        "des tirets : {traits:?}"
    );
    let couleur = |t: &Textes, x: &str| t.iter().find(|(s, _)| s == x).map(|(_, c)| *c);
    assert_eq!(couleur(&textes0, "Tour"), Some(p.texte), "témoin");
    assert_eq!(couleur(&textes, "Tour"), Some(pale(p.texte)), "pâlie");
    assert_eq!(
        couleur(&textes, "Porte du donjon"),
        Some(p.texte),
        "l'autre, non"
    );
}

/// Chaque texte que l'image peint, sa place, et la ROGNURE sous laquelle il
/// se peint — pour un texte de l'inspecteur, la vue de son défilement.
fn textes_et_rognures(sortie: &egui::FullOutput) -> Vec<(String, egui::Rect, egui::Rect)> {
    fn recueillir(
        s: &egui::Shape,
        rognure: egui::Rect,
        v: &mut Vec<(String, egui::Rect, egui::Rect)>,
    ) {
        match s {
            egui::Shape::Text(x) => v.push((
                x.galley.text().to_string(),
                s.visual_bounding_rect(),
                rognure,
            )),
            egui::Shape::Vec(l) => l.iter().for_each(|s| recueillir(s, rognure, v)),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for c in &sortie.shapes {
        recueillir(&c.shape, c.clip_rect, &mut v);
    }
    v
}

/// **Le navigateur demandé au lancement se montre EN HAUT de l'inspecteur**
/// — `--projet` pose la demande avant la première image, sur un écran trop
/// court pour que la section y soit sans défiler. Les animations du thème
/// restent ACTIVES : le pli s'ouvre et l'inspecteur défile en plusieurs
/// images. Quatre inspecteurs, dont celui du Mètre, sa mesure posée : sa
/// fiche porte une GRILLE, neuve à la première image, et egui REJOUE
/// l'image — la passe jetée dessine la grille au plus étroit, ce n'est pas
/// la mise en page qu'on voit. Servie d'office, la demande y visait une
/// place qui n'existe pas, et le titre ne se peignait plus du tout : elle
/// tient jusqu'à ce que le titre soit à l'écran, et le test EXIGE qu'une
/// passe ait été jetée. Partout, le titre finit en haut de la vue — rien ne
/// s'y peint au-dessus de lui —, sa première rubrique sous lui, et la
/// demande retombe.
#[test]
fn le_navigateur_demande_au_lancement_se_montre() {
    use tf_app::etat::Outil;
    use tf_render::controles::Mode;
    let (larg, haut) = (1400.0_f32, 520.0_f32);
    let ecran = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(larg, haut),
        )),
        ..Default::default()
    };
    let mut jetees = 0;
    for (nom, outil) in [
        ("au Monde, la boîte en main", None),
        ("la Forme en main", Some(Outil::Forme)),
        ("le Dégradé en main", Some(Outil::Degrade)),
        ("le Mur en main", Some(Outil::Mur)),
        ("le Mètre en main", Some(Outil::Metre)),
    ] {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        // Assez de lignes pour que le titre PUISSE monter en haut : sous lui,
        // la section tient plus que la vue — dans l'allure la plus DENSE.
        let etages: Vec<String> = (0..18)
            .map(|i| format!("Étage {i}:{}", 60 + 4 * i))
            .collect();
        let (niveaux, _) = tf_app::gestes::Niveaux::depuis_texte(&etages.join(";")).unwrap();
        e.niveaux = niveaux;
        if let Some(o) = outil {
            e.choisir_outil(o);
        }
        if outil == Some(Outil::Degrade) {
            use std::sync::Arc;
            use tf_app::gamme::{Filtres, Gamme};
            use tf_assets::couleur::{oklab, table_lineaire, CouleurDeBloc, Couleurs};
            let gris = |v: u8| {
                let l = [table_lineaire()[v as usize]; 3];
                CouleurDeBloc {
                    nom: format!("minecraft:gris_{v:03}"),
                    lineaire: l,
                    oklab: oklab(l),
                    cube: true,
                    opaque: true,
                    une_texture: true,
                }
            };
            e.poser_couleurs(Arc::new(Couleurs::depuis(
                (0..=51).map(|k| gris((k * 5) as u8)).collect(),
            )));
            let bouts = ["minecraft:gris_000", "minecraft:gris_255"].map(String::from);
            e.gamme = Gamme::repartie(&bouts, 6, Filtres::default());
        }
        if outil == Some(Outil::Metre) {
            e.metre = Some(tf_app::gestes::Mesure {
                a: BlockPos::new(0, 0, 0),
                b: BlockPos::new(9, 4, 2),
                fige: true,
            });
        }
        // Sans demande — deux images, le temps que les panneaux se posent —,
        // la section est sous le pli : son titre ne se peint pas, ou plus bas
        // que l'écran.
        let (temoin, mut copie) = (egui::Context::default(), e.clone());
        textes_places(&temoin, &mut copie, ecran());
        let avant = textes_places(&temoin, &mut copie, ecran());
        let replie = place(&avant, "Projet");
        assert!(
            replie.is_none_or(|r| r.min.y > haut),
            "{nom} : sans demande, sous le pli : {replie:?}"
        );

        let ctx = egui::Context::default();
        // Le navigateur range ce que le Dessin construit : le demander y
        // fait passer, d'où qu'on vienne.
        e.montrer_le_projet();
        assert_eq!(e.mode, Mode::Conception, "{nom}");
        let images = 60;
        let mut sortie = None;
        for _ in 0..images {
            sortie = Some(ctx.run(ecran(), |ctx| tf_app::interface::dessiner(ctx, &mut e)));
        }
        jetees += ctx.cumulative_pass_nr() - images;
        let textes = textes_et_rognures(&sortie.unwrap());
        // Une rubrique se peint précédée de son icône.
        let trouver = |t: &str| {
            textes
                .iter()
                .find(|(x, _, _)| x.ends_with(t))
                .map(|(_, r, rognure)| (*r, *rognure))
        };
        let (titre, vue) = trouver("Projet").expect("le titre de la section");
        assert!(!e.montrer_projet, "{nom} : la demande retombe");
        assert!(
            vue.contains_rect(titre),
            "{nom} : le titre est dans la vue : {titre:?} dans {vue:?}"
        );
        // En HAUT : rien de la vue ne se peint au-dessus de lui.
        let dessus: Vec<_> = textes
            .iter()
            .filter(|(_, r, rognure)| *rognure == vue && r.bottom() <= titre.top())
            .map(|(x, r, _)| (x.as_str(), r.top()))
            .collect();
        assert!(dessus.is_empty(), "{nom} : au-dessus du titre, {dessus:?}");
        let (niveaux, _) = trouver("Niveaux  ·  18").expect("la première rubrique");
        assert!(
            vue.contains_rect(niveaux) && niveaux.top() > titre.bottom(),
            "{nom} : sa première rubrique, sous lui : {niveaux:?}"
        );
    }
    assert!(jetees > 0, "une image au moins a été rejouée");
}

/// **Le navigateur de projet se dessine, et un clic y mène.** Replié
/// d'abord — sous l'historique, il serait sous le pli de l'écran —, il
/// s'ouvre par *Affichage › Navigateur de projet*, et l'inspecteur défile
/// jusqu'à lui : ses lignes sont alors À L'ÉCRAN (une rangée hors de la vue
/// ne se peint pas). Ses rubriques disent leur compte, un clic sur un niveau
/// ouvre son plan, et une recherche qui ne trouve rien le dit.
#[test]
fn le_navigateur_de_projet_se_dessine_et_un_clic_y_mene() {
    let ctx = egui::Context::default();
    // Sans animation, défilement compris : il a lieu à l'image même.
    ctx.style_mut(|s| {
        s.animation_time = 0.0;
        s.scroll_animation = egui::style::ScrollAnimation::none();
    });
    let (larg, haut) = (1400.0_f32, 900.0_f32);
    let ecran = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(larg, haut),
        )),
        ..Default::default()
    };
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    let (niveaux, _) =
        tf_app::gestes::Niveaux::depuis_texte("Sol:60;Étage 1:65;Étage 2:70").unwrap();
    e.niveaux = niveaux;
    e.notes
        .ajouter(
            BlockPos::new(3, 61, 0),
            tf_world::selection::Direction::PlusZ,
            [0, 0],
            "Porte du donjon",
        )
        .unwrap();

    // « Repliée » ne se lit que sur une section À L'ÉCRAN — hors de
    // l'écran, ses lignes manqueraient aussi bien ouverte. Or chaque
    // opération ajoutée au catalogue la pousse plus bas : on la regarde
    // d'abord sur un écran assez haut pour TOUT l'inspecteur, puis on revient
    // à 900 points, où le menu doit la ramener.
    let tout = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(larg, 3000.0),
        )),
        ..Default::default()
    };
    // Le navigateur range ce que le Dessin construit : il n'est que là.
    e.choisir_mode(tf_render::controles::Mode::Conception);
    textes_places(&ctx, &mut e, tout.clone());
    let v = textes_places(&ctx, &mut e, tout.clone());
    assert!(place(&v, "Projet").is_some(), "le titre de la section");
    assert!(place(&v, "Niveaux  ·  3").is_none(), "repliée d'abord");
    // Au Monde, pas de navigateur — et le menu y mène quand même.
    e.choisir_mode(tf_render::controles::Mode::Edition);
    textes_places(&ctx, &mut e, tout.clone());
    let v = textes_places(&ctx, &mut e, tout);
    assert!(place(&v, "Projet").is_none(), "pas au Monde");
    let v = textes_places(&ctx, &mut e, ecran());

    let affichage = place(&v, "Affichage").expect("le menu Affichage");
    let menu = cliquer_en(
        &ctx,
        &mut e,
        affichage.center(),
        egui::PointerButton::Primary,
    );
    let entree = place(&menu, "Navigateur de projet").expect("son entrée au menu");
    cliquer_en(&ctx, &mut e, entree.center(), egui::PointerButton::Primary);
    // Servie quand sa place n'a plus bougé de deux images : egui défile une
    // image en retard.
    let mut v = Vec::new();
    for _ in 0..10 {
        v = textes_places(&ctx, &mut e, ecran());
        if !e.montrer_projet {
            break;
        }
    }
    assert!(!e.montrer_projet, "la demande est servie");
    assert_eq!(
        e.mode,
        tf_render::controles::Mode::Conception,
        "le menu mène au Dessin"
    );
    for compte in ["Niveaux  ·  3", "Vues  ·  1", "Notes  ·  1"] {
        assert!(place(&v, compte).is_some(), "« {compte} » manque : {v:?}");
    }
    let etage = v
        .iter()
        .find(|(t, _)| t == "Étage 1")
        .map(|(_, r)| *r)
        .expect("la ligne du niveau est à l'écran");
    assert!(etage.max.y <= haut, "défilée jusqu'à l'écran : {etage:?}");
    assert!(place(&v, "y = 65").is_some(), "le détail de la ligne");

    cliquer_en(&ctx, &mut e, etage.center(), egui::PointerButton::Primary);
    assert!(e.en_plan.is_some(), "un clic sur le niveau ouvre son plan");
    assert_eq!(e.plan.y, 65);
    assert!(
        e.demande.is_none(),
        "aller quelque part n'envoie rien au moteur"
    );

    // La section est la DERNIÈRE de l'inspecteur : chaque opération ajoutée
    // au catalogue la pousse plus bas, et ce que la recherche trouve finit
    // sous le pli de l'écran. On la ramène comme le menu la ramène — ce que
    // la main fait en faisant défiler. Le défilement d'egui est ANIMÉ — un
    // dixième de seconde au moins, et une image sans horloge en vaut 1/60 :
    // on laisse passer une demi-seconde.
    e.recherche_du_projet = "ETAGE".into();
    e.montrer_le_projet();
    let mut v = Vec::new();
    for _ in 0..30 {
        v = textes_places(&ctx, &mut e, ecran());
    }
    assert!(
        place(&v, "Niveaux  ·  2").is_some(),
        "la recherche filtre : {v:?}"
    );
    assert!(place(&v, "Notes  ·  1").is_none());
    e.recherche_du_projet = "zzz".into();
    let v = textes_places(&ctx, &mut e, ecran());
    assert!(place(&v, "rien ne répond à « zzz »").is_some());
}

/// **La fiche de l'élément choisi se dessine** — ce qu'il est et sa taille,
/// son type, ses champs, où il en est, ses gestes —, dans les deux modes :
/// le navigateur en choisit aussi depuis l'Édition. Une porte montre son pan
/// et ses deux sens ; une fenêtre, qui se dessine pareil des deux côtés, ne
/// les montre pas. L'inspecteur cesse de défiler vers elle une fois là.
#[test]
fn la_fiche_de_l_element_choisi_se_dessine() {
    use tf_app::etat::EtatDeLElement;
    use tf_ops::elements::{
        Document, Element, Gabarit, GabaritMur, GabaritOuverture, GenreOuverture, Implantation,
        TypeElement,
    };
    let ouverture = |genre| {
        Gabarit::Ouverture(GabaritOuverture {
            genre,
            remplissage: Some("minecraft:oak_door".into()),
            relier: false,
            largeur: 1,
            hauteur: 2,
            allege: 0,
        })
    };
    let un_type = |id: u64, nom: &str, gabarit: Gabarit| TypeElement {
        id,
        nom: nom.into(),
        gabarit: gabarit.normaliser().unwrap(),
    };
    let element = |id: u64, type_id: u64, implantation: Implantation| Element {
        id,
        type_id,
        dim: tf_world::source::Dimension::Overworld,
        monde: tf_world::coords::Height::MODERNE,
        implantation,
    };
    let dans_le_mur = |debut: u32| Implantation::Ouverture {
        hote: 2,
        segment: 0,
        debut,
        retourne: false,
        miroir: false,
    };
    let doc = Document {
        prochain: 6,
        types: vec![
            un_type(
                1,
                "Colombage",
                Gabarit::Mur(GabaritMur {
                    remplissage: "minecraft:oak_planks".into(),
                    cadre: None,
                    entraxe: 0,
                    epaisseur: 1,
                    hauteur: 4,
                }),
            ),
            un_type(3, "Porte", ouverture(GenreOuverture::Porte)),
            un_type(4, "Fenêtre", ouverture(GenreOuverture::Fenetre)),
        ],
        elements: vec![
            element(
                2,
                1,
                Implantation::Mur {
                    points: vec![[0, 0], [10, 0]],
                    ferme: false,
                    base: 64,
                },
            ),
            element(5, 3, dans_le_mur(3)),
            element(6, 4, dans_le_mur(7)),
        ],
    };
    for mode in [
        tf_render::controles::Mode::Edition,
        tf_render::controles::Mode::Conception,
    ] {
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.mode = mode;
        e.editable = true;
        e.suivre_elements(tf_app::moteur::Elements {
            doc: std::sync::Arc::new(doc.clone()),
            erreur: None,
            version: 1,
        });
        let t = texte_affiche(&mut e);
        assert!(
            !t.contains("Élément ·"),
            "rien de choisi, pas de fiche : {t}"
        );
        assert!(e.choisir_element(2));
        assert!(e.montrer_element);
        let t = texte_affiche(&mut e);
        for attendu in [
            "Élément · mur n° 2",
            "le mur n° 2 « Colombage » · 11 × 4 × 1 — 2 ouverture(s), qui le suivent",
            "Colombage · le sien",
            "base",
            "Sur le niveau",
            "déplacer",
            "Appliquer",
            "Rétablir",
            "Montrer",
            "Prendre son type",
            "Échap pour le lâcher",
        ] {
            assert!(t.contains(attendu), "{mode:?} : « {attendu} » manque : {t}");
        }
        assert!(!e.montrer_element, "{mode:?} : la fiche est à l'écran");
        assert!(e.demande.is_none(), "dessiner n'envoie rien tout seul");

        e.element_choisi.as_mut().unwrap().regler_hauteur(66);
        let t = texte_affiche(&mut e);
        assert!(
            t.contains("modifié — pas encore appliqué : ses 2 ouverture(s) suivront"),
            "{t}"
        );
        e.element_choisi.as_mut().unwrap().type_id = 3;
        let t = texte_affiche(&mut e);
        assert!(t.contains("Porte · au lieu de « Colombage »"), "{t}");
        let Some(EtatDeLElement::Refus(phrase)) = e.etat_de_l_element() else {
            panic!("un mur ne prend pas un type de porte");
        };
        assert!(t.contains(&phrase), "le refus se lit : {phrase} / {t}");
        assert!(e.demande.is_none());

        e.choisir_element(5);
        let t = texte_affiche(&mut e);
        for attendu in [
            "Élément · ouverture n° 5",
            "dans le mur n° 2",
            "pan n° 1, case",
            "tournée de l'autre côté",
            "charnière de l'autre côté",
        ] {
            assert!(t.contains(attendu), "{mode:?} : « {attendu} » manque : {t}");
        }
        assert!(
            !t.contains("Sur le niveau"),
            "une porte n'a pas de niveau : {t}"
        );
        e.choisir_element(6);
        let t = texte_affiche(&mut e);
        assert!(t.contains("Élément · ouverture n° 6"), "{t}");
        assert!(
            !t.contains("charnière"),
            "une fenêtre n'a pas de sens : {t}"
        );
    }
}

/// **Choisir un élément amène sa fiche OUVERTE à l'écran** — même repliée
/// d'un clic, même l'inspecteur défilé jusqu'au navigateur, tout en bas. Le
/// Ctrl + clic se fait en regardant la VUE, et la fiche s'ouvre sous « Sous
/// le curseur », au-dessus de ce qu'on voyait : sans la demande, le choix
/// aurait lieu hors de l'écran, et rien ne dirait qu'il a eu lieu.
#[test]
fn choisir_un_element_amene_sa_fiche_ouverte_a_l_ecran() {
    use tf_ops::elements::{Document, Element, Gabarit, GabaritMur, Implantation, TypeElement};
    let (larg, haut) = (1400.0_f32, 520.0_f32);
    let ecran = |events: Vec<egui::Event>| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(larg, haut),
        )),
        events,
        ..Default::default()
    };
    let mur = |id: u64, z: i32| Element {
        id,
        type_id: 1,
        dim: tf_world::source::Dimension::Overworld,
        monde: tf_world::coords::Height::MODERNE,
        implantation: Implantation::Mur {
            points: vec![[0, z], [10, z]],
            ferme: false,
            base: 64,
        },
    };
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    // Assez de lignes sous le navigateur pour que son titre monte EN HAUT,
    // et que la fiche, au-dessus, sorte de la vue.
    let etages: Vec<String> = (0..12)
        .map(|i| format!("Étage {i}:{}", 60 + 4 * i))
        .collect();
    let (niveaux, _) = tf_app::gestes::Niveaux::depuis_texte(&etages.join(";")).unwrap();
    e.niveaux = niveaux;
    e.suivre_elements(tf_app::moteur::Elements {
        doc: std::sync::Arc::new(Document {
            prochain: 4,
            types: vec![TypeElement {
                id: 1,
                nom: "Colombage".into(),
                gabarit: Gabarit::Mur(GabaritMur {
                    remplissage: "minecraft:oak_planks".into(),
                    cadre: None,
                    entraxe: 0,
                    epaisseur: 1,
                    hauteur: 4,
                })
                .normaliser()
                .unwrap(),
            }],
            elements: vec![mur(2, 0), mur(3, 5)],
        }),
        erreur: None,
        version: 1,
    });
    let ctx = egui::Context::default();
    // Les animations du thème restent actives : soixante images les finissent.
    let images = |e: &mut Etat, events: Vec<egui::Event>| {
        let mut sortie = ctx.run(ecran(events), |ctx| tf_app::interface::dessiner(ctx, e));
        for _ in 0..60 {
            sortie = ctx.run(ecran(Vec::new()), |ctx| tf_app::interface::dessiner(ctx, e));
        }
        textes_et_rognures(&sortie)
    };
    // À l'écran : peint, et dans la vue qui le rogne.
    let a_l_ecran = |v: &[(String, egui::Rect, egui::Rect)], fin: &str| {
        v.iter()
            .find(|(x, r, rognure)| x.ends_with(fin) && rognure.contains_rect(*r))
            .map(|(_, r, _)| *r)
    };

    // Le mur n° 2 choisi : sa fiche s'ouvre — un clic sur son titre la replie.
    assert!(e.choisir_element(2));
    let v = images(&mut e, Vec::new());
    assert!(
        a_l_ecran(&v, "Prendre son type").is_some(),
        "ouverte : {v:?}"
    );
    let pos = a_l_ecran(&v, "Élément · mur n° 2")
        .expect("son titre")
        .center();
    let bouton = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // L'appui puis le relâché sur deux images de suite : tenu plus de
    // `max_click_duration`, ce ne serait plus un clic.
    let _ = ctx.run(
        ecran(vec![egui::Event::PointerMoved(pos), bouton(true)]),
        |ctx| tf_app::interface::dessiner(ctx, &mut e),
    );
    let v = images(&mut e, vec![bouton(false)]);
    assert!(a_l_ecran(&v, "Prendre son type").is_none(), "repliée");

    // L'inspecteur défile jusqu'au navigateur : la fiche passe au-dessus.
    e.montrer_le_projet();
    let v = images(&mut e, Vec::new());
    assert!(!e.montrer_projet);
    assert!(
        a_l_ecran(&v, "Élément · mur n° 2").is_none(),
        "défilé : la fiche est au-dessus de la vue"
    );

    // Ctrl + clic sur le mur n° 3 : la fiche se ROUVRE, et l'inspecteur y
    // remonte.
    assert!(e.choisir_element(3));
    let v = images(&mut e, Vec::new());
    assert!(!e.montrer_element, "la demande retombe");
    assert!(
        a_l_ecran(&v, "Élément · mur n° 3").is_some(),
        "son titre est à l'écran"
    );
    assert!(
        a_l_ecran(&v, "Prendre son type").is_some(),
        "et elle est rouverte"
    );
    assert!(e.demande.is_none(), "rien n'est parti au moteur");
}

/// **Un champ de POSITION se remplit d'un clic** : « Case visée » y met la
/// case que la souris désignait avant de venir sur l'inspecteur, « Centre de
/// la sélection » son centre au bloc près. Sans visée ni sélection, ils sont
/// éteints, et un clic ne change rien. Un VECTEUR n'en a pas : c'est un
/// déplacement, et la case visée n'y voudrait rien dire.
#[test]
fn un_champ_de_position_se_remplit_d_un_clic() {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert!(e.atelier.choisir("reseau"));
    let axe = |e: &Etat| e.atelier.params.get("axe").cloned();
    e.vise.case = Some(BlockPos::new(7, -3, 12));
    e.selection.poser_coin1(BlockPos::new(0, 4, -5));
    e.selection.poser_coin2(BlockPos::new(9, 4, -2));
    let cliquer = |e: &mut Etat, texte: &str| {
        let v = textes_places(&ctx, e, egui::RawInput::default());
        let r = place(&v, texte).unwrap_or_else(|| panic!("« {texte} » est dessiné"));
        cliquer_en(&ctx, e, r.center(), egui::PointerButton::Primary);
    };

    cliquer(&mut e, "Case visée");
    assert_eq!(axe(&e), Some(Valeur::Vecteur([7, -3, 12])));
    cliquer(&mut e, "Centre de la sélection");
    // Une largeur paire tombe entre deux cases : celle de l'ouest, du nord —
    // la division PLANCHER, qui fait de −3,5 un −4 et jamais un −3.
    assert_eq!(axe(&e), Some(Valeur::Vecteur([4, 4, -4])));

    e.vise.case = None;
    e.selection.vider();
    cliquer(&mut e, "Case visée");
    cliquer(&mut e, "Centre de la sélection");
    assert_eq!(axe(&e), Some(Valeur::Vecteur([4, 4, -4])), "éteints");

    assert!(e.atelier.choisir("deplacer"));
    e.vise.case = Some(BlockPos::new(7, -3, 12));
    let v = textes_places(&ctx, &mut e, egui::RawInput::default());
    assert!(place(&v, "Case visée").is_none(), "un vecteur n'en a pas");
}

/// **Le champ de bloc d'une fiche propose d'abord le bloc VISÉ** — celui
/// que la coque a relevé sous la souris : c'est l'aide de l'état qui le lui
/// donne, et une aide bâtie à côté de l'état ne le saurait pas.
#[test]
fn le_champ_de_bloc_d_une_fiche_propose_le_bloc_vise() {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert!(e.atelier.choisir("poser"));
    e.atelier.params.poser("bloc", Valeur::Texte(String::new()));
    e.bloc_vise = Some("minecraft:gold_block".to_string());
    let v = textes_places(&ctx, &mut e, egui::RawInput::default());
    let champ = place(&v, "oak_stairs[facing=east]…").expect("le champ vide et son indice");
    let v = cliquer_en(&ctx, &mut e, champ.center(), egui::PointerButton::Primary);
    let textes: Vec<&str> = v.iter().map(|(t, _)| t.as_str()).collect();
    let i = textes
        .iter()
        .position(|t| *t == "visé")
        .unwrap_or_else(|| panic!("une proposition « visé » : {textes:?}"));
    assert!(textes[i - 1].ends_with("gold_block"), "{textes:?}");
}

/// **Un bouton de position éteint dit pourquoi**, survolé : « Case visée »
/// sans case visée dit de viser d'abord, « Centre de la sélection » sans
/// sélection qu'il n'y en a pas. Allumés, ils disent ce qu'ils prennent.
#[test]
fn un_bouton_de_position_eteint_dit_pourquoi() {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    assert!(e.atelier.choisir("reseau"));
    // Le thème pose son style aux deux premières images — puis quand nos
    // polices arrivent ; la bulle sans délai ne se règle qu'ensuite.
    for _ in 0..2 {
        textes_places(&ctx, &mut e, egui::RawInput::default());
    }
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let survoler = |e: &mut Etat, bouton: &str| -> Vec<String> {
        let v = textes_places(&ctx, e, egui::RawInput::default());
        let r = place(&v, bouton).unwrap_or_else(|| panic!("« {bouton} » est dessiné"));
        let entree = egui::RawInput {
            events: vec![egui::Event::PointerMoved(r.center())],
            ..Default::default()
        };
        textes_places(&ctx, e, entree);
        let v = textes_places(&ctx, e, egui::RawInput::default());
        // Le pointeur s'en va : la bulle suivante ne doit rien à celle-ci.
        let loin = egui::RawInput {
            events: vec![egui::Event::PointerGone],
            ..Default::default()
        };
        textes_places(&ctx, e, loin);
        v.into_iter().map(|(t, _)| t).collect()
    };
    let dit = |v: &[String], phrase: &str| v.iter().any(|t| t == phrase);

    let v = survoler(&mut e, "Case visée");
    assert!(dit(&v, "Viser un bloc dans la vue d'abord."), "{v:?}");
    let v = survoler(&mut e, "Centre de la sélection");
    assert!(dit(&v, "Aucune sélection."), "{v:?}");

    e.vise.case = Some(BlockPos::new(7, -3, 12));
    e.selection.poser_coin1(BlockPos::new(0, 4, -5));
    e.selection.poser_coin2(BlockPos::new(9, 4, -2));
    let v = survoler(&mut e, "Case visée");
    assert!(
        dit(&v, "La case que la souris désignait avant de venir ici."),
        "{v:?}"
    );
    assert!(!dit(&v, "Viser un bloc dans la vue d'abord."), "{v:?}");
    let v = survoler(&mut e, "Centre de la sélection");
    assert!(v.iter().any(|t| t.starts_with("Au bloc près")), "{v:?}");
    assert!(!dit(&v, "Aucune sélection."), "{v:?}");
}

/// **La fiche du tampon dit ce qu'il posera au prochain clic** — sa source,
/// le presse-papiers et sa taille ou ses plans et les leurs, ce qu'il tire
/// au hasard, et le PROCHAIN tirage, mot pour mot celui que l'état décrit.
/// Sans hasard, les six orientations se choisissent à la main ; avec, elles
/// se taisent. La bibliothèque propose ce que la recherche trouve et que le
/// tampon n'a pas déjà.
#[test]
fn la_fiche_du_tampon_dit_ce_qu_il_posera() {
    use tf_app::etat::{nom_orientation, Outil, ORIENTATIONS};
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Tampon);
    e.vise.case = Some(BlockPos::new(10, 64, 10));
    e.vise.pose = Some(BlockPos::new(10, 65, 10));
    e.vise.sur_le_plan = false;
    let t = texte_affiche(&mut e);
    for x in [
        "Presse-papiers",
        "Plans de la bibliothèque",
        "tourner au hasard",
        "retourner au hasard",
        "poser aussi l'air",
        "Prochain",
        "Précédent",
        "Suivant",
        "vide — copier la sélection (Ctrl+C)",
    ] {
        assert!(t.contains(x), "« {x} » absent :\n{t}");
    }
    let refus = e.pose_du_tampon().unwrap_err();
    assert!(
        t.contains(&refus),
        "le refus de l'état, mot pour mot :\n{t}"
    );
    for o in ORIENTATIONS {
        assert!(t.contains(nom_orientation(o)), "{o:?} :\n{t}");
    }

    e.suivre_presse(tf_app::moteur::PressePapiers {
        taille: Some([3, 2, 5]),
        source: "porte.schem".into(),
        version: 1,
        ..Default::default()
    });
    assert_eq!(e.outil, Outil::Tampon, "le tampon garde la main");
    let t = texte_affiche(&mut e);
    assert!(t.contains("« porte.schem » — 3 × 2 × 5"), "{t}");
    let prochain = e.pose_du_tampon().unwrap().decrire();
    assert!(t.contains(&prochain), "« {prochain} » :\n{t}");

    e.reglage_tampon.tourner = true;
    let t = texte_affiche(&mut e);
    assert!(
        !t.contains("miroir est-ouest") && !t.contains("miroir nord-sud"),
        "tourner ne retourne pas, et les boutons se taisent :\n{t}"
    );

    let plan = |relatif: &str| tf_app::bibliotheque::Plan {
        relatif: relatif.into(),
        chemin: std::path::Path::new("/plans").join(relatif),
        octets: 0,
        modifie: std::time::SystemTime::UNIX_EPOCH,
    };
    let (chene, bouleau, sapin) = (
        plan("arbres/chene.schem"),
        plan("arbres/bouleau.litematic"),
        plan("arbres/sapin.schem"),
    );
    let t = {
        e.reglage_tampon.source = tf_app::tampon::Source::Plans;
        texte_affiche(&mut e)
    };
    assert!(
        t.contains("la bibliothèque est vide — Ctrl+P y range le presse-papiers"),
        "{t}"
    );
    e.plans.rayonnage.plans = vec![chene.clone(), bouleau.clone(), sapin.clone()];
    e.ajouter_au_tampon(&chene);
    e.recevoir_plans(vec![(chene.chemin.clone(), Ok([3, 7, 3]))]);
    let t = texte_affiche(&mut e);
    assert!(t.contains("chene\n") && t.contains("3 × 7 × 3"), "{t}");
    assert!(t.contains("arbres/bouleau.litematic"), "{t}");
    assert!(
        !t.contains("arbres/chene.schem"),
        "déjà dans le tampon, pas proposé :\n{t}"
    );
    e.recherche_du_tampon = "Bouleau".into();
    let t = texte_affiche(&mut e);
    assert!(t.contains("arbres/bouleau.litematic"), "{t}");
    assert!(!t.contains("arbres/sapin.schem"), "{t}");
    e.recherche_du_tampon = "chene".into();
    let t = texte_affiche(&mut e);
    assert!(t.contains("aucun autre plan ne correspond"), "{t}");
    assert!(
        e.demande.is_some(),
        "prendre un plan demande sa lecture au fil"
    );
}

// ── la nomenclature ─────────────────────────────────────────────────────────

/// Un relevé de `n` objets — des blocs aux quantités croissantes, et une
/// porte en deux moitiés —, d'un bloc sans objet et d'air, sur trois chunks
/// jamais générés : ce que le fil rendrait.
fn releve_de(n: usize) -> tf_app::moteur::Releve {
    let mut etats: Vec<(String, u64)> = (0..n.saturating_sub(1))
        .map(|i| (format!("minecraft:bloc_{i:02}"), 1000 + 10 * i as u64))
        .collect();
    for moitie in ["lower", "upper"] {
        etats.push((
            format!(
                "minecraft:oak_door|facing=north,half={moitie},hinge=left,open=false,powered=false"
            ),
            2,
        ));
    }
    etats.push(("minecraft:fire".into(), 3));
    etats.push(("minecraft:air".into(), 500));
    tf_app::moteur::Releve::depuis(
        "la sélection".into(),
        tf_ops::recensement::Recensement {
            etats,
            sections: [2, 1, 4],
            chunks_absents: 3,
        },
        None,
    )
}

/// Ce que l'image montre VRAIMENT : chaque texte qui tient ENTIER dans son
/// rognage. Une ligne qu'une liste défilante ou le bas de l'inspecteur coupe
/// n'est pas à l'écran, même quand egui la dessine.
fn textes_visibles(
    ctx: &egui::Context,
    e: &mut Etat,
    entree: egui::RawInput,
) -> Vec<(String, egui::Rect)> {
    fn recueillir(s: &egui::Shape, rogne: egui::Rect, v: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Text(x) => {
                let r = s.visual_bounding_rect();
                if rogne.contains_rect(r) {
                    v.push((x.galley.text().to_string(), r));
                }
            }
            egui::Shape::Vec(l) => l.iter().for_each(|s| recueillir(s, rogne, v)),
            _ => {}
        }
    }
    let sortie = ctx.run(entree, |ctx| tf_app::interface::dessiner(ctx, e));
    let mut v = Vec::new();
    for s in &sortie.shapes {
        recueillir(&s.shape, s.clip_rect, &mut v);
    }
    v
}

fn vu(v: &[(String, egui::Rect)], texte: &str) -> bool {
    v.iter().any(|(t, _)| t == texte)
}

/// Des images jusqu'à ce que la demande d'amener la nomenclature soit
/// servie — au plus dix ; rend la dernière.
fn jusqu_a_la_nomenclature(
    ctx: &egui::Context,
    e: &mut Etat,
    ecran: impl Fn() -> egui::RawInput,
) -> Vec<(String, egui::Rect)> {
    for _ in 0..10 {
        let v = textes_visibles(ctx, e, ecran());
        if !e.nomenclature.montrer {
            return v;
        }
    }
    panic!("la nomenclature n'arrive pas à l'écran");
}

/// Un clic comme le fait une VRAIE souris : elle arrive, puis presse, puis
/// relâche — rend le texte que le clic a mis dans le presse-papiers du
/// SYSTÈME, s'il en a mis un. Téléportée dans l'image même de la pression,
/// egui prendrait son saut pour un GLISSER de l'inspecteur, qui défilerait
/// d'autant (302 points mesurés) : rien qu'une main ne fasse.
fn cliquer_a_la_souris(ctx: &egui::Context, e: &mut Etat, pos: egui::Pos2) -> String {
    let mut copie = String::new();
    let evenements = [
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ];
    for ev in evenements {
        let entree = egui::RawInput {
            events: vec![ev],
            ..Default::default()
        };
        let sortie = ctx.run(entree, |ctx| tf_app::interface::dessiner(ctx, e));
        if !sortie.platform_output.copied_text.is_empty() {
            copie = sortie.platform_output.copied_text;
        }
    }
    copie
}

fn sans_animation(ctx: &egui::Context) {
    ctx.style_mut(|s| {
        s.animation_time = 0.0;
        s.scroll_animation = egui::style::ScrollAnimation::none();
    });
}

fn ecran_de(haut: f32) -> impl Fn() -> egui::RawInput {
    move || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, haut),
        )),
        ..Default::default()
    }
}

/// **La nomenclature se dessine et dit ce qu'elle recense.** Repliée
/// d'abord ; *Affichage › Nomenclature de la sélection* la DEMANDE au fil,
/// la déplie et fait défiler l'inspecteur jusqu'à elle — sans sélection,
/// l'entrée est éteinte. Reçue, elle revient à l'écran — sa liste allonge la
/// section, et la demande tient tant que la liste est sous le pli —, puis
/// dit sa source et son total, chaque objet avec son rangement, ce qui n'a
/// pas d'objet, ce que le relevé a coûté ; « Copier » donne au système le
/// texte tabulé. Quand la sélection change, la liste reste et le DIT. Ses
/// deux boutons demandent ce qu'ils disent, et celui du presse-papiers est
/// éteint quand il est vide.
#[test]
fn la_nomenclature_se_dessine_et_dit_ce_qu_elle_recense() {
    use egui_phosphor::regular as icone;
    use tf_app::moteur::{ARecenser, Commande, PressePapiers};
    use tf_ops::nomenclature::{en_texte, ranger, taille_de_pile};
    let ctx = egui::Context::default();
    sans_animation(&ctx);
    let ecran = ecran_de(700.0);
    let entree_du_menu = |ctx: &egui::Context, e: &mut Etat| {
        let v = textes_places(ctx, e, ecran());
        let affichage = place(&v, "Affichage").expect("le menu Affichage");
        let menu = cliquer_en(ctx, e, affichage.center(), egui::PointerButton::Primary);
        place(&menu, "Nomenclature de la sélection").expect("son entrée au menu")
    };
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.editable = true;

    let entree = entree_du_menu(&ctx, &mut e);
    cliquer_en(&ctx, &mut e, entree.center(), egui::PointerButton::Primary);
    assert!(
        e.demande.is_none() && !e.nomenclature.montrer,
        "sans sélection, rien ne part"
    );
    // Le menu se referme d'un clic dans la vue, loin de lui : à (500, 400),
    // le clic tombait encore dans le menu, sur le choix du thème.
    cliquer_en(
        &ctx,
        &mut e,
        egui::pos2(900.0, 600.0),
        egui::PointerButton::Primary,
    );

    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(9, 4, 9));
    let v = textes_places(&ctx, &mut e, ecran());
    assert!(place(&v, "Le presse-papiers").is_none(), "repliée d'abord");
    let entree = entree_du_menu(&ctx, &mut e);
    cliquer_en(&ctx, &mut e, entree.center(), egui::PointerButton::Primary);
    let numero = match e.demande.take() {
        Some(Commande::Recenser {
            numero,
            quoi: ARecenser::Selection { .. },
        }) => numero,
        c => panic!("la nomenclature de la sélection, pas {c:?}"),
    };
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    assert!(
        place(&v, "en piles et en boîtes de shulker").is_some(),
        "l'invite, à l'écran tant que le fil n'a rien pris : {v:?}"
    );
    // Le fil au travail : la section le DIT, et l'invite s'efface. Ramenée
    // ENTIÈRE à l'écran d'abord : la ligne de plus pousse le bas de la
    // section sous le pli, et une invite poussée hors de l'image passerait
    // pour effacée.
    e.occupe = true;
    e.nomenclature.montrer = true;
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    assert!(
        vu(&v, &format!("{}  relevé en cours…", icone::HOURGLASS)),
        "le relevé en cours, à l'écran : {v:?}"
    );
    assert!(place(&v, "en piles et en boîtes de shulker").is_none());

    let r = releve_de(7);
    let noms: Vec<String> = (r.nomenclature.lignes.iter())
        .map(|l| tf_app::gestes::nom_court(&l.objet))
        .collect();
    e.recevoir_nomenclature(numero, Ok(r.clone()));
    assert!(e.nomenclature.montrer, "le relevé reçu se montre");
    let v = textes_visibles(&ctx, &mut e, ecran());
    assert!(
        !v.iter().any(|(t, _)| t.contains("relevé en cours")),
        "reçu, il n'est plus en cours — même le fil encore au travail : {v:?}"
    );
    e.occupe = false;
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    assert!(
        vu(
            &v,
            &format!("la sélection : {} objets", r.nomenclature.total())
        ),
        "{v:?}"
    );
    assert_eq!(r.nomenclature.lignes.len(), 7);
    for (l, nom) in r.nomenclature.lignes.iter().zip(&noms) {
        assert!(vu(&v, nom), "« {nom} » n'est pas à l'écran : {v:?}");
        assert!(vu(&v, &l.quantite.to_string()), "la quantité de {nom}");
        let rang = ranger(l.quantite, taille_de_pile(&l.objet)).texte();
        assert!(vu(&v, &rang), "le rangement de {nom}, « {rang} »");
    }
    assert!(vu(&v, "sans objet — aucun objet ne les pose :"));
    assert!(vu(&v, "fire · 3 case(s)"));
    assert!(
        vu(
            &v,
            &format!(
                "{} cases recensées · sections : 2 d'un seul bloc, 1 entières, 4 en bordure · \
                 3 chunk(s) jamais générés, de l'air",
                r.recensement.cases()
            )
        ),
        "{v:?}"
    );

    let copier = place(&v, &format!("{}  Copier", icone::COPY)).expect("le bouton Copier");
    let copie = cliquer_a_la_souris(&ctx, &mut e, copier.center());
    assert_eq!(copie, en_texte(&r.nomenclature));
    assert_eq!(
        e.message,
        "nomenclature copiée : 7 ligne(s), à coller dans un tableur"
    );

    e.selection.poser_coin2(BlockPos::new(12, 4, 9));
    let v = textes_visibles(&ctx, &mut e, ecran());
    assert!(
        vu(
            &v,
            &format!(
                "{}  la sélection a changé depuis — recenser à nouveau",
                icone::WARNING
            )
        ),
        "{v:?}"
    );
    assert!(
        vu(
            &v,
            &format!("la sélection : {} objets", r.nomenclature.total())
        ),
        "la liste reste"
    );

    // Que de l'air : rien à réunir, rien à copier, et rien à dire des
    // chunks absents quand il n'y en a pas.
    let n = match e.demande_nomenclature_de_la_selection() {
        Some(Commande::Recenser { numero, .. }) => numero,
        c => panic!("{c:?}"),
    };
    e.recevoir_nomenclature(
        n,
        Ok(tf_app::moteur::Releve::depuis(
            "la sélection".into(),
            tf_ops::recensement::Recensement {
                etats: vec![("minecraft:air".into(), 1000)],
                sections: [1, 0, 0],
                chunks_absents: 0,
            },
            None,
        )),
    );
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    assert!(vu(&v, "rien à réunir : que de l'air"), "{v:?}");
    assert!(!vu(&v, "sans objet — aucun objet ne les pose :"), "{v:?}");
    assert!(vu(
        &v,
        "1000 cases recensées · sections : 1 d'un seul bloc, 0 entières, 0 en bordure"
    ));
    let copier = place(&v, &format!("{}  Copier", icone::COPY)).expect("le bouton Copier");
    e.message = "avant".into();
    assert_eq!(cliquer_a_la_souris(&ctx, &mut e, copier.center()), "");
    assert_eq!(e.message, "avant", "rien à copier : le bouton est éteint");

    // Du feu seul : aucun objet à réunir, mais pas « que de l'air » — ce
    // qu'aucun objet ne pose se NOMME.
    let recu = |e: &mut Etat, etats: Vec<(String, u64)>, sections, chunks_absents| {
        let n = match e.demande_nomenclature_de_la_selection() {
            Some(Commande::Recenser { numero, .. }) => numero,
            c => panic!("{c:?}"),
        };
        e.recevoir_nomenclature(
            n,
            Ok(tf_app::moteur::Releve::depuis(
                "la sélection".into(),
                tf_ops::recensement::Recensement {
                    etats,
                    sections,
                    chunks_absents,
                },
                None,
            )),
        );
    };
    let du_feu = vec![
        ("minecraft:fire".to_string(), 3),
        ("minecraft:air".to_string(), 997),
    ];
    recu(&mut e, du_feu, [0, 1, 0], 0);
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    assert!(vu(&v, "aucun objet à réunir"), "{v:?}");
    assert!(!vu(&v, "rien à réunir : que de l'air"), "{v:?}");
    assert!(vu(&v, "sans objet — aucun objet ne les pose :"), "{v:?}");
    assert!(vu(&v, "fire · 3 case(s)"), "{v:?}");
    // Rien que des chunks jamais générés : rien n'a été LU, donc aucune
    // section à compter — le pied ne parle que d'eux.
    recu(&mut e, Vec::new(), [0, 0, 0], 4);
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    assert!(vu(&v, "rien à réunir : que de l'air"), "{v:?}");
    assert!(
        vu(
            &v,
            "0 cases recensées · 4 chunk(s) jamais générés, de l'air"
        ),
        "{v:?}"
    );

    // Les deux boutons de la section.
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    let bouton = place(&v, "Le presse-papiers").expect("son bouton");
    e.message = "avant".into();
    cliquer_a_la_souris(&ctx, &mut e, bouton.center());
    assert!(e.demande.is_none(), "presse-papiers vide : bouton éteint");
    assert_eq!(e.message, "avant", "éteint : le clic ne dit rien non plus");
    e.suivre_presse(PressePapiers {
        taille: Some([5, 4, 3]),
        source: "porte.litematic".into(),
        version: 1,
        ..Default::default()
    });
    e.nomenclature.montrer = true;
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    let bouton = place(&v, "Le presse-papiers").expect("son bouton");
    cliquer_a_la_souris(&ctx, &mut e, bouton.center());
    assert!(
        matches!(
            e.demande.take(),
            Some(Commande::Recenser {
                quoi: ARecenser::PressePapiers,
                ..
            })
        ),
        "le presse-papiers"
    );
    e.nomenclature.montrer = true;
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    let bouton = place(&v, "La sélection").expect("son bouton");
    cliquer_a_la_souris(&ctx, &mut e, bouton.center());
    assert!(
        matches!(
            e.demande.take(),
            Some(Commande::Recenser {
                quoi: ARecenser::Selection { .. },
                ..
            })
        ),
        "la sélection"
    );
    // Sans sélection, le sien s'éteint à son tour.
    e.selection.vider();
    e.nomenclature.montrer = true;
    let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
    let bouton = place(&v, "La sélection").expect("son bouton");
    e.message = "avant".into();
    cliquer_a_la_souris(&ctx, &mut e, bouton.center());
    assert!(e.demande.is_none(), "sans sélection : bouton éteint");
    assert_eq!(e.message, "avant", "éteint : le clic ne dit rien non plus");
}

/// **Une liste de l'inspecteur garde sa hauteur quand il défile.** egui ne
/// laisse à une aire défilante imbriquée que ce qui reste de la VUE
/// au-dessus d'elle — dans un inspecteur plus haut que l'écran, rien —, et
/// elle tombait à son plancher de 64 points : deux lignes. C'est ce que la
/// capture de la nomenclature a montré, et l'historique avait le même défaut
/// depuis toujours. Mesuré sur les deux listes, sur un écran de 520 points,
/// l'inspecteur défilé jusqu'à chacune — à la molette pour l'historique, par
/// la demande d'amener pour la nomenclature.
#[test]
fn les_listes_de_l_inspecteur_gardent_leur_hauteur_quand_il_defile() {
    use tf_app::moteur::{Commande, Historique, LigneHistorique};
    let ctx = egui::Context::default();
    sans_animation(&ctx);
    let ecran = ecran_de(520.0);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.editable = true;
    e.historique = Historique {
        entrees: (1..=30)
            .map(|k| LigneHistorique {
                id: k,
                label: format!("Action {k}"),
                reprise: false,
            })
            .collect(),
        curseur: 30,
        version: 1,
    };
    let mut v = textes_visibles(&ctx, &mut e, ecran());
    // À la molette, jusqu'à ce que l'inspecteur ne défile plus : l'historique
    // monte aussi haut que ce qu'il y a sous lui le permet — une hauteur
    // que chaque section ajoutée ou retirée change, donc qu'on ne fige pas.
    let haut_de = |v: &[(String, egui::Rect)]| place(v, "Historique").map(|r| r.min.y);
    let depart = haut_de(&v);
    let (mut dernier, mut immobile, mut tours) = (depart, 0, 0);
    while immobile < 8 {
        tours += 1;
        assert!(tours < 400, "l'inspecteur défile sans fin : {v:?}");
        let pos = egui::pos2(1250.0, 80.0);
        let entree = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -20.0),
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..ecran()
        };
        v = textes_visibles(&ctx, &mut e, entree);
        let y = haut_de(&v);
        // Immobile À L'ÉCRAN : sous le pli, il n'a pas encore bougé de place
        // visible, mais l'inspecteur défile.
        if y.is_some() && y == dernier {
            immobile += 1;
        } else {
            (dernier, immobile) = (y, 0);
        }
    }
    // Sous le pli au départ (rien à l'écran), ou plus bas d'au moins cent
    // points : l'inspecteur a DÉFILÉ, et l'historique est en haut de l'écran.
    let arrivee = dernier.expect("l'historique à l'écran");
    assert!(
        depart.is_none_or(|d| arrivee < d - 100.0) && arrivee < 200.0,
        "l'historique n'est pas monté : de {depart:?} à {arrivee} — {v:?}"
    );
    let lignes = v.iter().filter(|(t, _)| t.contains("Action ")).count();
    assert!(
        lignes >= 6,
        "{lignes} lignes d'historique à l'écran : {v:?}"
    );

    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(9, 4, 9));
    let numero = match e.demande_nomenclature_de_la_selection() {
        Some(Commande::Recenser { numero, .. }) => numero,
        c => panic!("{c:?}"),
    };
    let r = releve_de(20);
    e.recevoir_nomenclature(numero, Ok(r.clone()));
    let objets = |v: &[(String, egui::Rect)]| {
        (r.nomenclature.lignes.iter())
            .filter(|l| vu(v, &tf_app::gestes::nom_court(&l.objet)))
            .count()
    };
    // La section est tout en bas : l'inspecteur doit défiler jusqu'à elle,
    // et la demande TIENT tant que sa liste n'est pas à l'écran — y compris
    // pendant que la molette ROULE encore : egui étale un cran sur plusieurs
    // images, et tant qu'il roule, il annule toute demande de défilement.
    let mut images = 0;
    let v = loop {
        let v = textes_visibles(&ctx, &mut e, ecran());
        images += 1;
        if objets(&v) < 8 {
            assert!(
                e.nomenclature.montrer,
                "image {images} : la demande est retombée, la liste sous le pli"
            );
        }
        if !e.nomenclature.montrer {
            break v;
        }
        assert!(images < 120, "la nomenclature n'arrive pas à l'écran");
    };
    assert!(images > 4, "la molette roulait encore : {images} images");
    let n = objets(&v);
    assert!(n >= 8, "{n} objets à l'écran sur 20 : {v:?}");
}

/// **Avec les animations, une section demandée finit ENTIÈRE à l'écran —
/// et la demande ne retombe qu'à ce moment-là.** Son pli s'ouvre en
/// plusieurs images, son bas descend à chacune, et le défilement d'egui
/// s'étale sur un dixième de seconde au moins : une demande qui retomberait
/// sur un COMPTE d'images, et non sur une place immobile, se dirait servie
/// au milieu du chemin. À la vitesse d'egui, une horloge qui avance d'un
/// soixantième par image.
#[test]
fn avec_les_animations_une_section_demandee_finit_entiere_a_l_ecran() {
    use tf_app::moteur::Commande;
    let ctx = egui::Context::default();
    let style = ctx.style();
    assert!(style.animation_time > 0.0, "le pli s'anime");
    assert!(
        style.scroll_animation.duration.max > 0.0,
        "le défilement aussi"
    );
    let mut heure = 0.0;
    let mut image = |ctx: &egui::Context, e: &mut Etat| {
        heure += 1.0 / 60.0;
        textes_visibles(
            ctx,
            e,
            egui::RawInput {
                time: Some(heure),
                predicted_dt: 1.0 / 60.0,
                ..ecran_de(700.0)()
            },
        )
    };
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.editable = true;
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(9, 4, 9));
    image(&ctx, &mut e);
    let numero = match e.demande_nomenclature_de_la_selection() {
        Some(Commande::Recenser { numero, .. }) => numero,
        c => panic!("{c:?}"),
    };
    let r = releve_de(7);
    e.recevoir_nomenclature(numero, Ok(r.clone()));
    let mut v = Vec::new();
    for _ in 0..120 {
        v = image(&ctx, &mut e);
        if !e.nomenclature.montrer {
            break;
        }
    }
    assert!(!e.nomenclature.montrer, "la demande est servie");
    for l in &r.nomenclature.lignes {
        let nom = tf_app::gestes::nom_court(&l.objet);
        assert!(vu(&v, &nom), "« {nom} » n'est pas à l'écran : {v:?}");
    }
    assert!(
        v.iter()
            .any(|(t, _)| t.ends_with("de l'air") && t.contains("cases recensées")),
        "le pied de la section : {v:?}"
    );
}

/// **Une demande d'amener n'est pas volée par une liste plus bas.** egui
/// donne une demande de défilement à la première aire défilante qui se
/// FERME : l'assistant de dégradé, demandé au-dessus de l'historique, faisait
/// défiler la LISTE de l'historique, et l'inspecteur ne bougeait pas — la
/// fiche d'un élément choisi aussi. L'inspecteur ne demande donc qu'à la
/// fin, quand plus rien ne peut se fermer avant lui. Vérifié pour chaque
/// section qui se fait amener, depuis le bas de l'inspecteur — où la
/// nomenclature, plus haute que l'écran, ne laisse rien voir au-dessus
/// d'elle : l'assistant et la fiche d'élément, au-dessus de la liste de
/// l'historique ; le navigateur de projet et la bibliothèque, au-dessus de
/// celle de la nomenclature.
#[test]
fn une_demande_d_amener_n_est_pas_volee_par_une_liste_plus_bas() {
    use tf_app::moteur::{Commande, Historique, LigneHistorique};
    use tf_ops::elements::{Document, Element, Gabarit, GabaritMur, Implantation, TypeElement};
    let ctx = egui::Context::default();
    sans_animation(&ctx);
    let ecran = ecran_de(420.0);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.editable = true;
    e.mode = tf_render::controles::Mode::Conception;
    e.outil = tf_app::etat::Outil::Degrade;
    e.historique = Historique {
        entrees: (1..=30)
            .map(|k| LigneHistorique {
                id: k,
                label: format!("Action {k}"),
                reprise: false,
            })
            .collect(),
        curseur: 30,
        version: 1,
    };
    let mur = Gabarit::Mur(GabaritMur {
        remplissage: "minecraft:oak_planks".into(),
        cadre: None,
        entraxe: 0,
        epaisseur: 1,
        hauteur: 4,
    });
    e.suivre_elements(tf_app::moteur::Elements {
        doc: std::sync::Arc::new(Document {
            prochain: 3,
            types: vec![TypeElement {
                id: 1,
                nom: "Colombage".into(),
                gabarit: mur.normaliser().unwrap(),
            }],
            elements: vec![Element {
                id: 2,
                type_id: 1,
                dim: tf_world::source::Dimension::Overworld,
                monde: tf_world::coords::Height::MODERNE,
                implantation: Implantation::Mur {
                    points: vec![[0, 0], [10, 0]],
                    ferme: false,
                    base: 64,
                },
            }],
        }),
        erreur: None,
        version: 1,
    });
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(9, 4, 9));
    // La nomenclature est la dernière section : vingt lignes, sa liste à
    // son plafond, et elle dépasse l'écran.
    let numero = match e.demande_nomenclature_de_la_selection() {
        Some(Commande::Recenser { numero, .. }) => numero,
        c => panic!("{c:?}"),
    };
    e.recevoir_nomenclature(numero, Ok(releve_de(20)));
    // Le titre de la section, ce qui la demande, et à quoi l'on voit la
    // demande servie.
    type Cas = (&'static str, fn(&mut Etat), fn(&Etat) -> bool);
    let sections: [Cas; 4] = [
        (
            "Assistant de dégradé",
            |e| e.montrer_gamme = true,
            |e| !e.montrer_gamme,
        ),
        (
            "Élément · mur n° 2",
            |e| assert!(e.choisir_element(2)),
            |e| !e.montrer_element,
        ),
        ("Projet", |e| e.montrer_le_projet(), |e| !e.montrer_projet),
        (
            "Bibliothèque",
            |e| e.montrer_la_bibliotheque(),
            |e| !e.plans.montrer,
        ),
    ];
    for (titre, demander, servie) in sections {
        e.nomenclature.montrer = true;
        let v = jusqu_a_la_nomenclature(&ctx, &mut e, &ecran);
        assert!(
            !vu(&v, titre),
            "« {titre} » est au-dessus de l'écran : {v:?}"
        );
        demander(&mut e);
        let mut v = Vec::new();
        for _ in 0..10 {
            v = textes_visibles(&ctx, &mut e, ecran());
            if servie(&e) && vu(&v, titre) {
                break;
            }
        }
        assert!(servie(&e), "« {titre} » : la demande est servie");
        assert!(
            vu(&v, titre),
            "« {titre} » n'est pas venue à l'écran : {v:?}"
        );
    }
}

/// **Une section qui n'a pas à défiler attend que son pli soit OUVERT.**
/// Sur un écran où tout l'inspecteur tient, rien ne défile : seul le pli
/// s'anime, et le bas de la section descend à chaque image. Une demande qui
/// ne suivrait que son TITRE — immobile dès la première image — retomberait
/// au milieu de l'ouverture, sa liste encore rognée : la place suivie est
/// celle de la section entière.
#[test]
fn une_section_a_amener_attend_que_son_pli_soit_ouvert() {
    use tf_app::moteur::Commande;
    let ctx = egui::Context::default();
    assert!(ctx.style().animation_time > 0.0, "le pli s'anime");
    let mut heure = 0.0;
    let mut image = |ctx: &egui::Context, e: &mut Etat| {
        heure += 1.0 / 60.0;
        textes_visibles(
            ctx,
            e,
            egui::RawInput {
                time: Some(heure),
                predicted_dt: 1.0 / 60.0,
                ..ecran_de(2000.0)()
            },
        )
    };
    let titre =
        |v: &[(String, egui::Rect)]| v.iter().find(|(t, _)| t == "Nomenclature").map(|(_, r)| *r);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.editable = true;
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(9, 4, 9));
    // Les premières images d'un contexte se mesurent encore.
    for _ in 0..3 {
        image(&ctx, &mut e);
    }
    let replie = titre(&image(&ctx, &mut e)).expect("repliée, déjà à l'écran");
    let numero = match e.demande_nomenclature_de_la_selection() {
        Some(Commande::Recenser { numero, .. }) => numero,
        c => panic!("{c:?}"),
    };
    let r = releve_de(7);
    e.recevoir_nomenclature(numero, Ok(r.clone()));
    let mut v = Vec::new();
    for _ in 0..120 {
        v = image(&ctx, &mut e);
        if !e.nomenclature.montrer {
            break;
        }
    }
    assert!(!e.nomenclature.montrer, "la demande est servie");
    assert_eq!(
        titre(&v),
        Some(replie),
        "rien n'a défilé : seul le pli s'est ouvert"
    );
    for l in &r.nomenclature.lignes {
        let nom = tf_app::gestes::nom_court(&l.objet);
        assert!(vu(&v, &nom), "« {nom} » n'est pas à l'écran : {v:?}");
    }
    assert!(
        v.iter()
            .any(|(t, _)| t.ends_with("de l'air") && t.contains("cases recensées")),
        "le pied de la section : {v:?}"
    );
}

/// **Une demande d'amener retombe à la DEUXIÈME image où rien n'a bougé.**
/// egui défile une image en retard : la cible demandée à la fin d'une image
/// se pose au début de la suivante, après que son contenu a été placé. Une
/// seule image immobile ne prouve donc rien — la demande retombait juste
/// avant que la section arrive. Mesuré sur une section qui est DÉJÀ à sa
/// place, sur un écran où tout tient : deux fois de suite (la seconde ne
/// doit rien hériter de la première), puis en images rejouées — egui refait
/// une image dont une grille se mesure, et une passe rejouée n'est pas une
/// image de plus.
#[test]
fn une_demande_d_amener_retombe_a_la_deuxieme_image_immobile() {
    let ctx = egui::Context::default();
    sans_animation(&ctx);
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.editable = true;
    let grand = ecran_de(1400.0);
    for _ in 0..3 {
        textes_visibles(&ctx, &mut e, grand());
    }
    // Deux passes par image : la première est jetée, comme celle d'une
    // grille qui se mesure.
    let rejouee = |ctx: &egui::Context, e: &mut Etat| {
        let mut passe = 0;
        let _ = ctx.run(grand(), |ctx| {
            tf_app::interface::dessiner(ctx, e);
            if passe == 0 {
                ctx.request_discard("une image rejouée");
            }
            passe += 1;
        });
        assert_eq!(passe, 2, "l'image a été rejouée");
    };
    for (tour, rejouer) in [(1, false), (2, false), (3, true)] {
        e.nomenclature.montrer = true;
        for image in 1..=3 {
            if rejouer {
                rejouee(&ctx, &mut e);
            } else {
                textes_visibles(&ctx, &mut e, grand());
            }
            assert_eq!(
                e.nomenclature.montrer,
                image < 3,
                "demande {tour}, image {image} : la demande tient deux images, pas plus"
            );
        }
    }
}

/// **L'inspecteur ne montre que les sections de SON mode.** Le Monde a les
/// opérations de masse de WorldEdit et la bibliothèque de plans d'Axiom ; le
/// Dessin a les niveaux et le navigateur de projet de Revit. La sélection,
/// l'historique, les échanges et la nomenclature valent pour les deux. Sur
/// un écran assez haut pour TOUT l'inspecteur : une section absente n'est
/// pas une section sous le pli.
#[test]
fn l_inspecteur_ne_montre_que_les_sections_du_mode() {
    use tf_render::controles::Mode;
    let tout = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 4000.0),
        )),
        ..Default::default()
    };
    let communes = ["Sélection", "Historique", "Échanges", "Nomenclature"];
    for (mode, a_lui, pas_a_lui) in [
        (
            Mode::Edition,
            ["Opération", "Bibliothèque"],
            ["Niveaux", "Projet"],
        ),
        (
            Mode::Conception,
            ["Niveaux", "Projet"],
            ["Opération", "Bibliothèque"],
        ),
    ] {
        let ctx = egui::Context::default();
        let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
        e.choisir_mode(mode);
        textes_places(&ctx, &mut e, tout.clone());
        let v = textes_places(&ctx, &mut e, tout.clone());
        for t in communes.iter().chain(&a_lui) {
            assert!(place(&v, t).is_some(), "{mode:?} : « {t} » manque");
        }
        for t in pas_a_lui {
            assert!(place(&v, t).is_none(), "{mode:?} : « {t} » n'est pas d'ici");
        }
    }
}

/// **La palette d'un mélange se règle à la molette et au clic** — comme
/// celle d'un générateur de sentiers : la molette sur un bloc en met moins
/// ou plus (Ctrl : dix d'un coup), et ne fait PAS défiler l'inspecteur sous
/// la main qui règle ; un clic retire le bloc.
#[test]
fn la_palette_d_un_melange_se_regle_a_la_molette_et_au_clic() {
    let p = Param {
        nom: "blocs",
        label: "Blocs",
        saisie: Saisie::Melange,
        defaut: None,
    };
    let mut v = Valeur::Melange(vec![
        (5, "minecraft:stone".into()),
        (1, "minecraft:dirt".into()),
    ]);
    let n = Nuancier::default();
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
    let image = |events: Vec<egui::Event>, v: &mut Valeur| {
        // Une touche TENUE se lit dans l'état du clavier, que l'hôte tient
        // — pas seulement dans l'événement qui la porte.
        let modifiers = events
            .iter()
            .find_map(|ev| match ev {
                egui::Event::MouseWheel { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        let aide = Aide {
            nuancier: &n,
            vise: None,
            vignettes: &Default::default(),
            couleurs: &Default::default(),
            points: Default::default(),
        };
        let entree = egui::RawInput {
            events,
            modifiers,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(420.0, 320.0),
            )),
            ..Default::default()
        };
        let sortie = ctx.run(entree, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("inspecteur")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        champ(ui, &p, v, aide);
                        // De quoi défiler, comme un inspecteur plein.
                        ui.add_space(2000.0);
                    });
            });
        });
        textes_et_rognures(&sortie)
    };
    let tuile = |t: &[(String, egui::Rect, egui::Rect)], nom: &str| {
        t.iter()
            .find(|(x, _, _)| x == nom)
            .map(|(_, r, _)| r.center())
            .unwrap_or_else(|| panic!("la tuile « {nom} » : {t:?}"))
    };
    let poids = |v: &Valeur| match v {
        Valeur::Melange(e) => e.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
        _ => panic!("{v:?}"),
    };
    let molette = |pos: egui::Pos2, dy: f32, ctrl: bool| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dy),
                modifiers: if ctrl {
                    egui::Modifiers::CTRL
                } else {
                    egui::Modifiers::NONE
                },
            },
        ]
    };
    image(Vec::new(), &mut v);
    let t = image(Vec::new(), &mut v);
    let pierre = tuile(&t, "stone");

    // Vers le bas — ce qui ferait défiler l'inspecteur : un de MOINS, et
    // l'inspecteur reste où il est.
    image(molette(pierre, -30.0, false), &mut v);
    assert_eq!(poids(&v), [4, 1]);
    let t = image(Vec::new(), &mut v);
    assert_eq!(tuile(&t, "stone"), pierre, "l'inspecteur n'a pas défilé");
    image(molette(pierre, 30.0, false), &mut v);
    assert_eq!(poids(&v), [5, 1]);
    image(molette(pierre, 30.0, true), &mut v);
    assert_eq!(poids(&v), [15, 1], "Ctrl : dix d'un coup");

    // Un clic retire la terre.
    let t = image(Vec::new(), &mut v);
    let terre = tuile(&t, "dirt");
    let clic = |pressed| egui::Event::PointerButton {
        pos: terre,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    image(vec![egui::Event::PointerMoved(terre), clic(true)], &mut v);
    image(vec![clic(false)], &mut v);
    assert_eq!(v, Valeur::Melange(vec![(15, "minecraft:stone".into())]));
}

/// **Un interrupteur répond comme une case à cocher** : un clic — sur la
/// glissière ou sur son libellé — le bascule et signale le changement ;
/// désactivé, il ne bouge pas.
#[test]
fn un_interrupteur_repond_comme_une_case_a_cocher() {
    use tf_app::interface::Interrupteur;
    let ctx = egui::Context::default();
    let image = |events: Vec<egui::Event>, on: &mut bool, actif: bool| {
        let mut change = false;
        let mut rect = egui::Rect::NOTHING;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = ui.add_enabled(actif, Interrupteur::new(on, "relier aux voisins"));
                    change = r.changed();
                    rect = r.rect;
                });
            },
        );
        (change, rect)
    };
    let clic = |pos: egui::Pos2| {
        [true, false].map(|pressed| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        })
    };
    let mut on = false;
    let (_, rect) = image(Vec::new(), &mut on, true);
    assert!(
        rect.width() > 60.0,
        "la glissière ET son libellé : {rect:?}"
    );
    // Sur la glissière, puis sur le libellé.
    for (pos, attendu) in [
        (rect.left_center() + egui::vec2(8.0, 0.0), true),
        (rect.right_center() - egui::vec2(8.0, 0.0), false),
    ] {
        let [a, b] = clic(pos);
        image(a, &mut on, true);
        let (change, _) = image(b, &mut on, true);
        assert!(change, "le changement se signale");
        assert_eq!(on, attendu);
    }
    let [a, b] = clic(rect.center());
    image(a, &mut on, false);
    let (change, _) = image(b, &mut on, false);
    assert!(!change && !on, "désactivé, il ne bouge pas");
}
