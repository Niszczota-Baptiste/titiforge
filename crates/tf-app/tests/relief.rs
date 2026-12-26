//! **Les outils Relief et Pente, tels que l'état les DÉCIDE** — l'*Elevation*
//! et le *Slope* d'Axiom : les boutons et le trait, la boîte qu'il fait lire,
//! les deux points de la pente, « Appliquer à la sélection » et l'aperçu.
//! Ces tests n'ouvrent ni fenêtre ni monde — la visée est posée à la main,
//! comme la souris la poserait ; le trajet jusqu'au monde, à travers le fil,
//! est dans `tests/moteur.rs`.

use tf_app::etat::{Etat, Outil, Reaction, ReglageRelief};
use tf_app::gestes::{But, GesteRelief, Touche};
use tf_app::moteur::{Commande, Trace};
use tf_app::scene::apercu_de_la_pente;
use tf_ops::catalogue::{self, Params, Saisie, Valeur};
use tf_ops::{Ensemble, Forme};
use tf_render::controles::Mode;
use tf_world::coords::{BBox, BlockPos};

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn en_conception(o: Outil) -> Etat {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = Mode::Conception;
    e.choisir_outil(o);
    e
}

/// La souris sur un bloc BÂTI.
fn viser(e: &mut Etat, q: BlockPos) {
    e.vise.case = Some(q);
    e.vise.pose = Some(BlockPos { y: q.y + 1, ..q });
    e.vise.sur_le_plan = false;
}

/// La souris sur le PLAN de référence : rien de bâti dessous.
fn viser_le_plan(e: &mut Etat, q: BlockPos) {
    viser(e, q);
    e.vise.sur_le_plan = true;
}

/// Ce qu'un geste de relief envoie au fil.
struct Envoi {
    libelle: String,
    op: &'static str,
    params: Params,
    /// La boîte que le moteur LIT.
    sel: BBox,
    /// Les colonnes qui bougent.
    forme: Forme,
}

fn envoi_de(c: Commande) -> Envoi {
    match c {
        Commande::Geste {
            libelle,
            op,
            params,
            trace: Trace::Donnee { sel, forme },
            ..
        } => Envoi {
            libelle,
            op,
            params,
            sel,
            forme,
        },
        autre => panic!("pas un geste de relief : {autre:?}"),
    }
}

/// Trois cases en L : leur boîte en compte quatre. Le plus petit ensemble
/// qui ne soit PAS une boîte.
fn en_l() -> Ensemble {
    [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1)].into_iter().collect()
}

fn choisir_boite(e: &mut Etat, b: BBox) {
    e.selection.poser_coin1(b.min);
    e.selection.poser_coin2(b.max);
}

// ── le relief ───────────────────────────────────────────────────────────────

/// **Chaque bouton part par son geste** : gauche ÉLÈVE de la hauteur de la
/// fiche, droit ABAISSE d'autant, Ctrl + gauche APLANIT à la hauteur de la
/// case pressée. Le trait part en UNE commande au relâchement de SON
/// bouton : ses cases pour forme, la boîte de son geste pour lecture, et les
/// paramètres de SON opération — tous ceux qu'elle déclare, aucun autre.
#[test]
fn chaque_bouton_du_relief_part_par_son_geste() {
    for (ctrl, droit, attendu) in [
        (false, false, GesteRelief::Elever(5)),
        (false, true, GesteRelief::Elever(-5)),
        (true, false, GesteRelief::Aplanir(10)),
        // Ctrl ne change pas le sens du bouton droit.
        (true, true, GesteRelief::Elever(-5)),
    ] {
        let mut e = en_conception(Outil::Relief);
        e.pinceau.rayon = 1;
        e.relief.params.poser("hauteur", Valeur::Entier(5));
        viser(&mut e, p(0, 10, 0));
        assert!(
            e.commencer_relief(ctrl, droit),
            "{attendu:?} : {}",
            e.message
        );
        assert!(
            !e.commencer_relief(ctrl, droit),
            "un trait ne commence pas par-dessus un autre"
        );
        assert_eq!(e.trait_en_cours.as_ref().unwrap().but, But::Relief(attendu));
        if let GesteRelief::Aplanir(y) = attendu {
            assert_eq!(
                e.message,
                format!("aplanir à y = {y}"),
                "la hauteur pressée se dit"
            );
        }
        viser(&mut e, p(8, 12, 0));
        e.prolonger_trait();
        let n = e.trait_en_cours.as_ref().unwrap().trait_.cases().len();
        assert!(
            e.finir_trait(!droit).is_none(),
            "relâcher l'AUTRE bouton ne finit pas le trait"
        );
        let envoi = envoi_de(e.finir_trait(droit).expect("le trait part"));
        assert_eq!(envoi.op, attendu.op(), "{attendu:?}");
        assert_eq!(envoi.libelle, attendu.libelle());
        let Forme::Cases(c) = &envoi.forme else {
            panic!("{:?}", envoi.forme)
        };
        assert_eq!(c.len(), n, "tout le trait, en une fois");
        assert_eq!(
            envoi.sel,
            attendu.boite(c.bornes().unwrap(), e.hauteur_du_monde()),
            "{attendu:?} : la boîte de son geste"
        );

        let d = catalogue::descripteur(attendu.op()).unwrap();
        assert_eq!(envoi.params.len(), d.params.len(), "{attendu:?}");
        for (nom, _) in envoi.params.iter() {
            assert!(
                d.params.iter().any(|x| x.nom == nom),
                "« {nom} » n'est pas un paramètre de {}",
                attendu.op()
            );
        }
        match attendu {
            GesteRelief::Elever(h) => {
                assert_eq!(envoi.params.get("hauteur"), Some(&Valeur::Entier(h.into())))
            }
            GesteRelief::Aplanir(y) => {
                assert_eq!(envoi.params.get("niveau"), Some(&Valeur::Entier(y.into())));
                assert_eq!(
                    e.relief.niveau(),
                    y,
                    "la hauteur pressée reste dans la fiche, pour la sélection"
                );
            }
            GesteRelief::Pente { .. } => unreachable!(),
        }
        // Ce qui part se construit : le moteur le lit comme la fiche l'a réglé.
        let mut i = tf_anvil::Interner::new();
        assert!(
            catalogue::construire(envoi.op, &envoi.params, &mut i).is_ok(),
            "{attendu:?}"
        );
    }
}

/// **Une hauteur nulle ne commence rien** — un trait qui ne bouge rien se lit
/// « l'outil ne marche pas » —, et le dit. Aplanir ne la lit pas.
#[test]
fn une_hauteur_nulle_ne_commence_rien() {
    let mut e = en_conception(Outil::Relief);
    e.relief.params.poser("hauteur", Valeur::Entier(0));
    viser(&mut e, p(0, 10, 0));
    for droit in [false, true] {
        assert!(!e.commencer_relief(false, droit));
        assert!(e.trait_en_cours.is_none());
        assert!(e.message.contains("hauteur de 0"), "{}", e.message);
    }
    choisir_boite(&mut e, BBox::new(p(0, 0, 0), p(4, 12, 4)));
    assert!(e.demande_relief(GesteRelief::Elever(0)).is_none());
    assert!(e.message.contains("hauteur de 0"), "{}", e.message);
    assert!(
        e.commencer_relief(true, false),
        "aplanir ne lit pas la hauteur"
    );
}

/// **Le relief travaille le TERRAIN** : sur le plan de référence il n'y a
/// rien à monter, et aucun bouton n'y commence — Ctrl + gauche n'y règle pas
/// non plus le niveau de la fiche. Un trait commencé sur le terrain se
/// SUSPEND au-dessus du plan, comme la peinture.
#[test]
fn le_relief_travaille_le_terrain_jamais_le_plan() {
    let mut e = en_conception(Outil::Relief);
    e.pinceau.rayon = 0;
    viser_le_plan(&mut e, p(16, 63, 0));
    let niveau = e.relief.niveau();
    for (ctrl, droit) in [(false, false), (false, true), (true, false)] {
        assert!(!e.commencer_relief(ctrl, droit));
        assert!(
            e.message.contains("le relief travaille le terrain"),
            "{}",
            e.message
        );
    }
    assert_eq!(
        e.relief.niveau(),
        niveau,
        "un aplanissement refusé ne touche pas à la fiche"
    );
    // Dans le ciel, rien ne commence non plus — et rien ne se règle.
    e.vise = Default::default();
    for (ctrl, droit) in [(false, false), (false, true), (true, false)] {
        assert!(!e.commencer_relief(ctrl, droit));
        assert!(e.trait_en_cours.is_none());
    }
    assert_eq!(e.relief.niveau(), niveau);

    viser(&mut e, p(0, 10, 0));
    assert!(e.commencer_relief(false, false));
    viser_le_plan(&mut e, p(30, 63, 0));
    e.prolonger_trait();
    let c = e.trait_en_cours.take().unwrap().trait_.fin();
    assert_eq!(c.len(), 1, "rien sur le plan");
}

/// **La fiche du relief part des DÉFAUTS des deux opérations** : chacun des
/// paramètres d'« elever » et d'« aplanir », et quand les deux en ont un du
/// même nom, celui d'« elever » — l'atténuation qui fond un coup de pinceau
/// en bosse plutôt qu'en marche.
#[test]
fn la_fiche_du_relief_part_des_defauts_des_deux_operations() {
    let r = ReglageRelief::default();
    let elever = catalogue::descripteur("elever").unwrap().defauts();
    let aplanir = catalogue::descripteur("aplanir").unwrap().defauts();
    assert_ne!(
        elever.get("attenuation"),
        aplanir.get("attenuation"),
        "sinon ce test ne départage rien"
    );
    for (nom, v) in aplanir.iter() {
        assert_eq!(
            r.params.get(nom),
            Some(elever.get(nom).unwrap_or(v)),
            "« {nom} »"
        );
    }
    for (nom, v) in elever.iter() {
        assert_eq!(r.params.get(nom), Some(v), "« {nom} »");
    }
    let mut noms: Vec<&str> = elever
        .iter()
        .chain(aplanir.iter())
        .map(|(n, _)| n)
        .collect();
    noms.sort_unstable();
    noms.dedup();
    assert_eq!(r.params.len(), noms.len(), "rien d'autre");
}

/// **La fiche se lit comme le MOTEUR la lira** : une hauteur posée hors des
/// bornes du descripteur — une ligne de commande, un réglage relu — est
/// serrée dessus, une absente prend son défaut ; d'un autre genre, elle vaut
/// 0. Un trait ne peut donc ni annoncer un geste que le moteur ramènerait à
/// un autre, ni déborder une addition de hauteurs.
#[test]
fn la_fiche_du_relief_se_lit_comme_le_moteur_la_lira() {
    let decl = |op: &str, nom: &str| catalogue::descripteur(op).unwrap().param(nom).unwrap();
    let bornes = |op: &str, nom: &str| match decl(op, nom).saisie {
        Saisie::Entier { min, max } => (min, max),
        autre => panic!("{autre:?}"),
    };
    let (hmin, hmax) = bornes("elever", "hauteur");
    let (nmin, nmax) = bornes("aplanir", "niveau");
    for b in [hmin, hmax, nmin, nmax] {
        assert!(i32::try_from(b).is_ok(), "{b} tient dans un i32");
    }

    let mut e = en_conception(Outil::Relief);
    e.relief.params.poser("hauteur", Valeur::Entier(i64::MAX));
    e.relief.params.poser("niveau", Valeur::Entier(i64::MIN));
    assert_eq!(e.relief.hauteur() as i64, hmax);
    assert_eq!(e.relief.niveau() as i64, nmin);
    e.relief.params.poser("hauteur", Valeur::Entier(i64::MIN));
    e.relief.params.poser("niveau", Valeur::Entier(i64::MAX));
    assert_eq!(e.relief.hauteur() as i64, hmin);
    assert_eq!(e.relief.niveau() as i64, nmax);
    // Le trait part avec la hauteur SERRÉE, sa boîte calculée sans déborder.
    e.relief
        .params
        .poser("hauteur", Valeur::Entier(2_000_000_000));
    viser(&mut e, p(0, 10, 0));
    assert!(e.commencer_relief(false, true), "{}", e.message);
    let envoi = envoi_de(e.finir_trait(true).unwrap());
    assert_eq!(envoi.params.get("hauteur"), Some(&Valeur::Entier(-hmax)));

    let mut r = ReglageRelief {
        params: Params::new(),
    };
    let defaut = |op: &str, nom: &str| match catalogue::descripteur(op).unwrap().defauts().get(nom)
    {
        Some(Valeur::Entier(n)) => *n,
        autre => panic!("{autre:?}"),
    };
    assert_eq!(r.hauteur() as i64, defaut("elever", "hauteur"));
    assert_eq!(r.niveau() as i64, defaut("aplanir", "niveau"));
    r.params.poser("hauteur", Valeur::texte("haut"));
    r.params.poser("niveau", Valeur::texte("bas"));
    assert_eq!(
        (r.hauteur(), r.niveau()),
        (0, 0),
        "d'un autre genre : rien ne bouge"
    );
}

/// **« Élever, abaisser, aplanir la sélection »** : le geste sur TOUTE la
/// sélection, sans pinceau, sous le nom de ce qu'il fait. C'est la sélection
/// ELLE-MÊME qui borne ce qui se lit — rien n'est élargi —, sa forme libre
/// part avec, et rien ne part sans elle.
#[test]
fn le_relief_s_applique_a_toute_la_selection() {
    let mut e = en_conception(Outil::Relief);
    e.relief.params.poser("hauteur", Valeur::Entier(3));
    e.relief.params.poser("niveau", Valeur::Entier(-20));
    let (h, y) = (e.relief.hauteur(), e.relief.niveau());
    assert_eq!((h, y), (3, -20));
    assert!(e.demande_relief(GesteRelief::Elever(h)).is_none());
    assert_eq!(e.message, "Élever la sélection : aucune sélection");

    let boite = BBox::new(p(-5, -30, -5), p(5, 10, 5));
    choisir_boite(&mut e, boite);
    for (geste, libelle, nom, v) in [
        (GesteRelief::Elever(h), "Élever la sélection", "hauteur", 3),
        (
            GesteRelief::Elever(-h),
            "Abaisser la sélection",
            "hauteur",
            -3,
        ),
        (
            GesteRelief::Aplanir(y),
            "Aplanir la sélection",
            "niveau",
            -20,
        ),
    ] {
        let envoi = envoi_de(e.demande_relief(geste).expect("une sélection"));
        assert_eq!(envoi.libelle, libelle);
        assert_eq!(envoi.op, geste.op());
        assert_eq!(envoi.sel, boite, "{libelle} : la sélection, telle quelle");
        assert_eq!(envoi.forme, Forme::Boite);
        assert_eq!(envoi.params.get(nom), Some(&Valeur::Entier(v)));
    }

    e.poser_cases(Some(en_l()));
    let envoi = envoi_de(e.demande_relief(GesteRelief::Elever(h)).unwrap());
    assert!(
        matches!(envoi.forme, Forme::Cases(_)),
        "la forme libre part avec : {:?}",
        envoi.forme
    );
}

// ── la pente ────────────────────────────────────────────────────────────────

/// **Le geste du dégradé, sur le terrain** : un premier clic pose le DÉPART,
/// le suivant pose l'ARRIVÉE là où il presse et commence un trait — qui part
/// en UNE opération, sur ses cases, entre les deux points figés à la
/// pression, sa boîte couvrant la rampe d'un bout à l'autre.
#[test]
fn la_pente_pose_le_depart_puis_met_en_pente_depuis_l_arrivee() {
    let mut e = en_conception(Outil::Pente);
    e.pinceau.rayon = 1;
    viser(&mut e, p(0, 10, 0));
    assert!(
        !e.cliquer_pente(false, false),
        "le premier clic ne met rien en pente"
    );
    assert_eq!(e.pente.depart, Some(p(0, 10, 0)));
    assert!(e.trait_en_cours.is_none());

    viser(&mut e, p(12, 4, 0));
    assert!(e.cliquer_pente(false, false), "{}", e.message);
    assert_eq!(e.pente.arrivee, Some(p(12, 4, 0)));
    viser(&mut e, p(16, 5, 0));
    e.prolonger_trait();
    let n = e.trait_en_cours.as_ref().unwrap().trait_.cases().len();
    let envoi = envoi_de(e.finir_trait(false).expect("le trait part"));
    let geste = GesteRelief::Pente {
        depuis: p(0, 10, 0),
        vers: p(12, 4, 0),
    };
    assert_eq!(envoi.op, "pente");
    assert_eq!(envoi.libelle, "Pente");
    assert_eq!(
        envoi.params.get("depuis"),
        Some(&Valeur::Vecteur([0, 10, 0]))
    );
    assert_eq!(
        envoi.params.get("vers"),
        Some(&Valeur::Vecteur([12, 4, 0])),
        "l'arrivée est là où le trait a COMMENCÉ, pas là où il finit"
    );
    let Forme::Cases(c) = &envoi.forme else {
        panic!("{:?}", envoi.forme)
    };
    assert_eq!(c.len(), n, "tout le trait, en une fois");
    assert_eq!(
        envoi.sel,
        geste.boite(c.bornes().unwrap(), e.hauteur_du_monde())
    );
    assert!(
        envoi.sel.min.y <= 4 - 2 && envoi.sel.max.y >= 10,
        "la boîte lue couvre la rampe et sa peau : {:?}",
        envoi.sel
    );
    let mut i = tf_anvil::Interner::new();
    assert!(catalogue::construire("pente", &envoi.params, &mut i).is_ok());
}

/// **Les points sont figés à la PRESSION** : les changer pendant le trait —
/// la fiche reste ouverte — ne change pas la pente qu'il dessine.
#[test]
fn les_points_de_la_pente_sont_figes_a_la_pression() {
    let mut e = en_conception(Outil::Pente);
    e.pente.depart = Some(p(0, 0, 0));
    viser(&mut e, p(8, 3, 0));
    assert!(e.cliquer_pente(false, false));
    e.pente.depart = Some(p(-50, 0, 0));
    e.pente.arrivee = Some(p(50, 0, 0));
    let envoi = envoi_de(e.finir_trait(false).unwrap());
    assert_eq!(
        envoi.params.get("depuis"),
        Some(&Valeur::Vecteur([0, 0, 0]))
    );
    assert_eq!(envoi.params.get("vers"), Some(&Valeur::Vecteur([8, 3, 0])));
}

/// **Ctrl + droit TIENT l'arrivée** : les traits suivants mettent en pente
/// vers elle, d'où qu'ils partent ; Ctrl + gauche déplace le départ sans
/// rien commencer.
#[test]
fn l_arrivee_tenue_de_la_pente_ne_bouge_plus() {
    let mut e = en_conception(Outil::Pente);
    viser(&mut e, p(0, 0, 0));
    e.cliquer_pente(false, false);
    viser(&mut e, p(20, 9, 0));
    assert!(!e.cliquer_pente(true, true));
    assert!(e.pente.tenue);
    assert_eq!(e.pente.arrivee, Some(p(20, 9, 0)));

    viser(&mut e, p(5, 5, 5));
    assert!(e.cliquer_pente(false, false));
    let envoi = envoi_de(e.finir_trait(false).unwrap());
    assert_eq!(envoi.params.get("vers"), Some(&Valeur::Vecteur([20, 9, 0])));
    assert_eq!(e.pente.arrivee, Some(p(20, 9, 0)));

    // Tenue, l'arrivée n'a pas besoin du terrain — le trait, si.
    viser_le_plan(&mut e, p(7, 63, 7));
    assert!(!e.cliquer_pente(false, false));
    assert!(e.trait_en_cours.is_none());
    assert!(
        e.message.contains("la pente travaille le terrain"),
        "{}",
        e.message
    );

    viser(&mut e, p(0, -4, 0));
    assert!(
        !e.cliquer_pente(true, false),
        "Ctrl + gauche ne commence rien"
    );
    assert_eq!(e.pente.depart, Some(p(0, -4, 0)));
    assert!(e.trait_en_cours.is_none());
}

/// **L'arrivée d'un trait est sur le TERRAIN**, comme le trait : sur le
/// plan de référence ou dans le ciel, rien ne commence, l'arrivée ne bouge
/// pas, et la vue dit pourquoi.
#[test]
fn le_trait_de_pente_commence_sur_le_terrain() {
    let mut e = en_conception(Outil::Pente);
    e.pente.depart = Some(p(0, 0, 0));
    viser_le_plan(&mut e, p(9, 63, 0));
    assert!(!e.cliquer_pente(false, false));
    assert_eq!(e.pente.arrivee, None, "rien de posé sur le plan");
    assert!(
        e.message.contains("la pente travaille le terrain"),
        "{}",
        e.message
    );
    e.message.clear();
    e.vise = Default::default();
    assert!(!e.cliquer_pente(false, false));
    assert_eq!(e.pente.arrivee, None);
    assert!(
        e.message.contains("la pente travaille le terrain"),
        "{}",
        e.message
    );
}

/// **Droit et Échap oublient les points** — Échap seulement quand l'outil
/// est en main : depuis un autre, il effacerait ce qu'on ne voit pas.
#[test]
fn le_clic_droit_et_echap_oublient_les_points_de_la_pente() {
    let mut e = en_conception(Outil::Pente);
    e.message.clear();
    assert!(!e.cliquer_pente(false, true));
    assert!(
        e.message.is_empty(),
        "rien à oublier, rien à dire : {}",
        e.message
    );
    let tenir = |e: &mut Etat| {
        e.pente.depart = Some(p(0, 0, 0));
        e.pente.arrivee = Some(p(9, 0, 0));
        e.pente.tenue = true;
    };
    tenir(&mut e);
    viser(&mut e, p(3, 3, 3));
    assert!(!e.cliquer_pente(false, true));
    assert_eq!((e.pente.depart, e.pente.arrivee), (None, None));
    assert!(!e.pente.tenue, "la tenue part avec l'arrivée");

    tenir(&mut e);
    assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Prise);
    assert_eq!((e.pente.depart, e.pente.arrivee), (None, None));

    tenir(&mut e);
    e.choisir_outil(Outil::Relief);
    e.touche(Touche::Echap, false, false);
    assert!(
        e.pente.depart.is_some(),
        "Échap depuis un autre outil ne touche pas aux points de la pente"
    );
}

/// **Ce que le moteur refuserait se refuse AVANT le trait, avec SES mots** :
/// une arrivée sur la colonne du départ ne donne aucune direction à la
/// pente. Le message est celui de `construire`, mot pour mot — la fiche ne
/// peut pas refuser autre chose que le moteur.
#[test]
fn une_pente_impossible_se_refuse_avant_le_trait() {
    let mut e = en_conception(Outil::Pente);
    e.pente.depart = Some(p(3, 0, 3));
    viser(&mut e, p(3, 9, 3));
    assert!(!e.cliquer_pente(false, false));
    assert!(e.trait_en_cours.is_none());
    assert_eq!(e.pente.arrivee, None, "un trait refusé ne pose rien");
    let mut i = tf_anvil::Interner::new();
    let moteur = catalogue::construire(
        "pente",
        &e.pente.params_entre(p(3, 0, 3), p(3, 9, 3)),
        &mut i,
    )
    .expect_err("le moteur refuse")
    .to_string();
    assert_eq!(e.message, moteur);
    assert!(e.message.contains("colonne"), "{}", e.message);
    assert_eq!(e.pente.verifier(p(3, 0, 3), p(3, 9, 3)), Err(moteur));
    assert_eq!(e.pente.verifier(p(3, 0, 3), p(4, 9, 3)), Ok(()));
}

/// **« Appliquer à la sélection »** : la pente réglée sur TOUTE la
/// sélection, sa forme libre comprise — et rien sans les deux points, ni
/// sans sélection, ni quand le moteur refuserait.
#[test]
fn la_pente_s_applique_a_toute_la_selection() {
    let mut e = en_conception(Outil::Pente);
    assert!(e.demande_pente().is_none());
    assert!(e.message.contains("départ"), "{}", e.message);

    e.pente.depart = Some(p(0, 10, 0));
    e.pente.arrivee = Some(p(20, 0, 0));
    assert!(e.demande_pente().is_none());
    assert!(e.message.contains("aucune sélection"), "{}", e.message);

    let boite = BBox::new(p(-5, -10, -5), p(25, 20, 5));
    choisir_boite(&mut e, boite);
    let envoi = envoi_de(e.demande_pente().unwrap());
    assert_eq!(envoi.libelle, "Mettre la sélection en pente");
    assert_eq!(envoi.op, "pente");
    assert_eq!(envoi.sel, boite);
    assert_eq!(envoi.forme, Forme::Boite);
    assert_eq!(envoi.params.get("vers"), Some(&Valeur::Vecteur([20, 0, 0])));

    e.poser_cases(Some(en_l()));
    let envoi = envoi_de(e.demande_pente().unwrap());
    assert!(matches!(envoi.forme, Forme::Cases(_)), "{:?}", envoi.forme);

    e.pente.arrivee = Some(p(0, 3, 0));
    assert!(e.demande_pente().is_none(), "la même colonne");
    assert!(e.message.contains("colonne"), "{}", e.message);
}

// ── l'aperçu ────────────────────────────────────────────────────────────────

/// Les segments d'un calque de lignes.
fn segments_de(l: &tf_render::Lignes) -> Vec<([f32; 3], [f32; 3])> {
    l.sommets
        .chunks(2)
        .map(|s| (s[0].position, s[1].position))
        .collect()
}

fn segment_present(v: &[([f32; 3], [f32; 3])], a: [f32; 3], b: [f32; 3]) -> bool {
    v.iter()
        .any(|&(p, q)| (p == a && q == b) || (p == b && q == a))
}

/// **L'aperçu suit le curseur, puis se fige** : sans départ, rien ; avec, le
/// départ et l'arrivée encadrés, le trait qui joint le DESSUS de leurs cases
/// — la hauteur que la pente y donne au terrain —, pâle tant qu'il suit le
/// curseur ; tenue, il est plein. En rampe, un trait EN TRAVERS à chaque
/// bout, perpendiculaire à la pente ; en cône, le cercle où elle s'arrête.
#[test]
fn l_apercu_de_la_pente_suit_le_curseur_puis_se_fige() {
    let mut e = en_conception(Outil::Pente);
    viser(&mut e, p(16, 0, 0));
    assert!(e.apercu_pente().is_none());
    assert!(apercu_de_la_pente(&e).sommets.is_empty());

    e.pente.depart = Some(p(0, 0, 0));
    let a = e.apercu_pente().unwrap();
    assert_eq!(a.arrivee, p(16, 0, 0));
    assert!(!a.posee && !a.cone);
    let l = apercu_de_la_pente(&e);
    let v = segments_de(&l);
    assert!(
        segment_present(&v, [0.5, 1.0, 0.5], [16.5, 1.0, 0.5]),
        "{v:?}"
    );
    // Deux cases, le trait, deux traits en travers.
    assert_eq!(l.len(), 2 * 12 + 1 + 2);
    // Rien sous le curseur : l'arrivée est le départ, seul montré.
    let vise = std::mem::take(&mut e.vise);
    assert_eq!(e.apercu_pente().unwrap().arrivee, p(0, 0, 0));
    assert_eq!(apercu_de_la_pente(&e).len(), 12);
    e.vise = vise;
    assert_eq!(l.sommets[0].couleur >> 24, 170, "pâle tant qu'il suit");
    // En travers : le trait va vers l'est, ses bouts courent nord-sud, à la
    // hauteur de leur case et centrés sur elle.
    let travers: Vec<_> = v[v.len() - 2..].to_vec();
    for (bout, (a, b)) in [[0.5, 1.0, 0.5], [16.5, 1.0, 0.5]].iter().zip(&travers) {
        assert_eq!((a[0], a[1]), (bout[0], bout[1]), "{a:?}");
        assert_eq!((b[0], b[1]), (bout[0], bout[1]), "{b:?}");
        assert!(
            (a[2] + b[2] - 2.0 * bout[2]).abs() < 1e-5 && a[2] != b[2],
            "centré sur le bout, le long de z : {a:?} {b:?}"
        );
    }

    e.pente.arrivee = Some(p(16, 6, 0));
    e.pente.tenue = true;
    viser(&mut e, p(40, 40, 40));
    let a = e.apercu_pente().unwrap();
    assert!(a.posee);
    assert_eq!(a.arrivee, p(16, 6, 0), "tenue, elle ne suit plus");
    let l = apercu_de_la_pente(&e);
    assert_eq!(l.sommets[0].couleur >> 24, 255);
    assert!(segment_present(
        &segments_de(&l),
        [0.5, 1.0, 0.5],
        [16.5, 7.0, 0.5]
    ));

    e.pente.params.poser("forme", Valeur::texte("cône"));
    assert!(e.apercu_pente().unwrap().cone);
    let l = apercu_de_la_pente(&e);
    assert_eq!(l.len(), 2 * 12 + 1 + 64);
    // Le cercle : autour du départ, de rayon la distance HORIZONTALE à
    // l'arrivée, à sa hauteur.
    for (a, _) in &segments_de(&l)[2 * 12 + 1..] {
        let r = ((a[0] - 0.5).powi(2) + (a[2] - 0.5).powi(2)).sqrt();
        assert!((r - 16.0).abs() < 1e-3, "{a:?}");
        assert_eq!(a[1], 7.0);
    }

    // La même colonne n'a pas de direction : seul le départ se montre.
    e.pente.arrivee = Some(p(0, 9, 0));
    assert_eq!(apercu_de_la_pente(&e).len(), 12);

    // Hors de l'outil, l'aperçu se tait.
    e.choisir_outil(Outil::Relief);
    assert!(apercu_de_la_pente(&e).sommets.is_empty());
}

/// **Avant le clic, la brosse se montre là où le trait commencerait** — la
/// même que celle du pinceau de peinture, qui travaille aussi ce qui est
/// bâti : sur la case visée, de la taille du pinceau ; sur le plan de
/// référence, aucune — rien n'y commencerait.
#[test]
fn la_brosse_du_relief_se_montre_la_ou_le_trait_commencerait() {
    use tf_app::scene::geste_en_cours;
    let brosse = |o: Outil, sur_le_plan: bool| {
        let mut e = en_conception(o);
        e.pinceau.rayon = 2;
        if sur_le_plan {
            viser_le_plan(&mut e, p(4, 63, 4));
        } else {
            viser(&mut e, p(4, 10, 4));
        }
        segments_de(&geste_en_cours(&e))
    };
    let peinture = brosse(Outil::Peindre, false);
    assert_eq!(peinture.len(), 12, "le contour d'une boîte");
    assert!(
        segment_present(&peinture, [2.0, 8.0, 2.0], [7.0, 8.0, 2.0]),
        "{peinture:?}"
    );
    for o in [Outil::Relief, Outil::Pente] {
        assert_eq!(brosse(o, false), peinture, "{o:?}");
        assert!(brosse(o, true).is_empty(), "{o:?} : rien sur le plan");
    }
}

/// **Pendant un trait, l'aperçu montre les points du TRAIT** — ceux qui
/// partiront —, même si la fiche les change entre-temps.
#[test]
fn pendant_un_trait_l_apercu_montre_ses_points() {
    let mut e = en_conception(Outil::Pente);
    e.pente.depart = Some(p(0, 0, 0));
    viser(&mut e, p(10, 2, 0));
    assert!(e.cliquer_pente(false, false));
    e.pente.depart = Some(p(-30, 0, 0));
    viser(&mut e, p(25, 1, 0));
    let a = e.apercu_pente().unwrap();
    assert_eq!(
        (a.depart, a.arrivee, a.posee),
        (p(0, 0, 0), p(10, 2, 0), true)
    );
    // Le trait fini, son arrivée reste pour « Appliquer à la sélection »,
    // mais l'aperçu suit de nouveau le curseur : c'est là que le PROCHAIN
    // trait la posera.
    assert!(e.finir_trait(false).is_some());
    assert_eq!(e.pente.arrivee, Some(p(10, 2, 0)));
    let a = e.apercu_pente().unwrap();
    assert_eq!(
        (a.depart, a.arrivee, a.posee),
        (p(-30, 0, 0), p(25, 1, 0), false)
    );
}

/// **La couleur du trait dit ce qu'il FERA**, dans la langue des autres
/// pinceaux : élever apporte de la matière — la couleur d'« ajouter » —,
/// abaisser en retire — celle de « creuser » —, aplanir et mettre en pente
/// font les deux — celle de « lisser ». Croisé aux pinceaux de sculpture,
/// pas à des constantes : changer une couleur là-bas la change ici.
#[test]
fn la_couleur_du_trait_de_relief_dit_ce_qu_il_fera() {
    use tf_app::gestes::Sculpture;
    use tf_app::scene::geste_en_cours;
    let couleur = |but: But| {
        let mut e = en_conception(Outil::Relief);
        viser(&mut e, p(0, 10, 0));
        assert!(e.commencer_trait(but.clone(), false), "{but:?}");
        let l = geste_en_cours(&e);
        assert!(!l.sommets.is_empty(), "{but:?} se voit");
        let c = l.sommets[0].couleur;
        assert!(l.sommets.iter().all(|s| s.couleur == c), "{but:?}");
        c
    };
    let sculpter = |geste| {
        couleur(But::Sculpture {
            geste,
            bloc: "minecraft:stone".into(),
        })
    };
    let pente = GesteRelief::Pente {
        depuis: p(0, 0, 0),
        vers: p(9, 4, 0),
    };
    for (geste, comme) in [
        (GesteRelief::Elever(3), Sculpture::Ajouter),
        (GesteRelief::Elever(1), Sculpture::Ajouter),
        // Zéro n'abaisse pas — et aucun bouton ne le commence.
        (GesteRelief::Elever(0), Sculpture::Ajouter),
        (GesteRelief::Elever(-1), Sculpture::Creuser),
        (GesteRelief::Elever(-3), Sculpture::Creuser),
        (GesteRelief::Aplanir(10), Sculpture::Lisser),
        (pente, Sculpture::Lisser),
    ] {
        assert_eq!(
            couleur(But::Relief(geste)),
            sculpter(comme),
            "{geste:?} comme {comme:?}"
        );
    }
}
