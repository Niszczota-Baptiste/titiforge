//! **La bibliothèque de plans** — un dossier, et rien d'autre.
//!
//! Ce que la liste montre, ce que la recherche trouve, où un nom range un
//! plan ; puis ce que l'état en fait — Ctrl+P, Entrée, Échap. La jonction
//! avec le fil (le fichier écrit, jamais écrasé, relu et collé) est dans
//! `tests/moteur.rs`, `ranger_un_plan_par_le_fil`.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use tf_app::bibliotheque::{
    chemin_pour, chercher, nom_propose, parcourir, parcourir_borne, plier, racine_selon, Plan,
    Rayonnage,
};
use tf_app::etat::{Etat, DV_PAR_DEFAUT};
use tf_app::gestes::Action;
use tf_app::moteur::{Commande, PressePapiers};

/// Un dossier neuf et vide, propre à ce test et à ce processus.
fn dossier(nom: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "titiforge-bibliotheque-{nom}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Dépose un fichier de `n` octets, ses dossiers compris.
fn deposer(racine: &Path, relatif: &str, n: usize) {
    let f = racine.join(relatif);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, vec![b'x'; n]).unwrap();
}

fn relatifs(r: &Rayonnage) -> Vec<&str> {
    r.plans.iter().map(|p| p.relatif.as_str()).collect()
}

fn plan(relatif: &str) -> Plan {
    Plan {
        relatif: relatif.into(),
        chemin: Path::new("/biblio").join(relatif),
        octets: 0,
        modifie: UNIX_EPOCH,
    }
}

// ── la liste ────────────────────────────────────────────────────────────────

/// **La liste montre les plans de tous les sous-dossiers, dans l'ordre du
/// chemin sans tenir compte de la casse** — et rien d'autre : ni une région,
/// ni une note, ni un fichier caché, ni le temporaire qu'une écriture en
/// cours laisse à côté de son nom. Le `.schematic` d'avant 1.13 en est : la
/// lecture le refusera en le NOMMANT, ce qui vaut mieux qu'un fichier tu.
#[test]
fn la_liste_montre_les_plans_de_tous_les_dossiers_dans_l_ordre() {
    let d = dossier("liste");
    for (f, n) in [
        ("Remparts/donjon.schem", 10),
        ("tours/tourelle.litematic", 20),
        ("porte.nbt", 3),
        ("abri.SCHEM", 4),
        ("vieux.schematic", 5),
        ("notes.txt", 1),
        ("r.0.0.mca", 1),
        ("sans_extension", 1),
        (".cache/cache.schem", 1),
        (".cache.schem", 1),
        ("tours/.donjon (2).schem.titiforge-tmp", 1),
    ] {
        deposer(&d, f, n);
    }
    let r = parcourir(&d);
    assert_eq!(
        relatifs(&r),
        [
            "abri.SCHEM",
            "porte.nbt",
            "Remparts/donjon.schem",
            "tours/tourelle.litematic",
            "vieux.schematic",
        ]
    );
    assert!(!r.tronque);
    let porte = &r.plans[1];
    assert_eq!(porte.octets, 3);
    assert_eq!(porte.chemin, d.join("porte.nbt"));
    assert_eq!(
        r.plans[2].chemin,
        d.join("Remparts").join("donjon.schem"),
        "le chemin est celui du système, le relatif s'écrit avec « / »"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// Une bibliothèque qui n'a jamais servi n'existe pas encore sur le disque :
/// c'est une liste VIDE, pas une erreur — elle naît au premier rangement.
#[test]
fn une_bibliotheque_qui_n_existe_pas_est_vide() {
    let d = dossier("absente").join("pas-encore");
    let r = parcourir(&d);
    assert!(r.plans.is_empty());
    assert!(!r.tronque);
}

/// **Au-delà des plafonds, la liste se tronque et le DIT** — trop de plans,
/// ou des dossiers trop profonds. Exactement au plafond, rien n'est tronqué.
#[test]
fn trop_de_plans_ou_trop_de_dossiers_se_tronquent_et_le_disent() {
    let d = dossier("plafonds");
    for i in 0..5 {
        deposer(&d, &format!("p{i}.schem"), 1);
    }
    deposer(&d, "a/b/c/profond.schem", 1);

    let r = parcourir_borne(&d, 3, 8);
    assert_eq!(r.plans.len(), 3);
    assert!(r.tronque);
    let r = parcourir_borne(&d, 6, 8);
    assert_eq!(r.plans.len(), 6);
    assert!(
        !r.tronque,
        "six plans pour un plafond de six : rien de laissé"
    );

    // La racine, `a`, `b` : trois niveaux. `c` est le quatrième.
    let r = parcourir_borne(&d, 100, 3);
    assert!(r.tronque);
    assert_eq!(r.plans.len(), 5);
    assert!(!relatifs(&r).contains(&"a/b/c/profond.schem"));
    let r = parcourir_borne(&d, 100, 4);
    assert!(!r.tronque);
    assert!(relatifs(&r).contains(&"a/b/c/profond.schem"));
    let _ = std::fs::remove_dir_all(&d);
}

/// **Un lien vers un dossier ne se descend pas** — un lien vers la racine
/// ferait une boucle sans fin, et il ne compte pas comme une profondeur
/// atteinte. Un lien vers un FICHIER se montre, sous son propre nom ; un
/// lien cassé, ou vers un dossier qui porterait un nom de plan, non.
#[cfg(unix)]
#[test]
fn un_lien_vers_un_dossier_ne_se_suit_pas() {
    let d = dossier("liens");
    deposer(&d, "vrai/plan.schem", 7);
    std::os::unix::fs::symlink(&d, d.join("vrai").join("boucle")).unwrap();
    std::os::unix::fs::symlink(d.join("vrai").join("plan.schem"), d.join("lien.schem")).unwrap();
    std::os::unix::fs::symlink(d.join("rien.schem"), d.join("casse.schem")).unwrap();
    std::os::unix::fs::symlink(d.join("vrai"), d.join("dossier.schem")).unwrap();
    let r = parcourir(&d);
    assert_eq!(relatifs(&r), ["lien.schem", "vrai/plan.schem"]);
    assert_eq!(r.plans[0].octets, 7, "le poids est celui de la cible");
    assert!(!r.tronque, "une boucle n'est pas une profondeur");
    let _ = std::fs::remove_dir_all(&d);
}

/// **L'ordre est TOTAL** : deux noms qui ne diffèrent que par la casse — sur
/// un système qui les distingue — sortent toujours dans le même ordre, pas
/// dans celui du disque.
#[cfg(target_os = "linux")]
#[test]
fn deux_noms_a_la_casse_pres_sortent_toujours_dans_le_meme_ordre() {
    let d = dossier("casse");
    deposer(&d, "donjon.schem", 1);
    deposer(&d, "Donjon.schem", 1);
    deposer(&d, "DONJON.schem", 1);
    let r = parcourir(&d);
    assert_eq!(
        relatifs(&r),
        ["DONJON.schem", "Donjon.schem", "donjon.schem"]
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn un_plan_a_un_nom_et_un_dossier() {
    assert_eq!(plan("tours/donjon.schem").nom(), "donjon");
    assert_eq!(plan("tours/donjon.schem").dossier(), "tours");
    assert_eq!(plan("a/b/porte.d.or.litematic").nom(), "porte.d.or");
    assert_eq!(plan("a/b/porte.d.or.litematic").dossier(), "a/b");
    assert_eq!(plan("abri.nbt").nom(), "abri");
    assert_eq!(plan("abri.nbt").dossier(), "");
}

// ── chercher ────────────────────────────────────────────────────────────────

/// **Chaque mot doit se trouver dans le chemin**, dossier compris, sans
/// casse ni accent — « eglise » trouve « Églises/cathédrale ». Vide, la
/// recherche rend tout, dans l'ordre.
#[test]
fn chercher_trouve_chaque_mot_sans_casse_ni_accent() {
    let plans = vec![
        plan("Églises/cathédrale.schem"),
        plan("tours/donjon.schem"),
        plan("tours/tourelle d'angle.litematic"),
        plan("porte.nbt"),
    ];
    let trouves = |q: &str| -> Vec<String> {
        chercher(&plans, q)
            .iter()
            .map(|p| p.relatif.clone())
            .collect()
    };
    let tous: Vec<String> = plans.iter().map(|p| p.relatif.clone()).collect();
    assert_eq!(trouves(""), tous);
    assert_eq!(trouves("   "), tous);
    assert_eq!(trouves("eglise"), ["Églises/cathédrale.schem"]);
    assert_eq!(trouves("CATHEDRALE"), ["Églises/cathédrale.schem"]);
    assert_eq!(
        trouves("tours"),
        ["tours/donjon.schem", "tours/tourelle d'angle.litematic"],
        "le dossier se cherche comme le nom"
    );
    assert_eq!(
        trouves("angle  tour"),
        ["tours/tourelle d'angle.litematic"],
        "les mots dans n'importe quel ordre"
    );
    assert!(
        trouves("tour porte").is_empty(),
        "CHAQUE mot, pas l'un d'eux"
    );
    assert_eq!(trouves(".nbt"), ["porte.nbt"]);
}

#[test]
fn plier_retire_la_casse_et_les_accents() {
    assert_eq!(
        plier("Église Œuvre ÀÉÎÕÜ Ÿ ñ ç Æ"),
        "eglise oeuvre aeiou y n c ae"
    );
    assert_eq!(plier("한국어 건물"), "한국어 건물");
}

// ── ranger ──────────────────────────────────────────────────────────────────

/// **Un nom range dans ses sous-dossiers, sans jamais sortir de la
/// bibliothèque.** L'extension tapée ne se double pas ; ce que Windows
/// refuse devient « _ » ; accents et hangeul restent ; « .. » et les noms
/// cachés sont refusés en le disant.
#[test]
fn un_nom_range_dans_ses_sous_dossiers_sans_sortir_de_la_bibliotheque() {
    let r = Path::new("/biblio");
    let ok = |n: &str| chemin_pour(r, n).unwrap_or_else(|e| panic!("{n:?} : {e}"));
    assert_eq!(ok("donjon"), r.join("donjon.schem"));
    assert_eq!(ok("tours/donjon"), r.join("tours").join("donjon.schem"));
    assert_eq!(ok("tours\\donjon"), r.join("tours").join("donjon.schem"));
    assert_eq!(
        ok(" tours / / donjon "),
        r.join("tours").join("donjon.schem")
    );
    assert_eq!(ok("donjon.schem"), r.join("donjon.schem"));
    assert_eq!(ok("Donjon.SCHEM"), r.join("Donjon.schem"));
    assert_eq!(ok("porte.litematic"), r.join("porte.litematic.schem"));
    assert_eq!(
        ok("aéschem"),
        r.join("aéschem.schem"),
        "pas de coupe dans un accent"
    );
    assert_eq!(
        ok("Vallée/한국어 건물"),
        r.join("Vallée").join("한국어 건물.schem")
    );
    assert_eq!(ok("a:b?"), r.join("a_b_.schem"));
    assert_eq!(
        ok("a|b/c"),
        r.join("a_b").join("c.schem"),
        "un dossier aussi"
    );
    assert_eq!(ok("CON"), r.join("_CON.schem"));
    for vide in ["", "   ", "/", "\\\\", " / "] {
        let e = chemin_pour(r, vide).unwrap_err();
        assert!(e.contains("besoin d'un nom"), "{vide:?} : {e}");
    }
    for dehors in ["..", ".", "../dehors", "tours/../../dehors", "tours/.."] {
        let e = chemin_pour(r, dehors).unwrap_err();
        assert!(e.contains("ne désigne pas un dossier"), "{dehors:?} : {e}");
    }
    for cache in [".brouillon", "tours/.schem", ".cache/donjon"] {
        let e = chemin_pour(r, cache).unwrap_err();
        assert!(e.contains("nom caché"), "{cache:?} : {e}");
    }
}

/// Le nom proposé est celui du fichier d'où vient le presse-papiers ; une
/// sélection copiée n'en a pas.
#[test]
fn le_nom_propose_est_celui_du_fichier_d_origine() {
    assert_eq!(nom_propose("porte.litematic"), "porte");
    assert_eq!(nom_propose("donjon.schem"), "donjon");
    assert_eq!(nom_propose("abri.nbt"), "abri");
    assert_eq!(nom_propose("la sélection"), "plan");
    assert_eq!(nom_propose("version 1.2"), "plan");
    assert_eq!(nom_propose(""), "plan");
    assert_eq!(nom_propose(".schem"), "plan");
}

/// **La bibliothèque vit à côté des séances**, et `TITIFORGE_PLANS` la
/// déplace — vide, la variable ne compte pas.
#[test]
fn la_bibliotheque_vit_dans_le_dossier_de_l_application() {
    fn env(
        v: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<std::ffi::OsString> {
        move |n: &str| {
            v.iter()
                .find(|(k, _)| *k == n)
                .map(|(_, x)| std::ffi::OsString::from(*x))
        }
    }
    let e = env(&[
        ("TITIFORGE_PLANS", "/ailleurs/plans"),
        ("LOCALAPPDATA", "/local"),
        ("HOME", "/maison"),
        ("XDG_DATA_HOME", "/donnees"),
    ]);
    assert_eq!(racine_selon(&e), Some(PathBuf::from("/ailleurs/plans")));
    let e = env(&[
        ("TITIFORGE_PLANS", ""),
        ("LOCALAPPDATA", "/local"),
        ("HOME", "/maison"),
        ("XDG_DATA_HOME", "/donnees"),
    ]);
    let attendu = tf_world::session::dossier_de_l_application_selon(&e).map(|d| d.join("plans"));
    assert!(attendu.is_some());
    assert_eq!(racine_selon(&e), attendu);
    assert_eq!(racine_selon(&env(&[])), None, "ni LOCALAPPDATA ni HOME");
}

// ── ce que l'état en fait ───────────────────────────────────────────────────

fn etat(racine: Option<PathBuf>) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [32.0; 3], 1.0);
    e.editable = true;
    e.plans.racine = racine;
    e
}

fn presse(source: &str, data_version: Option<i32>) -> PressePapiers {
    PressePapiers {
        taille: Some([5, 4, 3]),
        ancre: [0, 0, 0],
        source: source.into(),
        data_version,
        remarques: Vec::new(),
        version: 1,
    }
}

/// **Ctrl+P ouvre le rangement sous le nom du fichier d'origine**, et rien
/// ne part avant Entrée. Entrée construit la commande — le chemin dans la
/// bibliothèque, la version du PRESSE-PAPIERS (ses octets ont sa forme, pas
/// celle du monde), la date donnée — et referme le rangement.
#[test]
fn ctrl_p_ouvre_le_rangement_puis_entree_range() {
    let r = PathBuf::from("/biblio");
    let mut e = etat(Some(r.clone()));
    e.agir(Action::RangerPlan);
    assert!(e.plans.a_ranger.is_none());
    assert!(e.message.contains("presse-papiers vide"), "{}", e.message);
    e.plans.a_ranger = Some("x".into());
    assert!(e.demande_ranger(0).is_none(), "rien à ranger");
    assert!(e.message.contains("presse-papiers vide"), "{}", e.message);
    e.plans.a_ranger = None;

    e.situer_echanges(None, None, Some(2975), None);
    e.suivre_presse(presse("porte.litematic", Some(3465)));
    e.agir(Action::RangerPlan);
    assert_eq!(e.plans.a_ranger.as_deref(), Some("porte"));
    assert!(
        e.plans.montrer,
        "la section se déplie et le champ prend la main"
    );
    assert!(e.demande.is_none(), "rien ne part avant Entrée");

    e.plans.a_ranger = Some("tours/donjon".into());
    let c = e.demande_ranger(1234).expect("une commande");
    let Commande::RangerPlan { chemin, meta } = c else {
        panic!("{c:?}")
    };
    assert_eq!(chemin, r.join("tours").join("donjon.schem"));
    assert_eq!(meta.nom, "donjon");
    assert_eq!(meta.data_version, 3465);
    assert_eq!(meta.date_ms, 1234);
    assert_eq!(meta.auteur, "titiforge");
    assert!(e.plans.a_ranger.is_none(), "le rangement se referme");
}

/// Un presse-papiers SANS version — une sélection copiée — prend celle du
/// monde, et sans monde connu, celle par défaut.
#[test]
fn la_version_d_un_plan_vient_du_presse_papiers_puis_du_monde() {
    let mut e = etat(Some(PathBuf::from("/biblio")));
    e.suivre_presse(presse("la sélection", None));
    e.plans.a_ranger = Some("x".into());
    let Some(Commande::RangerPlan { meta, .. }) = e.demande_ranger(0) else {
        panic!()
    };
    assert_eq!(meta.data_version, DV_PAR_DEFAUT);
    e.situer_echanges(None, None, Some(3700), None);
    e.plans.a_ranger = Some("x".into());
    let Some(Commande::RangerPlan { meta, .. }) = e.demande_ranger(0) else {
        panic!()
    };
    assert_eq!(meta.data_version, 3700);
}

/// **Un nom refusé garde le rangement ouvert et dit pourquoi** — sinon le
/// nom tapé disparaîtrait avec l'erreur.
#[test]
fn un_nom_refuse_garde_le_rangement_ouvert() {
    let mut e = etat(Some(PathBuf::from("/biblio")));
    e.suivre_presse(presse("porte.schem", None));
    e.agir(Action::RangerPlan);
    e.plans.a_ranger = Some("../dehors".into());
    assert!(e.demande_ranger(0).is_none());
    assert_eq!(e.plans.a_ranger.as_deref(), Some("../dehors"));
    assert!(
        e.message.contains("ne désigne pas un dossier"),
        "{}",
        e.message
    );
    e.plans.a_ranger = Some("  ".into());
    assert!(e.demande_ranger(0).is_none());
    assert!(e.message.contains("besoin d'un nom"), "{}", e.message);
}

/// **Échap referme le rangement d'abord** ; sur rien, il redit où l'on
/// ferme la fenêtre.
#[test]
fn echap_referme_le_rangement() {
    let mut e = etat(Some(PathBuf::from("/biblio")));
    e.suivre_presse(presse("porte.schem", None));
    e.agir(Action::RangerPlan);
    assert!(e.plans.a_ranger.is_some());
    e.agir(Action::Abandonner);
    assert!(e.plans.a_ranger.is_none());
    assert_eq!(e.message, "rangement abandonné");
    e.agir(Action::Abandonner);
    assert!(e.message.starts_with("rien à abandonner"), "{}", e.message);
}

/// Sans dossier pour l'application, Ctrl+P le dit, et aucune commande ne
/// peut partir vers un chemin inventé.
#[test]
fn sans_dossier_ctrl_p_le_dit() {
    let mut e = etat(None);
    e.suivre_presse(presse("porte.schem", None));
    e.agir(Action::RangerPlan);
    assert!(e.plans.a_ranger.is_none());
    assert!(e.message.contains("aucun dossier"), "{}", e.message);
    e.plans.a_ranger = Some("x".into());
    assert!(e.demande_ranger(0).is_none());
}

/// Choisir un plan l'importe — l'outil Coller viendra en main quand le fil
/// aura publié le presse-papiers, comme après n'importe quel import.
#[test]
fn choisir_un_plan_l_importe() {
    let e = etat(Some(PathBuf::from("/biblio")));
    let p = plan("tours/donjon.schem");
    let c = e.demande_plan(&p);
    assert!(
        matches!(&c, Commande::Importer { chemin } if *chemin == p.chemin),
        "{c:?}"
    );
}

/// La liste suit le DOSSIER : un fichier déposé à la main s'y montre à la
/// relecture, et sans racine elle est vide.
#[test]
fn la_liste_suit_le_dossier() {
    let d = dossier("relire");
    let mut e = etat(Some(d.clone()));
    e.relire_plans();
    assert!(e.plans.rayonnage.plans.is_empty());
    deposer(&d, "a.schem", 1);
    e.relire_plans();
    assert_eq!(relatifs(&e.plans.rayonnage), ["a.schem"]);
    e.plans.racine = None;
    e.relire_plans();
    assert!(e.plans.rayonnage.plans.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}
