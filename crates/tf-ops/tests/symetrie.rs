//! **La symétrie** — le *Setup Symmetry* d'Axiom.
//!
//! Ce qu'elle doit VOULOIR DIRE, et chacun se casse sans bruit : une image
//! tombe là où `Transfo::position` l'envoie (le sens s'ANCRE, il ne se
//! recopie pas) ; les états suivent dans le même ordre que les cases ; le
//! centre peut être sur une face, une arête ou un coin, et le quart de tour
//! refuse le seul cas où il sortirait de la grille ; les paramètres suivent
//! selon ce qu'ils SONT (un point, un décalage, une direction) ; et sur un
//! monde, un geste et ses images sont UNE entrée de journal, tout ou rien.
//!
//! Le monde se compare par NOMS : chaque lecture a son interner.

use std::collections::{BTreeMap, BTreeSet};

use tf_anvil::Interner;
use tf_bench::{region, region_en, Terrain};
use tf_blocks::transfo::TOUTES;
use tf_blocks::Transfo;
use tf_ops::catalogue::{construire, descripteur, Params, Valeur};
use tf_ops::edition::{appliquer, copier, rejouer, Erreur, Sens};
use tf_ops::executer::Options;
use tf_ops::plan::Plan;
use tf_ops::symetrie::{executer_passes, Manques, CENTRE_MAX};
use tf_ops::{Ensemble, Forme, Image, Masque, Motif, Symetrie};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::journal::Journal;
use tf_world::selection::Direction;
use tf_world::source::{Dimension, Folder, MemorySource, Panne};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };
const R1: RegionPos = RegionPos { x: 1, z: 0 };
type St = Staging<MemorySource, MemorySource>;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(p(a.0, a.1, a.2), p(b.0, b.1, b.2))
}

fn cases(b: &BBox) -> Vec<BlockPos> {
    let mut v = Vec::new();
    for y in b.min.y..=b.max.y {
        for z in b.min.z..=b.max.z {
            for x in b.min.x..=b.max.x {
                v.push(p(x, y, z));
            }
        }
    }
    v
}

/// Les huit éléments du carré, écrits À LA MAIN — pas tirés du code testé.
fn huit() -> Vec<Image> {
    let mut v = Vec::new();
    for miroir in [false, true] {
        for quarts in 0..4 {
            v.push(Image { miroir, quarts });
        }
    }
    v
}

/// La symétrie complète : deux miroirs et le quart de tour.
fn complete(centre: [i64; 3]) -> Symetrie {
    Symetrie::nouvelle(centre, true, true, 4).unwrap()
}

// ── le groupe ───────────────────────────────────────────────────────────────

/// **Le groupe se CALCULE** : deux miroirs engendrent le demi-tour, un miroir
/// et le quart de tour les huit éléments du carré.
#[test]
fn le_groupe_a_le_bon_nombre_d_images() {
    let attendus = [
        ((false, false, 1), 1),
        ((true, false, 1), 2),
        ((false, true, 1), 2),
        ((true, true, 1), 4),
        ((false, false, 2), 2),
        ((false, false, 4), 4),
        ((true, false, 2), 4),
        ((false, true, 4), 8),
        ((true, false, 4), 8),
        ((true, true, 4), 8),
    ];
    for ((mx, mz, ordre), n) in attendus {
        let s = Symetrie::nouvelle([1, 1, 1], mx, mz, ordre).unwrap();
        assert_eq!(s.nombre(), n, "miroirs {mx}/{mz}, ordre {ordre}");
        assert_eq!(s.images()[0], Image::IDENTITE, "l'original en tête");
        assert_eq!(s.est_triviale(), n == 1);
        // Clos : la composée de deux images en est une, l'inverse aussi.
        let images: BTreeSet<Image> = s.images().iter().copied().collect();
        for &a in s.images() {
            assert!(images.contains(&a.inverse()));
            for &b in s.images() {
                assert!(images.contains(&a.apres(b)), "{a:?} ∘ {b:?}");
            }
        }
    }
    // Deux miroirs d'axe : l'original, les deux miroirs, et le demi-tour.
    let s = Symetrie::nouvelle([1, 1, 1], true, true, 1).unwrap();
    for im in [
        Image::IDENTITE,
        Image::MIROIR_X,
        Image::MIROIR_Z,
        Image::DEMI,
    ] {
        assert!(s.images().contains(&im), "{im:?}");
    }
}

/// `apres` est la composition, croisée aux ÉCARTS : `(a ∘ b)(v) = a(b(v))`.
#[test]
fn composer_deux_images_compose_leurs_ecarts() {
    for a in huit() {
        for b in huit() {
            for (dx, dz) in [(1, 0), (0, 1), (3, -7)] {
                let (bx, bz) = b.ecart(dx, dz);
                assert_eq!(a.apres(b).ecart(dx, dz), a.ecart(bx, bz), "{a:?} ∘ {b:?}");
            }
            if a.apres(b) == Image::IDENTITE {
                assert_eq!(b, a.inverse());
            }
        }
    }
}

// ── les cases ───────────────────────────────────────────────────────────────

/// **Le sens s'ANCRE sur `Transfo::position`** : un centre au milieu du bloc
/// `o`, et chaque image qui EST une `Transfo` envoie chaque case là où la
/// rotation et les miroirs du moteur l'enverraient.
#[test]
fn une_image_tombe_la_ou_transfo_l_envoie() {
    for o in [p(0, 0, 0), p(7, 64, -3), p(-100, -10, 41)] {
        let c = [2 * o.x as i64 + 1, 2 * o.y as i64 + 1, 2 * o.z as i64 + 1];
        let s = complete(c);
        for t in TOUTES {
            let im = Image::de(t);
            assert!(s.images().contains(&im));
            assert_eq!(im.en_transfo(), Some(t));
            for q in cases(&boite((-3, 5, -2), (4, 6, 3))) {
                let attendu = t.position([q.x, q.y, q.z], [o.x, o.y, o.z]);
                assert_eq!(
                    s.case(im, q),
                    p(attendu[0], attendu[1], attendu[2]),
                    "{t:?} autour de {o:?}"
                );
            }
        }
    }
}

/// **Les états suivent dans l'ORDRE des cases** : composer les
/// transformations d'état d'une image, comme des écarts, rend l'écart de
/// l'image. Une composition à l'envers ferait tourner l'escalier réfléchi
/// diagonalement du mauvais côté — et rien d'autre ne le verrait.
#[test]
fn les_transformations_d_etat_composent_l_image() {
    for im in huit() {
        for (dx, dz) in [(1, 0), (0, 1), (2, -5)] {
            let mut v = [dx, 0, dz];
            for t in im.transfos() {
                v = t.position(v, [0, 0, 0]);
            }
            assert_eq!(
                (v[0] as i64, v[2] as i64),
                im.ecart(dx as i64, dz as i64),
                "{im:?}"
            );
        }
        // Une seule règle quand l'image EST une transformation.
        let n = im.transfos().count();
        match im.en_transfo() {
            Some(t) => assert_eq!(im.transfos().collect::<Vec<_>>(), vec![t]),
            None if im == Image::IDENTITE => assert_eq!(n, 0),
            None => assert_eq!(n, 2, "un miroir diagonal se compose"),
        }
    }
}

/// **Centre sur une face, sur le milieu d'un bloc** : un miroir posé sur la
/// face ouest du bloc 10 échange 9 et 10 ; posé au milieu du bloc 10, il le
/// garde et échange ses deux voisins.
#[test]
fn un_miroir_sur_une_face_echange_ses_deux_voisins() {
    let face = Symetrie::nouvelle([20, 0, 0], true, false, 1).unwrap();
    assert_eq!(face.case(Image::MIROIR_X, p(9, 3, 5)), p(10, 3, 5));
    assert_eq!(face.case(Image::MIROIR_X, p(10, 3, 5)), p(9, 3, 5));
    assert_eq!(face.case(Image::MIROIR_X, p(0, 3, 5)), p(19, 3, 5));
    let milieu = Symetrie::nouvelle([21, 0, 0], true, false, 1).unwrap();
    assert_eq!(milieu.case(Image::MIROIR_X, p(10, 3, 5)), p(10, 3, 5));
    assert_eq!(milieu.case(Image::MIROIR_X, p(11, 3, 5)), p(9, 3, 5));
    // Le miroir nord-sud ne touche qu'à Z, et la hauteur ne bouge jamais.
    let nord_sud = Symetrie::nouvelle([0, 0, -7], false, true, 1).unwrap();
    assert_eq!(nord_sud.case(Image::MIROIR_Z, p(4, 70, -4)), p(4, 70, -4));
    assert_eq!(nord_sud.case(Image::MIROIR_Z, p(4, 70, -3)), p(4, 70, -5));
}

/// Chaque image est une BIJECTION sur la grille, et son inverse la défait —
/// pour un centre au milieu d'un bloc comme sur un coin.
#[test]
fn chaque_image_est_une_bijection() {
    for c in [[1, 0, 1], [0, 0, 0], [-13, 0, 7], [40, 0, -2]] {
        let s = complete(c);
        let b = boite((-6, 0, -5), (5, 1, 6));
        for &im in s.images() {
            let mut vues = BTreeSet::new();
            for q in cases(&b) {
                let r = s.case(im, q);
                assert!(vues.insert(r), "{im:?} : deux cases sur {r:?}");
                assert_eq!(s.case(im.inverse(), r), q, "{im:?} autour de {c:?}");
            }
        }
    }
}

/// **Un coin suit sa case** : les deux coins opposés du cube d'une case vont
/// sur deux coins opposés du cube de son IMAGE — croisé à `case`, pas
/// recalculé. Le contour réfléchi d'un geste se dessine par ses coins : s'ils
/// glissaient d'un bloc, l'aperçu montrerait une case et le moteur en
/// écrirait une autre.
#[test]
fn un_coin_suit_sa_case() {
    let centres = [[1, 0, 1], [0, 0, 0], [-13, 0, 7], [40, 0, -2]];
    let mut symetries: Vec<Symetrie> = centres.iter().map(|&c| complete(c)).collect();
    // Un miroir seul accepte le milieu d'une arête : ses coins aussi.
    symetries.push(Symetrie::nouvelle([1, 0, 0], true, true, 2).unwrap());
    for s in &symetries {
        for &im in s.images() {
            for q in [p(0, 0, 0), p(5, -3, -7), p(-12, 4, 9)] {
                let (x, y, z) = (q.x as i64, q.y as i64, q.z as i64);
                let a = s.coin(im, [x, y, z]);
                let b = s.coin(im, [x + 1, y + 1, z + 1]);
                let r = s.case(im, q);
                let (rx, ry, rz) = (r.x as i64, r.y as i64, r.z as i64);
                let min = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
                let max = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
                assert_eq!(min, [rx, ry, rz], "{im:?} autour de {:?}", s.centre());
                assert_eq!(max, [rx + 1, ry + 1, rz + 1], "{im:?}");
            }
        }
    }
}

/// **Un bloc sans état n'a rien à réécrire** — pas même par une règle qui ne
/// sait rien : de la pierre réfléchie est de la pierre, et la dire
/// « intacte » noierait les vrais manques sous des faux.
#[test]
fn un_bloc_sans_etat_ne_demande_rien_a_la_regle() {
    let refuse = |_: &str, _: Transfo| -> Option<String> { None };
    for im in huit() {
        assert_eq!(
            Symetrie::etat(im, "minecraft:stone", &refuse).as_deref(),
            Some("minecraft:stone"),
            "{im:?}"
        );
    }
    assert_eq!(Symetrie::etat(Image::MIROIR_X, ESCALIER, &refuse), None);
    let s = Symetrie::nouvelle([1, 0, 1], true, false, 1).unwrap();
    let d = descripteur("poser").unwrap();
    let mut pp = Params::new();
    pp.poser("bloc", Valeur::texte("minecraft:stone"));
    let mut m = Manques::default();
    s.params(Image::MIROIR_X, d, &pp, None, &mut m);
    assert_eq!(
        m,
        Manques::default(),
        "sans règle, la pierre ne manque rien"
    );
    s.params(Image::MIROIR_X, d, &pp, Some(&refuse), &mut m);
    assert_eq!(m, Manques::default(), "ni avec une règle qui refuse tout");
}

/// **Les paramètres se NORMALISENT avant de se réfléchir** : un escalier tapé
/// comme au clavier — sans espace de noms, l'état entre crochets — est un
/// escalier ORIENTÉ, et son image regarde de l'autre côté. Lu tel quel, il
/// passerait pour un bloc sans état, et les deux escaliers regarderaient du
/// même côté.
#[test]
fn un_bloc_tape_au_clavier_se_reflechit() {
    let s = Symetrie::nouvelle([1, 0, 1], true, false, 1).unwrap();
    let d = descripteur("poser").unwrap();
    let mut pp = Params::new();
    pp.poser("bloc", Valeur::texte("Oak_Stairs[facing=east]"));
    let b = boite((3, 0, 3), (4, 0, 4));
    let dec = s.passes(d, &pp, &b, &Forme::Boite, Some(&facing)).unwrap();
    let sens: Vec<String> = dec.passes.iter().map(|x| bloc(&x.params, "bloc")).collect();
    assert_eq!(sens, vec![ESCALIER, "minecraft:oak_stairs|facing=west"]);
}

/// **Le quart de tour refuse le milieu d'une arête** — et seulement lui : au
/// milieu d'un bloc ou sur un coin, il tombe sur la grille.
#[test]
fn le_quart_de_tour_refuse_le_milieu_d_une_arete() {
    for c in [[1, 0, 1], [0, 0, 0], [3, 9, -5], [-2, 0, 4]] {
        assert!(Symetrie::nouvelle(c, false, false, 4).is_ok(), "{c:?}");
    }
    for c in [[1, 0, 0], [0, 5, 1], [-3, 0, 2]] {
        let e = Symetrie::nouvelle(c, false, false, 4).unwrap_err();
        assert!(e.contains("arête"), "{e}");
        // Un miroir avec le quart de tour engendre des quarts : refusé aussi.
        assert!(Symetrie::nouvelle(c, true, false, 4).is_err());
        // Les miroirs et le demi-tour acceptent tout centre.
        assert!(Symetrie::nouvelle(c, true, true, 2).is_ok(), "{c:?}");
    }
    let e = Symetrie::nouvelle([0, 0, 0], false, false, 3).unwrap_err();
    assert!(e.contains("ordre 3"), "{e}");
    let loin = Symetrie::nouvelle([CENTRE_MAX + 1, 0, 0], true, false, 1);
    assert!(loin.unwrap_err().contains("hors du monde"));
    assert!(Symetrie::nouvelle([CENTRE_MAX, 0, -CENTRE_MAX], true, true, 4).is_ok());
}

/// L'image d'une boîte est la boîte des images de ses cases.
#[test]
fn l_image_d_une_boite_est_la_boite_des_images() {
    let s = complete([5, 0, -9]);
    let b = boite((-3, 2, 1), (6, 4, 2));
    for &im in s.images() {
        let images: Vec<BlockPos> = cases(&b).into_iter().map(|q| s.case(im, q)).collect();
        let min = p(
            images.iter().map(|q| q.x).min().unwrap(),
            images.iter().map(|q| q.y).min().unwrap(),
            images.iter().map(|q| q.z).min().unwrap(),
        );
        let max = p(
            images.iter().map(|q| q.x).max().unwrap(),
            images.iter().map(|q| q.y).max().unwrap(),
            images.iter().map(|q| q.z).max().unwrap(),
        );
        assert_eq!(s.boite(im, &b), BBox::new(min, max), "{im:?}");
        let mut e = Ensemble::new();
        for q in cases(&b) {
            e.inserer(q);
        }
        let ie = s.ensemble(im, &e);
        assert_eq!(ie.len(), e.len());
        assert!(images.iter().all(|q| ie.contient(*q)));
    }
}

/// **Une transformation vue dans le miroir** : tourner à droite devient
/// tourner à gauche, un miroir est-ouest vu après un quart de tour devient
/// nord-sud — et la conjuguée se croise aux écarts, pour chaque paire.
#[test]
fn une_transformation_se_conjugue() {
    assert_eq!(Image::MIROIR_X.conjuguer(Transfo::Rot90), Transfo::Rot270);
    assert_eq!(Image::QUART.conjuguer(Transfo::MiroirX), Transfo::MiroirZ);
    assert_eq!(Image::QUART.conjuguer(Transfo::Rot90), Transfo::Rot90);
    for im in huit() {
        for t in TOUTES {
            let c = im.conjuguer(t);
            for (dx, dz) in [(1, 0), (0, 1), (4, -3)] {
                // im ∘ t ∘ im⁻¹, écart par écart.
                let (ax, az) = im.inverse().ecart(dx, dz);
                let v = t.position([ax as i32, 0, az as i32], [0, 0, 0]);
                let (bx, bz) = im.ecart(v[0] as i64, v[2] as i64);
                let w = c.position([dx as i32, 0, dz as i32], [0, 0, 0]);
                assert_eq!((bx, bz), (w[0] as i64, w[2] as i64), "{im:?}, {t:?}");
            }
        }
    }
}

// ── les paramètres ──────────────────────────────────────────────────────────

/// Le sens d'un escalier, transformé INDÉPENDAMMENT du code testé : on fait
/// tourner son vecteur `facing` par `Transfo::position`, et on relit le nom.
fn facing(cle: &str, t: Transfo) -> Option<String> {
    let (nom, f) = cle.split_once("|facing=")?;
    let v = match f {
        "east" => [1, 0, 0],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "north" => [0, 0, -1],
        _ => return None,
    };
    let w = t.position(v, [0, 0, 0]);
    let n = match (w[0], w[2]) {
        (1, 0) => "east",
        (0, 1) => "south",
        (-1, 0) => "west",
        _ => "north",
    };
    Some(format!("{nom}|facing={n}"))
}

const ESCALIER: &str = "minecraft:oak_stairs|facing=east";

fn bloc(params: &Params, nom: &str) -> String {
    match params.get(nom) {
        Some(Valeur::Texte(t)) => t.clone(),
        v => panic!("{nom} : {v:?}"),
    }
}

/// **Chaque paramètre suit selon ce qu'il EST.** Un bloc par la règle, un
/// point comme une case, un décalage par la seule partie linéaire, une
/// direction, une transformation conjuguée — et ce qui n'a pas
/// d'orientation reste tel quel.
#[test]
fn les_parametres_suivent_selon_ce_qu_ils_sont() {
    // Centre au milieu du bloc (10, ·, 0) : le miroir est-ouest envoie x sur
    // 20 − x.
    let s = Symetrie::nouvelle([21, 0, 1], true, false, 1).unwrap();
    let im = Image::MIROIR_X;
    let mut manques = Manques::default();
    let regle = &facing;

    let d = descripteur("poser").unwrap();
    let mut pp = Params::new();
    pp.poser("bloc", Valeur::texte(ESCALIER));
    let r = s.params(im, d, &pp, Some(regle), &mut manques);
    assert_eq!(bloc(&r, "bloc"), "minecraft:oak_stairs|facing=west");

    // Le dégradé : ses blocs dans l'ORDRE, ses points comme des cases, et ses
    // choix tels quels.
    let d = descripteur("degrade").unwrap();
    let mut pp = d.defauts();
    pp.poser(
        "blocs",
        Valeur::Melange(vec![
            (1, ESCALIER.into()),
            (2, "minecraft:stone".into()),
            (1, "minecraft:oak_stairs|facing=north".into()),
        ]),
    );
    pp.poser("depuis", Valeur::Vecteur([3, 64, 5]));
    pp.poser("vers", Valeur::Vecteur([30, 70, -5]));
    pp.poser("forme", Valeur::texte("sphère"));
    let r = s.params(im, d, &pp, Some(regle), &mut manques);
    assert_eq!(
        r.get("blocs"),
        Some(&Valeur::Melange(vec![
            (1, "minecraft:oak_stairs|facing=west".into()),
            (2, "minecraft:stone".into()),
            (1, "minecraft:oak_stairs|facing=north".into()),
        ]))
    );
    assert_eq!(r.get("depuis"), Some(&Valeur::Vecteur([17, 64, 5])));
    assert_eq!(r.get("vers"), Some(&Valeur::Vecteur([-10, 70, -5])));
    assert_eq!(r.get("forme"), Some(&Valeur::texte("sphère")));
    assert_eq!(r.get("passage"), pp.get("passage"));

    // Un DÉCALAGE n'a pas de centre : est devient ouest, rien d'autre.
    let d = descripteur("deplacer").unwrap();
    let mut pp = d.defauts();
    pp.poser("decalage", Valeur::Vecteur([5, 2, 3]));
    let r = s.params(im, d, &pp, Some(regle), &mut manques);
    assert_eq!(r.get("decalage"), Some(&Valeur::Vecteur([-5, 2, 3])));

    let d = descripteur("empiler").unwrap();
    let mut pp = d.defauts();
    pp.poser("direction", Valeur::Direction(Direction::PlusX));
    pp.poser("fois", Valeur::Entier(3));
    let r = s.params(im, d, &pp, Some(regle), &mut manques);
    assert_eq!(
        r.get("direction"),
        Some(&Valeur::Direction(Direction::MoinsX))
    );
    assert_eq!(r.get("fois"), Some(&Valeur::Entier(3)));
    let quart = complete([1, 1, 1]);
    let r = quart.params(Image::QUART, d, &pp, Some(regle), &mut manques);
    assert_eq!(
        r.get("direction"),
        Some(&Valeur::Direction(Direction::PlusZ))
    );
    pp.poser("direction", Valeur::Direction(Direction::PlusY));
    let r = quart.params(Image::MIROIR_X, d, &pp, Some(regle), &mut manques);
    assert_eq!(
        r.get("direction"),
        Some(&Valeur::Direction(Direction::PlusY))
    );

    let d = descripteur("pivoter").unwrap();
    let mut pp = Params::new();
    pp.poser(
        "transformation",
        Valeur::Transformation(Some(Transfo::Rot90)),
    );
    let r = s.params(im, d, &pp, Some(regle), &mut manques);
    assert_eq!(
        r.get("transformation"),
        Some(&Valeur::Transformation(Some(Transfo::Rot270)))
    );
    assert_eq!(manques, Manques::default(), "la règle a tout su faire");

    // L'original ne bouge pas, rien du tout.
    assert_eq!(s.params(Image::IDENTITE, d, &pp, None, &mut manques), pp);
    assert_eq!(manques, Manques::default());
}

/// **Ce qui ne se réécrit pas reste tel quel, et se DIT** — une fois par
/// clé. Sans règle du tout, c'est l'absence de règle qui se dit, pas chaque
/// état ; et un bloc sans état n'a besoin de personne.
#[test]
fn ce_qui_ne_suit_pas_se_dit() {
    let s = Symetrie::nouvelle([1, 0, 1], true, false, 1).unwrap();
    let d = descripteur("melanger").unwrap();
    let mut pp = Params::new();
    pp.poser(
        "melange",
        Valeur::Melange(vec![
            (1, "minecraft:lever|face=wall,facing=east".into()),
            (1, "minecraft:lever|face=wall,facing=east".into()),
            (1, ESCALIER.into()),
            (1, "minecraft:stone".into()),
        ]),
    );
    let regle = &facing; // ne connaît que les escaliers à un seul champ
    let mut m = Manques::default();
    let r = s.params(Image::MIROIR_X, d, &pp, Some(regle), &mut m);
    assert_eq!(
        m.intacts,
        vec!["minecraft:lever|face=wall,facing=east".to_string()]
    );
    assert!(!m.sans_regle);
    let Some(Valeur::Melange(v)) = r.get("melange") else {
        panic!()
    };
    assert_eq!(v[0].1, "minecraft:lever|face=wall,facing=east");
    assert_eq!(v[2].1, "minecraft:oak_stairs|facing=west");

    let mut m = Manques::default();
    s.params(Image::MIROIR_X, d, &pp, None, &mut m);
    assert!(m.sans_regle && m.intacts.is_empty());

    let mut m = Manques::default();
    let mut pierre = Params::new();
    pierre.poser(
        "melange",
        Valeur::Melange(vec![(1, "minecraft:stone".into())]),
    );
    s.params(Image::MIROIR_X, d, &pierre, None, &mut m);
    assert_eq!(
        m,
        Manques::default(),
        "un bloc sans état n'a rien à tourner"
    );
}

// ── les passes ──────────────────────────────────────────────────────────────

fn ensemble(b: &BBox) -> Ensemble {
    Ensemble::depuis_boite(b)
}

/// **Une passe par jeu de paramètres**, sur l'UNION des images qui le
/// partagent : de la pierre en huit exemplaires est une passe, un escalier
/// sous deux miroirs en est quatre — dans l'ordre des images, l'original
/// d'abord.
#[test]
fn les_passes_se_groupent_par_parametres() {
    let s = Symetrie::nouvelle([1, 0, 1], true, true, 4).unwrap();
    let d = descripteur("poser").unwrap();
    let mut pierre = Params::new();
    pierre.poser("bloc", Valeur::texte("minecraft:stone"));
    // Un trait de chaque côté du centre : chacune des quatre bornes de
    // l'union vient d'une IMAGE au moins une fois — c'est elle qui décide
    // des régions parcourues, et une image hors d'elle ne s'écrirait pas.
    for trait_ in [
        boite((3, 64, 1), (5, 64, 2)),
        boite((-5, 64, -2), (-3, 64, -1)),
    ] {
        for forme in [Forme::cases(ensemble(&trait_)), Forme::Boite] {
            let dec = s.passes(d, &pierre, &trait_, &forme, None).unwrap();
            assert_eq!(dec.passes.len(), 1);
            let pa = &dec.passes[0];
            assert_eq!(pa.images.len(), 8);
            let Forme::Cases(u) = &pa.forme else {
                panic!("huit boîtes s'unissent en cases : {:?}", pa.forme)
            };
            let mut attendu = BTreeSet::new();
            for &im in s.images() {
                for q in cases(&trait_) {
                    attendu.insert(s.case(im, q));
                }
            }
            assert_eq!(u.cases().collect::<BTreeSet<_>>(), attendu);
            assert_eq!(Some(pa.sel), u.bornes(), "la boîte est celle de l'union");
        }
    }
    let trait_ = boite((3, 64, 1), (5, 64, 2));
    let forme = Forme::cases(ensemble(&trait_));

    let mut esc = Params::new();
    esc.poser("bloc", Valeur::texte(ESCALIER));
    let regle = &facing;
    let deux = Symetrie::nouvelle([1, 0, 1], true, true, 1).unwrap();
    let dec = deux.passes(d, &esc, &trait_, &forme, Some(regle)).unwrap();
    let sens: Vec<String> = dec.passes.iter().map(|x| bloc(&x.params, "bloc")).collect();
    // L'original et le miroir nord-sud regardent l'est, le miroir est-ouest
    // et le demi-tour l'ouest : deux jeux de paramètres, donc deux passes.
    assert_eq!(sens, vec![ESCALIER, "minecraft:oak_stairs|facing=west"]);
    assert_eq!(dec.passes[0].images, vec![Image::IDENTITE, Image::MIROIR_Z]);
    assert_eq!(dec.passes[1].images, vec![Image::DEMI, Image::MIROIR_X]);
}

/// Deux boîtes s'unissent en CASES — sauf si l'image d'une boîte est la
/// boîte elle-même ; une formule se refuse ; une union démesurée aussi.
#[test]
fn les_formes_s_unissent_ou_se_refusent() {
    let d = descripteur("poser").unwrap();
    let mut pierre = Params::new();
    pierre.poser("bloc", Valeur::texte("minecraft:stone"));
    let s = Symetrie::nouvelle([1, 0, 1], true, false, 1).unwrap();
    let b = boite((3, 0, 0), (4, 1, 2));
    let dec = s.passes(d, &pierre, &b, &Forme::Boite, None).unwrap();
    let Forme::Cases(u) = &dec.passes[0].forme else {
        panic!()
    };
    assert_eq!(u.len(), 2 * cases(&b).len() as u64);
    assert!(u.contient(p(-3, 0, 0)) && !u.contient(p(0, 0, 0)));

    // Une boîte centrée sur le plan est sa propre image : elle reste boîte.
    let c = boite((-2, 0, 0), (2, 1, 2));
    let dec = s.passes(d, &pierre, &c, &Forme::Boite, None).unwrap();
    assert!(matches!(dec.passes[0].forme, Forme::Boite));
    assert_eq!(dec.passes[0].sel, c);

    let sphere = Forme::Ellipsoide {
        centre: [3, 0, 0],
        rayons: [2.0; 3],
    };
    assert!(s.passes(d, &pierre, &b, &sphere, None).is_err());

    let enorme = boite((10, -64, 0), (20_000, 300, 20_000));
    let e = s
        .passes(d, &pierre, &enorme, &Forme::Boite, None)
        .unwrap_err();
    assert!(e.contains("sélections entières"), "{e}");
}

// ── sur un monde ────────────────────────────────────────────────────────────

/// Deux régions CONTIGUËS de terrain, basses : x ∈ [0, 1024), y ∈ [−64, 0).
fn monde() -> St {
    let t = Terrain {
        side: 32,
        sections: 4,
        ..Terrain::default()
    };
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&t));
    src.put_region(SURFACE, Folder::Region, R1, region_en(&t, 1, 0));
    Staging::new(src, MemorySource::new())
}

fn poser(st: &St, b: BBox, nom: &str) {
    let mut i = Interner::new();
    let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(i.intern(nom)));
    appliquer(st, &SURFACE, Folder::Region, &b, &plan, &i).unwrap();
}

/// Le monde d'une boîte, PAR NOMS.
fn noms(st: &St, b: &BBox) -> BTreeMap<BlockPos, String> {
    let mut i = Interner::new();
    let c = copier(st, &SURFACE, Folder::Region, b, &mut i).unwrap();
    cases(b)
        .into_iter()
        .zip(&c.blocs)
        .map(|(q, s)| (q, i.resolve(*s).unwrap().to_string()))
        .collect()
}

/// Construit les passes d'un geste, comme le fil moteur.
fn travaux(
    s: &Symetrie,
    op: &str,
    params: &Params,
    sel: &BBox,
    forme: &Forme,
    i: &mut Interner,
) -> Vec<(tf_ops::Travail, BBox, Forme)> {
    let regle = &facing;
    let d = descripteur(op).unwrap();
    s.passes(d, params, sel, forme, Some(regle))
        .unwrap()
        .passes
        .into_iter()
        .map(|x| (construire(op, &x.params, i).unwrap(), x.sel, x.forme))
        .collect()
}

/// **Un geste et ses images : UNE entrée de journal.** Un Ctrl+Z défait
/// les quatre exemplaires, un Ctrl+Y les refait ; ce qui est hors des images
/// n'a pas bougé, et chaque escalier regarde du bon côté.
#[test]
fn un_geste_symetrique_est_une_seule_entree() {
    let st = monde();
    // Le centre au milieu du bloc (100, ·, 20), deux miroirs.
    let s = Symetrie::nouvelle([201, 0, 41], true, true, 1).unwrap();
    let trait_ = boite((104, -40, 23), (106, -39, 24));
    let zone = boite((90, -41, 10), (110, -38, 30));
    let avant = noms(&st, &zone);
    let mut esc = Params::new();
    esc.poser("bloc", Valeur::texte(ESCALIER));
    let mut i = Interner::new();
    let t = travaux(
        &s,
        "poser",
        &esc,
        &trait_,
        &Forme::cases(ensemble(&trait_)),
        &mut i,
    );
    assert_eq!(t.len(), 2);
    let cr = executer_passes(
        &t,
        &st,
        &SURFACE,
        Folder::Region,
        &mut i,
        &Options::default(),
    )
    .unwrap();
    let apres = noms(&st, &zone);
    for q in cases(&zone) {
        let dans = |im: Image| cases(&trait_).iter().any(|r| s.case(im, *r) == q);
        let attendu = if dans(Image::IDENTITE) || dans(Image::MIROIR_Z) {
            ESCALIER.to_string()
        } else if dans(Image::MIROIR_X) || dans(Image::DEMI) {
            "minecraft:oak_stairs|facing=west".to_string()
        } else {
            avant[&q].clone()
        };
        assert_eq!(apres[&q], attendu, "{q:?}");
    }
    let mut journal = Journal::new();
    cr.rapport
        .journaliser(&mut journal, "Pinceau", "poser", Vec::new(), 0)
        .unwrap();
    assert_eq!(journal.entrees().len(), 1);
    let (e, _) = journal.annuler().unwrap();
    rejouer(&st, e, Sens::Annuler).unwrap();
    assert_eq!(noms(&st, &zone), avant, "un Ctrl+Z défait les quatre");
    let (e, _) = journal.refaire().unwrap();
    rejouer(&st, e, Sens::Refaire).unwrap();
    assert_eq!(noms(&st, &zone), apres);
}

/// **Le compte et la graine passent à CHAQUE passe** : un mélange tiré sous
/// deux graines ne rend pas le même monde, la même graine rend celui d'une
/// exécution directe, et le compte demandé revient — perdu, l'interface
/// annoncerait « rien n'a changé » sur un geste qui a écrit.
#[test]
fn la_graine_et_le_compte_passent_aux_passes() {
    let zone = boite((100, -50, 10), (107, -47, 17));
    let mut pp = Params::new();
    pp.poser(
        "melange",
        Valeur::Melange(vec![
            (1, "minecraft:stone".into()),
            (1, "minecraft:dirt".into()),
        ]),
    );
    let opts = |seed: u64| Options {
        compter: true,
        seed,
        ..Options::default()
    };
    let passes = |seed: u64| {
        let st = monde();
        let mut i = Interner::new();
        let t = vec![(
            construire("melanger", &pp, &mut i).unwrap(),
            zone,
            Forme::Boite,
        )];
        let cr = executer_passes(&t, &st, &SURFACE, Folder::Region, &mut i, &opts(seed)).unwrap();
        (noms(&st, &zone), cr.rapport.blocs)
    };
    let direct = {
        let st = monde();
        let mut i = Interner::new();
        let t = construire("melanger", &pp, &mut i).unwrap();
        let cr =
            tf_ops::executer::executer(&t, &st, &SURFACE, Folder::Region, &zone, &mut i, &opts(7))
                .unwrap();
        (noms(&st, &zone), cr.rapport.blocs)
    };
    let (a, n) = passes(7);
    assert!(n.is_some_and(|n| n > 0), "le compte demandé : {n:?}");
    assert_eq!((a.clone(), n), direct);
    assert_ne!(a, passes(8).0, "deux graines, deux mondes");
}

/// **Le dégradé se réfléchit EXACTEMENT** : net, il n'a pas de tramage, donc
/// chaque case de l'image porte le bloc de la case dont elle est l'image.
/// Ses points ont suivi ; réfléchis comme des décalages, l'image tomberait
/// de l'autre côté de l'origine du monde.
#[test]
fn le_degrade_se_reflechit_exactement() {
    let st = monde();
    let s = Symetrie::nouvelle([201, 0, 41], false, false, 4).unwrap();
    let trait_ = boite((103, -50, 22), (112, -45, 24));
    poser(&st, boite((80, -60, 0), (125, -30, 45)), "minecraft:stone");
    let mut pp = descripteur("degrade").unwrap().defauts();
    pp.poser(
        "blocs",
        Valeur::Melange(vec![
            (1, "minecraft:deepslate".into()),
            (1, "minecraft:diorite".into()),
            (1, "minecraft:calcite".into()),
        ]),
    );
    pp.poser("depuis", Valeur::Vecteur([103, -50, 22]));
    pp.poser("vers", Valeur::Vecteur([112, -48, 23]));
    pp.poser("passage", Valeur::texte("net"));
    let mut i = Interner::new();
    let t = travaux(
        &s,
        "degrade",
        &pp,
        &trait_,
        &Forme::cases(ensemble(&trait_)),
        &mut i,
    );
    assert_eq!(t.len(), 4, "quatre départs, donc quatre passes");
    executer_passes(
        &t,
        &st,
        &SURFACE,
        Folder::Region,
        &mut i,
        &Options::default(),
    )
    .unwrap();
    let ici = noms(&st, &trait_);
    assert!(
        ici.values().collect::<BTreeSet<_>>().len() == 3,
        "les trois blocs sont posés : {:?}",
        ici.values().collect::<BTreeSet<_>>()
    );
    for &im in s.images() {
        let img = s.boite(im, &trait_);
        let la = noms(&st, &img);
        for q in cases(&trait_) {
            assert_eq!(la[&s.case(im, q)], ici[&q], "{im:?} en {q:?}");
        }
    }
}

/// **Tout ou rien** : la seconde passe tombe dans une région qui refuse, et
/// la première — déjà écrite — est DÉFAITE. Sans `echouer`, l'original
/// resterait posé hors de tout journal.
#[test]
fn une_panne_a_la_seconde_passe_defait_la_premiere() {
    let st = monde();
    // Le plan entre x = 511 et 512 : l'original dans r.0.0, l'image dans r.1.0.
    let s = Symetrie::nouvelle([1024, 0, 1], true, false, 1).unwrap();
    let trait_ = boite((508, -40, 3), (510, -40, 5));
    assert!(s.boite(Image::MIROIR_X, &trait_).min.x >= 512);
    let zone = boite((500, -41, 0), (511, -39, 8));
    // r.0.0 est déjà dans la copie de travail : c'est CE qui doit rester.
    poser(&st, zone, "minecraft:stone");
    let avant = noms(&st, &zone);
    let touchees = st.touched();
    let mut esc = Params::new();
    esc.poser("bloc", Valeur::texte(ESCALIER));
    let mut i = Interner::new();
    let t = travaux(
        &s,
        "poser",
        &esc,
        &trait_,
        &Forme::cases(ensemble(&trait_)),
        &mut i,
    );
    assert_eq!(t.len(), 2, "est puis ouest : deux passes");
    st.overlay().tomber_en_panne(Panne {
        region: Some(R1),
        ..Default::default()
    });
    let r = executer_passes(
        &t,
        &st,
        &SURFACE,
        Folder::Region,
        &mut i,
        &Options::default(),
    );
    st.overlay().tomber_en_panne(Panne::default());
    assert!(matches!(r, Err(Erreur::Source(_))), "{r:?}");
    assert_eq!(noms(&st, &zone), avant, "la première passe est défaite");
    assert_eq!(st.touched(), touchees);
}
