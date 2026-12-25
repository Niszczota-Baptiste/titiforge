//! **Ce que ranger les cases d'un CHEMIN coûte**, du trait d'un bloc au
//! tube le plus lourd que l'outil accepte.
//!
//! L'aperçu ne paie qu'une polyligne de 2 048 points au plus, refaite
//! seulement quand un nœud ou la fiche change. Les CASES, elles, se rangent
//! à Entrée, dans le fil moteur : chaque case des boîtes qui longent la
//! courbe passe par `dans_la_coupe`, contre le segment ENTIER. Un tube de
//! rayon seize sur des milliers de blocs en a des dizaines de millions à
//! juger ; ce que ça donne ne se devine pas, et c'est ce qui dit si le fil
//! suffit ou s'il faut autre chose.
//!
//! ```text
//! cargo run --release -p tf-app --example chemin
//! ```
//!
//! La médiane de trois, et le COMPTE de cases rendues — qui dit que deux
//! mesures parlent de la même chose.

use std::time::Instant;

use tf_app::chemin::{cases, Courbe, ReglageChemin, Section};
use tf_world::coords::{BlockPos, Height};

const ESSAIS: usize = 3;

fn mediane(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Un zigzag de `n` nœuds sur `longueur` blocs, qui monte et descend : la
/// courbe y tourne à chaque nœud, le cas le plus cher pour la simplifier.
fn zigzag(n: usize, longueur: i32) -> Vec<BlockPos> {
    let pas = longueur / (n as i32 - 1).max(1);
    (0..n)
        .map(|i| {
            let i = i as i32;
            BlockPos::new(i * pas, 64 + (i % 2) * 12, (i % 3) * 8)
        })
        .collect()
}

fn main() {
    // Un monde assez haut pour ne rien rogner : on mesure le tube, pas la
    // hauteur du monde.
    let monde = Height {
        min_y: -10_000,
        max_y: 10_000,
    };
    println!("courbe        nœuds  longueur  rayon  coupe          cases   médiane (ms)");
    let cas: &[(Courbe, usize, i32)] = &[
        (Courbe::Droite, 2, 1_000),
        (Courbe::Droite, 2, 16_000),
        (Courbe::CatmullRom, 8, 1_000),
        (Courbe::CatmullRom, 64, 4_000),
        (Courbe::Bezier, 8, 1_000),
        (Courbe::Chainette, 8, 1_000),
    ];
    for &(courbe, n, longueur) in cas {
        let noeuds = zigzag(n, longueur);
        for rayon in [0u32, 4, 16] {
            for section in [Section::Ronde, Section::APlat] {
                if rayon == 0 && section == Section::APlat {
                    continue;
                }
                let r = ReglageChemin {
                    courbe,
                    rayon,
                    section,
                    ..ReglageChemin::default()
                };
                let mut temps = Vec::with_capacity(ESSAIS);
                let mut compte = String::new();
                for _ in 0..ESSAIS {
                    let t = Instant::now();
                    let res = cases(&noeuds, &r, monde);
                    temps.push(t.elapsed().as_secs_f64() * 1e3);
                    compte = match res {
                        Ok((_, e)) => e.len().to_string(),
                        Err(m) => format!("refus : {m}"),
                    };
                }
                println!(
                    "{:<12} {:>6}  {:>8}  {:>5}  {:<8}  {:>11}   {:>10.1}",
                    courbe.nom(),
                    n,
                    longueur,
                    rayon,
                    section.nom(),
                    compte,
                    mediane(temps)
                );
            }
        }
    }
}
