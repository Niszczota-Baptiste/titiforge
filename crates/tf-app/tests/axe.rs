//! **Les opérations autour d'un axe, vues** : réseau, révolution, torsion.
//!
//! L'aperçu se lit par le catalogue (`Etat::apercu_axe`) et se dessine avec
//! les coins du MOTEUR (`Axe::coins`). Ces tests le croisent à ce qu'il doit
//! VOULOIR DIRE, calculé ici sans lui : la boîte d'une copie tournée d'un
//! quart de tour, case par case en entiers ; le sens d'un angle positif, par
//! `Transfo::Rot90` — celui des rotations du moteur ; et les rayons du
//! profil, à la main.

use std::collections::BTreeSet;

use tf_app::etat::Etat;
use tf_app::scene::apercu_autour_d_un_axe;
use tf_ops::catalogue::Valeur;
use tf_world::coords::BlockPos;

fn segments_de(l: &tf_render::Lignes) -> Vec<([f32; 3], [f32; 3])> {
    l.sommets
        .chunks(2)
        .map(|s| (s[0].position, s[1].position))
        .collect()
}

/// Les sommets de couleur `couleur`.
fn de_couleur(l: &tf_render::Lignes, couleur: u32) -> Vec<[f32; 3]> {
    l.sommets
        .iter()
        .filter(|s| s.couleur == couleur)
        .map(|s| s.position)
        .collect()
}

fn atelier(op: &str, sel: ([i32; 3], [i32; 3]), params: &[(&str, Valeur)]) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    assert!(e.atelier.choisir(op));
    for (k, v) in params {
        e.atelier.params.poser(k, v.clone());
    }
    let ([a, b, c], [x, y, z]) = sel;
    e.selection.poser_coin1(BlockPos::new(a, b, c));
    e.selection.poser_coin2(BlockPos::new(x, y, z));
    e
}

/// Où va la case `(x, z)` sous `q` quarts de tour autour de la colonne
/// `(ax, az)` — en entiers, sans le moteur : un quart envoie l'est au sud.
fn quart(q: u32, (x, z): (i32, i32), (ax, az): (i32, i32)) -> (i32, i32) {
    let (mut dx, mut dz) = (x - ax, z - az);
    for _ in 0..q {
        (dx, dz) = (-dz, dx);
    }
    (ax + dx, az + dz)
}

/// La boîte des cases `min..=max` tournées de `q` quarts autour de la colonne
/// `axe` : `(x0, x1, z0, z1)`, bords des cases compris — en entiers.
fn boite_tournee(q: u32, min: [i32; 3], max: [i32; 3], axe: (i32, i32)) -> [f32; 4] {
    let mut cases = Vec::new();
    for x in min[0]..=max[0] {
        for z in min[2]..=max[2] {
            cases.push(quart(q, (x, z), axe));
        }
    }
    let bas = |f: fn(&(i32, i32)) -> i32| cases.iter().map(f).min().unwrap() as f32;
    let haut = |f: fn(&(i32, i32)) -> i32| cases.iter().map(f).max().unwrap() as f32 + 1.0;
    [bas(|c| c.0), haut(|c| c.0), bas(|c| c.1), haut(|c| c.1)]
}

/// Les douze traits sont EXACTEMENT les douze arêtes de la boîte
/// `[x0, x1, z0, z1]` × `y0..y1` : quatre en bas, quatre en haut, quatre
/// debout — chacune une fois, d'un coin à son voisin.
fn est_la_boite(copie: &[([f32; 3], [f32; 3])], [x0, x1, z0, z1]: [f32; 4], (y0, y1): (f32, f32)) {
    // `+ 0.0` ramène un −0 à +0 : la clé compare des bits.
    let cle = |p: [f32; 3]| p.map(|v| (v + 0.0).to_bits());
    let arete = |a: [f32; 3], b: [f32; 3]| {
        let (a, b) = (cle(a), cle(b));
        if a <= b {
            (a, b)
        } else {
            (b, a)
        }
    };
    let coins = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)];
    let mut voulues = BTreeSet::new();
    for k in 0..4 {
        let ((ax, az), (bx, bz)) = (coins[k], coins[(k + 1) % 4]);
        for y in [y0, y1] {
            voulues.insert(arete([ax, y, az], [bx, y, bz]));
        }
        voulues.insert(arete([ax, y0, az], [ax, y1, az]));
    }
    assert_eq!(copie.len(), 12, "douze traits");
    let vues: BTreeSet<_> = copie.iter().map(|&(a, b)| arete(a, b)).collect();
    assert_eq!(vues, voulues, "les arêtes de [{x0}, {x1}] × [{z0}, {z1}]");
}

/// Le sens d'un angle positif est celui de `Rot90` : l'image de l'est.
#[test]
fn un_quart_envoie_l_est_au_sud_comme_rot90() {
    let p = tf_blocks::Transfo::Rot90.position([1, 0, 0], [0, 0, 0]);
    assert_eq!((p[0], p[2]), quart(1, (1, 0), (0, 0)));
}

/// **Rien sans les trois** : une autre opération, ou pas de sélection.
#[test]
fn l_apercu_attend_son_operation_et_une_selection() {
    let mut e = atelier("poser", ([0, 0, 0], [3, 1, 1]), &[]);
    assert!(e.apercu_axe().is_none());
    assert!(apercu_autour_d_un_axe(&e).sommets.is_empty());
    for op in ["reseau", "revolution", "torsion"] {
        assert!(e.atelier.choisir(op));
        assert!(e.apercu_axe().is_some(), "{op}");
        assert!(!apercu_autour_d_un_axe(&e).sommets.is_empty(), "{op}");
    }
    // Une opération COMPOSÉE qui ne tourne pas autour d'un axe : construite
    // sans faute, elle n'a pas d'aperçu ici.
    assert!(e.atelier.choisir("deplacer"));
    let t = tf_ops::catalogue::construire(
        "deplacer",
        &e.atelier.params,
        &mut tf_anvil::Interner::new(),
    );
    assert!(matches!(t, Ok(tf_ops::catalogue::Travail::Composee(_))));
    assert!(e.apercu_axe().is_none());
    assert!(e.atelier.choisir("reseau"));
    e.selection.vider();
    assert!(e.apercu_axe().is_none());
    assert!(apercu_autour_d_un_axe(&e).sommets.is_empty());
}

/// **Le réseau** : l'axe sur la hauteur de la sélection, puis la boîte de
/// chaque copie — l'original exclu, il est déjà encadré. À chaque quart de
/// tour, la boîte est EXACTEMENT celle des cases tournées une à une.
#[test]
fn chaque_copie_du_reseau_a_sa_boite_tournee() {
    let (min, max) = ([0, 5, 0], [3, 6, 1]);
    let e = atelier(
        "reseau",
        (min, max),
        &[
            ("axe", Valeur::Vecteur([10, 0, 0])),
            ("nombre", Valeur::Entier(4)),
            ("angle", Valeur::Entier(360)),
        ],
    );
    let l = apercu_autour_d_un_axe(&e);
    let v = segments_de(&l);
    assert_eq!(
        v[0],
        ([10.5, 5.0, 0.5], [10.5, 7.0, 0.5]),
        "l'axe, au milieu de sa colonne"
    );
    // Trois copies, douze arêtes chacune.
    assert_eq!(v.len(), 1 + 3 * 12);
    for (q, copie) in (1..=3).zip(v[1..].chunks(12)) {
        est_la_boite(copie, boite_tournee(q, min, max, (10, 0)), (5.0, 7.0));
    }
}

/// **Moins d'un tour pose la dernière copie AU BOUT de l'angle**, et un
/// angle quelconque tourne les coins de la sélection comme la trigonométrie
/// le dit — à la virgule fixe du moteur près.
#[test]
fn un_reseau_de_moins_d_un_tour_finit_au_bout_de_son_angle() {
    let e = atelier(
        "reseau",
        ([0, 0, 0], [3, 0, 1]),
        &[
            ("axe", Valeur::Vecteur([10, 0, 0])),
            ("nombre", Valeur::Entier(3)),
            ("angle", Valeur::Entier(90)),
        ],
    );
    let v = segments_de(&apercu_autour_d_un_axe(&e));
    assert_eq!(v.len(), 1 + 2 * 12, "deux copies : 45° et 90°");
    // Le premier coin de la sélection, (0, 0), vu de l'axe (10,5 ; 0,5).
    let (rx, rz) = (-10.5f64, -0.5f64);
    for (k, copie) in v[1..].chunks(12).enumerate() {
        let t = (45.0 * (k + 1) as f64).to_radians();
        let attendu = [
            (10.5 + rx * t.cos() - rz * t.sin()) as f32,
            (0.5 + rx * t.sin() + rz * t.cos()) as f32,
        ];
        let p = copie[0].0;
        assert!(
            (p[0] - attendu[0]).abs() < 1e-3 && (p[2] - attendu[1]).abs() < 1e-3,
            "copie à {}° : {p:?} contre {attendu:?}",
            45 * (k + 1)
        );
    }
    // L'horaire envoie l'ouest de l'axe au NORD ; l'antihoraire tourne de
    // l'autre côté, sa dernière copie est l'image par TROIS quarts : au sud.
    est_la_boite(
        &v[13..],
        boite_tournee(1, [0, 0, 0], [3, 0, 1], (10, 0)),
        (0.0, 1.0),
    );
    let mut e = e;
    e.atelier.params.poser("sens", Valeur::texte("antihoraire"));
    let v = segments_de(&apercu_autour_d_un_axe(&e));
    est_la_boite(
        &v[13..],
        boite_tournee(3, [0, 0, 0], [3, 0, 1], (10, 0)),
        (0.0, 1.0),
    );
}

/// **La révolution** : les arcs que balaient le bord le plus PROCHE et le
/// plus LOIN du profil, au rayon arrondi que le moteur leur donne, partis
/// de la direction du profil et tournés dans le sens de `Rot90` ; ses deux
/// bouts quand elle ne fait pas le tour.
#[test]
fn la_revolution_montre_l_arc_de_son_profil() {
    let e = atelier(
        "revolution",
        ([12, 0, 0], [14, 2, 0]),
        &[
            ("axe", Valeur::Vecteur([10, 0, 0])),
            ("angle", Valeur::Entier(90)),
        ],
    );
    let ambre = tf_render::rgba(255, 196, 92, 220);
    let l = apercu_autour_d_un_axe(&e);
    let p = de_couleur(&l, ambre);
    let rayon = |q: &[f32; 3]| ((q[0] - 10.5).powi(2) + (q[2] - 0.5).powi(2)).sqrt();
    // Rien que deux rayons : 2 (la case 12) et 4 (la case 14).
    for q in &p {
        let r = rayon(q);
        assert!(
            (r - 2.0).abs() < 1e-4 || (r - 4.0).abs() < 1e-4,
            "{q:?} au rayon {r}"
        );
        assert!(q[1] == 0.0 || q[1] == 3.0, "{q:?}");
    }
    // Il part de l'est — la direction du profil — et finit au sud : l'image
    // de l'est par un quart de tour.
    let depart = quart(0, (2, 0), (0, 0));
    let bout = quart(1, (2, 0), (0, 0));
    for (dx, dz) in [depart, bout] {
        let cible = [10.5 + dx as f32, 0.5 + dz as f32];
        assert!(
            p.iter()
                .any(|q| (q[0] - cible[0]).abs() < 1e-4 && (q[2] - cible[1]).abs() < 1e-4),
            "un point en {cible:?}"
        );
    }
    // Rien au nord : le quart ne passe pas par là.
    assert!(p.iter().all(|q| q[2] > 0.5 - 1e-4), "{p:?}");
    // Les deux bouts, au départ (l'est) et à l'arrivée (le sud) : un trait
    // du rayon 2 au rayon 4, en bas et en haut, et un trait DEBOUT à chaque
    // rayon — le contour du profil, là où le balayage commence et finit.
    let v = segments_de(&l);
    let ambres: Vec<_> = v
        .iter()
        .zip(l.sommets.chunks(2))
        .filter(|(_, s)| s[0].couleur == ambre)
        .map(|(seg, _)| *seg)
        .collect();
    let direction = |q: &[f32; 3]| {
        let (dx, dz) = (q[0] - 10.5, q[2] - 0.5);
        if dz.abs() < 1e-4 && dx > 0.0 {
            "est"
        } else if dx.abs() < 1e-4 && dz > 0.0 {
            "sud"
        } else {
            "ailleurs"
        }
    };
    for bout in ["est", "sud"] {
        let du_bout = |(a, b): &&([f32; 3], [f32; 3])| direction(a) == bout && direction(b) == bout;
        let radiaux: Vec<_> = ambres
            .iter()
            .filter(du_bout)
            .filter(|(a, b)| (rayon(a) - rayon(b)).abs() > 1.0)
            .collect();
        assert_eq!(radiaux.len(), 2, "au {bout}, en bas et en haut");
        let hauteurs: BTreeSet<u32> = radiaux
            .iter()
            .map(|(a, b)| {
                assert_eq!(a[1], b[1], "à plat");
                a[1].to_bits()
            })
            .collect();
        assert_eq!(
            hauteurs,
            BTreeSet::from([0.0f32.to_bits(), 3.0f32.to_bits()]),
            "au {bout}, un en bas et un en haut"
        );
        let debout: Vec<f32> = ambres
            .iter()
            .filter(du_bout)
            .filter(|(a, b)| a[1] != b[1])
            .map(|(a, _)| rayon(a))
            .collect();
        assert_eq!(debout.len(), 2, "au {bout} : {debout:?}");
        assert!(debout.iter().any(|r| (r - 2.0).abs() < 1e-4), "{debout:?}");
        assert!(debout.iter().any(|r| (r - 4.0).abs() < 1e-4), "{debout:?}");
    }

    // Un tour entier n'a pas de bouts.
    let mut e = e;
    e.atelier.params.poser("angle", Valeur::Entier(360));
    let v = segments_de(&apercu_autour_d_un_axe(&e));
    assert!(v.iter().all(|(a, b)| (rayon(a) - rayon(b)).abs() < 1e-3));
    let debout = v.iter().filter(|(a, b)| a[1] != b[1]).count();
    assert_eq!(debout, 1, "l'axe seul");
}

/// Les traits ambre de la révolution dessinée de `profil` (deux coins)
/// autour de la colonne `axe` : arcs, bouts et contours debout.
fn traits_ambres(
    profil: ([i32; 3], [i32; 3]),
    axe: [i32; 3],
    angle: i64,
) -> Vec<([f32; 3], [f32; 3])> {
    let e = atelier(
        "revolution",
        profil,
        &[
            ("axe", Valeur::Vecteur(axe)),
            ("angle", Valeur::Entier(angle)),
        ],
    );
    let ambre = tf_render::rgba(255, 196, 92, 220);
    let l = apercu_autour_d_un_axe(&e);
    segments_de(&l)
        .into_iter()
        .zip(l.sommets.chunks(2))
        .filter(|(_, s)| s[0].couleur == ambre)
        .map(|(seg, _)| seg)
        .collect()
}

/// **Le balayage part du profil, d'où qu'on le regarde** : à l'OUEST de
/// l'axe, ses rayons sont ceux de sa case la plus proche et de la plus
/// loin — arrondis comme le moteur, `rayon_arrondi` — et un quart horaire
/// l'emmène au NORD, l'image de l'ouest par `Rot90` ; en diagonale, il part
/// de la diagonale.
#[test]
fn le_balayage_part_du_profil_d_ou_qu_on_le_regarde() {
    use tf_ops::axe::rayon_arrondi;
    let centre = (10.5f32, 0.5f32);
    let rayon = |q: &[f32; 3]| ((q[0] - centre.0).powi(2) + (q[2] - centre.1).powi(2)).sqrt();
    let angle_de = |q: &[f32; 3]| (q[2] - centre.1).atan2(q[0] - centre.0).to_degrees();

    // À l'ouest : les cases 4, 5, 6 — la plus proche à 4, la plus loin à 6.
    let arcs = traits_ambres(([4, 0, 0], [6, 1, 0]), [10, 0, 0], 90);
    let (pres, loin) = (rayon_arrondi(-4, 0) as f32, rayon_arrondi(-6, 0) as f32);
    let plats: Vec<_> = arcs
        .iter()
        .filter(|(a, b)| (rayon(a) - rayon(b)).abs() < 1e-3)
        .collect();
    assert!(!plats.is_empty());
    for (a, _) in &plats {
        let r = rayon(a);
        assert!(
            (r - pres).abs() < 1e-3 || (r - loin).abs() < 1e-3,
            "{a:?} au rayon {r}"
        );
    }
    // Les DEUX : à l'ouest de l'axe, la case la plus proche est le bord EST
    // du profil, pas son premier coin.
    assert_eq!((pres, loin), (4.0, 6.0));
    for voulu in [pres, loin] {
        assert!(
            plats.iter().any(|(a, _)| (rayon(a) - voulu).abs() < 1e-3),
            "le rayon {voulu}"
        );
    }
    // De l'ouest (180°) au nord (−90°, l'image de l'ouest par Rot90), par le
    // quart nord-ouest et lui seul.
    let ouest = quart(0, (-1, 0), (0, 0));
    let nord = quart(1, (-1, 0), (0, 0));
    assert_eq!((ouest, nord), ((-1, 0), (0, -1)));
    for (a, b) in &plats {
        for q in [a, b] {
            assert!(q[0] <= centre.0 + 1e-3 && q[2] <= centre.1 + 1e-3, "{q:?}");
        }
    }
    let au = |deg: f32| {
        plats.iter().any(|(a, b)| {
            [a, b]
                .iter()
                .any(|q| (angle_de(q).rem_euclid(360.0) - deg).abs() < 1e-2)
        })
    };
    assert!(au(180.0) && au(270.0), "de l'ouest au nord");

    // En diagonale : une case à (3, 3) de l'axe part à 45°, au rayon arrondi
    // de sa distance.
    let arcs = traits_ambres(([13, 0, 3], [13, 0, 3]), [10, 0, 0], 90);
    let r = rayon_arrondi(3, 3) as f32;
    let plats: Vec<_> = arcs.iter().filter(|(a, b)| a[1] == b[1]).collect();
    let premier = plats[0].0;
    assert!((rayon(&premier) - r).abs() < 1e-3, "{premier:?}");
    assert!((angle_de(&premier) - 45.0).abs() < 1e-2, "{premier:?}");
    // … et tourne d'un quart HORAIRE, du sud-est au sud-ouest : 45° → 135°,
    // jamais par l'est. Un arc qui confondrait x et z ferait le quart
    // inverse — le même que celui-ci sur un profil plein est.
    for (a, b) in &plats {
        for q in [a, b] {
            let t = angle_de(q);
            assert!((45.0 - 1e-2..=135.0 + 1e-2).contains(&t), "{q:?} à {t}°");
        }
    }
    assert!(
        plats
            .iter()
            .any(|(_, b)| (angle_de(b) - 135.0).abs() < 1e-2),
        "jusqu'à 135°"
    );
}

/// **Un arc est rond sans rien tracer pour rien** : jamais plus de quatre
/// degrés par trait, et pas un trait de plus qu'il n'en faut pour ça ; aucun
/// trait nul, aucun trait deux fois — un profil qui touche l'axe n'a pas
/// d'arc au rayon nul, une colonne seule n'a qu'un rayon.
#[test]
fn un_arc_est_rond_sans_rien_tracer_pour_rien() {
    let centre = (10.5f32, 0.5f32);
    let ecart = |a: &[f32; 3], b: &[f32; 3]| {
        let (ta, tb) = (
            (a[2] - centre.1).atan2(a[0] - centre.0),
            (b[2] - centre.1).atan2(b[0] - centre.0),
        );
        let d = (tb - ta).to_degrees().rem_euclid(360.0);
        d.min(360.0 - d)
    };
    for angle in [1, 10, 90, 359, 360] {
        let arcs = traits_ambres(([12, 0, 0], [14, 0, 0]), [10, 0, 0], angle);
        let rayon = |q: &[f32; 3]| ((q[0] - centre.0).powi(2) + (q[2] - centre.1).powi(2)).sqrt();
        let arc_bas: Vec<_> = arcs
            .iter()
            .filter(|(a, b)| a[1] == 0.0 && b[1] == 0.0)
            .filter(|(a, b)| (rayon(a) - 4.0).abs() < 1e-3 && (rayon(b) - 4.0).abs() < 1e-3)
            .collect();
        for (a, b) in &arc_bas {
            assert!(ecart(a, b) <= 4.0 + 1e-3, "{angle}° : {a:?} → {b:?}");
        }
        let assez = (1..).find(|n| angle as f64 / f64::from(*n) <= 4.0).unwrap();
        assert_eq!(arc_bas.len(), assez as usize, "{angle}°");
    }
    // Rien de nul, rien de doublé : sur un profil qui part de l'axe, sur une
    // colonne seule — ses deux rayons n'en font qu'un —, sur un profil
    // large ; un quart comme un tour.
    let cle = |p: &[f32; 3]| p.map(|v| (v + 0.0).to_bits());
    for profil in [
        ([10, 0, 0], [13, 0, 0]),
        ([13, 0, 3], [13, 2, 3]),
        ([12, 0, 0], [14, 0, 0]),
    ] {
        for angle in [90, 360] {
            let mut vus = BTreeSet::new();
            for (a, b) in traits_ambres(profil, [10, 0, 0], angle) {
                let l =
                    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
                assert!(l > 1e-4, "un trait nul en {a:?} ({profil:?}, {angle}°)");
                let (ka, kb) = (cle(&a), cle(&b));
                let arete = if ka <= kb { (ka, kb) } else { (kb, ka) };
                assert!(
                    vus.insert(arete),
                    "doublé : {a:?} → {b:?} ({profil:?}, {angle}°)"
                );
            }
        }
    }
    // Une colonne seule : un arc en bas, un en haut, deux contours debout —
    // et pas de bout qui irait d'un rayon au même.
    let traits = traits_ambres(([13, 0, 3], [13, 2, 3]), [10, 0, 0], 90);
    let (plats, debout): (Vec<_>, Vec<_>) = traits.iter().copied().partition(|(a, b)| a[1] == b[1]);
    assert_eq!(
        plats.len(),
        2 * 90usize.div_ceil(4),
        "deux arcs, rien d'autre à plat"
    );
    assert_eq!(debout.len(), 2, "le contour, au départ et au bout");
    // Un profil qui part de l'axe : son arc au seul rayon non nul, ses bouts
    // depuis l'axe, et rien de debout SUR l'axe, déjà tracé en blanc.
    let traits = traits_ambres(([10, 0, 0], [13, 0, 0]), [10, 0, 0], 90);
    let rayon = |q: &[f32; 3]| ((q[0] - centre.0).powi(2) + (q[2] - centre.1).powi(2)).sqrt();
    for (a, b) in &traits {
        if a[1] == b[1] && (rayon(a) - rayon(b)).abs() < 1e-3 {
            assert!(
                (rayon(a) - 3.0).abs() < 1e-3,
                "un arc au rayon {}",
                rayon(a)
            );
        }
        if a[1] != b[1] {
            assert!(
                (rayon(a) - 3.0).abs() < 1e-3,
                "debout au rayon {}",
                rayon(a)
            );
        }
    }
    // L'axe tourné sur lui-même : rien à balayer.
    assert!(traits_ambres(([10, 0, 0], [10, 3, 0]), [10, 0, 0], 90).is_empty());
}

/// **La torsion** : la couche du haut tournée, et l'hélice que suit chaque
/// coin, du milieu d'une couche au milieu de la suivante. Une seule couche
/// n'a pas d'« entre » : le moteur la refuse, l'aperçu ne montre rien.
#[test]
fn la_torsion_montre_sa_couche_du_haut_et_ses_helices() {
    let e = atelier(
        "torsion",
        ([0, 0, 0], [5, 4, 1]),
        &[("angle", Valeur::Entier(90))],
    );
    let v = segments_de(&apercu_autour_d_un_axe(&e));
    // L'axe au centre de la sélection, au demi-bloc près : (3, 1).
    assert_eq!(v[0], ([3.0, 0.0, 1.0], [3.0, 5.0, 1.0]));
    // Quatre hélices de quatre marches, et la couche du haut.
    assert_eq!(v.len(), 1 + 4 * 4 + 12);
    let helices = &v[1..17];
    let haut = &v[17..];
    // Le haut a tourné d'un quart : 6 × 2 devient 2 × 6, autour de (3, 1).
    for (a, b) in haut {
        for p in [a, b] {
            assert!(p[0] == 2.0 || p[0] == 4.0, "{p:?}");
            assert!(p[2] == -2.0 || p[2] == 4.0, "{p:?}");
            assert!(p[1] == 4.0 || p[1] == 5.0, "{p:?}");
        }
    }
    // Chaque hélice part d'un coin de la sélection au milieu de la couche
    // du bas, et finit sur un coin du haut tourné, au milieu de la dernière.
    let coins_bas = [[0.0, 0.0], [6.0, 0.0], [6.0, 2.0], [0.0, 2.0]];
    for (k, h) in helices.chunks(4).enumerate() {
        let (debut, fin) = (h[0].0, h[3].1);
        assert_eq!([debut[0], debut[2]], coins_bas[k], "hélice {k}");
        assert_eq!(debut[1], 0.5);
        assert_eq!(fin[1], 4.5);
        let (x, z) = (fin[0], fin[2]);
        assert!(
            (x == 2.0 || x == 4.0) && (z == -2.0 || z == 4.0),
            "hélice {k} : {fin:?}"
        );
        // Elle monte d'une couche à chaque marche, d'un seul tenant.
        for w in h.windows(2) {
            assert_eq!(w[0].1, w[1].0);
            assert_eq!(w[1].1[1] - w[1].0[1], 1.0);
        }
    }

    let mut e = e;
    e.selection.vider();
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(5, 0, 1));
    assert!(apercu_autour_d_un_axe(&e).sommets.is_empty());
}
