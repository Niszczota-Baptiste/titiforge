//! Les gestes de la coque, PURS : combinaisons de sélection, tracés, niveaux,
//! barre de blocs, saisie chiffrée et table des raccourcis. Rien ici n'ouvre
//! de fenêtre ni ne lit de monde.

use tf_app::etat::Outil;
use tf_app::gestes::{
    a_distance, action, boite_en_cases, coin_tape, contraindre, nom_court, raccourci_de, rectangle,
    Action, Barre, But, Clic, Combinaison, ModeDeTrace, Niveaux, OutilSelection, Pinceau,
    Polyligne, Saisie, Touche, TraitEnCours, LETTRES_DE_VOL, RACCOURCIS, SAISIE_MAX,
    TAN_22_5_MILLIEMES,
};
use tf_ops::Ensemble;
use tf_world::coords::{BBox, BlockPos};

fn rangee(x0: i32, x1: i32) -> Ensemble {
    Ensemble::depuis_boite(&BBox::new(BlockPos::new(x0, 0, 0), BlockPos::new(x1, 0, 0)))
}

// ── les combinaisons ────────────────────────────────────────────────────────

#[test]
fn retirer_l_emporte_sur_ajouter() {
    assert_eq!(Combinaison::depuis(false, false), Combinaison::Remplacer);
    assert_eq!(Combinaison::depuis(true, false), Combinaison::Ajouter);
    assert_eq!(Combinaison::depuis(false, true), Combinaison::Retirer);
    assert_eq!(Combinaison::depuis(true, true), Combinaison::Retirer);
}

#[test]
fn une_combinaison_fait_ce_qu_elle_dit_case_par_case() {
    let a = rangee(0, 3);
    let b = rangee(2, 5);

    let r = Combinaison::Remplacer
        .appliquer(Some(&a), b.clone())
        .unwrap();
    assert_eq!(r, b, "remplacer ignore ce qui était là");

    let u = Combinaison::Ajouter.appliquer(Some(&a), b.clone()).unwrap();
    assert_eq!(u.len(), 6);
    assert!((0..=5).all(|x| u.contient(BlockPos::new(x, 0, 0))));

    let d = Combinaison::Retirer.appliquer(Some(&a), b.clone()).unwrap();
    assert_eq!(d.len(), 2);
    assert!(d.contient(BlockPos::new(0, 0, 0)) && d.contient(BlockPos::new(1, 0, 0)));
    assert!(
        !d.contient(BlockPos::new(2, 0, 0)),
        "la case commune est partie"
    );

    // Ajouter à rien, c'est prendre ; retirer de rien laisse rien.
    assert_eq!(
        Combinaison::Ajouter.appliquer(None, b.clone()),
        Some(b.clone())
    );
    assert_eq!(Combinaison::Retirer.appliquer(None, b.clone()), None);
}

#[test]
fn une_selection_videe_n_est_plus_une_selection() {
    let a = rangee(0, 3);
    assert_eq!(Combinaison::Retirer.appliquer(Some(&a), a.clone()), None);
    assert_eq!(
        Combinaison::Remplacer.appliquer(Some(&a), Ensemble::new()),
        None
    );
}

#[test]
fn une_boite_ne_se_materialise_que_sous_le_plafond() {
    let petite = BBox::new(BlockPos::new(-3, -2, -1), BlockPos::new(4, 5, 6));
    let e = boite_en_cases(&petite).unwrap();
    assert_eq!(u128::from(e.len()), petite.volume());
    assert_eq!(e.bornes(), Some(petite));
    // Une région de haut en bas tient : 24 576 sections, 14 Mo de bits.
    let region = BBox::new(BlockPos::new(0, -64, 0), BlockPos::new(511, 319, 511));
    assert!(boite_en_cases(&region).is_some());
    // Seize régions, non : 226 Mo pour leur ajouter trois blocs.
    let seize = BBox::new(BlockPos::new(0, -64, 0), BlockPos::new(2047, 319, 2047));
    assert!(boite_en_cases(&seize).is_none());
}

// ── les traits ──────────────────────────────────────────────────────────────

#[test]
fn l_apercu_d_un_trait_ne_se_refait_que_quand_il_grandit() {
    let p = Pinceau {
        rayon: 1,
        ..Pinceau::default()
    };
    let mut t = TraitEnCours::new(p, But::Selection(Combinaison::Ajouter), false);
    t.trait_.ajouter(BlockPos::new(0, 0, 0));
    assert!(t.rafraichir_apercu(), "le premier aperçu se calcule");
    assert!(!t.rafraichir_apercu(), "rien n'a changé : rien à refaire");
    // La même case ne fait pas grandir le trait.
    t.trait_.ajouter(BlockPos::new(0, 0, 0));
    assert!(!t.rafraichir_apercu());
    t.trait_.ajouter(BlockPos::new(5, 0, 0));
    assert!(t.rafraichir_apercu(), "le trait a grandi");
    let (n, aretes) = t.apercu.clone().unwrap();
    assert_eq!(n, t.trait_.cases().len());
    assert!(aretes.is_some_and(|a| !a.is_empty()));
}

// ── la polyligne ────────────────────────────────────────────────────────────

#[test]
fn un_segment_se_couche_sur_l_axe_en_deca_de_22_5_degres() {
    assert_eq!(contraindre([0, 0], [10, 3]), [10, 0]);
    assert_eq!(contraindre([0, 0], [-10, 3]), [-10, 0]);
    assert_eq!(contraindre([0, 0], [2, 9]), [0, 9]);
    assert_eq!(contraindre([0, 0], [2, -9]), [0, -9]);
    // Une vraie diagonale reste une diagonale.
    assert_eq!(contraindre([0, 0], [10, 5]), [10, 5]);
    assert_eq!(contraindre([5, 5], [12, 12]), [12, 12]);
    // Le seuil, pile : tan 22,5° en millièmes accroche, un millième de plus
    // n'accroche plus.
    assert_eq!(
        contraindre([0, 0], [1000, TAN_22_5_MILLIEMES as i32]),
        [1000, 0]
    );
    assert_eq!(
        contraindre([0, 0], [1000, TAN_22_5_MILLIEMES as i32 + 1]),
        [1000, TAN_22_5_MILLIEMES as i32 + 1]
    );
    // Rien à contraindre sur le point même.
    assert_eq!(contraindre([3, 4], [3, 4]), [3, 4]);
}

#[test]
fn une_longueur_tapee_compte_les_deux_bouts_sur_l_axe_dominant() {
    // Un mur de 5 va de x à x + 4.
    assert_eq!(a_distance([0, 0], [3, 1], 5), Some([4, 0]));
    assert_eq!(a_distance([0, 0], [-1, -7], 3), Some([0, -2]));
    assert_eq!(a_distance([10, 10], [-50, 12], 12), Some([-1, 10]));
    // À égalité, X.
    assert_eq!(a_distance([0, 0], [4, 4], 2), Some([1, 0]));
    // Un bloc : le point lui-même.
    assert_eq!(a_distance([7, 8], [20, 8], 1), Some([7, 8]));
    // Indécidable ou nul.
    assert_eq!(a_distance([7, 8], [7, 8], 5), None);
    assert_eq!(a_distance([7, 8], [20, 8], 0), None);
    // Au bord du domaine, on serre au lieu de s'enrouler.
    assert_eq!(
        a_distance([i32::MAX - 1, 0], [i32::MAX, 0], SAISIE_MAX),
        Some([i32::MAX, 0])
    );
}

#[test]
fn un_clic_sur_le_dernier_point_finit_sur_le_premier_ferme() {
    let (a, b, c) = ([0, 0], [8, 0], [8, 6]);
    let mut p = Polyligne::default();
    assert_eq!(p.suivant([3, 1]), [3, 1], "sans point, rien ne contraint");
    assert_eq!(p.cliquer(a), Clic::Ajoute);
    assert_eq!(p.cliquer(a), Clic::Finit, "le même point : le tracé part");
    assert_eq!(p.points, vec![a]);
    assert_eq!(p.cliquer(b), Clic::Ajoute);
    // Deux points ne ferment rien : revenir au premier est un aller-retour.
    let mut deux = p.clone();
    assert_eq!(deux.cliquer(a), Clic::Ajoute);
    assert_eq!(deux.points, vec![a, b, a]);
    assert_eq!(p.cliquer(c), Clic::Ajoute);
    assert_eq!(p.clone().cliquer(a), Clic::Ferme);
    assert_eq!(p.clone().cliquer(c), Clic::Finit);
    // Le suivant est contraint par le DERNIER point.
    assert_eq!(p.suivant([20, 7]), [20, 6]);
}

// ── les niveaux ─────────────────────────────────────────────────────────────

#[test]
fn un_niveau_s_ajoute_un_etage_au_dessus_du_plus_haut() {
    let mut n = Niveaux::default();
    assert_eq!(n.liste.len(), 1);
    assert_eq!(n.courant().y, 64);
    let i = n.ajouter(319);
    assert_eq!((i, n.actif), (1, 1), "on l'ajoute pour y bâtir");
    assert_eq!(n.liste[1].y, 64 + n.hauteur_d_etage);
    assert_ne!(n.liste[1].nom, n.liste[0].nom);
    // Au plafond du monde, on s'arrête.
    n.hauteur_d_etage = 500;
    let j = n.ajouter(319);
    assert_eq!(n.liste[j].y, 319);
}

#[test]
fn le_dernier_niveau_reste_et_l_actif_suit_les_retraits() {
    let mut n = Niveaux::default();
    assert!(!n.retirer(0), "on bâtit toujours SUR quelque chose");
    n.ajouter(319);
    n.ajouter(319);
    assert_eq!(n.actif, 2);
    assert!(n.retirer(0));
    assert_eq!(n.actif, 1, "l'actif désigne toujours le même niveau");
    assert_eq!(n.courant().nom, "Niveau 2");
    assert!(!n.retirer(7), "hors de la liste");
    assert!(n.retirer(1));
    assert_eq!(n.actif, 0);
    assert_eq!(n.liste.len(), 1);
}

// ── la barre de blocs ───────────────────────────────────────────────────────

#[test]
fn la_barre_porte_neuf_blocs_lisibles() {
    let b = Barre::default();
    assert_eq!(b.active, 0);
    for c in &b.cases {
        assert!(tf_ops::catalogue::cle_de_bloc(c).is_ok(), "{c}");
    }
    let mut vus = b.cases.to_vec();
    vus.sort();
    vus.dedup();
    assert_eq!(vus.len(), 9, "neuf blocs différents");
}

#[test]
fn le_nom_court_garde_ce_qui_distingue() {
    assert_eq!(nom_court("minecraft:oak_planks"), "oak planks");
    assert_eq!(nom_court("oak_planks"), "oak planks");
    assert_eq!(nom_court("minecraft:oak_stairs[facing=east]"), "oak stairs");
    assert_eq!(nom_court("minecraft:oak_stairs|facing=east"), "oak stairs");
    // Un bloc custom ne se confond jamais avec un vanilla du même nom.
    assert_eq!(nom_court("minefield:oak_planks"), "m·oak planks");
    assert_ne!(nom_court("minefield:stone"), nom_court("minecraft:stone"));
}

// ── la saisie chiffrée ──────────────────────────────────────────────────────

#[test]
fn une_longueur_se_tape_chiffre_par_chiffre() {
    let mut s = Saisie::default();
    assert!(s.vide());
    assert_eq!(s.valeur(), None);
    assert!(s.chiffre(1) && s.chiffre(2));
    assert_eq!(s.valeur(), Some(12));
    assert!(!s.chiffre(10), "un chiffre est un chiffre");
    assert!(s.effacer());
    assert_eq!(s.valeur(), Some(1));
    assert!(s.effacer());
    assert!(!s.effacer(), "rien à effacer");
    // Zéro n'est pas une longueur, et ne s'empile pas.
    assert!(s.chiffre(0) && s.chiffre(0) && s.chiffre(0));
    assert_eq!(s.texte, "0");
    assert_eq!(s.valeur(), None);
    assert!(s.chiffre(7));
    assert_eq!(s.texte, "7");
}

#[test]
fn une_faute_de_frappe_ne_depasse_pas_le_plafond() {
    let mut s = Saisie::default();
    for c in SAISIE_MAX.to_string().bytes() {
        assert!(s.chiffre(c - b'0'));
    }
    assert_eq!(s.valeur(), Some(SAISIE_MAX));
    assert!(!s.chiffre(0), "un chiffre de plus passerait le plafond");
    assert_eq!(s.valeur(), Some(SAISIE_MAX));
}

// ── le rectangle ────────────────────────────────────────────────────────────

/// **Les quatre sommets, dans l'ordre du TOUR**, en partant du premier coin
/// — un mur fermé les relie dans cet ordre, et un ordre en croix (a, b, …)
/// tracerait un sablier.
#[test]
fn un_rectangle_se_parcourt_en_tournant() {
    assert_eq!(
        rectangle([0, 0], [4, 2]),
        vec![[0, 0], [4, 0], [4, 2], [0, 2]]
    );
    // Depuis n'importe quel coin, vers n'importe quel autre.
    assert_eq!(
        rectangle([4, 2], [0, 0]),
        vec![[4, 2], [0, 2], [0, 0], [4, 0]]
    );
    // Chaque côté est sur UN axe : deux sommets consécutifs partagent une
    // coordonnée, et un seul côté ne bouge pas les deux.
    for (a, b) in [([-3, 5], [7, -1]), ([10, 10], [-10, -12])] {
        let r = rectangle(a, b);
        for i in 0..4 {
            let (p, q) = (r[i], r[(i + 1) % 4]);
            assert!((p[0] == q[0]) != (p[1] == q[1]), "{p:?} → {q:?}");
        }
        assert_eq!((r[0], r[2]), (a, b), "les coins donnés sont opposés");
    }
}

/// **Un rectangle aplati n'est plus un rectangle** : une case de large est
/// un segment, une case en tout un point — jamais quatre sommets dont deux
/// confondus, qui feraient repasser le mur sur lui-même.
#[test]
fn un_rectangle_aplati_devient_segment_puis_point() {
    assert_eq!(rectangle([2, 3], [2, 9]), vec![[2, 3], [2, 9]]);
    assert_eq!(rectangle([2, 3], [8, 3]), vec![[2, 3], [8, 3]]);
    assert_eq!(rectangle([2, 3], [2, 3]), vec![[2, 3]]);
}

/// **Les dimensions tapées comptent les deux bouts**, comme une longueur :
/// une pièce de 5 × 3 va de x à x + 4 et de z à z + 2 — et part du côté
/// que montre la souris, axe par axe.
#[test]
fn un_coin_tape_compte_les_deux_bouts_du_cote_de_la_souris() {
    assert_eq!(coin_tape([0, 0], [9, 9], 5, 3), Some([4, 2]));
    assert_eq!(coin_tape([0, 0], [-9, 9], 5, 3), Some([-4, 2]));
    assert_eq!(coin_tape([0, 0], [9, -9], 5, 3), Some([4, -2]));
    assert_eq!(coin_tape([0, 0], [-1, -1], 5, 3), Some([-4, -2]));
    // La souris alignée sur un axe : vers les coordonnées croissantes.
    assert_eq!(coin_tape([0, 0], [0, 0], 5, 3), Some([4, 2]));
    assert_eq!(coin_tape([0, 0], [0, -4], 5, 3), Some([4, -2]));
    // Une dimension de 1 : le coin reste sur cet axe.
    assert_eq!(coin_tape([3, 3], [9, 9], 1, 4), Some([3, 6]));
    assert_eq!(coin_tape([3, 3], [9, 9], 0, 4), None);
    assert_eq!(coin_tape([3, 3], [9, 9], 4, 0), None);
    // Au bord des entiers, ça se serre au lieu de déborder.
    assert_eq!(
        coin_tape([i32::MAX - 1, 0], [i32::MAX, 1], SAISIE_MAX, 1),
        Some([i32::MAX, 0])
    );
}

#[test]
fn le_mode_de_trace_bascule_entre_ses_deux_valeurs() {
    for m in ModeDeTrace::TOUS {
        assert_ne!(m.autre(), m);
        assert_eq!(m.autre().autre(), m);
        assert!(!m.nom().is_empty());
    }
    assert_eq!(ModeDeTrace::default(), ModeDeTrace::Polyligne);
}

/// **Deux dimensions, séparées d'UNE virgule.** « 5,3 » est une pièce de 5
/// sur 3, « 5 » un carré ; une seconde virgule, ou une virgule en tête, ne
/// veulent rien dire et sont refusées.
#[test]
fn une_saisie_porte_une_ou_deux_dimensions() {
    let mut s = Saisie::default();
    assert!(!s.separer(), "« ,3 » ne dit pas la première dimension");
    s.chiffre(5);
    assert_eq!(s.valeur(), Some(5));
    assert_eq!(s.dimensions(), Some((5, 5)), "une seule : un carré");
    assert!(s.separer());
    assert!(!s.separer(), "une seule virgule");
    assert_eq!(s.dimensions(), None, "la seconde dimension manque");
    assert_eq!(s.valeur(), None, "un segment n'a qu'une longueur");
    s.chiffre(0);
    s.chiffre(3);
    assert_eq!(s.texte, "5,3", "le zéro de tête de la seconde se remplace");
    assert_eq!(s.dimensions(), Some((5, 3)));
    assert_eq!(s.lisible(), "5 × 3");
    assert_eq!(s.valeur(), None);
    s.effacer();
    s.effacer();
    assert_eq!(s.texte, "5");
    assert!(s.separer(), "la virgule effacée, on peut la remettre");
    s.chiffre(0);
    assert_eq!(s.dimensions(), None, "une dimension nulle ne se pose pas");
}

/// Le plafond vaut pour CHAQUE dimension, pas pour le texte entier.
#[test]
fn le_plafond_vaut_pour_chaque_dimension() {
    let mut s = Saisie::default();
    for c in SAISIE_MAX.to_string().bytes() {
        assert!(s.chiffre(c - b'0'));
    }
    assert!(s.separer());
    for c in SAISIE_MAX.to_string().bytes() {
        assert!(s.chiffre(c - b'0'));
    }
    assert!(!s.chiffre(1));
    assert_eq!(s.dimensions(), Some((SAISIE_MAX, SAISIE_MAX)));
}

// ── les raccourcis ──────────────────────────────────────────────────────────

/// Toutes les actions — écrit avec un `match` EXHAUSTIF : une action ajoutée
/// sans raccourci fera rougir la compilation de ce test, pas l'utilisateur.
fn toutes_les_actions() -> Vec<Action> {
    let temoin = |a: Action| match a {
        Action::Remplir
        | Action::Vider
        | Action::Copier
        | Action::Couper
        | Action::Tourner
        | Action::Retourner
        | Action::Dupliquer
        | Action::ToutDeselectionner
        | Action::Annuler
        | Action::Refaire
        | Action::Abandonner
        | Action::Finir
        | Action::RetirerPoint
        | Action::BasculerTrace
        | Action::VueEnPlan
        | Action::Case(_)
        | Action::Outil(_)
        | Action::Selection(_) => a,
    };
    let mut v: Vec<Action> = [
        Action::Remplir,
        Action::Vider,
        Action::Copier,
        Action::Couper,
        Action::Tourner,
        Action::Retourner,
        Action::Dupliquer,
        Action::ToutDeselectionner,
        Action::Annuler,
        Action::Refaire,
        Action::Abandonner,
        Action::Finir,
        Action::RetirerPoint,
        Action::BasculerTrace,
        Action::VueEnPlan,
    ]
    .into_iter()
    .map(temoin)
    .collect();
    v.extend((0..9).map(Action::Case));
    // **Chaque outil a sa touche**, dans les deux modes : la liste vient des
    // `TOUS` des outils, donc un outil ajouté sans lettre fait rougir
    // `chaque_action_a_son_raccourci`.
    v.extend(Outil::TOUS.map(Action::Outil));
    v.extend(OutilSelection::TOUS.map(Action::Selection));
    v
}

/// **Aucune lettre de vol sans Ctrl**, sur les deux claviers : le vol se lit
/// à la POSITION, et une lettre prise par un raccourci ne vole plus — un
/// outil sur Q aurait empêché d'aller à gauche sur un AZERTY.
#[test]
fn aucune_lettre_de_vol_n_est_un_raccourci() {
    for r in &RACCOURCIS {
        if let (Touche::Lettre(c), false) = (r.touche, r.ctrl) {
            assert!(
                !LETTRES_DE_VOL.contains(&c),
                "{} prend une lettre de vol pour « {} »",
                r.combinaison(),
                r.texte
            );
        }
    }
    // Et la liste couvre bien les deux claviers.
    for c in "wasdzq".chars() {
        assert!(LETTRES_DE_VOL.contains(&c), "{c}");
    }
}

#[test]
fn aucune_touche_ne_sert_deux_fois() {
    for (i, a) in RACCOURCIS.iter().enumerate() {
        for b in &RACCOURCIS[i + 1..] {
            assert!(
                (a.touche, a.ctrl) != (b.touche, b.ctrl),
                "{} sert à « {} » et à « {} »",
                a.combinaison(),
                a.texte,
                b.texte
            );
        }
    }
}

#[test]
fn chaque_action_a_son_raccourci() {
    for a in toutes_les_actions() {
        let r = raccourci_de(a).unwrap_or_else(|| panic!("{a:?} n'a pas de raccourci"));
        assert_eq!(action(r.touche, r.ctrl), Some(a));
        assert!(!r.texte.is_empty());
    }
}

#[test]
fn les_modificateurs_absents_comptent() {
    assert_eq!(action(Touche::Lettre('z'), true), Some(Action::Annuler));
    assert_eq!(
        action(Touche::Lettre('z'), false),
        None,
        "Z seul n'annule pas"
    );
    assert_eq!(
        action(Touche::Chiffre(1), true),
        None,
        "Ctrl+1 ne prend pas la case"
    );
    assert_eq!(action(Touche::Suppr, false), Some(Action::Vider));
    assert_eq!(action(Touche::Suppr, true), None);
}

#[test]
fn les_lettres_de_la_table_sont_en_minuscules() {
    // La coque minuscule ce que winit lui donne : une majuscule dans la table
    // serait un raccourci que personne ne peut taper.
    for r in &RACCOURCIS {
        if let Touche::Lettre(c) = r.touche {
            assert!(c.is_lowercase(), "{}", r.combinaison());
        }
    }
    let r = raccourci_de(Action::Annuler).unwrap();
    assert_eq!(r.combinaison(), "Ctrl+Z");
    assert_eq!(raccourci_de(Action::Vider).unwrap().combinaison(), "Suppr");
}

#[test]
fn seuls_annuler_refaire_et_retirer_un_point_se_repetent() {
    for a in toutes_les_actions() {
        let attendu = matches!(a, Action::Annuler | Action::Refaire | Action::RetirerPoint);
        assert_eq!(a.se_repete(), attendu, "{a:?}");
    }
}

// ── le mètre ────────────────────────────────────────────────────────────────

fn mesure(a: [i32; 3], b: [i32; 3]) -> tf_app::gestes::Mesure {
    tf_app::gestes::Mesure {
        a: BlockPos::new(a[0], a[1], a[2]),
        b: BlockPos::new(b[0], b[1], b[2]),
        fige: true,
    }
}

/// **Un mur de x = 0 à x = 9 fait DIX blocs**, et ses centres sont à neuf
/// blocs l'un de l'autre. Un constructeur compte le premier ; un mètre qui
/// ne le compterait pas ferait bâtir chaque mur un bloc trop court.
#[test]
fn le_metre_compte_ses_bornes() {
    let m = mesure([0, 64, 0], [9, 64, 0]);
    assert_eq!(m.ecart(), [9, 0, 0]);
    assert_eq!(m.blocs(), [10, 1, 1]);
    assert_eq!(m.distance(), 9.0);
    assert_eq!(m.axe(), Some(0));
    assert_eq!(m.texte(), "10 blocs est-ouest · 9 d'un centre à l'autre");
}

/// Chaque axe se nomme comme un constructeur le dit.
#[test]
fn le_metre_nomme_son_axe() {
    let m = mesure([5, 10, 5], [5, 14, 5]);
    assert_eq!(m.axe(), Some(1));
    assert_eq!(m.texte(), "5 blocs en hauteur · 4 d'un centre à l'autre");
    let m = mesure([5, 10, 5], [5, 10, -2]);
    assert_eq!(m.axe(), Some(2));
    assert_eq!(m.texte(), "8 blocs nord-sud · 7 d'un centre à l'autre");
}

/// **En diagonale, il n'y a plus UN axe** : la boîte et la distance de centre
/// à centre — 3 sur 4 donne 5, écrit « 5 » et pas « 5,0 ».
#[test]
fn le_metre_en_diagonale_donne_la_boite_et_la_distance() {
    let m = mesure([0, 0, 0], [3, 0, 4]);
    assert_eq!(m.axe(), None);
    assert_eq!(m.blocs(), [4, 1, 5]);
    assert_eq!(m.distance(), 5.0);
    assert_eq!(m.texte(), "4 × 1 × 5 blocs · diagonale 5");
    let m = mesure([0, 0, 0], [1, 1, 1]);
    assert_eq!(m.axe(), None);
    assert_eq!(m.texte(), "2 × 2 × 2 blocs · diagonale 1,7");
}

/// Deux points sur la même case : un bloc, aucun axe, et une phrase qui le
/// dit plutôt que « 1 blocs est-ouest · 0 ».
#[test]
fn le_metre_d_une_seule_case() {
    let m = mesure([7, -3, 2], [7, -3, 2]);
    assert_eq!(m.blocs(), [1, 1, 1]);
    assert_eq!(m.axe(), None);
    assert_eq!(m.distance(), 0.0);
    assert!(m.texte().starts_with("1 bloc"), "{}", m.texte());
}

/// **Le sens ne change rien** à ce qui se lit : mesurer de A vers B ou de B
/// vers A donne les mêmes blocs, le même axe, la même phrase.
#[test]
fn le_metre_ne_depend_pas_du_sens() {
    for (a, b) in [
        ([0, 64, 0], [9, 64, 0]),
        ([-5, -60, 3], [2, -58, -4]),
        ([1, 1, 1], [1, 9, 1]),
    ] {
        let (m, n) = (mesure(a, b), mesure(b, a));
        assert_eq!(m.ecart(), n.ecart().map(|d| -d));
        assert_eq!(m.blocs(), n.blocs());
        assert_eq!(m.axe(), n.axe());
        assert_eq!(m.distance(), n.distance());
        assert_eq!(m.texte(), n.texte());
        assert_eq!(m.milieu(), n.milieu());
    }
}

/// **Aux deux bouts du domaine**, l'écart ne tient pas en `i32` : le calcul
/// passe en `i64`, et le profil de test le vérifie — un débordement y panique.
#[test]
fn le_metre_aux_bouts_du_domaine_ne_deborde_pas() {
    let m = mesure([i32::MIN, 0, 0], [i32::MAX, 0, 0]);
    assert_eq!(m.ecart(), [i64::from(u32::MAX), 0, 0]);
    assert_eq!(m.blocs(), [1 << 32, 1, 1]);
    assert_eq!(m.axe(), Some(0));
}

/// **Le milieu est entre les CENTRES**, en coordonnées de monde — c'est là
/// que la vue écrit la mesure. Négatif compris : la case −1 a son centre à
/// −0,5, pas à 0,5.
#[test]
fn le_milieu_du_metre_est_entre_les_centres() {
    assert_eq!(mesure([0, 0, 0], [3, 0, 4]).milieu(), [2.0, 0.5, 2.5]);
    assert_eq!(
        mesure([-3, -64, -1], [-1, -64, -1]).milieu(),
        [-1.5, -63.5, -0.5]
    );
}

/// Un nombre à la française, au dixième, et sans « ,0 » quand il tombe juste.
#[test]
fn decimale_ecrit_a_la_francaise() {
    use tf_app::gestes::decimale;
    assert_eq!(decimale(5.0), "5");
    assert_eq!(decimale(9.49), "9,5");
    assert_eq!(decimale(2.0_f64.sqrt()), "1,4");
    assert_eq!(decimale(0.96), "1");
    assert_eq!(decimale(0.0), "0");
    assert_eq!(decimale(1234.56), "1234,6");
}

/// **Le mètre se prend à la lettre J**, comme les autres outils de
/// Conception — et la table le dit à l'aide comme aux menus.
#[test]
fn le_metre_se_prend_a_la_lettre_j() {
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('j'), false),
        Some(Action::Outil(Outil::Metre))
    );
}
