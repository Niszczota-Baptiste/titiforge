//! **Les ouvertures : des portes et des fenêtres HÉBERGÉES par un mur typé.**
//!
//! Ce qui est vérifié est ce qu'une capture ne dirait pas : que la porte est
//! tournée vers le mur et que ses deux battants s'ouvrent par le milieu,
//! comme le jeu les poserait ; que l'ouverture perce le mur sur toute son
//! épaisseur ; qu'elle suit son mur quand le type du mur change, et part
//! avec lui quand il est retiré — dans la même entrée de journal ; et que le
//! document refuse une ouverture qui ne désigne pas un vrai pan de mur.
//!
//! Les états attendus sont écrits À LA MAIN, depuis la règle du jeu
//! (`DoorBlock::getHinge`) : les tirer du code sous test ne prouverait que sa
//! cohérence avec lui-même.

use tf_anvil::Interner;
use tf_ops::edition::{copier, rejouer, Sens};
use tf_ops::elements::{
    baie, creer_type, debuts_possibles, faire, jambage, modifier, modifier_type, placer_ouverture,
    supprimer, tracer, Action, Categorie, Choix, Document, Element, ErreurElement, Gabarit,
    GabaritDalle, GabaritMur, GabaritOuverture, GenreOuverture, Implantation, TypeElement,
};
use tf_world::coords::{BBox, BlockPos, Height};
use tf_world::journal::{Genre, Journal};
use tf_world::niveau::MondeVide;
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const MONDE: Height = Height::MODERNE;
type St = Staging<MemorySource, MemorySource>;

const AIR: &str = "minecraft:air";
const PIERRE: &str = "minecraft:stone";

fn vide() -> St {
    Staging::new(MemorySource::new(), MemorySource::new()).avec_monde_vide(Some(MondeVide {
        data_version: 2975,
        biome: "minecraft:the_void".into(),
    }))
}

fn etat(st: &St, p: BlockPos) -> String {
    let mut i = Interner::new();
    let pr = copier(st, &SURFACE, Folder::Region, &BBox::single(p), &mut i).unwrap();
    i.resolve(pr.blocs[0]).unwrap().to_string()
}

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn mur(remplissage: &str, epaisseur: u32, hauteur: u32) -> Gabarit {
    Gabarit::Mur(GabaritMur {
        remplissage: remplissage.into(),
        cadre: None,
        entraxe: 0,
        epaisseur,
        hauteur,
    })
}

fn ouverture(
    genre: GenreOuverture,
    remplissage: Option<&str>,
    relier: bool,
    largeur: u32,
    hauteur: u32,
    allege: u32,
) -> GabaritOuverture {
    GabaritOuverture {
        genre,
        remplissage: remplissage.map(Into::into),
        relier,
        largeur,
        hauteur,
        allege,
    }
}

fn porte(largeur: u32) -> GabaritOuverture {
    ouverture(
        GenreOuverture::Porte,
        Some("minecraft:oak_door"),
        false,
        largeur,
        2,
        0,
    )
}

fn vitre(largeur: u32) -> GabaritOuverture {
    ouverture(
        GenreOuverture::Fenetre,
        Some("minecraft:glass_pane"),
        true,
        largeur,
        2,
        1,
    )
}

fn pose(segment: u32, debut: u32) -> Implantation {
    Implantation::Ouverture {
        hote: 2,
        segment,
        debut,
        retourne: false,
        miroir: false,
    }
}

/// Un document à la main : un type de mur (n° 1), un mur (n° 2), un type
/// d'ouverture (n° 3) et une ouverture (n° 4) dans le mur.
fn document(
    murs: Gabarit,
    points: &[[i32; 2]],
    ferme: bool,
    g: GabaritOuverture,
    o: Implantation,
) -> Document {
    Document {
        prochain: 5,
        types: vec![
            TypeElement {
                id: 1,
                nom: "Mur".into(),
                gabarit: murs,
            },
            TypeElement {
                id: 3,
                nom: "Ouverture".into(),
                gabarit: Gabarit::Ouverture(g),
            },
        ],
        elements: vec![
            Element {
                id: 2,
                type_id: 1,
                dim: SURFACE,
                monde: MONDE,
                implantation: Implantation::Mur {
                    points: points.to_vec(),
                    ferme,
                    base: 64,
                },
            },
            Element {
                id: 4,
                type_id: 3,
                dim: SURFACE,
                monde: MONDE,
                implantation: o,
            },
        ],
    }
}

/// Le bloc que le rendu de l'élément n° 4 met dans une case.
fn bloc(d: &Document, q: BlockPos) -> Option<String> {
    let r = d.rendu(d.element(4).unwrap()).unwrap();
    r.bloc(q).map(str::to_string)
}

fn cle_porte(facing: &str, half: &str, hinge: &str) -> String {
    format!("minecraft:oak_door|facing={facing},half={half},hinge={hinge},open=false,powered=false")
}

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

/// Un mur de pierre tracé, puis une ouverture d'un type neuf posée dedans.
/// Rend les numéros du mur et de l'ouverture.
fn mur_et_ouverture(
    st: &St,
    j: &mut Journal,
    i: &mut Interner,
    murs: Gabarit,
    points: &[[i32; 2]],
    g: GabaritOuverture,
    (segment, debut): (u32, u32),
) -> (u64, u64) {
    let m = fait(st, j, |d| {
        tracer(
            st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Mur".into(),
                gabarit: murs,
            },
            Implantation::Mur {
                points: points.to_vec(),
                ferme: false,
                base: 64,
            },
            MONDE,
            i,
        )
    })
    .element
    .unwrap();
    let o = fait(st, j, |d| {
        tracer(
            st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Ouverture".into(),
                gabarit: Gabarit::Ouverture(g),
            },
            Implantation::Ouverture {
                hote: m,
                segment,
                debut,
                retourne: false,
                miroir: false,
            },
            MONDE,
            i,
        )
    })
    .element
    .unwrap();
    (m, o)
}

// ── la porte ────────────────────────────────────────────────────────────────

/// **Une porte se pose en deux moitiés, tournée vers le mur.** Le long de X
/// dans le sens +X, le pan va vers l'est : la porte regarde au sud, à main
/// droite. Une porte seule a sa charnière à gauche, et `miroir` la met à
/// droite ; `retourne` la tourne vers le nord.
#[test]
fn une_porte_seule_se_pose_en_deux_moities_tournee_vers_le_mur() {
    let pts = [[0, 0], [8, 0]];
    let d = document(mur(PIERRE, 1, 4), &pts, false, porte(1), pose(0, 3));
    assert_eq!(
        bloc(&d, p(3, 64, 0)),
        Some(cle_porte("south", "lower", "left"))
    );
    assert_eq!(
        bloc(&d, p(3, 65, 0)),
        Some(cle_porte("south", "upper", "left"))
    );
    assert_eq!(bloc(&d, p(3, 66, 0)), None, "au-dessus : le linteau");
    assert_eq!(bloc(&d, p(2, 64, 0)), None, "à côté : le mur");

    let retournee = Implantation::Ouverture {
        hote: 2,
        segment: 0,
        debut: 3,
        retourne: true,
        miroir: false,
    };
    let d = document(mur(PIERRE, 1, 4), &pts, false, porte(1), retournee);
    assert_eq!(
        bloc(&d, p(3, 64, 0)),
        Some(cle_porte("north", "lower", "left"))
    );
    let en_miroir = Implantation::Ouverture {
        hote: 2,
        segment: 0,
        debut: 3,
        retourne: false,
        miroir: true,
    };
    let d = document(mur(PIERRE, 1, 4), &pts, false, porte(1), en_miroir);
    assert_eq!(
        bloc(&d, p(3, 65, 0)),
        Some(cle_porte("south", "upper", "right"))
    );
}

/// Le `facing` suit le SENS du pan, sur les deux axes : vers l'ouest il
/// regarde au nord, vers le sud à l'ouest, vers le nord à l'est.
#[test]
fn le_facing_suit_le_sens_du_pan() {
    for (pts, case, facing) in [
        ([[8, 0], [0, 0]], p(5, 64, 0), "north"),
        ([[0, 0], [0, 8]], p(0, 64, 3), "west"),
        ([[0, 8], [0, 0]], p(0, 64, 5), "east"),
    ] {
        let d = document(mur(PIERRE, 1, 4), &pts, false, porte(1), pose(0, 3));
        assert_eq!(
            bloc(&d, case),
            Some(cle_porte(facing, "lower", "left")),
            "{pts:?}"
        );
    }
}

/// **Une porte double s'ouvre par le milieu.** La règle du jeu à la pose : le
/// battant qui a l'autre porte du côté HORAIRE de son `facing` prend `left`,
/// l'autre `right` — les deux charnières aux bords. Face au sud, l'horaire
/// est l'ouest : le battant de l'est (x = 4) a son voisin à l'ouest, donc
/// `left` ; celui de l'ouest (x = 3), `right`.
#[test]
fn une_porte_double_s_ouvre_par_le_milieu() {
    let pts = [[0, 0], [8, 0]];
    let d = document(mur(PIERRE, 1, 4), &pts, false, porte(2), pose(0, 3));
    assert_eq!(
        bloc(&d, p(3, 64, 0)),
        Some(cle_porte("south", "lower", "right"))
    );
    assert_eq!(
        bloc(&d, p(4, 64, 0)),
        Some(cle_porte("south", "lower", "left"))
    );
    assert_eq!(
        bloc(&d, p(4, 65, 0)),
        Some(cle_porte("south", "upper", "left"))
    );
    // Retournée, elle regarde au nord : l'horaire du nord est l'est, donc le
    // battant de l'ouest a son voisin du côté horaire.
    let retournee = Implantation::Ouverture {
        hote: 2,
        segment: 0,
        debut: 3,
        retourne: true,
        miroir: false,
    };
    let d = document(mur(PIERRE, 1, 4), &pts, false, porte(2), retournee);
    assert_eq!(
        bloc(&d, p(3, 64, 0)),
        Some(cle_porte("north", "lower", "left"))
    );
    assert_eq!(
        bloc(&d, p(4, 64, 0)),
        Some(cle_porte("north", "lower", "right"))
    );
}

/// Le remplissage garde ce qu'il dit — une porte posée ouverte reste ouverte
/// —, et perd ce que la pose impose : son `facing`, sa moitié.
#[test]
fn la_porte_garde_les_proprietes_de_son_remplissage() {
    let g = ouverture(
        GenreOuverture::Porte,
        Some("minecraft:spruce_door|facing=up,open=true"),
        false,
        1,
        2,
        0,
    );
    let d = document(mur(PIERRE, 1, 4), &[[0, 0], [8, 0]], false, g, pose(0, 3));
    assert_eq!(
        bloc(&d, p(3, 64, 0)).as_deref(),
        Some("minecraft:spruce_door|facing=south,half=lower,hinge=left,open=true,powered=false")
    );
}

/// Une porte dont les DEUX moitiés ne tiennent plus — son mur a été abaissé
/// à un bloc — n'en pose aucune : une moitié seule se casse au premier voisin
/// qui change. La baie reste percée.
#[test]
fn une_porte_qui_ne_tient_plus_laisse_la_baie_vide() {
    let d = document(
        mur(PIERRE, 1, 1),
        &[[0, 0], [8, 0]],
        false,
        porte(1),
        pose(0, 3),
    );
    let r = d.rendu(d.element(4).unwrap()).unwrap();
    assert_eq!(r.couches.len(), 1);
    assert_eq!(r.couches[0].0, AIR);
    assert_eq!(r.cases(), 1);
}

// ── la baie ─────────────────────────────────────────────────────────────────

/// **L'ouverture perce le mur sur toute son épaisseur** : de l'air partout,
/// sauf dans la rangée médiane, où la vitre est RELIÉE le long du mur.
#[test]
fn une_fenetre_perce_toute_l_epaisseur_et_se_relie_le_long_du_mur() {
    let d = document(
        mur(PIERRE, 3, 4),
        &[[0, 0], [8, 0]],
        false,
        vitre(2),
        pose(0, 3),
    );
    let reliee =
        "minecraft:glass_pane|east=true,north=false,south=false,waterlogged=false,west=true";
    for x in [3, 4] {
        for y in [65, 66] {
            assert_eq!(bloc(&d, p(x, y, 0)).as_deref(), Some(reliee), "({x}, {y})");
            for z in [-1, 1] {
                assert_eq!(
                    bloc(&d, p(x, y, z)).as_deref(),
                    Some(AIR),
                    "({x}, {y}, {z})"
                );
            }
        }
        assert_eq!(bloc(&d, p(x, 64, 0)), None, "l'allège reste au mur");
        assert_eq!(bloc(&d, p(x, 67, 0)), None, "le linteau aussi");
    }
    assert_eq!(bloc(&d, p(5, 65, 0)), None);
    assert_eq!(bloc(&d, p(3, 65, 2)), None, "hors de l'épaisseur");

    // Le long de Z, la vitre se relie au nord et au sud.
    let d = document(
        mur(PIERRE, 1, 4),
        &[[0, 0], [0, 8]],
        false,
        vitre(1),
        pose(0, 3),
    );
    assert_eq!(
        bloc(&d, p(0, 65, 3)).as_deref(),
        Some("minecraft:glass_pane|east=false,north=true,south=true,waterlogged=false,west=false")
    );
    // Non reliée, elle s'écrit telle que le type la donne.
    let g = ouverture(
        GenreOuverture::Fenetre,
        Some("minecraft:glass"),
        false,
        1,
        2,
        1,
    );
    let d = document(mur(PIERRE, 1, 4), &[[0, 0], [0, 8]], false, g, pose(0, 3));
    assert_eq!(bloc(&d, p(0, 65, 3)).as_deref(), Some("minecraft:glass"));
}

/// Une épaisseur PAIRE s'étale vers les coordonnées positives
/// (`trace::etalement`) : la baie la suit, la rangée médiane est l'axe.
#[test]
fn une_epaisseur_paire_garde_la_vitre_sur_l_axe() {
    let d = document(
        mur(PIERRE, 2, 4),
        &[[0, 0], [8, 0]],
        false,
        vitre(1),
        pose(0, 3),
    );
    assert!(bloc(&d, p(3, 65, 0))
        .unwrap()
        .starts_with("minecraft:glass_pane"));
    assert_eq!(bloc(&d, p(3, 65, 1)).as_deref(), Some(AIR));
    assert_eq!(bloc(&d, p(3, 65, -1)), None);
}

/// Sans remplissage, une ouverture est un passage : tout est de l'air.
#[test]
fn un_passage_n_est_que_de_l_air() {
    let g = ouverture(GenreOuverture::Porte, None, false, 2, 3, 0);
    let d = document(mur(PIERRE, 1, 4), &[[0, 0], [8, 0]], false, g, pose(0, 3));
    let r = d.rendu(d.element(4).unwrap()).unwrap();
    assert_eq!(r.couches.len(), 1);
    assert_eq!(r.couches[0].0, AIR);
    assert_eq!(r.cases(), 2 * 3);
}

/// La baie se compte depuis le PREMIER point du pan, quel que soit son sens,
/// et se serre au mur et au monde.
#[test]
fn la_baie_se_compte_depuis_le_premier_point_du_pan() {
    let m = GabaritMur {
        remplissage: PIERRE.into(),
        cadre: None,
        entraxe: 0,
        epaisseur: 1,
        hauteur: 4,
    };
    let hote = |pts: &[[i32; 2]]| Element {
        id: 2,
        type_id: 1,
        dim: SURFACE,
        monde: MONDE,
        implantation: Implantation::Mur {
            points: pts.to_vec(),
            ferme: false,
            base: 64,
        },
    };
    let b = baie(&m, &hote(&[[10, 5], [2, 5]]), &porte(2), 0, 3, true)
        .unwrap()
        .unwrap();
    assert_eq!(b.boite, BBox::new(p(6, 64, 5), p(7, 65, 5)));
    assert!(b.le_long_de_x && b.sens == -1);
    // Le mur du haut du monde : la baie s'arrête au plafond.
    let haut = Element {
        monde: Height {
            min_y: 0,
            max_y: 64,
        },
        ..hote(&[[0, 0], [8, 0]])
    };
    let b = baie(&m, &haut, &porte(1), 0, 3, false).unwrap().unwrap();
    assert_eq!(b.boite, BBox::new(p(3, 64, 0), p(3, 64, 0)));
}

// ── la pose ─────────────────────────────────────────────────────────────────

/// **Poser une ouverture l'estampe, l'enregistre, et un Ctrl+Z la défait** —
/// le mur revient, case pour case. Elle prend les bornes de monde de son mur.
#[test]
fn poser_une_ouverture_l_estampe_et_s_annule() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    assert!(o > m);
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
    assert_eq!(etat(&st, p(3, 65, 0)), cle_porte("south", "upper", "left"));
    assert_eq!(etat(&st, p(3, 66, 0)), PIERRE);
    assert_eq!(etat(&st, p(2, 64, 0)), PIERRE);
    let d = doc(&st);
    assert_eq!(d.element(o).unwrap().monde, MONDE);
    assert_eq!(d.ouvertures_de(m).map(|e| e.id).collect::<Vec<_>>(), [o]);

    annuler(&st, &mut j);
    assert_eq!(etat(&st, p(3, 64, 0)), PIERRE);
    assert_eq!(etat(&st, p(3, 65, 0)), PIERRE);
    assert!(doc(&st).element(o).is_none());
    refaire(&st, &mut j);
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
    assert!(doc(&st).element(o).is_some());
}

/// **Une ouverture qui ne tient pas se refuse, sans rien écrire, en disant
/// pourquoi.** Un mur de neuf cases d'épaisseur trois laisse deux cases de
/// jambage à chaque bout : de 2 à 6.
#[test]
fn une_ouverture_qui_ne_tient_pas_se_refuse_en_disant_pourquoi() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let poser_mur = |j: &mut Journal, i: &mut Interner, pts: &[[i32; 2]], base: i32| {
        fait(&st, j, |d| {
            tracer(
                &st,
                &SURFACE,
                d,
                Choix::Nouveau {
                    nom: "Épais".into(),
                    gabarit: mur(PIERRE, 3, 4),
                },
                Implantation::Mur {
                    points: pts.to_vec(),
                    ferme: false,
                    base,
                },
                MONDE,
                i,
            )
        })
        .element
        .unwrap()
    };
    let droit = poser_mur(&mut j, &mut i, &[[0, 0], [8, 0], [12, 4]], 64);
    let poteau = poser_mur(&mut j, &mut i, &[[30, 30]], 64);
    let sol = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Nouveau {
                nom: "Sol".into(),
                gabarit: Gabarit::Dalle(GabaritDalle {
                    remplissage: PIERRE.into(),
                    bordure: None,
                    epaisseur: 1,
                }),
            },
            Implantation::Dalle {
                points: vec![[40, 40], [44, 40], [44, 44]],
                haut: 63,
            },
            MONDE,
            &mut i,
        )
    })
    .element
    .unwrap();
    let n = j.entrees().len();
    assert_eq!(jambage(3), 2);
    let essai = |j: &mut Journal,
                 i: &mut Interner,
                 dim: &Dimension,
                 g: GabaritOuverture,
                 hote: u64,
                 segment: u32,
                 debut: u32| {
        let r = faire(&st, j, "essai", 0, |d| {
            tracer(
                &st,
                dim,
                d,
                Choix::Nouveau {
                    nom: "O".into(),
                    gabarit: Gabarit::Ouverture(g),
                },
                Implantation::Ouverture {
                    hote,
                    segment,
                    debut,
                    retourne: false,
                    miroir: false,
                },
                MONDE,
                i,
            )
        });
        match r {
            Err(ErreurElement::Ouverture(e)) => e,
            Err(e) => panic!("refus inattendu : {e}"),
            Ok(_) => panic!("l'ouverture n'aurait pas dû se poser"),
        }
    };
    for (debut, largeur) in [(1, 1), (6, 2), (7, 1)] {
        let e = essai(&mut j, &mut i, &SURFACE, porte(largeur), droit, 0, debut);
        assert!(
            e.contains("jambage"),
            "début {debut}, largeur {largeur} : {e}"
        );
    }
    let e = essai(
        &mut j,
        &mut i,
        &SURFACE,
        ouverture(GenreOuverture::Fenetre, None, false, 1, 4, 1),
        droit,
        0,
        3,
    );
    assert!(e.contains("monte à 5"), "{e}");
    let e = essai(&mut j, &mut i, &SURFACE, porte(1), droit, 1, 2);
    assert!(e.contains("biais"), "{e}");
    let e = essai(&mut j, &mut i, &SURFACE, porte(1), droit, 2, 0);
    assert!(e.contains("pas de pan n° 2"), "{e}");
    let e = essai(&mut j, &mut i, &SURFACE, porte(1), poteau, 0, 0);
    assert!(e.contains("poteau"), "{e}");
    let e = essai(&mut j, &mut i, &SURFACE, porte(1), sol, 0, 0);
    assert!(e.contains("pas un mur"), "{e}");
    let e = essai(&mut j, &mut i, &SURFACE, porte(1), 999, 0, 0);
    assert!(e.contains("aucun mur"), "{e}");
    let e = essai(&mut j, &mut i, &Dimension::Nether, porte(1), droit, 0, 3);
    assert!(e.contains("autre dimension"), "{e}");

    assert_eq!(j.entrees().len(), n, "aucune entrée de plus");
    for x in 0..=8 {
        assert_eq!(etat(&st, p(x, 64, 0)), PIERRE, "x = {x}");
    }
    // Aux bords permis, elle se pose.
    for (debut, largeur) in [(2, 1), (5, 2)] {
        fait(&st, &mut j, |d| {
            tracer(
                &st,
                &SURFACE,
                d,
                Choix::Nouveau {
                    nom: "O".into(),
                    gabarit: Gabarit::Ouverture(porte(largeur)),
                },
                Implantation::Ouverture {
                    hote: droit,
                    segment: 0,
                    debut,
                    retourne: false,
                    miroir: false,
                },
                MONDE,
                &mut i,
            )
        });
    }
}

/// Un type d'ouverture ne s'emploie pas pour un mur, ni l'inverse.
#[test]
fn une_ouverture_ne_se_pose_pas_avec_un_type_de_mur() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let t = fait(&st, &mut j, |d| {
        creer_type(d, "Porte", &Gabarit::Ouverture(porte(1)))
    })
    .type_id;
    let r = faire(&st, &mut j, "essai", 0, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Existant(t),
            Implantation::Mur {
                points: vec![[0, 0], [4, 0]],
                ferme: false,
                base: 64,
            },
            MONDE,
            &mut i,
        )
    });
    let Err(e) = r else { panic!() };
    assert!(
        matches!(
            e,
            ErreurElement::Categorie {
                type_: Categorie::Ouverture,
                element: Categorie::Mur
            }
        ),
        "{e}"
    );
    assert_eq!(
        e.to_string(),
        "un mur ne se pose pas avec un type de ouverture"
    );
}

// ── l'ouverture suit son mur ────────────────────────────────────────────────

/// **Changer le type du mur redessine ses ouvertures, dans la même entrée** :
/// plus épais, la porte perce les nouvelles rangées ; et UN Ctrl+Z rend le
/// mur ET la porte d'avant.
#[test]
fn changer_le_type_du_mur_redessine_ses_ouvertures() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let t = doc(&st).element(m).unwrap().type_id;
    let a = fait(&st, &mut j, |d| {
        modifier_type(&st, &SURFACE, d, t, "", &mur(PIERRE, 3, 4), &mut i)
    });
    assert_eq!(a.redessines, 2, "le mur et sa porte");
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
    for z in [-1, 1] {
        assert_eq!(etat(&st, p(3, 64, z)), AIR, "la porte perce la rangée {z}");
        assert_eq!(
            etat(&st, p(5, 64, z)),
            PIERRE,
            "le mur s'est épaissi en {z}"
        );
    }
    assert!(doc(&st).element(o).is_some());

    annuler(&st, &mut j);
    assert_eq!(etat(&st, p(3, 64, 1)), AIR, "rien d'épais avant");
    assert_eq!(etat(&st, p(5, 64, 1)), AIR);
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
}

/// Abaisser le mur sous le haut d'une fenêtre la SERRE à ce qui reste, sans
/// refus : un type de mur doit toujours pouvoir changer.
#[test]
fn un_mur_abaisse_serre_ses_ouvertures() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, _) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        vitre(1),
        (0, 3),
    );
    let t = doc(&st).element(m).unwrap().type_id;
    fait(&st, &mut j, |d| {
        modifier_type(&st, &SURFACE, d, t, "", &mur(PIERRE, 1, 2), &mut i)
    });
    assert!(etat(&st, p(3, 65, 0)).starts_with("minecraft:glass_pane"));
    assert_eq!(etat(&st, p(3, 64, 0)), PIERRE);
    assert_eq!(etat(&st, p(3, 66, 0)), AIR, "plus de mur, plus de vitre");
}

/// **Modifier un type d'ouverture redessine toutes ses ouvertures** — une
/// porte devient une vitre partout, et le mur autour ne bouge pas.
#[test]
fn modifier_un_type_d_ouverture_redessine_ses_ouvertures() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (_, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let t = doc(&st).element(o).unwrap().type_id;
    let g = ouverture(
        GenreOuverture::Fenetre,
        Some("minecraft:glass"),
        false,
        1,
        2,
        0,
    );
    let a = fait(&st, &mut j, |d| {
        modifier_type(&st, &SURFACE, d, t, "", &Gabarit::Ouverture(g), &mut i)
    });
    assert_eq!(a.redessines, 1);
    assert_eq!(etat(&st, p(3, 64, 0)), "minecraft:glass");
    assert_eq!(etat(&st, p(3, 65, 0)), "minecraft:glass");
    assert_eq!(etat(&st, p(3, 66, 0)), PIERRE);
}

/// **Retirer le mur emporte ses ouvertures**, dans la même entrée : le
/// document n'en garde aucune, l'air revient partout, et UN Ctrl+Z rend le
/// mur, la porte et le document.
#[test]
fn retirer_le_mur_emporte_ses_ouvertures() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let a = fait(&st, &mut j, |d| supprimer(&st, d, m, &mut i));
    assert_eq!(a.emportes, 1);
    let d = doc(&st);
    assert!(d.element(m).is_none() && d.element(o).is_none());
    assert_eq!(etat(&st, p(3, 64, 0)), AIR);
    assert_eq!(etat(&st, p(5, 64, 0)), AIR);
    // L'extrait du journal se relit : il porte les deux, mur d'abord.
    let Genre::Operation { params, .. } = &j.entrees().last().unwrap().genre else {
        panic!()
    };
    let x = Document::decoder(params).unwrap();
    assert_eq!(x.elements.iter().map(|e| e.id).collect::<Vec<_>>(), [m, o]);

    annuler(&st, &mut j);
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
    assert_eq!(etat(&st, p(5, 64, 0)), PIERRE);
    let d = doc(&st);
    assert!(d.element(m).is_some() && d.element(o).is_some());
}

/// **Retirer une ouverture rend le mur** sur sa baie — le mur en est l'autre
/// élément qui la couvre.
#[test]
fn retirer_une_ouverture_rend_le_mur() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 3, 4),
        &[[0, 0], [8, 0]],
        vitre(2),
        (0, 3),
    );
    let a = fait(&st, &mut j, |d| supprimer(&st, d, o, &mut i));
    assert_eq!((a.emportes, a.cases), (0, 2 * 2 * 3));
    for x in [3, 4] {
        for z in -1..=1 {
            assert_eq!(etat(&st, p(x, 65, z)), PIERRE, "({x}, {z})");
        }
    }
    let d = doc(&st);
    assert!(d.element(m).is_some() && d.element(o).is_none());
    // L'extrait porte l'ouverture ET son mur : seul, il ne se relirait pas.
    let Genre::Operation { params, .. } = &j.entrees().last().unwrap().genre else {
        panic!()
    };
    assert_eq!(Document::decoder(params).unwrap().elements.len(), 2);
}

/// **Un mur posé APRÈS l'ouverture gagne sur elle**, et la rend en partant :
/// le composite suit l'ordre des identifiants, ouvertures comprises.
#[test]
fn un_mur_pose_apres_l_ouverture_la_recouvre_puis_la_rend() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, _) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let t = doc(&st).element(m).unwrap().type_id;
    let x = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Existant(t),
            Implantation::Mur {
                points: vec![[3, -3], [3, 3]],
                ferme: false,
                base: 64,
            },
            MONDE,
            &mut i,
        )
    })
    .element
    .unwrap();
    assert_eq!(etat(&st, p(3, 64, 0)), PIERRE);
    fait(&st, &mut j, |d| supprimer(&st, d, x, &mut i));
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
    assert_eq!(etat(&st, p(3, 64, 2)), AIR);
}

/// Les `params` de la pose suffisent à la redessiner : l'extrait porte le mur
/// et son type, et le rendu qu'il donne est ce que le monde montre.
#[test]
fn les_params_de_la_pose_suffisent_a_la_redessiner() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (_, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 3, 5),
        &[[0, 0], [9, 0]],
        vitre(3),
        (0, 3),
    );
    let Genre::Operation { params, .. } = &j.entrees().last().unwrap().genre else {
        panic!()
    };
    let x = Document::decoder(params).unwrap();
    assert_eq!((x.types.len(), x.elements.len()), (2, 2));
    let r = x.rendu(x.element(o).unwrap()).unwrap();
    assert_eq!(r.cases(), 3 * 2 * 3);
    for (bloc, cases) in &r.couches {
        for c in cases.cases() {
            assert_eq!(&etat(&st, c), bloc, "{c:?}");
        }
    }
}

// ── modifier un élément ─────────────────────────────────────────────────────

/// L'implantation d'une ouverture dans le mur `hote`, pan 0.
fn dans(hote: u64, debut: u32, retourne: bool) -> Implantation {
    Implantation::Ouverture {
        hote,
        segment: 0,
        debut,
        retourne,
        miroir: false,
    }
}

/// **Une ouverture suit son mur déplacé** — sa place se compte depuis le
/// tracé du mur —, dans la même entrée de journal ; et UN Ctrl+Z rend le
/// mur ET la porte à leur place d'avant.
#[test]
fn une_ouverture_suit_son_mur_deplace() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let t = doc(&st).element(m).unwrap().type_id;
    let avant = j.entrees().len();
    let a = fait(&st, &mut j, |d| {
        modifier(
            &st,
            d,
            m,
            t,
            Implantation::Mur {
                points: vec![[0, 2], [8, 2]],
                ferme: false,
                base: 64,
            },
            &mut i,
        )
    });
    assert_eq!(j.entrees().len(), avant + 1, "UNE entrée");
    assert_eq!(a.redessines, 2, "le mur et sa porte");
    assert_eq!(etat(&st, p(3, 64, 2)), cle_porte("south", "lower", "left"));
    assert_eq!(etat(&st, p(3, 65, 2)), cle_porte("south", "upper", "left"));
    assert_eq!(etat(&st, p(3, 66, 2)), PIERRE, "le linteau a suivi");
    assert_eq!(etat(&st, p(2, 64, 2)), PIERRE);
    for (x, y) in [(3, 64), (3, 65), (3, 66), (2, 64)] {
        assert_eq!(etat(&st, p(x, y, 0)), AIR, "l'ancienne place ({x}, {y})");
    }
    assert_eq!(doc(&st).element(o).unwrap().implantation, dans(m, 3, false));

    annuler(&st, &mut j);
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
    assert_eq!(etat(&st, p(3, 64, 2)), AIR);
}

/// **Retourner une porte ne réécrit que la porte** : ses deux moitiés, et
/// pas une case du mur.
#[test]
fn retourner_une_porte_ne_reecrit_que_la_porte() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let t = doc(&st).element(o).unwrap().type_id;
    let a = fait(&st, &mut j, |d| {
        modifier(&st, d, o, t, dans(m, 3, true), &mut i)
    });
    assert_eq!((a.redessines, a.cases), (1, 2));
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("north", "lower", "left"));
    assert_eq!(etat(&st, p(3, 65, 0)), cle_porte("north", "upper", "left"));
    assert_eq!(etat(&st, p(2, 64, 0)), PIERRE);
}

/// **Une ouverture glisse le long de son pan** : sa nouvelle baie est
/// percée, l'ancienne rend le mur.
#[test]
fn une_ouverture_glisse_le_long_de_son_pan() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let t = doc(&st).element(o).unwrap().type_id;
    let a = fait(&st, &mut j, |d| {
        modifier(&st, d, o, t, dans(m, 5, false), &mut i)
    });
    assert_eq!(a.cases, 4, "deux moitiés posées, deux rendues au mur");
    assert_eq!(etat(&st, p(5, 64, 0)), cle_porte("south", "lower", "left"));
    assert_eq!(etat(&st, p(3, 64, 0)), PIERRE);
    assert_eq!(etat(&st, p(3, 65, 0)), PIERRE);
}

/// **Une ouverture dont la baie change se vérifie comme une pose** — une
/// place qui mord sur le jambage, un type trop haut pour le mur — et le
/// refus ne laisse rien.
#[test]
fn une_ouverture_qui_ne_tiendrait_pas_se_refuse_sans_rien_ecrire() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let t = doc(&st).element(o).unwrap().type_id;
    let haute = fait(&st, &mut j, |d| {
        let mut g = porte(1);
        g.hauteur = 5;
        creer_type(d, "Porte haute", &Gabarit::Ouverture(g))
    })
    .type_id;
    let (entrees, avant) = (j.entrees().len(), doc(&st));
    for (type_id, debut, raison) in [(t, 8, "ne tient pas"), (haute, 3, "le mur n'en a que 4")] {
        let e = faire(&st, &mut j, "essai", 0, |d| {
            modifier(&st, d, o, type_id, dans(m, debut, false), &mut i)
        })
        .unwrap_err();
        assert!(
            matches!(&e, ErreurElement::Ouverture(s) if s.contains(raison)),
            "{e}"
        );
    }
    assert_eq!(j.entrees().len(), entrees);
    assert_eq!(doc(&st), avant);
    assert_eq!(etat(&st, p(3, 64, 0)), cle_porte("south", "lower", "left"));
}

/// **Une ouverture qui change de PAN se revérifie, même à case égale** : sa
/// case se compte le long de SON pan, donc la même case sur un autre pan est
/// une autre baie. Sur un pan trop court, elle ne tient pas — refusée sans
/// rien écrire ; sur un pan où elle tient, elle y passe.
#[test]
fn une_ouverture_qui_change_de_pan_se_reverifie() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    // Un pan de neuf cases, puis un de trois.
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0], [8, 2]],
        porte(1),
        (0, 5),
    );
    let t = doc(&st).element(o).unwrap().type_id;
    let sur = |segment, debut| Implantation::Ouverture {
        hote: m,
        segment,
        debut,
        retourne: false,
        miroir: false,
    };
    let (entrees, avant) = (j.entrees().len(), doc(&st));
    let e = faire(&st, &mut j, "essai", 0, |d| {
        modifier(&st, d, o, t, sur(1, 5), &mut i)
    })
    .unwrap_err();
    assert!(
        matches!(&e, ErreurElement::Ouverture(s) if s.contains("ne tient pas")),
        "{e}"
    );
    assert_eq!(j.entrees().len(), entrees);
    assert_eq!(doc(&st), avant);
    fait(&st, &mut j, |d| modifier(&st, d, o, t, sur(1, 1), &mut i));
    assert_eq!(doc(&st).element(o).unwrap().implantation, sur(1, 1));
    assert_eq!(
        etat(&st, p(5, 64, 0)),
        PIERRE,
        "la baie quittée se rebouche"
    );
    assert_ne!(etat(&st, p(8, 64, 1)), PIERRE, "la nouvelle se perce");
}

/// **Retourner une porte ne bute pas sur un mur abaissé depuis** : sa baie ne
/// change pas, et le mur qui la serre ne l'empêche pas de se retourner. La
/// déplacer, si : sa nouvelle place se vérifie comme une pose.
#[test]
fn retourner_une_porte_serree_ne_bute_pas_sur_son_mur() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let tm = doc(&st).element(m).unwrap().type_id;
    let t = doc(&st).element(o).unwrap().type_id;
    fait(&st, &mut j, |d| {
        modifier_type(&st, &SURFACE, d, tm, "", &mur(PIERRE, 1, 1), &mut i)
    });
    assert_eq!(
        etat(&st, p(3, 64, 0)),
        AIR,
        "la porte ne tient plus : la baie"
    );
    let a = fait(&st, &mut j, |d| {
        modifier(&st, d, o, t, dans(m, 3, true), &mut i)
    });
    assert_eq!(a.cases, 0, "rien à réécrire : seul le document change");
    assert_eq!(doc(&st).element(o).unwrap().implantation, dans(m, 3, true));
    let e = faire(&st, &mut j, "essai", 0, |d| {
        modifier(&st, d, o, t, dans(m, 5, true), &mut i)
    })
    .unwrap_err();
    assert!(
        matches!(&e, ErreurElement::Ouverture(s) if s.contains("le mur n'en a que 1")),
        "{e}"
    );
}

/// **Une ouverture ne change pas de mur** : posée avant son nouvel hôte, le
/// document ne se relirait plus. Le refus dit quoi faire.
#[test]
fn une_ouverture_reste_dans_son_mur() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 1, 4),
        &[[0, 0], [8, 0]],
        porte(1),
        (0, 3),
    );
    let tm = doc(&st).element(m).unwrap().type_id;
    let t = doc(&st).element(o).unwrap().type_id;
    let m2 = fait(&st, &mut j, |d| {
        tracer(
            &st,
            &SURFACE,
            d,
            Choix::Existant(tm),
            Implantation::Mur {
                points: vec![[0, 10], [8, 10]],
                ferme: false,
                base: 64,
            },
            MONDE,
            &mut i,
        )
    })
    .element
    .unwrap();
    let e = faire(&st, &mut j, "essai", 0, |d| {
        modifier(&st, d, o, t, dans(m2, 3, false), &mut i)
    })
    .unwrap_err();
    assert!(
        matches!(&e, ErreurElement::Ouverture(s) if s.contains("reste dans son mur")),
        "{e}"
    );
    assert_eq!(etat(&st, p(3, 64, 10)), PIERRE);
}

/// **Les débuts possibles sont ceux que la pose accepte, et eux seuls** :
/// croisés à [`baie`] en `strict`, début par début, sur les deux axes, dans
/// les deux sens de tracé, pour plusieurs épaisseurs et largeurs — jambage
/// compris. Un pan en biais, un poteau, un pan qui n'existe pas n'en ont pas.
#[test]
fn les_debuts_possibles_sont_ceux_que_la_pose_accepte() {
    for pts in [
        vec![[0, 0], [12, 0]],
        vec![[12, 0], [0, 0]],
        vec![[0, 0], [0, 9]],
        vec![[3, 9], [3, 0], [10, 0]],
        // Cinq cases : UNE seule tient quand le pan fait juste deux jambages
        // et la baie — une porte de trois dans un mur d'un, ou d'une dans un
        // mur de quatre. Les bornes se touchent, et la place existe.
        vec![[0, 0], [4, 0]],
    ] {
        for (epaisseur, largeur) in [(1, 1), (1, 3), (3, 2), (4, 1), (5, 6)] {
            let Gabarit::Mur(m) = mur(PIERRE, epaisseur, 4) else {
                unreachable!()
            };
            let hote = Element {
                id: 2,
                type_id: 1,
                dim: SURFACE,
                monde: MONDE,
                implantation: Implantation::Mur {
                    points: pts.clone(),
                    ferme: false,
                    base: 64,
                },
            };
            let g = porte(largeur);
            for segment in 0..pts.len() as u32 - 1 {
                let acceptes: Vec<u32> = (0..40)
                    .filter(|&d| baie(&m, &hote, &g, segment, d, true).is_ok())
                    .collect();
                let attendu = debuts_possibles(&m, &hote, &g, segment)
                    .map(|(lo, hi)| (lo..=hi).collect::<Vec<_>>())
                    .unwrap_or_default();
                assert_eq!(
                    acceptes, attendu,
                    "{pts:?} pan {segment}, épaisseur {epaisseur}, largeur {largeur}"
                );
            }
        }
    }
    let Gabarit::Mur(m) = mur(PIERRE, 1, 4) else {
        unreachable!()
    };
    let avec = |points: Vec<[i32; 2]>| Element {
        id: 2,
        type_id: 1,
        dim: SURFACE,
        monde: MONDE,
        implantation: Implantation::Mur {
            points,
            ferme: false,
            base: 64,
        },
    };
    assert_eq!(
        debuts_possibles(&m, &avec(vec![[0, 0], [8, 8]]), &porte(1), 0),
        None,
        "en biais"
    );
    assert_eq!(
        debuts_possibles(&m, &avec(vec![[0, 0], [0, 0]]), &porte(1), 0),
        None,
        "poteau"
    );
    assert_eq!(
        debuts_possibles(&m, &avec(vec![[0, 0], [8, 0]]), &porte(1), 1),
        None,
        "pas de pan 1"
    );
    assert_eq!(
        debuts_possibles(&m, &avec(vec![[0, 0], [2, 0]]), &porte(2), 0),
        None,
        "trop court"
    );
}

/// Les paramètres d'une ouverture modifiée portent aussi son MUR : seuls,
/// ils ne se reliraient pas.
#[test]
fn les_params_d_une_ouverture_modifiee_portent_son_mur() {
    let st = vide();
    let mut j = Journal::new();
    let mut i = Interner::new();
    let (m, o) = mur_et_ouverture(
        &st,
        &mut j,
        &mut i,
        mur(PIERRE, 3, 5),
        &[[0, 0], [9, 0]],
        vitre(2),
        (0, 3),
    );
    let t = doc(&st).element(o).unwrap().type_id;
    fait(&st, &mut j, |d| {
        modifier(&st, d, o, t, dans(m, 5, false), &mut i)
    });
    let Genre::Operation { params, .. } = &j.entrees().last().unwrap().genre else {
        panic!()
    };
    let x = Document::decoder(params).unwrap();
    assert_eq!(x.elements.iter().map(|e| e.id).collect::<Vec<_>>(), [m, o]);
    let r = x.rendu(x.element(o).unwrap()).unwrap();
    assert_eq!(r.cases(), 2 * 2 * 3);
    for (bloc, cases) in &r.couches {
        for c in cases.cases() {
            assert_eq!(&etat(&st, c), bloc, "{c:?}");
        }
    }
}

// ── viser ───────────────────────────────────────────────────────────────────

/// **Une ouverture couvre toute sa baie**, et c'est elle que le curseur
/// trouve ; mais le MUR reste ce qu'une autre ouverture vise.
#[test]
fn l_ouverture_couvre_sa_baie_et_ne_cache_pas_son_mur() {
    let d = document(
        mur(PIERRE, 3, 4),
        &[[0, 0], [8, 0]],
        false,
        vitre(2),
        pose(0, 3),
    );
    let o = d.element(4).unwrap();
    assert_eq!(d.emprise(o), Some(BBox::new(p(3, 65, -1), p(4, 66, 1))));
    assert!(d.contient(o, p(4, 66, 1)));
    assert!(!d.contient(o, p(5, 66, 1)));
    let sous = |q| d.element_en(&SURFACE, q).map(|e| e.id);
    assert_eq!(sous(p(3, 65, 1)), Some(4));
    assert_eq!(sous(p(3, 64, 1)), Some(2));
    assert_eq!(d.mur_en(&SURFACE, p(3, 65, 1)).map(|e| e.id), Some(2));
    assert_eq!(d.mur_en(&Dimension::Nether, p(3, 65, 1)), None);
}

/// **Deux murs se croisent : le DERNIER posé gagne**, comme dans le
/// composite — c'est celui que l'on voit, donc celui où l'on perce.
#[test]
fn au_croisement_de_deux_murs_le_dernier_pose_est_vise() {
    let mut d = document(
        mur(PIERRE, 1, 4),
        &[[0, 0], [10, 0]],
        false,
        vitre(1),
        pose(0, 3),
    );
    d.elements.push(Element {
        id: 5,
        type_id: 1,
        dim: SURFACE,
        monde: MONDE,
        implantation: Implantation::Mur {
            points: vec![[5, -4], [5, 4]],
            ferme: false,
            base: 64,
        },
    });
    d.prochain = 6;
    assert_eq!(d.mur_en(&SURFACE, p(5, 65, 0)).map(|e| e.id), Some(5));
    assert_eq!(d.mur_en(&SURFACE, p(6, 65, 0)).map(|e| e.id), Some(2));
}

/// **Une ouverture serrée ne mord jamais sur un jambage.** Élargie après
/// coup au-delà de son pan, elle s'arrête une case avant le bout — sinon
/// elle percerait le coin, donc le mur d'à côté. Et un mur ÉPAISSI élargit
/// ses jambages : l'ouverture recule d'autant au début du pan.
#[test]
fn une_ouverture_elargie_s_arrete_au_jambage() {
    // Un pan de 11 cases, une vitre posée au début 7 : elle tient sur une.
    let mut d = document(
        mur(PIERRE, 1, 4),
        &[[0, 0], [10, 0], [10, 6]],
        false,
        vitre(1),
        pose(0, 7),
    );
    // Élargie à 5 : de 7 à 11, mais le jambage garde la case 10.
    if let Gabarit::Ouverture(g) = &mut d.types[1].gabarit {
        g.largeur = 5;
    }
    let b = d.emprise(d.element(4).unwrap()).unwrap();
    assert_eq!((b.min.x, b.max.x), (7, 9), "le coin x = 10 reste au mur");
    assert_eq!(
        bloc(&d, p(10, 65, 0)),
        None,
        "le rendu ne touche pas au coin"
    );
    assert_eq!(
        bloc(&d, p(9, 65, 0)).as_deref(),
        Some("minecraft:glass_pane|east=true,north=false,south=false,waterlogged=false,west=true")
    );

    // Un mur épaissi à 3 : jambage de 2 — une ouverture posée au début 1
    // perd sa première case.
    let mut d = document(
        mur(PIERRE, 3, 4),
        &[[0, 0], [10, 0]],
        false,
        vitre(3),
        pose(0, 1),
    );
    let b = d.emprise(d.element(4).unwrap()).unwrap();
    assert_eq!((b.min.x, b.max.x), (2, 3));
    // Les VITRES aussi : pas une case de verre dans le jambage, où elle
    // remplacerait le coin sans que la boîte le dise.
    assert_eq!(bloc(&d, p(1, 65, 0)), None);
    assert!(bloc(&d, p(2, 65, 0)).is_some_and(|b| b.starts_with("minecraft:glass_pane")));
    // Rien entre les jambages : rien à percer.
    d.types[0].gabarit = mur(PIERRE, 3, 4);
    if let Implantation::Ouverture { debut, .. } = &mut d.elements[1].implantation {
        *debut = 9;
    }
    assert_eq!(d.emprise(d.element(4).unwrap()), None);
}

/// **Le curseur désigne le pan et CENTRE l'ouverture**, serrée entre les
/// jambages ; une largeur paire penche dans le sens du pan.
#[test]
fn placer_une_ouverture_centre_sur_le_curseur_entre_les_jambages() {
    let m = |epaisseur| GabaritMur {
        remplissage: PIERRE.into(),
        cadre: None,
        entraxe: 0,
        epaisseur,
        hauteur: 4,
    };
    let hote = |pts: &[[i32; 2]], ferme| Element {
        id: 2,
        type_id: 1,
        dim: SURFACE,
        monde: MONDE,
        implantation: Implantation::Mur {
            points: pts.to_vec(),
            ferme,
            base: 64,
        },
    };
    let droit = hote(&[[0, 0], [10, 0]], false);
    let place = |g: &GabaritOuverture, q| placer_ouverture(&m(1), &droit, g, q);
    assert_eq!(place(&porte(1), [5, 0]), Some((0, 5)));
    assert_eq!(place(&porte(1), [0, 0]), Some((0, 1)), "serrée au jambage");
    assert_eq!(place(&porte(1), [10, 0]), Some((0, 9)));
    assert_eq!(place(&vitre(3), [5, 0]), Some((0, 4)));
    assert_eq!(place(&porte(2), [5, 0]), Some((0, 5)));
    assert_eq!(place(&porte(1), [5, 1]), None, "hors de l'épaisseur");
    assert_eq!(place(&porte(1), [11, 0]), None, "au-delà du pan");
    // Le pan dans l'autre sens : le rang se compte depuis son premier point.
    let envers = hote(&[[10, 0], [0, 0]], false);
    assert_eq!(
        placer_ouverture(&m(1), &envers, &porte(1), [7, 0]),
        Some((0, 3))
    );
    // Épais : la bande entière vise, et le jambage grandit.
    assert_eq!(
        placer_ouverture(&m(3), &droit, &porte(1), [0, 1]),
        Some((0, 2))
    );
    assert_eq!(placer_ouverture(&m(3), &droit, &porte(1), [5, -2]), None);
    // Une pièce : chaque pan répond chez lui, et un coin va au premier.
    let piece = hote(&[[0, 0], [6, 0], [6, 6], [0, 6]], true);
    assert_eq!(
        placer_ouverture(&m(1), &piece, &porte(1), [6, 3]),
        Some((1, 3))
    );
    // Le pan de fermeture va de (0, 6) à (0, 0) : z = 4 y est au rang 2.
    assert_eq!(
        placer_ouverture(&m(1), &piece, &porte(1), [0, 4]),
        Some((3, 2))
    );
    assert_eq!(
        placer_ouverture(&m(1), &piece, &porte(1), [6, 0]),
        Some((0, 5))
    );
    // Trop court pour l'ouverture, ou en biais : nulle part.
    let court = hote(&[[0, 0], [2, 0]], false);
    assert_eq!(placer_ouverture(&m(1), &court, &porte(2), [1, 0]), None);
    let biais = hote(&[[0, 0], [5, 5]], false);
    assert_eq!(placer_ouverture(&m(1), &biais, &porte(1), [2, 2]), None);
}

// ── le document ─────────────────────────────────────────────────────────────

fn avec_ouverture() -> Document {
    document(
        mur("minecraft:oak_planks", 2, 5),
        &[[0, 0], [10, 0], [10, 10]],
        false,
        ouverture(
            GenreOuverture::Fenetre,
            Some("minecraft:glass_pane"),
            true,
            2,
            2,
            1,
        ),
        Implantation::Ouverture {
            hote: 2,
            segment: 1,
            debut: 4,
            retourne: true,
            miroir: true,
        },
    )
}

/// **Un document avec des ouvertures s'écrit en version 2, un document sans
/// en version 1** : un lecteur d'avant les ouvertures relit tout ce qu'il
/// comprend, et refuse en disant « plus récente » ce qu'il ne comprend pas.
#[test]
fn le_document_avec_ouvertures_fait_l_aller_retour_en_version_2() {
    let d = avec_ouverture();
    let b = d.encoder();
    assert_eq!(&b[4..6], &[2, 0]);
    assert_eq!(Document::decoder(&b).unwrap(), d);

    let mut sans = d.clone();
    sans.types.truncate(1);
    sans.elements.truncate(1);
    assert_eq!(&sans.encoder()[4..6], &[1, 0]);
    // Un type d'ouverture SANS ouverture suffit à monter la version.
    let mut type_seul = d.clone();
    type_seul.elements.truncate(1);
    assert_eq!(&type_seul.encoder()[4..6], &[2, 0]);
    assert_eq!(Document::decoder(&type_seul.encoder()).unwrap(), type_seul);
}

#[test]
fn un_document_avec_ouvertures_tronque_se_refuse_a_chaque_longueur() {
    let b = avec_ouverture().encoder();
    for n in 1..b.len() {
        assert!(Document::decoder(&b[..n]).is_err(), "tronqué à {n}");
    }
}

/// **Une ouverture qui ne désigne pas un vrai pan de mur se refuse** — le
/// document entier : la lire ferait percer des murs que personne n'a visés.
#[test]
fn une_ouverture_douteuse_fait_refuser_le_document() {
    let refuse = |d: &Document, quoi: &str| {
        assert!(Document::decoder(&d.encoder()).is_err(), "{quoi}");
    };
    let ouv = |d: &mut Document, f: &dyn Fn(&mut u64, &mut u32, &mut u32)| {
        if let Implantation::Ouverture {
            hote,
            segment,
            debut,
            ..
        } = &mut d.elements[1].implantation
        {
            f(hote, segment, debut);
        }
    };
    let mut d = avec_ouverture();
    ouv(&mut d, &|h, _, _| *h = 77);
    refuse(&d, "un mur absent");
    let mut d = avec_ouverture();
    ouv(&mut d, &|_, s, _| *s = 2);
    refuse(&d, "un pan qui n'existe pas");
    let mut d = avec_ouverture();
    ouv(&mut d, &|_, _, b| *b = 11);
    refuse(&d, "un début au-delà du pan");
    let mut d = avec_ouverture();
    if let Implantation::Mur { points, .. } = &mut d.elements[0].implantation {
        points[2] = [14, 10];
    }
    refuse(&d, "un pan en biais");
    let mut d = avec_ouverture();
    d.elements[1].dim = Dimension::Nether;
    refuse(&d, "une autre dimension que son mur");
    // Les numéros échangés : l'ouverture devient le n° 2, son mur le n° 4.
    // Rien d'autre ne cloche — l'hôte existe, c'est un mur, le pan est droit
    // — donc seul l'ORDRE peut faire refuser. (Première écriture : l'échange
    // faisait viser le mur par l'aide `ouv`, l'ouverture gardait l'hôte
    // n° 2 disparu, et le document était refusé pour une autre raison — la
    // mutation qui retirait la règle survivait.)
    let mut d = avec_ouverture();
    d.elements.swap(0, 1);
    d.elements[0].id = 2;
    d.elements[1].id = 4;
    let Implantation::Ouverture { hote, .. } = &mut d.elements[0].implantation else {
        panic!()
    };
    *hote = 4;
    refuse(&d, "un mur posé APRÈS son ouverture");
    // Une ouverture dont l'hôte est une dalle.
    let mut d = avec_ouverture();
    d.types[0].gabarit = Gabarit::Dalle(GabaritDalle {
        remplissage: PIERRE.into(),
        bordure: None,
        epaisseur: 1,
    });
    d.elements[0].implantation = Implantation::Dalle {
        points: vec![[0, 0], [4, 0], [4, 4]],
        haut: 63,
    };
    refuse(&d, "une dalle pour hôte");
    // Un gabarit non canonique : une vitre reliée sans bloc.
    let mut d = avec_ouverture();
    d.types[1].gabarit =
        Gabarit::Ouverture(ouverture(GenreOuverture::Fenetre, None, true, 1, 2, 1));
    refuse(&d, "un gabarit non canonique");

    // Une ouverture dans un document qui se dit de version 1 : aucun
    // écrivain ne l'a produit.
    let mut b = avec_ouverture().encoder();
    b[4] = 1;
    assert!(Document::decoder(&b).is_err());
    // Un booléen qui n'est ni 0 ni 1.
    let b = avec_ouverture().encoder();
    let n = b.len();
    let mut forge = b.clone();
    forge[n - 1] = 2;
    assert!(Document::decoder(&forge).is_err());
}

// ── les gabarits ────────────────────────────────────────────────────────────

#[test]
fn un_gabarit_d_ouverture_se_normalise_ou_se_refuse_en_nommant_son_champ() {
    let g = Gabarit::Ouverture(ouverture(
        GenreOuverture::Porte,
        Some("oak_door"),
        true,
        2,
        3,
        0,
    ))
    .normaliser()
    .unwrap();
    assert_eq!(
        g,
        Gabarit::Ouverture(ouverture(
            GenreOuverture::Porte,
            Some("minecraft:oak_door"),
            false,
            2,
            3,
            0
        )),
        "une porte ne se relie pas"
    );
    let passage = Gabarit::Ouverture(ouverture(GenreOuverture::Porte, None, false, 2, 1, 0));
    assert!(passage.normaliser().is_ok(), "un passage d'un bloc de haut");
    for (g, champ) in [
        (
            ouverture(GenreOuverture::Porte, Some("oak_door"), false, 3, 2, 0),
            "largeur",
        ),
        (
            ouverture(GenreOuverture::Fenetre, None, false, 0, 2, 0),
            "largeur",
        ),
        (
            ouverture(GenreOuverture::Fenetre, None, false, 65, 2, 0),
            "largeur",
        ),
        (
            ouverture(GenreOuverture::Porte, Some("oak_door"), false, 1, 1, 0),
            "hauteur",
        ),
        (
            ouverture(GenreOuverture::Fenetre, None, false, 1, 0, 0),
            "hauteur",
        ),
        (
            ouverture(GenreOuverture::Fenetre, None, false, 1, 2, 384),
            "allège",
        ),
        (
            ouverture(GenreOuverture::Fenetre, Some(" "), false, 1, 2, 0),
            "remplissage",
        ),
    ] {
        let e = Gabarit::Ouverture(g).normaliser().unwrap_err();
        assert!(e.starts_with(champ), "« {e} » ne nomme pas {champ}");
    }
}
