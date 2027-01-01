//! **Les blocs `minefield:*` embarqués** : le fichier tiré du codex du site,
//! sa relecture au moindre doute, et sa fusion avec un pack.
//!
//! Le croisement avec le codex lui-même — « le fichier embarqué est celui que
//! le site engendre » — ne tourne que quand le codex est là :
//! `TF_PACK=../titisite/public/codex cargo test -p tf-app --test minefield`.

mod commun;

use std::collections::{BTreeMap, BTreeSet};

use tf_app::minefield::{
    completer, decoder, depuis_le_codex, embarques, encoder, fiches, BlocMinefield, EntreeCodex,
    Valeurs, AVERTISSEMENT, ENTETE, FICHIER,
};

fn valeurs(paires: &[(&str, &[&str])]) -> Valeurs {
    paires
        .iter()
        .map(|(k, vs)| (k.to_string(), vs.iter().map(|v| v.to_string()).collect()))
        .collect()
}

fn bloc(cle: &str, categorie: &str, nom: &str, props: &[(&str, &[&str])]) -> BlocMinefield {
    BlocMinefield {
        cle: cle.into(),
        categorie: categorie.into(),
        nom: nom.into(),
        proprietes: valeurs(props),
    }
}

/// **Le fichier embarqué se relit, et il est EXACTEMENT ce que l'encodeur
/// écrit** : une retouche à la main — une ligne déplacée, une propriété dans
/// le désordre, une espace — se voit ici, pas chez l'utilisateur. Chaque
/// bloc est du serveur, et la liste est dans l'ordre, sans doublon.
#[test]
fn le_fichier_embarque_se_relit_tel_que_l_encodeur_l_ecrit() {
    let liste = decoder(FICHIER).expect("le fichier embarqué se relit");
    assert!(liste.len() >= 1000, "{} blocs seulement", liste.len());
    assert!(liste.iter().all(|b| b.cle.starts_with("minefield:")));
    assert!(liste.windows(2).all(|w| w[0].cle < w[1].cle));
    assert!(
        liste.iter().filter(|b| !b.proprietes.is_empty()).count() > 500,
        "les propriétés ont voyagé"
    );
    assert!(
        liste.iter().all(|b| !b.nom.is_empty()),
        "chaque bloc a son nom français"
    );
    assert_eq!(encoder(&liste), FICHIER.replace("\r\n", "\n"));
    assert_eq!(
        embarques(),
        liste.as_slice(),
        "la liste relue une fois est la même"
    );
    let f: Vec<_> = fiches().collect();
    assert_eq!(f.len(), liste.len());
    assert_eq!(
        f[0],
        (
            liste[0].cle.as_str(),
            liste[0].nom.as_str(),
            liste[0].categorie.as_str()
        )
    );
}

/// **Chaque état embarqué se TAPE** : relu par `cle_de_bloc`, la règle du
/// moteur, chaque valeur de chaque propriété rend la clé `nom|k=v`. Une règle
/// de fichier plus large que celle du moteur proposerait au Bloc actif un
/// état que le champ refuserait.
#[test]
fn chaque_etat_embarque_se_tape() {
    let mut vus = 0;
    for b in embarques() {
        for (k, vs) in &b.proprietes {
            for v in vs {
                let tape = format!("{}[{k}={v}]", b.cle);
                assert_eq!(
                    tf_ops::catalogue::cle_de_bloc(&tape).as_deref(),
                    Ok(format!("{}|{k}={v}", b.cle).as_str()),
                    "{tape}"
                );
                vus += 1;
            }
        }
    }
    assert!(vus > 2000, "{vus} états seulement");
}

/// **Une liste se relit au bit près** — accents, espaces dans le nom,
/// valeur négative, bloc sans catégorie ni propriété.
#[test]
fn une_liste_se_relit_a_l_identique() {
    let liste = vec![
        bloc("minefield:a", "", "", &[]),
        bloc(
            "minefield:b/c.d-e",
            "Décoration",
            "Chaise en chêne, « dorée »",
            &[("facing", &["east", "west"]), ("left_level", &["-1", "0"])],
        ),
    ];
    let texte = encoder(&liste);
    assert!(
        texte.starts_with(&format!("{ENTETE}\n{AVERTISSEMENT}\n")),
        "{texte}"
    );
    assert_eq!(decoder(&texte), Some(liste));
    assert_eq!(
        decoder(&format!("{ENTETE}\n")),
        Some(Vec::new()),
        "vide, elle se relit vide"
    );
    assert_eq!(
        decoder(&texte.replace('\n', "\r\n")).map(|l| l.len()),
        Some(2),
        "un fichier passé en fins de ligne Windows se relit"
    );
}

/// **Au moindre doute, la liste ne se relit pas** — chaque écart à son tour,
/// sur une ligne qui, sans lui, se relit (le témoin).
#[test]
fn au_moindre_doute_la_liste_ne_se_relit_pas() {
    let bon = "minefield:a\tDéco\tfacing=east,west;half=top\tUne chaise";
    let autre = "minefield:b\t\t\tBanc";
    let lire = |lignes: &[&str]| decoder(&format!("{ENTETE}\n{}\n", lignes.join("\n")));
    assert!(lire(&[bon, autre]).is_some(), "témoin");
    assert!(
        decoder(&format!("titiforge-minefield 2\n{bon}\n")).is_none(),
        "autre version"
    );
    assert!(decoder("").is_none(), "rien du tout");
    let refus: &[(&[&str], &str)] = &[
        (&["minefield:a\tDéco\tfacing=east"], "trois champs"),
        (
            &["minefield:a\tDéco\tfacing=east\tUne\tchaise"],
            "cinq champs",
        ),
        (&["minecraft:a\t\t\tX"], "pas un bloc du serveur"),
        (&["pierre\t\t\tX"], "sans espace de noms"),
        (&["minefield:\t\t\tX"], "un identifiant vide"),
        (
            &["minefield:Chaise\t\t\tX"],
            "une majuscule dans l'identifiant",
        ),
        (&["minefield:a b\t\t\tX"], "une espace dans l'identifiant"),
        (&["minefield:a\t\tfacing\tX"], "une propriété sans « = »"),
        (&["minefield:a\t\tfacing=\tX"], "une valeur vide"),
        (&["minefield:a\t\t=east\tX"], "une propriété sans nom"),
        (
            &["minefield:a\t\tfacing=east,east\tX"],
            "une valeur en double",
        ),
        (
            &["minefield:a\t\tfacing=east;facing=west\tX"],
            "une propriété en double",
        ),
        (
            &["minefield:a\t\tfacing=East\tX"],
            "une majuscule dans une valeur",
        ),
        (&["minefield:a\t\tfacing=east;\tX"], "un « ; » de trop"),
        (&["minefield:a\t\t\t Chaise"], "une espace au bord du nom"),
        (
            &["minefield:a\t Déco\t\tX"],
            "une espace au bord de la catégorie",
        ),
        (&[autre, bon], "dans le désordre"),
        (&[bon, bon], "en double"),
        (&[bon, ""], "une ligne vide"),
    ];
    for (lignes, pourquoi) in refus {
        assert!(lire(lignes).is_none(), "{pourquoi} : {lignes:?}");
    }
    assert!(
        lire(&["# un commentaire", bon, "# un autre", autre]).is_some(),
        "un commentaire se saute, où qu'il soit"
    );
}

/// **La liste se fait depuis le codex du site** : les blockstates
/// `minefield:*` seulement, dans l'ordre, chacun avec ses propriétés ; le nom
/// et la catégorie viennent du codex — la PREMIÈRE entrée d'un identifiant
/// gagne, comme sur le site —, rognés ; un bloc que le codex ne nomme pas
/// reste sans nom. Ce qui ne s'écrirait pas se refuse en nommant le bloc.
#[test]
fn la_liste_se_fait_depuis_le_codex() {
    let etats = [
        ("minefield:b", valeurs(&[("facing", &["east", "north"])])),
        ("minecraft:stone", Valeurs::new()),
        ("minefield:a", Valeurs::new()),
        ("minefield:c", Valeurs::new()),
    ];
    let codex = vec![
        EntreeCodex {
            id: "a".into(),
            nom: "  Chaise  ".into(),
            categorie: " Décoration ".into(),
        },
        EntreeCodex {
            id: "a".into(),
            nom: "Autre".into(),
            categorie: "Divers".into(),
        },
        EntreeCodex {
            id: "b".into(),
            nom: "Banc".into(),
            categorie: "Construction".into(),
        },
    ];
    let liste = depuis_le_codex(etats.iter().map(|(n, v)| (*n, v.clone())), &codex).unwrap();
    assert_eq!(
        liste,
        vec![
            bloc("minefield:a", "Décoration", "Chaise", &[]),
            bloc(
                "minefield:b",
                "Construction",
                "Banc",
                &[("facing", &["east", "north"])]
            ),
            bloc("minefield:c", "", "", &[]),
        ]
    );
    let faute = depuis_le_codex([("minefield:d", valeurs(&[("facing", &["East"])]))], &codex);
    assert!(
        faute
            .as_ref()
            .is_err_and(|e| e.contains("minefield:d") && e.contains("facing")),
        "{faute:?}"
    );
    let double = depuis_le_codex(
        [
            ("minefield:a", Valeurs::new()),
            ("minefield:a", Valeurs::new()),
        ],
        &codex,
    );
    assert!(
        double.as_ref().is_err_and(|e| e.contains("deux fois")),
        "{double:?}"
    );
    let tab = [EntreeCodex {
        id: "a".into(),
        nom: "Chaise\tdorée".into(),
        categorie: String::new(),
    }];
    assert!(
        depuis_le_codex([("minefield:a", Valeurs::new())], &tab).is_err(),
        "une tabulation"
    );
    let sans_valeur = depuis_le_codex([("minefield:a", valeurs(&[("facing", &[])]))], &codex);
    assert!(
        sans_valeur.is_err(),
        "une propriété sans valeur ne s'écrirait pas : {sans_valeur:?}"
    );
}

/// **Compléter garde ce que le pack déclare** : un bloc du pack garde SES
/// propriétés — même aucune —, un bloc que le pack n'a pas prend celles de
/// la liste.
#[test]
fn completer_garde_ce_que_le_pack_declare() {
    let liste = vec![
        bloc("minefield:a", "", "", &[("axis", &["x", "y", "z"])]),
        bloc("minefield:b", "", "", &[("facing", &["east"])]),
    ];
    let mut p: tf_app::palettes::Proprietes = BTreeMap::new();
    p.insert("minefield:a".into(), BTreeMap::new());
    completer(&mut p, &liste);
    assert_eq!(p["minefield:a"], BTreeMap::new(), "le pack gagne");
    assert_eq!(p["minefield:b"], valeurs(&[("facing", &["east"])]));
    assert_eq!(p.len(), 2);
}

/// **Sur un vrai pack, les blocs du serveur sont dans la liste même quand le
/// pack ne les a pas** : le codex d'essai ne porte que 221 des 1 678 blocs du
/// serveur, tous sans état. Les autres arrivent par la liste embarquée, AVEC
/// leurs propriétés ; ceux du pack gardent les siennes.
#[test]
fn un_pack_sans_les_blocs_du_serveur_les_propose_quand_meme() {
    let dossier = commun::Jetable::neuf("minefield");
    let racine = commun::codex(dossier.chemin(), &[]);
    let assets = tf_app::scene::Assets::charger(&racine).expect("codex d'essai");
    let ecrits: BTreeSet<&str> = tf_bench::catalogue::BLOCS
        .iter()
        .map(|(id, _, _)| *id)
        .filter(|id| id.starts_with("minefield:"))
        .collect();
    let absent = embarques()
        .iter()
        .find(|b| !b.proprietes.is_empty() && !ecrits.contains(b.cle.as_str()))
        .expect("un bloc du serveur que le codex d'essai n'a pas");
    let present = embarques()
        .iter()
        .find(|b| !b.proprietes.is_empty() && ecrits.contains(b.cle.as_str()))
        .expect("un bloc du serveur que le codex d'essai a, sans état");

    let noms: BTreeSet<&str> = assets.noms().collect();
    assert!(
        noms.contains(absent.cle.as_str()),
        "{} : dans la liste",
        absent.cle
    );
    assert!(embarques().iter().all(|b| noms.contains(b.cle.as_str())));
    assert!(noms.contains("minecraft:stone"), "témoin : le pack est là");

    let props = assets.proprietes();
    assert_eq!(
        props[&absent.cle], absent.proprietes,
        "ses propriétés ont voyagé"
    );
    assert_eq!(
        props[&present.cle],
        BTreeMap::new(),
        "le pack garde les siennes"
    );

    let mut n = tf_app::nuancier::Nuancier::new(assets.noms());
    n.decrire(fiches());
    assert!(n.connu(&absent.cle), "tapé, il est connu");
    assert_eq!(n.nom_francais(&absent.cle), Some(absent.nom.as_str()));
}

/// **Le fichier embarqué est celui que le codex du site engendre** — quand le
/// codex est là. Un codex qui a bougé fait échouer ce test : relancer
/// `engendrer_minefield`.
#[test]
fn le_fichier_embarque_est_celui_du_codex_du_site() {
    let Ok(codex) = std::env::var("TF_PACK") else {
        eprintln!("TF_PACK absent : rien à croiser");
        return;
    };
    let chemin = std::path::Path::new(&codex).join("codex.json");
    let Ok(octets) = std::fs::read(&chemin) else {
        eprintln!(
            "{} absent : ce n'est pas le codex du site",
            chemin.display()
        );
        return;
    };
    let json: serde_json::Value = serde_json::from_slice(&octets).expect("codex.json lisible");
    let texte = |e: &serde_json::Value, k: &str| {
        e.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let entrees: Vec<EntreeCodex> = json
        .as_array()
        .expect("une liste")
        .iter()
        .filter(|e| e.get("type").and_then(serde_json::Value::as_str) == Some("block"))
        .map(|e| EntreeCodex {
            id: texte(e, "id"),
            nom: texte(e, "nomFr"),
            categorie: texte(e, "categorie"),
        })
        .collect();
    let (cat, _, _) = tf_assets::jeu::catalogue(&codex).expect("codex lisible");
    let liste = depuis_le_codex(
        cat.blocs().map(|(n, b)| (n.as_str(), b.valeurs())),
        &entrees,
    )
    .unwrap();
    assert_eq!(
        encoder(&liste),
        FICHIER.replace("\r\n", "\n"),
        "le codex du site a changé : relancer engendrer_minefield"
    );
}
