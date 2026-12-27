//! Ce que coûte une FIGURE de tracé, des plus petites aux plus grandes que
//! le générateur permette — l'aperçu la recalcule à chaque image tant que la
//! souris bouge, sans mémo : ce chiffre dit si ce choix tient.
//!
//! Pour chacune : le meilleur de sept passes, le nombre de sommets du
//! polygone (ce que le mur et la dalle reçoivent), et ses cases — la face
//! d'une dalle, ou, pour un arc, qui est OUVERT, le trait d'un mur d'une
//! case.

use std::hint::black_box;
use std::time::Instant;

use tf_ops::figure::{self, ANGLE_MAX, COTES_MAX, RAYON_MAX};
use tf_ops::trace::Refus;

/// Ce que la figure pose : la face d'une dalle, ou le trait d'un mur.
#[derive(Clone, Copy)]
enum Pose {
    Dalle,
    Trait,
}

fn mesure(nom: &str, f: impl Fn() -> Result<Vec<[i32; 2]>, Refus>) {
    mesure_posee(nom, Pose::Dalle, f);
}

fn mesure_posee(nom: &str, pose: Pose, f: impl Fn() -> Result<Vec<[i32; 2]>, Refus>) {
    let mut meilleur = f64::MAX;
    let mut points = Vec::new();
    for _ in 0..7 {
        let t = Instant::now();
        points = black_box(f()).expect("une figure dans ses bornes");
        meilleur = meilleur.min(t.elapsed().as_secs_f64() * 1e3);
    }
    let cases = match pose {
        Pose::Dalle => tf_ops::trace::dalle(&points, 0, 1),
        Pose::Trait => tf_ops::trace::mur(&points, false, 0, 1, 1),
    }
    .expect("ce qu'une figure pose")
    .cases();
    println!(
        "{nom:34} {meilleur:8.3} ms  {:>5} sommets  {cases:>8} cases",
        points.len()
    );
}

fn main() {
    let r = RAYON_MAX;
    let cote = 2 * r as i32;
    println!("— petites, comme une tour");
    mesure("cercle r = 8", || figure::cercle([0, 0], 8));
    mesure("ellipse 21 × 15", || figure::ellipse([0, 0], [20, 14]));
    mesure("polygone 8 côtés, r = 8", || {
        figure::polygone([0, 0], 8, 8, figure::pas_le_plus_proche(8, 0, 0))
    });
    println!("— les plus grandes permises ({} blocs de large)", cote + 1);
    mesure(&format!("cercle r = {r}"), || figure::cercle([0, 0], r));
    mesure("ellipse pleine boîte", || {
        figure::ellipse([0, 0], [cote, cote])
    });
    mesure("ellipse aplatie (3 rangées)", || {
        figure::ellipse([0, 0], [cote, 2])
    });
    mesure(&format!("polygone {COTES_MAX} côtés, r = {r}"), || {
        figure::polygone([0, 0], r, COTES_MAX, 1)
    });
    mesure(&format!("losange (4 côtés), r = {r}"), || {
        figure::polygone([0, 0], r, 4, 0)
    });
    mesure(&format!("triangle, r = {r}"), || {
        figure::polygone([0, 0], r, 3, figure::pas_le_plus_proche(3, 0, 0))
    });
    println!("— arcs (le trait d'un mur) et secteurs (une dalle), r = {r}");
    mesure_posee("arc de 180° vers le nord", Pose::Trait, || {
        figure::arc([0, 0], r, 6, 180)
    });
    mesure_posee("arc de 359° en diagonale", Pose::Trait, || {
        figure::arc([0, 0], r, 1, ANGLE_MAX)
    });
    mesure("secteur de 270° vers l'est", || {
        figure::secteur([0, 0], r, 0, 270)
    });
    mesure("secteur de 300° vers l'est", || {
        figure::secteur([0, 0], r, 0, 300)
    });
    mesure("secteur de 90° en diagonale", || {
        figure::secteur([0, 0], r, 1, 90)
    });
    mesure("secteur de 359° en diagonale", || {
        figure::secteur([0, 0], r, 1, ANGLE_MAX)
    });
}
