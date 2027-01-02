//! **Le texte en blocs** : le raster d'une police, son placement sur une
//! face, et ce que l'état et l'aperçu en font.
//!
//! Le sens de lecture se vérifie à travers la VRAIE projection de la caméra
//! (`Camera::projeter`) — jamais contre une table de directions recopiée :
//! un texte qui se lit à l'envers sur un plafond est un texte dont chaque
//! moitié du calcul avait l'air juste.

use tf_app::etat::{Etat, Outil};
use tf_app::moteur::{Commande, Trace};
use tf_app::texte::{
    placer_texte, rasteriser, Alignement, PlacementTexte, Police, Raster, ReglageTexte,
    CARACTERES_MAX, PROFONDEUR_MAX,
};
use tf_ops::catalogue::Valeur;
use tf_render::controles::{Mode, Vue};
use tf_render::Camera;
use tf_world::coords::{BBox, BlockPos, Height};

fn raster(texte: &str, police: Police, h: u32, a: Alignement) -> Raster {
    rasteriser(texte, police, h, a).unwrap_or_else(|e| panic!("« {texte} » : {e}"))
}

/// Les rangées pleines d'un raster, de haut en bas.
fn rangees(r: &Raster) -> Vec<i32> {
    let mut v: Vec<i32> = r.cases().map(|[_, y]| y).collect();
    v.sort_unstable();
    v.dedup();
    v
}

// ── le raster ───────────────────────────────────────────────────────────────

/// **Un « H » fait exactement sa hauteur**, posé sur la ligne de base : ses
/// rangées vont de −h à −1, dans chaque police et à chaque taille. C'est la
/// promesse de la fiche — « un H de 12 fait 12 blocs ».
#[test]
fn un_h_fait_exactement_sa_hauteur() {
    for police in Police::TOUTES {
        for h in [8, 12, 21, 40, 64, 100] {
            let r = raster("H", police, h, Alignement::Gauche);
            let y = rangees(&r);
            assert_eq!(
                y,
                (-(h as i32)..0).collect::<Vec<_>>(),
                "{} à {h}",
                police.nom()
            );
            assert_eq!(r.hauteur, h, "{} à {h}", police.nom());
        }
    }
}

/// **Un jambage descend sous la ligne de base, un accent monte au-dessus
/// des capitales** — c'est la capitale qui mesure, pas la boîte du texte.
#[test]
fn jambages_et_accents_debordent_de_la_capitale() {
    let p = raster("p", Police::Pretendard, 20, Alignement::Gauche);
    assert!(rangees(&p).last().copied().unwrap() >= 0, "le p descend");
    let e = raster("É", Police::Pretendard, 20, Alignement::Gauche);
    assert!(
        rangees(&e)[0] < -20,
        "l'accent monte : {:?}",
        rangees(&e)[0]
    );
    assert_eq!(*rangees(&e).last().unwrap(), -1, "posé sur la ligne");
}

/// **L'alignement place le CURSEUR** : au début de la ligne, en son
/// milieu, à sa fin.
#[test]
fn l_alignement_place_le_curseur() {
    let g = raster("HHH", Police::Pretendard, 16, Alignement::Gauche);
    let c = raster("HHH", Police::Pretendard, 16, Alignement::Centre);
    let d = raster("HHH", Police::Pretendard, 16, Alignement::Droite);
    let fin = |r: &Raster| r.min[0] + r.largeur as i32;
    assert!(g.min[0] >= 0, "à gauche, tout est à droite du curseur");
    assert!(fin(&d) <= 0, "à droite, tout est à gauche du curseur");
    assert!(c.min[0] < 0 && fin(&c) > 0, "centré, le curseur est dedans");
    // Le même dessin, décalé : l'alignement ne déforme rien.
    assert_eq!(g.compte(), c.compte());
    assert_eq!(g.compte(), d.compte());
    assert_eq!(g.largeur, d.largeur);
    // Centré, les deux bords sont à égale distance, à un bloc près.
    assert!((c.min[0] + fin(&c)).abs() <= 2, "{} {}", c.min[0], fin(&c));
    // Et à la case près, pas « à peu près » : le même dessin TRANSLATÉ,
    // d'une ligne entière à droite, d'une demi-ligne centré. Une ligne de
    // largeur IMPAIRE a sa colonne du milieu sous le curseur — d'où les
    // tailles et les textes variés : il en faut des deux parités.
    let mut impaires = 0;
    for texte in ["HHH", "Mi", "l", "Nostra"] {
        for h in [9, 15, 16, 17, 30] {
            let g = raster(texte, Police::Pretendard, h, Alignement::Gauche);
            let c = raster(texte, Police::Pretendard, h, Alignement::Centre);
            let d = raster(texte, Police::Pretendard, h, Alignement::Droite);
            let dg = d.min[0] - g.min[0];
            let cg = c.min[0] - g.min[0];
            assert!(
                dg < 0 && -dg >= g.largeur as i32,
                "« {texte} » à {h} : {dg}"
            );
            assert_eq!(-cg, (-dg).div_euclid(2), "« {texte} » à {h}");
            impaires += dg.rem_euclid(2);
            for [x, y] in g.cases() {
                assert!(d.contient(x + dg, y) && c.contient(x + cg, y), "{x},{y}");
            }
        }
    }
    assert!(impaires > 0, "aucune ligne de largeur impaire");
}

/// **Une case est pleine quand la lettre en couvre la MOITIÉ** — ni un
/// soupçon d'encre, ni la case entière. Sur une barre droite (le « I » des
/// deux Pretendard, le « | » de Space Mono : quatre côtés droits, relevés
/// dans les fichiers), la règle se vérifie sans recalculer la couverture :
/// une barre de `w` blocs couvre ⌊w⌋ ou ⌈w⌉ colonnes, à une près au plus,
/// où qu'elle tombe dans la case. Un seuil au quart en gagnerait jusqu'à une
/// et demie, aux trois quarts en perdrait autant — et sur cent hauteurs, la
/// barre tombe forcément quelque part où ça se voit.
#[test]
fn une_case_est_pleine_a_la_moitie() {
    use ab_glyph::{Font, FontRef};
    let barres = [
        (Police::Pretendard, 'I'),
        (Police::PretendardDemiGras, 'I'),
        (Police::SpaceMono, '|'),
    ];
    for (police, c) in barres {
        let f = FontRef::try_from_slice(police.octets()).unwrap();
        let bornes = |c: char| f.outline(f.glyph_id(c)).unwrap().bounds;
        let cap = bornes('H').min.y - bornes('H').max.y;
        let b = bornes(c);
        for h in 4..=120u32 {
            let w = (b.max.x - b.min.x) * h as f32 / cap;
            // La rangée du milieu de la capitale : la barre la couvre de
            // haut en bas, seule sa largeur décide.
            let y = -(h as i32) / 2;
            let n = match rasteriser(&c.to_string(), police, h, Alignement::Gauche) {
                Ok(r) => r.cases().filter(|&[_, yy]| yy == y).count() as f32,
                Err(e) => {
                    assert!(w < 1.0 && e.contains("à cette hauteur"), "{h} : {e}");
                    0.0
                }
            };
            assert!(
                (n - w).abs() <= 1.0 + 1e-3,
                "{} « {c} » à {h} : {n} colonnes pour {w:.2} blocs",
                police.nom()
            );
        }
    }
}

/// **Plusieurs lignes s'empilent, la DERNIÈRE sur la ligne de base** — le
/// curseur tient le pied du texte.
#[test]
fn les_lignes_s_empilent_au_dessus_de_la_derniere() {
    let un = raster("H", Police::Pretendard, 10, Alignement::Gauche);
    let deux = raster("H\nH", Police::Pretendard, 10, Alignement::Gauche);
    let y = rangees(&deux);
    assert_eq!(*y.last().unwrap(), -1, "la dernière ligne est sur la base");
    assert_eq!(deux.compte(), 2 * un.compte());
    // Deux « H » séparés d'un interligne : un trou entre eux.
    let trous = y.windows(2).filter(|w| w[1] - w[0] > 1).count();
    assert_eq!(trous, 1, "{y:?}");
    assert!(deux.hauteur > 2 * un.hauteur);
}

/// **Un caractère que la police n'a pas est NOMMÉ** — il sortirait en
/// rectangle vide, une lettre fausse qui a l'air d'une vraie. Pretendard a
/// le hangeul, Space Mono non.
#[test]
fn un_caractere_absent_se_nomme() {
    let e = rasteriser("Nostra 한옥", Police::SpaceMono, 12, Alignement::Gauche).unwrap_err();
    assert!(
        e.contains("Space Mono") && e.contains('한') && e.contains('옥'),
        "{e}"
    );
    assert!(!e.contains('N'), "seuls les absents : {e}");
    let r = raster("Nostra 한옥", Police::Pretendard, 12, Alignement::Gauche);
    assert!(r.compte() > 0);
    // Chacun une fois, dans l'ordre du texte, et huit au plus : la phrase
    // doit tenir dans la fiche.
    let e = rasteriser("한한옥한", Police::SpaceMono, 12, Alignement::Gauche).unwrap_err();
    assert!(e.contains("« 한옥 »"), "{e}");
    let e = rasteriser(
        "가나다라마바사아자차",
        Police::SpaceMono,
        12,
        Alignement::Gauche,
    )
    .unwrap_err();
    assert!(e.contains("« 가나다라마바사아 »"), "{e}");
}

/// **Rien de visible, rien à poser** — et un texte démesuré est refusé
/// AVANT d'allouer sa couverture.
#[test]
fn le_vide_et_le_demesure_se_refusent() {
    for vide in ["", "   ", "\n\n", " \t "] {
        assert!(
            rasteriser(vide, Police::Pretendard, 12, Alignement::Gauche).is_err(),
            "« {vide:?} »"
        );
    }
    let page = "HHHHHHHHHH\n".repeat(20);
    let e = rasteriser(&page, Police::Pretendard, 256, Alignement::Gauche).unwrap_err();
    assert!(e.contains("trop grand"), "{e}");
    let long = "a".repeat(CARACTERES_MAX + 1);
    let e = rasteriser(&long, Police::Pretendard, 4, Alignement::Gauche).unwrap_err();
    assert!(e.contains("trop long"), "{e}");
    // Exactement au plafond, rien n'est refusé.
    let juste = "a".repeat(CARACTERES_MAX);
    assert!(rasteriser(&juste, Police::Pretendard, 4, Alignement::Gauche).is_ok());
    // Un point a un contour, mais à un bloc de capitale il ne couvre la
    // moitié d'aucune case : rien à poser, et la raison est la HAUTEUR.
    let e = rasteriser(".", Police::Pretendard, 1, Alignement::Gauche).unwrap_err();
    assert!(e.contains("à cette hauteur"), "{e}");
    assert!(rasteriser(".", Police::Pretendard, 40, Alignement::Gauche).is_ok());
}

/// **Le contour garde le BORD et creuse le dedans** : un carré de 5 garde
/// ses seize cases de bord ; une lettre creuse est une partie de la lettre
/// pleine.
#[test]
fn le_contour_garde_le_bord() {
    let carre = Raster::depuis_cases((0..5).flat_map(|x| (0..5).map(move |y| [x, y])));
    let c = carre.contour();
    assert_eq!(c.compte(), 16);
    assert!(!c.contient(2, 2) && c.contient(0, 2) && c.contient(4, 4));
    let plein = ReglageTexte {
        texte: "M".into(),
        hauteur: 40,
        ..ReglageTexte::default()
    };
    let creux = ReglageTexte {
        contour: true,
        ..plein.clone()
    };
    let (p, k) = (plein.rasteriser().unwrap(), creux.rasteriser().unwrap());
    assert!(k.compte() < p.compte());
    assert!(k.cases().all(|[x, y]| p.contient(x, y)));
}

/// **Les arêtes du bord se fusionnent** — un carré en a quatre — mais deux
/// cases qui se touchent par un COIN en gardent huit : une ligne qui
/// passerait d'une lettre à l'autre par leur coin mentirait sur le dessin.
#[test]
fn les_aretes_se_fusionnent_sans_traverser_un_coin() {
    let carre = Raster::depuis_cases((0..3).flat_map(|x| (0..3).map(move |y| [x, y])));
    let mut a = carre.aretes();
    a.sort();
    assert_eq!(
        a,
        vec![
            ([0, 0], [0, 3]),
            ([0, 0], [3, 0]),
            ([0, 3], [3, 3]),
            ([3, 0], [3, 3]),
        ]
    );
    let coin = Raster::depuis_cases([[0, 0], [1, 1]]);
    assert_eq!(coin.aretes().len(), 8);
    // La longueur totale du bord ne dépend pas de la fusion.
    let lettre = raster("Wg", Police::Pretendard, 30, Alignement::Gauche);
    let longueur: i64 = lettre
        .aretes()
        .iter()
        .map(|(a, b)| i64::from((b[0] - a[0]).abs() + (b[1] - a[1]).abs()))
        .sum();
    let mut unites = 0i64;
    for [x, y] in lettre.cases() {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if !lettre.contient(x + dx, y + dy) {
                unites += 1;
            }
        }
    }
    assert_eq!(longueur, unites, "chaque unité de bord, une fois");
}

/// **Le raster ne se refait que quand ce qui DESSINE change** : l'aperçu
/// le relit à chaque image, l'épaisseur et « garder » n'y sont pour rien.
#[test]
fn le_raster_ne_se_refait_que_si_le_dessin_change() {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    for _ in 0..5 {
        e.raster_texte().unwrap();
    }
    assert_eq!(e.rasterisations_du_texte(), 1);
    e.reglage_texte.profondeur = 7;
    e.reglage_texte.garder = true;
    e.raster_texte().unwrap();
    assert_eq!(
        e.rasterisations_du_texte(),
        1,
        "poser autrement ne redessine pas"
    );
    e.reglage_texte.texte = "Nostra".into();
    e.raster_texte().unwrap();
    e.reglage_texte.police = Police::SpaceMono;
    e.raster_texte().unwrap();
    assert_eq!(e.rasterisations_du_texte(), 3);
    // Chacun de ce qui DESSINE refait le raster — et le raster changé est
    // bien celui qu'on lit.
    let avant = e.raster_texte().unwrap();
    e.reglage_texte.contour = true;
    let creux = e.raster_texte().unwrap();
    assert!(creux.raster.compte() < avant.raster.compte());
    e.reglage_texte.alignement = Alignement::Droite;
    let droite = e.raster_texte().unwrap();
    assert!(droite.raster.min[0] < 0);
    e.reglage_texte.hauteur = 20;
    let haut = e.raster_texte().unwrap();
    assert_eq!(haut.raster.cases().map(|[_, y]| y).min(), Some(-20));
    assert_eq!(e.rasterisations_du_texte(), 6);
    // Une erreur se garde aussi : elle ne se recalcule pas à chaque image.
    e.reglage_texte.texte = "한".into();
    assert!(e.raster_texte().is_err());
    assert!(e.raster_texte().is_err());
    assert_eq!(e.rasterisations_du_texte(), 7);
}

/// **Un texte trop lourd se refuse AVANT de ranger une case** : le
/// plafond est celui de la plus grande forme, et le fil range les cases une
/// par une.
#[test]
fn un_texte_trop_lourd_se_refuse_avant_ses_cases() {
    use tf_app::texte::CASES_POSEES_MAX;
    // 300 × 1 000 cases pleines, sur 64 d'épaisseur : 19,2 millions.
    let r = Raster::depuis_cases((0..300).flat_map(|x| (-1000..0).map(move |y| [x, y])));
    let p = placer_texte(
        bp([0, 64, 0]),
        bp([0, 64, 1]),
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        false,
        64,
    )
    .unwrap();
    assert!(r.compte() as u64 * 64 > CASES_POSEES_MAX);
    let e = p.cases(&r, Height::MODERNE).unwrap_err();
    assert!(e.contains("trop lourd"), "{e}");
}

/// Le journal dit le texte, abrégé.
#[test]
fn l_extrait_abrege_la_premiere_ligne() {
    let r = |t: &str| ReglageTexte {
        texte: t.into(),
        ..ReglageTexte::default()
    };
    assert_eq!(r("Minefield").extrait(), "Minefield");
    assert_eq!(r("\n  Nostra \nnovum").extrait(), "Nostra…");
    assert_eq!(
        r("une phrase beaucoup trop longue pour un journal").extrait(),
        "une phrase beaucoup trop…"
    );
}

// ── le placement ────────────────────────────────────────────────────────────

fn bp(p: [i32; 3]) -> BlockPos {
    BlockPos::new(p[0], p[1], p[2])
}

/// Une caméra qui regarde le centre de la face `case`/`pose` depuis
/// l'extérieur : de face pour un mur, en plongée (ou contre-plongée) le
/// long de `cap` pour un sol ou un plafond.
fn camera_devant(case: [i32; 3], n: [i32; 3], cap: f32) -> Camera {
    let centre = [
        case[0] as f32 + 0.5 + 0.5 * n[0] as f32,
        case[1] as f32 + 0.5 + 0.5 * n[1] as f32,
        case[2] as f32 + 0.5 + 0.5 * n[2] as f32,
    ];
    let oeil = if n[1] == 0 {
        [
            centre[0] + 30.0 * n[0] as f32,
            centre[1] + 2.0,
            centre[2] + 30.0 * n[2] as f32,
        ]
    } else {
        let (s, c) = cap.sin_cos();
        // En retrait le long du regard, et au-dessus (ou au-dessous).
        [
            centre[0] - 20.0 * c,
            centre[1] + 30.0 * n[1] as f32,
            centre[2] - 20.0 * s,
        ]
    };
    Camera {
        oeil,
        cible: centre,
        ..Camera::default()
    }
}

/// Le texte se lit-il à l'endroit dans CETTE image ? Vers la droite de
/// l'écran le long de sa droite, vers le haut le long de son haut.
fn se_lit_a_l_endroit(cam: &Camera, p: &PlacementTexte) -> Result<(), String> {
    let proj = |u: i32, v: i32| {
        cam.projeter(p.coin(u, v, 0.0), 1.0)
            .ok_or_else(|| format!("({u}, {v}) derrière la caméra"))
    };
    let o = proj(0, 0)?;
    let d = proj(6, 0)?;
    let h = proj(0, -6)?;
    if d[0] <= o[0] + 1e-4 {
        return Err(format!("la droite va à gauche : {o:?} → {d:?}"));
    }
    if h[1] <= o[1] + 1e-4 {
        return Err(format!("le haut va vers le bas : {o:?} → {h:?}"));
    }
    Ok(())
}

const FACES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 0, 1],
    [0, 0, -1],
    [0, 1, 0],
    [0, -1, 0],
];

/// **Sur les six faces, et quel que soit le regard, le texte se lit à
/// l'endroit** — mesuré par la projection de la caméra, pas par une table.
/// Un mur le tient debout ; un sol et un plafond le couchent le long du
/// haut de l'image, ramené à un axe.
#[test]
fn sur_les_six_faces_le_texte_se_lit_a_l_endroit() {
    let case = [10, 64, -7];
    for n in FACES {
        let pose = [case[0] + n[0], case[1] + n[1], case[2] + n[2]];
        for cap in [0.0f32, 0.7, 1.6, 2.4, 3.1, -1.6, -0.6] {
            let cam = camera_devant(case, n, cap);
            let (avant, _, haut) = cam.base();
            for graver in [false, true] {
                let p = placer_texte(bp(case), bp(pose), avant, haut, graver, 1).unwrap();
                se_lit_a_l_endroit(&cam, &p)
                    .unwrap_or_else(|e| panic!("face {n:?}, cap {cap}, graver {graver} : {e}"));
                if n[1] == 0 {
                    assert_eq!(p.haut, [0, 1, 0], "un mur tient le texte debout");
                }
                // La droite, le haut et l'épaisseur forment une base.
                let produit = |a: [i32; 3], b: [i32; 3]| {
                    [
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ]
                };
                assert_eq!(produit(p.haut, n), p.droite, "droite = haut × normale");
            }
        }
    }
}

/// **Vu à l'horizontale, un sol se lit loin de soi et un plafond vers
/// soi** : le haut de l'image ne dit plus rien sur la face, c'est le regard
/// qui décide.
#[test]
fn vu_a_l_horizontale_le_regard_decide() {
    let avant = [0.0, 0.0, -1.0]; // vers le nord
    let haut_image = [0.0, 1.0, 0.0]; // rien dans le plan d'un sol
    let sol = placer_texte(bp([0, 0, 0]), bp([0, 1, 0]), avant, haut_image, false, 1).unwrap();
    assert_eq!(sol.haut, [0, 0, -1], "sur un sol, loin de soi");
    assert_eq!(sol.droite, [1, 0, 0], "face au nord, la droite est l'est");
    let plafond = placer_texte(bp([0, 0, 0]), bp([0, -1, 0]), avant, haut_image, false, 1).unwrap();
    assert_eq!(plafond.haut, [0, 0, 1], "au plafond, vers soi");
    assert_eq!(plafond.droite, [1, 0, 0]);
    // Un regard pile en diagonale tranche toujours du même côté.
    let diag = placer_texte(
        bp([0, 0, 0]),
        bp([0, 1, 0]),
        [0.0, -1.0, 0.0],
        [0.5, 0.0, 0.5],
        false,
        1,
    )
    .unwrap();
    assert_eq!(diag.haut, [1, 0, 0]);
}

/// **Poser part de la case d'avant et sort de la matière ; graver part de
/// la case visée et s'y enfonce.** Deux cases qui ne sont pas voisines ne
/// placent rien, et un regard nul non plus.
#[test]
fn poser_sort_de_la_matiere_et_graver_y_entre() {
    let (case, pose) = (bp([3, 70, 3]), bp([3, 70, 4]));
    let v = [0.0, 0.0, -1.0];
    let h = [0.0, 1.0, 0.0];
    let p = placer_texte(case, pose, v, h, false, 3).unwrap();
    assert_eq!((p.origine, p.epaisseur, p.profondeur), (pose, [0, 0, 1], 3));
    let g = placer_texte(case, pose, v, h, true, 3).unwrap();
    assert_eq!((g.origine, g.epaisseur), (case, [0, 0, -1]));
    assert!(placer_texte(case, bp([4, 71, 3]), v, h, false, 1).is_none());
    assert!(placer_texte(case, case, v, h, false, 1).is_none());
    let sol = bp([3, 71, 3]);
    assert!(placer_texte(case, sol, [0.0; 3], [0.0; 3], false, 1).is_none());
    assert!(placer_texte(case, sol, [f32::NAN; 3], [f32::NAN; 3], false, 1).is_none());
    // L'épaisseur est bornée.
    let p = placer_texte(case, pose, v, h, false, 10_000).unwrap();
    assert_eq!(p.profondeur, PROFONDEUR_MAX);
    let p = placer_texte(case, pose, v, h, false, 0).unwrap();
    assert_eq!(p.profondeur, 1);
}

/// **Le pied de la dernière ligne tombe sur la case du curseur**, et chaque
/// couche d'épaisseur est un pas de plus hors de la face.
#[test]
fn la_case_du_curseur_porte_le_pied_du_texte() {
    let p = placer_texte(
        bp([0, 64, 0]),
        bp([0, 64, 1]),
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        false,
        2,
    )
    .unwrap();
    assert_eq!(p.case(0, -1, 0), Some(bp([0, 64, 1])));
    assert_eq!(p.case(5, -1, 0), Some(bp([5, 64, 1])));
    assert_eq!(p.case(0, -4, 0), Some(bp([0, 67, 1])));
    assert_eq!(p.case(0, 0, 0), Some(bp([0, 63, 1])), "un jambage descend");
    assert_eq!(p.case(0, -1, 1), Some(bp([0, 64, 2])));
    // Au bout du domaine, pas de case plutôt qu'un débordement : la
    // seconde couche tomberait au-delà de i32::MAX.
    let bout = placer_texte(
        bp([i32::MAX - 1, 0, 0]),
        bp([i32::MAX, 0, 0]),
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        false,
        2,
    )
    .unwrap();
    assert!(bout.case(0, -1, 0).is_some());
    assert!(bout.case(0, -1, 1).is_none());
    let r = raster("H", Police::Pretendard, 8, Alignement::Gauche);
    let e = bout.cases(&r, Height::MODERNE).unwrap_err();
    assert!(e.contains("domaine"), "{e}");
    assert!(bout.boite(&r).is_none());
}

/// **Les cases posées sont celles du raster, à chaque couche** ; ce qui
/// sort de la hauteur du monde n'est pas posé, et leur boîte est celle que
/// `boite` annonce sans rien construire.
#[test]
fn les_cases_suivent_le_raster_et_s_arretent_au_monde() {
    let r = raster("Hi", Police::Pretendard, 10, Alignement::Gauche);
    for n in FACES {
        let case = [0, 100, 0];
        let pose = [n[0], 100 + n[1], n[2]];
        let cam = camera_devant(case, n, 0.9);
        let (avant, _, haut) = cam.base();
        let p = placer_texte(bp(case), bp(pose), avant, haut, false, 3).unwrap();
        let (bornes, e) = p.cases(&r, Height::MODERNE).unwrap();
        assert_eq!(e.len(), r.compte() as u64 * 3, "face {n:?}");
        assert_eq!(Some(bornes), p.boite(&r), "face {n:?}");
        for [x, y] in r.cases() {
            for k in 0..3 {
                assert!(e.contient(p.case(x, y, k).unwrap()));
            }
        }
    }
    // Contre le plafond du monde : les lettres s'arrêtent à 319.
    let p = placer_texte(
        bp([0, 315, 0]),
        bp([0, 315, 1]),
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        false,
        1,
    )
    .unwrap();
    let (bornes, e) = p.cases(&r, Height::MODERNE).unwrap();
    assert_eq!(bornes.max.y, 319);
    assert!(e.len() < r.compte() as u64);
    // Entièrement dehors : refusé, en le disant.
    let p = placer_texte(
        bp([0, 400, 0]),
        bp([0, 400, 1]),
        [0.0, 0.0, -1.0],
        [0.0, 1.0, 0.0],
        false,
        1,
    )
    .unwrap();
    let e = p.cases(&r, Height::MODERNE).unwrap_err();
    assert!(e.contains("hauteur du monde"), "{e}");
}

/// **Les coins de l'aperçu bordent EXACTEMENT les cases**, sur les six
/// faces — c'est-à-dire aussi le long des axes négatifs, où le bord
/// « gauche » d'une case est l'autre face de son cube.
#[test]
fn les_coins_bordent_les_cases_sur_les_six_faces() {
    let r = raster("Ag", Police::PretendardDemiGras, 14, Alignement::Centre);
    let aretes = r.aretes();
    for n in FACES {
        for graver in [false, true] {
            let case = [5, 80, 5];
            let pose = [5 + n[0], 80 + n[1], 5 + n[2]];
            let cam = camera_devant(case, n, 2.0);
            let (avant, _, haut) = cam.base();
            let p = placer_texte(bp(case), bp(pose), avant, haut, graver, 2).unwrap();
            let b = p.boite(&r).unwrap();
            let (min, max) = b.coins();
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for (a, c) in &aretes {
                for k in [0.0, 2.0] {
                    for q in [p.coin(a[0], a[1], k), p.coin(c[0], c[1], k)] {
                        for i in 0..3 {
                            lo[i] = lo[i].min(q[i]);
                            hi[i] = hi[i].max(q[i]);
                        }
                    }
                }
            }
            for i in 0..3 {
                assert!(
                    (lo[i] - min[i]).abs() < 1e-4 && (hi[i] - max[i]).abs() < 1e-4,
                    "face {n:?} graver {graver} axe {i} : {lo:?}..{hi:?} contre \
                     {min:?}..{max:?}"
                );
            }
        }
    }
}

// ── l'état et l'aperçu ──────────────────────────────────────────────────────

/// Un état en Conception, l'outil Texte en main, la souris sur la face SUD
/// d'un bloc bâti.
fn texte_sur_un_mur() -> Etat {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = Mode::Conception;
    e.choisir_outil(Outil::Texte);
    e.vise.case = Some(bp([10, 64, 10]));
    e.vise.pose = Some(bp([10, 64, 11]));
    e.vise.sur_le_plan = false;
    e.bloc_tirage = "minecraft:stone".into();
    e.reglage_texte.texte = "Hi".into();
    e.reglage_texte.hauteur = 10;
    e
}

fn trace_de(c: &Commande) -> (&str, &'static str, &Valeur, &Trace) {
    match c {
        Commande::Geste {
            libelle,
            op,
            params,
            trace,
            ..
        } => (libelle, op, params.get("bloc").unwrap(), trace),
        autre => panic!("un geste attendu, pas {autre:?}"),
    }
}

/// **Gauche écrit, droit grave, et le journal dit lequel et quoi.** Écrire
/// garde-ce-qui-est-bâti n'écrit que dans l'air ; graver peint de l'air.
#[test]
fn gauche_ecrit_droit_grave() {
    let mut e = texte_sur_un_mur();
    let c = e.poser_texte(false).expect("écrire");
    let (libelle, op, bloc, trace) = trace_de(&c);
    assert_eq!(libelle, "Écrire « Hi »");
    assert_eq!(op, "poser");
    assert_eq!(bloc, &Valeur::Texte("minecraft:stone".into()));
    let (sel, _) = trace.cases().unwrap();
    assert_eq!(sel.min.z, 11, "devant la face");
    e.reglage_texte.garder = true;
    let c = e.poser_texte(false).unwrap();
    assert_eq!(trace_de(&c).1, "ajouter");
    let c = e.poser_texte(true).expect("graver");
    let (libelle, op, bloc, trace) = trace_de(&c);
    assert_eq!(libelle, "Graver « Hi »");
    assert_eq!(op, "peindre");
    assert_eq!(bloc, &Valeur::Texte("minecraft:air".into()));
    let (sel, _) = trace.cases().unwrap();
    assert_eq!(sel.max.z, 10, "dans la matière");
}

/// **Ce qui ne peut pas s'écrire le DIT**, sans rien demander au moteur :
/// graver le plan de référence, viser le ciel, une police sans le
/// caractère.
#[test]
fn ce_qui_ne_s_ecrit_pas_le_dit() {
    let mut e = texte_sur_un_mur();
    e.vise.sur_le_plan = true;
    assert!(e.poser_texte(true).is_none());
    assert!(e.message.contains("plan de référence"), "{}", e.message);
    assert!(e.poser_texte(false).is_some(), "écrire SUR le plan, oui");
    e.vise.case = None;
    e.vise.pose = None;
    assert!(e.poser_texte(false).is_none());
    assert!(e.message.contains("viser une face"), "{}", e.message);
    let mut e = texte_sur_un_mur();
    e.reglage_texte.police = Police::SpaceMono;
    e.reglage_texte.texte = "한옥".into();
    assert!(e.poser_texte(false).is_none());
    assert!(e.message.contains("Space Mono"), "{}", e.message);
}

/// **En plan, un sol se lit le nord en haut de l'écran** — la caméra de
/// l'état, pas une supposition : c'est elle que la fenêtre dessine.
#[test]
fn en_plan_un_sol_se_lit_comme_l_ecran() {
    let mut e = texte_sur_un_mur();
    e.vise.case = Some(bp([10, 64, 10]));
    e.vise.pose = Some(bp([10, 65, 10]));
    e.basculer_plan();
    let cam = e.camera(&Camera::default());
    let p = e.placement_de_texte(false).unwrap();
    se_lit_a_l_endroit(&cam, &p).unwrap();
    // Et en vol, regard vers l'ouest et en plongée : loin de soi.
    let mut e = texte_sur_un_mur();
    e.vise.pose = Some(bp([10, 65, 10]));
    e.vue = Vue::nouvelle([30.0, 90.0, 10.5], std::f32::consts::PI, -0.8);
    let cam = e.camera(&Camera::default());
    let p = e.placement_de_texte(false).unwrap();
    assert_eq!(p.haut, [-1, 0, 0]);
    se_lit_a_l_endroit(&cam, &p).unwrap();
}

/// **L'aperçu borde les lettres posées** : la boîte de son trait ambre est
/// celle des cases que le fil posera, côté extérieur — et le trait rouge,
/// sur la face, celle de la gravure. Hors de l'outil, rien.
#[test]
fn l_apercu_borde_les_lettres_posees() {
    use tf_app::scene::apercu_du_texte;
    let mut e = texte_sur_un_mur();
    e.reglage_texte.profondeur = 3;
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let rouge = tf_render::rgba(255, 120, 120, 110);
    let l = apercu_du_texte(&e);
    let boite = |couleur: u32| {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for s in l.sommets.iter().filter(|s| s.couleur == couleur) {
            for k in 0..3 {
                lo[k] = lo[k].min(s.position[k]);
                hi[k] = hi[k].max(s.position[k]);
            }
        }
        (lo, hi)
    };
    let c = e.poser_texte(false).unwrap();
    let (sel, _) = trace_de(&c).3.cases().unwrap();
    let (min, max) = sel.coins();
    let (lo, hi) = boite(ambre);
    // Dans le plan de la face : x et y bordent les cases ; en z, le trait
    // est sur la face EXTÉRIEURE des lettres.
    for k in [0, 1] {
        assert!((lo[k] - min[k]).abs() < 1e-4 && (hi[k] - max[k]).abs() < 1e-4);
    }
    assert!((lo[2] - max[2]).abs() < 1e-4 && (hi[2] - max[2]).abs() < 1e-4);
    let c = e.poser_texte(true).unwrap();
    let (sel, _) = trace_de(&c).3.cases().unwrap();
    let (min, max) = sel.coins();
    let (lo, hi) = boite(rouge);
    for k in [0, 1] {
        assert!((lo[k] - min[k]).abs() < 1e-4 && (hi[k] - max[k]).abs() < 1e-4);
    }
    // Sur la face visée, à peine décollé vers le dehors.
    assert!(
        lo[2] > max[2] && lo[2] - max[2] < 0.05,
        "{} {}",
        lo[2],
        max[2]
    );
    // Sur le plan de référence : pas de gravure, donc pas de rouge.
    e.vise.sur_le_plan = true;
    let l = apercu_du_texte(&e);
    assert!(l.sommets.iter().all(|s| s.couleur != rouge));
    assert!(l.sommets.iter().any(|s| s.couleur == ambre));
    // Un autre outil : rien.
    e.choisir_outil(Outil::Forme);
    assert!(apercu_du_texte(&e).sommets.is_empty());
}

/// **Une page trop longue à tracer se résume à sa boîte** : l'aperçu se
/// refait à chaque image, et ses arêtes se comptent.
#[test]
fn un_apercu_trop_long_se_resume_a_sa_boite() {
    use tf_app::scene::apercu_du_texte;
    let mut e = texte_sur_un_mur();
    e.reglage_texte.texte = "Le serveur Minefield\naccueille Nostra".into();
    e.reglage_texte.hauteur = 200;
    let t = e.raster_texte().unwrap();
    assert!(
        t.aretes.len() > tf_app::texte::ARETES_APERCU_MAX,
        "{}",
        t.aretes.len()
    );
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let n = apercu_du_texte(&e)
        .sommets
        .iter()
        .filter(|s| s.couleur == ambre)
        .count();
    assert_eq!(n, 8, "quatre segments");
}

/// La boîte d'un placement, comparée aux cases : `BBox` a ses bornes
/// INCLUSES, et le test le vérifie aussi dans le sens négatif.
#[test]
fn la_boite_suit_les_axes_negatifs() {
    let r = Raster::depuis_cases([[0, -1], [3, -1], [0, -5]]);
    let p = placer_texte(
        bp([0, 64, 0]),
        bp([-1, 64, 0]),
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        false,
        2,
    )
    .unwrap();
    // Face ouest : la droite est le SUD.
    assert_eq!(p.droite, [0, 0, 1]);
    assert_eq!(
        p.boite(&r),
        Some(BBox::new(bp([-2, 64, 0]), bp([-1, 68, 3])))
    );
}

// ── le texte en formes ──────────────────────────────────────────────────────

/// Un raster en demi-blocs qui double chaque case d'un raster au bloc.
fn double(r: &Raster) -> Raster {
    Raster::depuis_cases(r.cases().flat_map(|[x, y]| {
        [
            [2 * x, 2 * y],
            [2 * x + 1, 2 * y],
            [2 * x, 2 * y + 1],
            [2 * x + 1, 2 * y + 1],
        ]
    }))
}

/// **Au demi-bloc, quatre demi-cases font une case** : un raster dont chaque
/// case est doublée donne exactement les cases du raster au bloc, toutes
/// pleines — sur un mur, sur un sol, pour poser comme pour graver.
#[test]
fn au_demi_bloc_quatre_demi_cases_font_une_case() {
    let r = raster("Hi", Police::Pretendard, 7, Alignement::Gauche);
    let d = double(&r);
    let (avant, haut) = ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
    for (case, pose, graver) in [
        ([10, 64, 10], [10, 64, 11], false),
        ([10, 64, 10], [10, 64, 9], false),
        ([10, 64, 10], [11, 64, 10], true),
        ([10, 64, 10], [10, 65, 10], false),
    ] {
        let p = placer_texte(bp(case), bp(pose), avant, haut, graver, 2).unwrap();
        let (b, e) = p.cases(&r, Height::MODERNE).unwrap();
        let q = PlacementTexte { demi: true, ..p };
        let (bh, h) = q.huitiemes(&d, Height::MODERNE).unwrap();
        assert_eq!(bh, b, "{case:?} → {pose:?}");
        assert_eq!(h.cases(), &e);
        assert_eq!(
            h.bord().count(),
            0,
            "des demi-cases par quatre font des cases pleines"
        );
        assert_eq!(q.boite(&d), p.boite(&r));
        // L'aperçu : le coin d'une demi-case paire est celui de la case.
        for (u, v) in [(0, 0), (3, -2), (-1, 5)] {
            assert_eq!(
                q.coin(2 * u, 2 * v, 0.5),
                p.coin(u, v, 0.5),
                "{case:?} ({u}, {v})"
            );
        }
    }
}

/// **Une demi-case est un quart de la face du bloc, sur toute son
/// épaisseur**, du bon côté : la demi-case en haut à gauche d'un texte lu
/// depuis le sud (droite = +X, haut = +Y) est le huitième x bas, y haut, sur
/// les deux moitiés de z ; lu depuis le nord (droite = −X), c'est x haut.
#[test]
fn une_demi_case_est_un_quart_de_face_du_bon_cote() {
    use tf_ops::huitiemes::bit;
    let (avant, haut) = ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
    // La demi-case (0, −2) : colonne gauche, rangée du HAUT de la case (0, −1).
    let un = Raster::depuis_cases([[0, -2]]);
    let sud = placer_texte(bp([0, 64, 0]), bp([0, 64, 1]), avant, haut, false, 1).unwrap();
    let sud = PlacementTexte { demi: true, ..sud };
    let (_, h) = sud.huitiemes(&un, Height::MODERNE).unwrap();
    let c = sud.case(0, -1, 0).unwrap();
    assert_eq!(h.masque(c), bit(0, 1, 0) | bit(0, 1, 1), "face sud");
    let nord = placer_texte(bp([0, 64, 0]), bp([0, 64, -1]), avant, haut, false, 1).unwrap();
    let nord = PlacementTexte { demi: true, ..nord };
    let (_, h) = nord.huitiemes(&un, Height::MODERNE).unwrap();
    let c = nord.case(0, -1, 0).unwrap();
    assert_eq!(
        h.masque(c),
        bit(1, 1, 0) | bit(1, 1, 1),
        "face nord : la droite est −X"
    );
    // La rangée du bas de la case (0, −1) : y = −1 → la moitié basse.
    let bas = Raster::depuis_cases([[0, -1], [1, -1]]);
    let (_, h) = sud.huitiemes(&bas, Height::MODERNE).unwrap();
    assert_eq!(
        h.masque(sud.case(0, -1, 0).unwrap()),
        0x0F,
        "une dalle du bas"
    );
}

/// **L'outil écrit en formes au demi-bloc, et grave au bloc** : « Lettres au
/// demi-bloc » fait partir « Poser en formes » avec la famille du bloc en
/// main et un placement en demi-blocs ; la gravure reste au bloc, son raster
/// à lui, et peint de l'air.
#[test]
fn le_texte_en_formes_ecrit_au_demi_bloc_et_grave_au_bloc() {
    let mut e = texte_sur_un_mur();
    let (classique, _) = match e.poser_texte(false).unwrap() {
        Commande::Geste { trace, .. } => trace.cases().unwrap(),
        autre => panic!("{autre:?}"),
    };
    e.reglage_texte.en_formes = true;
    let c = e.poser_texte(false).expect("écrire en formes");
    let Commande::Geste {
        op, params, trace, ..
    } = &c
    else {
        panic!("{c:?}")
    };
    assert_eq!(*op, "poser-formes");
    assert_eq!(
        params.get("matiere"),
        Some(&Valeur::Texte("minecraft:stone".into()))
    );
    let Trace::Texte {
        placement, raster, ..
    } = trace
    else {
        panic!("{trace:?}")
    };
    assert!(placement.demi);
    // L'aperçu lit le même placement, au demi-bloc — pour écrire comme pour
    // graver, le raster en main étant en demi-blocs.
    assert!(e.placement_de_texte(false).unwrap().demi);
    assert!(e.placement_de_texte(true).unwrap().demi);
    let (b, forme) = trace.cases().unwrap();
    assert!(matches!(forme, tf_ops::Forme::Huitiemes(_)), "{forme:?}");
    // La même taille de lettres : une capitale de 10 blocs, à une case près.
    assert!(
        (b.max.y - b.min.y - (classique.max.y - classique.min.y)).abs() <= 1,
        "{b:?} / {classique:?}"
    );
    assert!(
        raster.hauteur > 18,
        "le raster est deux fois plus fin : {}",
        raster.hauteur
    );
    let c = e.poser_texte(true).expect("graver");
    let Commande::Geste { op, trace, .. } = &c else {
        panic!("{c:?}")
    };
    assert_eq!(*op, "peindre");
    let Trace::Texte { placement, .. } = trace else {
        panic!("{trace:?}")
    };
    assert!(!placement.demi, "la gravure reste au bloc");
}
