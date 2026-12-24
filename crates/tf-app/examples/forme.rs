//! **Ce que juger les cases d'une FORME coûte**, de la petite à la plus
//! grande que l'outil accepte.
//!
//! L'outil Forme ne paie que l'aperçu à chaque image — un filaire analytique,
//! une centaine de segments quelle que soit la taille. Les CASES, elles, se
//! jugent une fois, au clic : chaque case de la boîte passe par
//! `ReglageForme::contient`, deux fois pour une forme creuse. Une sphère de
//! 256 blocs en a seize millions à juger ; ce que ça donne en millisecondes
//! ne se devine pas, et c'est ce qui décide OÙ le calcul a le droit de vivre :
//! l'interface ne doit jamais attendre.
//!
//! ```text
//! cargo run --release -p tf-app --example forme
//! ```
//!
//! La médiane de trois, et le COMPTE de cases rendues — qui dit que deux
//! mesures parlent de la même chose.

use std::time::Instant;

use tf_app::gestes::{placer_forme, GenreDeForme, Pivot, ReglageForme};
use tf_world::coords::BlockPos;

const ESSAIS: usize = 3;

fn mediane(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn main() {
    println!("forme        taille  creux        cases   médiane (ms)");
    for g in [
        GenreDeForme::Sphere,
        GenreDeForme::Cube,
        GenreDeForme::Cone,
        GenreDeForme::Tore,
    ] {
        for d in [9u32, 64, 128, 256] {
            for creux in [0u32, 2] {
                let r = ReglageForme {
                    genre: g,
                    taille: tf_app::gestes::taille_liee(g, d),
                    creux,
                    pivot: Pivot::SurLaFace,
                    ..ReglageForme::default()
                };
                let (boite, haut) =
                    placer_forme(&r, BlockPos::new(0, 63, 0), BlockPos::new(0, 64, 0), false)
                        .expect("une place");
                let mut temps = Vec::with_capacity(ESSAIS);
                let mut cases = 0;
                for _ in 0..ESSAIS {
                    let t = Instant::now();
                    let e = r.cases_dans(&boite, haut).expect("sa boîte");
                    temps.push(t.elapsed().as_secs_f64() * 1e3);
                    cases = e.len();
                }
                println!(
                    "{:<12} {:>6}  {:>5}  {:>11}   {:>10.2}",
                    g.nom(),
                    d,
                    creux,
                    cases,
                    mediane(temps)
                );
            }
        }
    }
}
