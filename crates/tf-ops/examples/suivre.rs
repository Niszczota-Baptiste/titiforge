//! Ce que coûte SUIVRE un tracé à l'échelle d'une ville — une muraille
//! carrée autour d'elle, une muraille en diagonale, une tour ronde, puis deux
//! tracés qui MONTENT : un escalier en colimaçon de quatre tours autour d'une
//! tour, une rampe en diagonale — et ce qu'il paie : le temps, la mémoire de
//! POINTE, les chunks décodés.
//!
//! Une muraille n'écrit que son tour ; la question est de savoir si elle paie
//! la VILLE qu'elle entoure. Le monde fait 4 × 4 régions de terrain, le
//! profil sept blocs d'épaisseur sur dix de haut, en or dans la pierre — pour
//! que chaque case de la bande s'écrive vraiment.
//!
//! ```text
//! cargo run --release -p tf-ops --example suivre
//! cargo run --release -p tf-ops --example suivre -- --repeat=3
//! ```

use std::time::Instant;

use tf_anvil::Interner;
use tf_bench::{region_en, Terrain};
use tf_ops::catalogue::{construire, Params, Valeur};
use tf_ops::edition::appliquer;
use tf_ops::executer::{executer, Options};
use tf_ops::plan::Plan;
use tf_ops::suivre::{Directrice, Montee};
use tf_ops::{Masque, Motif};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
/// Le monde : `N × N` régions, 2 048 blocs de côté.
const N: i32 = 4;

type St = Staging<MemorySource, MemorySource>;

fn mediane(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// La mémoire de pointe du processus, en mégaoctets — `VmHWM`, que
/// `remettre_le_pic` remet à la mémoire du moment. Linux seulement : ailleurs
/// la colonne reste vide plutôt que de mentir.
fn pic_memoire() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let l = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let ko: f64 = l.split_whitespace().nth(1)?.parse().ok()?;
    Some(ko / 1024.0)
}

fn remettre_le_pic() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

fn monde(regions: &[(RegionPos, Vec<u8>)]) -> St {
    let src = MemorySource::new();
    for (pos, octets) in regions {
        src.put_region(SURFACE, Folder::Region, *pos, octets.clone());
    }
    Staging::new(src, MemorySource::new())
}

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

fn main() {
    let repeter: usize = std::env::args()
        .find_map(|a| a.strip_prefix("--repeat=").and_then(|n| n.parse().ok()))
        .unwrap_or(1)
        .max(1);
    let t = Terrain {
        sections: 8,
        ..Terrain::default()
    };
    let debut = Instant::now();
    let regions: Vec<(RegionPos, Vec<u8>)> = (0..N)
        .flat_map(|rz| (0..N).map(move |rx| (rx, rz)))
        .map(|(rx, rz)| (RegionPos { x: rx, z: rz }, region_en(&t, rx, rz)))
        .collect();
    eprintln!(
        "monde : {N} × {N} régions de terrain, {} sections de haut ({:.1} s)",
        t.sections,
        debut.elapsed().as_secs_f64()
    );

    // Un profil de sept sur dix, en travers du tracé — `(x, z)` est la case
    // du profil SUR le tracé, `le_long_de_x` dit s'il s'étend en x ou en z.
    let scenarios: [(&str, Directrice, (i32, i32), bool); 5] = [
        (
            "muraille carrée de 1 800",
            Directrice::Polyligne {
                points: vec![[100, 100], [1900, 100], [1900, 1900], [100, 1900]],
                fermee: true,
            },
            (1000, 100),
            false,
        ),
        (
            "muraille en diagonale de 1 800",
            Directrice::Polyligne {
                points: vec![[100, 100], [1900, 1900]],
                fermee: false,
            },
            (1000, 1000),
            true,
        ),
        (
            "tour ronde de rayon 500",
            Directrice::Cercle {
                centre: [1024, 1024],
                rayon: 500,
            },
            (1524, 1024),
            true,
        ),
        // Les tracés qui MONTENT, à la suite : les trois lignes d'avant
        // restent comparables d'une mesure à l'autre.
        (
            "colimaçon de rayon 40, 4 tours de 24",
            Directrice::Montante {
                base: Box::new(Directrice::Cercle {
                    centre: [1024, 1024],
                    rayon: 40,
                }),
                montee: Montee::Spirale {
                    pas: 24,
                    tours: 4,
                    depuis: 0,
                    horaire: true,
                },
            },
            (1064, 1024),
            true,
        ),
        (
            "rampe en diagonale de 1 800, 60 blocs de montée",
            Directrice::Montante {
                base: Box::new(Directrice::Polyligne {
                    points: vec![[100, 100], [1900, 1900]],
                    fermee: false,
                }),
                montee: Montee::Points(vec![0, 60]),
            },
            (1000, 1000),
            true,
        ),
    ];

    println!(
        "| scénario | temps (ms) | pointe (Mo) | chunks décodés | chunks écrits | blocs de la bande |"
    );
    println!("|---|---:|---:|---:|---:|---:|");
    for (nom, trace, (x, z), le_long_de_x) in scenarios {
        // Un tracé qui monte part du bas du terrain : ce qu'il monte doit
        // tenir dans les sections que le terrain porte (jusqu'à y = 63).
        let (y0, y1) = match trace {
            Directrice::Montante { .. } => (-60, -51),
            _ => (40, 49),
        };
        let sel = if le_long_de_x {
            boite((x - 3, y0, z), (x + 3, y1, z))
        } else {
            boite((x, y0, z - 3), (x, y1, z + 3))
        };
        let mut temps = Vec::new();
        let mut pointe = None;
        let mut compte = (0, 0, 0);
        for _ in 0..repeter {
            let st = monde(&regions);
            let mut i = Interner::new();
            let or = Plan::nouveau(Masque::Tout, Motif::Bloc(i.intern("minecraft:gold_block")));
            appliquer(&st, &SURFACE, Folder::Region, &sel, &or, &i).unwrap();
            let mut p = Params::new();
            p.poser("trace", Valeur::Directrice(trace.clone()));
            let travail = construire("suivre", &p, &mut i).unwrap();
            let o = Options {
                compter: true,
                ..Options::default()
            };
            remettre_le_pic();
            let base = pic_memoire();
            let debut = Instant::now();
            let cr = executer(&travail, &st, &SURFACE, Folder::Region, &sel, &mut i, &o);
            temps.push(debut.elapsed().as_secs_f64() * 1e3);
            pointe = pic_memoire().zip(base).map(|(p, b)| p - b);
            match cr {
                Ok(cr) => {
                    compte = (
                        cr.rapport.chunks_presents,
                        cr.rapport.patches.len(),
                        cr.rapport.blocs.unwrap_or(0),
                    )
                }
                Err(e) => {
                    println!("| {nom} | refusé : {e} | | | | |");
                    break;
                }
            }
        }
        println!(
            "| {nom} | {:.0} | {} | {} | {} | {} |",
            mediane(temps),
            pointe.map_or("—".into(), |m| format!("{m:.0}")),
            compte.0,
            compte.1,
            compte.2
        );
    }
}
