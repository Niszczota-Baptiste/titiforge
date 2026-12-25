//! **Ce que les NOTES coûtent à chaque image**, sur un vrai bâtiment chargé.
//!
//! Le relevé tourne dans le fil de l'INTERFACE, à chaque image : pour chaque
//! note dans l'image, un rayon de l'œil à sa pointe (`pointe_cachee`), qui
//! lit la scène par le même prédicat que la visée (`Monde::solide`). Le pire
//! cas est borné — deux cents notes, chacune à la portée entière ; ce qu'il
//! vaut en millisecondes ne se devine pas, on le mesure.
//!
//! ```text
//! cargo run --release -p tf-app --example notes
//! cargo run --release -p tf-app --example notes -- --pack <assets>
//! ```
//!
//! Trois cas, du courant au pire : des notes sur une façade vue de près,
//! deux cents notes DANS le bâtiment vu de dehors, deux cents notes à la
//! portée entière sans rien devant elles. La médiane de cinq relevés, et le
//! COMPTE des cases lues, qui dit pourquoi.

use std::cell::Cell;
use std::time::Instant;

#[path = "../tests/commun/mod.rs"]
mod commun;

use tf_app::etat::Etat;
use tf_app::scene::Ouvert;
use tf_render::controles::Vue;
use tf_world::coords::BlockPos;
use tf_world::selection::Direction;

const ESSAIS: usize = 5;
const ASPECT: f32 = 16.0 / 9.0;
/// La portée de la visée dans la coque (`coque.rs`, `dessiner`).
const PORTEE: f32 = 256.0;

fn mesurer(nom: &str, e: &mut Etat, solide: &dyn Fn([i32; 3]) -> bool) {
    let modele = tf_render::Camera {
        fov: 1.0,
        proche: 0.1,
        loin: 2000.0,
        ..Default::default()
    };
    let lectures = Cell::new(0usize);
    let compter = |q: [i32; 3]| {
        lectures.set(lectures.get() + 1);
        solide(q)
    };
    let mut temps = Vec::with_capacity(ESSAIS);
    for _ in 0..ESSAIS {
        lectures.set(0);
        let cam = e.camera(&modele);
        let t = Instant::now();
        e.relever_vise(&cam, ASPECT, None, PORTEE, &compter);
        temps.push(t.elapsed().as_secs_f64() * 1e3);
    }
    temps.sort_by(f64::total_cmp);
    let cachees = e.reperes_de_notes.iter().filter(|r| r.cachee).count();
    println!(
        "  {nom:<36} {:>7.3} ms  {:>4} notes dans l'image, {:>4} cachées, {:>7} cases lues",
        temps[ESSAIS / 2],
        e.reperes_de_notes.len(),
        cachees,
        lectures.get()
    );
}

/// Deux cents notes sur une grille de 20 × 10 directions autour du regard
/// horizontal vers l'est, chacune à `distance` de l'œil : toutes dans
/// l'image de 16/9 au champ d'un radian.
fn en_eventail(e: &mut Etat, oeil: [f32; 3], distance: f32) {
    e.notes = Default::default();
    for i in 0..20 {
        for j in 0..10 {
            let a = -0.7 + 1.4 * i as f32 / 19.0;
            let b = -0.4 + 0.8 * j as f32 / 9.0;
            let p = [
                oeil[0] + distance * a.cos() * b.cos(),
                oeil[1] + distance * b.sin(),
                oeil[2] + distance * a.sin() * b.cos(),
            ];
            let c = BlockPos::new(
                p[0].floor() as i32,
                p[1].floor() as i32,
                p[2].floor() as i32,
            );
            e.notes
                .ajouter(c, Direction::MoinsX, [20, -20], "n")
                .expect("deux cents notes, le plafond");
        }
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let mut pack = None;
    while let Some(x) = a.next() {
        if x == "--pack" {
            pack = a.next();
        }
    }
    let codex = commun::Jetable::neuf("notes-codex");
    let pack = pack.unwrap_or_else(|| commun::codex(codex.chemin(), &[]));
    let monde = commun::Jetable::neuf("notes-monde");
    commun::semer_build(monde.chemin(), 16);
    let o = Ouvert::ouvrir(&pack, Some(monde.texte()), [0, 0, 15, 15]).expect("monde ouvert");
    let (min, max) = o
        .monde
        .bornes_d_ouverture()
        .expect("la fixture de build a du contenu");
    let centre = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    println!(
        "Fixture de BUILD, 16 × 16 chunks, {}–{} en y. Portée {PORTEE} blocs.\n",
        min[1], max[1]
    );
    let solide = o.monde.solide();
    let mut e = Etat::cadre(min, max, ASPECT);

    // 1. Une façade de près, trente notes dessus : le cas courant.
    let oeil = [min[0] - 40.0, centre[1] + 6.0, centre[2]];
    e.vue = Vue::nouvelle(oeil, 0.0, 0.0);
    e.notes = Default::default();
    for k in 0..30 {
        let c = BlockPos::new(
            min[0] as i32,
            centre[1] as i32 - 6 + (k / 6) * 3,
            centre[2] as i32 - 12 + (k % 6) * 5,
        );
        e.notes
            .ajouter(c, Direction::MoinsX, [20, -20], "n")
            .unwrap();
    }
    mesurer("façade de près, 30 notes", &mut e, &solide);

    // 2. Deux cents notes DANS le bâtiment, à cent blocs de l'œil resté
    // dehors : chaque rayon s'arrête au premier mur qu'il rencontre. Plus
    // loin que la portée, on ne lirait rien — et on ne mesurerait rien.
    e.vue = Vue::nouvelle(oeil, 0.0, 0.0);
    en_eventail(&mut e, oeil, 100.0);
    mesurer("200 notes dans le bâtiment", &mut e, &solide);

    // 3. Le pire : deux cents notes à la portée entière, au-dessus du
    // bâtiment, rien devant elles — chaque rayon court jusqu'à sa pointe.
    let haut = [centre[0] - 120.0, max[1] + 120.0, centre[2]];
    e.vue = Vue::nouvelle(haut, 0.0, 0.0);
    en_eventail(&mut e, haut, PORTEE - 2.0);
    mesurer("200 notes à la portée, ciel dégagé", &mut e, &solide);
}
