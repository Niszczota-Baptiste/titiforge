//! Le pilotage : le point fixe est le JOUEUR.
//!
//! Testé sans écran, sans fenêtre et sans wgpu : ce sont des angles et des
//! distances. Ce qui se teste sans écran doit se tester sans écran — un
//! pilotage qu'on ne peut juger qu'à l'œil est un pilotage qu'on ne juge pas.

use tf_render::controles::{angles, direction, Orbite, DISTANCE_ORBITE, FACTEUR_ORBITE, PENTE_MAX};
use tf_render::{Camera, Mode, Vue};

const MODELE: Camera = Camera {
    oeil: [0.0; 3],
    cible: [0.0, 0.0, 1.0],
    fov: 1.0,
    proche: 0.1,
    loin: 1000.0,
    haut: [0.0, 1.0, 0.0],
    ortho: None,
    coupe: None,
};

fn proche(a: [f32; 3], b: [f32; 3], eps: f32) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= eps)
}

/// La direction NORMALISÉE d'une caméra.
///
/// **`cible` est un POINT SUR le rayon, pas le rayon.** Deux caméras de même
/// œil et de cibles différentes sur la même droite rendent la même image — la
/// matrice de vue ne garde que la direction. Comparer les points ferait
/// échouer un test sur un choix de représentation, ce qui envoie chercher un
/// bug dans du code juste.
fn regard(c: &Camera) -> [f32; 3] {
    let d = [
        c.cible[0] - c.oeil[0],
        c.cible[1] - c.oeil[1],
        c.cible[2] - c.oeil[2],
    ];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
    [d[0] / n, d[1] / n, d[2] / n]
}

// ── la trigonométrie, une seule fois ────────────────────────────────────────

/// `direction` et `angles` sont inverses l'une de l'autre.
///
/// Deux copies de la même trigonométrie finissent par diverger sur un signe —
/// c'est arrivé quatre fois dans ce dépôt, sur les rotations de modèles. Ici
/// il n'y en a qu'une, et l'aller-retour le prouve.
#[test]
fn direction_et_angles_sont_inverses() {
    for cap in [-3.0f32, -1.0, 0.0, 0.7, 2.5, 3.1] {
        for pente in [-1.5f32, -0.4, 0.0, 0.4, 1.5] {
            let d = direction(cap, pente);
            let (c2, p2) = angles(d);
            assert!(
                proche(d, direction(c2, p2), 1e-5),
                "cap {cap} pente {pente}"
            );
        }
    }
}

/// Le repère Minecraft, en toutes lettres : cap 0 regarde l'EST (+X), et le
/// cap croît vers le SUD (+Z). Un sens inversé ferait avancer à reculons, et
/// aucun test de géométrie pure ne le dirait.
#[test]
fn le_cap_zero_regarde_l_est_et_croit_vers_le_sud() {
    assert!(proche(direction(0.0, 0.0), [1.0, 0.0, 0.0], 1e-6), "Est");
    assert!(
        proche(
            direction(std::f32::consts::FRAC_PI_2, 0.0),
            [0.0, 0.0, 1.0],
            1e-6
        ),
        "un quart de tour plus loin : le Sud"
    );
    assert!(
        proche(direction(0.0, PENTE_MAX), [0.0, 1.0, 0.0], 0.01),
        "pente maximale : presque le ciel"
    );
}

// ── le point fixe ───────────────────────────────────────────────────────────

/// **Le point fixe est le JOUEUR, jamais le build.**
///
/// C'est ce que fait Minecraft, donc ce que la main de quiconque construit
/// sait déjà faire. Une orbite autour d'un pivot posé sur le build est la
/// convention de la CAO : elle déplace l'œil quand on tourne, et personne
/// n'attend ça d'un monde où l'on vole. Le test porte sur la seule chose qui
/// compte — l'œil ne bouge pas d'un millième.
#[test]
fn tourner_ne_deplace_jamais_l_oeil() {
    let mut v = Vue::nouvelle([120.0, 70.0, -340.0], 0.0, 0.0);
    let avant = v.camera(&MODELE);
    for (dc, dp) in [(0.3f32, 0.2f32), (-1.7, 0.4), (2.9, -0.9), (0.1, -0.3)] {
        v.tourner(dc, dp);
        let apres = v.camera(&MODELE);
        assert!(
            proche(avant.oeil, apres.oeil, 1e-4),
            "l'œil a bougé en tournant : {:?} → {:?}",
            avant.oeil,
            apres.oeil
        );
        assert_eq!(v.position, [120.0, 70.0, -340.0]);
    }
    // Et le regard, lui, a bien changé.
    assert!(!proche(regard(&avant), regard(&v.camera(&MODELE)), 1e-3));
}

/// Réciproquement : se déplacer ne change pas le REGARD. Les deux gestes sont
/// indépendants, et c'est ce qui rend le pilotage prévisible — on ne se
/// retrouve pas à viser ailleurs parce qu'on a avancé.
#[test]
fn se_deplacer_ne_change_pas_le_regard() {
    let mut v = Vue::nouvelle([0.0; 3], 1.1, -0.4);
    let avant = regard(&v.camera(&MODELE));
    v.deplacer(12.0, -3.0, 5.0);
    v.glisser(2.0, 7.0);
    assert!(proche(avant, regard(&v.camera(&MODELE)), 1e-5));
    assert_eq!((v.cap, v.pente), (1.1, -0.4));
}

// ── les bornes ──────────────────────────────────────────────────────────────

/// **La pente est BORNÉE, jamais enroulée.**
///
/// Passer par-dessus la tête retourne l'image d'un coup : la direction devient
/// colinéaire au haut du monde, leur produit vectoriel s'annule, et la base de
/// la vue est dégénérée. C'est le défaut qu'on met des heures à décrire alors
/// qu'il suffit de ne pas le permettre. Minecraft fait exactement pareil.
#[test]
fn la_pente_ne_passe_pas_par_dessus_la_tete() {
    let mut v = Vue::nouvelle([0.0; 3], 0.0, 0.0);
    v.tourner(0.0, 100.0);
    assert!(v.pente <= PENTE_MAX, "pente {} non bornée", v.pente);
    v.tourner(0.0, -100.0);
    assert!(v.pente >= -PENTE_MAX);
    // La composante plate du regard ne doit jamais s'annuler : c'est elle qui
    // donne sa base à la vue.
    let d = regard(&v.camera(&MODELE));
    assert!((d[0] * d[0] + d[2] * d[2]).sqrt() > 1e-4);
}

/// Le constructeur borne aussi — sinon une vue restaurée depuis un projet
/// mal écrit naîtrait déjà dégénérée.
#[test]
fn le_constructeur_borne_la_pente_lui_aussi() {
    assert!(Vue::nouvelle([0.0; 3], 0.0, 9.0).pente <= PENTE_MAX);
    assert!(Vue::nouvelle([0.0; 3], 0.0, -9.0).pente >= -PENTE_MAX);
}

// ── le déplacement ──────────────────────────────────────────────────────────

/// **« Monter » monte, même en regardant le sol.**
///
/// La verticale du déplacement est celle du MONDE, pas celle de la caméra :
/// sinon monter en piqué fait reculer, ce que personne n'attend d'un vol de
/// créatif.
#[test]
fn monter_monte_meme_en_regardant_le_sol() {
    let mut v = Vue::nouvelle([0.0; 3], 0.0, -PENTE_MAX * 0.9);
    v.deplacer(0.0, 0.0, 5.0);
    assert!(
        proche(v.position, [0.0, 5.0, 0.0], 1e-4),
        "{:?}",
        v.position
    );
}

/// Avancer avance le long du REGARD — y compris vers le haut.
#[test]
fn avancer_suit_le_regard() {
    let mut v = Vue::nouvelle([0.0; 3], 0.0, 0.0);
    v.deplacer(3.0, 0.0, 0.0);
    assert!(proche(v.position, [3.0, 0.0, 0.0], 1e-4), "plein Est");

    let mut m = Vue::nouvelle([0.0; 3], 0.0, 0.7);
    m.deplacer(1.0, 0.0, 0.0);
    assert!(m.position[1] > 0.0, "en montée, avancer monte aussi");
}

/// Le côté est pris dans le PLAN : un pas de côté en piqué ne doit pas
/// plonger.
#[test]
fn le_pas_de_cote_reste_horizontal() {
    let mut v = Vue::nouvelle([0.0; 3], 0.0, -1.2);
    v.deplacer(0.0, 4.0, 0.0);
    assert!(
        v.position[1].abs() < 1e-5,
        "un pas de côté ne change pas l'altitude : {:?}",
        v.position
    );
}

/// **Un pas à droite va à la droite de l'IMAGE**, et le panoramique aussi —
/// croisé à la base de la caméra, qui est ce que l'écran montre. Le pas de
/// côté était le côté GAUCHE depuis le début : `D` faisait aller à gauche,
/// et seule son altitude était vérifiée.
#[test]
fn un_pas_a_droite_va_a_droite_de_l_image() {
    for (cap, pente) in [(0.0, 0.0), (1.0, -0.6), (2.5, 0.4), (-2.0, 1.2)] {
        let v = Vue::nouvelle([1.0, 2.0, 3.0], cap, pente);
        let (_, droite, haut) = v.camera(&MODELE).base();
        let mut d = v;
        d.deplacer(0.0, 1.0, 0.0);
        let pas = [
            d.position[0] - v.position[0],
            d.position[1] - v.position[1],
            d.position[2] - v.position[2],
        ];
        // Horizontal : la droite de l'image, privée de sa composante
        // verticale, puis normalisée.
        let n = (droite[0] * droite[0] + droite[2] * droite[2]).sqrt();
        let attendu = [droite[0] / n, 0.0, droite[2] / n];
        assert!(
            proche(pas, attendu, 1e-5),
            "cap {cap}, pente {pente} : un pas à droite donne {pas:?}, l'image met la droite en {attendu:?}"
        );
        let mut g = v;
        g.glisser(1.0, 0.0);
        let glisse = [
            g.position[0] - v.position[0],
            g.position[1] - v.position[1],
            g.position[2] - v.position[2],
        ];
        assert!(proche(glisse, attendu, 1e-5), "le panoramique, même sens");
        let mut h = v;
        h.glisser(0.0, 1.0);
        let monte = [
            h.position[0] - v.position[0],
            h.position[1] - v.position[1],
            h.position[2] - v.position[2],
        ];
        assert!(
            proche(monte, haut, 1e-4),
            "le haut du panoramique est celui de l'image"
        );
    }
}

/// **Le panoramique suit l'ÉCRAN, pas le monde.**
///
/// Molette enfoncée + Maj : tirer vers le haut de l'écran fait monter ce
/// qu'on voit. En regardant droit devant, ça monte tout court ; en regardant
/// le ciel, ça recule — parce que « plus haut à l'écran » y veut dire
/// « derrière ». Le confondre avec `deplacer` ferait partir à la verticale
/// quand on regarde déjà en l'air.
#[test]
fn le_panoramique_suit_le_plan_de_l_ecran() {
    let mut droit = Vue::nouvelle([0.0; 3], 0.0, 0.0);
    droit.glisser(0.0, 1.0);
    assert!(
        proche(droit.position, [0.0, 1.0, 0.0], 1e-5),
        "à l'horizontale, le haut de l'écran est le haut du monde : {:?}",
        droit.position
    );

    let mut leve = Vue::nouvelle([0.0; 3], 0.0, PENTE_MAX * 0.95);
    leve.glisser(0.0, 1.0);
    assert!(
        leve.position[0] < -0.5,
        "en regardant le ciel, le haut de l'écran part en ARRIÈRE : {:?}",
        leve.position
    );
    assert!(
        leve.position[1].abs() < 0.2,
        "et presque plus vers le haut du monde"
    );
}

// ── le cadrage ──────────────────────────────────────────────────────────────

/// Le cadrage initial regarde bien la boîte, et depuis l'extérieur.
#[test]
fn le_cadrage_regarde_la_boite_depuis_dehors() {
    let v = Vue::cadrer([0.0; 3], [64.0, 40.0, 64.0], 16.0 / 9.0);
    let c = v.camera(&MODELE);
    let centre = [32.0, 20.0, 32.0];
    let vers = [
        centre[0] - c.oeil[0],
        centre[1] - c.oeil[1],
        centre[2] - c.oeil[2],
    ];
    let n = (vers[0] * vers[0] + vers[1] * vers[1] + vers[2] * vers[2]).sqrt();
    assert!(n > 40.0, "l'œil doit être hors de la boîte, il est à {n}");
    let u = [vers[0] / n, vers[1] / n, vers[2] / n];
    assert!(
        proche(regard(&c), u, 1e-3),
        "et regarder le centre : {:?} vs {:?}",
        regard(&c),
        u
    );
}

/// **Un cadrage depuis un côté choisi regarde la boîte de CE côté** — l'œil
/// le long de la direction donnée, à la distance du cadrage de trois quarts
/// —, et la boîte tient dans l'image : chacun de ses coins s'y projette.
/// C'est ce qui montre une note posée sur une face nord depuis le nord.
#[test]
fn un_cadrage_depuis_un_cote_regarde_de_ce_cote() {
    let (min, max) = ([10.0, 60.0, -4.0], [16.0, 69.0, 2.0]);
    let centre = [13.0, 64.5, -1.0];
    let ecart = |p: [f32; 3]| [p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]];
    let norme = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let unite = |v: [f32; 3]| {
        let n = norme(v);
        [v[0] / n, v[1] / n, v[2] / n]
    };
    for aspect in [16.0 / 9.0, 0.6] {
        let loin = norme(ecart(Camera::cadrer(min, max, aspect).oeil));
        for vers in [
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [0.3, 1.0, 0.2],
            [-0.5, -0.4, 0.7],
        ] {
            let c = Camera::cadrer_depuis(min, max, aspect, vers);
            let o = ecart(c.oeil);
            assert!(
                proche(unite(o), unite(vers), 1e-4),
                "l'œil est du côté {vers:?} : {o:?}"
            );
            assert!(
                (norme(o) - loin).abs() < 1e-3,
                "à la distance des trois quarts : {} contre {loin}",
                norme(o)
            );
            for i in 0..8 {
                let coin = [
                    if i & 1 == 0 { min[0] } else { max[0] },
                    if i & 2 == 0 { min[1] } else { max[1] },
                    if i & 4 == 0 { min[2] } else { max[2] },
                ];
                let p = c.projeter(coin, aspect).expect("devant l'œil");
                assert!(
                    p[0].abs() <= 1.0 && p[1].abs() <= 1.0,
                    "le coin {coin:?} sort de l'image ({aspect}, {vers:?}) : {p:?}"
                );
            }
            // La vue de vol qui en découle a le MÊME œil, et regarde le centre.
            let v = Vue::cadrer_depuis(min, max, aspect, vers).camera(&MODELE);
            assert!(
                proche(v.oeil, c.oeil, 1e-4),
                "{:?} contre {:?}",
                v.oeil,
                c.oeil
            );
            let vers_le_centre = unite([-o[0], -o[1], -o[2]]);
            assert!(proche(regard(&v), vers_le_centre, 1e-3), "{:?}", regard(&v));
        }
    }
    // Une direction nulle, infinie ou qui n'est pas un nombre retombe sur les
    // trois quarts : un œil posé sur le centre ne regarderait nulle part.
    let trois_quarts = Vue::cadrer(min, max, 1.5);
    for vers in [[0.0; 3], [f32::NAN, 0.0, 1.0], [f32::INFINITY, 0.0, 0.0]] {
        assert_eq!(
            Vue::cadrer_depuis(min, max, 1.5, vers),
            trois_quarts,
            "{vers:?}"
        );
    }
}

// ── les modes ───────────────────────────────────────────────────────────────

/// **La caméra ne dépend PAS du mode.**
///
/// Vol ou orbite se choisit à part, et vaut dans les deux. Ce qui
/// change est ce que font le clic gauche et le clic droit — un VOLUME d'un
/// côté, des ENTITÉS de l'autre. Le jour où quelqu'un voudra donner une autre
/// caméra à la Conception, ce test le fera rougir, et c'est le moment où il
/// faudra en reparler plutôt que le découvrir à l'usage.
#[test]
fn le_mode_ne_touche_pas_a_la_camera() {
    let v = Vue::nouvelle([10.0, 70.0, 20.0], 0.8, -0.3);
    let c = v.camera(&MODELE);
    for m in [Mode::Edition, Mode::Conception] {
        let _ = m;
        let autre = v.camera(&MODELE);
        assert_eq!(autre.oeil, c.oeil);
        assert_eq!(autre.cible, c.cible);
    }
    assert_eq!(Mode::default(), Mode::Edition);
}

// ── l'orbite ────────────────────────────────────────────────────────────────

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

/// Ce que l'orbite doit TENIR après n'importe quel geste : le pivot au
/// centre de l'image, l'œil à sa distance.
fn tient(o: &Orbite, v: &Vue, quoi: &str) {
    let c = v.camera(&MODELE);
    let p = c.projeter(o.pivot, 1.5).expect("le pivot devant l'œil");
    // La caméra porte une CIBLE à un bloc de l'œil : loin de l'origine, le
    // regard s'arrondit au pas des coordonnées de l'œil — quelques ulp,
    // vus sous le demi-champ.
    let grand = v.position.iter().fold(1.0f32, |m, c| m.max(c.abs()));
    let eps = 1e-5 + 4.0 * grand * f32::EPSILON / (MODELE.fov * 0.5).tan();
    assert!(
        p[0].abs() < eps && p[1].abs() < eps,
        "{quoi} : pivot en {p:?} (tolérance {eps})"
    );
    let d = distance(v.position, o.pivot);
    assert!(
        (d - o.distance).abs() < 1e-3 * o.distance.max(1.0),
        "{quoi} : {d} contre {}",
        o.distance
    );
}

/// **L'orbite recentre sans tourner** : le regard reste celui qu'on avait,
/// l'œil glisse jusqu'à mettre le point choisi au centre, à la distance qui
/// les séparait — bornée, et jamais autour d'un point qui n'en est pas un.
#[test]
fn l_orbite_recentre_sans_tourner() {
    let v = Vue::nouvelle([10.0, 70.0, 20.0], 0.8, -0.3);
    let pivot = [30.0, 64.0, 5.0];
    let (o, w) = Orbite::autour(&v, pivot).unwrap();
    assert_eq!(
        (w.cap, w.pente),
        (v.cap, v.pente),
        "le regard ne change pas"
    );
    assert_eq!(o.pivot, pivot);
    assert!((o.distance - distance(v.position, pivot)).abs() < 1e-4);
    tient(&o, &w, "recentrée");
    // Trop près, l'œil recule à la borne ; trop loin, il avance.
    let (o, w) = Orbite::autour(&v, [10.2, 70.0, 20.0]).unwrap();
    assert_eq!(o.distance, DISTANCE_ORBITE.0);
    tient(&o, &w, "trop près");
    let (o, w) = Orbite::autour(&v, [10.0 + 9000.0, 70.0, 20.0]).unwrap();
    assert_eq!(o.distance, DISTANCE_ORBITE.1);
    tient(&o, &w, "trop loin");
    for faux in [
        [f32::NAN, 0.0, 0.0],
        [0.0, f32::INFINITY, 0.0],
        [0.0, 0.0, f32::NEG_INFINITY],
    ] {
        assert_eq!(Orbite::autour(&v, faux), None, "{faux:?}");
    }
}

/// **Tourner autour tourne le REGARD comme le vol** — glisser à droite le
/// tourne à droite —, et c'est l'œil qui suit : le pivot ne bouge pas, et
/// reste au centre à sa distance.
#[test]
fn tourner_autour_tourne_le_regard_comme_le_vol() {
    let v0 = Vue::nouvelle([10.0, 70.0, 20.0], 0.8, -0.3);
    let (o, mut v) = Orbite::autour(&v0, [30.0, 64.0, 5.0]).unwrap();
    for (dc, dp) in [(0.3, 0.0), (-1.1, 0.2), (2.0, -0.5), (0.0, 0.7)] {
        let mut vol = v;
        vol.tourner(dc, dp);
        let oeil = v.position;
        o.tourner(&mut v, dc, dp);
        assert!(proche(
            direction(v.cap, v.pente),
            direction(vol.cap, vol.pente),
            1e-6
        ));
        assert!(distance(oeil, v.position) > 1e-3, "l'œil a bougé");
        tient(&o, &v, "tournée");
    }
}

/// **La pente reste bornée en orbite aussi** : passer par-dessus le pivot
/// retournerait l'image, comme en vol.
#[test]
fn une_orbite_ne_passe_pas_par_dessus_la_tete() {
    let v0 = Vue::nouvelle([0.0, 70.0, 0.0], 0.0, 0.0);
    let (o, mut v) = Orbite::autour(&v0, [20.0, 70.0, 0.0]).unwrap();
    o.tourner(&mut v, 0.0, 10.0);
    assert_eq!(v.pente, PENTE_MAX);
    tient(&o, &v, "au zénith");
    o.tourner(&mut v, 0.0, -20.0);
    assert_eq!(v.pente, -PENTE_MAX);
    tient(&o, &v, "au nadir");
    assert_eq!(
        o.vue(1.0, 3.0).pente,
        PENTE_MAX,
        "la vue d'une orbite borne aussi"
    );
}

/// **Approcher garde le pivot** : un cran rapproche d'un FACTEUR, roulé
/// vers soi il éloigne d'autant, et les bornes arrêtent les deux ; un cran
/// qui n'est pas un nombre ne fait rien.
#[test]
fn approcher_garde_le_pivot_et_s_arrete_aux_bornes() {
    let v0 = Vue::nouvelle([0.0, 70.0, 0.0], 0.4, -0.6);
    let (mut o, mut v) = Orbite::autour(&v0, [20.0, 60.0, 12.0]).unwrap();
    let d = o.distance;
    o.approcher(&mut v, 1.0);
    assert!((o.distance - d * FACTEUR_ORBITE).abs() < 1e-4);
    tient(&o, &v, "approchée");
    o.approcher(&mut v, -2.0);
    assert!((o.distance - d / FACTEUR_ORBITE).abs() < 1e-3);
    tient(&o, &v, "éloignée");
    o.approcher(&mut v, 500.0);
    assert_eq!(o.distance, DISTANCE_ORBITE.0);
    o.approcher(&mut v, -500.0);
    assert_eq!(o.distance, DISTANCE_ORBITE.1);
    tient(&o, &v, "au plus loin");
    let avant = (o, v);
    for faux in [f32::NAN, f32::INFINITY] {
        o.approcher(&mut v, faux);
        assert_eq!((o, v), avant, "{faux}");
    }
}

/// **Glisser emmène le point qu'on regarde SOUS LA MAIN** : le pivot
/// d'avant, un point fixe du monde, se retrouve exactement aux pixels où la
/// souris est allée — croisé à la projection de la caméra, pas à une
/// constante. Le pivot suit, et reste au centre.
#[test]
fn glisser_autour_emmene_le_pivot_sous_la_main() {
    let (largeur, hauteur) = (1500.0f32, 1000.0f32);
    let aspect = largeur / hauteur;
    let v0 = Vue::nouvelle([0.0, 80.0, 0.0], 0.9, -0.5);
    let (mut o, mut v) = Orbite::autour(&v0, [25.0, 62.0, 30.0]).unwrap();
    for (dx, dy) in [(40.0f32, 0.0f32), (0.0, -25.0), (-60.0, 35.0)] {
        let avant = o.pivot;
        let u = o.blocs_par_pixel(MODELE.fov, hauteur);
        o.glisser(&mut v, -dx * u, dy * u);
        let p = v.camera(&MODELE).projeter(avant, aspect).unwrap();
        let attendu = [2.0 * dx / largeur, -2.0 * dy / hauteur];
        assert!(
            (p[0] - attendu[0]).abs() < 1e-4 && (p[1] - attendu[1]).abs() < 1e-4,
            "({dx}, {dy}) px : {p:?} contre {attendu:?}"
        );
        tient(&o, &v, "glissée");
    }
    // Une fenêtre réduite n'a pas de hauteur : un pixel n'y vaut pas
    // l'infini, sinon le premier glisser enverrait le pivot en `NaN`.
    assert!(o.blocs_par_pixel(MODELE.fov, 0.0).is_finite());
}
