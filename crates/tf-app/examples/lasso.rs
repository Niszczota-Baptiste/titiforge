//! **Ce qu'un LASSO coûte**, sur un vrai bâtiment chargé.
//!
//! Le relevé tourne dans le fil de l'INTERFACE, au relâchement du bouton : il
//! ne lit que la scène déjà en mémoire, pas un octet de save, et ses budgets
//! (`RAYONS_MAX`, `EXAMENS_MAX`) le bornent. Ce que ces budgets donnent en
//! millisecondes ne se devine pas — ça dépend de ce que le contour couvre et
//! de la PORTÉE des rayons qui ne touchent rien. On le mesure donc, par le
//! même prédicat que la coque (`Monde::plein`), sur la fixture de BUILD : un
//! bâtiment décoré, là où un lasso sert.
//!
//! ```text
//! cargo run --release -p tf-app --example lasso
//! cargo run --release -p tf-app --example lasso -- --pack <assets>
//! ```
//!
//! Trois gestes, du petit au pire : une façade entourée de près, l'écran
//! entier vu en biais, l'écran entier en plan. La médiane de cinq, et les
//! COMPTES — rayons et cases — qui disent pourquoi.

use std::time::Instant;

#[path = "../tests/commun/mod.rs"]
mod commun;

use tf_app::lasso::{relever, Releve};
use tf_app::scene::Ouvert;
use tf_render::Camera;

const TAILLE: [u32; 2] = [1600, 900];
const ESSAIS: usize = 5;

fn carre(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Un contour de N points sur une ellipse : un geste à main levée a des
/// centaines de côtés, et c'est ce que le balayage par lignes paie.
fn ellipse(c: [f32; 2], r: [f32; 2], n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            [c[0] + r[0] * a.cos(), c[1] + r[1] * a.sin()]
        })
        .collect()
}

/// La médiane de `ESSAIS` relevés, et le dernier — pour ses comptes.
fn chronometrer(
    o: &Ouvert,
    cam: &Camera,
    contour: &[[f32; 2]],
    emprise: Option<tf_app::lasso::Emprise>,
) -> (f64, Releve) {
    let plein = o.monde.plein(false);
    let mut temps = Vec::with_capacity(ESSAIS);
    let mut dernier = Releve::default();
    for _ in 0..ESSAIS {
        let t = Instant::now();
        dernier = relever(contour, cam, TAILLE, 1, &plein, emprise);
        temps.push(t.elapsed().as_secs_f64() * 1e3);
    }
    temps.sort_by(|a, b| a.total_cmp(b));
    (temps[ESSAIS / 2], dernier)
}

fn mesurer(nom: &str, o: &Ouvert, cam: &Camera, contour: &[[f32; 2]]) {
    let t = Instant::now();
    let emprise = o.monde.emprise_pleine();
    let pour_l_emprise = t.elapsed().as_secs_f64() * 1e3;
    let (sans, lent) = chronometrer(o, cam, contour, None);
    let (avec, r) = chronometrer(o, cam, contour, emprise);
    // La règle du dépôt : la stratégie rapide rend ce que rend la lente.
    assert!(
        r.cases == lent.cases,
        "{nom} : l'emprise a changé le résultat"
    );
    println!(
        "  {nom:<24} {avec:>8.1} ms (sans emprise {sans:>8.1}, emprise {pour_l_emprise:.2}) \
         {:>8} rayons {:>8} cases  pas {:.2}{}{}",
        r.rayons,
        r.cases.len(),
        r.pas,
        if r.par_colonnes {
            "  (par colonnes)"
        } else {
            ""
        },
        if r.tronque { "  TRONQUÉ" } else { "" },
    );
}

fn main() {
    let mut a = std::env::args().skip(1);
    let mut pack = None;
    while let Some(x) = a.next() {
        if x == "--pack" {
            pack = a.next();
        }
    }
    let codex = commun::Jetable::neuf("lasso-codex");
    let pack = pack.unwrap_or_else(|| commun::codex(codex.chemin(), &[]));
    let monde = commun::Jetable::neuf("lasso-monde");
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
        "Fixture de BUILD, 16 × 16 chunks, {}–{} en y. Vue de {} × {} pixels.\n",
        min[1], max[1], TAILLE[0], TAILLE[1]
    );

    // 1. Une façade, de près : le geste le plus courant. L'œil est DEHORS —
    // le bâtiment couvre toute la fixture, et un œil dans un mur ne voit
    // qu'une case.
    let pres = Camera {
        oeil: [min[0] - 40.0, centre[1] + 6.0, centre[2]],
        cible: [min[0], centre[1], centre[2]],
        fov: 1.0,
        proche: 0.1,
        loin: 2000.0,
        ..Default::default()
    };
    mesurer(
        "façade, de près",
        &o,
        &pres,
        &ellipse([800.0, 450.0], [260.0, 180.0], 400),
    );

    // 2. L'écran entier, en survolant le build à 45°.
    let biais = Camera {
        oeil: [min[0] - 20.0, max[1] + 60.0, min[2] - 20.0],
        cible: centre,
        fov: 1.0,
        proche: 0.1,
        loin: 2000.0,
        ..Default::default()
    };
    mesurer(
        "écran entier, en biais",
        &o,
        &biais,
        &carre(0.0, 0.0, TAILLE[0] as f32, TAILLE[1] as f32),
    );

    // 3. L'écran entier, en plan : une colonne par bloc.
    let plan = Camera {
        oeil: [centre[0], max[1] + 10.0, centre[2]],
        cible: [centre[0], min[1], centre[2]],
        haut: [0.0, 0.0, -1.0],
        ortho: Some((max[2] - min[2]) * 0.5),
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    };
    mesurer(
        "écran entier, en plan",
        &o,
        &plan,
        &carre(0.0, 0.0, TAILLE[0] as f32, TAILLE[1] as f32),
    );
}
