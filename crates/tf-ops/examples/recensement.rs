//! Ce que coûte une NOMENCLATURE, et pourquoi elle se compte par SECTION.
//!
//! La voie évidente serait de copier la sélection dans un presse-papiers,
//! puis de compter ses cases : c'est ce que fait la nomenclature du
//! presse-papiers, et c'est juste. Mais elle paie une case par bloc — et une
//! mémoire de quatre octets par case — là où le relevé par section paie une
//! case par ENTRÉE de palette pour une section d'un seul bloc, un
//! histogramme pour une section entière, et seulement la bordure case par
//! case. Les trois scénarios disent chacun ce qu'ils font travailler :
//! alignée (aucune bordure), décalée d'un bloc (toutes les sections du bord
//! en bordure), une sphère (la forme décide par section avant de décider par
//! case). Les deux voies sont CROISÉES : mêmes états, mêmes comptes, au bloc
//! près — sans quoi le chiffre ne vaudrait rien.
//!
//! ```text
//! cargo run --release -p tf-ops --example recensement
//! cargo run --release -p tf-ops --example recensement -- --repeat=9
//! ```

use std::time::Instant;

use tf_anvil::Interner;
use tf_bench::{region, Terrain};
use tf_ops::edition::copier_dans;
use tf_ops::recensement::{recenser, Recensement};
use tf_ops::Forme;
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;

fn mediane(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Les états d'un recensement, rangés : l'ordre du relevé n'a pas de sens.
fn ranges(r: &Recensement) -> Vec<(String, u64)> {
    let mut v = r.etats.clone();
    v.sort();
    v
}

fn main() {
    let repeter: usize = std::env::args()
        .find_map(|a| a.strip_prefix("--repeat=").and_then(|n| n.parse().ok()))
        .unwrap_or(5)
        .max(1);
    let t = Terrain::petite();
    let src = MemorySource::new();
    src.put_region(
        SURFACE,
        Folder::Region,
        RegionPos { x: 0, z: 0 },
        region(&t),
    );
    let staging = Staging::new(src, MemorySource::new());
    let cote = t.side as i32 * 16;
    let haut = -64 + t.sections as i32 * 16 - 1;
    let boite = |a: i32| {
        BBox::new(
            BlockPos {
                x: a,
                y: -64 + a,
                z: a,
            },
            BlockPos {
                x: cote - 1 - a,
                y: haut - a,
                z: cote - 1 - a,
            },
        )
    };
    let entiere = boite(0);
    let centre = [cote / 2, (-64 + haut) / 2, cote / 2];
    let scenarios = [
        ("alignée", entiere, Forme::Boite),
        ("décalée d'un bloc", boite(1), Forme::Boite),
        ("sphère de rayon 90", entiere, Forme::sphere(centre, 90.0)),
    ];
    println!(
        "terrain : {} × {} chunks, {} sections — médiane de {repeter}\n",
        t.side, t.side, t.sections
    );
    println!(
        "{:20} {:>11} {:>9} {:>9}   {:>14}   {:>9}  {:>6}",
        "", "cases", "relevé", "copie", "sections", "mémoire", "×"
    );
    for (nom, sel, forme) in scenarios {
        let mut interner = Interner::new();
        let mut releve = None;
        let mut temps = Vec::new();
        for _ in 0..repeter {
            let t0 = Instant::now();
            let r = recenser(&staging, &SURFACE, &sel, &forme, &mut interner).expect("relevé");
            temps.push(t0.elapsed().as_secs_f64() * 1e3);
            releve = Some(r);
        }
        let r = releve.expect("au moins une mesure");
        let mut copie = None;
        let mut temps_copie = Vec::new();
        let mut octets = 0;
        for _ in 0..repeter {
            let t0 = Instant::now();
            let p = copier_dans(
                &staging,
                &SURFACE,
                Folder::Region,
                &sel,
                &forme,
                &mut interner,
            )
            .expect("copie");
            // Hors de la forme, l'extrait porte de l'air que personne n'a
            // pris : il ne se compte pas, comme dans la coque.
            let [sx, sy, sz] = p.taille.map(|n| n as i32);
            let dedans = (0..sy).flat_map(|y| {
                (0..sz).flat_map(move |z| {
                    (0..sx).map(move |x| (sel.min.x + x, sel.min.y + y, sel.min.z + z))
                })
            });
            let cases = p
                .blocs
                .iter()
                .zip(dedans)
                .filter(|(_, (x, y, z))| forme.contient(*x, *y, *z))
                .map(|(&id, _)| id);
            let c = Recensement::des_cases(cases, &interner);
            temps_copie.push(t0.elapsed().as_secs_f64() * 1e3);
            octets = p.blocs.len() * std::mem::size_of_val(&p.blocs[0]);
            copie = Some(c);
        }
        let c = copie.expect("au moins une mesure");
        assert_eq!(
            ranges(&r),
            ranges(&c),
            "{nom} : le relevé et la copie ne comptent pas la même chose"
        );
        let (m, mc) = (mediane(temps), mediane(temps_copie));
        let [h, e, b] = r.sections;
        println!(
            "{nom:20} {:>11} {:>7.1}ms {:>7.1}ms   {h:>4}·{e:>4}·{b:>4}   {:>7.1}Mo  {:>6.1}",
            r.cases(),
            m,
            mc,
            octets as f64 / 1e6,
            mc / m
        );
    }
    println!(
        "\nsections : d'un seul bloc · entières · en bordure. « mémoire » : ce que la \
         copie tient d'un coup ;\nle relevé ne tient qu'une section. Les deux voies rendent \
         les MÊMES états, au bloc près."
    );
}
