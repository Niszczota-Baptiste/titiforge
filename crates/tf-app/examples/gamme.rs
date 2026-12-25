//! **Ce que l'assistant de dégradé propose sur un VRAI pack**, et ce que ça
//! coûte : la table des couleurs (une fois au chargement), puis une rangée.
//!
//! ```text
//! cargo run --release -p tf-app --example gamme -- ../titisite/public/codex
//! cargo run --release -p tf-app --example gamme -- ../titisite/public/codex "12 deepslate calcite"
//! ```
//!
//! La rangée se tape comme `--gamme` : un nombre de cases facultatif, puis
//! les blocs épinglés, répartis du premier au dernier.

use std::time::Instant;

use tf_app::gamme::{self, Gamme};
use tf_assets::catalogue::textures_citees;
use tf_assets::couleur::{couleurs_des_blocs, en_srgb8};
use tf_assets::{Atlas, Teintes};

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(racine) = args.next() else {
        eprintln!("usage : gamme <assets> [\"<n> <bloc> … <bloc>\"]");
        std::process::exit(2);
    };
    let texte = args
        .next()
        .unwrap_or_else(|| "10 deepslate calcite".to_string());

    let t = Instant::now();
    let (cat, src, genre) = tf_assets::jeu::catalogue(&racine).unwrap_or_else(|e| {
        eprintln!("{racine} : {e:?}");
        std::process::exit(1)
    });
    let disposition = genre.disposition();
    let atlas = Atlas::batir(&src, textures_citees(&cat), &|n| {
        disposition.chemins_texture(n)
    });
    println!(
        "pack : {} blocs, {} couches d'atlas, lus en {:.0} ms",
        cat.blocs().count(),
        atlas.len(),
        t.elapsed().as_secs_f64() * 1e3
    );

    // La table : la médiane de cinq, le premier passage paie les caches.
    let mut durees = Vec::new();
    let mut couleurs = Default::default();
    for _ in 0..5 {
        let t = Instant::now();
        couleurs = couleurs_des_blocs(&cat, &atlas, &Teintes::default());
        durees.push(t.elapsed().as_secs_f64() * 1e3);
    }
    durees.sort_by(f64::total_cmp);
    let c = &couleurs;
    let compte = |f: &dyn Fn(&tf_assets::couleur::CouleurDeBloc) -> bool| {
        c.blocs().iter().filter(|b| f(b)).count()
    };
    println!(
        "couleurs : {} blocs en {:.2} ms (médiane de 5) — {} cubes pleins, {} opaques, {} cubes opaques, {} d'une seule texture",
        c.len(),
        durees[2],
        compte(&|b| b.cube),
        compte(&|b| b.opaque),
        compte(&|b| b.cube && b.opaque),
        compte(&|b| b.une_texture),
    );

    let g = Gamme::depuis_texte(&texte).unwrap_or_else(|e| {
        eprintln!("rangée : {e}");
        std::process::exit(2)
    });
    let mut durees = Vec::new();
    let mut resolue = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        resolue = gamme::resoudre(&g, c);
        durees.push(t.elapsed().as_secs_f64() * 1e3);
    }
    durees.sort_by(f64::total_cmp);
    println!(
        "rangée « {texte} » : {} cases résolues en {:.2} ms (médiane de 5)",
        resolue.len(),
        durees[2]
    );
    for (i, r) in resolue.iter().enumerate() {
        let srgb = r
            .bloc
            .as_deref()
            .and_then(|b| gamme::couleur_de(c, b))
            .map(|c| c.lineaire.map(en_srgb8));
        let hex = srgb.map_or("      ".to_string(), |[r, g, b]| {
            format!("#{r:02x}{g:02x}{b:02x}")
        });
        let quoi = if r.epinglee {
            "épinglé".to_string()
        } else {
            format!(
                "écart {:.3} · {} candidats",
                r.ecart.unwrap_or(f32::NAN),
                r.candidats
            )
        };
        println!(
            "  {:>2}  {hex}  {:<40} {quoi}",
            i + 1,
            r.bloc.as_deref().unwrap_or("—")
        );
    }
    println!("bandes : {:?}", gamme::bandes(&resolue));
}
