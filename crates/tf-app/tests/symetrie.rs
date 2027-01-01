//! **La symétrie dans la coque** — le *Setup Symmetry* d'Axiom.
//!
//! Ce qu'elle doit VOULOIR DIRE, et chacun se casse sans bruit : le nœud
//! tombe SUR la face visée, à l'une de ses neuf positions ; un réglage qui ne
//! tiendrait pas n'est jamais pris, et un geste qui ne pourrait pas se
//! répéter n'est jamais posé seul ; seuls les gestes d'outil se répètent —
//! jamais « Appliquer à la sélection » ; et l'aperçu montre les cases que le
//! moteur écrira, croisé à `Symetrie::case`, pas recopié.

use std::collections::BTreeSet;

use tf_app::etat::{Etat, Outil};
use tf_app::gestes::{
    self, noeud_de_symetrie, nom_du_noeud, Action, OutilSelection, ReglageSymetrie, Touche,
};
use tf_app::moteur::Commande;
use tf_app::scene::{
    contour_vise, images_de_symetrie, symetrie_dans_la_vue, SEGMENTS_D_IMAGES_MAX,
};
use tf_ops::Image;
use tf_render::controles::Mode;
use tf_render::Lignes;
use tf_world::coords::BlockPos;

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn en_conception(o: Outil) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = Mode::Conception;
    e.choisir_outil(o);
    e
}

/// Un réglage posé, allumé.
fn reglage(centre: [i64; 3], mx: bool, mz: bool, ordre: u8) -> ReglageSymetrie {
    ReglageSymetrie {
        centre: Some(centre),
        active: true,
        miroir_x: mx,
        miroir_z: mz,
        ordre,
    }
}

// ── le nœud sous la souris ──────────────────────────────────────────────────

/// **Le nœud est SUR la face visée** — à l'une de ses NEUF positions : son
/// milieu, ceux de ses quatre arêtes, ses quatre coins. Sur l'axe de la face,
/// son plan exact ; sur les deux autres, dans le carré de la face. Pour les
/// six faces, et des deux côtés de l'origine : un plancher oublié décalerait
/// tout nœud négatif d'un demi-bloc.
#[test]
fn le_noeud_tombe_sur_la_face_visee_a_neuf_positions() {
    let fractions = [0.05f32, 0.5, 0.95];
    for case in [[3, 10, -4], [-7, -60, 12], [0, 0, 0]] {
        for axe in 0..3 {
            for positif in [false, true] {
                let mut vus = BTreeSet::new();
                for &fu in &fractions {
                    for &fv in &fractions {
                        let mut point = [0f32; 3];
                        let mut libres = (0..3).filter(|&k| k != axe);
                        let (u, v) = (libres.next().unwrap(), libres.next().unwrap());
                        point[axe] = case[axe] as f32 + if positif { 1.0 } else { 0.0 };
                        point[u] = case[u] as f32 + fu;
                        point[v] = case[v] as f32 + fv;
                        let n = noeud_de_symetrie(case, Some((axe, positif)), point);
                        let plan = 2 * case[axe] as i64 + if positif { 2 } else { 0 };
                        assert_eq!(n[axe], plan, "le plan de la face, {case:?} {axe} {positif}");
                        for k in [u, v] {
                            let d = n[k] - 2 * case[k] as i64;
                            assert!((0..=2).contains(&d), "{n:?} hors de la face");
                        }
                        vus.insert(n);
                    }
                }
                assert_eq!(vus.len(), 9, "neuf positions distinctes par face");
            }
        }
    }
}

/// Le milieu de la face dans sa moitié CENTRALE, le bord au-delà — et un
/// point qu'un arrondi ferait sortir de la case ne désigne pas la voisine.
#[test]
fn le_noeud_se_range_par_quart_de_bloc() {
    let haut = Some((1, true));
    let n = |fx: f32, fz: f32| noeud_de_symetrie([0, 0, 0], haut, [fx, 1.0, fz]);
    assert_eq!(n(0.5, 0.5), [1, 2, 1], "le milieu de la face");
    assert_eq!(n(0.26, 0.74), [1, 2, 1]);
    assert_eq!(n(0.24, 0.5), [0, 2, 1], "le milieu de l'arête ouest");
    assert_eq!(n(0.76, 0.5), [2, 2, 1], "le milieu de l'arête est");
    assert_eq!(n(0.1, 0.9), [0, 2, 2], "le coin sud-ouest");
    assert_eq!(
        n(-0.0001, 1.0001),
        [0, 2, 2],
        "un arrondi reste sur la case"
    );
    // Sans face — un rayon parti de l'intérieur d'un solide —, le milieu de
    // la case.
    assert_eq!(noeud_de_symetrie([-3, 5, 2], None, [0.0; 3]), [-5, 11, 5]);
}

/// Un nœud s'écrit en blocs, demi-blocs compris — et −0,5 n'est pas −1,5.
#[test]
fn un_noeud_s_ecrit_en_blocs() {
    assert_eq!(nom_du_noeud([21, 128, -1]), "10,5 · 64 · -0,5");
    assert_eq!(nom_du_noeud([-3, 0, 4]), "-1,5 · 0 · 2");
    assert_eq!(nom_du_noeud([0, -128, -6]), "0 · -64 · -3");
}

// ── le réglage ──────────────────────────────────────────────────────────────

/// **La symétrie que les gestes reçoivent** : aucune sans nœud, éteinte, ou
/// quand elle ne répète rien ; une erreur quand le réglage ne tient pas.
#[test]
fn la_symetrie_n_existe_qu_avec_un_noeud_allume_qui_repete() {
    let d = ReglageSymetrie::default();
    assert!(d.symetrie().is_none(), "sans nœud");
    assert!(d.verifier().is_ok(), "sans nœud, tout tient");
    assert_eq!(
        (d.miroir_x, d.miroir_z, d.ordre, d.active),
        (true, false, 1, true)
    );

    let r = reglage([1, 0, 1], true, false, 1);
    let s = r.symetrie().unwrap().unwrap();
    assert_eq!(s.nombre(), 2);
    assert_eq!(s.centre(), [1, 0, 1]);
    assert!(
        ReglageSymetrie { active: false, ..r }.symetrie().is_none(),
        "éteinte"
    );
    assert!(
        reglage([1, 0, 1], false, false, 1).symetrie().is_none(),
        "rien à répéter"
    );

    // Au milieu d'une arête, le quart de tour ne tombe pas sur la grille.
    let r = reglage([1, 0, 0], false, false, 4);
    assert!(r.verifier().unwrap_err().contains("arête"));
    assert!(r.symetrie().unwrap().is_err(), "dit, pas tu");
}

/// Le nombre d'exemplaires d'un geste : ce que le GROUPE engendre, nœud posé
/// ou non — deux miroirs font le demi-tour, un miroir et le quart les huit.
#[test]
fn le_nombre_est_celui_du_groupe() {
    let cas = [
        ((false, false, 1), 1),
        ((true, false, 1), 2),
        ((false, true, 1), 2),
        ((true, true, 1), 4),
        ((false, false, 2), 2),
        ((true, true, 2), 4),
        ((false, false, 4), 4),
        ((true, false, 4), 8),
        ((true, true, 4), 8),
    ];
    for ((mx, mz, ordre), n) in cas {
        let r = ReglageSymetrie {
            miroir_x: mx,
            miroir_z: mz,
            ordre,
            ..ReglageSymetrie::default()
        };
        assert_eq!(r.nombre(), n, "{mx} {mz} {ordre}");
        assert_eq!(
            reglage([3, 0, 3], mx, mz, ordre)
                .symetrie()
                .map(|s| s.unwrap().nombre()),
            (n > 1).then_some(n),
            "le réglage et la symétrie disent le même nombre"
        );
    }
    for (r, mots) in [
        (
            reglage([1, 0, 1], true, false, 4),
            "miroir est-ouest + quart de tour · ×8",
        ),
        (
            reglage([1, 0, 1], false, true, 2),
            "miroir nord-sud + demi-tour · ×4",
        ),
        (reglage([1, 0, 1], true, true, 1), "deux miroirs · ×4"),
        (reglage([1, 0, 1], false, false, 2), "demi-tour · ×2"),
        (reglage([1, 0, 1], false, false, 1), "rien à répéter"),
    ] {
        assert_eq!(r.resume(), mots);
    }
}

/// **Ctrl+R parcourt aucune → demi-tour → quart → aucune**, et SAUTE le
/// quart là où il ne tiendrait pas — en le disant : rester bloqué sur un
/// refus ferait croire la touche cassée.
#[test]
fn la_rotation_suivante_saute_le_quart_impossible() {
    let mut r = reglage([1, 0, 1], false, false, 1);
    let mut vus = Vec::new();
    for _ in 0..4 {
        assert!(!r.rotation_suivante(), "rien à sauter au milieu d'un bloc");
        vus.push(r.ordre);
    }
    assert_eq!(vus, [2, 4, 1, 2]);

    let mut r = reglage([1, 0, 0], false, false, 2);
    assert!(r.rotation_suivante(), "le quart est sauté, et c'est dit");
    assert_eq!(r.ordre, 1);
    assert!(r.verifier().is_ok());
}

/// Ctrl+M parcourt les quatre combinaisons de miroirs, et revient.
#[test]
fn les_miroirs_suivants_font_le_tour() {
    let mut r = ReglageSymetrie::default();
    let mut vus = BTreeSet::new();
    for _ in 0..4 {
        vus.insert((r.miroir_x, r.miroir_z));
        r.miroirs_suivants();
    }
    assert_eq!(vus.len(), 4);
    assert_eq!((r.miroir_x, r.miroir_z), (true, false), "le tour complet");
}

/// **Le réglage TAPÉ de la capture** : ce qui est écrit, ou un refus qui le
/// nomme — jamais un autre réglage.
#[test]
fn un_reglage_tape_se_lit_ou_se_refuse() {
    let r = ReglageSymetrie::depuis_texte("10.5,64,-3").unwrap();
    assert_eq!(r.centre, Some([21, 128, -6]));
    assert_eq!(
        (r.miroir_x, r.miroir_z, r.ordre),
        (true, false, 1),
        "par défaut"
    );
    let r = ReglageSymetrie::depuis_texte("0.5 -10 0.5 x z 4").unwrap();
    assert_eq!(
        (r.centre, r.miroir_x, r.miroir_z, r.ordre),
        (Some([1, -20, 1]), true, true, 4)
    );
    let r = ReglageSymetrie::depuis_texte("0,0,0 z").unwrap();
    assert_eq!((r.miroir_x, r.miroir_z), (false, true));
    assert!(
        !ReglageSymetrie::depuis_texte("1 2 3 eteinte")
            .unwrap()
            .active
    );
    for (faux, mot) in [
        ("1,2", "manque z"),
        ("a,0,0", "« a »"),
        ("10.3,0,0", "demi-bloc"),
        ("0,0,0 y", "« y »"),
        ("0.5,0,0 4", "arête"),
    ] {
        let e = ReglageSymetrie::depuis_texte(faux).unwrap_err();
        assert!(e.contains(mot), "{faux} : {e}");
    }
}

// ── l'état ──────────────────────────────────────────────────────────────────

/// Ctrl+E prend l'outil : E comme « en miroir ».
#[test]
fn ctrl_e_prend_la_symetrie() {
    assert_eq!(
        gestes::action(Touche::Lettre('e'), true),
        Some(Action::Outil(Outil::Symetrie))
    );
    assert_eq!(Outil::Symetrie.nom(), "Symétrie");
}

/// **Le clic pose le nœud que la souris désigne**, et allume la symétrie ;
/// sans rien sous le curseur, il ne pose rien et le dit ; le clic droit le
/// retire et garde les miroirs pour le prochain.
#[test]
fn le_clic_pose_le_noeud_et_le_droit_le_retire() {
    let mut e = en_conception(Outil::Symetrie);
    e.cliquer_symetrie();
    assert_eq!(e.symetrie.centre, None);
    assert!(e.message.contains("rien sous le curseur"), "{}", e.message);

    e.symetrie.active = false;
    e.symetrie.miroir_z = true;
    e.vise.noeud = Some([21, 128, -1]);
    e.cliquer_symetrie();
    assert_eq!(e.symetrie.centre, Some([21, 128, -1]));
    assert!(e.symetrie.active, "poser le nœud l'allume");
    assert!(e.message.contains("10,5 · 64 · -0,5"), "{}", e.message);

    e.retirer_noeud_symetrie();
    assert_eq!(e.symetrie.centre, None);
    assert!(e.symetrie.miroir_z, "les miroirs restent");
}

/// **Un nœud qui ne tiendrait pas n'est pas pris** : le quart de tour réglé,
/// un clic au milieu d'une arête garde l'ancien nœud — le geste suivant
/// l'aurait refusé, trop tard pour dire pourquoi.
#[test]
fn un_noeud_qui_ne_tient_pas_n_est_pas_pris() {
    let mut e = en_conception(Outil::Symetrie);
    e.vise.noeud = Some([1, 0, 1]);
    e.cliquer_symetrie();
    assert!(e.regler_symetrie(reglage([1, 0, 1], false, false, 4)));
    e.vise.noeud = Some([2, 0, 1]);
    e.cliquer_symetrie();
    assert_eq!(e.symetrie.centre, Some([1, 0, 1]), "l'ancien nœud reste");
    assert!(e.message.contains("arête"), "{}", e.message);
}

/// **Ctrl+R et Ctrl+M règlent la symétrie quand elle est EN MAIN** — et
/// seulement : ailleurs ils tournent la sélection, comme avant.
#[test]
fn ctrl_r_et_ctrl_m_reglent_la_symetrie_en_main() {
    let mut e = en_conception(Outil::Symetrie);
    e.regler_symetrie(reglage([1, 0, 1], true, false, 1));
    e.agir(Action::Tourner);
    assert_eq!(e.symetrie.ordre, 2);
    assert!(e.demande.is_none(), "rien ne part au moteur");
    e.agir(Action::Retourner);
    assert_eq!((e.symetrie.miroir_x, e.symetrie.miroir_z), (false, true));
    assert!(e.demande.is_none());

    let mut e = en_conception(Outil::Poser);
    e.regler_symetrie(reglage([1, 0, 1], true, false, 1));
    e.selection.poser_coin1(p(0, 0, 0));
    e.selection.poser_coin2(p(3, 2, 1));
    let avant = e.symetrie;
    e.agir(Action::Tourner);
    assert_eq!(e.symetrie, avant, "un autre outil ne la touche pas");
    assert!(
        matches!(e.demande, Some(Commande::Pivoter { .. })),
        "il tourne la sélection : {:?}",
        e.demande
    );
}

/// **Un geste d'outil se répète ; « Appliquer à la sélection », jamais.** Le
/// geste part enveloppé, la commande intérieure intacte ; éteinte, la même
/// commande part nue.
#[test]
fn seuls_les_gestes_d_outil_se_repetent() {
    let mut e = en_conception(Outil::Poser);
    e.vise.case = Some(p(4, 0, 4));
    e.vise.pose = Some(p(4, 1, 4));
    e.vise.sur_le_plan = false;
    let nue = e.poser_un_bloc().expect("une case");
    assert!(matches!(nue, Commande::Appliquer { .. }), "{nue:?}");

    e.regler_symetrie(reglage([1, 0, 1], true, true, 1));
    let Some(Commande::Symetrique { commande, symetrie }) = e.poser_un_bloc() else {
        panic!("le geste n'est pas répété")
    };
    // `Commande` ne se compare pas : son rendu `Debug` porte tous ses champs.
    assert_eq!(
        format!("{commande:?}"),
        format!("{nue:?}"),
        "la commande intérieure est la même"
    );
    assert_eq!(symetrie.nombre(), 4);
    let Some(Commande::Symetrique { .. }) = e.casser_un_bloc() else {
        panic!("casser se répète aussi")
    };

    e.selection.poser_coin1(p(0, 0, 0));
    e.selection.poser_coin2(p(3, 2, 1));
    let a = e.demande_operation().expect("une sélection");
    assert!(
        matches!(a, Commande::Appliquer { .. }),
        "« Appliquer à la sélection » ne se répète pas : {a:?}"
    );

    e.symetrie.active = false;
    assert_eq!(
        format!("{:?}", e.poser_un_bloc()),
        format!("{:?}", Some(nue)),
        "éteinte, le geste part nu"
    );
}

/// **Un réglage qui ne tient pas REFUSE le geste** plutôt que de le poser
/// seul : un geste sans ses images serait asymétrique en silence.
#[test]
fn un_reglage_casse_refuse_le_geste() {
    let mut e = en_conception(Outil::Poser);
    e.vise.case = Some(p(4, 0, 4));
    e.vise.pose = Some(p(4, 1, 4));
    // Posé à la main, sans passer par `regler_symetrie` : il ne tient pas.
    e.symetrie = reglage([1, 0, 0], false, false, 4);
    assert!(e.poser_un_bloc().is_none());
    assert!(e.message.starts_with("symétrie :"), "{}", e.message);
}

/// Un mur de 8 × 8 en x = 10, et rien d'autre — le monde du geste.
fn mur(c: [i32; 3]) -> bool {
    c[0] == 10 && (0..8).contains(&c[1]) && (0..8).contains(&c[2])
}

/// **Le geste de l'outil `o`, de l'état à la commande**, l'œil à l'ouest du
/// mur et la souris au milieu : `None` pour un outil dont ce test ne connaît
/// pas le geste.
fn geste(o: Outil, active: bool) -> Option<Option<Commande>> {
    use tf_app::gestes::But;
    let mut e = en_conception(o);
    e.plan.y = 10;
    e.symetrie = ReglageSymetrie {
        active,
        ..reglage([1, 0, 1], true, true, 1)
    };
    let face_au_mur = tf_render::Camera {
        oeil: [0.5, 4.5, 4.5],
        cible: [1.5, 4.5, 4.5],
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    };
    e.relever_vise(&face_au_mur, 1.0, Some([0.0, 0.0]), 64.0, &mur);
    assert_eq!(e.vise.case, Some(p(10, 4, 4)), "le mur est visé");
    Some(match o {
        Outil::Poser => e.poser_un_bloc(),
        Outil::Casser => e.casser_un_bloc(),
        Outil::Extruder => {
            let plein = |q: BlockPos| mur([q.x, q.y, q.z]);
            e.relever_face(1, |c, d, r| {
                tf_ops::extrusion::face(c, d, &plein, &|q| !plein(q), r.limite)
            });
            let f = e.face_survolee.clone().expect("la face du mur");
            e.demande_extrusion(&f, 1)
        }
        Outil::Peindre => {
            let bloc = "minecraft:stone".into();
            assert!(e.commencer_trait(But::Peinture { bloc }, false));
            e.finir_trait(false)
        }
        Outil::Degrade => {
            e.degrade.depart = Some(p(0, 0, 0));
            assert!(e.cliquer_degrade(false, false), "{}", e.message);
            e.finir_trait(false)
        }
        Outil::Bruit => {
            assert!(e.cliquer_bruit(false), "{}", e.message);
            e.finir_trait(false)
        }
        Outil::PotDePeinture => e.remplir_ici(false),
        Outil::Sculpter => {
            assert!(e.commencer_sculpture(false, false), "{}", e.message);
            e.finir_trait(false)
        }
        Outil::Relief => {
            assert!(e.commencer_relief(false, false), "{}", e.message);
            e.finir_trait(false)
        }
        Outil::Pente => {
            e.pente.depart = Some(p(0, 0, 0));
            assert!(e.cliquer_pente(false, false), "{}", e.message);
            e.finir_trait(false)
        }
        Outil::Forme => e.poser_forme(false),
        Outil::Texte => {
            e.reglage_texte.texte = "H".into();
            e.poser_texte(false)
        }
        Outil::Chemin => {
            e.noeuds_chemin = vec![p(9, 4, 4), p(9, 4, 0)];
            e.poser_chemin()
        }
        // Le volume : une face tracée sur le mur visé, fermée, tirée d'une
        // couche.
        Outil::Volume => {
            assert!(e.cliquer_volume().is_none(), "{}", e.message);
            e.polyligne.points = vec![[4, 4], [6, 4], [6, 6]];
            e.agir(Action::Finir);
            e.volume_en_main
                .poussee
                .as_mut()
                .unwrap_or_else(|| panic!("{}", e.message))
                .couches = 1;
            e.poser_volume()
        }
        // Suivre : le profil qu'est la sélection, balayé le long d'un tracé
        // qui le longe.
        Outil::Suivre => {
            e.selection.poser_coin1(p(0, 4, 0));
            e.selection.poser_coin2(p(0, 6, 3));
            e.polyligne.points = vec![[0, 0], [8, 0]];
            e.finir_trace(false)
        }
        // Un élément TYPÉ : son document ne sait pas ce qu'est un mur « en
        // miroir ».
        Outil::Mur => {
            e.polyligne.points = vec![[0, 0], [5, 0]];
            e.finir_trace(false)
        }
        _ => return None,
    })
}

/// **Ce que l'aperçu promet, le geste le fait** — dans les deux sens.
/// `Outil::repete_en_symetrie` décide des images dans la vue et de la
/// pastille ; `Etat::symetriser` de ce qui part au moteur. Deux décisions
/// sur le même fait : un outil qui montrerait ses images sans les poser
/// mentirait, et un outil répété sans aperçu peindrait en double sans le
/// dire. Chaque outil fait donc son geste : répété, il part enveloppé, sa
/// commande intérieure celle qu'il enverrait éteinte ; un élément typé part
/// nu. Un outil répété dont ce test ne connaît pas le geste le fait rougir.
#[test]
fn ce_que_l_apercu_promet_le_geste_le_fait() {
    for o in Outil::TOUS {
        let Some(allumee) = geste(o, true) else {
            assert!(
                !o.repete_en_symetrie(),
                "{o:?} se répète, et ce test ne sait pas faire son geste"
            );
            continue;
        };
        let nue = geste(o, false)
            .unwrap()
            .unwrap_or_else(|| panic!("{o:?} : rien"));
        let allumee = allumee.unwrap_or_else(|| panic!("{o:?} : rien en symétrie"));
        match allumee {
            Commande::Symetrique { commande, symetrie } => {
                assert!(o.repete_en_symetrie(), "{o:?} se répète sans aperçu");
                assert_eq!(symetrie.nombre(), 4, "{o:?}");
                assert_eq!(format!("{commande:?}"), format!("{nue:?}"), "{o:?}");
            }
            c => {
                assert!(!o.repete_en_symetrie(), "{o:?} ne se répète pas : {c:?}");
                assert_eq!(format!("{c:?}"), format!("{nue:?}"), "{o:?}");
            }
        }
    }
}

// ── la vue ──────────────────────────────────────────────────────────────────

/// Un segment sans sens, arrondi au millième : deux tracés qui décrivent les
/// mêmes arêtes se comparent comme des ensembles.
type Segment = ([i64; 3], [i64; 3]);

fn segments(l: &Lignes) -> BTreeSet<Segment> {
    let q = |v: [f32; 3]| v.map(|c| (c * 1000.0).round() as i64);
    l.sommets
        .chunks_exact(2)
        .map(|s| {
            let (a, b) = (q(s[0].position), q(s[1].position));
            (a.min(b), a.max(b))
        })
        .collect()
}

/// **L'image du bloc visé est le contour de la case que le moteur écrira** —
/// croisé à `Symetrie::case`, pour chaque image du groupe le plus riche et
/// des deux côtés de l'origine. L'aperçu se DÉRIVE des coins du moteur : s'il
/// glissait d'un bloc, on peindrait ici et on verrait là.
#[test]
fn l_image_du_bloc_vise_est_la_case_que_le_moteur_ecrira() {
    for centre in [[25, 0, 31], [-13, 0, 7], [0, 0, 0]] {
        let mut e = en_conception(Outil::Peindre);
        e.regler_symetrie(reglage(centre, true, false, 4));
        let s = e.symetrie.symetrie().unwrap().unwrap();
        for q in [p(3, 10, -4), p(-20, 0, 15)] {
            let vise = contour_vise(Some(q));
            let images = images_de_symetrie(&e, &[&vise]);
            let mut attendu = BTreeSet::new();
            for &im in s.images() {
                if im != Image::IDENTITE {
                    attendu.extend(segments(&contour_vise(Some(s.case(im, q)))));
                }
            }
            assert_eq!(segments(&images), attendu, "autour de {centre:?}, {q:?}");
        }
    }
}

/// **Pas d'images pour un geste qui ne se répète pas** — en Édition, pour un
/// outil que la symétrie ne répète pas, ou éteinte : un aperçu qui montrerait
/// des images mentirait.
#[test]
fn pas_d_images_pour_ce_qui_ne_se_repete_pas() {
    let vise = contour_vise(Some(p(3, 0, 3)));
    let mut e = en_conception(Outil::Mur);
    e.regler_symetrie(reglage([1, 0, 1], true, false, 1));
    assert!(images_de_symetrie(&e, &[&vise]).is_empty(), "un mur typé");
    e.choisir_outil(Outil::Peindre);
    assert!(!images_de_symetrie(&e, &[&vise]).is_empty());
    e.choisir_selection(OutilSelection::Boite);
    assert!(
        images_de_symetrie(&e, &[&vise]).is_empty(),
        "un outil de sélection en main"
    );
    e.choisir_outil(Outil::Peindre);
    e.symetrie.active = false;
    assert!(images_de_symetrie(&e, &[&vise]).is_empty(), "éteinte");
}

/// **Au-delà du plafond, une image se réduit à la BOÎTE de l'aperçu** — celle
/// que l'image de l'aperçu entier aurait.
#[test]
fn un_apercu_trop_lourd_se_reduit_a_sa_boite() {
    // `n` segments verticaux, de x = 0 à 96 — une boîte (0..96, 0..3, 2).
    let lourd = |n: usize| {
        let mut l = Lignes::new();
        for k in 0..n {
            let x = (k % 97) as f32;
            l.segment(
                [x, 0.0, 2.0],
                [x, 3.0, 2.0],
                tf_render::rgba(255, 196, 64, 255),
            );
        }
        l
    };
    let mut e = en_conception(Outil::Peindre);
    e.regler_symetrie(reglage([1, 0, 1], true, false, 1));
    // **Le plafond compte les segments des IMAGES**, l'original non compris :
    // un miroir double l'aperçu, il n'en ajoute qu'UN exemplaire. Pile au
    // plafond, tout se dessine ; un segment de plus, et c'est la boîte.
    let pile = lourd(SEGMENTS_D_IMAGES_MAX);
    assert_eq!(
        images_de_symetrie(&e, &[&pile]).len(),
        SEGMENTS_D_IMAGES_MAX,
        "pile au plafond : chaque segment"
    );
    let images = images_de_symetrie(&e, &[&lourd(SEGMENTS_D_IMAGES_MAX + 1)]);
    assert_eq!(images.len(), 12, "un contour de boîte");
    // La boîte (0..96, 0..3, 2) réfléchie autour de x = 0,5 : (−95..1).
    let mut attendu = Lignes::new();
    attendu.contour([-95.0, 0.0, 2.0], [1.0, 3.0, 2.0], 0);
    assert_eq!(segments(&images), segments(&attendu));

    // Deux miroirs : TROIS images. Le plafond se partage entre elles.
    e.regler_symetrie(reglage([1, 0, 1], true, true, 1));
    let n = SEGMENTS_D_IMAGES_MAX / 3;
    assert_eq!(
        images_de_symetrie(&e, &[&lourd(n)]).len(),
        3 * n,
        "trois images qui tiennent sous le plafond : chaque segment"
    );
    assert_eq!(
        images_de_symetrie(&e, &[&lourd(n + 1)]).len(),
        3 * 12,
        "une de plus chacune : trois boîtes"
    );
}

/// **La symétrie se DESSINE** : le nœud, puis le plan de chaque miroir, l'axe
/// et le cercle cranté de la rotation — jaune allumée, grise éteinte, mais
/// toujours là ; et l'outil en main, le nœud que le clic poserait.
#[test]
fn la_symetrie_se_dessine() {
    let mut e = en_conception(Outil::Poser);
    assert!(symetrie_dans_la_vue(&e).is_empty(), "rien à dessiner");
    e.choisir_outil(Outil::Symetrie);
    e.vise.noeud = Some([21, 128, -1]);
    let l = symetrie_dans_la_vue(&e);
    assert_eq!(l.len(), 3, "la croix du nœud à poser");
    let centre = [10.5, 64.0, -0.5];
    for s in &l.sommets {
        let d: f32 = (0..3).map(|k| (s.position[k] - centre[k]).abs()).sum();
        assert!(d <= 0.3 + 1e-4, "{:?} loin du nœud", s.position);
    }

    e.vise.noeud = None;
    e.regler_symetrie(reglage([21, 128, -1], true, false, 1));
    let un = symetrie_dans_la_vue(&e);
    assert_eq!(un.len(), 3 + 6, "le nœud, un plan et ses deux médianes");
    // Hors des branches du nœud, tout est DANS le plan x = 10,5.
    for s in un.sommets.iter().skip(6) {
        assert_eq!(s.position[0], 10.5, "{:?}", s.position);
    }
    e.symetrie.miroir_z = true;
    assert_eq!(symetrie_dans_la_vue(&e).len(), 3 + 12);
    e.symetrie = reglage([21, 128, -1], false, false, 4);
    assert_eq!(
        symetrie_dans_la_vue(&e).len(),
        3 + 1 + 32 + 4,
        "l'axe, le cercle, quatre crans"
    );

    let allumee = symetrie_dans_la_vue(&e).sommets[0].couleur;
    e.symetrie.active = false;
    let eteinte = symetrie_dans_la_vue(&e);
    assert_eq!(eteinte.len(), 3 + 1 + 32 + 4, "éteinte, elle reste là");
    assert_ne!(eteinte.sommets[0].couleur, allumee, "grise, pas jaune");
    e.choisir_selection(OutilSelection::Boite);
    assert!(
        symetrie_dans_la_vue(&e).is_empty(),
        "rien ne se répète sous un outil de sélection"
    );
}
