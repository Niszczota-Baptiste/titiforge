//! **Ce qu'une panique laisse** : un rapport sur le disque, et de quoi le
//! citer. Sous Windows l'application n'a pas de console — sans ces deux
//! choses, une erreur interne ne se lit NULLE PART.
//!
//! Le crochet est GLOBAL au processus : il n'est posé que par un seul test,
//! et ce binaire n'en contient pas d'autre qui panique.

use std::ffi::OsString;
use std::path::PathBuf;

use tf_app::plantage::{self, Panique, RAPPORTS_PAR_PROCESSUS};

fn env(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    move |n: &str| {
        vars.iter()
            .find(|(k, _)| *k == n)
            .map(|(_, v)| OsString::from(*v))
    }
}

fn dossier_neuf(nom: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tf-plantage-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// **Le rapport dit OÙ et QUOI**, et ce que l'utilisateur doit savoir de son
/// travail — sans quoi le premier réflexe, après un plantage, est de croire
/// qu'il est perdu.
#[test]
fn le_rapport_dit_ou_quoi_et_que_le_travail_reste() {
    let t = plantage::rapport(
        "indice hors palette",
        Some("crates/tf-ops/src/plan.rs:12:5"),
        "moteur",
        1_798_000_000,
        "<pile>",
    );
    for attendu in [
        "indice hors palette",
        "crates/tf-ops/src/plan.rs:12:5",
        "moteur",
        "1798000000",
        env!("CARGO_PKG_VERSION"),
        "copie de travail",
        "<pile>",
    ] {
        assert!(t.contains(attendu), "« {attendu} » absent de :\n{t}");
    }
    // Sans lieu connu, on le DIT plutôt que de laisser un champ vide.
    let t = plantage::rapport("x", None, "main", 0, "");
    assert!(t.contains("inconnu"), "{t}");
}

/// **Un rapport ne s'écrase jamais.** Le même instant, le même processus, le
/// même rang : le second refuse au lieu de remplacer le premier — perdre le
/// rapport d'origine sous celui d'une panique en cascade, c'est perdre la
/// cause sous la conséquence.
#[test]
fn un_rapport_ne_s_ecrase_jamais() {
    let d = dossier_neuf("ecraser");
    let f = plantage::ecrire(&d, "premier", 42, 0).unwrap();
    assert!(f.starts_with(&d));
    let e = plantage::ecrire(&d, "second", 42, 0).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "premier");
    // Un autre rang, un autre fichier.
    let g = plantage::ecrire(&d, "second", 42, 1).unwrap();
    assert_ne!(f, g);
    let _ = std::fs::remove_dir_all(&d);
}

/// **Les rapports vivent À CÔTÉ des séances**, par la même règle : le jour où
/// l'une change, l'autre suit. Et une variable les déplace, comme pour les
/// séances.
#[test]
fn les_rapports_sont_voisins_des_seances() {
    let e = env(&[
        ("LOCALAPPDATA", "/donnees"),
        ("XDG_DATA_HOME", "/donnees"),
        ("HOME", "/maison"),
    ]);
    let rapports = plantage::dossier_selon(&e).unwrap();
    let seances = tf_world::session::racine_selon(&e).unwrap();
    assert!(
        rapports.ends_with("titiforge/plantages"),
        "{}",
        rapports.display()
    );
    assert_eq!(rapports.parent(), seances.parent());
    assert_eq!(
        plantage::dossier_selon(&env(&[("TITIFORGE_PLANTAGES", "/ailleurs")])),
        Some(PathBuf::from("/ailleurs"))
    );
    // Vide vaut absente, comme partout (règle XDG) ; rien du tout : on ne
    // sait pas où ranger, et on le dit.
    assert_eq!(
        plantage::dossier_selon(&env(&[
            ("TITIFORGE_PLANTAGES", ""),
            ("HOME", ""),
            ("LOCALAPPDATA", ""),
            ("XDG_DATA_HOME", ""),
        ])),
        None
    );
}

/// **Ce qu'on dit à l'utilisateur** cite le rapport — mais seulement s'il
/// parle de la MÊME panique : citer celui d'une autre enverrait chercher au
/// mauvais endroit.
#[test]
fn dire_ne_cite_que_le_rapport_de_la_meme_panique() {
    let charge: Box<dyn std::any::Any + Send> = Box::new(String::from("boum"));
    let retenue = Panique {
        message: "boum".into(),
        lieu: Some("a.rs:1:1".into()),
        rapport: Some(PathBuf::from("/r/plantage-1.txt")),
    };
    let t = plantage::dire("Remplir", charge.as_ref(), Some(&retenue));
    assert!(t.contains("« Remplir »"), "{t}");
    assert!(t.contains("boum"), "{t}");
    assert!(t.contains("a.rs:1:1"), "{t}");
    assert!(t.contains("plantage-1.txt"), "{t}");
    assert!(t.contains("vérifier la zone"), "{t}");

    let autre = Panique {
        message: "autre chose".into(),
        ..retenue
    };
    let t = plantage::dire("Remplir", charge.as_ref(), Some(&autre));
    assert!(!t.contains("plantage-1.txt"), "{t}");
    assert!(!t.contains("a.rs:1:1"), "{t}");
    assert!(t.contains("boum"), "{t}");
}

/// **La boîte d'arrêt** dit que le travail n'est pas perdu, avec ou sans
/// panique retenue — et le rapport quand il existe.
#[test]
fn la_boite_d_arret_rassure_et_cite_le_rapport() {
    let t = plantage::texte_d_arret(None);
    assert!(t.contains("erreur interne"), "{t}");
    assert!(t.contains("copie de travail"), "{t}");
    let p = Panique {
        message: "boum".into(),
        lieu: Some("a.rs:1:1".into()),
        rapport: Some(PathBuf::from("/r/plantage-1.txt")),
    };
    let t = plantage::texte_d_arret(Some(&p));
    for attendu in ["boum", "a.rs:1:1", "plantage-1.txt", "copie de travail"] {
        assert!(t.contains(attendu), "« {attendu} » absent de :\n{t}");
    }
}

/// Un `panic!("…")` littéral porte un `&str`, un `panic!("{x}")` une
/// `String` : les deux se lisent. Le reste n'a pas de texte.
#[test]
fn le_message_se_lit_dans_les_deux_formes() {
    let a: Box<dyn std::any::Any + Send> = Box::new("littéral");
    let b: Box<dyn std::any::Any + Send> = Box::new(String::from("formaté"));
    let c: Box<dyn std::any::Any + Send> = Box::new(7u8);
    assert_eq!(plantage::message(a.as_ref()), "littéral");
    assert_eq!(plantage::message(b.as_ref()), "formaté");
    assert_eq!(plantage::message(c.as_ref()), "panique sans message");
}

/// **Le crochet, de bout en bout** : une vraie panique écrit son rapport et
/// est retenue avec son lieu — et au-delà du plafond, plus rien ne s'écrit,
/// mais la dernière est toujours retenue. Une panique en boucle (une région
/// illisible relue à chaque image) ne doit pas remplir le disque.
#[test]
fn le_crochet_ecrit_retient_et_se_plafonne() {
    let d = dossier_neuf("crochet");
    // Un crochet muet d'abord : `installer` l'enchaîne, et la sortie du test
    // ne se noie pas sous vingt-trois messages de panique voulus.
    std::panic::set_hook(Box::new(|_| {}));
    plantage::installer(Some(d.clone()));
    let tours = RAPPORTS_PAR_PROCESSUS + 3;
    for i in 0..tours {
        let r = std::panic::catch_unwind(|| panic!("panique n° {i}"));
        assert!(r.is_err());
        let p = plantage::derniere().expect("la panique doit être retenue");
        assert_eq!(p.message, format!("panique n° {i}"));
        let lieu = p.lieu.expect("le crochet voit le lieu");
        assert!(lieu.contains("plantage.rs"), "{lieu}");
        if i < RAPPORTS_PAR_PROCESSUS {
            let f = p.rapport.expect("sous le plafond, le rapport s'écrit");
            let texte = std::fs::read_to_string(&f).unwrap();
            assert!(texte.contains(&format!("panique n° {i}")), "{texte}");
            assert!(texte.contains("plantage.rs"), "{texte}");
        } else {
            assert_eq!(p.rapport, None, "au-delà du plafond, rien ne s'écrit");
        }
    }
    let ecrits = std::fs::read_dir(&d).unwrap().count();
    assert_eq!(ecrits, RAPPORTS_PAR_PROCESSUS);
    let _ = std::panic::take_hook();
    let _ = std::fs::remove_dir_all(&d);
}
