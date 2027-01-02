//! **Le fil moteur : il ne bloque jamais, et il répond toujours.**
//!
//! Aucune fenêtre, aucun GPU — juste un monde en mémoire et deux tuyaux. Ce
//! qui est vérifié ici est ce qu'une capture d'écran ne montrerait pas : que
//! l'interface garde la main pendant qu'on travaille, et qu'une commande qui
//! échoue revient comme un échec au lieu de disparaître.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tf_app::moteur::{ActionComposant, ActionElement, Carnet, Commande, Moteur, Reponse};
use tf_bench::{region, Terrain};
use tf_ops::catalogue::{Params, Valeur};
use tf_ops::Forme;
use tf_world::coords::{BBox, BlockPos, RegionPos};
use tf_world::journal::{Journal, Record};
use tf_world::source::{Dimension, Folder, MemorySource, Panne, RegionSource};
use tf_world::Staging;

const SURFACE: Dimension = Dimension::Overworld;
const ZERO: RegionPos = RegionPos { x: 0, z: 0 };

fn moteur() -> (Moteur, MemorySource) {
    let brut = region(&Terrain::petite());
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, brut);
    let miroir = MemorySource::new();
    miroir.put_region(
        SURFACE,
        Folder::Region,
        ZERO,
        src.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
    );
    let st = std::sync::Arc::new(Staging::new(src, MemorySource::new()));
    (Moteur::lancer(st, SURFACE, Journal::new(), None), miroir)
}

fn sel() -> BBox {
    BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(31, -33, 31))
}

fn poser(bloc: &str) -> Commande {
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte(bloc));
    Commande::Appliquer {
        op: "poser",
        params,
        sel: sel(),
        forme: Forme::Boite,
        compter: false,
        seed: 0,
    }
}

/// Attend une réponse en interrogeant, comme la boucle d'images le fera.
/// **Jamais un `recv` bloquant** : c'est justement ce qu'on veut interdire.
fn attendre(m: &mut Moteur) -> Reponse {
    let debut = Instant::now();
    loop {
        if let Some(r) = m.recevoir().into_iter().next() {
            return r;
        }
        assert!(
            debut.elapsed() < Duration::from_secs(20),
            "le moteur n'a pas répondu"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// **Envoyer et ramasser ne bloquent jamais.** C'est toute la raison d'être du
/// fil : une opération de trois secondes sur la boucle d'images fige la
/// fenêtre, et une fenêtre figée est indistinguable d'une fenêtre plantée.
///
/// **Le test tourne dans un fil témoin**, et pas par commodité : un `recevoir`
/// qui bloquerait ferait PENDRE la suite au lieu de la faire rougir, et un
/// test qui pend ne dit pas ce qui ne va pas — il dit seulement qu'on a
/// attendu. Mesuré en cassant la pièce : la suite ne rendait plus la main du
/// tout. Avec le témoin, la même faute sort une phrase.
#[test]
fn l_interface_ne_bloque_jamais() {
    let (fini, attente) = std::sync::mpsc::channel::<Duration>();
    let temoin = std::thread::spawn(move || {
        let (mut m, _) = moteur();
        let t = Instant::now();
        assert!(m.envoyer(poser("minecraft:dirt")));
        // Une centaine de tours de boucle à vide pendant que le fil travaille :
        // aucun ne doit coûter quoi que ce soit.
        for _ in 0..100 {
            let _ = m.recevoir();
        }
        let tours = t.elapsed();
        let _ = fini.send(tours);
        let r = attendre(&mut m);
        assert!(!r.echoue(), "{}", r.texte());
        assert!(!m.occupe(), "le compteur d'en-vol doit retomber");
    });

    let tours = attente
        .recv_timeout(Duration::from_secs(10))
        .expect("cent relevés ont BLOQUÉ : l'interface se figerait");
    assert!(
        tours < Duration::from_millis(200),
        "envoyer + 100 relevés ont pris {tours:?}"
    );
    temoin.join().expect("le fil témoin a paniqué");
}

/// Une commande, une réponse — toujours. Sans ça le compteur d'en-vol dérive
/// et le bouton reste grisé pour toujours.
#[test]
fn chaque_commande_rend_exactement_une_reponse() {
    let (mut m, _) = moteur();
    for i in 0..4 {
        let bloc = if i % 2 == 0 {
            "minecraft:dirt"
        } else {
            "minecraft:stone"
        };
        assert!(m.envoyer(poser(bloc)));
    }
    let mut recues = Vec::new();
    let debut = Instant::now();
    while recues.len() < 4 {
        recues.extend(m.recevoir());
        assert!(debut.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(recues.len(), 4);
    assert!(!m.occupe());
}

/// La boucle complète, par le fil : appliquer, annuler, refaire.
#[test]
fn appliquer_annuler_refaire_par_le_fil() {
    let (mut m, _) = moteur();
    assert!(m.envoyer(poser("minecraft:dirt")));
    let r = attendre(&mut m);
    let Reponse::Fait { bornes, .. } = &r else {
        panic!("attendu Fait, reçu {r:?}");
    };
    assert!(bornes.is_some(), "les bornes portent le remaillage");

    assert!(m.envoyer(Commande::Annuler));
    let r = attendre(&mut m);
    assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");

    assert!(m.envoyer(Commande::Refaire));
    let r = attendre(&mut m);
    assert!(matches!(r, Reponse::Refait { .. }), "{r:?}");

    // Et au bout de la pile, on le DIT plutôt que de ne rien faire.
    assert!(m.envoyer(Commande::Refaire));
    let r = attendre(&mut m);
    assert!(matches!(r, Reponse::Rien(_)), "{r:?}");
}

/// **Une erreur revient comme une erreur.** Un échec avalé laisse l'interface
/// croire que ça travaille encore, et le bouton grisé pour toujours.
#[test]
fn une_commande_fautive_revient_en_echec_et_le_fil_survit() {
    let (mut m, _) = moteur();
    // « remplacer » exige `de` et `vers` : sans eux, `normaliser` refuse.
    assert!(m.envoyer(Commande::Appliquer {
        op: "remplacer",
        params: Params::new(),
        sel: sel(),
        forme: Forme::Boite,
        compter: false,
        seed: 0,
    }));
    let r = attendre(&mut m);
    assert!(r.echoue(), "{r:?}");
    assert!(r.texte().contains("remplacer"), "{}", r.texte());

    // Le fil DOIT survivre : sinon l'interface resterait vivante et le moteur
    // mort, ce qui se lit « les boutons ne font plus rien ».
    assert!(m.vivant());
    assert!(m.envoyer(poser("minecraft:dirt")));
    let r = attendre(&mut m);
    assert!(!r.echoue(), "{}", r.texte());
}

/// **Une PANIQUE en pleine écriture rend un échec, et le fil continue.**
///
/// La documentation du fil l'annonçait depuis le début ; le code ne le
/// faisait pas — la première panique tuait le moteur jusqu'au redémarrage, et
/// l'interface restait vivante devant un moteur mort. Seule une panique
/// PROVOQUÉE pouvait le montrer : une erreur rendue (le test d'au-dessus) ne
/// passe jamais par ce chemin-là.
#[test]
fn une_panique_rend_un_echec_et_le_fil_continue() {
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::petite()));
    let st = Arc::new(Staging::new(src, MemorySource::new()));
    let mut m = Moteur::lancer(st.clone(), SURFACE, Journal::new(), None);

    st.overlay().tomber_en_panne(Panne {
        paniquer: true,
        ..Default::default()
    });
    assert!(m.envoyer(poser("minecraft:dirt")));
    let r = attendre(&mut m);
    assert!(r.echoue(), "{r:?}");
    let t = r.texte();
    assert!(t.contains("erreur interne"), "{t}");
    // Ce que la panique a dit, et pendant QUOI — sous le nom que l'interface
    // lui donne, pas son identifiant.
    assert!(t.contains("panique à l'écriture"), "{t}");
    let nom = tf_ops::catalogue::descripteur("poser").unwrap().label;
    assert!(t.contains(nom), "« {nom} » absent de : {t}");
    assert!(m.vivant(), "le fil est mort de la panique");

    // Réparée, la même commande passe — et c'est la SEULE entrée du journal :
    // la panique n'y a rien laissé.
    st.overlay().tomber_en_panne(Panne::default());
    assert!(m.envoyer(poser("minecraft:dirt")));
    let r = attendre(&mut m);
    assert!(!r.echoue(), "{}", r.texte());
    let h = m.historique();
    assert_eq!(h.entrees.len(), 1, "{:?}", h.entrees);
    assert!(m.envoyer(Commande::Annuler));
    assert!(!attendre(&mut m).echoue());
}

/// Une opération qui ne change rien n'est pas un échec — et le taire ferait
/// croire à un bouton mort.
#[test]
fn une_operation_sans_effet_se_dit() {
    let (mut m, _) = moteur();
    assert!(m.envoyer(poser("minecraft:dirt")));
    assert!(!attendre(&mut m).echoue());
    // La même, une seconde fois : tout est déjà de la terre.
    assert!(m.envoyer(poser("minecraft:dirt")));
    let r = attendre(&mut m);
    assert!(matches!(r, Reponse::Rien(_)), "{r:?}");
    assert!(r.texte().contains("rien n'a changé"), "{}", r.texte());
}

/// **La SOURCE reste intacte** — invariant n° 1, vérifié à travers le fil,
/// parce que c'est le chemin que la coque prendra.
#[test]
fn la_source_reste_intacte_a_travers_le_fil() {
    let (mut m, miroir) = moteur();
    let avant = miroir.read_region(&SURFACE, Folder::Region, ZERO).unwrap();
    assert!(m.envoyer(poser("minecraft:dirt")));
    assert!(!attendre(&mut m).echoue());
    m.arreter();
    assert_eq!(
        miroir.read_region(&SURFACE, Folder::Region, ZERO).unwrap(),
        avant
    );
}

/// Un moteur arrêté le DIT, au lieu d'avaler les commandes suivantes.
#[test]
fn un_moteur_arrete_refuse_les_commandes() {
    let (mut m, _) = moteur();
    m.arreter();
    assert!(!m.vivant());
    assert!(!m.envoyer(poser("minecraft:dirt")));
    assert!(!m.occupe());
}

/// La forme passe par le fil et resserre ce qui est écrit. Elle vient des
/// gestes, pas du descripteur : si elle se perdait en route, une sphère
/// remplirait toute la sélection.
#[test]
fn la_forme_traverse_le_fil() {
    let (mut m, _) = moteur();
    let s = sel();
    let centre = [
        (s.min.x + s.max.x).div_euclid(2),
        (s.min.y + s.max.y).div_euclid(2),
        (s.min.z + s.max.z).div_euclid(2),
    ];
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:dirt"));
    assert!(m.envoyer(Commande::Appliquer {
        op: "poser",
        params,
        sel: s,
        forme: Forme::sphere(centre, 4.0),
        compter: false,
        seed: 0,
    }));
    let r = attendre(&mut m);
    let b = r.bornes().expect("l'opération a écrit");
    let (bx, by, bz) = b.size();
    let (sx, sy, sz) = s.size();
    assert!(
        (bx as u64 * by as u64 * bz as u64) < (sx as u64 * sy as u64 * sz as u64),
        "la sphère doit écrire moins que la sélection : {bx}×{by}×{bz}"
    );
}

/// **Un monde sans save derrière lui ne s'écrit pas**, et il le DIT. Un
/// bouton qui ne répond rien se lit « ça n'a pas marché » sans qu'on sache
/// pourquoi.
#[test]
fn ecrire_sans_save_est_un_echec_nomme() {
    let (mut m, _) = moteur();
    assert!(m.envoyer(Commande::Ecrire {
        confirme_sans_verrou: true
    }));
    let r = attendre(&mut m);
    assert!(r.echoue(), "{r:?}");
    assert!(r.texte().contains("save"), "{}", r.texte());
    // Et le fil survit : on peut continuer à éditer.
    assert!(m.vivant());
    assert!(m.envoyer(poser("minecraft:dirt")));
    assert!(!attendre(&mut m).echoue());
}

// ── le carnet : ce qui survit à la fermeture ────────────────────────────────

/// Un carnet qui RETIENT ce qu'on lui confie, dans l'ordre.
#[derive(Clone, Default)]
struct Temoin(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Temoin {
    fn lignes(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
    fn dire(&self, l: String) {
        self.0.lock().unwrap().push(l);
    }
}

impl Carnet for Temoin {
    fn commencer(&mut self, label: &str) {
        self.dire(format!("commencer {label}"));
    }
    fn terminer(&mut self) {
        self.dire("terminer".into());
    }
    fn noter(&mut self, _: &mut Journal, records: &[Record]) -> Result<(), String> {
        for r in records {
            self.dire(match r {
                Record::Entree(e) => format!("entrée {}", e.label),
                Record::Curseur(c) => format!("curseur {c}"),
                Record::Troncature(t) => format!("troncature {t}"),
            });
        }
        Ok(())
    }
    fn fermer(self: Box<Self>) -> String {
        self.dire("fermer".into());
        "fermé".into()
    }
}

fn en_seance() -> (Moteur, Temoin, Arc<Staging<MemorySource, MemorySource>>) {
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::petite()));
    let st = Arc::new(Staging::new(src, MemorySource::new()));
    let t = Temoin::default();
    let m = Moteur::lancer_en_seance(
        st.clone(),
        SURFACE,
        Journal::new(),
        None,
        Box::new(t.clone()),
    );
    (m, t, st)
}

/// **Chaque action est rangée**, dans l'ordre, et la séance se ferme quand le
/// fil s'arrête — après la dernière action, jamais pendant.
#[test]
fn chaque_action_est_rangee_dans_le_carnet() {
    let (mut m, t, _) = en_seance();
    let label = tf_ops::catalogue::descripteur("poser").unwrap().label;
    for c in [
        poser("minecraft:dirt"),
        Commande::Annuler,
        Commande::Refaire,
    ] {
        assert!(m.envoyer(c));
        let r = attendre(&mut m);
        assert!(!r.echoue(), "{}", r.texte());
    }
    m.arreter();
    assert_eq!(
        t.lignes(),
        [
            format!("commencer {label}"),
            format!("entrée {label}"),
            "terminer".into(),
            "commencer Annuler".into(),
            "curseur 0".into(),
            "terminer".into(),
            "commencer Refaire".into(),
            "curseur 1".into(),
            "terminer".into(),
            "fermer".into(),
        ]
    );
}

/// **Une annulation refusée rend le curseur.** Resté avancé, il désignait
/// comme défaite une entrée toujours appliquée : « refaire » la réappliquait
/// alors par-dessus elle-même, et le journal sur disque disait autre chose que
/// la copie de travail.
#[test]
fn une_annulation_refusee_ne_bouge_pas_le_curseur() {
    let (mut m, t, st) = en_seance();
    assert!(m.envoyer(poser("minecraft:dirt")));
    assert!(!attendre(&mut m).echoue());
    // La région change sous le journal — relue depuis la save, par exemple.
    let brut = st
        .source()
        .read_region(&SURFACE, Folder::Region, ZERO)
        .unwrap();
    st.write_region(&SURFACE, Folder::Region, ZERO, &brut)
        .unwrap();

    assert!(m.envoyer(Commande::Annuler));
    let r = attendre(&mut m);
    assert!(r.echoue(), "{r:?}");
    assert!(
        !t.lignes().iter().any(|l| l.starts_with("curseur")),
        "rien à ranger : rien n'a bougé — {:?}",
        t.lignes()
    );

    assert!(m.envoyer(Commande::Refaire));
    let r = attendre(&mut m);
    assert!(
        matches!(r, Reponse::Rien(_)),
        "l'entrée est toujours appliquée : rien à refaire — {r:?}"
    );
}

/// Un carnet qui ne sait pas écrire ne bloque pas l'édition, mais se DIT : un
/// historique qui ne survivra pas à la fermeture n'est pas un détail.
#[test]
fn un_carnet_qui_echoue_se_dit() {
    struct Plein;
    impl Carnet for Plein {
        fn commencer(&mut self, _: &str) {}
        fn terminer(&mut self) {}
        fn noter(&mut self, _: &mut Journal, _: &[Record]) -> Result<(), String> {
            Err("disque plein".into())
        }
        fn fermer(self: Box<Self>) -> String {
            String::new()
        }
    }
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::petite()));
    let st = Arc::new(Staging::new(src, MemorySource::new()));
    let mut m = Moteur::lancer_en_seance(st, SURFACE, Journal::new(), None, Box::new(Plein));
    assert!(m.envoyer(poser("minecraft:dirt")));
    let r = attendre(&mut m);
    assert!(
        matches!(r, Reponse::Fait { .. }),
        "l'édition a eu lieu : {r:?}"
    );
    assert!(
        r.texte().contains("disque plein") && r.texte().contains("fermeture"),
        "{}",
        r.texte()
    );
}

/// **Les zones à remailler** ne gardent que les chunks de BLOCS de la
/// dimension regardée — ni points d'intérêt, ni entités, ni le Nether —, un
/// chunk une fois, chacun borné par ce que l'opération a écrit ; sans bornes,
/// la colonne entière.
#[test]
fn les_zones_ne_gardent_que_les_blocs_de_la_dimension_regardee() {
    use tf_app::moteur::zones_de;
    use tf_world::journal::Cible;
    let c = |dim: Dimension, folder: Folder, x: i32, z: i32, chunk: u16| Cible {
        dim,
        folder,
        region: RegionPos { x, z },
        chunk,
    };
    let cibles = vec![
        // Le chunk (3, 1) : index z × 32 + x.
        c(SURFACE, Folder::Region, 0, 0, 32 + 3),
        // Dans les bornes, mais pas des blocs, ou pas d'ici : aucune zone.
        c(SURFACE, Folder::Poi, 0, 0, 1),
        c(SURFACE, Folder::Entities, 0, 0, 2),
        c(Dimension::Nether, Folder::Region, 0, 0, 0),
        // Des blocs d'ici, mais hors des bornes : aucune zone.
        c(SURFACE, Folder::Region, 0, 0, 10),
        // Le chunk (−1, 0), dans la région −1.
        c(SURFACE, Folder::Region, -1, 0, 31),
        // Deux passes sur le même chunk : une zone.
        c(SURFACE, Folder::Region, 0, 0, 32 + 3),
    ];
    let bornes = BBox::new(BlockPos::new(-10, 5, 0), BlockPos::new(60, 9, 20));
    assert_eq!(
        zones_de(&cibles, Some(bornes), &SURFACE),
        vec![
            BBox::new(BlockPos::new(-10, 5, 0), BlockPos::new(-1, 9, 15)),
            BBox::new(BlockPos::new(48, 5, 16), BlockPos::new(60, 9, 20)),
        ]
    );
    assert_eq!(
        zones_de(&cibles[..1], None, &SURFACE),
        vec![BBox::new(
            BlockPos::new(48, -2048, 16),
            BlockPos::new(63, 2047, 31)
        )]
    );
}

// ── les composants ──────────────────────────────────────────────────────────

fn une_case(p: BlockPos, bloc: &str) -> Commande {
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte(bloc));
    Commande::Appliquer {
        op: "poser",
        params,
        sel: BBox::single(p),
        forme: Forme::Boite,
        compter: false,
        seed: 0,
    }
}

fn faire(m: &mut Moteur, c: Commande) -> Reponse {
    assert!(m.envoyer(c));
    attendre(m)
}

/// La palette de la première définition, pour voir ce qu'elle porte.
fn palette(m: &Moteur) -> Vec<String> {
    m.composants().projet.definitions[0].contenu.palette.clone()
}

/// **Les composants passent par le fil, et le document PUBLIÉ suit chaque
/// pas** — créer, poser, mettre à jour, annuler, refaire, détacher, renommer.
/// L'interface ne décode rien : elle lit ce que le fil a publié, et une
/// annulation doit s'y voir comme une action.
#[test]
fn les_composants_passent_par_le_fil_et_leur_document_suit() {
    let (mut m, _) = moteur();
    let c = m.composants();
    assert!(c.projet.definitions.is_empty() && c.erreur.is_none());
    let p0 = BlockPos::new(2, -60, 2);
    assert!(!faire(&mut m, une_case(p0, "minecraft:glass")).echoue());

    let r = faire(
        &mut m,
        Commande::Composant(ActionComposant::Creer {
            sel: BBox::single(p0),
            nom: " vitre ".into(),
        }),
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    assert!(r.texte().contains("Créer « vitre »"), "{}", r.texte());
    assert!(r.texte().contains("1 × 1 × 1 · 1 bloc(s)"), "{}", r.texte());
    let c = m.composants();
    let (def, proto) = (c.projet.definitions[0].id, c.projet.instances[0].id);
    assert_eq!(c.projet.definitions[0].nom, "vitre");

    let q = BlockPos::new(30, -60, 30);
    let r = faire(
        &mut m,
        Commande::Composant(ActionComposant::Poser {
            definition: def,
            coin: q,
            transfo: None,
        }),
    );
    assert!(r.texte().contains("Poser « vitre »"), "{}", r.texte());
    assert!(r.texte().contains("instance n° 3"), "{}", r.texte());
    assert!(
        !r.zones().is_empty(),
        "une pose écrit : la coque doit remailler"
    );
    assert_eq!(m.composants().projet.instances.len(), 2);

    // Le prototype retouché, puis la mise à jour.
    assert!(!faire(&mut m, une_case(p0, "minecraft:gold_block")).echoue());
    let v = m.composants().version;
    let r = faire(
        &mut m,
        Commande::Composant(ActionComposant::MettreAJour { instance: proto }),
    );
    for attendu in [
        "Mettre à jour « vitre »",
        "1 instance(s) réestampée(s)",
        "0 case(s) entrée(s)",
    ] {
        assert!(r.texte().contains(attendu), "{}", r.texte());
    }
    assert!(m.composants().version > v);
    assert_eq!(palette(&m), vec!["minecraft:gold_block".to_string()]);

    // UN Ctrl+Z : le document publié revient aussi.
    let r = faire(&mut m, Commande::Annuler);
    assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");
    assert!(!r.zones().is_empty());
    assert_eq!(palette(&m), vec!["minecraft:glass".to_string()]);
    let r = faire(&mut m, Commande::Refaire);
    assert!(matches!(r, Reponse::Refait { .. }), "{r:?}");
    assert_eq!(palette(&m), vec!["minecraft:gold_block".to_string()]);

    let posee = m.composants().projet.instances[1].id;
    let r = faire(
        &mut m,
        Commande::Composant(ActionComposant::Detacher { instance: posee }),
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    assert!(
        r.texte().contains("Détacher l'instance n° 3"),
        "{}",
        r.texte()
    );
    assert_eq!(m.composants().projet.instances.len(), 1);
    // Le document ne change pas : sa version non plus, même quand on défait
    // une opération qui n'y touchait pas.
    let v = m.composants().version;
    assert!(!faire(&mut m, une_case(p0, "minecraft:stone")).echoue());
    assert!(matches!(
        faire(&mut m, Commande::Annuler),
        Reponse::Defait { .. }
    ));
    assert_eq!(m.composants().version, v);

    let renommer = |nom: &str| {
        Commande::Composant(ActionComposant::Renommer {
            definition: def,
            nom: nom.into(),
        })
    };
    let r = faire(&mut m, renommer("hublot"));
    assert!(
        r.texte().contains("« vitre » en « hublot »"),
        "{}",
        r.texte()
    );
    assert_eq!(m.composants().projet.definitions[0].nom, "hublot");
    // Un nom inchangé : rien, et surtout pas une entrée qui ne défait rien.
    assert!(matches!(
        faire(&mut m, renommer("hublot")),
        Reponse::Rien(_)
    ));

    // Une action refusée revient en échec, et le fil continue.
    let r = faire(
        &mut m,
        Commande::Composant(ActionComposant::MettreAJour { instance: 999 }),
    );
    assert!(r.echoue() && r.texte().contains("999"), "{}", r.texte());
    let r = faire(
        &mut m,
        Commande::Composant(ActionComposant::Creer {
            sel: BBox::single(BlockPos::new(2, 100, 2)),
            nom: "rien".into(),
        }),
    );
    assert!(
        r.echoue() && r.texte().contains("aucun bloc"),
        "{}",
        r.texte()
    );
    assert!(!faire(&mut m, une_case(p0, "minecraft:dirt")).echoue());
}

/// Un monde qui porte DÉJÀ des composants les montre dès le lancement — et un
/// document illisible est dit, et jamais réécrit : le premier geste suivant
/// l'aurait remplacé par ce qu'on en a compris, c'est-à-dire rien.
#[test]
fn le_document_est_publie_des_le_lancement_et_jamais_ecrase_s_il_est_illisible() {
    use tf_world::source::RegionSink;
    let monde = |doc: &[u8]| {
        let src = MemorySource::new();
        src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::petite()));
        src.write_meta("projet", doc).unwrap();
        let st = Arc::new(Staging::new(src, MemorySource::new()));
        (
            Moteur::lancer(st.clone(), SURFACE, Journal::new(), None),
            st,
        )
    };

    let (mut m, _) = moteur();
    faire(
        &mut m,
        une_case(BlockPos::new(2, -60, 2), "minecraft:glass"),
    );
    faire(
        &mut m,
        Commande::Composant(ActionComposant::Creer {
            sel: BBox::single(BlockPos::new(2, -60, 2)),
            nom: "vitre".into(),
        }),
    );
    let doc = m.composants().projet.encoder();
    let (m2, _) = monde(&doc);
    let c = m2.composants();
    assert_eq!(
        c.projet.definitions.len(),
        1,
        "le document du monde n'est pas publié"
    );
    assert_eq!(c.version, 1);

    let (mut m3, st) = monde(b"TFP1 abime");
    assert!(m3.composants().erreur.is_some());
    let r = faire(
        &mut m3,
        Commande::Composant(ActionComposant::Creer {
            sel: BBox::single(BlockPos::new(2, -60, 2)),
            nom: "vitre".into(),
        }),
    );
    assert!(
        r.echoue() && r.texte().contains("rien n'a été écrit"),
        "{}",
        r.texte()
    );
    assert_eq!(st.lire_fichier("projet").unwrap(), b"TFP1 abime");
}

// ── les murs et dalles typés ────────────────────────────────────────────────

type St = Staging<MemorySource, MemorySource>;

fn moteur_et_copie() -> (Moteur, Arc<St>) {
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::petite()));
    let st = Arc::new(Staging::new(src, MemorySource::new()));
    (
        Moteur::lancer(st.clone(), SURFACE, Journal::new(), None),
        st,
    )
}

/// L'état posé en `p`, relu dans la COPIE DE TRAVAIL.
fn etat_en(st: &St, p: BlockPos) -> String {
    let mut i = tf_anvil::Interner::new();
    let pr =
        tf_ops::edition::copier(st, &SURFACE, Folder::Region, &BBox::single(p), &mut i).unwrap();
    i.resolve(pr.blocs[0]).unwrap().to_string()
}

fn colombage(remplissage: &str) -> tf_ops::elements::Gabarit {
    tf_ops::elements::Gabarit::Mur(tf_ops::elements::GabaritMur {
        remplissage: remplissage.into(),
        cadre: Some("minecraft:oak_log".into()),
        entraxe: 4,
        epaisseur: 1,
        hauteur: 4,
    })
}

/// **Le monde porte exactement ce que le document publié dit** : chaque case
/// du rendu de chaque élément, relue dans la copie de travail. Le rendu est
/// celui du MOTEUR, refait depuis le document que la coque voit.
fn le_monde_suit_le_document(m: &Moteur, st: &St) -> u64 {
    let el = m.elements();
    let mut n = 0;
    for e in &el.doc.elements {
        let t = el.doc.type_(e.type_id).unwrap();
        let r = tf_ops::elements::rendre(t, e).unwrap();
        for (bloc, cases) in &r.couches {
            for p in cases.cases() {
                assert_eq!(&etat_en(st, p), bloc, "en {p:?}");
                n += 1;
            }
        }
    }
    n
}

/// **Les murs typés passent par le fil, et leur document suit chaque pas** —
/// tracer, modifier le type (tous ses murs suivent), annuler, refaire,
/// retirer. L'interface ne décode rien : elle lit le document PUBLIÉ, et une
/// annulation doit s'y voir comme une action.
#[test]
fn les_murs_types_passent_par_le_fil_et_leur_document_suit() {
    use tf_ops::elements::{Choix, Implantation};
    let (mut m, st) = moteur_et_copie();
    let el = m.elements();
    assert!(el.doc.types.is_empty() && el.erreur.is_none());
    let v0 = el.version;

    let tracer = |choix: Choix, x: i32| {
        Commande::Element(ActionElement::Tracer {
            choix,
            implantation: Implantation::Mur {
                points: vec![[x, 0], [x + 8, 0]],
                ferme: false,
                base: -40,
            },
            monde: tf_world::coords::Height::MODERNE,
        })
    };
    let r = faire(
        &mut m,
        tracer(
            Choix::Nouveau {
                nom: "Colombage".into(),
                gabarit: colombage("oak_planks"),
            },
            0,
        ),
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    for attendu in [
        "Mur « Colombage »",
        "n° 2 · 36 bloc(s)",
        "type « Colombage » créé",
    ] {
        assert!(r.texte().contains(attendu), "{}", r.texte());
    }
    assert!(!r.zones().is_empty(), "un tracé écrit : la coque remaille");
    let el = m.elements();
    assert!(el.version > v0, "le document publié a suivi");
    let type_id = el.doc.types[0].id;
    assert_eq!(le_monde_suit_le_document(&m, &st), 36);

    // Un second mur du MÊME type, plus loin.
    let r = faire(&mut m, tracer(Choix::Existant(type_id), 20));
    assert!(!r.texte().contains("créé"), "{}", r.texte());
    assert_eq!(m.elements().doc.elements.len(), 2);

    // **Le type change, ses DEUX murs suivent**, en une entrée.
    let modifier = |remplissage: &str| {
        Commande::Element(ActionElement::ModifierType {
            id: type_id,
            nom: String::new(),
            gabarit: colombage(remplissage),
        })
    };
    let r = faire(&mut m, modifier("spruce_planks"));
    for attendu in [
        "Modifier le type « Colombage »",
        "2 élément(s) redessiné(s)",
    ] {
        assert!(r.texte().contains(attendu), "{}", r.texte());
    }
    assert_eq!(le_monde_suit_le_document(&m, &st), 72);
    assert_eq!(
        etat_en(&st, BlockPos::new(22, -39, 0)),
        "minecraft:spruce_planks"
    );
    // Les mêmes valeurs : rien, et surtout pas une entrée qui ne défait rien.
    // Le nom vide GARDE le nom — ce n'est pas un renommage en « ».
    let r = faire(&mut m, modifier("minecraft:spruce_planks"));
    assert!(matches!(r, Reponse::Rien(_)), "{r:?}");
    assert!(
        r.texte().starts_with("Modifier le type « Colombage »"),
        "{}",
        r.texte()
    );

    // UN Ctrl+Z : les deux murs ET le document publié reviennent.
    let r = faire(&mut m, Commande::Annuler);
    assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");
    assert!(!r.zones().is_empty());
    assert_eq!(
        m.elements().doc.types[0].gabarit,
        colombage("minecraft:oak_planks")
    );
    assert_eq!(le_monde_suit_le_document(&m, &st), 72);
    assert_eq!(
        etat_en(&st, BlockPos::new(22, -39, 0)),
        "minecraft:oak_planks"
    );
    let r = faire(&mut m, Commande::Refaire);
    assert!(matches!(r, Reponse::Refait { .. }), "{r:?}");
    assert_eq!(
        etat_en(&st, BlockPos::new(2, -39, 0)),
        "minecraft:spruce_planks"
    );

    // Un type employé ne se supprime pas — refusé, et le fil continue.
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::SupprimerType { id: type_id }),
    );
    assert!(
        r.echoue() && r.texte().contains("porte encore 2"),
        "{}",
        r.texte()
    );

    // Retirer : ses cases rendent de l'air (le terrain n'est pas un élément).
    let premier = m.elements().doc.elements[0].id;
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::Supprimer { id: premier }),
    );
    assert!(
        r.texte().contains("Retirer le mur « Colombage »"),
        "{}",
        r.texte()
    );
    assert!(r.texte().contains("36 case(s) rendue(s)"), "{}", r.texte());
    assert_eq!(etat_en(&st, BlockPos::new(2, -39, 0)), "minecraft:air");
    assert_eq!(m.elements().doc.elements.len(), 1);
    assert_eq!(le_monde_suit_le_document(&m, &st), 36);

    // Renommer : aucun bloc ne change, et le résumé le dit.
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::ModifierType {
            id: type_id,
            nom: "Pan de bois".into(),
            gabarit: colombage("spruce_planks"),
        }),
    );
    for attendu in [
        "Renommer le type « Colombage » en « Pan de bois »",
        "aucun bloc ne change",
    ] {
        assert!(r.texte().contains(attendu), "{}", r.texte());
    }
    // Plus aucun élément : modifier le type ne redessine rien, et le dit ;
    // le type se supprime, le monde n'est pas touché.
    let second = m.elements().doc.elements[0].id;
    faire(
        &mut m,
        Commande::Element(ActionElement::Supprimer { id: second }),
    );
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::ModifierType {
            id: type_id,
            nom: String::new(),
            gabarit: colombage("birch_planks"),
        }),
    );
    for attendu in [
        "Modifier le type « Pan de bois »",
        "aucun élément de ce type : seul le type change",
    ] {
        assert!(r.texte().contains(attendu), "{}", r.texte());
    }
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::SupprimerType { id: type_id }),
    );
    for attendu in [
        "Supprimer le type « Pan de bois »",
        "le monde n'est pas touché",
    ] {
        assert!(r.texte().contains(attendu), "{}", r.texte());
    }
    assert!(m.elements().doc.types.is_empty());

    // Une action refusée revient en échec, nommée.
    let r = faire(&mut m, tracer(Choix::Existant(999), 40));
    assert!(r.echoue() && r.texte().contains("999"), "{}", r.texte());
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::CreerType {
            nom: "Mur".into(),
            gabarit: tf_ops::elements::Gabarit::Mur(tf_ops::elements::GabaritMur {
                remplissage: "stone".into(),
                cadre: None,
                entraxe: 0,
                epaisseur: 0,
                hauteur: 4,
            }),
        }),
    );
    assert!(
        r.echoue() && r.texte().contains("épaisseur"),
        "{}",
        r.texte()
    );
    assert!(!faire(&mut m, une_case(BlockPos::new(2, -60, 2), "minecraft:dirt")).echoue());
}

/// Un monde qui porte DÉJÀ des murs typés les montre dès le lancement — et un
/// document illisible est dit, et jamais réécrit.
#[test]
fn le_document_des_elements_est_publie_des_le_lancement_et_jamais_ecrase() {
    use tf_world::source::RegionSink;
    let monde = |doc: &[u8]| {
        let src = MemorySource::new();
        src.put_region(SURFACE, Folder::Region, ZERO, region(&Terrain::petite()));
        src.write_meta(tf_ops::elements::FICHIER, doc).unwrap();
        let st = Arc::new(Staging::new(src, MemorySource::new()));
        (
            Moteur::lancer(st.clone(), SURFACE, Journal::new(), None),
            st,
        )
    };
    let (mut m, _) = moteur_et_copie();
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::CreerType {
            nom: "Colombage".into(),
            gabarit: colombage("oak_planks"),
        }),
    );
    for attendu in [
        "Créer le type « Colombage »",
        "type n° 1 « Colombage » · rien n'est posé",
    ] {
        assert!(r.texte().contains(attendu), "{}", r.texte());
    }
    let doc = m.elements().doc.encoder();
    let (m2, _) = monde(&doc);
    let el = m2.elements();
    assert_eq!(
        el.doc.types.len(),
        1,
        "le document du monde n'est pas publié"
    );
    assert_eq!(el.version, 1);

    let (mut m3, st) = monde(b"TFE1 abime");
    let erreur = m3.elements().erreur.unwrap_or_default();
    assert!(erreur.contains("murs et dalles"), "{erreur}");
    let r = faire(
        &mut m3,
        Commande::Element(ActionElement::CreerType {
            nom: "Colombage".into(),
            gabarit: colombage("oak_planks"),
        }),
    );
    assert!(
        r.echoue() && r.texte().contains("rien n'a été écrit"),
        "{}",
        r.texte()
    );
    assert_eq!(
        st.lire_fichier(tf_ops::elements::FICHIER).unwrap(),
        b"TFE1 abime"
    );
}

// ── les échanges ────────────────────────────────────────────────────────────

fn dossier_neuf(nom: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("titiforge-echanges-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn meta() -> tf_formats::Meta {
    tf_formats::Meta {
        data_version: 2975,
        nom: "porte".into(),
        auteur: "titi".into(),
        description: String::new(),
        date_ms: 0,
    }
}

/// Ce qu'une boîte du monde porte, relu par `//copy` — le repère d'états d'un
/// seul interner pour comparer deux boîtes.
fn contenu(
    st: &Staging<MemorySource, MemorySource>,
    b: BBox,
    interner: &mut tf_anvil::Interner,
) -> Vec<tf_anvil::StateId> {
    tf_ops::edition::copier(st, &SURFACE, Folder::Region, &b, interner)
        .unwrap()
        .blocs
}

/// **Un trait de sculpture passe par le fil sous le nom de son GESTE** —
/// « creuser » est une peinture d'air, mais l'historique doit dire ce que
/// l'utilisateur a fait — et n'écrit que ses cases : creuser vide la
/// diagonale, ajouter n'y remplit que l'air, rien autour ne bouge, et un
/// Ctrl+Z défait le trait entier.
#[test]
fn un_trait_de_sculpture_se_journalise_sous_son_geste() {
    use tf_app::gestes::Sculpture;
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    let or = i.intern("minecraft:gold_block");
    let boite = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(3, -48, 3));
    let avant = contenu(&st, boite, &mut i);
    assert!(
        avant.iter().all(|&b| b != air && b != or),
        "il faut de la matière, et pas d'or"
    );
    let diagonale: tf_ops::Ensemble = (0..4).map(|k| BlockPos::new(k, -48, k)).collect();
    let trait_ = |geste, bloc: &str, cases: tf_ops::Ensemble| {
        let mut params = Params::new();
        params.poser("bloc", Valeur::texte(bloc));
        Commande::Sculpter {
            geste,
            params,
            sel: boite,
            forme: Forme::cases(cases),
            compter: true,
            seed: 0,
        }
    };

    let r = faire(
        &mut m,
        trait_(Sculpture::Creuser, "minecraft:air", diagonale),
    );
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Sculpter · creuser");
    let creuse = contenu(&st, boite, &mut i);
    for z in 0..4usize {
        for x in 0..4usize {
            let k = z * 4 + x;
            let attendu = if x == z { air } else { avant[k] };
            assert_eq!(creuse[k], attendu, "creuser, case ({x}, {z})");
        }
    }

    // Ajouter sur TOUTE la boîte : seul l'air que creuser a laissé se remplit.
    let tout = tf_ops::Ensemble::depuis_boite(&boite);
    let r = faire(
        &mut m,
        trait_(Sculpture::Ajouter, "minecraft:gold_block", tout),
    );
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Sculpter · ajouter");
    let ajoute = contenu(&st, boite, &mut i);
    for z in 0..4usize {
        for x in 0..4usize {
            let k = z * 4 + x;
            let attendu = if x == z { or } else { avant[k] };
            assert_eq!(ajoute[k], attendu, "ajouter, case ({x}, {z})");
        }
    }
    let h = m.historique();
    let labels: Vec<_> = h.entrees.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["Sculpter · creuser", "Sculpter · ajouter"]);

    faire(&mut m, Commande::Annuler);
    assert_eq!(
        contenu(&st, boite, &mut i),
        creuse,
        "un Ctrl+Z défait le trait"
    );
}

/// **Un trait de relief passe par le fil sous le nom de son GESTE** — de
/// l'ÉTAT au monde. Élever monte chaque surface que le trait touche de la
/// hauteur de la fiche, sa PEAU avec elle (les deux blocs du dessus vont en
/// haut) ; abaisser la redescend d'autant ; aplanir amène ce que le trait
/// touche à la hauteur PRESSÉE — en passant sur la bosse, la souris sur
/// elle —, et rend alors le terrain d'avant la bosse, bloc pour bloc. Rien
/// hors du trait ne bouge, et un Ctrl+Z défait le trait entier.
#[test]
fn un_trait_de_relief_se_journalise_sous_son_geste() {
    use std::collections::BTreeSet;
    use tf_app::etat::{Etat, Outil};
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    // Un sol plat en y = −51 : tout ce qui est au-dessus part.
    let mut vide = Params::new();
    vide.poser("bloc", Valeur::texte("minecraft:air"));
    let r = faire(
        &mut m,
        Commande::Appliquer {
            op: "poser",
            params: vide,
            sel: BBox::new(BlockPos::new(0, -50, 0), BlockPos::new(15, -30, 15)),
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    assert!(!r.echoue(), "{}", r.texte());
    let zone = BBox::new(BlockPos::new(0, -60, 0), BlockPos::new(15, -30, 15));
    let k = |x: i32, y: i32, z: i32| ((y + 60) * 256 + z * 16 + x) as usize;
    let hauteur = |b: &[tf_anvil::StateId], x: i32, z: i32| -> i32 {
        (-60..=-30)
            .rev()
            .find(|&y| b[k(x, y, z)] != air)
            .expect("un sol")
    };
    let sol = contenu(&st, zone, &mut i);
    for z in 0..16 {
        for x in 0..16 {
            assert_eq!(hauteur(&sol, x, z), -51);
        }
    }

    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Relief);
    e.pinceau.rayon = 2;
    e.relief.params.poser("hauteur", Valeur::Entier(4));
    // Sans atténuation : chaque colonne du trait bouge de toute la hauteur.
    e.relief.params.poser("attenuation", Valeur::Entier(0));
    // Un trait, de la souris au relâchement : sa commande, et les colonnes
    // qu'il touche.
    let tracer = |e: &mut Etat, ctrl: bool, droit: bool, points: &[[i32; 3]]| {
        for (n, &[x, y, z]) in points.iter().enumerate() {
            e.vise.case = Some(BlockPos::new(x, y, z));
            e.vise.pose = Some(BlockPos::new(x, y + 1, z));
            e.vise.sur_le_plan = false;
            if n == 0 {
                assert!(e.commencer_relief(ctrl, droit), "{}", e.message);
            } else {
                e.prolonger_trait();
            }
        }
        let pied: BTreeSet<(i32, i32)> = e
            .trait_en_cours
            .as_ref()
            .unwrap()
            .trait_
            .cases()
            .cases()
            .map(|c| (c.x, c.z))
            .collect();
        (e.finir_trait(droit).expect("le trait part"), pied)
    };
    let libelle = |r: &Reponse| match r {
        Reponse::Fait { op, .. } => op.clone(),
        autre => panic!("{autre:?}"),
    };

    // Élever.
    let (c, pied) = tracer(&mut e, false, false, &[[8, -51, 8]]);
    assert!(pied.contains(&(8, 8)) && pied.contains(&(10, 8)));
    assert!(!pied.contains(&(11, 8)), "le rayon du pinceau");
    assert_eq!(libelle(&faire(&mut m, c)), "Relief · élever");
    let haut = contenu(&st, zone, &mut i);
    for z in 0..16 {
        for x in 0..16 {
            if !pied.contains(&(x, z)) {
                for y in -60..=-30 {
                    assert_eq!(haut[k(x, y, z)], sol[k(x, y, z)], "({x}, {y}, {z})");
                }
                continue;
            }
            assert_eq!(hauteur(&haut, x, z), -47, "({x}, {z}) monte de 4");
            assert_eq!(
                [haut[k(x, -47, z)], haut[k(x, -48, z)]],
                [sol[k(x, -51, z)], sol[k(x, -52, z)]],
                "({x}, {z}) : la peau va en haut"
            );
            for y in -60..=-53 {
                assert_eq!(haut[k(x, y, z)], sol[k(x, y, z)], "({x}, {y}, {z}) dessous");
            }
        }
    }
    faire(&mut m, Commande::Annuler);
    assert_eq!(contenu(&st, zone, &mut i), sol, "un Ctrl+Z défait le trait");

    // Abaisser.
    let (c, pied) = tracer(&mut e, false, true, &[[8, -51, 8]]);
    assert_eq!(libelle(&faire(&mut m, c)), "Relief · abaisser");
    let bas = contenu(&st, zone, &mut i);
    for z in 0..16 {
        for x in 0..16 {
            if !pied.contains(&(x, z)) {
                assert_eq!(hauteur(&bas, x, z), -51, "({x}, {z}) hors du trait");
                continue;
            }
            assert_eq!(hauteur(&bas, x, z), -55, "({x}, {z}) descend de 4");
            assert_eq!(
                [bas[k(x, -55, z)], bas[k(x, -56, z)]],
                [sol[k(x, -51, z)], sol[k(x, -52, z)]],
                "({x}, {z}) : la peau descend avec"
            );
            for y in -60..=-57 {
                assert_eq!(bas[k(x, y, z)], sol[k(x, y, z)], "({x}, {y}, {z}) dessous");
            }
        }
    }
    faire(&mut m, Commande::Annuler);
    assert_eq!(contenu(&st, zone, &mut i), sol);

    // Une bosse, puis aplanir à la hauteur pressée — à côté d'elle —, le
    // trait passant dessus.
    let (c, bosse) = tracer(&mut e, false, false, &[[8, -51, 8]]);
    faire(&mut m, c);
    let (c, pied) = tracer(
        &mut e,
        true,
        false,
        &[[2, -51, 8], [8, -47, 8], [14, -51, 8]],
    );
    assert!(bosse.is_subset(&pied), "le trait passe sur toute la bosse");
    assert_eq!(e.relief.niveau(), -51, "la hauteur pressée");
    assert_eq!(libelle(&faire(&mut m, c)), "Relief · aplanir");
    assert_eq!(
        contenu(&st, zone, &mut i),
        sol,
        "la bosse aplanie rend le terrain d'avant, peau comprise"
    );
    let h = m.historique();
    let labels: Vec<_> = h.entrees.iter().map(|e| e.label.as_str()).collect();
    let creuser_le_ciel = tf_ops::catalogue::descripteur("poser").unwrap().label;
    assert_eq!(
        labels,
        [creuser_le_ciel, "Relief · élever", "Relief · aplanir"],
        "les traits annulés sont partis avec leur branche"
    );
}

/// **Une forme posée au clic passe par le fil sous le nom de son GESTE** —
/// de l'ÉTAT au monde, sans recomposer la commande à la main : elle écrit
/// ses cases et rien d'autre de sa boîte, creuser les vide, et un Ctrl+Z
/// défait la forme entière.
#[test]
fn une_forme_posee_au_clic_se_journalise_sous_son_geste() {
    use tf_app::etat::{Etat, Outil};
    use tf_app::gestes::{GenreDeForme, Pivot};
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    let or = i.intern("minecraft:gold_block");
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Forme);
    e.reglage_forme.genre = GenreDeForme::Sphere;
    e.reglage_forme.taille = [5, 5, 5];
    e.reglage_forme.pivot = Pivot::Centree;
    e.bloc_tirage = "minecraft:gold_block".into();
    e.vise.case = Some(BlockPos::new(8, -50, 8));
    e.vise.pose = Some(BlockPos::new(8, -49, 8));
    e.vise.sur_le_plan = false;

    let boite = BBox::new(BlockPos::new(6, -52, 6), BlockPos::new(10, -48, 10));
    let avant = contenu(&st, boite, &mut i);
    assert!(avant.iter().all(|&b| b != or), "pas d'or au départ");
    let reglage = e.reglage_forme;
    let dans = |k: usize| {
        let (x, z, y) = (k % 5, (k / 5) % 5, k / 25);
        reglage.contient(x as u32, y as u32, z as u32)
    };

    let c = e.poser_forme(false).expect("une sphère");
    let r = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Poser une sphère");
    let pose = contenu(&st, boite, &mut i);
    for k in 0..pose.len() {
        let attendu = if dans(k) { or } else { avant[k] };
        assert_eq!(pose[k], attendu, "poser, case {k}");
    }

    let c = e.poser_forme(true).expect("une sphère creusée");
    let r = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Creuser une sphère");
    let creuse = contenu(&st, boite, &mut i);
    for k in 0..creuse.len() {
        let attendu = if dans(k) { air } else { avant[k] };
        assert_eq!(creuse[k], attendu, "creuser, case {k}");
    }

    let h = m.historique();
    let labels: Vec<_> = h.entrees.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["Poser une sphère", "Creuser une sphère"]);
    faire(&mut m, Commande::Annuler);
    faire(&mut m, Commande::Annuler);
    assert_eq!(
        contenu(&st, boite, &mut i),
        avant,
        "deux Ctrl+Z rendent le monde"
    );
}

/// **Une forme qui ne tient pas dans sa boîte revient en ÉCHEC**, sous le
/// nom de son geste, sans rien écrire ni rien journaliser : c'est le fil qui
/// juge les cases, donc c'est lui qui dit quand il n'y en a pas.
#[test]
fn une_forme_hors_de_sa_boite_revient_en_echec() {
    use tf_app::gestes::ReglageForme;
    use tf_app::moteur::Trace;
    let (mut m, _, _) = en_seance();
    let mut params = tf_ops::catalogue::Params::new();
    params.poser(
        "bloc",
        tf_ops::catalogue::Valeur::Texte("minecraft:gold_block".into()),
    );
    // Une sphère de neuf dans une boîte de huit.
    let c = Commande::Geste {
        libelle: "Poser une sphère".into(),
        op: "poser",
        params,
        trace: Trace::Forme {
            reglage: ReglageForme::default(),
            boite: BBox::new(BlockPos::new(0, -50, 0), BlockPos::new(7, -43, 7)),
            haut: [0, 1, 0],
            huitiemes: false,
        },
        compter: false,
        seed: 0,
    };
    let r = faire(&mut m, c);
    let Reponse::Echec(e) = &r else {
        panic!("un échec, pas {r:?}")
    };
    assert!(e.starts_with("poser une sphère"), "{e}");
    assert!(e.contains("ne tient pas"), "{e}");
    assert!(m.historique().entrees.is_empty());
}

/// **Un texte écrit au clic passe par le fil sous le nom de son GESTE** —
/// de l'ÉTAT au monde : il écrit les cases de ses lettres et rien d'autre de
/// sa boîte, à l'épaisseur réglée ; graver les vide ; un Ctrl+Z défait le
/// texte entier.
#[test]
fn un_texte_ecrit_au_clic_se_journalise_sous_son_geste() {
    use tf_app::etat::{Etat, Outil};
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    let or = i.intern("minecraft:gold_block");
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Texte);
    e.reglage_texte.texte = "H".into();
    e.reglage_texte.hauteur = 8;
    e.reglage_texte.profondeur = 2;
    e.bloc_tirage = "minecraft:gold_block".into();
    // La face SUD du bloc (8, −50, 8) : le texte se tient debout, la droite
    // vers l'est, l'épaisseur vers le sud.
    e.vise.case = Some(BlockPos::new(8, -50, 8));
    e.vise.pose = Some(BlockPos::new(8, -50, 9));
    e.vise.sur_le_plan = false;
    let r = e.raster_texte().unwrap().raster.clone();
    let (x0, x1) = (8 + r.min[0], 8 + r.min[0] + r.largeur as i32 - 1);
    let boite = BBox::new(BlockPos::new(x0, -50, 7), BlockPos::new(x1, -43, 10));
    let (lx, lz) = ((x1 - x0 + 1) as usize, 4usize);
    let monde = |k: usize| {
        let (x, z, y) = (k % lx, (k / lx) % lz, k / (lx * lz));
        (x0 + x as i32, -50 + y as i32, 7 + z as i32)
    };
    // Une case du monde est-elle une lettre, posée (z 9 et 10) ou gravée
    // (z 8 et 7) ? La rangée du monde −50 + j est celle du raster −1 − j.
    let lettre = |x: i32, y: i32| r.contient(x - 8, -1 - (y + 50));
    let avant = contenu(&st, boite, &mut i);
    assert!(avant.iter().all(|&b| b != or), "pas d'or au départ");

    let c = e.poser_texte(false).expect("un texte");
    let rep = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &rep else {
        panic!("{rep:?}")
    };
    assert_eq!(op, "Écrire « H »");
    let ecrit = contenu(&st, boite, &mut i);
    let mut poses = 0;
    for k in 0..ecrit.len() {
        let (x, y, z) = monde(k);
        let attendu = if (z == 9 || z == 10) && lettre(x, y) {
            poses += 1;
            or
        } else {
            avant[k]
        };
        assert_eq!(ecrit[k], attendu, "écrire, case {:?}", (x, y, z));
    }
    assert_eq!(poses, 2 * r.compte(), "deux couches");

    let c = e.poser_texte(true).expect("un texte gravé");
    let rep = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &rep else {
        panic!("{rep:?}")
    };
    assert_eq!(op, "Graver « H »");
    let grave = contenu(&st, boite, &mut i);
    for k in 0..grave.len() {
        let (x, y, z) = monde(k);
        let attendu = if (z == 7 || z == 8) && lettre(x, y) {
            air
        } else {
            ecrit[k]
        };
        assert_eq!(grave[k], attendu, "graver, case {:?}", (x, y, z));
    }
    let h = m.historique();
    let labels: Vec<_> = h.entrees.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["Écrire « H »", "Graver « H »"]);
    faire(&mut m, Commande::Annuler);
    faire(&mut m, Commande::Annuler);
    assert_eq!(
        contenu(&st, boite, &mut i),
        avant,
        "deux Ctrl+Z rendent le monde"
    );
}

/// **Un texte hors du monde revient en ÉCHEC**, sous le nom de son geste,
/// sans rien écrire ni rien journaliser.
#[test]
fn un_texte_hors_du_monde_revient_en_echec() {
    use tf_app::etat::{Etat, Outil};
    let (mut m, _, _) = en_seance();
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Texte);
    e.vise.case = Some(BlockPos::new(8, 500, 8));
    e.vise.pose = Some(BlockPos::new(8, 500, 9));
    e.vise.sur_le_plan = false;
    let c = e
        .poser_texte(false)
        .expect("la commande part : c'est le fil qui juge");
    let r = faire(&mut m, c);
    let Reponse::Echec(e) = &r else {
        panic!("un échec, pas {r:?}")
    };
    assert!(e.starts_with("écrire « minefield »"), "{e}");
    assert!(e.contains("hauteur du monde"), "{e}");
    assert!(m.historique().entrees.is_empty());
}

/// **Un chemin posé à Entrée passe par le fil sous le nom de son GESTE** —
/// de l'ÉTAT au monde : il écrit les cases de sa ligne et rien d'autre de
/// sa boîte ; repris puis creusé, il les vide ; deux Ctrl+Z rendent le
/// monde.
#[test]
fn un_chemin_pose_a_entree_se_journalise_sous_son_geste() {
    use std::collections::HashSet;
    use tf_app::chemin::{segment_discret, Courbe};
    use tf_app::etat::{Etat, Outil};
    use tf_app::gestes::Action;
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    let or = i.intern("minecraft:gold_block");
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.agir(Action::Outil(Outil::Chemin));
    e.reglage_chemin.courbe = Courbe::Droite;
    e.bloc_tirage = "minecraft:gold_block".into();
    let noeuds = [[2, -50, 2], [12, -50, 2], [12, -46, 8]];
    for n in noeuds {
        e.vise.case = Some(BlockPos::new(n[0], n[1] - 1, n[2]));
        e.vise.pose = Some(BlockPos::new(n[0], n[1], n[2]));
        e.vise.sur_le_plan = false;
        e.cliquer_chemin();
    }
    // La ligne, recomposée segment par segment.
    let mut ligne: HashSet<(i32, i32, i32)> = HashSet::new();
    for w in noeuds.windows(2) {
        let a = w[0].map(i64::from);
        let b = w[1].map(i64::from);
        for c in segment_discret(a, b) {
            ligne.insert((c[0] as i32, c[1] as i32, c[2] as i32));
        }
    }
    let boite = BBox::new(BlockPos::new(0, -52, 0), BlockPos::new(14, -44, 10));
    let (lx, lz) = (15usize, 11usize);
    let monde = |k: usize| {
        let (x, z, y) = (k % lx, (k / lx) % lz, k / (lx * lz));
        (x as i32, -52 + y as i32, z as i32)
    };
    let avant = contenu(&st, boite, &mut i);
    assert!(avant.iter().all(|&b| b != or), "pas d'or au départ");

    e.agir(Action::Finir);
    let c = e.demande.take().expect("un chemin");
    let rep = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &rep else {
        panic!("{rep:?}")
    };
    assert_eq!(op, "Poser un chemin (droite, 3 nœuds)");
    let pose = contenu(&st, boite, &mut i);
    for k in 0..pose.len() {
        let p = monde(k);
        let attendu = if ligne.contains(&p) { or } else { avant[k] };
        assert_eq!(pose[k], attendu, "poser, case {p:?}");
    }

    e.reglage_chemin.creuser = true;
    e.reprendre_chemin();
    e.agir(Action::Finir);
    let c = e.demande.take().expect("un chemin creusé");
    let rep = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &rep else {
        panic!("{rep:?}")
    };
    assert_eq!(op, "Creuser un chemin (droite, 3 nœuds)");
    let creuse = contenu(&st, boite, &mut i);
    for k in 0..creuse.len() {
        let p = monde(k);
        let attendu = if ligne.contains(&p) { air } else { pose[k] };
        assert_eq!(creuse[k], attendu, "creuser, case {p:?}");
    }
    let h = m.historique();
    let labels: Vec<_> = h.entrees.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Poser un chemin (droite, 3 nœuds)",
            "Creuser un chemin (droite, 3 nœuds)"
        ]
    );
    faire(&mut m, Commande::Annuler);
    faire(&mut m, Commande::Annuler);
    assert_eq!(
        contenu(&st, boite, &mut i),
        avant,
        "deux Ctrl+Z rendent le monde"
    );
}

/// **Un chemin hors du monde revient en ÉCHEC**, sous le nom de son geste,
/// sans rien écrire ni rien journaliser : c'est le fil qui juge ses cases.
#[test]
fn un_chemin_hors_du_monde_revient_en_echec() {
    use tf_app::etat::{Etat, Outil};
    use tf_app::gestes::Action;
    let (mut m, _, _) = en_seance();
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.agir(Action::Outil(Outil::Chemin));
    for x in [0, 20] {
        e.vise.case = Some(BlockPos::new(x, 499, 0));
        e.vise.pose = Some(BlockPos::new(x, 500, 0));
        e.vise.sur_le_plan = false;
        e.cliquer_chemin();
    }
    let c = e
        .poser_chemin()
        .expect("la commande part : c'est le fil qui juge");
    let r = faire(&mut m, c);
    let Reponse::Echec(e) = &r else {
        panic!("un échec, pas {r:?}")
    };
    assert!(e.starts_with("poser un chemin"), "{e}");
    assert!(e.contains("hauteur du monde"), "{e}");
    assert!(m.historique().entrees.is_empty());
}

/// **Exporter, importer, coller — par le fil.** Le fichier d'hier n'est
/// jamais écrasé, ce qui se colle est ce qui s'est copié, un Ctrl+Z le défait,
/// et seul le collage marque la séance : exporter et importer n'écrivent rien
/// dans le monde, une reprise n'aurait rien à en dire.
#[test]
fn exporter_importer_coller_par_le_fil() {
    use tf_formats::Format;
    let (mut m, t, st) = en_seance();
    let d = dossier_neuf("fil");
    let voulu = d.join("schematics").join("porte.litematic");
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(7, -41, 7));
    let exporter = || Commande::Exporter {
        sel: source,
        forme: Forme::Boite,
        format: Format::Litematic,
        chemin: voulu.clone(),
        meta: meta(),
    };
    let r = faire(&mut m, exporter());
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    let premier = std::fs::read(&voulu).expect("le dossier se crée s'il manque");
    let r = faire(&mut m, exporter());
    assert!(r.texte().contains("porte (2).litematic"), "{}", r.texte());
    assert_eq!(std::fs::read(&voulu).unwrap(), premier, "jamais écrasé");

    assert_eq!(m.presse_papiers().taille, None, "vide avant l'import");
    let r = faire(
        &mut m,
        Commande::Importer {
            chemin: voulu.clone(),
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    let pp = m.presse_papiers();
    assert_eq!(pp.taille, Some([8, 8, 8]));
    assert_eq!(pp.source, "porte.litematic");
    assert_eq!(pp.data_version, Some(2975));

    let coin = BlockPos::new(100, -48, 100);
    let r = faire(
        &mut m,
        Commande::Coller {
            coin,
            transfo: None,
            avec_air: true,
        },
    );
    let Reponse::Fait { op, zones, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Coller « porte.litematic »");
    assert!(!zones.is_empty(), "de quoi remailler");
    let arrivee = BBox::new(coin, BlockPos::new(107, -41, 107));
    let mut i = tf_anvil::Interner::new();
    assert_eq!(
        contenu(&st, arrivee, &mut i),
        contenu(&st, source, &mut i),
        "ce qui se colle est ce qui s'est copié"
    );
    let r = faire(&mut m, Commande::Annuler);
    assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");
    assert_ne!(
        contenu(&st, arrivee, &mut i),
        contenu(&st, source, &mut i),
        "le Ctrl+Z défait le collage"
    );

    m.arreter();
    let lignes = t.lignes();
    assert!(
        lignes.contains(&"commencer Coller « porte.litematic »".to_string()),
        "{lignes:?}"
    );
    assert!(
        !lignes
            .iter()
            .any(|l| l.starts_with("commencer Exporter") || l.starts_with("commencer Importer")),
        "{lignes:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// **Ranger le presse-papiers dans la bibliothèque — par le fil.** Vide, il
/// ne range rien et le DIT ; plein, il devient un `.schem` (Sponge v3, ce que
/// WorldEdit relit) dans un sous-dossier qui naît s'il manque, jamais écrasé,
/// qui se relit et se colle en ce qui s'est copié. Ni le journal ni la séance
/// n'en gardent trace : le monde n'a pas changé.
#[test]
fn ranger_un_plan_par_le_fil() {
    let (mut m, t, st) = en_seance();
    let d = dossier_neuf("plans");
    let voulu = d.join("tours").join("donjon.schem");
    let ranger = || Commande::RangerPlan {
        chemin: voulu.clone(),
        meta: meta(),
    };
    let r = faire(&mut m, ranger());
    let Reponse::Echec(e) = &r else {
        panic!("un échec, pas {r:?}")
    };
    assert!(e.contains("presse-papiers vide"), "{e}");
    assert!(!voulu.exists(), "rien d'écrit");

    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(7, -41, 7));
    let r = faire(
        &mut m,
        Commande::Copier {
            sel: source,
            forme: Forme::Boite,
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    let r = faire(&mut m, ranger());
    let Reponse::Note(n) = &r else {
        panic!("une note, pas {r:?}")
    };
    assert!(
        n.starts_with("rangé dans la bibliothèque : donjon.schem"),
        "{n}"
    );
    let premier = std::fs::read(&voulu).expect("le sous-dossier se crée s'il manque");
    let mut i = tf_anvil::Interner::new();
    let lu = tf_formats::lire(&premier, &mut i).expect("un plan rangé se relit");
    assert_eq!(lu.lecture, tf_formats::Lecture::Sponge { version: 3 });
    assert_eq!(lu.data_version, Some(2975));
    let r = faire(&mut m, ranger());
    assert!(r.texte().contains("donjon (2).schem"), "{}", r.texte());
    assert_eq!(std::fs::read(&voulu).unwrap(), premier, "jamais écrasé");
    assert!(
        m.historique().entrees.is_empty(),
        "ranger n'écrit rien au journal"
    );

    let r = faire(
        &mut m,
        Commande::Importer {
            chemin: voulu.clone(),
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    assert_eq!(m.presse_papiers().source, "donjon.schem");
    let coin = BlockPos::new(100, -48, 100);
    let r = faire(
        &mut m,
        Commande::Coller {
            coin,
            transfo: None,
            avec_air: true,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    let arrivee = BBox::new(coin, BlockPos::new(107, -41, 107));
    assert_eq!(
        contenu(&st, arrivee, &mut i),
        contenu(&st, source, &mut i),
        "ce qui se colle depuis la bibliothèque est ce qui s'est copié"
    );

    m.arreter();
    let lignes = t.lignes();
    assert!(
        !lignes.iter().any(|l| l.starts_with("commencer Ranger")),
        "{lignes:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// La sélection copiée remplit le presse-papiers, et se colle TOURNÉE.
#[test]
fn copier_la_selection_puis_coller_tourne() {
    let (mut m, _, st) = en_seance();
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(5, -46, 2));
    let r = faire(
        &mut m,
        Commande::Copier {
            sel: source,
            forme: tf_ops::Forme::Boite,
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    let pp = m.presse_papiers();
    assert_eq!(pp.taille, Some([6, 3, 3]));
    assert_eq!(pp.source, "la sélection");
    let r = faire(
        &mut m,
        Commande::Coller {
            coin: BlockPos::new(60, -48, 60),
            transfo: Some(tf_blocks::Transfo::Rot90),
            avec_air: true,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    // Un quart de tour échange largeur et profondeur : 3 × 3 × 6.
    let mut i = tf_anvil::Interner::new();
    let tourne = BBox::new(BlockPos::new(60, -48, 60), BlockPos::new(62, -46, 65));
    let attendu = tf_ops::edition::copier(st.as_ref(), &SURFACE, Folder::Region, &source, &mut i)
        .unwrap()
        .transformer(tf_blocks::Transfo::Rot90, &mut i, &|_, _| None)
        .presse
        .blocs;
    assert_eq!(contenu(&st, tourne, &mut i), attendu);
}

/// **Couper = copier puis vider, en UNE entrée de journal.** Le
/// presse-papiers porte l'extrait, la zone est vide, l'historique dit
/// « Couper », et un seul Ctrl+Z rend les blocs. Une FORME ne coupe qu'elle :
/// le reste de sa boîte ne bouge pas, et vaut de l'air dans l'extrait.
#[test]
fn couper_copie_puis_vide_en_une_entree() {
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(3, -48, 3));
    let avant = contenu(&st, source, &mut i);
    assert!(
        avant.iter().all(|&b| b != air),
        "il faut de la matière à couper"
    );

    // La diagonale de la boîte, seule.
    let diagonale: tf_ops::Ensemble = (0..4).map(|k| BlockPos::new(k, -48, k)).collect();
    let r = faire(
        &mut m,
        Commande::Couper {
            sel: source,
            forme: Forme::cases(diagonale),
            compter: false,
            seed: 0,
        },
    );
    let Reponse::Fait { op, resume, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Couper");
    assert!(resume.contains("presse-papiers"), "{resume}");
    let h = m.historique();
    assert_eq!(h.entrees.len(), 1, "une seule entrée");
    assert_eq!(h.entrees[0].label, "Couper");
    assert_eq!(m.presse_papiers().taille, Some([4, 1, 4]));

    let apres = contenu(&st, source, &mut i);
    for z in 0..4usize {
        for x in 0..4usize {
            let k = z * 4 + x;
            let attendu = if x == z { air } else { avant[k] };
            assert_eq!(apres[k], attendu, "case ({x}, {z})");
        }
    }

    // Recollé ailleurs AVEC l'air : la diagonale, et RIEN autour. L'extrait
    // porte de l'air hors de la forme, mais c'est l'air de la BOÎTE, pas
    // celui de la forme — l'écrire viderait tout autour de ce qu'on a
    // entouré.
    let arrivee = BBox::new(BlockPos::new(40, -48, 40), BlockPos::new(43, -48, 43));
    let avant_la_bas = contenu(&st, arrivee, &mut i);
    assert!(
        avant_la_bas.iter().all(|&b| b != air),
        "de la matière à l'arrivée"
    );
    let r = faire(
        &mut m,
        Commande::Coller {
            coin: BlockPos::new(40, -48, 40),
            transfo: None,
            avec_air: true,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    let la_bas = contenu(&st, arrivee, &mut i);
    for z in 0..4usize {
        for x in 0..4usize {
            let k = z * 4 + x;
            let attendu = if x == z { avant[k] } else { avant_la_bas[k] };
            assert_eq!(la_bas[k], attendu, "collé ({x}, {z})");
        }
    }
    // Tourné, pareil : la forme tourne avec l'extrait.
    let ailleurs = BBox::new(BlockPos::new(80, -48, 80), BlockPos::new(83, -48, 83));
    let avant_ailleurs = contenu(&st, ailleurs, &mut i);
    let r = faire(
        &mut m,
        Commande::Coller {
            coin: BlockPos::new(80, -48, 80),
            transfo: Some(tf_blocks::Transfo::Rot90),
            avec_air: true,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    let tourne = contenu(&st, ailleurs, &mut i);
    let changees = (0..16).filter(|&k| tourne[k] != avant_ailleurs[k]).count();
    let hors_diagonale_touchees = (0..16usize)
        .filter(|&k| {
            let (x, z) = (k % 4, k / 4);
            // Un quart de tour envoie la diagonale sur l'ANTIdiagonale.
            x + z != 3 && tourne[k] != avant_ailleurs[k]
        })
        .count();
    assert!(changees <= 4, "{changees} cases changées");
    assert_eq!(hors_diagonale_touchees, 0, "rien hors de la forme tournée");

    // Trois Ctrl+Z : les deux collages, puis la coupe — en UNE fois.
    for _ in 0..3 {
        assert!(matches!(
            faire(&mut m, Commande::Annuler),
            Reponse::Defait { .. }
        ));
    }
    assert_eq!(contenu(&st, source, &mut i), avant, "la coupe est défaite");
    assert_eq!(
        contenu(&st, arrivee, &mut i),
        avant_la_bas,
        "le collage aussi"
    );
}

/// **Un export suit la forme**, comme une copie : un lasso exporte ce qu'il
/// a entouré, de l'air autour — pas toute sa boîte.
#[test]
fn exporter_une_forme_n_exporte_que_la_forme() {
    use tf_formats::Format;
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(3, -48, 3));
    let avant = contenu(&st, source, &mut i);
    let d = dossier_neuf("export-forme");
    let chemin = d.join("diagonale.schem");
    let diagonale: tf_ops::Ensemble = (0..4).map(|k| BlockPos::new(k, -48, k)).collect();
    let r = faire(
        &mut m,
        Commande::Exporter {
            sel: source,
            forme: Forme::cases(diagonale),
            format: Format::SpongeV2,
            chemin: chemin.clone(),
            meta: meta(),
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    let mut j = tf_anvil::Interner::new();
    let lu = tf_formats::lire(&std::fs::read(&chemin).unwrap(), &mut j).unwrap();
    let air = j.intern("minecraft:air");
    for z in 0..4u32 {
        for x in 0..4u32 {
            let id = lu.presse.get(x, 0, z).unwrap();
            if x == z {
                assert_eq!(
                    j.resolve(id),
                    i.resolve(avant[(z * 4 + x) as usize]),
                    "la diagonale ({x}, {z})"
                );
            } else {
                assert_eq!(id, air, "hors de la forme ({x}, {z}) : de l'air");
            }
        }
    }
}

/// Une coupe REFUSÉE ne touche pas au presse-papiers : ce qu'on avait copié
/// avant y reste.
#[test]
fn une_coupe_refusee_garde_le_presse_papiers() {
    let (mut m, _, _) = en_seance();
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(1, -48, 1));
    assert!(matches!(
        faire(
            &mut m,
            Commande::Copier {
                sel: source,
                forme: Forme::Boite,
            }
        ),
        Reponse::Note(_)
    ));
    assert_eq!(m.presse_papiers().taille, Some([2, 1, 2]));
    // Une sélection immense : la copie la refuse avant de réserver.
    let tout = BBox::new(
        BlockPos::new(-20_000_000, -64, -20_000_000),
        BlockPos::new(20_000_000, 319, 20_000_000),
    );
    let r = faire(
        &mut m,
        Commande::Couper {
            sel: tout,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    assert!(matches!(r, Reponse::Echec(_)), "{r:?}");
    assert_eq!(m.presse_papiers().taille, Some([2, 1, 2]), "inchangé");
    assert!(m.historique().entrees.is_empty(), "rien de journalisé");
}

/// Ce qui ne marche pas se DIT, par son nom — et ne touche à rien.
#[test]
fn les_echanges_qui_echouent_se_disent() {
    let (mut m, _, _) = en_seance();
    let r = faire(
        &mut m,
        Commande::Coller {
            coin: BlockPos::new(0, 0, 0),
            transfo: None,
            avec_air: false,
        },
    );
    assert!(
        matches!(&r, Reponse::Echec(s) if s.contains("presse-papiers est vide")),
        "{r:?}"
    );
    let d = dossier_neuf("illisible");
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("abime.schem");
    std::fs::write(&f, b"pas du NBT").unwrap();
    let r = faire(&mut m, Commande::Importer { chemin: f });
    assert!(
        matches!(&r, Reponse::Echec(s) if s.contains("abime.schem")),
        "{r:?}"
    );
    let r = faire(
        &mut m,
        Commande::Importer {
            chemin: d.join("absent.litematic"),
        },
    );
    assert!(matches!(r, Reponse::Echec(_)), "{r:?}");
    assert_eq!(m.presse_papiers().taille, None, "rien n'a été chargé");
    let _ = std::fs::remove_dir_all(&d);
}

/// **Coller sans l'air garde ce qui est là** ; avec, l'air de l'extrait
/// creuse. C'est la différence entre poser un bâtiment sur un terrain et
/// reposer un extrait à l'identique, trous compris.
#[test]
fn coller_sans_l_air_garde_ce_qui_est_la() {
    let (mut m, _, st) = en_seance();
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(3, -46, 3));
    // Un trou d'air au milieu de l'extrait.
    let trou = BBox::new(BlockPos::new(1, -47, 1), BlockPos::new(2, -47, 2));
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:air"));
    let r = faire(
        &mut m,
        Commande::Appliquer {
            op: "poser",
            params,
            sel: trou,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    assert!(matches!(
        faire(
            &mut m,
            Commande::Copier {
                sel: source,
                forme: tf_ops::Forme::Boite,
            }
        ),
        Reponse::Note(_)
    ));
    let coin = BlockPos::new(40, -48, 40);
    let sous_le_trou = BBox::new(BlockPos::new(41, -47, 41), BlockPos::new(42, -47, 42));
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    let avant = contenu(&st, sous_le_trou, &mut i);
    assert!(avant.iter().all(|&s| s != air), "la destination est pleine");
    for avec_air in [false, true] {
        let r = faire(
            &mut m,
            Commande::Coller {
                coin,
                transfo: None,
                avec_air,
            },
        );
        assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
        let apres = contenu(&st, sous_le_trou, &mut i);
        if avec_air {
            assert!(apres.iter().all(|&s| s == air), "l'air creuse");
        } else {
            assert_eq!(apres, avant, "sans l'air, ce qui est là reste");
        }
        assert!(matches!(
            faire(&mut m, Commande::Annuler),
            Reponse::Defait { .. }
        ));
    }
}

/// **Un « Remplir » qui déborde de la carte le DIT.** La fixture porte
/// 16 × 16 chunks ; une sélection qui va jusqu'au chunk 23 en saute huit
/// colonnes de large, faute de terrain — et la réponse le dit, au lieu de
/// laisser croire à une limite d'affichage.
#[test]
fn ce_qui_n_est_pas_genere_se_dit_dans_la_reponse() {
    let (mut m, _) = moteur();
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:dirt"));
    assert!(m.envoyer(Commande::Appliquer {
        op: "poser",
        params,
        sel: BBox::new(BlockPos::new(128, -48, 0), BlockPos::new(383, -33, 63)),
        forme: Forme::Boite,
        compter: true,
        seed: 0,
    }));
    let r = attendre(&mut m);
    let Reponse::Fait { resume, .. } = &r else {
        panic!("attendu Fait, reçu {r:?}");
    };
    assert!(
        resume.contains("32 chunk(s) de la zone jamais générés"),
        "{resume}"
    );

    // Tout généré : la phrase n'apparaît pas.
    assert!(m.envoyer(poser("minecraft:stone")));
    let r = attendre(&mut m);
    let Reponse::Fait { resume, .. } = &r else {
        panic!("attendu Fait, reçu {r:?}");
    };
    assert!(!resume.contains("jamais générés"), "{resume}");
    // Tout HORS de la carte : rien n'est écrit, et la réponse dit pourquoi —
    // « rien n'a changé » seul se lirait « c'était déjà ça ».
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:dirt"));
    assert!(m.envoyer(Commande::Appliquer {
        op: "poser",
        params,
        sel: BBox::new(BlockPos::new(1024, -48, 0), BlockPos::new(1055, -33, 31)),
        forme: Forme::Boite,
        compter: true,
        seed: 0,
    }));
    let r = attendre(&mut m);
    assert!(matches!(r, Reponse::Rien(_)), "{r:?}");
    assert!(
        r.texte().contains("4 chunk(s) de la zone jamais générés"),
        "{}",
        r.texte()
    );

    use tf_app::moteur::non_generes;
    assert_eq!(non_generes(0, 0, false), "");
    assert_eq!(non_generes(0, 0, true), "");
    // Dans un monde vide : ce qui est créé, et ce qui dépasse le plafond —
    // pas « allez-y en jeu », qui n'y changerait rien.
    assert!(non_generes(0, 3, true).contains("3 chunk(s) créé(s)"));
    let trop = non_generes(5, 0, true);
    assert!(
        trop.contains("plafond") && !trop.contains("en jeu"),
        "{trop}"
    );
}

// ── la baguette, l'historique, la remontée ──────────────────────────────────

/// Trois cases en L au cœur du terrain. Aucune émeraude dans la fixture :
/// la baguette ne peut rien trouver d'autre.
fn trois_emeraudes() -> tf_ops::Ensemble {
    let mut e = tf_ops::Ensemble::new();
    for p in [[5, -40, 5], [6, -40, 5], [6, -40, 6]] {
        e.inserer(BlockPos::new(p[0], p[1], p[2]));
    }
    e
}

fn baguette(depart: BlockPos) -> Commande {
    Commande::Baguette {
        depart,
        reglage: tf_ops::Reglage::default(),
        hauteur: tf_world::coords::Height::MODERNE,
        combinaison: tf_app::gestes::Combinaison::Ajouter,
    }
}

/// **Une forme libre traverse le fil, et la baguette la retrouve.** Les deux
/// moitiés se vérifient l'une par l'autre : poser un L ne doit écrire que ses
/// trois cases, et la baguette partie de l'une doit rendre exactement
/// celles-là — ni le terrain autour, ni une de moins.
#[test]
fn une_forme_libre_s_ecrit_et_la_baguette_la_retrouve() {
    let (mut m, _) = moteur();
    let cases = trois_emeraudes();
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:emerald_block"));
    let r = faire(
        &mut m,
        Commande::Appliquer {
            op: "poser",
            params,
            sel: cases.bornes().unwrap(),
            forme: Forme::cases(cases.clone()),
            compter: false,
            seed: 0,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");

    let r = faire(&mut m, baguette(BlockPos::new(5, -40, 5)));
    let Reponse::Selection {
        cases: trouvees,
        texte,
        combinaison,
    } = r
    else {
        panic!("attendu une sélection, reçu {r:?}")
    };
    assert!(trouvees == cases, "la baguette n'a pas rendu le L");
    assert_eq!(
        combinaison,
        tf_app::gestes::Combinaison::Ajouter,
        "la combinaison revient telle quelle : c'est la coque qui l'applique"
    );
    assert!(texte.starts_with("3 bloc(s)"), "{texte}");
    // Une sélection n'écrit rien : rien à annuler de plus que la pose.
    assert_eq!(m.historique().entrees.len(), 1);
}

/// **L'historique est publié AVANT la réponse** — la coque qui reçoit
/// « fait » doit trouver la ligne déjà là, sinon la liste retarde d'une
/// action sur le message qui l'annonce. Et la remontée passe par le même
/// `defaire` que Ctrl+Z.
#[test]
fn l_historique_est_publie_avant_la_reponse_et_se_remonte() {
    let (mut m, _) = moteur();
    let h = m.historique();
    assert!(h.entrees.is_empty() && h.curseur == 0);
    let v0 = h.version;

    for bloc in ["minecraft:dirt", "minecraft:stone", "minecraft:tuff"] {
        let r = faire(&mut m, poser(bloc));
        assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    }
    let h = m.historique();
    assert_eq!(
        (h.entrees.len(), h.curseur),
        (3, 3),
        "publié avant la réponse"
    );
    assert!(h.version > v0);
    let ids: Vec<u64> = h.entrees.iter().map(|l| l.id).collect();

    // Remonter juste après la première : deux pas en arrière.
    let r = faire(
        &mut m,
        Commande::Remonter {
            apres: Some(ids[0]),
        },
    );
    assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");
    assert!(r.texte().contains("2 action(s)"), "{}", r.texte());
    assert_eq!(m.historique().curseur, 1);
    assert_eq!(m.historique().entrees.len(), 3, "défaites, pas oubliées");

    // Puis jusqu'au bout : on refait.
    let r = faire(
        &mut m,
        Commande::Remonter {
            apres: Some(ids[2]),
        },
    );
    assert!(matches!(r, Reponse::Refait { .. }), "{r:?}");
    assert_eq!(m.historique().curseur, 3);

    // Avant la première.
    let r = faire(&mut m, Commande::Remonter { apres: None });
    assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");
    assert_eq!(m.historique().curseur, 0);

    // Déjà là, et une ligne inconnue : dits, jamais silencieux.
    let r = faire(&mut m, Commande::Remonter { apres: None });
    assert!(matches!(r, Reponse::Rien(_)), "{r:?}");
    let r = faire(
        &mut m,
        Commande::Remonter {
            apres: Some(u64::MAX),
        },
    );
    assert!(r.echoue(), "{r:?}");
}

/// **Tourner sur place passe par le fil sous le nom du GESTE** —
/// « Tourner sur place · rotation 90° », pas le nom de l'opération — et pose
/// chaque bloc sur la case que la formule lui donne. Ce que la boîte de départ
/// quitte devient de l'air, et un seul Ctrl+Z rend le monde d'avant, aux deux
/// endroits.
#[test]
fn tourner_sur_place_passe_par_le_fil_sous_son_geste() {
    use tf_blocks::Transfo;
    use tf_ops::TransfoBoite;
    let (mut m, carnet, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let air = i.intern("minecraft:air");
    // Cinq de large, trois de profondeur : un quart de tour la rend trois
    // sur cinq, donc des cases sortent de la boîte et d'autres y entrent.
    // Loin du bord de la région : la boîte tournée déborde d'un bloc au
    // nord, et au-delà de z = 0 il n'y a pas de terrain (le fil refuse alors,
    // et c'est voulu).
    let sel = BBox::new(BlockPos::new(10, -48, 10), BlockPos::new(14, -48, 12));
    // Un repère que rien d'autre ne porte, dans un coin : sans lui, la
    // rotation d'un terrain uniforme passerait pour juste.
    let r = faire(
        &mut m,
        une_case(BlockPos::new(10, -48, 10), "minecraft:gold_block"),
    );
    assert!(!r.echoue(), "{}", r.texte());
    let avant = contenu(&st, sel, &mut i);
    assert!(avant.iter().all(|&b| b != air), "il faut de la matière");
    let arrivee = tf_ops::pivot::boite_apres(&sel, Transfo::Rot90).unwrap();
    assert_eq!(
        arrivee,
        BBox::new(BlockPos::new(11, -48, 9), BlockPos::new(13, -48, 13))
    );
    let avant_arrivee = contenu(&st, arrivee, &mut i);

    let r = faire(
        &mut m,
        Commande::Pivoter {
            transfo: Transfo::Rot90,
            sel,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Tourner sur place · rotation 90°");
    let h = m.historique();
    assert_eq!(
        h.entrees.len(),
        2,
        "une entrée pour le repère, une pour tourner"
    );
    assert_eq!(h.entrees[1].label, "Tourner sur place · rotation 90°");

    // Le carnet de la séance range l'action sous le même nom que l'historique
    // — c'est lui que la reprise d'une séance affiche.
    let lignes = carnet.lignes();
    assert!(
        lignes.contains(&"commencer Tourner sur place · rotation 90°".to_string())
            && lignes.contains(&"entrée Tourner sur place · rotation 90°".to_string()),
        "{lignes:?}"
    );
    let tourne = contenu(&st, arrivee, &mut i);
    for z in 0..3u32 {
        for x in 0..5u32 {
            let (nx, nz) = Transfo::Rot90.case_apres((x, z), (5, 3));
            assert_eq!(
                tourne[(nz * 3 + nx) as usize],
                avant[(z * 5 + x) as usize],
                "le bloc de ({x}, {z}) arrive en ({nx}, {nz})"
            );
        }
    }
    // Les deux colonnes que la boîte tournée ne couvre plus : de l'air.
    let quitte = contenu(&st, sel, &mut i);
    for z in 0..3usize {
        for x in [0usize, 4] {
            assert_eq!(quitte[z * 5 + x], air, "({x}, {z}) a été quittée");
        }
    }

    faire(&mut m, Commande::Annuler);
    assert_eq!(contenu(&st, sel, &mut i), avant, "le départ revient");
    assert_eq!(
        contenu(&st, arrivee, &mut i),
        avant_arrivee,
        "l'arrivée revient telle qu'elle était"
    );
}

/// **Retourner se nomme comme un retournement** — l'historique dit le geste
/// et l'axe —, et un miroir garde la boîte : il n'y a rien à quitter.
#[test]
fn retourner_se_journalise_sous_son_axe() {
    use tf_blocks::Transfo;
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let sel = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(4, -48, 2));
    let r = faire(
        &mut m,
        une_case(BlockPos::new(0, -48, 0), "minecraft:gold_block"),
    );
    assert!(!r.echoue(), "{}", r.texte());
    let avant = contenu(&st, sel, &mut i);
    let r = faire(
        &mut m,
        Commande::Pivoter {
            transfo: Transfo::MiroirX,
            sel,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Retourner · miroir est-ouest");
    let apres = contenu(&st, sel, &mut i);
    for z in 0..3usize {
        for x in 0..5usize {
            assert_eq!(apres[z * 5 + (4 - x)], avant[z * 5 + x], "({x}, {z})");
        }
    }
}

/// **Dupliquer pose une copie à côté, en UNE entrée** sous son nom — la
/// source ne bouge pas —, et une FORME ne copie qu'elle : à l'arrivée, ce
/// qui est hors de la forme reste ce qu'il était.
#[test]
fn dupliquer_pose_une_copie_a_cote_en_une_entree() {
    let (mut m, carnet, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let sel = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(3, -48, 3));
    let arrivee = BBox::new(BlockPos::new(4, -48, 0), BlockPos::new(7, -48, 3));
    let r = faire(
        &mut m,
        une_case(BlockPos::new(1, -48, 2), "minecraft:gold_block"),
    );
    assert!(!r.echoue(), "{}", r.texte());
    let avant = contenu(&st, sel, &mut i);
    let avant_arrivee = contenu(&st, arrivee, &mut i);
    assert_ne!(avant, avant_arrivee, "il faut voir la copie arriver");

    let r = faire(
        &mut m,
        Commande::Dupliquer {
            decalage: [4, 0, 0],
            sel,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Dupliquer la sélection");
    assert!(
        carnet
            .lignes()
            .contains(&"commencer Dupliquer la sélection".to_string()),
        "{:?}",
        carnet.lignes()
    );
    assert_eq!(contenu(&st, arrivee, &mut i), avant, "la copie est arrivée");
    assert_eq!(contenu(&st, sel, &mut i), avant, "la source n'a pas bougé");
    assert_eq!(m.historique().entrees.len(), 2);

    faire(&mut m, Commande::Annuler);
    assert_eq!(contenu(&st, arrivee, &mut i), avant_arrivee);

    // La diagonale seule.
    let diagonale: tf_ops::Ensemble = (0..4).map(|k| BlockPos::new(k, -48, k)).collect();
    let r = faire(
        &mut m,
        Commande::Dupliquer {
            decalage: [4, 0, 0],
            sel,
            forme: Forme::cases(diagonale),
            compter: false,
            seed: 0,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    let la_bas = contenu(&st, arrivee, &mut i);
    for z in 0..4usize {
        for x in 0..4usize {
            let k = z * 4 + x;
            let attendu = if x == z { avant[k] } else { avant_arrivee[k] };
            assert_eq!(la_bas[k], attendu, "({x}, {z})");
        }
    }
}

/// **Un geste en symétrie est UNE entrée de journal**, nommée par son geste et
/// son nombre d'images ; chaque image tombe sur la case que la symétrie
/// désigne — croisé à `Symetrie::case`, pas recopié — et rien d'autre ne
/// bouge ; un seul Ctrl+Z les défait toutes, un Ctrl+Y les refait toutes.
#[test]
fn un_geste_en_symetrie_est_une_seule_entree() {
    use tf_app::etat::{Etat, Outil};
    use tf_app::gestes::{GenreDeForme, Pivot, ReglageSymetrie};
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let or = i.intern("minecraft:gold_block");
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Forme);
    e.reglage_forme.genre = GenreDeForme::Cube;
    e.reglage_forme.taille = [3, 3, 3];
    e.reglage_forme.pivot = Pivot::Centree;
    e.bloc_tirage = "minecraft:gold_block".into();
    e.vise.case = Some(BlockPos::new(20, -50, 8));
    e.vise.pose = Some(BlockPos::new(20, -49, 8));
    e.vise.sur_le_plan = false;
    // Le nœud au milieu du bloc (12, ·, 15), deux miroirs : quatre cubes
    // distincts, tous dans la région.
    assert!(e.regler_symetrie(ReglageSymetrie {
        centre: Some([25, -100, 31]),
        active: true,
        miroir_x: true,
        miroir_z: true,
        ordre: 1,
    }));
    let s = e.symetrie.symetrie().unwrap().unwrap();
    let (cube, _) = e.placement_de_forme(false).expect("un cube");
    let zone = BBox::new(BlockPos::new(0, -53, 0), BlockPos::new(31, -46, 31));
    let avant = contenu(&st, zone, &mut i);
    let mut cases = std::collections::BTreeSet::new();
    for &im in s.images() {
        for y in cube.min.y..=cube.max.y {
            for z in cube.min.z..=cube.max.z {
                for x in cube.min.x..=cube.max.x {
                    cases.insert(s.case(im, BlockPos::new(x, y, z)));
                }
            }
        }
    }
    assert_eq!(
        cases.len(),
        4 * 27,
        "quatre cubes qui ne se chevauchent pas"
    );

    let c = e.poser_forme(false).expect("un cube");
    let r = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Poser un cube · symétrie ×4");
    let apres = contenu(&st, zone, &mut i);
    let (sx, sz) = (32usize, 32usize);
    for k in 0..apres.len() {
        let q = BlockPos::new(
            (k % sx) as i32,
            zone.min.y + (k / (sx * sz)) as i32,
            ((k / sx) % sz) as i32,
        );
        let attendu = if cases.contains(&q) { or } else { avant[k] };
        assert_eq!(apres[k], attendu, "{q:?}");
    }
    let h = m.historique();
    let labels: Vec<_> = h.entrees.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["Poser un cube · symétrie ×4"], "UNE entrée");
    faire(&mut m, Commande::Annuler);
    assert_eq!(
        contenu(&st, zone, &mut i),
        avant,
        "un Ctrl+Z défait les quatre"
    );
    faire(&mut m, Commande::Refaire);
    assert_eq!(contenu(&st, zone, &mut i), apres, "un Ctrl+Y les refait");
}

/// **Un bloc posé en symétrie l'est sur chaque image** — le chemin des
/// commandes `Appliquer` (poser, casser, extruder, peindre), qui n'est pas
/// celui des gestes tracés : un bras du fil qui l'exécuterait une seule fois
/// poserait UN bloc sous un libellé « ×4 ». Les quatre cases sont celles de
/// `Symetrie::case`, et rien d'autre ne change.
#[test]
fn un_bloc_pose_en_symetrie_l_est_sur_chaque_image() {
    use tf_app::etat::{Etat, Outil};
    use tf_app::gestes::ReglageSymetrie;
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let or = i.intern("minecraft:gold_block");
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::Poser);
    e.bloc_tirage = "minecraft:gold_block".into();
    e.vise.case = Some(BlockPos::new(20, -50, 8));
    e.vise.pose = Some(BlockPos::new(20, -49, 8));
    e.vise.sur_le_plan = false;
    assert!(e.regler_symetrie(ReglageSymetrie {
        centre: Some([25, -100, 31]),
        active: true,
        miroir_x: true,
        miroir_z: true,
        ordre: 1,
    }));
    let s = e.symetrie.symetrie().unwrap().unwrap();
    let c = e.poser_un_bloc().expect("un bloc à poser");
    assert!(
        matches!(&c, Commande::Symetrique { commande, .. }
            if matches!(**commande, Commande::Appliquer { .. })),
        "{c:?}"
    );
    let cases: std::collections::BTreeSet<BlockPos> = s
        .images()
        .iter()
        .map(|&im| s.case(im, BlockPos::new(20, -49, 8)))
        .collect();
    assert_eq!(cases.len(), 4, "quatre cases distinctes");
    let zone = BBox::new(BlockPos::new(0, -53, 0), BlockPos::new(31, -46, 31));
    let avant = contenu(&st, zone, &mut i);
    let r = faire(&mut m, c);
    let Reponse::Fait { op, .. } = &r else {
        panic!("{r:?}")
    };
    assert!(op.ends_with(" · symétrie ×4"), "{op}");
    let apres = contenu(&st, zone, &mut i);
    for k in 0..apres.len() {
        let q = BlockPos::new(
            (k % 32) as i32,
            zone.min.y + (k / (32 * 32)) as i32,
            ((k / 32) % 32) as i32,
        );
        let attendu = if cases.contains(&q) { or } else { avant[k] };
        assert_eq!(apres[k], attendu, "{q:?}");
    }
    assert_eq!(m.historique().entrees.len(), 1, "UNE entrée");
}

/// **La fiche d'un élément et le moteur ne se contredisent pas.** Pour chaque
/// champ qu'on peut taper, la fiche ne dit « refusé » que si le moteur
/// refuse — avec SA phrase quand c'est sa règle —, et ce qu'elle laisse
/// partir, le moteur le fait, à travers le fil. Le seul refus qu'elle ne
/// peut pas voir est celui du TERRAIN : elle n'a pas le monde, et c'est
/// écrit ici plutôt que découvert.
#[test]
fn la_fiche_de_l_element_et_le_moteur_ne_se_contredisent_pas() {
    use tf_app::etat::{Etat, EtatDeLElement};
    use tf_ops::elements::{
        Choix, Gabarit, GabaritDalle, GabaritOuverture, GenreOuverture, Implantation,
    };
    let (mut m, _st) = moteur_et_copie();
    let monde = tf_world::coords::Height::MODERNE;
    let porte = |hauteur: u32| {
        Gabarit::Ouverture(GabaritOuverture {
            genre: GenreOuverture::Porte,
            remplissage: Some("minecraft:oak_door".into()),
            relier: false,
            largeur: 1,
            hauteur,
            allege: 0,
        })
    };
    let mur_en = |x: i32, base: i32| Implantation::Mur {
        points: vec![[x, 0], [x + 8, 0]],
        ferme: false,
        base,
    };
    let poser = |m: &mut Moteur, nom: &str, gabarit: Gabarit, implantation: Implantation| {
        let r = faire(
            m,
            Commande::Element(ActionElement::Tracer {
                choix: Choix::Nouveau {
                    nom: nom.into(),
                    gabarit,
                },
                implantation,
                monde,
            }),
        );
        assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
        m.elements().doc.elements.last().unwrap().id
    };
    let mur = poser(&mut m, "Colombage", colombage("oak_planks"), mur_en(0, -40));
    let la_porte = poser(
        &mut m,
        "Porte",
        porte(2),
        Implantation::Ouverture {
            hote: mur,
            segment: 0,
            debut: 3,
            retourne: false,
            miroir: false,
        },
    );
    let dalle = poser(
        &mut m,
        "Plancher",
        Gabarit::Dalle(GabaritDalle {
            remplissage: "oak_planks".into(),
            bordure: None,
            epaisseur: 1,
        }),
        Implantation::Dalle {
            points: vec![[0, 4], [4, 4], [4, 8], [0, 8]],
            haut: -41,
        },
    );
    let r = faire(
        &mut m,
        Commande::Element(ActionElement::CreerType {
            nom: "Grande porte".into(),
            gabarit: porte(5),
        }),
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    let doc = m.elements().doc;
    let type_de = |id: u64| doc.element(id).unwrap().type_id;
    let grande = doc.types.last().unwrap().id;
    let dans = |debut: u32, retourne: bool, hote: u64| Implantation::Ouverture {
        hote,
        segment: 0,
        debut,
        retourne,
        miroir: false,
    };
    // (élément, type, implantation, la fiche doit-elle refuser ?)
    let candidats = [
        (mur, type_de(mur), mur_en(0, -38), false),
        (mur, type_de(mur), mur_en(2, -40), false),
        (mur, type_de(mur), mur_en(0, 400), true),
        (mur, type_de(dalle), mur_en(0, -40), true),
        (mur, 999, mur_en(0, -40), true),
        (
            mur,
            type_de(mur),
            Implantation::Mur {
                points: vec![],
                ferme: false,
                base: -40,
            },
            true,
        ),
        (la_porte, type_de(la_porte), dans(7, false, mur), false),
        (la_porte, type_de(la_porte), dans(8, false, mur), true),
        (la_porte, type_de(la_porte), dans(0, false, mur), true),
        (la_porte, type_de(la_porte), dans(3, true, mur), false),
        (la_porte, grande, dans(3, false, mur), true),
        (la_porte, type_de(la_porte), dans(3, false, dalle), true),
        (
            dalle,
            type_de(dalle),
            Implantation::Dalle {
                points: vec![[0, 4], [6, 4], [6, 8], [0, 8]],
                haut: -39,
            },
            false,
        ),
        (dalle, type_de(mur), mur_en(0, -40), true),
    ];
    for (i, (id, type_id, implantation, refuse)) in candidats.into_iter().enumerate() {
        let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
        e.suivre_elements(m.elements());
        assert!(e.choisir_element(id), "[{i}] {}", e.message);
        let ch = e.element_choisi.as_mut().unwrap();
        ch.type_id = type_id;
        ch.implantation = implantation.clone();
        let verdict = e.etat_de_l_element().unwrap();
        let envoye = e.demande_modifier_element();
        let r = faire(
            &mut m,
            Commande::Element(ActionElement::Modifier {
                id,
                type_id,
                implantation,
            }),
        );
        match verdict {
            EtatDeLElement::Refus(phrase) => {
                assert!(refuse, "[{i}] la fiche refuse à tort : {phrase}");
                assert!(envoye.is_none(), "[{i}] un refus n'envoie rien");
                assert!(r.echoue(), "[{i}] la fiche refuse, le moteur fait : {r:?}");
                if !phrase.contains("bornes du monde") {
                    assert!(
                        r.texte().contains(&phrase),
                        "[{i}] {phrase} / {}",
                        r.texte()
                    );
                }
            }
            EtatDeLElement::Modifie => {
                assert!(
                    !refuse,
                    "[{i}] la fiche laisse partir ce qu'il faut refuser"
                );
                assert!(envoye.is_some());
                assert!(matches!(r, Reponse::Fait { .. }), "[{i}] {}", r.texte());
                let r = faire(&mut m, Commande::Annuler);
                assert!(matches!(r, Reponse::Defait { .. }), "[{i}] {r:?}");
            }
            EtatDeLElement::AJour => panic!("[{i}] chaque candidat change quelque chose"),
        }
    }

    // Le terrain : la fiche laisse partir, le moteur refuse — rien d'écrit.
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.suivre_elements(m.elements());
    e.choisir_element(mur);
    e.decaler_element([600, 0]);
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::Modifie));
    let r = faire(&mut m, e.demande_modifier_element().unwrap());
    assert!(
        r.echoue() && r.texte().contains("jamais générés"),
        "{}",
        r.texte()
    );
}

// ── le pot de peinture ──────────────────────────────────────────────────────

/// Pose `bloc` dans la boîte, par le fil.
fn poser_par_le_fil(m: &mut Moteur, b: BBox, bloc: &str) {
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte(bloc));
    let r = faire(
        m,
        Commande::Appliquer {
            op: "poser",
            params,
            sel: b,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    assert!(!r.echoue(), "{}", r.texte());
}

/// **Le pot passe par le fil sous le nom de son GESTE** — de l'ÉTAT au
/// monde, sans recomposer la commande : la salle murée prend le verre et
/// RIEN d'autre, le compte rendu dit sa région, un Ctrl+Z la vide ; en
/// bassin, l'eau dit jusqu'où elle est montée. Percée d'un couloir qui file
/// hors de la portée, elle revient en FUITE — la case et le côté avec, que
/// l'état marque —, rien n'est écrit ni journalisé ; « rogner » remplit
/// jusqu'au bord de la portée.
#[test]
fn le_pot_remplit_une_salle_par_le_fil_et_une_fuite_revient_marquee() {
    use tf_app::etat::{Etat, Outil};
    use tf_ops::remplissage::{Bord, Etendue, Sortie};
    use tf_world::selection::Direction;
    let (mut m, _, st) = en_seance();
    let mut i = tf_anvil::Interner::new();
    let b = |a: [i32; 3], c: [i32; 3]| {
        BBox::new(
            BlockPos::new(a[0], a[1], a[2]),
            BlockPos::new(c[0], c[1], c[2]),
        )
    };
    let autour = b([36, 6, 36], [50, 18, 50]);
    let salle = b([40, 10, 40], [45, 14, 46]);
    poser_par_le_fil(&mut m, autour, "minecraft:stone");
    poser_par_le_fil(&mut m, salle, "minecraft:air");
    let verre = i.intern("minecraft:glass");

    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = tf_render::controles::Mode::Conception;
    e.choisir_outil(Outil::PotDePeinture);
    e.bloc_tirage = "minecraft:glass".into();
    e.reglage_remplissage.portee = 8;
    // Le plancher de la salle, visé d'au-dessus.
    e.vise.case = Some(BlockPos::new(42, 9, 43));
    e.vise.pose = Some(BlockPos::new(42, 10, 43));
    e.vise.sur_le_plan = false;

    let avant = contenu(&st, autour, &mut i);
    let dans_la_salle = |k: usize| {
        let (x, z, y) = (k % 15, (k / 15) % 15, k / 225);
        salle.contains(BlockPos::new(36 + x as i32, 6 + y as i32, 36 + z as i32))
    };
    let c = e.remplir_ici(false).expect("un remplissage");
    let r = faire(&mut m, c);
    let Reponse::Fait { op, resume, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Pot de peinture · volume");
    let n = salle.volume();
    assert!(
        resume.contains(&format!("région de {n} case(s)")),
        "{resume}"
    );
    assert!(!resume.contains("l'eau"), "{resume}");
    let rempli = contenu(&st, autour, &mut i);
    for k in 0..rempli.len() {
        let attendu = if dans_la_salle(k) { verre } else { avant[k] };
        assert_eq!(rempli[k], attendu, "case {k}");
    }
    e.suivre_fuite(&r);
    assert_eq!(e.fuite, None);
    let h = m.historique();
    assert_eq!(h.entrees.last().unwrap().label, "Pot de peinture · volume");
    faire(&mut m, Commande::Annuler);
    assert_eq!(
        contenu(&st, autour, &mut i),
        avant,
        "un Ctrl+Z vide la salle"
    );

    // En bassin, l'eau monte jusqu'au plafond de la salle fermée.
    e.reglage_remplissage.etendue = Etendue::Bassin;
    let r = faire(&mut m, e.remplir_ici(false).unwrap());
    let Reponse::Fait { op, resume, .. } = &r else {
        panic!("{r:?}")
    };
    assert_eq!(op, "Pot de peinture · bassin");
    assert!(
        resume.contains(&format!("région de {n} case(s), l'eau jusqu'en y = 14")),
        "{resume}"
    );
    faire(&mut m, Commande::Annuler);
    e.reglage_remplissage.etendue = Etendue::Volume;

    // Percée d'un couloir qui file à l'est, au-delà de la portée (x ≤ 50).
    poser_par_le_fil(&mut m, b([46, 11, 43], [60, 12, 43]), "minecraft:air");
    let avant = contenu(&st, autour, &mut i);
    let entrees = m.historique().entrees.len();
    let r = faire(&mut m, e.remplir_ici(false).unwrap());
    let Reponse::Fuite {
        texte,
        case,
        sortie,
    } = &r
    else {
        panic!("{r:?}")
    };
    assert_eq!((case.x, case.z, *sortie), (51, 43, Direction::PlusX));
    assert!((11..=12).contains(&case.y), "{case:?}");
    assert!(r.echoue());
    assert!(
        texte.starts_with("pot de peinture · volume : la région n'est pas fermée"),
        "{texte}"
    );
    assert!(
        texte.contains(&format!(
            "sort de la portée par l'est, en (51, {}, 43), marquée en rouge",
            case.y
        )),
        "{texte}"
    );
    // C'est `texte()` que la coque recopie dans la barre d'état : la phrase
    // doit y arriver telle quelle, pas seulement voyager dans la réponse.
    assert_eq!(r.texte(), *texte);
    assert_eq!(contenu(&st, autour, &mut i), avant, "rien n'a été écrit");
    assert_eq!(m.historique().entrees.len(), entrees, "ni journalisé");
    e.suivre_fuite(&r);
    assert_eq!(
        e.fuite,
        Some(Sortie {
            case: *case,
            direction: Direction::PlusX
        })
    );

    // « Rogner » : le bord de la portée fait mur — la salle, et le couloir
    // jusqu'à lui.
    e.reglage_remplissage.bord = Bord::Rogner;
    let c = e.remplir_ici(false).unwrap();
    assert_eq!(e.fuite, None, "un autre remplissage part");
    let r = faire(&mut m, c);
    let Reponse::Fait { resume, .. } = &r else {
        panic!("{r:?}")
    };
    let couloir = b([46, 11, 43], [50, 12, 43]).volume();
    assert!(
        resume.contains(&format!("région de {} case(s)", n + couloir)),
        "{resume}"
    );
}

/// **Une fuite d'une opération APPLIQUÉE garde la phrase du moteur** — c'est
/// une sélection DESSINÉE, et « la portée » n'y voudrait rien dire —, mais
/// voyage quand même avec sa case, pour être marquée.
#[test]
fn une_fuite_appliquee_garde_la_phrase_du_moteur() {
    use tf_world::selection::Direction;
    let (mut m, _, _) = en_seance();
    let b = |a: [i32; 3], c: [i32; 3]| {
        BBox::new(
            BlockPos::new(a[0], a[1], a[2]),
            BlockPos::new(c[0], c[1], c[2]),
        )
    };
    poser_par_le_fil(&mut m, b([36, 6, 36], [50, 18, 50]), "minecraft:stone");
    poser_par_le_fil(&mut m, b([40, 10, 40], [45, 14, 46]), "minecraft:air");
    poser_par_le_fil(&mut m, b([46, 11, 43], [60, 12, 43]), "minecraft:air");
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:glass"));
    params.poser("depart", Valeur::Vecteur([42, 11, 42]));
    params.poser("bord", Valeur::texte("refuser"));
    let r = faire(
        &mut m,
        Commande::Appliquer {
            op: "remplissage",
            params,
            sel: b([36, 6, 36], [50, 18, 50]),
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    let Reponse::Fuite {
        texte,
        case,
        sortie,
    } = &r
    else {
        panic!("{r:?}")
    };
    assert_eq!((case.x, *sortie), (51, Direction::PlusX));
    assert!(
        texte.starts_with("« Remplir par diffusion » : la région n'est pas fermée — elle sort de la sélection par l'est"),
        "{texte}"
    );
}

// ── le tampon ───────────────────────────────────────────────────────────────

/// Range `sel` dans un plan, par le fil — tel que la bibliothèque en garde.
fn plan_de(m: &mut Moteur, sel: BBox, chemin: &std::path::Path, format: tf_formats::Format) {
    let r = faire(
        m,
        Commande::Exporter {
            sel,
            forme: Forme::Boite,
            format,
            chemin: chemin.to_path_buf(),
            meta: meta(),
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    assert!(chemin.exists(), "{r:?}");
}

/// **Le fil lit les plans du tampon et dit ceux qui ne se lisent pas** : la
/// taille de chacun, dans l'ordre demandé, au format reconnu par son
/// CONTENU ; un fichier qui n'est pas un plan et un fichier absent sont
/// nommés. Le monde, le journal et la séance n'en savent rien.
#[test]
fn le_tampon_lit_ses_plans_et_nomme_ceux_qui_ne_se_lisent_pas() {
    let (mut m, t, _) = en_seance();
    let d = dossier_neuf("tampon-lire");
    let (arbre, rocher) = (d.join("arbre.schem"), d.join("rocher.litematic"));
    plan_de(
        &mut m,
        BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(4, -46, 2)),
        &arbre,
        tf_formats::Format::SpongeV3,
    );
    plan_de(
        &mut m,
        BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(1, -47, 1)),
        &rocher,
        tf_formats::Format::Litematic,
    );
    let faux = d.join("faux.schem");
    std::fs::write(&faux, b"pas un plan").unwrap();
    let absent = d.join("absent.schem");

    let r = faire(
        &mut m,
        Commande::ChargerPlans {
            chemins: vec![arbre.clone(), rocher.clone(), faux.clone(), absent.clone()],
        },
    );
    let Reponse::Plans(lus) = &r else {
        panic!("{r:?}")
    };
    assert_eq!(
        lus[..2],
        [(arbre.clone(), Ok([5, 3, 3])), (rocher, Ok([2, 2, 2]))]
    );
    assert_eq!(lus[2].0, faux);
    assert_eq!(lus[3].0, absent);
    let mauvais: Vec<&String> = lus[2..]
        .iter()
        .map(|(_, t)| t.as_ref().unwrap_err())
        .collect();
    assert!(
        mauvais[0].starts_with("« faux.schem » : "),
        "{}",
        mauvais[0]
    );
    assert!(
        mauvais[1].starts_with("« absent.schem » : "),
        "{}",
        mauvais[1]
    );
    assert!(r.echoue());
    assert_eq!(r.texte(), format!("{} · {}", mauvais[0], mauvais[1]));

    let r = faire(
        &mut m,
        Commande::ChargerPlans {
            chemins: vec![arbre.clone()],
        },
    );
    assert_eq!(r, Reponse::Plans(vec![(arbre, Ok([5, 3, 3]))]));
    assert!(!r.echoue());
    assert_eq!(r.texte(), "tampon : 1 plan(s) prêt(s)");
    assert!(m.historique().entrees.is_empty(), "lire n'écrit rien");
    m.arreter();
    assert!(
        !t.lignes().iter().any(|l| l.starts_with("commencer")),
        "{:?}",
        t.lignes()
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// **Un plan tamponné se pose CONTRE la face visée, centré sur elle** — la
/// boîte de `tampon::boite`, calculée par le fil sur ce qu'il pose — porte
/// ce que le plan porte, s'inscrit à l'historique sous son nom, et un seul
/// Ctrl+Z rend ce qu'il y avait.
#[test]
fn un_plan_tamponne_se_pose_contre_la_face_et_s_annule_d_un_coup() {
    use tf_world::selection::Direction;
    let (mut m, t, st) = en_seance();
    let d = dossier_neuf("tampon-poser");
    let arbre = d.join("arbre.schem");
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(4, -46, 2));
    plan_de(&mut m, source, &arbre, tf_formats::Format::SpongeV3);
    let pose = BlockPos::new(100, -50, 100);
    for (face, transfo) in [
        (Direction::PlusY, None),
        (Direction::MoinsX, Some(tf_blocks::Transfo::Rot90)),
    ] {
        let taille = tf_app::tampon::taille_orientee([5, 3, 3], transfo);
        let arrivee = tf_app::tampon::boite(pose, face, taille).unwrap();
        let mut i = tf_anvil::Interner::new();
        let avant = contenu(&st, arrivee, &mut i);
        // Le plan n'a pas été demandé : le fil le lit à la pose.
        let r = faire(
            &mut m,
            Commande::Tamponner {
                plan: Some(arbre.clone()),
                pose,
                face,
                transfo,
                avec_air: true,
            },
        );
        let Reponse::Fait {
            op, bornes, zones, ..
        } = &r
        else {
            panic!("{r:?}")
        };
        assert_eq!(op, "Tamponner « arbre.schem »");
        let b = bornes.expect("des bornes");
        assert!(
            arrivee.contains(b.min) && arrivee.contains(b.max),
            "{b:?} hors de {arrivee:?}"
        );
        assert!(!zones.is_empty(), "de quoi remailler");
        let attendu =
            tf_ops::edition::copier(st.as_ref(), &SURFACE, Folder::Region, &source, &mut i)
                .unwrap();
        let attendu = match transfo {
            Some(t) => attendu.transformer(t, &mut i, &|_, _| None).presse.blocs,
            None => attendu.blocs,
        };
        assert_eq!(
            contenu(&st, arrivee, &mut i),
            attendu,
            "{face:?} : ce que le plan porte"
        );
        let h = m.historique();
        assert_eq!(h.entrees.last().unwrap().label, "Tamponner « arbre.schem »");
        let r = faire(&mut m, Commande::Annuler);
        assert!(matches!(r, Reponse::Defait { .. }), "{r:?}");
        assert_eq!(contenu(&st, arrivee, &mut i), avant, "{face:?} : un Ctrl+Z");
    }
    m.arreter();
    assert!(
        t.lignes()
            .contains(&"commencer Tamponner « arbre.schem »".to_string()),
        "{:?}",
        t.lignes()
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// **Le repère de l'aperçu dit où les cases ARRIVENT** — croisé à ce que le
/// fil pose, orientation par orientation : trois blocs marquent le coin
/// nord-ouest, le bout nord-est et la deuxième rangée du presse-papiers, et
/// chacun doit tomber sous le point du repère qui le désigne. La séance
/// note chaque pose sous le nom de ce qu'elle tamponne.
#[test]
fn le_repere_du_tampon_tombe_sur_ce_que_le_fil_pose() {
    use tf_world::selection::Direction;
    let (mut m, t, st) = en_seance();
    let source = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(3, -48, 2));
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:stone"));
    let r = faire(
        &mut m,
        Commande::Appliquer {
            op: "poser",
            params,
            sel: source,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    for (p, bloc) in [
        (BlockPos::new(0, -48, 0), "minecraft:gold_block"),
        (BlockPos::new(3, -48, 0), "minecraft:diamond_block"),
        (BlockPos::new(0, -48, 1), "minecraft:emerald_block"),
    ] {
        let r = faire(&mut m, une_case(p, bloc));
        assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    }
    let r = faire(
        &mut m,
        Commande::Copier {
            sel: source,
            forme: Forme::Boite,
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    for (k, transfo) in tf_app::etat::ORIENTATIONS.into_iter().enumerate() {
        let pose = BlockPos::new(40 + 10 * k as i32, -48, 40);
        let r = faire(
            &mut m,
            Commande::Tamponner {
                plan: None,
                pose,
                face: Direction::PlusY,
                transfo,
                avec_air: true,
            },
        );
        assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
        let b = tf_app::tampon::boite(
            pose,
            Direction::PlusY,
            tf_app::tampon::taille_orientee([4, 1, 3], transfo),
        )
        .unwrap();
        let [coin, long, court] = tf_app::tampon::repere(b, [4, 1, 3], transfo).unwrap();
        let sous = |q: [f32; 3]| BlockPos::new(q[0].floor() as i32, b.max.y, q[2].floor() as i32);
        let rangee = [
            coin[0] + 2.0 * (court[0] - coin[0]),
            0.0,
            coin[2] + 2.0 * (court[2] - coin[2]),
        ];
        assert_eq!(
            etat_en(&st, sous(coin)),
            "minecraft:gold_block",
            "{transfo:?}"
        );
        assert_eq!(
            etat_en(&st, sous(long)),
            "minecraft:diamond_block",
            "{transfo:?}"
        );
        assert_eq!(
            etat_en(&st, sous(rangee)),
            "minecraft:emerald_block",
            "{transfo:?}"
        );
    }
    m.arreter();
    let poses = t
        .lignes()
        .iter()
        .filter(|l| l.as_str() == "commencer Tamponner « la sélection »")
        .count();
    assert_eq!(poses, tf_app::etat::ORIENTATIONS.len(), "{:?}", t.lignes());
}

/// **Un plan changé sur le disque se relit** — un autre outil l'a réécrit,
/// le tampon pose le nouveau ; un plan qui ne se lisait pas se relit quand
/// il revient, et même quand il revient À L'IDENTIQUE de taille et de date :
/// c'est la lecture qui avait échoué, pas le fichier qui avait changé.
#[test]
fn un_plan_change_sur_le_disque_se_relit() {
    use tf_world::selection::Direction;
    let (mut m, st) = moteur_et_copie();
    let d = dossier_neuf("tampon-relire");
    std::fs::create_dir_all(&d).unwrap();
    let plan = d.join("plan.schem");
    let grand = BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(2, -46, 2));
    let petit = BBox::new(BlockPos::new(8, -48, 8), BlockPos::new(9, -47, 9));
    // Le petit plan porte de l'or : posé sous terre, il change quelque chose.
    let mut params = Params::new();
    params.poser("bloc", Valeur::texte("minecraft:gold_block"));
    let r = faire(
        &mut m,
        Commande::Appliquer {
            op: "poser",
            params,
            sel: petit,
            forme: Forme::Boite,
            compter: false,
            seed: 0,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    plan_de(&mut m, grand, &plan, tf_formats::Format::SpongeV3);
    let charger = |m: &mut Moteur| {
        faire(
            m,
            Commande::ChargerPlans {
                chemins: vec![plan.clone()],
            },
        )
    };
    assert_eq!(
        charger(&mut m),
        Reponse::Plans(vec![(plan.clone(), Ok([3, 3, 3]))])
    );

    // Un autre outil le remplace — en lui laissant la DATE d'avant, comme
    // une copie qui garde les dates (une archive extraite, `cp -p`) : la
    // taille suffit à voir qu'il a changé.
    let date_d_avant = std::fs::metadata(&plan).unwrap().modified().unwrap();
    let autre = d.join("autre.schem");
    plan_de(&mut m, petit, &autre, tf_formats::Format::SpongeV3);
    assert_ne!(
        std::fs::metadata(&autre).unwrap().len(),
        std::fs::metadata(&plan).unwrap().len(),
        "la fixture doit changer de taille"
    );
    std::fs::rename(&autre, &plan).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&plan)
        .unwrap()
        .set_modified(date_d_avant)
        .unwrap();
    let pose = BlockPos::new(60, -50, 60);
    let r = faire(
        &mut m,
        Commande::Tamponner {
            plan: Some(plan.clone()),
            pose,
            face: Direction::PlusY,
            transfo: None,
            avec_air: true,
        },
    );
    assert!(matches!(r, Reponse::Fait { .. }), "{r:?}");
    let mut i = tf_anvil::Interner::new();
    // Deux de large : la case de trop du côté bas.
    let arrivee = BBox::new(BlockPos::new(59, -50, 59), BlockPos::new(60, -49, 60));
    assert_eq!(
        contenu(&st, arrivee, &mut i),
        contenu(&st, petit, &mut i),
        "le nouveau"
    );
    assert_eq!(
        charger(&mut m),
        Reponse::Plans(vec![(plan.clone(), Ok([2, 2, 2]))])
    );

    // Illisible — une autre date, la même taille —, puis réparé sans
    // changer ni de taille ni de date.
    let bon = std::fs::read(&plan).unwrap();
    let date = std::fs::metadata(&plan).unwrap().modified().unwrap()
        + std::time::Duration::from_secs(3_600);
    let remettre = |octets: &[u8]| {
        std::fs::write(&plan, octets).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&plan)
            .unwrap()
            .set_modified(date)
            .unwrap();
    };
    remettre(&vec![0u8; bon.len()]);
    let r = charger(&mut m);
    let Reponse::Plans(lus) = &r else {
        panic!("{r:?}")
    };
    assert!(lus[0].1.is_err(), "{r:?}");
    remettre(&bon);
    assert_eq!(
        charger(&mut m),
        Reponse::Plans(vec![(plan.clone(), Ok([2, 2, 2]))])
    );

    // Retiré du disque : la pose le dit, le monde n'a pas bougé.
    std::fs::remove_file(&plan).unwrap();
    let avant = m.historique().entrees.len();
    let r = faire(
        &mut m,
        Commande::Tamponner {
            plan: Some(plan.clone()),
            pose,
            face: Direction::PlusY,
            transfo: None,
            avec_air: true,
        },
    );
    let Reponse::Echec(e) = &r else {
        panic!("{r:?}")
    };
    assert!(e.starts_with("« plan.schem » : "), "{e}");
    assert_eq!(m.historique().entrees.len(), avant);
    let _ = std::fs::remove_dir_all(&d);
}

/// **Ce que le tampon ne peut pas poser revient en échec, et n'écrit rien** :
/// un presse-papiers vide, une boîte qui sortirait des entiers. Et quand il
/// ne change rien, il dit POURQUOI : le monde portait déjà ce qu'il pose, ou
/// le terrain n'a jamais été généré.
#[test]
fn ce_que_le_tampon_ne_peut_pas_poser_revient_en_echec() {
    use tf_world::selection::Direction;
    let (mut m, _) = moteur_et_copie();
    let tamponner = |pose: BlockPos| Commande::Tamponner {
        plan: None,
        pose,
        face: Direction::PlusY,
        transfo: None,
        avec_air: false,
    };
    let r = faire(&mut m, tamponner(BlockPos::new(0, -48, 0)));
    assert_eq!(
        r,
        Reponse::Echec(
            "le presse-papiers est vide — importer un fichier ou copier la sélection".into()
        )
    );
    let r = faire(
        &mut m,
        Commande::Copier {
            sel: BBox::new(BlockPos::new(0, -48, 0), BlockPos::new(2, -46, 2)),
            forme: Forme::Boite,
        },
    );
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    let r = faire(&mut m, tamponner(BlockPos::new(0, i32::MAX - 1, 0)));
    assert_eq!(
        r,
        Reponse::Echec("Tamponner « la sélection » : ne tient pas ici".into())
    );
    // Sur lui-même : la boîte de la pose est celle d'où il vient.
    let r = faire(&mut m, tamponner(BlockPos::new(1, -48, 1)));
    assert_eq!(
        r.texte(),
        "Tamponner « la sélection » : le monde porte déjà ce qu'il pose — rien n'a changé"
    );
    // Loin de la seule région du monde.
    let r = faire(&mut m, tamponner(BlockPos::new(5_000, -48, 5_000)));
    assert_eq!(
        r.texte(),
        "Tamponner « la sélection » (aucun terrain généré sous l'extrait) — rien n'a changé"
    );
    assert!(m.historique().entrees.is_empty());
}

// ── la nomenclature ─────────────────────────────────────────────────────────

/// **La nomenclature passe par le fil, et n'écrit rien.** Ce que le fil rend
/// est le relevé que `recenser` donne sur la même copie de travail —
/// conversion en objets comprise —, sous le NUMÉRO de la demande ; la forme
/// de la sélection passe le fil avec elle. Le journal ne bouge pas, et le
/// carnet de séance n'en reçoit aucune ligne.
#[test]
fn la_nomenclature_passe_par_le_fil_sans_rien_ecrire() {
    use tf_app::moteur::{ARecenser, Releve};
    let (mut m, t, st) = en_seance();
    let s = sel();
    let mut cases = Vec::new();
    for (numero, forme) in [(7, Forme::Boite), (8, Forme::sphere([15, -40, 15], 6.0))] {
        let r = faire(
            &mut m,
            Commande::Recenser {
                numero,
                quoi: ARecenser::Selection {
                    sel: s,
                    forme: forme.clone(),
                },
            },
        );
        let Reponse::Nomenclature {
            numero: n,
            releve: Ok(releve),
        } = r
        else {
            panic!("une nomenclature, pas {r:?}")
        };
        assert_eq!(n, numero, "la réponse porte le numéro de sa demande");
        let direct = tf_ops::recensement::recenser(
            st.as_ref(),
            &SURFACE,
            &s,
            &forme,
            &mut tf_anvil::Interner::new(),
        )
        .unwrap();
        assert_eq!(*releve, Releve::depuis("la sélection".into(), direct, None));
        assert!(
            !releve.nomenclature.lignes.is_empty(),
            "le terrain a des objets"
        );
        cases.push(releve.recensement.cases());
    }
    assert_eq!(
        cases[0],
        u64::try_from(s.volume()).unwrap(),
        "la boîte entière"
    );
    assert!(cases[1] < cases[0], "la sphère, pas sa boîte : {cases:?}");
    assert!(m.historique().entrees.is_empty(), "rien au journal");
    m.arreter();
    let lignes = t.lignes();
    assert!(
        !lignes.iter().any(|l| l.starts_with("commencer")),
        "{lignes:?}"
    );
}

/// **La ligne d'état d'une nomenclature dit ce qu'elle compte** : d'où,
/// combien d'objets en combien de lignes, sur combien de cases — puis les
/// cases sans objet et les chunks jamais générés, seulement s'il y en a.
#[test]
fn la_ligne_d_etat_d_une_nomenclature_dit_ce_qu_elle_compte() {
    use tf_app::moteur::Releve;
    use tf_ops::recensement::Recensement;
    let texte = |etats: &[(&str, u64)], chunks_absents| {
        Releve::depuis(
            "la sélection".into(),
            Recensement {
                etats: etats.iter().map(|&(k, n)| (k.to_string(), n)).collect(),
                sections: [0; 3],
                chunks_absents,
            },
            None,
        )
        .texte()
    };
    // Sept pierres et deux dalles doubles : onze objets en deux lignes, sur
    // neuf cases — trois nombres distincts, qu'on ne peut pas intervertir
    // sans que ça se voie.
    let etats = [
        ("minecraft:stone", 7),
        ("minecraft:stone_slab|type=double,waterlogged=false", 2),
    ];
    assert_eq!(
        texte(&etats, 0),
        "nomenclature de la sélection : 11 objet(s) en 2 ligne(s), sur 9 case(s)"
    );
    let avec_du_feu = [("minecraft:stone", 7), ("minecraft:fire|age=0", 3)];
    assert_eq!(
        texte(&avec_du_feu, 4),
        "nomenclature de la sélection : 7 objet(s) en 1 ligne(s), sur 10 case(s) · \
         3 case(s) sans objet · 4 chunk(s) jamais générés, comptés comme de l'air"
    );
}

/// **Un relevé qui ne se lit pas revient SOUS SON NUMÉRO, et le dit.** Un
/// échec anonyme laisserait la demande pendante dans la coque — « relevé en
/// cours » pour toujours —, et de l'air compté à la place d'un chunk abîmé
/// donnerait une liste fausse.
#[test]
fn une_nomenclature_illisible_revient_sous_son_numero() {
    use tf_app::moteur::ARecenser;
    let mut octets = region(&Terrain::petite());
    // Le cinquième octet du chunk (0, 0) est sa compression : 99 n'en est
    // aucune.
    let secteur = u32::from_be_bytes([0, octets[0], octets[1], octets[2]]) as usize;
    octets[secteur * 4096 + 4] = 99;
    let src = MemorySource::new();
    src.put_region(SURFACE, Folder::Region, ZERO, octets);
    let st = Arc::new(Staging::new(src, MemorySource::new()));
    let mut m = Moteur::lancer(st, SURFACE, Journal::new(), None);
    let r = faire(
        &mut m,
        Commande::Recenser {
            numero: 4,
            quoi: ARecenser::Selection {
                sel: sel(),
                forme: Forme::Boite,
            },
        },
    );
    let Reponse::Nomenclature {
        numero: 4,
        releve: Err(e),
    } = &r
    else {
        panic!("une nomenclature ratée, sous son numéro, pas {r:?}")
    };
    assert!(e.starts_with("nomenclature : "), "{e}");
    assert!(
        e.len() > "nomenclature : ".len(),
        "et ce qui l'a empêchée : {e}"
    );
    assert!(r.echoue());
    assert!(m.vivant(), "une erreur rendue, pas une panique");
}

/// **La nomenclature du presse-papiers est celle de ce qu'on a copié** —
/// sous sa FORME : l'air que la boîte porte autour d'une sphère n'est pas
/// dans l'extrait, il n'est pas dans la liste. Elle porte la VERSION du
/// presse-papiers qu'elle a lue, pour qu'on sache quand elle ne le décrit
/// plus ; vide, il le dit.
#[test]
fn la_nomenclature_du_presse_papiers_est_celle_de_ce_qu_on_a_copie() {
    use tf_app::moteur::ARecenser;
    let (mut m, _) = moteur();
    let r = faire(
        &mut m,
        Commande::Recenser {
            numero: 1,
            quoi: ARecenser::PressePapiers,
        },
    );
    // Raté, il revient SOUS SON NUMÉRO : la coque attend cette réponse-là.
    let Reponse::Nomenclature {
        numero: 1,
        releve: Err(e),
    } = &r
    else {
        panic!("une nomenclature ratée, pas {r:?}")
    };
    assert!(e.contains("le presse-papiers est vide"), "{e}");
    assert!(r.echoue(), "ratée, elle échoue");
    assert_eq!(r.texte(), *e);

    let s = sel();
    let forme = Forme::sphere([15, -40, 15], 6.0);
    let r = faire(
        &mut m,
        Commande::Recenser {
            numero: 2,
            quoi: ARecenser::Selection {
                sel: s,
                forme: forme.clone(),
            },
        },
    );
    let Reponse::Nomenclature {
        releve: Ok(de_la_selection),
        ..
    } = r
    else {
        panic!("une nomenclature, pas {r:?}")
    };
    let r = faire(&mut m, Commande::Copier { sel: s, forme });
    assert!(matches!(r, Reponse::Note(_)), "{r:?}");
    let r = faire(
        &mut m,
        Commande::Recenser {
            numero: 3,
            quoi: ARecenser::PressePapiers,
        },
    );
    assert!(!r.echoue());
    let Reponse::Nomenclature {
        numero: 3,
        releve: Ok(releve),
    } = r
    else {
        panic!("une nomenclature, pas {r:?}")
    };
    assert_eq!(
        releve.recensement.etats, de_la_selection.recensement.etats,
        "les cases de la forme, ni plus ni moins"
    );
    assert_eq!(releve.nomenclature, de_la_selection.nomenclature);
    assert!(
        releve.recensement.cases() < u64::try_from(s.volume()).unwrap(),
        "l'air hors de la sphère ne compte pas"
    );
    assert_eq!(releve.presse, Some(m.presse_papiers().version));
    assert!(
        releve.source.starts_with("le presse-papiers « "),
        "{}",
        releve.source
    );
}
