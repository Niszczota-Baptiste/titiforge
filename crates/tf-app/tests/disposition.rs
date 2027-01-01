//! **La disposition des fenêtres** — pure, sans écran : ce que l'arbre range,
//! ce qui s'ouvre où, et ce que le fichier relit.

use egui_dock::{DockState, Node, SurfaceIndex};
use tf_app::disposition::{defaut, Disposition, Fenetre, NOM_DE_VUE_MAX, VUE_PRINCIPALE};
use tf_render::controles::Mode;

const MODES: [Mode; 2] = [Mode::Edition, Mode::Conception];

/// Le rang d'une fenêtre dans `PANNEAUX` — le `match` est EXHAUSTIF : une
/// fenêtre neuve ne compile pas sans passer par ici, donc par le test qui
/// exige qu'elle soit dans la liste.
fn rang(f: Fenetre) -> Option<usize> {
    let r = match f {
        Fenetre::Vue(_) => return None,
        Fenetre::Outils => 0,
        Fenetre::Options => 1,
        Fenetre::SousLeCurseur => 2,
        Fenetre::Element => 3,
        Fenetre::Selection => 4,
        Fenetre::Operation => 5,
        Fenetre::Historique => 6,
        Fenetre::Palette => 7,
        Fenetre::Catalogue => 8,
        Fenetre::BlocActif => 9,
        Fenetre::PressePapiers => 10,
        Fenetre::Niveaux => 11,
        Fenetre::Projet => 12,
        Fenetre::Bibliotheque => 13,
        Fenetre::Echanges => 14,
        Fenetre::Nomenclature => 15,
    };
    Some(r)
}

fn onglets(d: &DockState<Fenetre>) -> Vec<Fenetre> {
    d.iter_all_tabs().map(|(_, t)| *t).collect()
}

/// La feuille d'une fenêtre, par ses onglets.
fn feuille(d: &DockState<Fenetre>, f: Fenetre) -> Vec<Fenetre> {
    let (s, n, _) = d.find_tab(&f).expect("ouverte");
    d[s][n].tabs().expect("une feuille").to_vec()
}

#[test]
fn chaque_fenetre_est_dans_la_liste_une_fois_avec_son_nom() {
    for (i, f) in Fenetre::PANNEAUX.into_iter().enumerate() {
        assert_eq!(rang(f), Some(i), "{f:?} à son rang");
        assert!(!f.nom().is_empty());
        assert!(!f.est_une_vue());
    }
    let noms: std::collections::HashSet<_> = Fenetre::PANNEAUX.iter().map(|f| f.nom()).collect();
    assert_eq!(
        noms.len(),
        Fenetre::PANNEAUX.len(),
        "deux fenêtres, deux noms"
    );
    assert_eq!(Fenetre::Vue(VUE_PRINCIPALE).nom(), "Vue principale");
    assert!(Fenetre::Vue(3).est_une_vue());
}

/// **Une fenêtre n'a de sens que dans son mode** — les opérations et la
/// bibliothèque au Monde, les niveaux et le navigateur au Dessin, le reste
/// aux deux ; une vue, partout.
#[test]
fn chaque_fenetre_dit_ses_modes() {
    for f in Fenetre::PANNEAUX {
        let attendu = match f {
            Fenetre::Operation | Fenetre::Bibliotheque => [true, false],
            Fenetre::Niveaux | Fenetre::Projet => [false, true],
            _ => [true, true],
        };
        assert_eq!(MODES.map(|m| f.permise(m)), attendu, "{f:?}");
    }
    for m in MODES {
        assert!(Fenetre::Vue(0).permise(m) && Fenetre::Vue(7).permise(m));
    }
}

/// **La disposition par défaut range chaque fenêtre du mode une fois** — la
/// vue principale dans la surface principale, rien d'un autre mode — et
/// celles qu'Axiom montre d'entrée sont là.
#[test]
fn la_disposition_par_defaut_range_ce_qu_axiom_montre() {
    for m in MODES {
        let d = defaut(m);
        let t = onglets(&d);
        let uniques: std::collections::HashSet<_> = t.iter().collect();
        assert_eq!(uniques.len(), t.len(), "{m:?} : une fenêtre deux fois");
        assert!(t.iter().all(|f| f.permise(m)), "{m:?} : {t:?}");
        assert!(d
            .find_main_surface_tab(&Fenetre::Vue(VUE_PRINCIPALE))
            .is_some());
        assert_eq!(d.surfaces_count(), 1, "{m:?} : rien ne flotte d'entrée");
        for f in [
            Fenetre::Outils,
            Fenetre::Options,
            Fenetre::SousLeCurseur,
            Fenetre::Palette,
            Fenetre::Catalogue,
            Fenetre::BlocActif,
            Fenetre::Historique,
            Fenetre::Selection,
            Fenetre::Echanges,
            Fenetre::Nomenclature,
            Fenetre::PressePapiers,
        ] {
            assert!(t.contains(&f), "{m:?} : {f:?} manque");
        }
        // Les outils, à gauche, au-dessus de leurs options — et la vue ne
        // partage pas sa feuille : une fenêtre d'outils devant la scène la
        // cacherait.
        assert_eq!(feuille(&d, Fenetre::Vue(VUE_PRINCIPALE)), [Fenetre::Vue(0)]);
        assert_eq!(feuille(&d, Fenetre::Outils), [Fenetre::Outils]);
    }
    let monde = onglets(&defaut(Mode::Edition));
    assert!(monde.contains(&Fenetre::Operation) && monde.contains(&Fenetre::Bibliotheque));
    let dessin = onglets(&defaut(Mode::Conception));
    for f in [Fenetre::Niveaux, Fenetre::Projet, Fenetre::Element] {
        assert!(dessin.contains(&f), "Dessin : {f:?}");
    }
}

/// **Ce qui est affiché d'entrée** : la première fenêtre de chaque feuille.
#[test]
fn visible_dit_l_onglet_affiche_de_sa_feuille() {
    let mut d = Disposition::par_defaut();
    let m = Mode::Edition;
    assert!(d.visible(m, Fenetre::Palette));
    assert!(d.ouverte(m, Fenetre::Catalogue) && !d.visible(m, Fenetre::Catalogue));
    d.montrer(m, Fenetre::Catalogue);
    assert!(d.visible(m, Fenetre::Catalogue), "devant");
    assert!(!d.visible(m, Fenetre::Palette), "derrière, désormais");
    assert!(!d.visible(m, Fenetre::Niveaux), "pas de ce mode");
}

/// **Montrer rouvre une fenêtre fermée là où on la cherche** : dans la
/// feuille de ses voisines par défaut ; une fenêtre d'un autre mode, là où
/// cet autre mode la range ; sans voisine, dans la dernière feuille qui ne
/// porte pas de vue ; et quand il ne reste que la vue, elle FLOTTE.
#[test]
fn montrer_rouvre_une_fenetre_fermee_a_sa_place() {
    let m = Mode::Edition;
    let mut d = Disposition::par_defaut();
    assert!(d.fermer(m, Fenetre::PressePapiers));
    assert!(!d.ouverte(m, Fenetre::PressePapiers));
    d.montrer(m, Fenetre::PressePapiers);
    assert!(feuille(d.du_mode(m), Fenetre::PressePapiers).contains(&Fenetre::SousLeCurseur));
    assert!(d.visible(m, Fenetre::PressePapiers));

    // L'élément n'est pas rangé au Monde : il va où le Dessin le range, près
    // de ce qui est sous le curseur.
    assert!(!d.ouverte(m, Fenetre::Element));
    d.montrer(m, Fenetre::Element);
    assert!(feuille(d.du_mode(m), Fenetre::Element).contains(&Fenetre::SousLeCurseur));

    // Ses voisines fermées : la dernière feuille sans vue.
    let mut d = Disposition::par_defaut();
    for f in [Fenetre::SousLeCurseur, Fenetre::PressePapiers] {
        d.fermer(m, f);
    }
    d.montrer(m, Fenetre::PressePapiers);
    let f = feuille(d.du_mode(m), Fenetre::PressePapiers);
    assert!(
        !f.iter().any(|t| t.est_une_vue()),
        "jamais devant la scène : {f:?}"
    );
    assert!(d.visible(m, Fenetre::PressePapiers));

    // Plus rien que la vue : elle flotte.
    let mut d = Disposition::par_defaut();
    for f in Fenetre::PANNEAUX {
        d.fermer(m, f);
    }
    assert_eq!(onglets(d.du_mode(m)), [Fenetre::Vue(0)]);
    d.montrer(m, Fenetre::Palette);
    assert_eq!(d.du_mode(m).surfaces_count(), 2, "une fenêtre flottante");
    let (s, _, _) = d.du_mode(m).find_tab(&Fenetre::Palette).unwrap();
    assert_ne!(s, SurfaceIndex::main());
    assert!(d.visible(m, Fenetre::Palette));
}

/// Une fenêtre hors de son mode ne s'ouvre pas, même demandée.
#[test]
fn montrer_refuse_une_fenetre_hors_de_son_mode() {
    let mut d = Disposition::par_defaut();
    d.montrer(Mode::Edition, Fenetre::Niveaux);
    d.montrer(Mode::Conception, Fenetre::Operation);
    assert!(!d.ouverte(Mode::Edition, Fenetre::Niveaux));
    assert!(!d.ouverte(Mode::Conception, Fenetre::Operation));
}

/// **La vue principale ne se ferme jamais** ; le reste se ferme une fois,
/// et le menu Fenêtre bascule.
#[test]
fn fermer_ne_ferme_jamais_la_vue_principale() {
    let m = Mode::Conception;
    let mut d = Disposition::par_defaut();
    assert!(!d.fermer(m, Fenetre::Vue(VUE_PRINCIPALE)));
    assert!(d.ouverte(m, Fenetre::Vue(VUE_PRINCIPALE)));
    assert!(d.fermer(m, Fenetre::Historique));
    assert!(!d.fermer(m, Fenetre::Historique), "déjà fermée");
    d.basculer(m, Fenetre::Historique);
    assert!(d.visible(m, Fenetre::Historique), "rouverte, devant");
    d.basculer(m, Fenetre::Historique);
    assert!(!d.ouverte(m, Fenetre::Historique), "refermée");
    // Chaque mode a SA disposition : fermer au Dessin ne ferme rien au
    // Monde.
    assert!(d.ouverte(Mode::Edition, Fenetre::Historique));
}

/// **Réinitialiser rend la disposition par défaut du mode** — et de lui
/// seul.
#[test]
fn reinitialiser_rend_la_disposition_du_premier_lancement() {
    let mut d = Disposition::par_defaut();
    for f in [Fenetre::Palette, Fenetre::Outils, Fenetre::Historique] {
        d.fermer(Mode::Edition, f);
        d.fermer(Mode::Conception, f);
    }
    d.reinitialiser(Mode::Edition);
    assert_eq!(
        onglets(d.du_mode(Mode::Edition)),
        onglets(&defaut(Mode::Edition))
    );
    assert!(
        !d.ouverte(Mode::Conception, Fenetre::Palette),
        "l'autre mode reste"
    );
}

/// **Les vues de l'arbre suivent celles qui existent** — dans les DEUX
/// modes : une vue neuve entre à droite de la principale, une vue fermée
/// part, la principale reste même oubliée de la liste.
#[test]
fn les_vues_s_accordent_dans_les_deux_modes() {
    let mut d = Disposition::par_defaut();
    d.accorder_vues(&[VUE_PRINCIPALE, 3]);
    for m in MODES {
        assert_eq!(d.vues(m), [0, 3], "{m:?}");
        // À côté de la principale — leur parent est le même nœud coupé.
        let a = d
            .du_mode(m)
            .find_main_surface_tab(&Fenetre::Vue(0))
            .unwrap()
            .0;
        let b = d
            .du_mode(m)
            .find_main_surface_tab(&Fenetre::Vue(3))
            .unwrap()
            .0;
        assert_eq!(a.parent(), b.parent(), "{m:?} : côte à côte");
        assert!(matches!(
            &d.du_mode(m)[SurfaceIndex::main()][a.parent().unwrap()],
            Node::Horizontal { .. }
        ));
    }
    // Répéter ne coupe pas une seconde fois.
    d.accorder_vues(&[VUE_PRINCIPALE, 3]);
    assert_eq!(d.vues(Mode::Edition), [0, 3]);
    d.accorder_vues(&[]);
    for m in MODES {
        assert_eq!(d.vues(m), [0], "{m:?} : la principale reste");
    }
}

/// **Le fichier se relit au bit près** — l'arbre des deux modes et le nom
/// de chaque vue.
#[test]
fn le_fichier_rend_la_meme_disposition() {
    let mut d = Disposition::par_defaut();
    d.fermer(Mode::Edition, Fenetre::Catalogue);
    d.montrer(Mode::Edition, Fenetre::Element);
    d.montrer(Mode::Conception, Fenetre::Projet);
    d.accorder_vues(&[0, 2]);
    d.du_mode_mut(Mode::Edition)
        .add_window(vec![Fenetre::Catalogue]);
    let noms = vec![
        (0, "Vue principale".to_string()),
        (2, "Plan du donjon 한국어".to_string()),
    ];
    let t = d.encoder(&noms);
    let (relue, noms_relus) = Disposition::decoder(&t).expect("relue");
    assert_eq!(noms_relus, noms);
    for m in MODES {
        assert_eq!(onglets(relue.du_mode(m)), onglets(d.du_mode(m)), "{m:?}");
        for f in Fenetre::PANNEAUX {
            assert_eq!(relue.visible(m, f), d.visible(m, f), "{m:?} {f:?}");
        }
    }
    assert_eq!(relue.encoder(&noms), t, "et réécrite pareil");
}

/// **Au moindre doute, le fichier ne se relit pas** : un autre format, une
/// version plus récente, du texte qui n'est pas ce JSON, un nom de vue vide,
/// trop long ou en double.
#[test]
fn au_moindre_doute_le_fichier_ne_se_relit_pas() {
    let d = Disposition::par_defaut();
    let bon = d.encoder(&[]);
    assert!(Disposition::decoder(&bon).is_some(), "témoin");
    let mut v: serde_json::Value = serde_json::from_str(&bon).unwrap();
    v["format"] = "autre-chose".into();
    assert!(
        Disposition::decoder(&v.to_string()).is_none(),
        "un autre format"
    );
    let mut v: serde_json::Value = serde_json::from_str(&bon).unwrap();
    v["version"] = (tf_app::disposition::VERSION + 1).into();
    assert!(
        Disposition::decoder(&v.to_string()).is_none(),
        "plus récent"
    );
    assert!(Disposition::decoder("").is_none());
    assert!(Disposition::decoder("titiforge-vues 3\n").is_none());
    assert!(
        Disposition::decoder(&bon[..bon.len() / 2]).is_none(),
        "coupé"
    );
    let long = "x".repeat(NOM_DE_VUE_MAX + 1);
    for noms in [
        vec![(1, "  ".to_string())],
        vec![(1, long)],
        vec![(1, "A".to_string()), (1, "B".to_string())],
    ] {
        assert!(
            Disposition::decoder(&d.encoder(&noms)).is_none(),
            "{noms:?}"
        );
    }
    // Une fenêtre inconnue du programme : refusée, pas devinée.
    let inconnue = bon.replacen("\"historique\"", "\"inconnue\"", 1);
    assert_ne!(inconnue, bon, "témoin : le nom est dans le fichier");
    assert!(Disposition::decoder(&inconnue).is_none());
}

/// **Ce qui se relit est ASSAINI** : une fenêtre hors de son mode part, une
/// fenêtre en double ne garde que sa première place, une vue qui flotte
/// revient parmi les autres, et un mode qui a perdu sa vue principale
/// repart de sa disposition par défaut — l'autre garde la sienne.
#[test]
fn ce_qui_se_relit_est_assaini() {
    let mut d = Disposition::par_defaut();
    d.du_mode_mut(Mode::Edition)
        .push_to_first_leaf(Fenetre::Niveaux);
    d.du_mode_mut(Mode::Edition)
        .push_to_first_leaf(Fenetre::Historique);
    d.du_mode_mut(Mode::Edition)
        .add_window(vec![Fenetre::Vue(5)]);
    d.fermer(Mode::Conception, Fenetre::Palette);
    let (r, _) = Disposition::decoder(&d.encoder(&[])).expect("relue");
    let monde = onglets(r.du_mode(Mode::Edition));
    assert!(!monde.contains(&Fenetre::Niveaux), "hors de son mode");
    assert_eq!(
        monde.iter().filter(|f| **f == Fenetre::Historique).count(),
        1
    );
    assert!(
        r.du_mode(Mode::Edition)
            .find_main_surface_tab(&Fenetre::Vue(5))
            .is_some(),
        "la vue flottante revient parmi les fenêtres"
    );
    assert_eq!(r.du_mode(Mode::Edition).surfaces_count(), 1);
    assert!(
        !r.ouverte(Mode::Conception, Fenetre::Palette),
        "l'autre mode garde la sienne"
    );

    let mut d = Disposition::par_defaut();
    *d.du_mode_mut(Mode::Conception) = DockState::new(vec![Fenetre::Outils]);
    d.fermer(Mode::Edition, Fenetre::Catalogue);
    // Des libellés anglais dans le fichier : ils reprennent le français.
    d.du_mode_mut(Mode::Edition).translations = egui_dock::Translations::english();
    let (r, _) = Disposition::decoder(&d.encoder(&[])).expect("relue");
    assert_eq!(
        onglets(r.du_mode(Mode::Conception)),
        onglets(&defaut(Mode::Conception)),
        "sans vue principale : la disposition par défaut"
    );
    assert!(
        !r.ouverte(Mode::Edition, Fenetre::Catalogue),
        "l'autre mode garde la sienne"
    );
    // Les libellés d'egui_dock reprennent le français.
    assert_eq!(
        r.du_mode(Mode::Edition)
            .translations
            .tab_context_menu
            .close_button,
        "Fermer"
    );
}
