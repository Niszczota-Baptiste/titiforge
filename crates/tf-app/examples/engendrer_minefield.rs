//! **Engendre `minefield.txt`** — la liste des blocs `minefield:*` que la
//! coque embarque, tirée du codex du site : ses blockstates
//! (`blockstates.json`, lus par `tf-assets` comme un pack) pour les
//! propriétés, `codex.json` pour le nom français et la catégorie.
//!
//! ```text
//! cargo run --release -p tf-app --example engendrer_minefield -- ../titisite/public/codex crates/tf-app/src/minefield.txt
//! ```
//!
//! Le fichier s'écrit par Rust, d'un coup, jamais par une redirection du
//! terminal : le `>` de PowerShell écrit de l'UTF-16, que `include_str!`
//! refuserait.

use std::path::Path;

use tf_app::minefield::{depuis_le_codex, encoder, EntreeCodex};

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(codex), Some(sortie)) = (args.next(), args.next()) else {
        eprintln!("usage : engendrer_minefield <codex du site> <fichier à écrire>");
        std::process::exit(2);
    };
    let (cat, _, _) = tf_assets::jeu::catalogue(&codex).unwrap_or_else(|e| {
        eprintln!("codex illisible : {e}");
        std::process::exit(1);
    });
    let octets = std::fs::read(Path::new(&codex).join("codex.json")).unwrap_or_else(|e| {
        eprintln!("codex.json introuvable : {e}");
        std::process::exit(1);
    });
    let json: serde_json::Value = serde_json::from_slice(&octets).unwrap_or_else(|e| {
        eprintln!("codex.json illisible : {e}");
        std::process::exit(1);
    });
    let texte_de = |e: &serde_json::Value, k: &str| {
        e.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    // Les BLOCS seulement : un objet du codex peut porter l'identifiant d'un
    // bloc, et son nom ne serait pas celui du bloc.
    let entrees: Vec<EntreeCodex> = json
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|e| e.get("type").and_then(serde_json::Value::as_str) == Some("block"))
        .map(|e| EntreeCodex {
            id: texte_de(e, "id"),
            nom: texte_de(e, "nomFr"),
            categorie: texte_de(e, "categorie"),
        })
        .collect();
    let blocs = depuis_le_codex(
        cat.blocs().map(|(n, b)| (n.as_str(), b.valeurs())),
        &entrees,
    )
    .unwrap_or_else(|e| {
        eprintln!("liste refusée : {e}");
        std::process::exit(1);
    });
    let texte = encoder(&blocs);
    if let Err(e) = std::fs::write(&sortie, &texte) {
        eprintln!("{sortie} : {e}");
        std::process::exit(1);
    }
    let avec = blocs.iter().filter(|b| !b.proprietes.is_empty()).count();
    let sans_nom = blocs.iter().filter(|b| b.nom.is_empty()).count();
    println!(
        "{} blocs minefield, {avec} avec des propriétés, {sans_nom} sans nom français — {} octets → {sortie}",
        blocs.len(),
        texte.len()
    );
}
