//! **Une forme LIBRE se copie, se coupe et se déplace pour ce qu'elle EST.**
//!
//! Un lasso, une baguette, un pinceau rendent des cases — un arbre sans le
//! terrain qui l'entoure. Copier ou déplacer leur BOÎTE emporterait le
//! terrain, et c'est le défaut qui se lit « le lasso ne sert à rien ». Chaque
//! test ici pose des blocs reconnaissables DANS la boîte et HORS de la forme,
//! et vérifie qu'ils n'ont pas bougé — c'est la seule façon de séparer la
//! forme de sa boîte.

use tf_anvil::Interner;
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{construire, Params, Valeur};
use tf_ops::edition::{appliquer, copier, copier_dans, deplacer_dans};
use tf_ops::executer::{executer, Options};
use tf_ops::plan::Plan;
use tf_ops::presse::Presse;
use tf_ops::{Ensemble, Forme, Masque, Motif, Pas};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::source::{Dimension, Folder, MemorySource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

fn staging() -> Staging<MemorySource, MemorySource> {
    let m = MemorySource::new();
    m.put_region(SURFACE, DOSSIER, ZERO, region(&Terrain::peuplee(2)));
    Staging::new(m, MemorySource::new())
}

fn boite(a: (i32, i32, i32), b: (i32, i32, i32)) -> BBox {
    BBox::new(BlockPos::new(a.0, a.1, a.2), BlockPos::new(b.0, b.1, b.2))
}

fn cases(c: &[(i32, i32, i32)]) -> Ensemble {
    c.iter().map(|&(x, y, z)| BlockPos::new(x, y, z)).collect()
}

/// Une boîte de 4 × 1 × 4 entièrement en pierre de bedrock, et sa DIAGONALE
/// comme forme : quatre cases dedans, douze dans la boîte mais dehors.
fn diagonale(
    st: &Staging<MemorySource, MemorySource>,
    i: &mut Interner,
) -> (BBox, Ensemble, tf_anvil::StateId) {
    let marque = i.intern("minecraft:bedrock");
    let sel = boite((4, -40, 4), (7, -40, 7));
    appliquer(
        st,
        &SURFACE,
        DOSSIER,
        &sel,
        &Plan::nouveau(Masque::Tout, Motif::Bloc(marque)),
        i,
    )
    .unwrap();
    let forme = cases(&[(4, -40, 4), (5, -40, 5), (6, -40, 6), (7, -40, 7)]);
    (sel, forme, marque)
}

// ── le presse-papiers ───────────────────────────────────────────────────────

/// La restriction, seule : l'index est YZX, la forme est en MONDE, et le coin
/// fait la jonction. Un coin oublié (la forme lue en local) ne garderait rien
/// ici — les cases de la forme sont loin de l'origine.
#[test]
fn restreindre_ne_garde_que_les_cases_de_la_forme() {
    let mut p = Presse::uniforme([3, 2, 1], 9);
    p.blocs = vec![1, 2, 3, 4, 5, 6];
    let coin = BlockPos::new(100, 20, -30);
    // Locales (0, 0, 0) et (2, 1, 0) : les indices 0 et 5.
    let forme = Forme::cases(cases(&[(100, 20, -30), (102, 21, -30)]));
    p.restreindre(coin, &forme, 0);
    assert_eq!(p.blocs, vec![1, 0, 0, 0, 0, 6]);

    // Une boîte garde tout : c'est le chemin de `//copy` ordinaire.
    let mut q = Presse::uniforme([3, 2, 1], 9);
    q.blocs = vec![1, 2, 3, 4, 5, 6];
    q.restreindre(coin, &Forme::Boite, 0);
    assert_eq!(q.blocs, vec![1, 2, 3, 4, 5, 6]);
}

#[test]
fn copier_une_forme_ne_prend_que_la_forme() {
    let st = staging();
    let mut i = Interner::new();
    let air = i.intern("minecraft:air");
    let (sel, forme, marque) = diagonale(&st, &mut i);

    let libre = copier_dans(
        &st,
        &SURFACE,
        DOSSIER,
        &sel,
        &Forme::cases(forme.clone()),
        &mut i,
    )
    .unwrap();
    assert_eq!(
        libre.taille,
        [4, 1, 4],
        "le repère du collage reste la boîte"
    );
    for z in 0..4u32 {
        for x in 0..4u32 {
            let attendu = if x == z { marque } else { air };
            assert_eq!(libre.get(x, 0, z), Some(attendu), "case ({x}, {z})");
        }
    }
}

/// Le presse-papiers d'une forme ne garde que les coffres de la forme. Un
/// coffre hors d'elle resterait sinon dans l'extrait, sur une case d'air :
/// exporté, il donnerait un `.schem` qui annonce un coffre là où il n'y a
/// rien ; collé avec l'air, il écraserait le coffre de l'arrivée.
#[test]
fn copier_une_forme_laisse_les_coffres_qui_n_en_sont_pas() {
    let st = staging();
    let mut i = Interner::new();
    let sel = boite((0, -64, 0), (15, 127, 15));
    let tout = copier(&st, &SURFACE, DOSSIER, &sel, &mut i).unwrap();
    assert!(tout.entites.len() >= 2, "il faut deux coffres pour séparer");
    let reste = tout.entites[0].case;
    let mut forme = Ensemble::depuis_boite(&sel);
    assert!(forme.retirer(BlockPos::new(
        sel.min.x + reste[0],
        sel.min.y + reste[1],
        sel.min.z + reste[2],
    )));
    let libre = copier_dans(&st, &SURFACE, DOSSIER, &sel, &Forme::cases(forme), &mut i).unwrap();
    assert_eq!(libre.entites.len(), tout.entites.len() - 1);
    assert!(
        libre.entites.iter().all(|e| e.case != reste),
        "le coffre exclu"
    );
}

// ── déplacer ────────────────────────────────────────────────────────────────

fn sans_air(d: [i32; 3], air: tf_anvil::StateId) -> Pas {
    Pas {
        d,
        avec_air: false,
        air,
        compter: false,
    }
}

#[test]
fn deplacer_une_forme_laisse_le_reste_de_sa_boite() {
    let st = staging();
    let mut i = Interner::new();
    let air = i.intern("minecraft:air");
    let (sel, forme, marque) = diagonale(&st, &mut i);
    let d = [32, 0, 0];
    let arrivee = boite((36, -40, 4), (39, -40, 7));
    let avant_la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();
    assert!(
        avant_la_bas.blocs.iter().all(|&b| b != marque && b != air),
        "il faut du terrain reconnaissable à l'arrivée"
    );

    deplacer_dans(
        &st,
        &SURFACE,
        DOSSIER,
        &sel,
        &Forme::cases(forme),
        sans_air(d, air),
        air,
        &mut i,
    )
    .unwrap();

    let ici = copier(&st, &SURFACE, DOSSIER, &sel, &mut i).unwrap();
    let la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();
    for z in 0..4u32 {
        for x in 0..4u32 {
            if x == z {
                assert_eq!(ici.get(x, 0, z), Some(air), "partie : ({x}, {z})");
                assert_eq!(la_bas.get(x, 0, z), Some(marque), "arrivée : ({x}, {z})");
            } else {
                assert_eq!(ici.get(x, 0, z), Some(marque), "restée : ({x}, {z})");
                assert_eq!(
                    la_bas.get(x, 0, z),
                    avant_la_bas.get(x, 0, z),
                    "le terrain d'arrivée hors de la forme est intact : ({x}, {z})"
                );
            }
        }
    }
}

/// **Avec l'air, le DEHORS ne s'écrit toujours pas.** L'air de la forme part
/// — une case vide de la forme vide aussi sa case d'arrivée — mais les cases
/// de la boîte hors de la forme ne doivent rien écraser. Les confondre avec
/// de l'air ferait creuser un rectangle à l'arrivée autour de ce qu'on
/// déplace.
#[test]
fn deplacer_une_forme_avec_l_air_n_ecrit_jamais_le_dehors() {
    let st = staging();
    let mut i = Interner::new();
    let air = i.intern("minecraft:air");
    let (sel, forme, marque) = diagonale(&st, &mut i);
    // Une case de la forme vidée d'abord : son air doit voyager.
    appliquer(
        &st,
        &SURFACE,
        DOSSIER,
        &boite((5, -40, 5), (5, -40, 5)),
        &Plan::nouveau(Masque::Tout, Motif::Bloc(air)),
        &i,
    )
    .unwrap();
    let arrivee = boite((36, -40, 4), (39, -40, 7));
    let avant_la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();

    let avec_air = Pas {
        avec_air: true,
        ..sans_air([32, 0, 0], air)
    };
    deplacer_dans(
        &st,
        &SURFACE,
        DOSSIER,
        &sel,
        &Forme::cases(forme),
        avec_air,
        air,
        &mut i,
    )
    .unwrap();

    let la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();
    for z in 0..4u32 {
        for x in 0..4u32 {
            let attendu = match (x == z, x) {
                (true, 1) => Some(air),
                (true, _) => Some(marque),
                (false, _) => avant_la_bas.get(x, 0, z),
            };
            assert_eq!(la_bas.get(x, 0, z), attendu, "arrivée : ({x}, {z})");
        }
    }
}

/// Un coffre dans la boîte mais HORS de la forme reste là où son bloc reste.
/// Il partirait sinon avec l'extrait et se reposerait à l'arrivée sur un bloc
/// qui n'a pas bougé — un coffre fantôme, et l'original vide.
#[test]
fn deplacer_une_forme_laisse_le_coffre_qui_n_en_est_pas() {
    let st = staging();
    let mut i = Interner::new();
    let air = i.intern("minecraft:air");
    let sel = boite((0, -64, 0), (15, 127, 15));
    let avant = copier(&st, &SURFACE, DOSSIER, &sel, &mut i).unwrap();
    assert!(
        avant.entites.len() >= 2,
        "il faut deux coffres pour séparer"
    );
    let reste = avant.entites[0].case;
    let monde = BlockPos::new(
        sel.min.x + reste[0],
        sel.min.y + reste[1],
        sel.min.z + reste[2],
    );
    let mut forme = Ensemble::depuis_boite(&sel);
    assert!(forme.retirer(monde));
    // La fixture pose ses coffres aux MÊMES places locales dans chaque chunk :
    // l'arrivée a les siens, qu'il faut connaître avant.
    let arrivee = boite((64, -64, 64), (79, 127, 79));
    let avant_la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();

    let r = deplacer_dans(
        &st,
        &SURFACE,
        DOSSIER,
        &sel,
        &Forme::cases(forme),
        sans_air([64, 0, 64], air),
        air,
        &mut i,
    )
    .unwrap();
    assert_eq!(r.entites_posees, avant.entites.len() as u64 - 1);

    let ici = copier(&st, &SURFACE, DOSSIER, &sel, &mut i).unwrap();
    assert_eq!(ici.entites.len(), 1, "le coffre hors de la forme est resté");
    assert_eq!(ici.entites[0].case, reste);
    assert_eq!(
        ici.get(reste[0] as u32, reste[1] as u32, reste[2] as u32),
        avant.get(reste[0] as u32, reste[1] as u32, reste[2] as u32),
        "et son bloc avec lui"
    );
    let la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();
    for e in &avant.entites[1..] {
        assert!(
            la_bas.entites.iter().any(|a| a.case == e.case),
            "le coffre de {:?} est arrivé",
            e.case
        );
    }
    // À la place du coffre resté, l'arrivée garde ce qu'elle avait : la case
    // n'était pas dans la forme, donc rien n'y a été écrit.
    let compte = |p: &Presse| p.entites.iter().filter(|e| e.case == reste).count();
    assert_eq!(
        compte(&la_bas),
        compte(&avant_la_bas),
        "aucun double à l'arrivée"
    );
}

/// La forme voyage du NOM jusqu'au calcul : c'est la jonction qu'un hôte
/// emprunte, et `deplacer` l'ignorait.
#[test]
fn l_executeur_transmet_la_forme_au_deplacement() {
    let st = staging();
    let mut i = Interner::new();
    let (sel, forme, marque) = diagonale(&st, &mut i);
    let mut p = Params::new();
    p.poser("decalage", Valeur::Vecteur([32, 0, 0]));
    p.poser("remplir", Valeur::texte("minecraft:air"));
    let travail = construire("deplacer", &p, &mut i).unwrap();
    let opts = Options {
        forme: Forme::cases(forme),
        ..Options::default()
    };
    executer(&travail, &st, &SURFACE, DOSSIER, &sel, &mut i, &opts).unwrap();

    let ici = copier(&st, &SURFACE, DOSSIER, &sel, &mut i).unwrap();
    let restees = ici.blocs.iter().filter(|&&b| b == marque).count();
    assert_eq!(restees, 12, "les douze cases hors de la diagonale restent");
}

/// **Dupliquer un lasso ne pose que le lasso** (`copier-vers` avec une
/// forme, le chemin de Ctrl+J) — et avec l'air, l'air de la FORME s'écrit
/// pendant que son dehors, jamais.
#[test]
fn copier_vers_une_forme_ne_pose_que_la_forme() {
    for avec_air in [false, true] {
        let st = staging();
        let mut i = Interner::new();
        let air = i.intern("minecraft:air");
        let (sel, forme, marque) = diagonale(&st, &mut i);
        // Une case de la forme vidée : son air voyage — ou non, sans l'air.
        appliquer(
            &st,
            &SURFACE,
            DOSSIER,
            &boite((5, -40, 5), (5, -40, 5)),
            &Plan::nouveau(Masque::Tout, Motif::Bloc(air)),
            &i,
        )
        .unwrap();
        let arrivee = boite((36, -40, 4), (39, -40, 7));
        let avant_la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();

        let mut p = Params::new();
        p.poser("decalage", Valeur::Vecteur([32, 0, 0]));
        let travail = construire("copier-vers", &p, &mut i).unwrap();
        let opts = Options {
            forme: Forme::cases(forme),
            avec_air,
            ..Options::default()
        };
        executer(&travail, &st, &SURFACE, DOSSIER, &sel, &mut i, &opts).unwrap();

        let la_bas = copier(&st, &SURFACE, DOSSIER, &arrivee, &mut i).unwrap();
        for z in 0..4u32 {
            for x in 0..4u32 {
                let attendu = match (x == z, x) {
                    (true, 1) if avec_air => Some(air),
                    (true, 1) => avant_la_bas.get(x, 0, z),
                    (true, _) => Some(marque),
                    (false, _) => avant_la_bas.get(x, 0, z),
                };
                assert_eq!(
                    la_bas.get(x, 0, z),
                    attendu,
                    "avec l'air : {avec_air}, arrivée ({x}, {z})"
                );
            }
        }
        // Et la source est intacte : c'est une copie.
        let ici = copier(&st, &SURFACE, DOSSIER, &sel, &mut i).unwrap();
        assert_eq!(ici.blocs.iter().filter(|&&b| b == marque).count(), 15);
    }
}

/// **Le dehors d'une forme n'est pas un état que la règle a oublié.** Avec
/// l'air, il voyage MARQUÉ dans l'extrait, et une transformation le croise :
/// une règle qui connaît tout ne doit rien laisser d'intact. Compter le
/// marqueur annoncerait un trou de la table de rotation qui n'existe pas.
#[test]
fn copier_vers_une_forme_tournee_n_annonce_pas_son_dehors() {
    let st = staging();
    let mut i = Interner::new();
    let (sel, forme, _) = diagonale(&st, &mut i);
    let mut p = Params::new();
    p.poser("decalage", Valeur::Vecteur([32, 0, 0]));
    p.poser(
        "transformation",
        Valeur::Transformation(Some(tf_blocks::Transfo::Rot180)),
    );
    let travail = construire("copier-vers", &p, &mut i).unwrap();
    let identite = |cle: &str, _: tf_blocks::Transfo| Some(cle.to_string());
    let opts = Options {
        forme: Forme::cases(forme),
        avec_air: true,
        regle: Some(&identite),
        ..Options::default()
    };
    let cr = executer(&travail, &st, &SURFACE, DOSSIER, &sel, &mut i, &opts).unwrap();
    assert!(!cr.sans_regle);
    assert!(cr.intacts.is_empty(), "{:?}", cr.intacts);
}

// ── décaler un ensemble ─────────────────────────────────────────────────────

/// `decale` contre la définition case par case, sur des cases semées à cheval
/// sur des sections, en négatif comme en positif, et pour des décalages qui
/// prennent les deux chemins — multiple de seize ou non.
#[test]
fn decaler_un_ensemble_rend_les_memes_cases_decalees() {
    let mut e = Ensemble::new();
    let mut h: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..3000 {
        h ^= h << 13;
        h ^= h >> 7;
        h ^= h << 17;
        let x = (h % 70) as i32 - 35;
        let y = ((h >> 20) % 40) as i32 - 20;
        let z = ((h >> 40) % 70) as i32 - 35;
        e.inserer(BlockPos::new(x, y, z));
    }
    // Une rangée pleine qui traverse deux sections, pour la plage de 16.
    e.inserer_rangee(3, 3, -16, 15);

    for d in [
        [0, 0, 0],
        [1, 0, 0],
        [-17, 5, 31],
        [16, -32, 48],
        [15, 15, 15],
        [-1, -1, -1],
    ] {
        let attendu: Ensemble = e
            .cases()
            .map(|p| BlockPos::new(p.x + d[0], p.y + d[1], p.z + d[2]))
            .collect();
        let obtenu = e.decale(d);
        assert_eq!(obtenu.len(), e.len(), "décalage {d:?}");
        assert!(obtenu == attendu, "décalage {d:?}");
    }
}
