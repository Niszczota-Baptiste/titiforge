//! **La boucle complète : nommer, exécuter, journaliser, annuler, refaire.**
//!
//! `catalogue.rs` dit ce qu'une opération prend, `executer.rs` dit comment on
//! la fait, `rejouer` la défait. Chacun est testé de son côté ; ce fichier
//! teste ce qu'aucun des trois ne peut prouver seul — que la chaîne tient
//! d'un bout à l'autre, sur des OCTETS et pas sur des comptes.
//!
//! C'est le prolongement direct de `edition.rs`, un cran plus haut : là-bas on
//! part d'un `Plan` écrit à la main, ici on part d'un NOM et de paramètres,
//! comme un hôte le fera.

use tf_anvil::Interner;
use tf_anvil::{chunk::scan, codec::inflate, region::read};
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{construire, Params, Valeur, OPS};
use tf_ops::edition::{rejouer, Erreur, Sens};
use tf_ops::executer::{executer, Options};
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::journal::Journal;
use tf_world::source::{Dimension, Folder, MemorySource, RegionSource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const DOSSIER: Folder = Folder::Region;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

fn monde() -> (MemorySource, Vec<u8>) {
    let t = Terrain::petite();
    let brut = region(&t);
    let m = MemorySource::new();
    m.put_region(SURFACE, DOSSIER, ZERO, brut.clone());
    (m, brut)
}

fn staging(src: MemorySource) -> Staging<MemorySource, MemorySource> {
    Staging::new(src, MemorySource::new())
}

/// Une sélection modeste et alignée, qui tient dans la région.
fn sel() -> BBox {
    BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(31, -33, 31))
}

/// La même, au MILIEU de la région, alignée elle aussi. Une opération qui
/// tourne d'un angle libre (la torsion) déborde des coins de sa sélection :
/// collée au coin du monde, son débord tombe sur du terrain jamais généré,
/// et elle a raison de refuser.
fn sel_au_milieu() -> BBox {
    BBox::new(BlockPos::new(96, -48, 96), BlockPos::new(127, -33, 127))
}

/// Le contenu d'une région, section par section — la vérité qu'on compare.
/// Pas un résumé, pas un compte : les octets inflatés.
fn contenu(bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let r = read(bytes, 0, 0).unwrap();
    let mut out = Vec::new();
    for c in r.iter() {
        let brut = inflate(&c.payload, c.compression).unwrap();
        let _ = scan(&brut);
        out.push((c.index, brut));
    }
    out.sort_by_key(|(i, _)| *i);
    out
}

/// Des paramètres complets pour une opération : ses défauts, plus de quoi
/// satisfaire ce qui est obligatoire. Déduit de la SAISIE, donc une opération
/// ajoutée demain est couverte sans toucher à ce fichier.
fn remplir(d: &tf_ops::catalogue::Descripteur) -> Params {
    use tf_ops::catalogue::Saisie;
    let mut p = d.defauts();
    for decl in d.params {
        if decl.defaut.is_none() {
            p.poser(
                decl.nom,
                match decl.saisie {
                    Saisie::Bloc => Valeur::texte("minecraft:stone"),
                    Saisie::Biome => Valeur::texte("minecraft:plains"),
                    Saisie::Melange => Valeur::Melange(vec![(1, "minecraft:dirt".into())]),
                    Saisie::Bandes => Valeur::Melange(vec![
                        (1, "minecraft:dirt".into()),
                        (1, "minecraft:stone".into()),
                    ]),
                    Saisie::Entier { min, .. } => Valeur::Entier(min),
                    Saisie::Vecteur => Valeur::Vecteur([0, 0, 0]),
                    // Une POSITION plausible est dans la sélection où l'on
                    // travaille — un départ de remplissage hors d'elle serait
                    // refusé, et à raison.
                    Saisie::Point => {
                        let s = sel_au_milieu();
                        let c = |a: i32, b: i32| a + (b - a) / 2;
                        Valeur::Vecteur([
                            c(s.min.x, s.max.x),
                            c(s.min.y, s.max.y),
                            c(s.min.z, s.max.z),
                        ])
                    }
                    Saisie::Direction => Valeur::Direction(tf_world::selection::Direction::PlusX),
                    Saisie::Transformation => Valeur::Transformation(None),
                    Saisie::Choix(mots) => Valeur::texte(mots[0]),
                    // Un tracé qui TRAVERSE la sélection, d'ouest en est par
                    // son milieu : chaque colonne du profil est le long.
                    Saisie::Directrice => {
                        let s = sel_au_milieu();
                        let z = s.min.z + (s.max.z - s.min.z) / 2;
                        Valeur::Directrice(tf_ops::suivre::Directrice::Polyligne {
                            points: vec![[s.min.x, z], [s.max.x, z]],
                            fermee: false,
                        })
                    }
                },
            );
        }
    }
    p
}

/// Un pack qui ne connaît que trois cubes : leurs noms, sans propriété, et
/// leur forme — une case pleine.
struct PackMinuscule {
    noms: std::collections::BTreeMap<String, tf_blocks::Declarees>,
    formes: std::collections::BTreeMap<String, Vec<(String, u8)>>,
}

impl PackMinuscule {
    fn nouveau() -> PackMinuscule {
        let cubes = [
            "minecraft:stone",
            "minecraft:oak_planks",
            "minecraft:spruce_planks",
        ];
        PackMinuscule {
            noms: cubes
                .iter()
                .map(|n| (n.to_string(), Default::default()))
                .collect(),
            formes: cubes
                .iter()
                .map(|n| (n.to_string(), vec![(n.to_string(), 0xFF)]))
                .collect(),
        }
    }
}

impl tf_ops::Noms for PackMinuscule {
    fn declarees(&self, nom: &str) -> Option<&tf_blocks::Declarees> {
        self.noms.get(nom)
    }
    fn formes(&self, nom: &str) -> Option<&[(String, u8)]> {
        self.formes.get(nom).map(Vec::as_slice)
    }
}

/// **Déclaré, décrit, construit — et inexécutable.** La forme la plus tardive
/// du piège : tout se compile, le formulaire s'affiche, et le bouton lève une
/// erreur. On l'exige donc au bout de la chaîne, pas au milieu.
#[test]
fn chaque_operation_du_catalogue_s_execute() {
    for d in OPS {
        let (src, _) = monde();
        let st = staging(src);
        let mut interner = Interner::new();
        let travail = construire(d.id, &remplir(d), &mut interner)
            .unwrap_or_else(|e| panic!("« {} » ne se construit pas : {e}", d.id));
        // Une opération qui DÉCLARE avoir besoin du pack le reçoit — un pack
        // minuscule, qui ne connaît que ce que ce test pose : des noms, et la
        // forme de chacun (trois cubes). Sans lui, elle a le droit de
        // refuser, et ce refus se teste à part.
        let pack = PackMinuscule::nouveau();
        let opts = Options {
            noms: d.cout.pack.then_some(&pack as &dyn tf_ops::Noms),
            ..Options::default()
        };
        let r = executer(
            &travail,
            &st,
            &SURFACE,
            DOSSIER,
            &sel_au_milieu(),
            &mut interner,
            &opts,
        );
        let cr = match r {
            Ok(cr) => cr,
            Err(e) => panic!("« {} » ne s'exécute pas : {e}", d.id),
        };
        // **L'annonce et la garde lisent le MÊME chiffre** : ce que la coque
        // prévient de matérialiser est ce que le moteur a tenu, à l'octet.
        if let Some(m) = d.cout.materialise {
            let annonce = m.verifier(&sel_au_milieu()).unwrap() * m.octets;
            assert_eq!(cr.octets_materialises, annonce, "« {} »", d.id);
        }
    }
}

/// **Invariant n° 1 : on ne touche jamais au fichier source.** Vérifié ici à
/// travers l'exécuteur, parce que c'est le chemin que les hôtes prendront.
#[test]
fn la_source_reste_intacte() {
    let (src, avant) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let mut p = Params::new();
    p.poser("bloc", Valeur::texte("minecraft:dirt"));
    let t = construire("poser", &p, &mut interner).unwrap();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    assert!(!cr.rapport.patches.is_empty(), "l'opération doit écrire");
    // La SOURCE, à travers le staging : `Staging` lit la copie de travail si
    // elle existe, la source sinon — c'est donc la source elle-même qu'on
    // interroge, et elle doit être octet pour octet celle du départ.
    assert_eq!(
        st.source().read_region(&SURFACE, DOSSIER, ZERO).unwrap(),
        avant,
        "la source a été touchée"
    );
}

/// **La boucle entière, sur des OCTETS.** Un round-trip qui rendrait les mêmes
/// blocs dans un fichier réécrit autrement aurait perdu tout ce qu'on n'a pas
/// compris du format.
#[test]
fn appliquer_puis_annuler_rend_le_monde_octet_pour_octet() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let avant = st.read_region(&SURFACE, DOSSIER, ZERO).unwrap();

    let mut p = Params::new();
    p.poser("de", Valeur::texte("minecraft:stone"));
    p.poser("vers", Valeur::texte("minecraft:dirt"));
    let t = construire("//replace", &p, &mut interner).unwrap();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    assert!(!cr.rapport.patches.is_empty());
    let apres = st.read_region(&SURFACE, DOSSIER, ZERO).unwrap();
    assert_ne!(contenu(&apres), contenu(&avant), "rien n'a changé");

    let mut journal = Journal::new();
    assert!(cr
        .rapport
        .journaliser(&mut journal, "Remplacer", "remplacer", Vec::new(), 0)
        .is_some());

    let (entree, _) = journal.annuler().expect("il y a de quoi annuler");
    let n = rejouer(&st, entree, Sens::Annuler).unwrap();
    assert!(n > 0, "l'annulation doit toucher des chunks");
    assert_eq!(
        contenu(&st.read_region(&SURFACE, DOSSIER, ZERO).unwrap()),
        contenu(&avant),
        "annuler doit rendre EXACTEMENT le monde d'avant"
    );

    let (entree, _) = journal.refaire().expect("il y a de quoi refaire");
    rejouer(&st, entree, Sens::Refaire).unwrap();
    assert_eq!(
        contenu(&st.read_region(&SURFACE, DOSSIER, ZERO).unwrap()),
        contenu(&apres),
        "refaire doit rendre EXACTEMENT le monde d'après"
    );
}

/// **Un correctif est gardé par l'empreinte de l'état qu'il attend.** Sans
/// elle, rejouer une annulation sur un chunk modifié depuis produirait un
/// mélange des deux — plausible, et faux. Et le refus est TOTAL : rien n'est
/// écrit, pas une moitié d'annulation.
#[test]
fn un_correctif_qui_ne_colle_plus_est_refuse_sans_rien_ecrire() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();

    let mut p = Params::new();
    p.poser("bloc", Valeur::texte("minecraft:dirt"));
    let t = construire("poser", &p, &mut interner).unwrap();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    let mut journal = Journal::new();
    assert!(cr
        .rapport
        .journaliser(&mut journal, "Remplir", "poser", Vec::new(), 0)
        .is_some());

    // Une SECONDE opération passe par-dessus : le chunk n'est plus celui que
    // le premier correctif attend.
    let mut p2 = Params::new();
    p2.poser("bloc", Valeur::texte("minecraft:cobblestone"));
    let t2 = construire("poser", &p2, &mut interner).unwrap();
    executer(
        &t2,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    let etat = st.read_region(&SURFACE, DOSSIER, ZERO).unwrap();

    let (entree, _) = journal.annuler().unwrap();
    match rejouer(&st, entree, Sens::Annuler) {
        Err(Erreur::Divergence { .. }) => {}
        autre => panic!("la divergence doit être refusée : {autre:?}"),
    }
    assert_eq!(
        contenu(&st.read_region(&SURFACE, DOSSIER, ZERO).unwrap()),
        contenu(&etat),
        "un refus ne doit rien écrire du tout"
    );
}

/// **Creuser POSE de l'air.** Sans `avec_air`, le collage sauterait exactement
/// les cases qu'on vient de calculer : une opération qui s'exécute, se
/// rapporte, et ne fait rien.
#[test]
fn creuser_pose_de_l_air() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let avant = st.read_region(&SURFACE, DOSSIER, ZERO).unwrap();

    // Un bloc de pierre plein, pour avoir quelque chose à vider.
    let mut p = Params::new();
    p.poser("bloc", Valeur::texte("minecraft:stone"));
    let t = construire("poser", &p, &mut interner).unwrap();
    executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    let plein = st.read_region(&SURFACE, DOSSIER, ZERO).unwrap();

    let mut p = Params::new();
    p.poser("epaisseur", Valeur::Entier(1));
    let t = construire("//hollow", &p, &mut interner).unwrap();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    assert!(
        !cr.rapport.patches.is_empty(),
        "creuser un bloc plein doit écrire"
    );
    assert_ne!(
        contenu(&st.read_region(&SURFACE, DOSSIER, ZERO).unwrap()),
        contenu(&plein),
        "le creusage n'a rien changé"
    );
    assert!(cr.octets_materialises > 0, "le coût doit être rapporté");
    let _ = avant;
}

/// **Peindre ne touche que ce qui est BÂTI.** Le pinceau d'Axiom change la
/// matière d'une surface sans en changer la forme : une poche d'air creusée
/// dans la sélection doit rester de l'air, et tout le reste prendre le bloc.
/// La référence est la lecture d'AVANT, case par case — pas un compte.
#[test]
fn peindre_laisse_l_air_ou_il_est() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let poche = BBox::new(BlockPos::new(4, -44, 4), BlockPos::new(11, -37, 11));
    let mut p = Params::new();
    p.poser("bloc", Valeur::texte("minecraft:air"));
    let t = construire("poser", &p, &mut interner).unwrap();
    let o = Options::default();
    executer(&t, &st, &SURFACE, DOSSIER, &poche, &mut interner, &o).unwrap();
    let avant = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &sel(), &mut interner).unwrap();

    let mut p = Params::new();
    p.poser("bloc", Valeur::texte("minecraft:gold_block"));
    let t = construire("peindre", &p, &mut interner).unwrap();
    executer(&t, &st, &SURFACE, DOSSIER, &sel(), &mut interner, &o).unwrap();
    let apres = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &sel(), &mut interner).unwrap();

    let or = interner.get("minecraft:gold_block").unwrap();
    let airs: Vec<_> = tf_ops::catalogue::AIRS
        .iter()
        .filter_map(|a| interner.get(a))
        .collect();
    let (sx, sy, sz) = sel().size();
    let (mut peintes, mut laissees) = (0u64, 0u64);
    for y in 0..sy {
        for z in 0..sz {
            for x in 0..sx {
                let a = avant.get(x, y, z).unwrap();
                let b = apres.get(x, y, z).unwrap();
                if airs.contains(&a) {
                    assert_eq!(b, a, "l'air en ({x}, {y}, {z}) a été peint");
                    laissees += 1;
                } else {
                    assert_eq!(b, or, "la case ({x}, {y}, {z}) n'a pas été peinte");
                    peintes += 1;
                }
            }
        }
    }
    assert!(laissees >= poche.volume() as u64, "la poche a disparu");
    assert!(peintes > 0, "rien n'a été peint : le test ne prouve rien");
}

/// **« Ajouter » est le contraire EXACT de « Peindre »** : il remplit les
/// trois airs, et rien de ce qui est bâti ne bouge — c'est ce qui fait
/// avancer une surface au pinceau de sculpture sans repeindre ce qu'elle
/// touche. Même fixture, même poche : l'une des deux opérations écrit
/// exactement là où l'autre laisse.
#[test]
fn ajouter_ne_remplit_que_l_air() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let poche = BBox::new(BlockPos::new(4, -44, 4), BlockPos::new(11, -37, 11));
    let o = Options::default();
    // Les trois airs, chacun dans sa tranche de la poche : `cave_air` et
    // `void_air` sont de l'air pour le jeu, et une grotte ancienne en est
    // pleine.
    for (k, a) in tf_ops::catalogue::AIRS.iter().enumerate() {
        let y = -44 + 3 * k as i32;
        let mut p = Params::new();
        p.poser("bloc", Valeur::texte(a));
        let t = construire("poser", &p, &mut interner).unwrap();
        let tranche = BBox::new(
            BlockPos::new(4, y, 4),
            BlockPos::new(11, (y + 2).min(-37), 11),
        );
        executer(&t, &st, &SURFACE, DOSSIER, &tranche, &mut interner, &o).unwrap();
    }
    let avant = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &sel(), &mut interner).unwrap();

    let mut p = Params::new();
    p.poser("bloc", Valeur::texte("minecraft:gold_block"));
    let t = construire("ajouter", &p, &mut interner).unwrap();
    let o = Options {
        compter: true,
        ..Options::default()
    };
    let cr = executer(&t, &st, &SURFACE, DOSSIER, &sel(), &mut interner, &o).unwrap();
    let apres = tf_ops::edition::copier(&st, &SURFACE, DOSSIER, &sel(), &mut interner).unwrap();

    let or = interner.get("minecraft:gold_block").unwrap();
    let airs: Vec<_> = tf_ops::catalogue::AIRS
        .iter()
        .filter_map(|a| interner.get(a))
        .collect();
    assert_eq!(airs.len(), 3, "les trois airs sont dans la poche");
    let (sx, sy, sz) = sel().size();
    let (mut remplies, mut laissees) = (0u64, 0u64);
    for y in 0..sy {
        for z in 0..sz {
            for x in 0..sx {
                let a = avant.get(x, y, z).unwrap();
                let b = apres.get(x, y, z).unwrap();
                if airs.contains(&a) {
                    assert_eq!(b, or, "l'air en ({x}, {y}, {z}) n'a pas été rempli");
                    remplies += 1;
                } else {
                    assert_eq!(b, a, "la case bâtie ({x}, {y}, {z}) a changé");
                    laissees += 1;
                }
            }
        }
    }
    assert!(
        remplies >= poche.volume() as u64,
        "la poche n'a pas été remplie"
    );
    assert!(
        laissees > 0,
        "rien de bâti dans la sélection : le test ne prouve rien"
    );
    assert_eq!(
        cr.rapport.blocs,
        Some(remplies),
        "le compte annoncé est le compte réel"
    );
}

/// **Le pas d'un `//stack` est la TAILLE de la sélection**, pas un bloc. C'est
/// ce que fait WorldEdit, et c'est ce qu'on veut neuf fois sur dix — un mur
/// qu'on prolonge.
#[test]
fn empiler_avance_de_la_taille_de_la_selection() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let mut p = Params::new();
    p.poser("fois", Valeur::Entier(2));
    p.poser(
        "direction",
        Valeur::Direction(tf_world::selection::Direction::PlusX),
    );
    let t = construire("//stack", &p, &mut interner).unwrap();
    let s = sel();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &s,
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    let (sx, _, _) = s.size();
    assert_eq!(cr.pas, Some([sx as i32, 0, 0]));
}

/// **Sans pack, les cases bougent et les orientations non.** Le taire
/// produirait un build à moitié tourné, et rien à l'écran pour le dire.
#[test]
fn une_rotation_sans_regle_le_dit() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let mut p = Params::new();
    p.poser("decalage", Valeur::Vecteur([64, 0, 0]));
    p.poser(
        "transformation",
        Valeur::Transformation(Some(tf_blocks::Transfo::Rot90)),
    );
    let t = construire("copier-vers", &p, &mut interner).unwrap();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    assert!(cr.sans_regle, "l'absence de règle doit être rapportée");
    assert!(
        !cr.intacts.is_empty(),
        "sans règle, TOUS les états sont intacts"
    );
    assert!(cr.extrait.is_some());
}

/// **Une allocation refusée ABANDONNE le processus.** Le refus doit donc
/// arriver AVANT de réserver, pas après — c'est la règle des longueurs NBT,
/// avec un nombre qui vient de la souris au lieu d'un fichier.
#[test]
fn un_creusage_demesure_est_refuse_avant_d_allouer() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let mut p = Params::new();
    p.poser("epaisseur", Valeur::Entier(1));
    let t = construire("creuser", &p, &mut interner).unwrap();
    let enorme = BBox::new(BlockPos::new(0, -64, 0), BlockPos::new(4095, 319, 4095));
    match executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &enorme,
        &mut interner,
        &Options::default(),
    ) {
        Err(Erreur::TropGros { octets, plafond }) => assert!(octets > plafond),
        autre => panic!("une sélection démesurée doit être refusée : {autre:?}"),
    }
}

/// Compter coûte × 21 à l'étage palette : c'est un choix de l'appelant, jamais
/// un service rendu d'office. Mais quand on le demande, le chiffre doit venir.
#[test]
fn compter_est_une_option_et_le_compte_arrive() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let mut p = Params::new();
    p.poser("bloc", Valeur::texte("minecraft:dirt"));
    let t = construire("poser", &p, &mut interner).unwrap();

    let sans = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    assert_eq!(sans.rapport.blocs, None, "compter n'est pas rendu d'office");

    let (src2, _) = monde();
    let st2 = staging(src2);
    let avec = executer(
        &t,
        &st2,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options {
            compter: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(avec.rapport.blocs.is_some());
}

/// **La lecture d'un lissage DÉBORDE de la sélection, du rayon du noyau.**
/// Sans cette marge, le bord se moyennerait contre des colonnes qu'on n'a pas
/// lues — donc contre du vide — et s'effondrerait. Le compte de colonnes
/// relevées est ce qui le rend observable.
#[test]
fn lisser_lit_plus_large_que_la_selection() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let s = sel();
    let (sx, _, sz) = s.size();

    let mut p = Params::new();
    p.poser("rayon", Valeur::Entier(3));
    let t = construire("//smooth", &p, &mut interner).unwrap();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &s,
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    let attendu = (sx as usize + 6) * (sz as usize + 6);
    assert_eq!(
        cr.colonnes_relevees, attendu,
        "la marge doit valoir le rayon, des deux côtés de chaque axe"
    );
    assert!(cr.colonnes_relevees > (sx as usize * sz as usize));
}

/// **Une opération ne paie que sa PORTÉE**, et une forme la resserre avant
/// qu'un seul chunk ne soit lu. Les bornes rapportées doivent donc décrire ce
/// que la FORME a écrit, pas la sélection.
#[test]
fn une_forme_resserre_ce_que_l_operation_ecrit() {
    use tf_ops::Forme;
    let s = sel();
    let centre = [
        (s.min.x + s.max.x).div_euclid(2),
        (s.min.y + s.max.y).div_euclid(2),
        (s.min.z + s.max.z).div_euclid(2),
    ];

    let mut bornes = Vec::new();
    for forme in [
        Forme::Boite,
        Forme::Ellipsoide {
            centre,
            rayons: [4.0, 4.0, 4.0],
        },
    ] {
        let (src, _) = monde();
        let st = staging(src);
        let mut interner = Interner::new();
        let mut p = Params::new();
        p.poser("bloc", Valeur::texte("minecraft:dirt"));
        let t = construire("poser", &p, &mut interner).unwrap();
        let cr = executer(
            &t,
            &st,
            &SURFACE,
            DOSSIER,
            &s,
            &mut interner,
            &Options {
                forme,
                ..Options::default()
            },
        )
        .unwrap();
        bornes.push(cr.rapport.bornes.expect("l'opération a écrit"));
    }
    let (boite, sphere) = (bornes[0], bornes[1]);
    let vol = |b: BBox| {
        let (x, y, z) = b.size();
        x as u64 * y as u64 * z as u64
    };
    assert!(
        vol(sphere) < vol(boite),
        "la sphère doit écrire moins que la boîte : {} contre {}",
        vol(sphere),
        vol(boite)
    );
}

/// **Les correctifs d'une entrée s'annulent À L'ENVERS**, et rien d'autre ne
/// peut le montrer.
///
/// Tant qu'une opération ne touche chaque chunk qu'une fois, l'ordre n'a
/// aucune importance : `a_annuler` et `a_refaire` rendent le même ensemble, et
/// un test écrit avec l'un passe avec l'autre. `//move` avec une source et une
/// destination qui SE CHEVAUCHENT repasse sur les mêmes chunks — le second
/// correctif échoue alors sur `Divergence` si on les rejoue dans le sens
/// d'enregistrement. C'est le seul motif qui sépare les deux sens.
#[test]
fn deplacer_sur_lui_meme_s_annule_dans_le_bon_ordre() {
    let (src, _) = monde();
    let st = staging(src);
    let mut interner = Interner::new();
    let avant = st.read_region(&SURFACE, DOSSIER, ZERO).unwrap();

    let mut p = Params::new();
    // Un décalage PLUS PETIT que la sélection : source et destination
    // partagent des chunks, donc l'opération y repasse.
    p.poser("decalage", Valeur::Vecteur([8, 0, 8]));
    let t = construire("//move", &p, &mut interner).unwrap();
    let cr = executer(
        &t,
        &st,
        &SURFACE,
        DOSSIER,
        &sel(),
        &mut interner,
        &Options::default(),
    )
    .unwrap();
    assert!(cr.rapport.patches.len() > 1, "il faut plusieurs correctifs");

    let mut journal = Journal::new();
    assert!(cr
        .rapport
        .journaliser(&mut journal, "Déplacer", "deplacer", Vec::new(), 0)
        .is_some());

    let (entree, _) = journal.annuler().unwrap();
    rejouer(&st, entree, Sens::Annuler)
        .expect("l'annulation d'un //move doit s'appliquer entièrement");
    assert_eq!(
        contenu(&st.read_region(&SURFACE, DOSSIER, ZERO).unwrap()),
        contenu(&avant),
        "un seul Ctrl+Z doit défaire le déplacement ENTIER"
    );
}

/// **Deux passes rendent UN compte rendu** : les comptes s'additionnent, un
/// état intact se dit une fois, et les bilans de renommage s'UNISSENT — une
/// opération faite en deux exécutions (une symétrie, par exemple) ne doit
/// pas taire ce que la seconde a renommé. Chaque champ porte une valeur
/// distincte, pour qu'aucun ne puisse passer pour un autre.
#[test]
fn deux_passes_rendent_un_seul_compte_rendu() {
    use std::collections::BTreeSet;
    use tf_ops::executer::CompteRendu;
    use tf_ops::mobiles::Approche;
    use tf_ops::remplissage::Rempli;
    use tf_ops::Bilan;
    let paire = |a: &str, b: &str| (a.to_string(), b.to_string());
    let approche = |id: &str| Approche {
        id: id.into(),
        raison: "essai",
    };
    let mut total = CompteRendu {
        extrait: Some([1, 2, 3]),
        entites_copiees: 1,
        mobiles_copies: 2,
        approches: vec![approche("a")],
        intacts: vec![7, 8],
        sans_regle: false,
        colonnes_relevees: 3,
        octets_materialises: 4,
        pas: Some([1, 0, 0]),
        rempli: Some(Rempli {
            cases: 5,
            niveau: Some(3),
        }),
        bilan: Some(Bilan {
            renommes: BTreeSet::from([paire("chene", "sapin")]),
            sans_equivalent: BTreeSet::new(),
        }),
        ..CompteRendu::default()
    };
    total.absorber(CompteRendu {
        extrait: Some([9, 9, 9]),
        entites_copiees: 10,
        mobiles_copies: 20,
        approches: vec![approche("b")],
        intacts: vec![8, 9],
        sans_regle: true,
        colonnes_relevees: 30,
        octets_materialises: 40,
        pas: Some([0, 0, 1]),
        rempli: Some(Rempli {
            cases: 7,
            niveau: Some(9),
        }),
        bilan: Some(Bilan {
            renommes: BTreeSet::from([paire("bouleau", "sapin")]),
            sans_equivalent: BTreeSet::from([paire("minefield:banc_chene", "x")]),
        }),
        ..CompteRendu::default()
    });
    assert_eq!(total.entites_copiees, 11);
    assert_eq!(total.mobiles_copies, 22);
    assert_eq!(total.colonnes_relevees, 33);
    assert_eq!(total.octets_materialises, 44);
    assert_eq!(
        total.rempli,
        Some(Rempli {
            cases: 12,
            niveau: Some(9)
        }),
        "les régions des images s'additionnent, l'eau la plus haute s'annonce"
    );
    assert_eq!(
        total.intacts,
        vec![7, 8, 9],
        "une fois chacun, dans l'ordre"
    );
    assert_eq!(total.approches, vec![approche("a"), approche("b")]);
    assert!(total.sans_regle);
    assert_eq!(total.extrait, Some([1, 2, 3]), "celui de la première passe");
    assert_eq!(total.pas, Some([1, 0, 0]), "celui de la première passe");
    let bilan = total.bilan.as_ref().unwrap();
    assert_eq!(
        bilan.renommes,
        BTreeSet::from([paire("chene", "sapin"), paire("bouleau", "sapin")])
    );
    assert_eq!(
        bilan.sans_equivalent,
        BTreeSet::from([paire("minefield:banc_chene", "x")])
    );

    // Un bilan qui n'arrive qu'à la seconde passe n'est pas perdu, et une
    // seconde passe sans bilan n'efface pas le premier.
    let mut sans = CompteRendu::default();
    sans.absorber(CompteRendu {
        bilan: Some(Bilan::default()),
        ..CompteRendu::default()
    });
    assert!(sans.bilan.is_some());
    sans.absorber(CompteRendu::default());
    assert!(sans.bilan.is_some());

    // Même règle pour un remplissage — et l'eau la plus haute, d'où qu'elle
    // vienne : plus haut, de la seconde passe ; ici, de la première.
    let eau = |cases, niveau| Rempli { cases, niveau };
    let mut seul = CompteRendu::default();
    seul.absorber(CompteRendu {
        rempli: Some(eau(2, Some(4))),
        ..CompteRendu::default()
    });
    assert_eq!(seul.rempli, Some(eau(2, Some(4))));
    seul.absorber(CompteRendu::default());
    assert_eq!(seul.rempli, Some(eau(2, Some(4))));
    seul.absorber(CompteRendu {
        rempli: Some(eau(1, None)),
        ..CompteRendu::default()
    });
    assert_eq!(seul.rempli, Some(eau(3, Some(4))));
}
