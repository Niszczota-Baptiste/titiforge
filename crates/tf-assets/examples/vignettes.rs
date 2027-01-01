//! **Les vignettes d'un VRAI pack** : ce qu'elles coûtent toutes, et une
//! planche PNG pour les regarder — la seule façon de juger une icône.
//!
//! ```text
//! cargo run --release -p tf-assets --example vignettes -- ../titisite/public/codex planche.png
//! ```

use std::time::Instant;

use tf_assets::apparence::teinte_finale;
use tf_assets::catalogue::textures_citees;
use tf_assets::vignette::{vignette, COTE};
use tf_assets::{Atlas, Teintes};

fn main() {
    let mut args = std::env::args().skip(1);
    let racine = args.next().expect("le dossier du pack (ou du codex)");
    let sortie = args.next();
    let (cat, src, genre) = tf_assets::jeu::catalogue(&racine).expect("un pack lisible");
    let disposition = genre.disposition();
    let t = Instant::now();
    let atlas = Atlas::batir(&src, textures_citees(&cat), &|n| {
        disposition.chemins_texture(n)
    });
    println!(
        "atlas : {} couches de {} px, {:.1} Mo, {:.0} ms",
        atlas.len(),
        atlas.cote,
        atlas.octets() as f64 / 1e6,
        t.elapsed().as_secs_f64() * 1e3
    );
    let teintes = Teintes::default();
    let noms: Vec<String> = cat.blocs().map(|(n, _)| n.clone()).collect();
    let mut faites = Vec::new();
    let mut meilleur = f64::INFINITY;
    for _ in 0..3 {
        let t = Instant::now();
        faites = noms
            .iter()
            .filter_map(|n| {
                let m = cat.modele_de(n)?;
                let v = vignette(m, &atlas, teinte_finale(teintes.pour(n)), COTE)?;
                Some((n.clone(), v))
            })
            .collect();
        meilleur = meilleur.min(t.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "{} vignettes sur {} blocs, {:.0} ms au meilleur de 3, {:.1} Mo",
        faites.len(),
        noms.len(),
        meilleur,
        (faites.len() * (COTE * COTE * 4) as usize) as f64 / 1e6
    );
    let Some(sortie) = sortie else { return };
    // La planche : 40 vignettes par rangée, sur un fond gris moyen.
    let par_rangee = 40u32;
    let rangees = (faites.len() as u32).div_ceil(par_rangee).min(60);
    let (l, h) = (par_rangee * COTE, rangees * COTE);
    let mut px = vec![48u8; (l * h * 4) as usize];
    for (i, (_, v)) in faites
        .iter()
        .enumerate()
        .take((par_rangee * rangees) as usize)
    {
        let (cx, cy) = (
            (i as u32 % par_rangee) * COTE,
            (i as u32 / par_rangee) * COTE,
        );
        for y in 0..COTE {
            for x in 0..COTE {
                let s = v.pixel(x, y);
                let a = s[3] as u32;
                let d = (((cy + y) * l + cx + x) * 4) as usize;
                for k in 0..3 {
                    px[d + k] = ((s[k] as u32 * a + px[d + k] as u32 * (255 - a)) / 255) as u8;
                }
                px[d + 3] = 255;
            }
        }
    }
    let f = std::fs::File::create(&sortie).expect("la planche");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), l, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&px).unwrap();
    println!("planche : {sortie} ({l} × {h})");
}
