//! Les gestes de la coque, PURS : combinaisons de sélection, tracés, niveaux,
//! barre de blocs, saisie chiffrée et table des raccourcis. Rien ici n'ouvre
//! de fenêtre ni ne lit de monde.

use tf_app::etat::Outil;
use tf_app::gestes::{
    a_distance, action, boite_en_cases, coin_tape, contraindre, courbe, directrice,
    directrice_de_rayon, figure, figure_de_rayon, mesure_de_figure, nom_court, raccourci_de,
    rectangle, Action, Barre, But, Clic, Combinaison, Grandeur, ModeDeTrace, Niveaux,
    OutilSelection, Pinceau, Polyligne, ReglageFigure, Saisie, Touche, TraitEnCours,
    ANGLE_PAR_DEFAUT, LETTRES_DE_VOL, RACCOURCIS, SAISIE_MAX, TAN_22_5_MILLIEMES, TOLERANCE_COURBE,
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
    assert_eq!(p.cliquer(a, 0), Clic::Ajoute);
    assert_eq!(
        p.cliquer(a, 0),
        Clic::Finit,
        "le même point : le tracé part"
    );
    assert_eq!(p.points, vec![a]);
    assert_eq!(p.cliquer(b, 0), Clic::Ajoute);
    // Deux points ne ferment rien : revenir au premier est un aller-retour.
    let mut deux = p.clone();
    assert_eq!(deux.cliquer(a, 0), Clic::Ajoute);
    assert_eq!(deux.points, vec![a, b, a]);
    assert_eq!(p.cliquer(c, 0), Clic::Ajoute);
    assert_eq!(p.clone().cliquer(a, 0), Clic::Ferme);
    assert_eq!(p.clone().cliquer(c, 0), Clic::Finit);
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

/// Le réglage d'une SURFACE à `n` côtés, l'arc à son angle par défaut.
fn cotes(n: u32) -> ReglageFigure {
    ReglageFigure {
        cotes: n,
        angle: ANGLE_PAR_DEFAUT,
        ligne: false,
        sommets: false,
    }
}

/// Le réglage d'un arc de `angle` degrés : une LIGNE (le mur) ou une
/// surface.
fn arc_de(angle: u32, ligne: bool) -> ReglageFigure {
    ReglageFigure {
        cotes: 8,
        angle,
        ligne,
        sommets: false,
    }
}

/// **R fait le tour des modes, dans l'ordre de `TOUS`** : les deux tracés
/// par points, les deux figures par coins puis les trois par centre, et le
/// dernier ramène au premier.
#[test]
fn le_mode_de_trace_fait_le_tour_de_ses_valeurs() {
    let mut m = ModeDeTrace::default();
    assert_eq!(m, ModeDeTrace::Polyligne);
    for attendu in ModeDeTrace::TOUS {
        assert_eq!(m, attendu);
        m = m.suivant();
    }
    assert_eq!(m, ModeDeTrace::Polyligne, "le tour se referme");
    let noms: std::collections::BTreeSet<_> = ModeDeTrace::TOUS.map(|m| m.nom()).into();
    assert_eq!(noms.len(), ModeDeTrace::TOUS.len(), "un nom chacun");
    for m in ModeDeTrace::TOUS {
        // Ce qu'on tape suit le PREMIER point : un centre attend un rayon,
        // un coin des dimensions, une polyligne ou une courbe la longueur du
        // segment.
        let attendu = match (m.par_points(), m.depuis_le_centre()) {
            (true, _) => Grandeur::Longueur,
            (false, true) => Grandeur::Rayon,
            (false, false) => Grandeur::Dimensions,
        };
        assert_eq!(m.grandeur(), attendu, "{m:?}");
        // Une figure part de deux points ; deux points de polyligne ou de
        // courbe, non.
        assert_eq!(
            figure(m, [0, 0], [6, 2], cotes(8)).is_some(),
            !m.par_points(),
            "{m:?}"
        );
    }
    assert!(ModeDeTrace::Cercle.depuis_le_centre() && ModeDeTrace::Polygone.depuis_le_centre());
    assert!(ModeDeTrace::Arc.depuis_le_centre());
    assert!(!ModeDeTrace::Rectangle.depuis_le_centre() && !ModeDeTrace::Ellipse.depuis_le_centre());
    let noms: std::collections::BTreeSet<_> =
        [Grandeur::Longueur, Grandeur::Dimensions, Grandeur::Rayon]
            .map(Grandeur::nom)
            .into();
    assert_eq!(noms.len(), 3);
}

/// **Deux points, une figure** — celle que le générateur rend, et la case
/// visée par le second point tombe SUR l'anneau du cercle : c'est elle
/// qu'on a désignée comme son bord.
#[test]
fn deux_points_font_la_figure_du_generateur() {
    use tf_ops::figure;
    let a = [7, -3];
    assert_eq!(
        figure(ModeDeTrace::Rectangle, a, [2, 5], cotes(8)),
        Some(Ok(rectangle(a, [2, 5])))
    );
    assert_eq!(
        figure(ModeDeTrace::Ellipse, a, [-13, 11], cotes(8)),
        Some(figure::ellipse(a, [-13, 11]))
    );
    let anneau = |points: &[[i32; 2]]| -> std::collections::HashSet<[i32; 2]> {
        tf_ops::trace::mur(points, true, 0, 1, 1)
            .unwrap()
            .rangees()
            .iter()
            .flat_map(|&(z, x0, x1)| (x0..=x1).map(move |x| [x, z]))
            .collect()
    };
    for dx in -25..=25 {
        for dz in -25..=25 {
            let b = [a[0] + dx, a[1] + dz];
            let Some(Ok(c)) = figure(ModeDeTrace::Cercle, a, b, cotes(8)) else {
                panic!("({dx}, {dz})")
            };
            assert!(anneau(&c).contains(&b), "({dx}, {dz}) : hors de l'anneau");
            // Le polygone se tourne vers la souris parmi ses orientations
            // symétriques, à la même distance.
            let r = tf_ops::axe::rayon_arrondi(dx.into(), dz.into()) as u32;
            assert_eq!(
                figure(ModeDeTrace::Polygone, a, b, cotes(7)),
                Some(figure::polygone(
                    a,
                    r,
                    7,
                    figure::pas_le_plus_proche(7, dx.into(), dz.into())
                ))
            );
        }
    }
    // Trop loin : refusée, en le disant.
    assert!(matches!(
        figure(ModeDeTrace::Cercle, a, [a[0] + 600, a[1]], cotes(8)),
        Some(Err(tf_ops::trace::Refus::FigureTropGrande { .. }))
    ));
    // Jusqu'à l'autre bout des entiers — un rayon qu'un `u32` ne tient plus :
    // refusée aussi, jamais ramenée à un point.
    for m in [ModeDeTrace::Cercle, ModeDeTrace::Polygone] {
        assert!(
            matches!(
                figure(m, [i32::MIN, i32::MIN], [i32::MAX, i32::MAX], cotes(8)),
                Some(Err(tf_ops::trace::Refus::FigureTropGrande { .. }))
            ),
            "{m:?}"
        );
    }
}

/// **Un rayon tapé** : le cercle ne regarde pas la souris ; le polygone s'y
/// tourne, et sans elle met un côté face au nord.
#[test]
fn un_rayon_tape_fait_le_cercle_et_le_polygone() {
    use tf_ops::figure;
    let a = [0, 0];
    for vers in [[0, 0], [9, 2], [-4, -30]] {
        assert_eq!(
            figure_de_rayon(ModeDeTrace::Cercle, a, vers, 6, cotes(8)),
            Some(figure::cercle(a, 6))
        );
    }
    assert_eq!(
        figure_de_rayon(ModeDeTrace::Polygone, a, [0, 0], 10, cotes(6)),
        Some(figure::polygone(
            a,
            10,
            6,
            figure::pas_le_plus_proche(6, 0, 0)
        ))
    );
    assert_eq!(
        figure_de_rayon(ModeDeTrace::Polygone, a, [0, -40], 12, cotes(5)),
        Some(figure::polygone(a, 12, 5, 15)),
        "un sommet au nord : trois quarts de tour, en pas de 90/5 degrés"
    );
    for m in [
        ModeDeTrace::Polyligne,
        ModeDeTrace::Rectangle,
        ModeDeTrace::Ellipse,
    ] {
        assert_eq!(figure_de_rayon(m, a, [3, 3], 6, cotes(8)), None, "{m:?}");
    }
}

/// **Seul l'arc d'un tracé en LIGNE reste ouvert** : le mur suit la courbe ;
/// une surface prend la part de tarte, et toute autre figure se ferme, ligne
/// ou non.
#[test]
fn seul_l_arc_d_un_mur_reste_ouvert() {
    for m in ModeDeTrace::TOUS {
        assert!(m.fermee(false), "{m:?} en surface");
        assert_eq!(m.fermee(true), m != ModeDeTrace::Arc, "{m:?} en ligne");
    }
}

/// **Deux points, un arc** : le générateur au rayon ARRONDI, tourné vers la
/// direction la plus proche de la souris — l'arc ouvert pour une ligne, le
/// secteur pour une surface. Dès 45°, la case visée est SUR ce qu'on pose :
/// elle est sur l'anneau, comme pour le cercle, et à moins de 22,5° du
/// milieu de l'arc.
#[test]
fn deux_points_font_l_arc_ou_le_secteur_du_generateur() {
    use tf_ops::figure;
    let a = [-4, 9];
    let cases = |points: &[[i32; 2]], ligne: bool| -> std::collections::HashSet<[i32; 2]> {
        if ligne {
            tf_ops::trace::mur(points, false, 0, 1, 1)
        } else {
            tf_ops::trace::dalle(points, 0, 1)
        }
        .unwrap()
        .rangees()
        .iter()
        .flat_map(|&(z, x0, x1)| (x0..=x1).map(move |x| [x, z]))
        .collect()
    };
    for dx in -16i32..=16 {
        for dz in -16i32..=16 {
            let b = [a[0] + dx, a[1] + dz];
            let r = tf_ops::axe::rayon_arrondi(dx.into(), dz.into()) as u32;
            let h = figure::huitieme_le_plus_proche(dx.into(), dz.into());
            for angle in [45, 90, 180, 300] {
                let arc = figure(ModeDeTrace::Arc, a, b, arc_de(angle, true));
                assert_eq!(arc, Some(figure::arc(a, r, h, angle)), "({dx}, {dz})");
                let secteur = figure(ModeDeTrace::Arc, a, b, arc_de(angle, false));
                assert_eq!(
                    secteur,
                    Some(figure::secteur(a, r, h, angle)),
                    "({dx}, {dz})"
                );
                assert!(
                    cases(&arc.unwrap().unwrap(), true).contains(&b),
                    "({dx}, {dz}), {angle}° : hors de l'arc"
                );
                assert!(
                    cases(&secteur.unwrap().unwrap(), false).contains(&b),
                    "({dx}, {dz}), {angle}° : hors du secteur"
                );
            }
        }
    }
}

/// **Un rayon tapé tourne l'arc vers la souris** — vers le nord sans elle,
/// comme le haut d'une vue en plan.
#[test]
fn un_rayon_tape_tourne_l_arc_vers_la_souris() {
    use tf_ops::figure;
    let a = [5, 5];
    for (vers, huitieme) in [([5, 5], 6), ([40, 6], 0), ([5, 30], 2), ([-20, 30], 3)] {
        for ligne in [true, false] {
            let attendu = if ligne {
                figure::arc(a, 7, huitieme, 120)
            } else {
                figure::secteur(a, 7, huitieme, 120)
            };
            assert_eq!(
                figure_de_rayon(ModeDeTrace::Arc, a, vers, 7, arc_de(120, ligne)),
                Some(attendu),
                "{vers:?}, ligne : {ligne}"
            );
        }
    }
}

// ── le tracé de Suivre ──────────────────────────────────────────────────────

/// Le réglage de l'outil Suivre : une LIGNE, par ses sommets.
fn suivre(cotes: u32, angle: u32) -> ReglageFigure {
    ReglageFigure {
        cotes,
        angle,
        ligne: true,
        sommets: true,
    }
}

/// **Deux clics font le tracé que Suivre envoie** — celui du MOTEUR, exact,
/// et non le contour en marches de la figure : le rectangle en polyligne
/// fermée (un segment s'il est plat), l'ellipse de sa boîte, le cercle au
/// rayon arrondi de la figure, le polygone par ses SOMMETS, l'arc tourné
/// vers la souris. Le rayon tapé donne ce que donnent deux clics à ce
/// rayon, et ce que le moteur refuserait se refuse avec ses mots.
#[test]
fn deux_clics_font_le_trace_que_suivre_envoie() {
    use tf_ops::figure;
    use tf_ops::suivre::Directrice;
    let r = suivre(6, 120);
    let (a, b) = ([5, 5], [13, 8]);
    let norm = |d: Directrice| Some(d.normaliser());
    assert_eq!(directrice(ModeDeTrace::Polyligne, a, b, r), None);
    assert_eq!(
        directrice(ModeDeTrace::Rectangle, a, b, r),
        norm(Directrice::Polyligne {
            points: rectangle(a, b),
            fermee: true
        })
    );
    assert_eq!(
        directrice(ModeDeTrace::Rectangle, a, [13, 5], r),
        norm(Directrice::Polyligne {
            points: vec![a, [13, 5]],
            fermee: false
        })
    );
    assert_eq!(
        directrice(ModeDeTrace::Ellipse, b, a, r),
        norm(Directrice::Ellipse { a, b })
    );
    // (8, 3) : √73 ≈ 8,54 — le rayon arrondi de la figure, 9.
    let rayon = tf_ops::axe::rayon_arrondi(8, 3) as u32;
    assert_eq!(rayon, 9);
    assert_eq!(
        directrice(ModeDeTrace::Cercle, a, b, r),
        norm(Directrice::Cercle { centre: a, rayon })
    );
    let pas = figure::pas_le_plus_proche(6, 8, 3);
    let sommets = figure::sommets_du_polygone(a, rayon, 6, pas).unwrap();
    assert_eq!(
        directrice(ModeDeTrace::Polygone, a, b, r),
        norm(Directrice::Polyligne {
            points: sommets.clone(),
            fermee: true
        })
    );
    // La figure de l'aperçu dit les MÊMES sommets.
    assert_eq!(figure(ModeDeTrace::Polygone, a, b, r), Some(Ok(sommets)));
    assert_eq!(
        directrice(ModeDeTrace::Arc, a, b, r),
        norm(Directrice::Arc {
            centre: a,
            rayon,
            huitieme: figure::huitieme_le_plus_proche(8, 3),
            angle: 120
        })
    );
    for mode in [ModeDeTrace::Cercle, ModeDeTrace::Polygone, ModeDeTrace::Arc] {
        assert_eq!(
            directrice_de_rayon(mode, a, b, rayon, r),
            directrice(mode, a, b, r),
            "{mode:?}"
        );
        // Suivre parcourt des sommets, quoi que dise le réglage.
        let r2 = ReglageFigure {
            sommets: false,
            ..r
        };
        assert_eq!(
            directrice(mode, a, b, r2),
            directrice(mode, a, b, r),
            "{mode:?}"
        );
    }
    assert_eq!(directrice_de_rayon(ModeDeTrace::Ellipse, a, b, 4, r), None);
    // Un polygone plus large que les figures se refuse avec leurs mots.
    let Some(Err(m)) = directrice(ModeDeTrace::Polygone, a, [a[0] + 600, a[1]], r) else {
        panic!("un polygone de 1 201 blocs de large se refuse");
    };
    assert!(m.contains("figure trop grande"), "{m}");
    // Un rayon nul n'est pas un tracé : le moteur le dit, la coque aussi.
    let Some(Err(m)) = directrice(ModeDeTrace::Cercle, a, a, r) else {
        panic!("un cercle de rayon nul se refuse");
    };
    assert!(m.contains("rayon"), "{m}");
    // Un angle hors de ses bornes est ramené, comme celui de la figure.
    assert_eq!(
        directrice(ModeDeTrace::Arc, a, b, suivre(6, 5000)),
        directrice(ModeDeTrace::Arc, a, b, suivre(6, figure::ANGLE_MAX))
    );
}

/// Ce qu'un mur d'une case couvre le long de ces points.
fn sous_le_trait(points: &[[i32; 2]], ferme: bool) -> std::collections::BTreeSet<(i32, i32)> {
    tf_ops::trace::mur(points, ferme, 0, 1, 1)
        .expect("une figure se pose")
        .rangees()
        .iter()
        .flat_map(|&(z, a, b)| (a..=b).map(move |x| (x, z)))
        .collect()
}

/// **La figure dessinée est le tracé du moteur, au bloc près** : l'aperçu
/// de Suivre dessine la figure du cercle, de l'arc et de l'ellipse — un
/// contour en marches —, et le profil pose sa colonne d'écart 0 SOUS elle,
/// sur chaque case ; aucune case de la figure n'est à plus d'un bloc du
/// tracé. Les marches sont plus épaisses que l'anneau exact : l'égalité
/// serait fausse, l'encadrement est ce que l'aperçu promet. Croisé au champ
/// du moteur, case par case, dans une boîte qui déborde de tous les côtés.
#[test]
fn la_figure_dessinee_est_le_trace_du_moteur_au_bloc_pres() {
    let cas = [
        (ModeDeTrace::Cercle, [0, 0], [7, 3]),
        (ModeDeTrace::Cercle, [4, -2], [16, -2]),
        (ModeDeTrace::Cercle, [0, 0], [1, 0]),
        (ModeDeTrace::Arc, [0, 0], [9, 4]),
        (ModeDeTrace::Arc, [0, 0], [-6, -6]),
        (ModeDeTrace::Ellipse, [0, 0], [13, 7]),
        (ModeDeTrace::Ellipse, [-3, 2], [8, 2]),
        (ModeDeTrace::Ellipse, [0, 0], [20, 21]),
    ];
    for angle in [45, 120, 270] {
        let r = suivre(6, angle);
        for (mode, a, b) in cas {
            let f = figure(mode, a, b, r).unwrap().unwrap();
            let ferme = mode.fermee(true);
            let anneau = sous_le_trait(&f, ferme && f.len() > 2);
            let champ = directrice(mode, a, b, r).unwrap().unwrap().champ();
            let d = |&(x, z): &(i32, i32)| champ.ecart(i64::from(x), i64::from(z)).map(|e| e.d);
            let nuls: Vec<(i32, i32)> = (-30..=30)
                .flat_map(|z| (-30..=30).map(move |x| (x, z)))
                .filter(|c| d(c) == Some(0))
                .collect();
            let quoi = format!("{mode:?} {a:?} {b:?}, {angle}°");
            assert!(!nuls.is_empty(), "{quoi}");
            for c in &nuls {
                assert!(
                    anneau.contains(c),
                    "{quoi} : {c:?} est sur le tracé, pas sous la figure"
                );
            }
            for c in &anneau {
                assert!(
                    d(c).is_some_and(|e| e.abs() <= 1),
                    "{quoi} : la figure passe en {c:?}, à {:?} du tracé",
                    d(c)
                );
            }
        }
    }
}

/// **Ce que la fiche écrit d'une figure** : des blocs bornes comprises, et
/// le diamètre d'un cercle — `2r + 1`, la règle du demi-bloc.
#[test]
fn la_fiche_mesure_chaque_figure() {
    assert_eq!(
        mesure_de_figure(ModeDeTrace::Polyligne, [0, 0], [4, 2], cotes(8)),
        None
    );
    assert_eq!(
        mesure_de_figure(ModeDeTrace::Rectangle, [0, 0], [4, 2], cotes(8)).unwrap(),
        "rectangle : 5 × 3 blocs"
    );
    assert_eq!(
        mesure_de_figure(ModeDeTrace::Ellipse, [0, 0], [-20, 14], cotes(8)).unwrap(),
        "ellipse : 21 × 15 blocs"
    );
    assert_eq!(
        mesure_de_figure(ModeDeTrace::Cercle, [1, 1], [4, 5], cotes(8)).unwrap(),
        "cercle : rayon 5 · 11 blocs de diamètre"
    );
    assert_eq!(
        mesure_de_figure(ModeDeTrace::Polygone, [0, 0], [0, -12], cotes(2)).unwrap(),
        "polygone à 3 côtés : rayon 12",
        "les côtés ramenés comme le générateur les ramène"
    );
    assert_eq!(
        mesure_de_figure(ModeDeTrace::Polygone, [0, 0], [0, -12], cotes(900)).unwrap(),
        "polygone à 64 côtés : rayon 12"
    );
    // L'arc d'un mur, le secteur d'une surface ; l'angle ramené comme le
    // générateur le ramène.
    for (reglage, attendu) in [
        (arc_de(180, true), "arc de 180° : rayon 12"),
        (arc_de(90, false), "secteur de 90° : rayon 12"),
        (arc_de(0, true), "arc de 1° : rayon 12"),
        (arc_de(400, false), "secteur de 359° : rayon 12"),
    ] {
        assert_eq!(
            mesure_de_figure(ModeDeTrace::Arc, [0, 0], [0, -12], reglage).unwrap(),
            attendu
        );
    }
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
        | Action::VueEnElevation
        | Action::RangerPlan
        | Action::NouvelleVue
        | Action::Orbite
        | Action::MonterCouche
        | Action::DescendreCouche
        | Action::CouperLaVue
        | Action::Case(_)
        | Action::Vue(_)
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
        Action::VueEnElevation,
        Action::RangerPlan,
        Action::NouvelleVue,
        Action::Orbite,
        Action::MonterCouche,
        Action::DescendreCouche,
        Action::CouperLaVue,
    ]
    .into_iter()
    .map(temoin)
    .collect();
    v.extend((0..9).map(Action::Case));
    v.extend((0..9).map(Action::Vue));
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
        Some(Action::Vue(0)),
        "Ctrl+1 va à la PREMIÈRE vue — il ne prend pas la case"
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

/// Ce qui se répète touche tenue : annuler, refaire, retirer un point — et
/// la couche, qu'on fait défiler comme dans Litematica.
#[test]
fn seuls_annuler_refaire_retirer_un_point_et_la_couche_se_repetent() {
    for a in toutes_les_actions() {
        let attendu = matches!(
            a,
            Action::Annuler
                | Action::Refaire
                | Action::RetirerPoint
                | Action::MonterCouche
                | Action::DescendreCouche
        );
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

/// **Le texte se prend à la lettre Y** — la seule lettre encore libre qui
/// ne soit pas une lettre de vol.
#[test]
fn le_texte_se_prend_a_la_lettre_y() {
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('y'), false),
        Some(Action::Outil(Outil::Texte))
    );
}

/// **Le chemin se prend à Ctrl+L** : toutes les lettres sans Ctrl sont
/// prises — vingt outils et le vol. La lettre est celle du lasso : on trace
/// une LIGNE.
#[test]
fn le_chemin_se_prend_a_ctrl_l() {
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('l'), true),
        Some(Action::Outil(Outil::Chemin))
    );
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('l'), false),
        Some(Action::Selection(tf_app::gestes::OutilSelection::Lasso)),
        "sans Ctrl, L reste le lasso"
    );
}

/// **Le dégradé se prend à Ctrl+I** : c'est une PEINTURE, donc la lettre
/// du pinceau, avec Ctrl puisque toutes les lettres seules sont prises.
#[test]
fn le_degrade_se_prend_a_ctrl_i() {
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('i'), true),
        Some(Action::Outil(Outil::Degrade))
    );
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('i'), false),
        Some(Action::Outil(Outil::Peindre)),
        "sans Ctrl, I reste le pinceau"
    );
}

/// **Le bruit se prend à Ctrl+B** — B comme bruit, avec Ctrl puisque B
/// seul est la baguette, qu'on ne déplace pas.
#[test]
fn le_bruit_se_prend_a_ctrl_b() {
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('b'), true),
        Some(Action::Outil(Outil::Bruit))
    );
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('b'), false),
        Some(Action::Selection(tf_app::gestes::OutilSelection::Baguette)),
        "sans Ctrl, B reste la baguette"
    );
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

// ── la forme posée au clic ──────────────────────────────────────────────────

use tf_app::gestes::{
    axes_de_forme, placer_forme, taille_liee, taille_monde, GenreDeForme, Pivot, ReglageForme,
    TAILLE_FORME_MAX,
};

fn reglage(genre: GenreDeForme, taille: [u32; 3]) -> ReglageForme {
    ReglageForme {
        genre,
        taille,
        liees: false,
        ..ReglageForme::default()
    }
}

/// Le nombre de cases de chaque ÉTAGE de la forme, de sa base à son sommet.
fn etages(f: &ReglageForme) -> Vec<u64> {
    let s = f.taille_serree();
    (0..s[1])
        .map(|j| {
            let mut n = 0;
            for i in 0..s[0] {
                for k in 0..s[2] {
                    n += u64::from(f.contient(i, j, k));
                }
            }
            n
        })
        .collect()
}

fn total(f: &ReglageForme) -> u64 {
    etages(f).iter().sum()
}

#[test]
fn une_sphere_de_taille_impaire_est_celle_de_worldedit() {
    // La règle est celle du moteur — le CENTRE de la case dans la sphère de
    // rayon r + ½ —, écrite autrement : croisée case par case, pleine et
    // creuse. Aucune case n'est sur la frontière (Σd² entier contre
    // (r + ½)² qui ne l'est pas), donc l'égalité est exacte.
    for r in 0..=12u32 {
        let t = 2 * r + 1;
        for creux in 0..=r {
            let mut f = reglage(GenreDeForme::Sphere, [t; 3]);
            f.creux = creux;
            let c = r as i32;
            let mut moteur = tf_ops::Forme::sphere([c; 3], f64::from(r));
            if creux > 0 {
                moteur = moteur.creuse(f64::from(creux));
            }
            for i in 0..t {
                for j in 0..t {
                    for k in 0..t {
                        assert_eq!(
                            f.contient(i, j, k),
                            moteur.contient(i as i32, j as i32, k as i32),
                            "rayon {r}, creux {creux}, case ({i}, {j}, {k})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn chaque_etage_d_un_cylindre_est_le_disque_de_worldedit() {
    for r in 0..=10u32 {
        let t = 2 * r + 1;
        let f = reglage(GenreDeForme::Cylindre, [t, 3, t]);
        let c = r as i32;
        let moteur = tf_ops::Forme::cylindre([c, 1, c], f64::from(r), 2.0);
        for i in 0..t {
            for j in 0..3 {
                for k in 0..t {
                    assert_eq!(
                        f.contient(i, j, k),
                        moteur.contient(i as i32, j as i32, k as i32),
                        "rayon {r}, case ({i}, {j}, {k})"
                    );
                }
            }
        }
    }
}

#[test]
fn une_pyramide_monte_par_marches_d_un_bloc() {
    use GenreDeForme::Pyramide;
    // Neuf de large, cinq de haut : la pente d'un escalier, une marche par
    // côté et par étage.
    assert_eq!(
        etages(&reglage(Pyramide, [9, 5, 9])),
        vec![81, 49, 25, 9, 1]
    );
    // En largeur PAIRE, la pointe est un carré de quatre — pas un vide.
    assert_eq!(etages(&reglage(Pyramide, [8, 4, 8])), vec![64, 36, 16, 4]);
    // Les tailles liées donnent exactement la première.
    let mut f = reglage(Pyramide, taille_liee(Pyramide, 9));
    f.liees = true;
    assert_eq!(etages(&f), vec![81, 49, 25, 9, 1]);
}

#[test]
fn une_pointe_ne_disparait_jamais() {
    // Quelles que soient largeur et hauteur, aucun étage d'un cône ou d'une
    // pyramide n'est vide, et chacun tient dans celui du dessous.
    for g in [GenreDeForme::Cone, GenreDeForme::Pyramide] {
        for l in 1..=18 {
            for h in 1..=18 {
                let f = reglage(g, [l, h, l]);
                let e = etages(&f);
                assert!(e.iter().all(|&n| n > 0), "{g:?} {l} × {h} : {e:?}");
                for j in 1..h {
                    for i in 0..l {
                        for k in 0..l {
                            assert!(
                                !f.contient(i, j, k) || f.contient(i, j - 1, k),
                                "{g:?} {l} × {h} : ({i}, {j}, {k}) flotte"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn chaque_forme_est_symetrique() {
    // Le centre d'une case se calcule (2c + 1 − s) / s : une case et sa
    // symétrique donnent deux opposés EXACTS, donc aucune forme ne penche
    // d'un ulp. Une forme qui pencherait se verrait sur un dôme de cent
    // blocs, jamais dans un test d'égalité de comptes.
    use GenreDeForme::*;
    for g in GenreDeForme::TOUS {
        for taille in [
            [1, 1, 1],
            [2, 3, 2],
            [7, 5, 9],
            [8, 8, 8],
            [10, 4, 6],
            [13, 13, 13],
        ] {
            for creux in [0, 1, 2] {
                let mut f = reglage(g, taille);
                f.creux = creux;
                let s = f.taille_serree();
                for i in 0..s[0] {
                    for j in 0..s[1] {
                        for k in 0..s[2] {
                            let v = f.contient(i, j, k);
                            let ctx = format!("{g:?} {taille:?} creux {creux} ({i}, {j}, {k})");
                            assert_eq!(v, f.contient(s[0] - 1 - i, j, k), "{ctx}");
                            assert_eq!(v, f.contient(i, j, s[2] - 1 - k), "{ctx}");
                            if matches!(g, Sphere | Cube | Cylindre | Tore) && !f.a_une_base() {
                                assert_eq!(v, f.contient(i, s[1] - 1 - j, k), "{ctx}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn une_coque_a_l_epaisseur_demandee() {
    use GenreDeForme::*;
    let mut f = reglage(Cube, [10, 10, 10]);
    f.creux = 2;
    f.ouverte = false;
    assert_eq!(total(&f), 1000 - 6 * 6 * 6);
    // Ouverte, l'intérieur descend jusqu'à la base : plus de plancher.
    f.ouverte = true;
    assert_eq!(total(&f), 1000 - 6 * 8 * 6);
    assert_eq!(etages(&f)[0], 100 - 36);
    // Une sphère n'a pas de base : « ouverte » ne la change pas.
    let mut s = reglage(Sphere, [11; 3]);
    s.creux = 2;
    let fermee = total(&s);
    s.ouverte = false;
    assert_eq!(total(&s), fermee);
    // Un creux plus épais que la forme ne la vide pas : elle reste pleine.
    let mut p = reglage(Cube, [4, 4, 4]);
    p.creux = 2;
    assert_eq!(total(&p), 64);
    // Un dôme creux ouvert : sa base est un ANNEAU, pas un disque.
    let mut d = reglage(Dome, [15, 8, 15]);
    let plein = etages(&d)[0];
    d.creux = 2;
    let anneau = etages(&d)[0];
    assert!(anneau > 0 && anneau < plein, "{anneau} sur {plein}");
}

#[test]
fn une_forme_se_couche_le_long_de_la_face() {
    // Un cône : ses étages vont de la face vers la pointe le long de `haut`,
    // quelle que soit la face — une tranche du monde à la distance j de la
    // face porte exactement l'étage j.
    let mut f = reglage(GenreDeForme::Cone, [9, 5, 7]);
    f.creux = 1;
    let attendus = etages(&f);
    for haut in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ] {
        let w = taille_monde(f.taille_serree(), haut).unwrap();
        let min = BlockPos::new(100, -20, 7);
        let b = BBox::new(
            min,
            BlockPos::new(
                min.x + w[0] as i32 - 1,
                min.y + w[1] as i32 - 1,
                min.z + w[2] as i32 - 1,
            ),
        );
        let e = f.cases_dans(&b, haut).unwrap();
        assert_eq!(e.len(), total(&f), "{haut:?}");
        let (axes, renverse) = axes_de_forme(haut).unwrap();
        let a = axes[1];
        let bas = [b.min.x, b.min.y, b.min.z][a];
        let haut_ = [b.max.x, b.max.y, b.max.z][a];
        for (j, &n) in attendus.iter().enumerate() {
            let pos = if renverse {
                haut_ - j as i32
            } else {
                bas + j as i32
            };
            let compte = e.cases().filter(|p| [p.x, p.y, p.z][a] == pos).count() as u64;
            assert_eq!(compte, n, "{haut:?}, étage {j}");
        }
        // La largeur reste horizontale tant qu'elle le peut.
        assert_ne!(axes[0], 1, "{haut:?}");
    }
}

#[test]
fn une_forme_refuse_une_boite_qui_n_est_pas_la_sienne() {
    let f = reglage(GenreDeForme::Sphere, [5, 5, 5]);
    let b = BBox::new(BlockPos::new(0, 0, 0), BlockPos::new(4, 4, 5));
    assert!(f.cases_dans(&b, [0, 1, 0]).is_none());
    let b = BBox::new(BlockPos::new(0, 0, 0), BlockPos::new(4, 4, 4));
    assert!(f.cases_dans(&b, [0, 2, 0]).is_none());
    assert!(f.cases_dans(&b, [1, 1, 0]).is_none());
    assert_eq!(f.cases_dans(&b, [0, 1, 0]).unwrap().len(), total(&f));
}

#[test]
fn la_forme_s_assied_sur_la_face_visee() {
    let mut f = reglage(GenreDeForme::Sphere, [9, 9, 9]);
    let case = BlockPos::new(10, 64, -3);
    let dessus = BlockPos::new(10, 65, -3);
    // Posée : elle part de la case d'AVANT et monte.
    let (b, haut) = placer_forme(&f, case, dessus, false).unwrap();
    assert_eq!(haut, [0, 1, 0]);
    assert_eq!(
        b,
        BBox::new(BlockPos::new(6, 65, -7), BlockPos::new(14, 73, 1))
    );
    // Creusée : elle part de la case VISÉE et descend dans la matière.
    let (b, haut) = placer_forme(&f, case, dessus, true).unwrap();
    assert_eq!(haut, [0, -1, 0]);
    assert_eq!(
        b,
        BBox::new(BlockPos::new(6, 56, -7), BlockPos::new(14, 64, 1))
    );
    // Centrée : autour de la case visée, debout, pour les deux boutons.
    f.pivot = Pivot::Centree;
    for creuser in [false, true] {
        let (b, haut) = placer_forme(&f, case, dessus, creuser).unwrap();
        assert_eq!(haut, [0, 1, 0]);
        assert_eq!(
            b,
            BBox::new(BlockPos::new(6, 60, -7), BlockPos::new(14, 68, 1))
        );
    }
    // En taille paire, la case de plus va du côté positif.
    let f = reglage(GenreDeForme::Cube, [8, 8, 8]);
    let (b, _) = placer_forme(&f, case, dessus, false).unwrap();
    assert_eq!((b.min.x, b.max.x), (7, 14));
    assert_eq!((b.min.z, b.max.z), (-6, 1));
}

#[test]
fn contre_un_mur_la_forme_en_sort_et_sous_un_plafond_elle_pend() {
    let f = reglage(GenreDeForme::Cone, [9, 5, 7]);
    let case = BlockPos::new(0, 0, 0);
    // Face est : la hauteur part vers +x, la largeur reste horizontale (z).
    let (b, haut) = placer_forme(&f, case, BlockPos::new(1, 0, 0), false).unwrap();
    assert_eq!(haut, [1, 0, 0]);
    assert_eq!(b.size(), (5, 7, 9));
    assert_eq!((b.min.x, b.max.x), (1, 5));
    // Face ouest : vers −x.
    let (b, _) = placer_forme(&f, case, BlockPos::new(-1, 0, 0), false).unwrap();
    assert_eq!((b.min.x, b.max.x), (-5, -1));
    // Dessous d'un plafond : la boîte descend depuis la case d'avant, et la
    // pointe est en BAS.
    let (b, haut) = placer_forme(&f, case, BlockPos::new(0, -1, 0), false).unwrap();
    assert_eq!(haut, [0, -1, 0]);
    assert_eq!((b.min.y, b.max.y), (-5, -1));
    let e = f.cases_dans(&b, haut).unwrap();
    let pointe = e.cases().filter(|p| p.y == -5).count();
    let base = e.cases().filter(|p| p.y == -1).count();
    assert!(pointe < base, "pointe {pointe}, base {base}");
}

#[test]
fn placer_une_forme_au_bout_du_monde_ne_deborde_pas() {
    let f = reglage(GenreDeForme::Sphere, [9, 9, 9]);
    let case = BlockPos::new(i32::MAX - 1, 0, 0);
    let pose = BlockPos::new(i32::MAX, 0, 0);
    assert!(placer_forme(&f, case, pose, false).is_none());
    // Deux cases qui ne sont pas voisines : ni panique, ni forme.
    let loin = BlockPos::new(i32::MIN, 0, 0);
    assert!(placer_forme(&f, loin, pose, false).is_none());
    assert!(placer_forme(&f, case, BlockPos::new(i32::MAX - 1, 2, 0), false).is_none());
    // La plus grande forme, au bord du domaine, rend None sans paniquer.
    let g = reglage(GenreDeForme::Cube, [TAILLE_FORME_MAX; 3]);
    let bord = BlockPos::new(i32::MIN, i32::MIN, i32::MIN);
    let dessous = BlockPos::new(i32::MIN, i32::MIN + 1, i32::MIN);
    assert!(placer_forme(&g, dessous, bord, false).is_none());
}

#[test]
fn les_tailles_liees_gardent_les_proportions() {
    use GenreDeForme::*;
    assert_eq!(taille_liee(Sphere, 9), [9, 9, 9]);
    assert_eq!(taille_liee(Cube, 4), [4, 4, 4]);
    assert_eq!(taille_liee(Cylindre, 6), [6, 6, 6]);
    assert_eq!(taille_liee(Dome, 9), [9, 5, 9]);
    assert_eq!(taille_liee(Cone, 10), [10, 5, 10]);
    assert_eq!(taille_liee(Pyramide, 8), [8, 4, 8]);
    assert_eq!(taille_liee(Tore, 9), [9, 3, 9]);
    assert_eq!(taille_liee(Tore, 2), [2, 1, 2]);
    assert_eq!(taille_liee(Sphere, 0), [1, 1, 1]);
    assert_eq!(taille_liee(Cube, 10_000), [TAILLE_FORME_MAX; 3]);
}

#[test]
fn un_tore_a_un_trou_et_un_tube_rond() {
    let f = reglage(GenreDeForme::Tore, [15, 5, 15]);
    // Le centre est vide — c'est un tore, pas un disque.
    assert!(!f.contient(7, 2, 7));
    // Le tube passe au milieu de la hauteur, à mi-chemin du bord.
    assert!(f.contient(2, 2, 7) && f.contient(12, 2, 7));
    // Rond en blocs : aussi épais qu'il est haut, à mi-hauteur.
    let rangee: Vec<bool> = (0..15).map(|i| f.contient(i, 2, 7)).collect();
    let tube = rangee[..7].iter().filter(|&&b| b).count();
    assert_eq!(tube, 5, "{rangee:?}");
}

#[test]
fn la_forme_se_prend_a_la_lettre_f() {
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('f'), false),
        Some(Action::Outil(Outil::Forme))
    );
    // Ctrl + F reste « Remplir ».
    assert_eq!(
        tf_app::gestes::action(Touche::Lettre('f'), true),
        Some(Action::Remplir)
    );
}

#[test]
fn un_dome_s_assied_sur_un_disque_plein() {
    // Sa base est le disque entier du cylindre de même largeur, et chaque
    // étage est plus petit que celui du dessous — une coupole, pas une
    // sphère posée sur sa pointe.
    let d = etages(&reglage(GenreDeForme::Dome, [9, 5, 9]));
    let disque = etages(&reglage(GenreDeForme::Cylindre, [9, 1, 9]))[0];
    assert_eq!(d[0], disque, "{d:?}");
    assert!(d.windows(2).all(|w| w[0] > w[1]), "{d:?}");
}

#[test]
fn la_base_d_un_cone_ou_d_une_pyramide_est_entiere() {
    // Quelle que soit la hauteur — une pyramide PLATE comprise —, la base a
    // toute sa largeur : carrée pour la pyramide, le disque du cylindre pour
    // le cône. Prendre le rayon d'un étage en son MILIEU rognerait l'anneau
    // extérieur dès que la forme est plus large que deux fois sa hauteur.
    for l in 1..=20u32 {
        let disque = etages(&reglage(GenreDeForme::Cylindre, [l, 1, l]))[0];
        for h in 1..=20 {
            let p = etages(&reglage(GenreDeForme::Pyramide, [l, h, l]));
            assert_eq!(p[0], u64::from(l * l), "pyramide {l} × {h}");
            let c = etages(&reglage(GenreDeForme::Cone, [l, h, l]));
            assert_eq!(c[0], disque, "cône {l} × {h}");
        }
    }
}

/// **Des niveaux TAPÉS** — un nom et sa hauteur par niveau, l'étoile sur
/// celui où l'on bâtit. Le nom se coupe au DERNIER deux-points : un nom peut
/// en porter un. Ce qui ne se lit pas est refusé en nommant le morceau,
/// jamais deviné.
#[test]
fn des_niveaux_se_tapent() {
    use tf_app::gestes::Niveaux;
    let (n, actif) = Niveaux::depuis_texte(" Sol:-10 ; Étage 1 : -5 * ;Toit:2;").unwrap();
    let lus: Vec<(&str, i32)> = n.liste.iter().map(|n| (n.nom.as_str(), n.y)).collect();
    assert_eq!(lus, [("Sol", -10), ("Étage 1", -5), ("Toit", 2)]);
    assert_eq!((actif, n.actif), (Some(1), 1));
    assert_eq!(n.hauteur_d_etage, Niveaux::default().hauteur_d_etage);
    let (n, actif) = Niveaux::depuis_texte("Salle : des fêtes:70").unwrap();
    assert_eq!(
        (n.liste[0].nom.as_str(), n.liste[0].y, actif, n.actif),
        ("Salle : des fêtes", 70, None, 0)
    );
    for (t, dit) in [
        ("Sol", "« Sol »"),
        (":64", "pas de nom"),
        ("Sol:haut", "« haut »"),
        ("", "aucun niveau"),
        (" ; ", "aucun niveau"),
        ("A:1*;B:2*", "une seule étoile"),
    ] {
        let erreur = Niveaux::depuis_texte(t).unwrap_err();
        assert!(erreur.contains(dit), "{t:?} : {erreur}");
    }
}

// ── la boîte d'un trait de relief ───────────────────────────────────────────

/// **La boîte qu'un trait de relief fait lire couvre ce que chaque surface
/// doit atteindre, et rien de plus.** Une surface peut être à n'importe
/// quelle hauteur des cases du trait ; de là elle va à sa cible — monter de
/// `d`, le niveau, un point de la rampe entre ses deux bouts — et emporte sa
/// PEAU, les deux blocs sous le plus bas des deux. La boîte est l'union de
/// tout ça sur toutes les hauteurs de départ, serrée au monde : plus petite,
/// une surface sortirait de ce que le moteur lit ; plus grande, un trait
/// ramasserait un toit de feuilles au-dessus de lui. Ses colonnes sont
/// celles du trait.
#[test]
fn la_boite_du_relief_couvre_ce_que_la_surface_atteint() {
    use tf_app::gestes::GesteRelief::{self, Aplanir, Elever, Pente};
    use tf_world::coords::Height;
    let monde = Height::MODERNE;
    let pente = |a: i32, b: i32| Pente {
        depuis: BlockPos::new(-40, a, 7),
        vers: BlockPos::new(30, b, -2),
    };
    let gestes: [GesteRelief; 10] = [
        Elever(5),
        Elever(-7),
        Elever(400),
        Elever(-400),
        Aplanir(-30),
        Aplanir(300),
        Aplanir(12),
        pente(0, 40),
        pente(40, 0),
        pente(-70, 330),
    ];
    for geste in gestes {
        for (b, h) in [(10, 14), (-64, -60), (315, 319), (-64, 319), (3, 3)] {
            let cases = BBox::new(BlockPos::new(3, b, -2), BlockPos::new(9, h, 4));
            let boite = geste.boite(cases, monde);
            assert_eq!(
                (boite.min.x, boite.min.z, boite.max.x, boite.max.z),
                (3, -2, 9, 4),
                "{geste:?} : les colonnes du trait"
            );
            let cibles = |s: i32| match geste {
                Elever(d) => (s + d, s + d),
                Aplanir(y) => (y, y),
                Pente { depuis, vers } => (depuis.y.min(vers.y), depuis.y.max(vers.y)),
            };
            let serrer = |y: i32| y.clamp(monde.min_y, monde.max_y);
            let (mut bas, mut haut) = (i32::MAX, i32::MIN);
            for s in b..=h {
                let (t0, t1) = cibles(s);
                bas = bas.min(serrer(s.min(t0) - 2));
                haut = haut.max(serrer(s.max(t1)));
            }
            assert_eq!(
                (boite.min.y, boite.max.y),
                (bas, haut),
                "{geste:?} sur des cases de {b} à {h}"
            );
        }
    }
}

/// **Descendre, c'est une hauteur NÉGATIVE** — le mot du descripteur
/// (« négatif : descendre ») ; zéro n'en est pas une. Le journal et le
/// bouton de la sélection le disent pareil.
#[test]
fn abaisser_c_est_une_hauteur_negative() {
    use tf_app::gestes::GesteRelief::Elever;
    for (d, du_trait, de_la_selection) in [
        (-2, "Relief · abaisser", "Abaisser la sélection"),
        (-1, "Relief · abaisser", "Abaisser la sélection"),
        (0, "Relief · élever", "Élever la sélection"),
        (1, "Relief · élever", "Élever la sélection"),
    ] {
        assert_eq!(Elever(d).libelle(), du_trait, "{d}");
        assert_eq!(Elever(d).libelle_selection(), de_la_selection, "{d}");
    }
}

// ── le pot de peinture ──────────────────────────────────────────────────────

/// **Le pot se prend à Ctrl+G** — le G du pot de Photoshop ; G seul reste
/// l'outil Composant.
#[test]
fn le_pot_se_prend_a_ctrl_g() {
    assert_eq!(
        action(Touche::Lettre('g'), true),
        Some(Action::Outil(Outil::PotDePeinture))
    );
    assert_eq!(
        action(Touche::Lettre('g'), false),
        Some(Action::Outil(Outil::Composant)),
        "sans Ctrl, G reste le composant"
    );
}

/// **Le tampon se prend à Ctrl+U** — U seul reste le pinceau de sélection
/// de l'Édition.
#[test]
fn le_tampon_se_prend_a_ctrl_u() {
    assert_eq!(
        action(Touche::Lettre('u'), true),
        Some(Action::Outil(Outil::Tampon))
    );
    assert_eq!(
        action(Touche::Lettre('u'), false),
        Some(Action::Selection(tf_app::gestes::OutilSelection::Pinceau)),
        "sans Ctrl, U reste le pinceau de sélection"
    );
}

/// **La portée est un cube autour du départ, bornée au monde** : sa
/// demi-arête est la portée, serrée de 1 à `PORTEE_POT_MAX` ; en hauteur,
/// le monde la coupe ; un départ hors du monde n'a pas de boîte.
#[test]
fn la_portee_du_pot_est_un_cube_borne_au_monde() {
    use tf_app::gestes::{ReglageRemplissage, PORTEE_POT_MAX};
    use tf_world::coords::Height;
    let monde = Height {
        min_y: -64,
        max_y: 319,
    };
    let p = |x, y, z| BlockPos::new(x, y, z);
    let b = |a: [i32; 3], c: [i32; 3]| BBox::new(p(a[0], a[1], a[2]), p(c[0], c[1], c[2]));
    let mut r = ReglageRemplissage::default();
    assert_eq!(r.portee, 32);
    assert_eq!(
        r.boite(p(10, 70, -5), monde),
        Some(b([-22, 38, -37], [42, 102, 27]))
    );
    // Le fond et le plafond du monde coupent la boîte, jamais les côtés.
    assert_eq!(
        r.boite(p(0, -60, 0), monde),
        Some(b([-32, -64, -32], [32, -28, 32]))
    );
    assert_eq!(
        r.boite(p(0, 310, 0), monde),
        Some(b([-32, 278, -32], [32, 319, 32]))
    );
    // Les deux bouts du monde sont DEDANS ; un bloc de plus, dehors.
    assert!(r.boite(p(0, -64, 0), monde).is_some());
    assert!(r.boite(p(0, 319, 0), monde).is_some());
    assert_eq!(r.boite(p(0, -65, 0), monde), None);
    assert_eq!(r.boite(p(0, 320, 0), monde), None);

    // La portée se serre : zéro vaut un, au-delà du plafond vaut le plafond.
    r.portee = 0;
    assert_eq!(r.boite(p(0, 0, 0), monde), Some(b([-1, -1, -1], [1, 1, 1])));
    r.portee = 1;
    assert_eq!(r.boite(p(0, 0, 0), monde), Some(b([-1, -1, -1], [1, 1, 1])));
    r.portee = PORTEE_POT_MAX + 50;
    let m = PORTEE_POT_MAX as i32;
    assert_eq!(
        r.boite(p(0, 100, 0), monde),
        Some(b([-m, 100 - m, -m], [m, 100 + m, m]))
    );
    // Au bord des entiers, la boîte sature au lieu de déborder — aux quatre
    // bouts : chacun a son addition ou sa soustraction.
    let bout = r.boite(p(i32::MAX, 0, i32::MIN), monde).unwrap();
    assert_eq!((bout.max.x, bout.min.z), (i32::MAX, i32::MIN));
    let bout = r.boite(p(i32::MIN, 0, i32::MAX), monde).unwrap();
    assert_eq!((bout.min.x, bout.max.z), (i32::MIN, i32::MAX));
}

/// **La plus grande portée du pot passe la garde du moteur, et pèse ce que
/// la fiche annonce** : 226 Mo lus d'un coup. Au-delà de la garde, le pot à
/// fond serait refusé à chaque clic ; un plafond changé sans changer
/// l'annonce mentirait sur ce qu'un clic coûte.
#[test]
fn la_plus_grande_portee_du_pot_passe_la_garde_du_moteur() {
    use tf_app::gestes::{ReglageRemplissage, PORTEE_POT_MAX};
    use tf_world::coords::Height;
    let r = ReglageRemplissage {
        portee: PORTEE_POT_MAX,
        ..Default::default()
    };
    let boite = r.boite(BlockPos::new(0, 100, 0), Height::MODERNE).unwrap();
    let m = tf_ops::catalogue::descripteur("remplissage")
        .and_then(|d| d.cout.materialise)
        .expect("le remplissage matérialise");
    let cases = m
        .verifier(&boite)
        .expect("la garde laisse passer le pot à fond");
    assert_eq!(cases * m.octets, 225_861_727, "« 226 Mo » dans la fiche");
}

/// **Les mots du pot sont ceux que le moteur relit** — pour CHAQUE
/// combinaison d'étendue, de ressemblance et de bord, par le normaliseur et
/// `construire`, le chemin de toute opération. Le catalogue retombe sur son
/// défaut devant un mot qu'il ne connaît pas : un mot mal recopié ici ne
/// planterait rien, il remplirait autrement — « rogner » au lieu de
/// « refuser », un cube de verre au milieu de la plaine.
#[test]
fn les_mots_du_pot_sont_ceux_que_le_moteur_relit() {
    use tf_app::gestes::ReglageRemplissage;
    use tf_ops::catalogue::{construire, Composee, Travail};
    use tf_ops::remplissage::{Bord, Etendue, Ressemblance};
    use tf_world::selection::DIRECTIONS;
    let mut i = tf_anvil::Interner::new();
    let mut vus = 0;
    for etendue in Etendue::TOUTES {
        for ressemblance in Ressemblance::TOUTES {
            for bord in Bord::TOUS {
                for face in DIRECTIONS {
                    let r = ReglageRemplissage {
                        etendue,
                        ressemblance,
                        bord,
                        portee: 9,
                    };
                    let depart = BlockPos::new(-3, 70, 12);
                    let p = r.params("minecraft:glass", depart, face);
                    let t = construire("remplissage", &p, &mut i).unwrap();
                    let Travail::Composee(Composee::Remplissage {
                        bloc,
                        depart: d,
                        etendue: e,
                        face: f,
                        critere,
                        bord: b,
                    }) = t
                    else {
                        panic!("{t:?}")
                    };
                    assert_eq!(bloc, "minecraft:glass");
                    assert_eq!(d, [-3, 70, 12]);
                    assert_eq!((e, critere, b, f), (etendue, ressemblance, bord, face));
                    vus += 1;
                }
            }
        }
    }
    assert_eq!(vus, 4 * 2 * 2 * 6);
}

// ── Suivre : la polyligne qui monte, et l'enroulement ───────────────────────

/// **Une polyligne retient la hauteur de chaque clic** — et la rend tant que
/// chaque point a la sienne ; retirer un point retire sa hauteur ; un point
/// posé autrement, sans hauteur, rend le tracé plat.
#[test]
fn une_polyligne_retient_la_hauteur_de_chaque_clic() {
    use tf_app::gestes::{Clic, Polyligne};
    let mut p = Polyligne::default();
    assert_eq!(p.cliquer([0, 0], 64), Clic::Ajoute);
    assert_eq!(p.cliquer([5, 0], 67), Clic::Ajoute);
    assert_eq!(
        p.cliquer([5, 0], 70),
        Clic::Finit,
        "le dernier point recliqué"
    );
    assert_eq!(p.hauteurs(), Some(&[64, 67][..]));
    assert_eq!(p.retirer(), Some([5, 0]));
    assert_eq!(p.hauteurs(), Some(&[64][..]));
    p.points.push([9, 9]);
    assert_eq!(p.hauteurs(), None, "un point sans hauteur");
    assert_eq!(p.retirer(), Some([9, 9]));
    assert_eq!(p.hauteurs(), Some(&[64][..]));
    p.retirer();
    assert_eq!(p.retirer(), None);
}

/// **`enrouler` fait monter un cercle ou un arc, et rien d'autre** : un
/// cercle part de la direction de son second point, un arc de son bout, en
/// un tour ; un polygone, un rectangle, une ellipse restent plats ; un pas
/// nul ne change rien ; un pas hors des bornes est refusé avec les mots du
/// moteur.
#[test]
fn enrouler_fait_monter_un_cercle_ou_un_arc() {
    use tf_app::gestes::{enrouler, MonteeDeSuivre};
    use tf_ops::suivre::{Directrice, Montee, PAS_MAX};
    let m = MonteeDeSuivre {
        pas: 6,
        tours: 3,
        horaire: false,
    };
    let cercle = Directrice::Cercle {
        centre: [5, 5],
        rayon: 7,
    };
    let enroule = |base: Directrice, tours, depuis| Directrice::Montante {
        base: Box::new(base),
        montee: Montee::Spirale {
            pas: 6,
            tours,
            depuis,
            horaire: false,
        },
    };
    for (b, depuis) in [
        ([12, 5], 0),
        ([10, 10], 1),
        ([5, 12], 2),
        ([-2, 5], 4),
        ([5, -2], 6),
    ] {
        assert_eq!(
            enrouler(cercle.clone(), m, [5, 5], b),
            Ok(enroule(cercle.clone(), 3, depuis)),
            "{b:?}"
        );
    }
    let arc = Directrice::Arc {
        centre: [5, 5],
        rayon: 7,
        huitieme: 3,
        angle: 120,
    };
    assert_eq!(
        enrouler(arc.clone(), m, [5, 5], [0, 9]),
        Ok(enroule(arc, 1, 0))
    );
    for plat in [
        Directrice::Polyligne {
            points: vec![[0, 0], [5, 0], [5, 5]],
            fermee: true,
        },
        Directrice::Ellipse {
            a: [0, 0],
            b: [9, 4],
        },
    ] {
        assert_eq!(enrouler(plat.clone(), m, [0, 0], [9, 9]), Ok(plat));
    }
    let zero = MonteeDeSuivre { pas: 0, ..m };
    assert_eq!(
        enrouler(cercle.clone(), zero, [5, 5], [12, 5]),
        Ok(cercle.clone())
    );
    let trop = MonteeDeSuivre {
        pas: PAS_MAX + 1,
        ..m
    };
    let e = enrouler(cercle, trop, [5, 5], [12, 5]).unwrap_err();
    assert!(e.contains("blocs par tour"), "{e}");
}

// ── la courbe ──────────────────────────────────────────────────────────────

/// **La Catmull-Rom centripète, écrite AUTREMENT** — sous sa forme de
/// Hermite, tangentes calculées depuis les quatre points, et non par la
/// pyramide de Barry et Goldman que l'outil Chemin évalue : les deux sont
/// la même courbe, et ce n'est vrai que si les deux codes sont justes.
/// En coordonnées de CENTRES de case (`p + 0,5`), le point `s` de [0, 1]
/// du tronçon `q[1]` → `q[2]`.
fn hermite_centripete(q: [[f64; 2]; 4], s: f64) -> [f64; 2] {
    let d = |a: [f64; 2], b: [f64; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let t01 = d(q[0], q[1]).sqrt().max(1e-9);
    let t12 = d(q[1], q[2]).sqrt().max(1e-9);
    let t23 = d(q[2], q[3]).sqrt().max(1e-9);
    let tangente = |k: usize| {
        let pente = |a: [f64; 2], b: [f64; 2], t: f64| [(b[0] - a[0]) / t, (b[1] - a[1]) / t];
        let (m1, m2, m3) = if k == 1 {
            (
                pente(q[0], q[1], t01),
                pente(q[0], q[2], t01 + t12),
                pente(q[1], q[2], t12),
            )
        } else {
            (
                pente(q[1], q[2], t12),
                pente(q[1], q[3], t12 + t23),
                pente(q[2], q[3], t23),
            )
        };
        [t12 * (m1[0] - m2[0] + m3[0]), t12 * (m1[1] - m2[1] + m3[1])]
    };
    let (m1, m2) = (tangente(1), tangente(2));
    let (s2, s3) = (s * s, s * s * s);
    let h = [
        2.0 * s3 - 3.0 * s2 + 1.0,
        s3 - 2.0 * s2 + s,
        -2.0 * s3 + 3.0 * s2,
        s3 - s2,
    ];
    std::array::from_fn(|k| h[0] * q[1][k] + h[1] * m1[k] + h[2] * q[2][k] + h[3] * m2[k])
}

/// La vraie courbe, finement : les centres des nœuds, des voisins FANTÔMES
/// aux bouts d'une courbe ouverte — le reflet du voisin réel.
fn vraie_courbe(noeuds: &[[i32; 2]], fermee: bool) -> Vec<[f64; 2]> {
    let c: Vec<[f64; 2]> = noeuds
        .iter()
        .map(|&[x, z]| [f64::from(x) + 0.5, f64::from(z) + 0.5])
        .collect();
    let n = c.len() as isize;
    let point = |i: isize| -> [f64; 2] {
        if fermee {
            c[i.rem_euclid(n) as usize]
        } else if i < 0 {
            [2.0 * c[0][0] - c[1][0], 2.0 * c[0][1] - c[1][1]]
        } else if i >= n {
            let (a, b) = (c[n as usize - 1], c[n as usize - 2]);
            [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]]
        } else {
            c[i as usize]
        }
    };
    let troncons = if fermee { n } else { n - 1 };
    let mut v = Vec::new();
    for i in 0..troncons {
        let q = [point(i - 1), point(i), point(i + 1), point(i + 2)];
        for k in 0..400 {
            v.push(hermite_centripete(q, f64::from(k) / 400.0));
        }
    }
    v.push(point(if fermee { 0 } else { n - 1 }));
    v
}

fn distance_au_trace(p: [f64; 2], trace: &[[f64; 2]], fermee: bool) -> f64 {
    let n = trace.len();
    let segments = if fermee { n } else { n - 1 };
    (0..segments.max(1))
        .map(|i| {
            let (a, b) = (trace[i], trace[(i + 1) % n]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let l2 = ab[0] * ab[0] + ab[1] * ab[1];
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            ((p[0] - a[0] - t * ab[0]).powi(2) + (p[1] - a[1] - t * ab[1]).powi(2)).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// **La courbe passe par CHAQUE point cliqué, dans l'ordre, et ne s'écarte
/// pas de la vraie** — celle que la forme de Hermite recalcule — de plus que
/// sa tolérance et un demi-bloc d'arrondi par axe : chaque sommet est près
/// de la vraie courbe, et chaque point de la vraie courbe près du tracé.
/// Ouverte, elle part du premier point et finit sur le dernier ; fermée,
/// elle part du premier, et sa fermeture y revient. Jamais deux sommets
/// pareils d'affilée.
#[test]
fn la_courbe_passe_par_chaque_point_et_suit_la_vraie() {
    let cas: Vec<Vec<[i32; 2]>> = vec![
        vec![[0, 0], [10, 8], [20, 0], [30, 8]],
        vec![[0, 0], [40, 3], [41, 30], [-5, 28]],
        vec![[-12, -7], [3, -20], [25, 2], [6, 19], [-18, 11]],
        vec![[0, 0], [2, 1], [60, 1], [61, 3]],
        vec![
            [100, 100],
            [130, 90],
            [170, 120],
            [160, 170],
            [110, 160],
            [90, 130],
        ],
        // Des courbes SERRÉES : une épingle, un zigzag d'un bloc, une boucle
        // de trois cases — là où deux sommets gardés tomberaient dans la
        // même case.
        vec![[0, 0], [10, 0], [0, 1]],
        vec![[0, 0], [1, 10], [2, 0], [3, 10], [4, 0]],
        vec![[0, 0], [3, 0], [3, 2], [0, 2]],
        vec![[0, 0], [2, 1], [0, 2], [2, 3]],
        vec![[5, 5], [30, 6], [6, 7], [31, 8]],
    ];
    let marge = TOLERANCE_COURBE + std::f64::consts::FRAC_1_SQRT_2 + 1e-9;
    for noeuds in &cas {
        for fermee in [false, true] {
            let (points, h) = courbe(noeuds, None, fermee).unwrap();
            assert!(h.is_none());
            let mut suite = points.iter();
            for n in noeuds {
                assert!(
                    suite.any(|p| p == n),
                    "{noeuds:?} fermée {fermee} : le point {n:?} manque, ou pas dans l'ordre"
                );
            }
            assert_eq!(points[0], noeuds[0]);
            if fermee {
                assert_ne!(
                    points.last(),
                    Some(&points[0]),
                    "la fermeture relie, sans le répéter"
                );
            } else {
                assert_eq!(points.last(), noeuds.last());
            }
            assert!(points.windows(2).all(|w| w[0] != w[1]), "{points:?}");
            let centres: Vec<[f64; 2]> = points
                .iter()
                .map(|&[x, z]| [f64::from(x) + 0.5, f64::from(z) + 0.5])
                .collect();
            let vraie = vraie_courbe(noeuds, fermee);
            for &c in &centres {
                let d = distance_au_trace(c, &vraie, fermee);
                assert!(
                    d <= marge,
                    "{noeuds:?} : un sommet à {d} de la vraie courbe"
                );
            }
            for &v in &vraie {
                let d = distance_au_trace(v, &centres, fermee);
                assert!(d <= marge, "{noeuds:?} : la vraie courbe à {d} du tracé");
            }
        }
    }
}

/// **Peu de sommets pour beaucoup de courbe** : huit points sur un cercle de
/// quarante blocs — une arène ronde — tiennent en quelques dizaines de
/// sommets, assez pour suivre le rond, assez peu pour qu'un élément les
/// garde sans peine.
#[test]
fn une_courbe_garde_peu_de_sommets() {
    let noeuds: Vec<[i32; 2]> = (0..8)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::TAU / 8.0;
            [
                (40.0 * a.cos()).round() as i32,
                (40.0 * a.sin()).round() as i32,
            ]
        })
        .collect();
    let (points, _) = courbe(&noeuds, None, true).unwrap();
    assert!(
        (16..=96).contains(&points.len()),
        "{} sommets pour un rond de 40",
        points.len()
    );
}

/// **Des points alignés restent une ligne** : la courbe n'a rien à arrondir,
/// et part par les seuls points cliqués. Moins de trois points distincts
/// partent tels quels — un clic répété ne compte pas —, et une courbe
/// « fermée » sur deux points n'a rien à fermer.
#[test]
fn des_points_alignes_ou_trop_peu_ne_s_arrondissent_pas() {
    let alignes = [[0, 0], [10, 0], [20, 0], [30, 0]];
    for fermee in [false, true] {
        let (p, _) = courbe(&alignes, None, fermee).unwrap();
        if !fermee {
            assert_eq!(p, alignes.to_vec());
        }
    }
    let diagonale = [[0, 0], [7, 7], [14, 14]];
    assert_eq!(
        courbe(&diagonale, None, false).unwrap().0,
        diagonale.to_vec()
    );
    assert_eq!(
        courbe(&[[3, 4], [3, 4], [9, 1]], Some(&[1, 2, 5]), true).unwrap(),
        (vec![[3, 4], [9, 1]], Some(vec![1, 5]))
    );
    assert_eq!(courbe(&[[3, 4]], None, false).unwrap().0, vec![[3, 4]]);
    // Une boucle qui repasse par son premier point est la même boucle.
    let triangle = [[0, 0], [20, 3], [8, 17]];
    assert_eq!(
        courbe(
            &[triangle[0], triangle[1], triangle[2], triangle[0]],
            None,
            true
        )
        .unwrap()
        .0,
        courbe(&triangle, None, true).unwrap().0
    );
    assert_eq!(courbe(&[], None, false).unwrap().0, Vec::<[i32; 2]>::new());
}

/// **La hauteur suit la LONGUEUR de courbe** : chaque point garde la sienne
/// exactement, et entre deux points elle va de l'une à l'autre sans revenir
/// en arrière ni sortir de l'intervalle — une rampe qui tourne. Fermée, la
/// dernière marche redescend vers le premier point. Des hauteurs qui ne
/// sont pas une par point sont ignorées : la courbe ne les invente pas.
#[test]
fn la_hauteur_d_une_courbe_suit_sa_longueur() {
    let noeuds = [[0, 0], [20, 10], [40, 0], [60, 10]];
    let hauteurs = [0, 12, 12, -4];
    let (points, h) = courbe(&noeuds, Some(&hauteurs), false).unwrap();
    let h = h.expect("une hauteur par sommet");
    assert_eq!(h.len(), points.len());
    let rangs: Vec<usize> = noeuds
        .iter()
        .map(|n| points.iter().position(|p| p == n).expect("chaque point"))
        .collect();
    for (k, &i) in rangs.iter().enumerate() {
        assert_eq!(h[i], hauteurs[k], "le point {k} garde sa hauteur");
    }
    for k in 0..3 {
        let (lo, hi) = (
            hauteurs[k].min(hauteurs[k + 1]),
            hauteurs[k].max(hauteurs[k + 1]),
        );
        let tronçon = &h[rangs[k]..=rangs[k + 1]];
        assert!(tronçon.iter().all(|y| (lo..=hi).contains(y)), "{tronçon:?}");
        let monte = hauteurs[k + 1] >= hauteurs[k];
        assert!(
            tronçon
                .windows(2)
                .all(|w| if monte { w[0] <= w[1] } else { w[0] >= w[1] }),
            "{tronçon:?}"
        );
    }
    // Le premier tronçon monte de 12 sur une vingtaine de blocs : il passe
    // par des hauteurs intermédiaires, il ne saute pas d'un coup.
    assert!(
        h[rangs[0]..rangs[1]].iter().any(|&y| y > 0 && y < 12),
        "{h:?}"
    );
    let (pf, hf) = courbe(&noeuds[..3], Some(&hauteurs[..3]), true).unwrap();
    let hf = hf.unwrap();
    assert_eq!(pf[0], noeuds[0]);
    assert!(
        hf.last().copied().unwrap() >= 0 && hf.last().copied().unwrap() < 12,
        "fermée, elle redescend vers le premier point : {hf:?}"
    );
    assert_eq!(courbe(&noeuds, Some(&[1, 2]), false).unwrap().1, None);
}

/// **Une courbe trop chargée se refuse en parlant de TRACÉ** — ses mots, pas
/// ceux de l'outil Chemin dont elle emprunte la courbe.
#[test]
fn une_courbe_de_trop_de_points_se_refuse() {
    let noeuds: Vec<[i32; 2]> = (0..65).map(|i| [i * 3, (i % 2) * 5]).collect();
    let refus = courbe(&noeuds, None, false).unwrap_err();
    assert!(
        refus.contains("tracé") && !refus.contains("chemin"),
        "{refus}"
    );
}

/// **La courbe se clique point par point**, comme la polyligne : pas de
/// « deux clics » à annoncer, une longueur à taper, et elle suit la
/// polyligne dans l'ordre de R — passer de l'une à l'autre garde les points.
#[test]
fn la_courbe_se_clique_point_par_point() {
    assert!(ModeDeTrace::Courbe.par_points() && ModeDeTrace::Polyligne.par_points());
    assert_eq!(
        ModeDeTrace::TOUS.iter().filter(|m| m.par_points()).count(),
        2
    );
    assert_eq!(ModeDeTrace::Polyligne.suivant(), ModeDeTrace::Courbe);
    assert_eq!(ModeDeTrace::Courbe.deux_clics(), None);
    assert!(!ModeDeTrace::Courbe.depuis_le_centre());
    assert_eq!(ModeDeTrace::Courbe.grandeur(), Grandeur::Longueur);
    assert_eq!(ModeDeTrace::Courbe.nom(), "Courbe");
}

/// **La pente d'une rampe en courbe est constante le long de la courbe** :
/// la hauteur de chaque sommet est celle de sa place en LONGUEUR — pas en
/// nombre d'échantillons, que l'échantillonnage resserre où la courbe va
/// vite. Mesurée sur la VRAIE courbe (la forme de Hermite), la place d'un
/// sommet à une case et la tolérance près.
#[test]
fn la_pente_d_une_courbe_suit_sa_longueur() {
    let noeuds = [[0, 0], [40, 30], [4, 60], [70, 80]];
    let hauteurs = [0, 60, 60, 60];
    let (points, h) = courbe(&noeuds, Some(&hauteurs), false).unwrap();
    let h = h.unwrap();
    let fin = points.iter().position(|p| *p == noeuds[1]).unwrap();
    // Le premier tronçon de la vraie courbe, et sa longueur cumulée.
    let c = |p: [i32; 2]| [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5];
    let fantome = [
        2.0 * c(noeuds[0])[0] - c(noeuds[1])[0],
        2.0 * c(noeuds[0])[1] - c(noeuds[1])[1],
    ];
    let q = [fantome, c(noeuds[0]), c(noeuds[1]), c(noeuds[2])];
    let vraie: Vec<[f64; 2]> = (0..=4000)
        .map(|k| hermite_centripete(q, f64::from(k) / 4000.0))
        .collect();
    let mut cumul = vec![0.0f64];
    for w in vraie.windows(2) {
        let d = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
        cumul.push(cumul.last().unwrap() + d);
    }
    let l = *cumul.last().unwrap();
    let marge = 60.0 * (std::f64::consts::FRAC_1_SQRT_2 + TOLERANCE_COURBE) / l + 0.5 + 1e-9;
    let mut pire = 0.0f64;
    for i in 0..=fin {
        let p = c(points[i]);
        let k = (0..vraie.len())
            .min_by(|&a, &b| {
                let da = (vraie[a][0] - p[0]).powi(2) + (vraie[a][1] - p[1]).powi(2);
                let db = (vraie[b][0] - p[0]).powi(2) + (vraie[b][1] - p[1]).powi(2);
                da.total_cmp(&db)
            })
            .unwrap();
        let voulu = 60.0 * cumul[k] / l;
        let ecart = (f64::from(h[i]) - voulu).abs();
        pire = pire.max(ecart);
        assert!(
            ecart <= marge,
            "sommet {i} {:?} : hauteur {} pour {voulu:.2}",
            points[i],
            h[i]
        );
    }
    assert!(
        pire > 0.0 || fin < 3,
        "un tronçon de soixante blocs de montée a des sommets entre deux"
    );
}

/// **Jamais deux sommets pareils d'affilée**, ni une boucle qui répète son
/// premier point à la fin — sur des milliers de courbes SERRÉES tirées au
/// hasard (trois à six points dans un carré de deux à treize blocs,
/// épingles et zigzags compris). Un sommet répété ferait un tronçon de
/// longueur nulle, que Suivre refuserait ; la courbe ne fait pas de garde
/// pour l'éviter, c'est ce test qui tient la propriété.
#[test]
fn jamais_deux_sommets_pareils_d_affilee() {
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut tirer = |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n) as i32
    };
    let mut courbes = 0;
    for _ in 0..6000 {
        let k = 3 + tirer(4) as usize;
        let etendue = 2 + tirer(12) as u64;
        let noeuds: Vec<[i32; 2]> = (0..k).map(|_| [tirer(etendue), tirer(etendue)]).collect();
        for fermee in [false, true] {
            let (p, _) = courbe(&noeuds, None, fermee).unwrap();
            assert!(
                p.windows(2).all(|w| w[0] != w[1]),
                "{noeuds:?} fermée {fermee} : {p:?}"
            );
            if fermee && p.len() > 1 {
                assert_ne!(p.last(), p.first(), "{noeuds:?} : {p:?}");
            }
            courbes += 1;
        }
    }
    assert_eq!(courbes, 12_000);
}

/// **L'aide nomme le MODE où mène une action**, lu sur l'outil : « Monde ·
/// Peindre », « Dessin · Mur » — jamais recopié dans le texte de la table,
/// qui ne nomme aucun mode.
#[test]
fn l_aide_des_raccourcis_nomme_le_mode_de_l_outil() {
    use tf_app::etat::nom_du_mode;
    use tf_app::gestes::mode_de_l_action;
    use tf_render::controles::Mode;
    for r in RACCOURCIS {
        for m in ["Monde", "Dessin", "Édition", "Conception"] {
            assert!(
                !r.texte.starts_with(&format!("{m} ·")),
                "« {} » : le mode se lit sur l'outil",
                r.texte
            );
        }
    }
    for o in Outil::TOUS {
        let r = raccourci_de(Action::Outil(o)).unwrap();
        assert_eq!(mode_de_l_action(r.action), Some(o.mode()));
        assert!(
            r.libelle()
                .starts_with(&format!("{} · ", nom_du_mode(o.mode()))),
            "{o:?} : {}",
            r.libelle()
        );
    }
    for o in OutilSelection::TOUS {
        let r = raccourci_de(Action::Selection(o)).unwrap();
        assert!(r.libelle().starts_with("Monde · "), "{}", r.libelle());
    }
    let r = raccourci_de(Action::Annuler).unwrap();
    assert_eq!(mode_de_l_action(r.action), None);
    assert_eq!(r.libelle(), r.texte, "une action sans mode garde son texte");
    assert_eq!(nom_du_mode(Mode::Edition), "Monde");
    assert_eq!(nom_du_mode(Mode::Conception), "Dessin");
}

/// **Deux lettres pour un bloc sans icône** : les initiales des deux premiers
/// mots qui comptent — les petits mots sautés —, les deux premières lettres
/// d'un mot seul, « ? » quand il n'y a rien à lire.
#[test]
fn le_monogramme_prend_les_mots_qui_comptent() {
    use tf_app::gestes::monogramme;
    for (nom, attendu) in [
        ("Encrier avec plume", "EP"),
        ("Bûche en acacia taillée (variante 1)", "BA"),
        ("Chaise de la reine", "CR"),
        ("De la chaux", "Ch"),
        ("Ardoise", "Ar"),
        ("ardoise", "Ar"),
        ("ÉTAGÈRE", "Ét"),
        ("x", "X"),
        ("oak stairs", "OS"),
        ("m·oak chair", "MO"),
        ("", "?"),
        ("de la", "?"),
        ("  —  ", "?"),
    ] {
        assert_eq!(monogramme(nom), attendu, "« {nom} »");
    }
}

// ── la forme au huitième près ───────────────────────────────────────────────

fn boite_de(f: &tf_app::gestes::ReglageForme, haut: [i32; 3]) -> BBox {
    let w = tf_app::gestes::taille_monde(f.taille_serree(), haut).unwrap();
    let min = BlockPos::new(100, -20, 7);
    BBox::new(
        min,
        BlockPos::new(
            min.x + w[0] as i32 - 1,
            min.y + w[1] as i32 - 1,
            min.z + w[2] as i32 - 1,
        ),
    )
}

/// **Une sphère au huitième près** : ses cases pleines sont des cases de la
/// sphère ; son bord est aussi symétrique qu'elle — une case et son image
/// est-ouest portent des huitièmes miroirs, et de même haut-bas ; et un point
/// au centre d'une case se juge comme la case.
#[test]
fn une_sphere_au_huitieme_est_symetrique_et_suit_ses_cases() {
    use tf_app::gestes::{GenreDeForme, ReglageForme};
    use tf_ops::huitiemes::{bit, PLEINE};
    let f = ReglageForme {
        genre: GenreDeForme::Sphere,
        taille: [11, 11, 11],
        ..ReglageForme::default()
    };
    let b = boite_de(&f, [0, 1, 0]);
    let cases = f.cases_dans(&b, [0, 1, 0]).unwrap();
    let h = f.huitiemes_dans(&b, [0, 1, 0]).unwrap();
    let miroir = |m: u8, axe: usize| {
        let mut r = 0u8;
        for y in 0..2u8 {
            for z in 0..2u8 {
                for x in 0..2u8 {
                    if m & bit(x, y, z) != 0 {
                        let mut o = [x, y, z];
                        o[axe] = 1 - o[axe];
                        r |= bit(o[0], o[1], o[2]);
                    }
                }
            }
        }
        r
    };
    let mut bord = 0;
    for p in Ensemble::depuis_boite(&b).cases() {
        let m = h.masque(p);
        if m == PLEINE {
            assert!(cases.contient(p), "{p:?} pleine hors de la sphère");
        }
        if m != 0 && m != PLEINE {
            bord += 1;
        }
        let ex = BlockPos::new(b.min.x + b.max.x - p.x, p.y, p.z);
        assert_eq!(h.masque(ex), miroir(m, 0), "{p:?} / {ex:?}");
        let hb = BlockPos::new(p.x, b.min.y + b.max.y - p.y, p.z);
        assert_eq!(h.masque(hb), miroir(m, 1), "{p:?} / {hb:?}");
        let o = [p.x - b.min.x, p.y - b.min.y, p.z - b.min.z].map(|v| v as u32);
        assert_eq!(
            f.contient_point(o.map(|v| f64::from(v) + 0.5)),
            f.contient(o[0], o[1], o[2]),
            "{p:?}"
        );
    }
    assert!(bord > 50, "{bord} cases de bord seulement");
    // Creuse, ouverte ou non, et un dôme creux ouvert : le point au centre
    // d'une case se juge toujours comme la case.
    for (genre, creux, ouverte) in [
        (GenreDeForme::Sphere, 2, false),
        (GenreDeForme::Dome, 2, true),
        (GenreDeForme::Cylindre, 1, true),
        (GenreDeForme::Sphere, 6, false),
    ] {
        let f = ReglageForme {
            genre,
            taille: [11, 11, 11],
            creux,
            ouverte,
            ..ReglageForme::default()
        };
        let s = f.taille_serree();
        for x in 0..s[0] {
            for y in 0..s[1] {
                for z in 0..s[2] {
                    assert_eq!(
                        f.contient_point([x, y, z].map(|v| f64::from(v) + 0.5)),
                        f.contient(x, y, z),
                        "{genre:?} creux {creux} ouverte {ouverte} : ({x}, {y}, {z})"
                    );
                }
            }
        }
    }
}

/// **Un cube n'a pas de bord à habiller** — ses huitièmes sont tous dedans —,
/// et la BASE d'un dôme, plate, reste pleine : l'habit n'arrondit que ce
/// qui est rond.
#[test]
fn un_cube_reste_vif_et_la_base_d_un_dome_reste_plate() {
    use tf_app::gestes::{GenreDeForme, ReglageForme};
    use tf_ops::huitiemes::PLEINE;
    let cube = ReglageForme {
        genre: GenreDeForme::Cube,
        taille: [6, 6, 6],
        ..ReglageForme::default()
    };
    let b = boite_de(&cube, [0, 1, 0]);
    let h = cube.huitiemes_dans(&b, [0, 1, 0]).unwrap();
    assert_eq!(h.bord().count(), 0);
    assert_eq!(h.len(), 216);
    let dome = ReglageForme {
        genre: GenreDeForme::Dome,
        taille: [13, 7, 13],
        ..ReglageForme::default()
    };
    let b = boite_de(&dome, [0, 1, 0]);
    let h = dome.huitiemes_dans(&b, [0, 1, 0]).unwrap();
    let cases = dome.cases_dans(&b, [0, 1, 0]).unwrap();
    for p in cases.cases().filter(|p| p.y == b.min.y) {
        let m = h.masque(p);
        // Le dessous de la base : ses quatre huitièmes du bas sont pleins
        // dès que ceux du haut le sont — la base ne se creuse pas.
        if m & 0xF0 == 0xF0 {
            assert_eq!(m & 0x0F, 0x0F, "{p:?} : {m:08b}");
        }
    }
    assert!(
        h.bord().any(|(p, _)| p.y > b.min.y + 2),
        "le dôme s'habille en haut"
    );
    assert!(h.masque(BlockPos::new(b.min.x + 6, b.min.y, b.min.z + 6)) == PLEINE);
    // Pendu à un plafond (haut vers −Y), la base est EN HAUT de la boîte.
    let b = boite_de(&dome, [0, -1, 0]);
    let h = dome.huitiemes_dans(&b, [0, -1, 0]).unwrap();
    let cases = dome.cases_dans(&b, [0, -1, 0]).unwrap();
    assert_eq!(
        h.masque(BlockPos::new(b.min.x + 6, b.max.y, b.min.z + 6)),
        PLEINE
    );
    assert_eq!(
        h.masque(BlockPos::new(b.min.x + 6, b.min.y, b.min.z + 6)) & 0x0F,
        0x0F & h.masque(BlockPos::new(b.min.x + 6, b.min.y, b.min.z + 6))
    );
    for p in h.cases().cases() {
        if h.masque(p) == PLEINE {
            assert!(cases.contient(p), "{p:?} pleine hors du dôme renversé");
        }
    }
}
