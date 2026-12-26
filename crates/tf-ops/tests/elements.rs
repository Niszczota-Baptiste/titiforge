//! **Les éléments typés : tracer des murs d'un type, changer le type, voir
//! tous les murs suivre — et qu'UN Ctrl+Z défasse le changement.**
//!
//! Ce qui est vérifié est ce qu'aucune capture ne dirait : que le cadre et le
//! remplissage rendent EXACTEMENT le mur, case pour case ; qu'une
//! modification n'écrit que ce qui change — une fenêtre percée à la main
//! survit à un changement de hauteur — ; que retirer un mur ne troue pas son
//! voisin en coin ; et que l'annulation rend à la fois les blocs et le
//! document.
//!
//! Les cases attendues sont écrites À LA MAIN dès que c'est possible : les
//! tirer du code sous test ne prouverait que sa cohérence avec lui-même.

use tf_anvil::Interner;
use tf_bench::{region, region_en, Terrain};
use tf_ops::edition::{appliquer, copier, rejouer, Sens};
use tf_ops::elements::{
    bornes, contient, creer_type, faire, modeles, modifier, modifier_type, rendre, supprimer,
    supprimer_type, tracer, Action, Categorie, Choix, Document, Element, ErreurElement, Gabarit,
    GabaritDalle, GabaritMur, Implantation, TypeElement, ENTRAXE_MAX, HAUTEUR_MAX, POINTS_MAX,
};
use tf_ops::plan::Plan;
use tf_ops::trace;
use tf_ops::{Masque, Motif};
use tf_world::coords::{BBox, BlockPos, Height, RegionPos};
use tf_world::journal::{Genre, Journal};
use tf_world::niveau::MondeVide;
use tf_world::source::{Dimension, Folder, MemorySource, Panne};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const MONDE: Height = Height::MODERNE;
type St = Staging<MemorySource, MemorySource>;

/// Un monde VIDE : tout est de l'air, et une écriture crée ses chunks — ce
/// qu'un mur a laissé se lit donc sans terrain autour pour le cacher.
fn vide() -> St {
    Staging::new(MemorySource::new(), MemorySource::new()).avec_monde_vide(Some(MondeVide {
        data_version: 2975,
        biome: "minecraft:the_void".into(),
    }))
}

fn etat_en(st: &St, dim: &Dimension, p: BlockPos) -> String {
    let mut i = Interner::new();
    let pr = copier(st, dim, Folder::Region, &BBox::single(p), &mut i).unwrap();
    i.resolve(pr.blocs[0]).unwrap().to_string()
}

fn etat(st: &St, p: BlockPos) -> String {
    etat_en(st, &SURFACE, p)
}

fn poser_bloc(st: &St, p: BlockPos, bloc: &str, i: &mut Interner) {
    let id = i.intern(bloc);
    let plan = Plan::nouveau(Masque::Tout, Motif::Bloc(id));
    appliquer(st, &SURFACE, Folder::Region, &BBox::single(p), &plan, i).unwrap();
}

fn mur(
    remplissage: &str,
    cadre: Option<&str>,
    entraxe: u32,
    epaisseur: u32,
    hauteur: u32,
) -> Gabarit {
    Gabarit::Mur(GabaritMur {
        remplissage: remplissage.into(),
        cadre: cadre.map(Into::into),
        entraxe,
        epaisseur,
        hauteur,
    })
}

fn dalle(remplissage: &str, bordure: Option<&str>, epaisseur: u32) -> Gabarit {
    Gabarit::Dalle(GabaritDalle {
        remplissage: remplissage.into(),
        bordure: bordure.map(Into::into),
        epaisseur,
    })
}

fn type_(gabarit: Gabarit) -> TypeElement {
    TypeElement {
        id: 1,
        nom: "t".into(),
        gabarit,
    }
}

fn element_mur(points: &[[i32; 2]], ferme: bool, base: i32) -> Element {
    Element {
        id: 2,
        type_id: 1,
        dim: SURFACE,
        monde: MONDE,
        implantation: Implantation::Mur {
            points: points.to_vec(),
            ferme,
            base,
        },
    }
}

fn element_dalle(points: &[[i32; 2]], haut: i32) -> Element {
    Element {
        id: 2,
        type_id: 1,
        dim: SURFACE,
        monde: MONDE,
        implantation: Implantation::Dalle {
            points: points.to_vec(),
            haut,
        },
    }
}

fn implantation_mur(points: &[[i32; 2]], ferme: bool, base: i32) -> Implantation {
    Implantation::Mur {
        points: points.to_vec(),
        ferme,
        base,
    }
}

/// Fait une action par la seule porte qui en fait une entrée de journal.
fn fait(
    st: &St,
    journal: &mut Journal,
    action: impl FnOnce(&Document) -> Result<Action, ErreurElement>,
) -> Action {
    let (a, records) = faire(st, journal, "essai", 0, action).unwrap();
    assert!(records.is_some(), "l'action devait laisser une entrée");
    a
}

fn doc(st: &St) -> Document {
    Document::lire(st).unwrap().1
}

fn annuler(st: &St, journal: &mut Journal) {
    let (e, _) = journal.annuler().unwrap();
    rejouer(st, e, Sens::Annuler).unwrap();
}

fn refaire(st: &St, journal: &mut Journal) {
    let (e, _) = journal.refaire().unwrap();
    rejouer(st, e, Sens::Refaire).unwrap();
}

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

// ── le rendu ────────────────────────────────────────────────────────────────

#[test]
fn un_mur_sans_cadre_rend_le_trace_d_une_seule_couche() {
    let t = type_(mur("minecraft:stone", None, 0, 2, 4));
    let e = element_mur(&[[0, 0], [6, 0], [6, 5]], false, 64);
    let r = rendre(&t, &e).unwrap();
    assert_eq!(r.couches.len(), 1);
    assert_eq!(r.couches[0].0, "minecraft:stone");
    let attendu = trace::mur(&[[0, 0], [6, 0], [6, 5]], false, 64, 4, 2)
        .unwrap()
        .construire();
    assert_eq!(r.couches[0].1, attendu);
}

/// **Le colombage, écrit à la main** : un mur droit de neuf blocs, quatre de
/// haut, poteaux tous les quatre — aux deux bouts et au milieu. Le cadre est
/// les deux lisses et les trois poteaux ; le remplissage, les deux rangées du
/// milieu entre les poteaux.
#[test]
fn le_cadre_d_un_colombage_case_par_case() {
    let t = type_(mur(
        "minecraft:oak_planks",
        Some("minecraft:oak_log"),
        4,
        1,
        4,
    ));
    let r = rendre(&t, &element_mur(&[[0, 0], [8, 0]], false, 64)).unwrap();
    assert_eq!(r.couches[0].0, "minecraft:oak_log", "le cadre d'abord");
    assert_eq!(r.couches[1].0, "minecraft:oak_planks");
    for x in 0..=8 {
        for y in 64..=67 {
            let cadre = y == 64 || y == 67 || x % 4 == 0;
            let voulu = if cadre {
                "minecraft:oak_log"
            } else {
                "minecraft:oak_planks"
            };
            assert_eq!(r.bloc(p(x, y, 0)), Some(voulu), "({x}, {y})");
        }
    }
    assert_eq!(r.couches[1].1.len(), 6 * 2);
    assert_eq!(r.cases(), 9 * 4);
}

/// **Le cadre et le remplissage rendent EXACTEMENT le mur** — disjoints, et
/// leur union est le mur sans cadre — sur des tracés ouverts, fermés, en
/// biais, à toutes les épaisseurs. Un poteau qui sortirait du mur, ou un trou
/// entre les deux couches, rougit ici.
#[test]
fn cadre_et_remplissage_pavent_le_mur() {
    let traces: [(&[[i32; 2]], bool); 4] = [
        (&[[0, 0], [12, 0]], false),
        (&[[0, 0], [10, 0], [10, 7], [0, 7]], true),
        (&[[0, 0], [9, 5], [3, 11]], false),
        (&[[4, 4]], false),
    ];
    for (points, ferme) in traces {
        for epaisseur in 1..=4 {
            for entraxe in [0, 1, 3, 5] {
                for hauteur in [1, 2, 5] {
                    let avec = type_(mur("a:r", Some("a:c"), entraxe, epaisseur, hauteur));
                    let sans = type_(mur("a:r", None, entraxe, epaisseur, hauteur));
                    let e = element_mur(points, ferme, 10);
                    let r = rendre(&avec, &e).unwrap();
                    let plein = rendre(&sans, &e).unwrap().tout();
                    if let Some((_, rempli)) = r.couches.get(1) {
                        let mut inter = r.couches[0].1.clone();
                        inter.intersecter(rempli);
                        assert!(inter.is_empty(), "{points:?} e{epaisseur} x{entraxe}");
                    }
                    assert_eq!(r.tout(), plein, "{points:?} e{epaisseur} x{entraxe}");
                    // Deux lisses sur deux rangées : tout est cadre.
                    if hauteur <= 2 {
                        assert_eq!(r.couches.len(), 1, "tout est cadre");
                    }
                }
            }
        }
    }
}

/// La dalle bordée : le contour d'un rectangle de 5 × 4 fait quatorze
/// cases, l'intérieur six.
#[test]
fn la_bordure_d_une_dalle_est_son_contour() {
    let t = type_(dalle("minecraft:oak_planks", Some("minecraft:oak_log"), 1));
    let r = rendre(&t, &element_dalle(&[[0, 0], [4, 0], [4, 3], [0, 3]], 63)).unwrap();
    assert_eq!(r.couches[0].0, "minecraft:oak_log");
    assert_eq!(r.couches[0].1.len(), 14);
    assert_eq!(r.couches[1].1.len(), 6);
    for x in 0..=4 {
        for z in 0..=3 {
            let bord = x == 0 || x == 4 || z == 0 || z == 3;
            let voulu = if bord {
                "minecraft:oak_log"
            } else {
                "minecraft:oak_planks"
            };
            assert_eq!(r.bloc(p(x, 63, z)), Some(voulu), "({x}, {z})");
        }
    }
}

#[test]
fn le_rendu_s_arrete_aux_bornes_du_monde() {
    let t = type_(mur("a:r", Some("a:c"), 0, 1, 4));
    let r = rendre(&t, &element_mur(&[[0, 0], [3, 0]], false, 318)).unwrap();
    let b = r.tout().bornes().unwrap();
    assert_eq!((b.min.y, b.max.y), (318, 319), "serré au plafond");
    // La lisse du haut est au plafond, pas au-dessus.
    assert_eq!(r.bloc(p(1, 319, 0)), Some("a:c"));
    assert!(rendre(&t, &element_mur(&[[0, 0]], false, 320))
        .unwrap()
        .est_vide());

    let d = type_(dalle("a:r", None, 3));
    let r = rendre(&d, &element_dalle(&[[0, 0], [2, 0], [2, 2]], -63)).unwrap();
    let b = r.tout().bornes().unwrap();
    assert_eq!((b.min.y, b.max.y), (-64, -63), "serré au fond");
}

/// L'emprise sert à trouver les voisins SANS les rendre : elle ne doit
/// jamais être plus petite que le rendu, sinon un voisin qui touche serait
/// oublié du composite.
#[test]
fn l_emprise_contient_toujours_le_rendu() {
    let cas: Vec<(TypeElement, Element)> = vec![
        (
            type_(mur("a:r", Some("a:c"), 3, 4, 6)),
            element_mur(&[[0, 0], [9, 5], [-3, 11]], true, 60),
        ),
        (
            type_(mur("a:r", None, 0, 3, 2)),
            element_mur(&[[5, 5]], false, 318),
        ),
        (
            type_(dalle("a:r", Some("a:c"), 4)),
            element_dalle(&[[0, 0], [7, -3], [12, 9], [2, 6]], 70),
        ),
    ];
    for (t, e) in cas {
        let rendu = rendre(&t, &e).unwrap().tout().bornes().unwrap();
        let emprise = e.emprise(&t).unwrap();
        assert!(
            emprise.contains(rendu.min) && emprise.contains(rendu.max),
            "{emprise:?} ne contient pas {rendu:?}"
        );
    }
}

/// **`bornes` et `contient` disent ce que le rendu pose, sans rendre** — la
/// boîte au bloc près, et chaque case de la boîte élargie d'un bloc. C'est
/// ce que la coque croit quand elle refuse un tracé avant de l'envoyer, et
/// quand elle dit quel mur est sous le curseur.
#[test]
fn bornes_et_contient_disent_ce_que_le_rendu_pose() {
    let cas: Vec<(TypeElement, Element)> = vec![
        (
            type_(mur("a:r", Some("a:c"), 3, 2, 5)),
            element_mur(&[[0, 0], [9, 5], [-3, 11]], true, 60),
        ),
        (
            type_(mur("a:r", None, 0, 3, 4)),
            element_mur(&[[5, 5]], false, 318),
        ),
        (
            type_(mur("a:r", Some("a:c"), 0, 1, 3)),
            element_mur(&[[0, 0], [6, 0], [6, 6]], false, -64),
        ),
        (
            type_(dalle("a:r", Some("a:c"), 3)),
            element_dalle(&[[0, 0], [7, -3], [12, 9], [2, 6]], 70),
        ),
        (
            type_(dalle("a:r", None, 4)),
            element_dalle(&[[2, 2], [5, 2]], -62),
        ),
    ];
    for (t, e) in cas {
        let r = rendre(&t, &e).unwrap();
        let b = r.tout().bornes().unwrap();
        assert_eq!(bornes(&t, &e).unwrap(), Some(b), "{e:?}");
        for x in b.min.x - 1..=b.max.x + 1 {
            for y in b.min.y - 1..=b.max.y + 1 {
                for z in b.min.z - 1..=b.max.z + 1 {
                    let q = p(x, y, z);
                    assert_eq!(contient(&t, &e, q), r.bloc(q).is_some(), "{e:?} en {q:?}");
                }
            }
        }
    }
    // Hors du monde : rien à dessiner, rien de couvert.
    let (t, e) = (
        type_(mur("a:r", None, 0, 1, 4)),
        element_mur(&[[0, 0]], false, 400),
    );
    assert_eq!(bornes(&t, &e).unwrap(), None);
    assert!(!contient(&t, &e, p(0, 400, 0)));
}

#[test]
fn un_type_d_une_autre_categorie_ne_rend_rien() {
    let t = type_(dalle("a:r", None, 1));
    let r = rendre(&t, &element_mur(&[[0, 0], [3, 0]], false, 64));
    assert!(
        matches!(
            r,
            Err(ErreurElement::Categorie {
                type_: Categorie::Dalle,
                element: Categorie::Mur
            })
        ),
        "{r:?}"
    );
}

// ── les gabarits ────────────────────────────────────────────────────────────

#[test]
fn un_gabarit_se_normalise_ou_se_refuse_en_nommant_son_champ() {
    let g = mur("Stone", Some("oak_log"), 4, 1, 4).normaliser().unwrap();
    assert_eq!(
        g,
        mur("minecraft:stone", Some("minecraft:oak_log"), 4, 1, 4)
    );
    for (g, champ) in [
        (mur("a:r", None, 0, 1, 0), "hauteur"),
        (mur("a:r", None, 0, 1, HAUTEUR_MAX + 1), "hauteur"),
        (mur("a:r", None, 0, 0, 4), "épaisseur"),
        (mur("a:r", None, 0, 65, 4), "épaisseur"),
        (mur("a:r", None, ENTRAXE_MAX + 1, 1, 4), "entraxe"),
        (mur("a:r", Some(" "), 0, 1, 4), "cadre"),
        (mur("", None, 0, 1, 4), "remplissage"),
        (dalle("a:r", Some(""), 1), "bordure"),
        (dalle("a:r", None, 0), "épaisseur"),
    ] {
        let e = g.normaliser().unwrap_err();
        assert!(e.starts_with(champ), "« {e} » ne nomme pas {champ}");
    }
    assert!(mur("a:r", None, ENTRAXE_MAX, 64, HAUTEUR_MAX)
        .normaliser()
        .is_ok());
}

#[test]
fn les_modeles_sont_des_gabarits_canoniques_de_leur_categorie() {
    for c in Categorie::TOUTES {
        let m = modeles(c);
        assert!(!m.is_empty());
        for (nom, g) in m {
            assert_eq!(g.categorie(), c, "{nom}");
            assert_eq!(g.normaliser().as_ref(), Ok(&g), "{nom}");
        }
    }
}

// ── tracer ──────────────────────────────────────────────────────────────────

/// **Tracer estampe le mur EN ENTIER, l'enregistre, et un Ctrl+Z défait les
/// deux.** Le premier mur d'un modèle crée son type dans la même entrée.
#[test]
fn tracer_un_mur_l_estampe_l_enregistre_et_s_annule() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let colombage = mur("minecraft:oak_planks", Some("minecraft:oak_log"), 4, 1, 4);
    let a = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Colombage".into(),
                gabarit: colombage.clone(),
            },
            implantation_mur(&[[0, 0], [8, 0], [8, 6]], false, 64),
            MONDE,
            &mut i,
        )
    });
    assert!(a.type_cree);
    assert_eq!(a.cases, (9 + 6) * 4);
    let d = doc(&st);
    assert_eq!(d.types.len(), 1);
    assert_eq!(d.types[0].nom, "Colombage");
    assert_eq!(d.elements.len(), 1);
    assert_eq!(d.elements[0].type_id, d.types[0].id);
    // Le monde porte le rendu, case par case.
    let r = rendre(&d.types[0], &d.elements[0]).unwrap();
    for (bloc, cases) in &r.couches {
        for c in cases.cases() {
            assert_eq!(&etat(&st, c), bloc, "{c:?}");
        }
    }
    assert_eq!(etat(&st, p(0, 64, 0)), "minecraft:oak_log");
    assert_eq!(etat(&st, p(1, 65, 0)), "minecraft:oak_planks");
    assert_eq!(etat(&st, p(1, 68, 0)), "minecraft:air", "rien au-dessus");

    annuler(&st, &mut j);
    assert_eq!(doc(&st), Document::default(), "le document revient vide");
    assert_eq!(etat(&st, p(0, 64, 0)), "minecraft:air");
    refaire(&st, &mut j);
    assert_eq!(doc(&st).elements.len(), 1);
    assert_eq!(etat(&st, p(0, 64, 0)), "minecraft:oak_log");
}

/// **L'entrée de journal suffit à redessiner le mur** : ses `params` sont un
/// extrait au format du document — le type et l'élément —, et leur rendu est
/// exactement ce que le monde a reçu.
#[test]
fn les_params_du_journal_suffisent_a_redessiner() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Muraille".into(),
                gabarit: mur(
                    "minecraft:cobblestone",
                    Some("minecraft:stone_bricks"),
                    3,
                    3,
                    5,
                ),
            },
            implantation_mur(&[[0, 0], [10, 0], [10, 10]], false, 70),
            MONDE,
            &mut i,
        )
    });
    let Genre::Operation { params, op, .. } = &j.entrees()[0].genre else {
        panic!()
    };
    assert_eq!(op, "element");
    let extrait = Document::decoder(params).unwrap();
    assert_eq!((extrait.types.len(), extrait.elements.len()), (1, 1));
    let r = rendre(&extrait.types[0], &extrait.elements[0]).unwrap();
    assert!(r.cases() > 0);
    for (bloc, cases) in &r.couches {
        for c in cases.cases() {
            assert_eq!(&etat(&st, c), bloc, "{c:?}");
        }
    }
}

/// **Un modèle tracé deux fois ne fait qu'un type.** La coque ne connaît le
/// numéro d'un type qu'une fois le document publié : deux murs tracés avec
/// le même modèle avant ce moment arrivent tous deux en « neuf », et le
/// second doit REPRENDRE le premier. Même nom, autre gabarit : un autre
/// type, sous un autre nom.
#[test]
fn un_modele_trace_deux_fois_ne_fait_qu_un_type() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let colombage = mur("oak_planks", Some("oak_log"), 4, 1, 4);
    let neuf = |g: &Gabarit| Choix::Nouveau {
        nom: " Colombage ".into(),
        gabarit: g.clone(),
    };
    for (k, z) in [0, 10].into_iter().enumerate() {
        let a = fait(&st, &mut j, |d| {
            tracer(
                &st,
                &SURFACE,
                d,
                neuf(&colombage),
                implantation_mur(&[[0, z], [8, z]], false, 64),
                MONDE,
                &mut i,
            )
        });
        assert_eq!(a.type_cree, k == 0, "le second tracé reprend le type");
    }
    let d = doc(&st);
    assert_eq!(d.types.len(), 1);
    assert_eq!(d.types[0].nom, "Colombage");
    assert_eq!(d.elements_de(d.types[0].id).count(), 2);
    assert_eq!(
        d.type_identique("Colombage", &colombage.normaliser().unwrap())
            .map(|t| t.id),
        Some(d.types[0].id)
    );
    assert!(
        d.type_identique("Colombage", &colombage).is_none(),
        "un gabarit non normalisé ne désigne rien : le document n'a que des formes canoniques"
    );

    let plus_haut = mur("oak_planks", Some("oak_log"), 4, 1, 6);
    let a = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            neuf(&plus_haut),
            implantation_mur(&[[0, 20], [8, 20]], false, 64),
            MONDE,
            &mut i,
        )
    });
    assert!(a.type_cree);
    let d = doc(&st);
    assert_eq!(d.type_(a.type_id).unwrap().nom, "Colombage (2)");
}

/// **L'élément sous une case est le DERNIER posé qui la couvre** — celui dont
/// le composite montre le bloc. Une autre dimension ne compte pas.
#[test]
fn l_element_sous_une_case_est_le_dernier_pose() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let pierre = mur("stone", None, 0, 1, 4);
    let neuf = || Choix::Nouveau {
        nom: "Pierre".into(),
        gabarit: pierre.clone(),
    };
    let a = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            neuf(),
            implantation_mur(&[[0, 0], [10, 0]], false, 64),
            MONDE,
            &mut i,
        )
    })
    .element
    .unwrap();
    let b = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            neuf(),
            implantation_mur(&[[5, -5], [5, 5]], false, 64),
            MONDE,
            &mut i,
        )
    })
    .element
    .unwrap();
    let d = doc(&st);
    let sous = |q: BlockPos| d.element_en(&SURFACE, q).map(|e| e.id);
    assert_eq!(sous(p(5, 65, 0)), Some(b), "le croisement est au dernier");
    assert_eq!(sous(p(1, 65, 0)), Some(a));
    assert_eq!(sous(p(5, 67, 4)), Some(b));
    assert_eq!(sous(p(5, 68, 4)), None, "au-dessus du mur");
    assert_eq!(sous(p(3, 65, 3)), None, "entre les deux");
    assert_eq!(d.element_en(&Dimension::Nether, p(1, 65, 0)), None);
}

#[test]
fn tracer_avec_un_type_existant_ne_le_recree_pas() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let a = fait(&st, &mut j, |d| {
        creer_type(d, "Pierre", &mur("stone", None, 0, 1, 3))
    });
    let t = a.type_id;
    assert_eq!(
        doc(&st).types[0].gabarit,
        mur("minecraft:stone", None, 0, 1, 3)
    );
    let b = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Existant(t),
            implantation_mur(&[[0, 0], [3, 0]], false, 64),
            MONDE,
            &mut i,
        )
    });
    assert!(!b.type_cree);
    assert_eq!(doc(&st).types.len(), 1);
    assert_eq!(etat(&st, p(3, 66, 0)), "minecraft:stone");
}

#[test]
fn tracer_refuse_ce_qui_ne_se_pose_pas_sans_rien_ecrire() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let a = fait(&st, &mut j, |d| {
        creer_type(d, "Sol", &dalle("stone", None, 1))
    });
    let sol = a.type_id;
    let refus = |choix: Choix, imp: Implantation, i: &mut Interner, j: &mut Journal| {
        faire(&st, j, "essai", 0, |d| {
            tracer(&st, &SURFACE, d, choix, imp, MONDE, i)
        })
        .unwrap_err()
    };
    let e = refus(
        Choix::Existant(sol),
        implantation_mur(&[[0, 0], [3, 0]], false, 64),
        &mut i,
        &mut j,
    );
    assert!(matches!(e, ErreurElement::Categorie { .. }), "{e}");
    let e = refus(
        Choix::Existant(99),
        implantation_mur(&[[0, 0]], false, 64),
        &mut i,
        &mut j,
    );
    assert!(matches!(e, ErreurElement::TypeInconnu(99)), "{e}");
    let e = refus(
        Choix::Existant(sol),
        Implantation::Dalle {
            points: vec![],
            haut: 63,
        },
        &mut i,
        &mut j,
    );
    assert!(matches!(e, ErreurElement::Implantation(_)), "{e}");
    let trop = vec![[0, 0]; POINTS_MAX + 1];
    let e = refus(
        Choix::Existant(sol),
        Implantation::Dalle {
            points: trop,
            haut: 63,
        },
        &mut i,
        &mut j,
    );
    assert!(matches!(e, ErreurElement::Implantation(_)), "{e}");
    let e = refus(
        Choix::Nouveau {
            nom: "x".into(),
            gabarit: mur("stone", None, 0, 1, 4),
        },
        implantation_mur(&[[0, 0], [3, 0]], false, 320),
        &mut i,
        &mut j,
    );
    assert!(matches!(e, ErreurElement::Vide), "{e}");
    // Un tracé démesuré se refuse AVANT de construire.
    let e = refus(
        Choix::Nouveau {
            nom: "x".into(),
            gabarit: mur("stone", None, 0, 1, 4),
        },
        implantation_mur(&[[0, 0], [2_000_000, 0]], false, 64),
        &mut i,
        &mut j,
    );
    assert!(matches!(e, ErreurElement::Refus(_)), "{e}");
    assert_eq!(j.entrees().len(), 1, "seule la création du type est restée");
    assert_eq!(doc(&st).elements.len(), 0);
    assert!(st.touched().is_empty(), "{:?}", st.touched());
}

/// Sur un monde qui n'est PAS vide, un tracé qui tombe dans des chunks
/// jamais générés se refuse AVANT d'écrire — en entier comme en partie : un
/// mur posé à moitié que le document annoncerait entier ferait écrire à la
/// prochaine modification de son type une différence contre des blocs qui ne
/// sont pas là.
#[test]
fn un_trace_hors_du_terrain_se_refuse_sans_rien_ecrire() {
    let src = MemorySource::new();
    // Seize chunks de côté : le terrain s'arrête en x = 255.
    src.put_region(
        SURFACE,
        Folder::Region,
        RegionPos { x: 0, z: 0 },
        region(&Terrain::petite()),
    );
    let st: St = Staging::new(src, MemorySource::new());
    let mut j = Journal::new();
    let mut i = Interner::new();
    let colombage = mur("a:r", Some("a:c"), 4, 1, 4);
    for (de, a, absents) in [
        // Entièrement dehors : deux colonnes de chunks (16 et 17), comptées UNE
        // fois — pas une par couche.
        (260, 280, 2),
        // À cheval sur le bord : une seule colonne manque.
        (250, 260, 1),
    ] {
        let r = faire(&st, &mut j, "essai", 0, |d| {
            tracer(
                &st,
                &SURFACE,
                d,
                Choix::Nouveau {
                    nom: "Colombage".into(),
                    gabarit: colombage.clone(),
                },
                implantation_mur(&[[de, 0], [a, 0]], false, 64),
                MONDE,
                &mut i,
            )
        });
        match r {
            Err(ErreurElement::HorsTerrain {
                absents: n,
                exemple,
            }) => {
                assert_eq!(n, absents, "{de} → {a}");
                assert_eq!(exemple.x, 16, "le premier chunk qui manque");
            }
            autre => panic!("{de} → {a} : {autre:?}"),
        }
    }
    assert!(j.entrees().is_empty());
    assert_eq!(doc(&st), Document::default());
    assert!(st.touched().is_empty(), "{:?}", st.touched());
    // Le même mur, du côté du terrain, se pose.
    fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Colombage".into(),
                gabarit: colombage.clone(),
            },
            implantation_mur(&[[240, 0], [250, 0]], false, 64),
            MONDE,
            &mut i,
        )
    });
    assert_eq!(etat(&st, p(240, 64, 0)), "a:c");
}

/// Dans un monde VIDE, les mêmes chunks sont CRÉÉS : le compte rendu le dit,
/// une fois par colonne — et pas une fois par couche.
#[test]
fn dans_un_monde_vide_les_chunks_se_creent_et_se_comptent_une_fois() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let a = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Colombage".into(),
                gabarit: mur("a:r", Some("a:c"), 4, 1, 4),
            },
            // Un L : sa boîte couvre quatre colonnes, le mur en touche trois.
            implantation_mur(&[[0, 0], [20, 0], [20, 20]], false, 64),
            MONDE,
            &mut i,
        )
    });
    assert_eq!(a.rapport.chunks_crees, 3);
    assert_eq!(a.rapport.chunks_absents, 0);
    assert_eq!(a.rapport.chunks_presents, 3);
}

// ── modifier un type ────────────────────────────────────────────────────────

/// Trois murs : deux du type « Pierre », un du type « Brique ». Modifier
/// « Pierre » redessine les deux siens — et pas l'autre — en UNE entrée.
fn trois_murs(st: &St, j: &mut Journal, i: &mut Interner) -> (u64, u64) {
    let pierre = fait(st, j, |d| {
        creer_type(d, "Pierre", &mur("stone", None, 0, 1, 3))
    })
    .type_id;
    let brique = fait(st, j, |d| {
        creer_type(d, "Brique", &mur("bricks", None, 0, 1, 3))
    })
    .type_id;
    for (t, points) in [
        (pierre, [[0, 0], [4, 0]]),
        (pierre, [[0, 10], [4, 10]]),
        (brique, [[0, 20], [4, 20]]),
    ] {
        fait(st, j, |d| {
            tracer(
                st,
                &SURFACE,
                d,
                Choix::Existant(t),
                implantation_mur(&points, false, 64),
                MONDE,
                i,
            )
        });
    }
    (pierre, brique)
}

#[test]
fn modifier_un_type_redessine_tous_ses_murs_et_eux_seuls() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let avant = j.entrees().len();
    let a = fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            pierre,
            "Pierre taillée",
            &mur("stone_bricks", None, 0, 1, 4),
            &mut i,
        )
    });
    assert_eq!(j.entrees().len(), avant + 1, "UNE entrée");
    assert_eq!((a.redessines, a.ailleurs), (2, 0));
    for z in [0, 10] {
        for y in 64..=67 {
            assert_eq!(
                etat(&st, p(2, y, z)),
                "minecraft:stone_bricks",
                "z {z} y {y}"
            );
        }
    }
    for y in 64..=66 {
        assert_eq!(
            etat(&st, p(2, y, 20)),
            "minecraft:bricks",
            "l'autre type n'a pas bougé"
        );
    }
    assert_eq!(etat(&st, p(2, 67, 20)), "minecraft:air");
    assert_eq!(doc(&st).type_(pierre).unwrap().nom, "Pierre taillée");

    annuler(&st, &mut j);
    for z in [0, 10] {
        assert_eq!(etat(&st, p(2, 66, z)), "minecraft:stone");
        assert_eq!(etat(&st, p(2, 67, z)), "minecraft:air");
    }
    assert_eq!(doc(&st).type_(pierre).unwrap().nom, "Pierre");
}

/// **Une modification n'écrit que ce qui CHANGE.** Une fenêtre percée à la
/// main survit à un mur qui grandit ; elle ne survit pas à un changement de
/// remplissage, qui réécrit justement ces cases — la règle des composants.
#[test]
fn une_fenetre_percee_a_la_main_survit_a_un_changement_de_hauteur() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let fenetre = p(2, 65, 0);
    poser_bloc(&st, fenetre, "minecraft:glass", &mut i);
    fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            pierre,
            "",
            &mur("stone", None, 0, 1, 5),
            &mut i,
        )
    });
    assert_eq!(etat(&st, fenetre), "minecraft:glass", "la fenêtre reste");
    assert_eq!(etat(&st, p(2, 68, 0)), "minecraft:stone", "le mur a grandi");
    fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            pierre,
            "",
            &mur("andesite", None, 0, 1, 5),
            &mut i,
        )
    });
    assert_eq!(
        etat(&st, fenetre),
        "minecraft:andesite",
        "le remplissage la réécrit"
    );
}

#[test]
fn un_mur_qui_raccourcit_rend_l_air() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            pierre,
            "",
            &mur("stone", None, 0, 1, 1),
            &mut i,
        )
    });
    assert_eq!(etat(&st, p(2, 64, 0)), "minecraft:stone");
    assert_eq!(etat(&st, p(2, 65, 0)), "minecraft:air");
    assert_eq!(etat(&st, p(2, 66, 10)), "minecraft:air");
}

/// Un nom seul ne redessine rien : l'entrée ne porte que le document.
#[test]
fn renommer_un_type_n_ecrit_aucun_bloc() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let a = fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            pierre,
            "Granit",
            &mur("stone", None, 0, 1, 3),
            &mut i,
        )
    });
    assert!(a.rapport.patches.is_empty());
    assert_eq!(a.redessines, 0);
    assert_eq!(doc(&st).type_(pierre).unwrap().nom, "Granit");
    // Et un type identique, nom compris, ne laisse AUCUNE entrée.
    let (_, records) = faire(&st, &mut j, "essai", 0, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            pierre,
            "Granit",
            &mur("stone", None, 0, 1, 3),
            &mut i,
        )
    })
    .unwrap();
    assert!(records.is_none());
}

#[test]
fn un_type_ne_change_pas_de_categorie() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let e = faire(&st, &mut j, "essai", 0, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            pierre,
            "",
            &dalle("stone", None, 1),
            &mut i,
        )
    })
    .unwrap_err();
    assert!(matches!(e, ErreurElement::Categorie { .. }), "{e}");
}

// ── le composite ────────────────────────────────────────────────────────────

/// Deux murs en L qui partagent leur coin : A (pierre) puis B (brique). Le
/// coin montre B, le dernier posé.
fn coin(st: &St, j: &mut Journal, i: &mut Interner) -> (u64, u64, u64, u64) {
    let ta = fait(st, j, |d| creer_type(d, "A", &mur("stone", None, 0, 1, 2))).type_id;
    let tb = fait(st, j, |d| creer_type(d, "B", &mur("bricks", None, 0, 1, 2))).type_id;
    let a = fait(st, j, |d| {
        tracer(
            st,
            &SURFACE,
            d,
            Choix::Existant(ta),
            implantation_mur(&[[0, 0], [5, 0]], false, 64),
            MONDE,
            i,
        )
    })
    .element
    .unwrap();
    let b = fait(st, j, |d| {
        tracer(
            st,
            &SURFACE,
            d,
            Choix::Existant(tb),
            implantation_mur(&[[5, 0], [5, 5]], false, 64),
            MONDE,
            i,
        )
    })
    .element
    .unwrap();
    assert_eq!(
        etat(st, p(5, 64, 0)),
        "minecraft:bricks",
        "le dernier posé gagne"
    );
    (ta, tb, a, b)
}

#[test]
fn retirer_un_mur_ne_troue_pas_son_voisin_en_coin() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (_, _, a, b) = coin(&st, &mut j, &mut i);
    fait(&st, &mut j, |d| supprimer(&st, d, b, &mut i));
    assert_eq!(
        etat(&st, p(5, 64, 0)),
        "minecraft:stone",
        "le coin rend le mur d'en dessous"
    );
    assert_eq!(etat(&st, p(5, 64, 3)), "minecraft:air");
    assert_eq!(etat(&st, p(2, 65, 0)), "minecraft:stone", "A n'a pas bougé");
    fait(&st, &mut j, |d| supprimer(&st, d, a, &mut i));
    assert_eq!(etat(&st, p(5, 64, 0)), "minecraft:air");
    assert_eq!(etat(&st, p(2, 65, 0)), "minecraft:air");
    assert!(doc(&st).elements.is_empty());
    annuler(&st, &mut j);
    annuler(&st, &mut j);
    assert_eq!(etat(&st, p(5, 64, 0)), "minecraft:bricks");
    assert_eq!(doc(&st).elements.len(), 2);
}

/// Retirer le mur d'EN DESSOUS laisse le coin au mur du dessus.
#[test]
fn retirer_le_mur_du_dessous_laisse_le_coin_au_dessus() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (_, _, a, _) = coin(&st, &mut j, &mut i);
    fait(&st, &mut j, |d| supprimer(&st, d, a, &mut i));
    assert_eq!(etat(&st, p(5, 64, 0)), "minecraft:bricks");
    assert_eq!(etat(&st, p(2, 64, 0)), "minecraft:air");
}

/// Modifier le type du mur d'en dessous ne touche pas au coin, que le mur
/// du dessus couvre.
#[test]
fn modifier_le_dessous_respecte_le_dessus() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (ta, _, _, _) = coin(&st, &mut j, &mut i);
    fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            ta,
            "",
            &mur("andesite", None, 0, 1, 2),
            &mut i,
        )
    });
    assert_eq!(
        etat(&st, p(5, 64, 0)),
        "minecraft:bricks",
        "le coin reste au dessus"
    );
    assert_eq!(etat(&st, p(2, 64, 0)), "minecraft:andesite");
}

/// Un mur du dessous qui RACCOURCIT sous le mur du dessus : rien ne change
/// au coin.
#[test]
fn un_dessus_qui_raccourcit_rend_le_dessous() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (_, tb, _, _) = coin(&st, &mut j, &mut i);
    // Le dessus (B) perd une rangée : au coin, en y = 65, A réapparaît.
    fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            tb,
            "",
            &mur("bricks", None, 0, 1, 1),
            &mut i,
        )
    });
    assert_eq!(etat(&st, p(5, 64, 0)), "minecraft:bricks");
    assert_eq!(
        etat(&st, p(5, 65, 0)),
        "minecraft:stone",
        "A, en dessous, revient"
    );
    assert_eq!(etat(&st, p(5, 65, 3)), "minecraft:air");
}

// ── modifier un élément ─────────────────────────────────────────────────────

/// Le premier mur de « Pierre » tracé par [`trois_murs`] : de (0, 0) à
/// (4, 0), une case d'épaisseur, trois de haut depuis 64.
fn premier_mur(st: &St, pierre: u64) -> u64 {
    doc(st).elements_de(pierre).next().unwrap().id
}

/// **Changer le type d'UN mur ne redessine que lui** : l'autre mur du même
/// type ne bouge pas — toute la différence avec modifier le type.
#[test]
fn changer_le_type_d_un_mur_ne_redessine_que_lui() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, brique) = trois_murs(&st, &mut j, &mut i);
    let m = premier_mur(&st, pierre);
    let avant = j.entrees().len();
    let a = fait(&st, &mut j, |d| {
        modifier(
            &st,
            d,
            m,
            brique,
            implantation_mur(&[[0, 0], [4, 0]], false, 64),
            &mut i,
        )
    });
    assert_eq!(j.entrees().len(), avant + 1, "UNE entrée");
    assert_eq!((a.element, a.type_id, a.redessines), (Some(m), brique, 1));
    assert_eq!(a.cases, 5 * 3, "cinq colonnes de trois : tout le mur");
    for y in 64..=66 {
        assert_eq!(etat(&st, p(2, y, 0)), "minecraft:bricks", "y {y}");
        assert_eq!(etat(&st, p(2, y, 10)), "minecraft:stone", "l'autre reste");
    }
    assert_eq!(doc(&st).element(m).unwrap().type_id, brique);
    assert_eq!(doc(&st).elements_de(pierre).count(), 1);

    annuler(&st, &mut j);
    assert_eq!(etat(&st, p(2, 65, 0)), "minecraft:stone");
    assert_eq!(doc(&st).element(m).unwrap().type_id, pierre);
}

/// **Remonter un mur n'écrit que ce qui change** : de 64..=66 à 66..=68, les
/// deux rangées quittées rendent l'air, les deux gagnées prennent la pierre,
/// et la rangée 66, de la pierre avant comme après, ne s'écrit pas.
#[test]
fn remonter_un_mur_n_ecrit_que_ce_qui_change() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let m = premier_mur(&st, pierre);
    let a = fait(&st, &mut j, |d| {
        modifier(
            &st,
            d,
            m,
            pierre,
            implantation_mur(&[[0, 0], [4, 0]], false, 66),
            &mut i,
        )
    });
    assert_eq!(a.cases, 5 * 4, "deux rangées quittées, deux gagnées");
    let attendu = |y: i32| match y {
        66..=68 => "minecraft:stone",
        _ => "minecraft:air",
    };
    for x in 0..=4 {
        for y in 63..=69 {
            assert_eq!(etat(&st, p(x, y, 0)), attendu(y), "x {x} y {y}");
        }
    }
    annuler(&st, &mut j);
    assert_eq!(etat(&st, p(2, 64, 0)), "minecraft:stone");
    assert_eq!(etat(&st, p(2, 67, 0)), "minecraft:air");
    refaire(&st, &mut j);
    assert_eq!(etat(&st, p(2, 64, 0)), "minecraft:air");
    assert_eq!(etat(&st, p(2, 68, 0)), "minecraft:stone");
}

/// **Déplacé, un élément garde son RANG dans le composite.** A, posé avant
/// B, glisse sous le coin de B sans le lui prendre ; B, déplacé sur A, le
/// recouvre — et le coin qu'il quitte rend A.
#[test]
fn deplace_un_element_garde_son_rang_dans_le_composite() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (ta, tb, a, b) = coin(&st, &mut j, &mut i);
    fait(&st, &mut j, |d| {
        modifier(
            &st,
            d,
            a,
            ta,
            implantation_mur(&[[2, 0], [7, 0]], false, 64),
            &mut i,
        )
    });
    assert_eq!(
        etat(&st, p(5, 64, 0)),
        "minecraft:bricks",
        "le coin reste à B"
    );
    assert_eq!(etat(&st, p(7, 64, 0)), "minecraft:stone");
    assert_eq!(etat(&st, p(6, 65, 0)), "minecraft:stone");
    assert_eq!(etat(&st, p(0, 64, 0)), "minecraft:air", "A a quitté (0, 0)");
    assert_eq!(etat(&st, p(1, 65, 0)), "minecraft:air");
    fait(&st, &mut j, |d| {
        modifier(
            &st,
            d,
            b,
            tb,
            implantation_mur(&[[2, 0], [2, 5]], false, 64),
            &mut i,
        )
    });
    assert_eq!(etat(&st, p(2, 64, 0)), "minecraft:bricks", "B recouvre A");
    assert_eq!(etat(&st, p(5, 64, 0)), "minecraft:stone", "le coin rend A");
    assert_eq!(etat(&st, p(5, 64, 3)), "minecraft:air", "le reste, l'air");
    assert_eq!(etat(&st, p(2, 65, 4)), "minecraft:bricks");
}

/// Une dalle change de type et de hauteur : son DESSUS suit `haut`, et
/// l'épaisseur du nouveau type descend de là.
#[test]
fn une_dalle_change_de_type_et_de_hauteur() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let sol = fait(&st, &mut j, |d| {
        creer_type(d, "Sol", &dalle("stone", None, 2))
    })
    .type_id;
    let bois = fait(&st, &mut j, |d| {
        creer_type(d, "Bois", &dalle("oak_planks", None, 1))
    })
    .type_id;
    let carre = vec![[0, 0], [3, 0], [3, 3], [0, 3]];
    let e = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Existant(sol),
            Implantation::Dalle {
                points: carre.clone(),
                haut: 63,
            },
            MONDE,
            &mut i,
        )
    })
    .element
    .unwrap();
    let a = fait(&st, &mut j, |d| {
        modifier(
            &st,
            d,
            e,
            bois,
            Implantation::Dalle {
                points: carre.clone(),
                haut: 70,
            },
            &mut i,
        )
    });
    assert_eq!(a.cases, 16 * 3, "deux couches quittées, une gagnée");
    for (x, z) in [(0, 0), (3, 3), (1, 2)] {
        assert_eq!(etat(&st, p(x, 70, z)), "minecraft:oak_planks");
        for y in [62, 63, 69, 71] {
            assert_eq!(etat(&st, p(x, y, z)), "minecraft:air", "{x} {y} {z}");
        }
    }
    assert_eq!(etat(&st, p(4, 70, 0)), "minecraft:air");
}

/// **Une modification refuse ce qu'une pose refuserait**, sans rien écrire :
/// un type d'une autre catégorie, une implantation d'une autre catégorie,
/// un tracé sans point ou démesuré, un élément qui sortirait du monde, un
/// numéro qui n'existe pas.
#[test]
fn modifier_refuse_ce_qu_une_pose_refuse_sans_rien_ecrire() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let sol = fait(&st, &mut j, |d| {
        creer_type(d, "Sol", &dalle("stone", None, 1))
    })
    .type_id;
    let m = premier_mur(&st, pierre);
    let (entrees, avant) = (j.entrees().len(), doc(&st));
    let ici = implantation_mur(&[[0, 0], [4, 0]], false, 64);
    let dalle_ici = Implantation::Dalle {
        points: vec![[0, 0], [4, 0]],
        haut: 64,
    };
    let cas = [
        (m, sol, ici.clone()),
        (m, pierre, dalle_ici),
        (m, pierre, implantation_mur(&[], false, 64)),
        (
            m,
            pierre,
            implantation_mur(&vec![[0, 0]; POINTS_MAX + 1], false, 64),
        ),
        (m, pierre, implantation_mur(&[[0, 0], [4, 0]], false, 400)),
        (99, pierre, ici.clone()),
        (m, 99, ici),
    ];
    let mut erreurs = Vec::new();
    for (el, t, imp) in cas {
        let r = faire(&st, &mut j, "essai", 0, |d| {
            modifier(&st, d, el, t, imp, &mut i)
        });
        erreurs.push(r.unwrap_err());
    }
    let categorie = ErreurElement::Categorie {
        type_: Categorie::Dalle,
        element: Categorie::Mur,
    };
    assert_eq!(erreurs[0].to_string(), categorie.to_string());
    assert_eq!(erreurs[1].to_string(), categorie.to_string());
    assert!(
        matches!(erreurs[2], ErreurElement::Implantation(_)),
        "{}",
        erreurs[2]
    );
    assert!(
        matches!(erreurs[3], ErreurElement::Implantation(_)),
        "{}",
        erreurs[3]
    );
    assert!(matches!(erreurs[4], ErreurElement::Vide), "{}", erreurs[4]);
    assert!(
        matches!(erreurs[5], ErreurElement::ElementInconnu(99)),
        "{}",
        erreurs[5]
    );
    assert!(
        matches!(erreurs[6], ErreurElement::TypeInconnu(99)),
        "{}",
        erreurs[6]
    );
    assert_eq!(j.entrees().len(), entrees);
    assert_eq!(doc(&st), avant);
    assert_eq!(etat(&st, p(2, 65, 0)), "minecraft:stone");
}

/// Rien ne change : aucune entrée — un Ctrl+Z qui ne défait rien serait un
/// Ctrl+Z pour rien.
#[test]
fn un_element_inchange_ne_laisse_aucune_entree() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let m = premier_mur(&st, pierre);
    let (a, records) = faire(&st, &mut j, "essai", 0, |d| {
        modifier(
            &st,
            d,
            m,
            pierre,
            implantation_mur(&[[0, 0], [4, 0]], false, 64),
            &mut i,
        )
    })
    .unwrap();
    assert!(records.is_none());
    assert_eq!(a.cases, 0);
    assert!(a.rapport.patches.is_empty());
}

/// Sur un monde qui n'est PAS vide, déplacer un mur vers du terrain jamais
/// généré se refuse AVANT d'écrire : la place qu'il quitte n'est pas vidée,
/// et le document ne bouge pas.
#[test]
fn deplacer_un_mur_hors_du_terrain_se_refuse_sans_rien_ecrire() {
    let src = MemorySource::new();
    src.put_region(
        SURFACE,
        Folder::Region,
        RegionPos { x: 0, z: 0 },
        region(&Terrain::petite()),
    );
    let st: St = Staging::new(src, MemorySource::new());
    let mut j = Journal::new();
    let mut i = Interner::new();
    let a = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Colombage".into(),
                gabarit: mur("a:r", Some("a:c"), 4, 1, 4),
            },
            implantation_mur(&[[240, 0], [250, 0]], false, 64),
            MONDE,
            &mut i,
        )
    });
    let (m, t) = (a.element.unwrap(), a.type_id);
    let (entrees, avant) = (j.entrees().len(), doc(&st));
    let r = faire(&st, &mut j, "essai", 0, |d| {
        modifier(
            &st,
            d,
            m,
            t,
            implantation_mur(&[[260, 0], [280, 0]], false, 64),
            &mut i,
        )
    });
    assert!(
        matches!(r, Err(ErreurElement::HorsTerrain { absents: 2, .. })),
        "{r:?}"
    );
    assert_eq!(j.entrees().len(), entrees);
    assert_eq!(doc(&st), avant);
    assert_eq!(etat(&st, p(240, 64, 0)), "a:c", "le mur est resté");
}

/// **Les paramètres de la modification disent l'élément tel qu'il DEVIENT** :
/// relus, ils redessinent exactement ce que le monde a reçu.
#[test]
fn les_params_d_une_modification_disent_l_element_tel_qu_il_devient() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, brique) = trois_murs(&st, &mut j, &mut i);
    let m = premier_mur(&st, pierre);
    let imp = implantation_mur(&[[0, 3], [4, 3]], false, 70);
    let a = fait(&st, &mut j, |d| {
        modifier(&st, d, m, brique, imp.clone(), &mut i)
    });
    let Genre::Operation { params, op, .. } = &j.entrees().last().unwrap().genre else {
        panic!()
    };
    assert_eq!((op.as_str(), params), ("element", &a.params));
    let x = Document::decoder(params).unwrap();
    assert_eq!((x.types.len(), x.elements.len()), (1, 1));
    let e = x.element(m).unwrap();
    assert_eq!((e.type_id, &e.implantation), (brique, &imp));
    let r = x.rendu(e).unwrap();
    assert_eq!(r.cases(), 5 * 3);
    for (bloc, cases) in &r.couches {
        for c in cases.cases() {
            assert_eq!(&etat(&st, c), bloc, "{c:?}");
        }
    }
}

// ── les dimensions ──────────────────────────────────────────────────────────

/// Un type redessine ses murs dans TOUTES les dimensions, et compte à part
/// ceux d'ailleurs.
#[test]
fn un_type_redessine_aussi_les_murs_des_autres_dimensions() {
    let src = MemorySource::new();
    for dim in [Dimension::Overworld, Dimension::Nether] {
        src.put_region(
            dim,
            Folder::Region,
            RegionPos { x: 0, z: 0 },
            region(&Terrain::petite()),
        );
    }
    let st: St = Staging::new(src, MemorySource::new());
    let mut j = Journal::new();
    let mut i = Interner::new();
    let t = fait(&st, &mut j, |d| {
        creer_type(d, "P", &mur("gold_block", None, 0, 1, 2))
    })
    .type_id;
    for dim in [Dimension::Overworld, Dimension::Nether] {
        fait(&st, &mut j, |d| {
            tracer(
                &st,
                &dim,
                d,
                Choix::Existant(t),
                implantation_mur(&[[10, 10], [14, 10]], false, 20),
                MONDE,
                &mut i,
            )
        });
    }
    let a = fait(&st, &mut j, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            t,
            "",
            &mur("diamond_block", None, 0, 1, 2),
            &mut i,
        )
    });
    assert_eq!((a.redessines, a.ailleurs), (2, 1));
    for dim in [Dimension::Overworld, Dimension::Nether] {
        assert_eq!(
            etat_en(&st, &dim, p(12, 21, 10)),
            "minecraft:diamond_block",
            "{dim}"
        );
    }
}

// ── tout ou rien ────────────────────────────────────────────────────────────

/// Un mur qui traverse deux régions, dont la seconde refuse d'écrire : ce qui
/// est écrit dans la première est DÉFAIT, et ni le document ni le journal ne
/// gardent rien.
#[test]
fn un_trace_dont_une_region_refuse_ne_laisse_rien() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    st.overlay().tomber_en_panne(Panne {
        region: Some(RegionPos { x: 1, z: 0 }),
        ..Default::default()
    });
    let r = faire(&st, &mut j, "essai", 0, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "x".into(),
                gabarit: mur("stone", Some("oak_log"), 2, 1, 3),
            },
            implantation_mur(&[[500, 0], [520, 0]], false, 64),
            MONDE,
            &mut i,
        )
    });
    assert!(r.is_err());
    st.overlay().tomber_en_panne(Panne::default());
    assert!(j.entrees().is_empty());
    assert_eq!(doc(&st), Document::default());
    assert_eq!(
        etat(&st, p(505, 65, 0)),
        "minecraft:air",
        "la première région est défaite"
    );
}

/// Le document ne s'écrit pas : les blocs déjà posés sont défaits — un mur
/// que le document ne connaîtrait pas ne suivrait jamais son type.
#[test]
fn un_document_qui_ne_s_ecrit_pas_defait_les_blocs() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    st.overlay().tomber_en_panne(Panne {
        meta: Some("elements".into()),
        ..Default::default()
    });
    let r = faire(&st, &mut j, "essai", 0, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "x".into(),
                gabarit: mur("stone", None, 0, 1, 3),
            },
            implantation_mur(&[[0, 0], [4, 0]], false, 64),
            MONDE,
            &mut i,
        )
    });
    assert!(r.is_err());
    st.overlay().tomber_en_panne(Panne::default());
    assert!(j.entrees().is_empty());
    assert_eq!(etat(&st, p(2, 65, 0)), "minecraft:air");
}

/// Une modification dont la SECONDE dimension refuse : la première est
/// défaite, le type garde son ancien gabarit.
#[test]
fn une_modification_qui_echoue_en_route_est_defaite() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let t = fait(&st, &mut j, |d| {
        creer_type(d, "P", &mur("stone", None, 0, 1, 2))
    })
    .type_id;
    for x in [0, 600] {
        fait(&st, &mut j, |d| {
            tracer(
                &st,
                &SURFACE,
                d,
                Choix::Existant(t),
                implantation_mur(&[[x, 0], [x + 4, 0]], false, 64),
                MONDE,
                &mut i,
            )
        });
    }
    let n = j.entrees().len();
    st.overlay().tomber_en_panne(Panne {
        region: Some(RegionPos { x: 1, z: 0 }),
        ..Default::default()
    });
    let r = faire(&st, &mut j, "essai", 0, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            t,
            "",
            &mur("gold_block", None, 0, 1, 2),
            &mut i,
        )
    });
    assert!(r.is_err());
    st.overlay().tomber_en_panne(Panne::default());
    assert_eq!(j.entrees().len(), n);
    assert_eq!(
        etat(&st, p(2, 64, 0)),
        "minecraft:stone",
        "la région écrite est défaite"
    );
    assert_eq!(etat(&st, p(602, 64, 0)), "minecraft:stone");
    assert_eq!(
        doc(&st).type_(t).unwrap().gabarit,
        mur("minecraft:stone", None, 0, 1, 2)
    );
}

/// **Une dimension écrite, la suivante refuse : la première est DÉFAITE.**
/// Une modification de type écrit dimension par dimension ; sans le retrait,
/// les murs de la surface resteraient redessinés hors de tout journal pendant
/// que le document garderait l'ancien type.
#[test]
fn une_dimension_ecrite_puis_une_qui_refuse_est_defaite() {
    let src = MemorySource::new();
    src.put_region(
        Dimension::Overworld,
        Folder::Region,
        RegionPos { x: 0, z: 0 },
        region(&Terrain::petite()),
    );
    src.put_region(
        Dimension::Nether,
        Folder::Region,
        RegionPos { x: 1, z: 0 },
        region_en(&Terrain::petite(), 1, 0),
    );
    let st: St = Staging::new(src, MemorySource::new());
    let mut j = Journal::new();
    let mut i = Interner::new();
    let t = fait(&st, &mut j, |d| {
        creer_type(d, "P", &mur("gold_block", None, 0, 1, 2))
    })
    .type_id;
    for (dim, x) in [(Dimension::Overworld, 10), (Dimension::Nether, 522)] {
        fait(&st, &mut j, |d| {
            tracer(
                &st,
                &dim,
                d,
                Choix::Existant(t),
                implantation_mur(&[[x, 10], [x + 4, 10]], false, 20),
                MONDE,
                &mut i,
            )
        });
    }
    let n = j.entrees().len();
    st.overlay().tomber_en_panne(Panne {
        region: Some(RegionPos { x: 1, z: 0 }),
        ..Default::default()
    });
    let r = faire(&st, &mut j, "essai", 0, |d| {
        modifier_type(
            &st,
            &SURFACE,
            d,
            t,
            "",
            &mur("diamond_block", None, 0, 1, 2),
            &mut i,
        )
    });
    assert!(r.is_err());
    st.overlay().tomber_en_panne(Panne::default());
    assert_eq!(j.entrees().len(), n);
    assert_eq!(
        etat(&st, p(12, 21, 10)),
        "minecraft:gold_block",
        "la surface est défaite"
    );
    assert_eq!(
        etat_en(&st, &Dimension::Nether, p(524, 21, 10)),
        "minecraft:gold_block"
    );
}

/// **Le cadre écrit, le remplissage refuse.** Les deux couches couvrent les
/// mêmes régions, donc seule une panne en cours de route — un disque qui se
/// remplit — fait réussir l'une et échouer l'autre ; et la même panne
/// empêche alors de défaire. L'erreur doit le DIRE (`AMoitie`) : rendre la
/// seule panne laisserait croire que rien n'est resté.
#[test]
fn un_cadre_ecrit_puis_un_remplissage_qui_refuse_le_dit() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    st.overlay().tomber_en_panne(Panne {
        budget: Some(1),
        ..Default::default()
    });
    let r = faire(&st, &mut j, "essai", 0, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "x".into(),
                gabarit: mur("stone", Some("oak_log"), 4, 1, 4),
            },
            implantation_mur(&[[0, 0], [8, 0]], false, 64),
            MONDE,
            &mut i,
        )
    });
    st.overlay().tomber_en_panne(Panne::default());
    let e = r.unwrap_err();
    assert!(matches!(e, ErreurElement::AMoitie { .. }), "{e}");
    assert!(e.to_string().contains("pas pu être défait"), "{e}");
    assert!(j.entrees().is_empty());
    assert_eq!(doc(&st), Document::default(), "le document n'a rien reçu");
}

// ── le document ─────────────────────────────────────────────────────────────

fn un_document() -> Document {
    Document {
        prochain: 9,
        types: vec![
            TypeElement {
                id: 1,
                nom: "Colombage — 한옥".into(),
                gabarit: mur("minecraft:oak_planks", Some("minecraft:oak_log"), 4, 2, 5),
            },
            TypeElement {
                id: 3,
                nom: "Sol".into(),
                gabarit: dalle("minecraft:smooth_stone", None, 1),
            },
        ],
        elements: vec![
            Element {
                id: 4,
                type_id: 1,
                dim: Dimension::Nether,
                monde: Height::ANCIENNE,
                implantation: Implantation::Mur {
                    points: vec![[0, 0], [-7, 3], [i32::MIN, i32::MAX]],
                    ferme: true,
                    base: -12,
                },
            },
            Element {
                id: 8,
                type_id: 3,
                dim: Dimension::Custom {
                    namespace: "minefield".into(),
                    path: "donjon".into(),
                },
                monde: MONDE,
                implantation: Implantation::Dalle {
                    points: vec![[1, 1], [5, 1], [5, 5]],
                    haut: 63,
                },
            },
        ],
    }
}

#[test]
fn le_document_fait_l_aller_retour() {
    let d = un_document();
    assert_eq!(Document::decoder(&d.encoder()).unwrap(), d);
    assert_eq!(Document::default().encoder(), Vec::<u8>::new());
    assert_eq!(Document::decoder(&[]).unwrap(), Document::default());
}

/// Tronqué à CHAQUE longueur, il se refuse — jamais un document plus petit
/// rendu à la place : le premier geste l'écraserait.
#[test]
fn un_document_tronque_se_refuse_a_chaque_longueur() {
    let b = un_document().encoder();
    for n in 1..b.len() {
        assert!(Document::decoder(&b[..n]).is_err(), "tronqué à {n}");
    }
    let mut plus = b.clone();
    plus.push(0);
    assert!(Document::decoder(&plus).is_err(), "un octet de trop");
}

#[test]
fn un_document_douteux_se_refuse() {
    let refuse = |d: &Document, quoi: &str| {
        assert!(Document::decoder(&d.encoder()).is_err(), "{quoi}");
    };
    let mut d = un_document();
    d.elements[0].type_id = 3;
    refuse(&d, "un mur sur un type de dalle");
    let mut d = un_document();
    d.elements[0].type_id = 77;
    refuse(&d, "un type absent");
    let mut d = un_document();
    d.elements[1].id = 1;
    refuse(&d, "un identifiant en double");
    let mut d = un_document();
    d.prochain = 8;
    refuse(&d, "un identifiant au-delà du compteur");
    let mut d = un_document();
    d.elements.swap(0, 1);
    refuse(&d, "des éléments hors d'ordre — l'ordre EST le composite");
    let mut d = un_document();
    d.types[0].gabarit = mur("Stone", None, 0, 1, 4);
    refuse(&d, "un gabarit non canonique");
    let mut d = un_document();
    d.types[0].gabarit = mur("minecraft:stone", None, 0, 1, 0);
    refuse(&d, "une hauteur nulle");
    let mut d = un_document();
    d.elements[0].monde = Height {
        min_y: 10,
        max_y: 0,
    };
    refuse(&d, "un monde retourné");

    let mut b = un_document().encoder();
    b[4] = 9;
    let e = Document::decoder(&b).unwrap_err();
    assert!(e.contains("plus récente"), "{e}");
    let mut b = un_document().encoder();
    b[0] = b'X';
    assert!(Document::decoder(&b).is_err());
}

#[test]
fn un_nom_pris_prend_un_numero() {
    let mut d = Document::default();
    for (k, voulu) in ["Colombage", "Colombage (2)", "Colombage (3)"]
        .iter()
        .enumerate()
    {
        let a = creer_type(&d, " Colombage ", &mur("stone", None, 0, 1, 4)).unwrap();
        d = a.doc;
        assert_eq!(&d.types[k].nom, voulu);
    }
    assert_eq!(d.nom_libre(""), "Type");
}

#[test]
fn un_type_employe_ne_se_supprime_pas() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (pierre, _) = trois_murs(&st, &mut j, &mut i);
    let e = supprimer_type(&doc(&st), pierre).unwrap_err();
    assert!(
        matches!(e, ErreurElement::TypeEmploye { elements: 2, .. }),
        "{e}"
    );
    let libre = fait(&st, &mut j, |d| {
        creer_type(d, "Libre", &dalle("stone", None, 1))
    })
    .type_id;
    fait(&st, &mut j, |d| supprimer_type(d, libre));
    assert!(doc(&st).type_(libre).is_none());
}

/// Un identifiant n'est jamais redonné, même après une suppression.
#[test]
fn un_identifiant_ne_revient_jamais() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (_, _, a, b) = coin(&st, &mut j, &mut i);
    fait(&st, &mut j, |d| supprimer(&st, d, b, &mut i));
    let t = doc(&st).types[0].id;
    let c = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Existant(t),
            implantation_mur(&[[0, 9]], false, 64),
            MONDE,
            &mut i,
        )
    })
    .element
    .unwrap();
    assert!(c > b && c > a, "{c} après {a} et {b}");
}

#[test]
fn un_ensemble_vide_n_est_pas_une_couche() {
    // Un cadre à entraxe 1 sur deux de haut : tout est cadre, le remplissage
    // n'est pas une couche vide.
    let r = rendre(
        &type_(mur("a:r", Some("a:c"), 1, 2, 2)),
        &element_mur(&[[0, 0], [5, 0]], false, 0),
    )
    .unwrap();
    assert_eq!(r.couches.len(), 1);
    assert!(r.couches.iter().all(|(_, e)| !e.is_empty()));
}
