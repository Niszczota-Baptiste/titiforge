//! Ce que coûte chaque maillon du bruit, par bloc : le champ seul, puis son
//! rang dans la répartition, puis le choix du bloc. On découpe AVANT de
//! choisir quoi accélérer — le piège n° 1 de ce dépôt.

use std::hint::black_box;
use std::time::Instant;

use tf_ops::bruit::{perlin3, Bruit, Champ, GenreBruit};
use tf_ops::degrade::Passage;

const COTE: i32 = 64;

fn mesure(nom: &str, mut f: impl FnMut(i32, i32, i32) -> u64) {
    let mut meilleur = f64::MAX;
    let mut somme = 0u64;
    for _ in 0..7 {
        let t = Instant::now();
        for y in 0..COTE {
            for z in 0..COTE {
                for x in 0..COTE {
                    somme = somme.wrapping_add(f(x, y, z));
                }
            }
        }
        let ns = t.elapsed().as_nanos() as f64 / (COTE * COTE * COTE) as f64;
        meilleur = meilleur.min(ns);
    }
    black_box(somme);
    println!("{nom:36} {meilleur:6.1} ns / bloc");
}

fn main() {
    for genre in GenreBruit::TOUS {
        let champ = Champ {
            genre,
            echelle: 12,
            ..Champ::default()
        };
        let b = Bruit::nouveau(vec![(3, 0u32), (1, 1), (2, 2)], champ, Passage::Net)
            .expect("un bruit valide");
        let t = b.compiler();
        println!("— {}", genre.nom());
        mesure("  champ seul (valeur)", |x, y, z| {
            t.valeur(x, y, z, 7).to_bits()
        });
        mesure("  champ + rang (niveau)", |x, y, z| {
            t.niveau(x, y, z, 7) as u64
        });
        mesure("  tout (indice)", |x, y, z| {
            t.indice(x, y, z, 7).unwrap_or(9) as u64
        });
    }
    println!("— les briques");
    mesure("  perlin3 brut", |x, y, z| {
        perlin3([x as f64 * 0.083, y as f64 * 0.083, z as f64 * 0.083], 7).to_bits()
    });
    mesure("  floor ×3", |x, y, z| {
        let p = [x as f64 * 0.083 - 2.5, y as f64 * 0.083, z as f64 * 0.083];
        (p[0].floor() + p[1].floor() + p[2].floor()).to_bits()
    });
    mesure("  hash3 ×8", |x, y, z| {
        let mut h = 0u64;
        for k in 0..8 {
            h ^= tf_ops::hash::hash3(x + (k & 1), y + (k >> 1 & 1), z + (k >> 2), 7);
        }
        h
    });
}
