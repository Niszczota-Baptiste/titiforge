//! **Les outils d'Axiom et de Revit, tels que l'état les DÉCIDE.**
//!
//! Sélection en cases, baguette, pinceau, mur, dalle, saisie chiffrée,
//! niveaux, barre de blocs, historique : tout ce que la coque fait de ces
//! gestes passe par `Etat`, en types purs. Ces tests n'ouvrent ni fenêtre ni
//! monde — la visée est posée à la main, comme la souris la poserait.

use tf_app::etat::{Etat, Note, Outil, Reaction, PLAN_Y};
use tf_app::gestes::{Action, But, Combinaison, Touche};
use tf_app::moteur::{Commande, Historique, LigneHistorique};
use tf_ops::catalogue::Valeur;
use tf_ops::{Ensemble, Forme};
use tf_render::controles::Mode;
use tf_world::coords::{BBox, BlockPos, Height};

fn b(min: [i32; 3], max: [i32; 3]) -> BBox {
    BBox::new(
        BlockPos::new(min[0], min[1], min[2]),
        BlockPos::new(max[0], max[1], max[2]),
    )
}

fn etat() -> Etat {
    Etat::cadre([0.0; 3], [64.0; 3], 1.0)
}

/// Une rangée de x0 à x1, en y = 0, z = 0.
fn rangee(x0: i32, x1: i32) -> Ensemble {
    Ensemble::depuis_boite(&b([x0, 0, 0], [x1, 0, 0]))
}

/// Trois cases en L : leur boîte en compte quatre. Le plus petit ensemble qui
/// ne soit PAS une boîte.
fn en_l() -> Ensemble {
    let mut e = Ensemble::new();
    for p in [[0, 0, 0], [1, 0, 0], [1, 0, 1]] {
        e.inserer(BlockPos::new(p[0], p[1], p[2]));
    }
    e
}

/// La souris sur un bloc BÂTI.
fn viser(e: &mut Etat, x: i32, y: i32, z: i32) {
    e.vise.case = Some(BlockPos::new(x, y, z));
    e.vise.sur_le_plan = false;
}

fn bloc_de(c: &Commande) -> Option<&Valeur> {
    match c {
        Commande::Appliquer { params, .. } => params.get("bloc"),
        _ => None,
    }
}

// ── la sélection en cases ───────────────────────────────────────────────────

/// **Une forme qui remplit sa boîte redevient une boîte** — elle en a tous
/// les gestes, le pousser-tirer d'abord, et rien à l'écran ne la
/// distinguerait d'une boîte qui ne se laisse pas tirer.
#[test]
fn une_forme_qui_remplit_sa_boite_redevient_une_boite() {
    let mut e = etat();
    let boite = b([0, 0, 0], [3, 1, 2]);
    e.poser_cases(Some(Ensemble::depuis_boite(&boite)));
    assert!(e.cases.is_none());
    assert_eq!(e.selection.boite(), Some(boite));

    e.poser_cases(Some(en_l()));
    let c = e.cases.as_ref().expect("un L n'est pas une boîte");
    assert_eq!(c.len(), 3);
    assert!(e.contour_cases.is_some(), "trois cases se dessinent");
    assert_eq!(e.selection.boite(), Some(b([0, 0, 0], [1, 0, 1])));
}

#[test]
fn une_forme_videe_n_est_plus_une_selection() {
    let mut e = etat();
    e.poser_cases(Some(en_l()));
    e.poser_cases(Some(Ensemble::new()));
    assert!(e.cases.is_none() && e.contour_cases.is_none());
    assert_eq!(e.selection.boite(), None);
    e.poser_cases(Some(en_l()));
    e.poser_cases(None);
    assert_eq!(e.selection.boite(), None);
}

/// Un coin pose une BOÎTE : garder les cases sous une boîte qui a bougé ferait
/// opérer sur ce qu'on ne voit plus.
#[test]
fn un_coin_repart_d_une_boite() {
    let mut e = etat();
    e.poser_cases(Some(en_l()));
    viser(&mut e, 9, 9, 9);
    assert!(e.poser_coin(true));
    assert!(e.cases.is_none() && e.contour_cases.is_none());
    assert_eq!(e.selection.boite(), Some(b([1, 0, 1], [9, 9, 9])));
}

/// Une boîte se combine à des cases : on l'agrandit d'une baguette, on y
/// creuse au pinceau.
#[test]
fn une_boite_se_combine_case_par_case() {
    let mut e = etat();
    e.selection.poser_coin1(BlockPos::new(0, 0, 0));
    e.selection.poser_coin2(BlockPos::new(3, 0, 0));
    // L'union prolonge la boîte : c'est encore une boîte.
    assert!(e.combiner(rangee(2, 5), Combinaison::Ajouter));
    assert!(e.cases.is_none());
    assert_eq!(e.selection.boite(), Some(b([0, 0, 0], [5, 0, 0])));
    // En retirer le milieu laisse deux morceaux : des cases.
    assert!(e.combiner(rangee(2, 3), Combinaison::Retirer));
    let c = e.cases.as_ref().unwrap();
    assert_eq!(c.len(), 4);
    assert!(!c.contient(BlockPos::new(2, 0, 0)));
    assert_eq!(e.selection.boite(), Some(b([0, 0, 0], [5, 0, 0])));
}

/// **Une boîte trop grande refuse de se combiner, et le DIT** — matérialiser
/// seize régions pour leur ajouter trois blocs figerait la fenêtre.
/// Remplacer, lui, ne matérialise rien.
#[test]
fn une_boite_trop_grande_refuse_de_se_combiner_et_le_dit() {
    let mut e = etat();
    let seize = b([0, -64, 0], [2047, 319, 2047]);
    e.selection.poser_coin1(seize.min);
    e.selection.poser_coin2(seize.max);
    assert!(!e.combiner(rangee(0, 3), Combinaison::Ajouter));
    assert!(e.message.contains("trop grande"), "{}", e.message);
    assert_eq!(e.selection.boite(), Some(seize), "rien n'a bougé");
    assert!(e.combiner(rangee(0, 3), Combinaison::Remplacer));
    assert_eq!(e.selection.boite(), Some(b([0, 0, 0], [3, 0, 0])));
}

/// Le refus survit à la réponse de la baguette : écraser son explication par
/// un compte laisserait croire que ça a marché.
#[test]
fn la_baguette_garde_le_refus() {
    let mut e = etat();
    e.selection.poser_coin1(BlockPos::new(0, -64, 0));
    e.selection.poser_coin2(BlockPos::new(2047, 319, 2047));
    e.recevoir_selection(rangee(0, 3), Combinaison::Ajouter, "4 bloc(s) reliés");
    assert!(e.message.contains("trop grande"), "{}", e.message);
}

/// Même règle au lâcher d'un trait de pinceau.
#[test]
fn le_pinceau_garde_le_refus() {
    let mut e = etat();
    e.selection.poser_coin1(BlockPos::new(0, -64, 0));
    e.selection.poser_coin2(BlockPos::new(2047, 319, 2047));
    viser(&mut e, 0, 0, 0);
    assert!(e.commencer_trait(But::Selection(Combinaison::Ajouter), false));
    assert!(e.finir_trait(false).is_none());
    assert!(e.message.contains("trop grande"), "{}", e.message);
}

#[test]
fn la_baguette_dit_ce_qu_elle_a_fait_et_le_total() {
    let mut e = etat();
    e.recevoir_selection(en_l(), Combinaison::Remplacer, "3 bloc(s) reliés");
    assert_eq!(e.cases.as_ref().map(|c| c.len()), Some(3));
    assert!(
        e.message
            .starts_with("baguette (remplacer) : 3 bloc(s) reliés"),
        "{}",
        e.message
    );
    assert!(
        e.message.ends_with("3 case(s) sélectionnée(s)"),
        "{}",
        e.message
    );
    e.recevoir_selection(en_l(), Combinaison::Retirer, "3 bloc(s) reliés");
    assert_eq!(e.selection.boite(), None);
    assert!(
        e.message.ends_with("plus rien de sélectionné"),
        "{}",
        e.message
    );
}

/// **Des cases restent des cases** jusqu'au moteur — pour les opérations qui
/// prennent une forme, et pour elles seules.
#[test]
fn les_cases_vont_aux_operations_qui_prennent_une_forme() {
    let mut e = etat();
    e.poser_cases(Some(en_l()));
    let sel = e.selection.boite().unwrap();
    assert!(matches!(e.forme_de_la_selection(&sel, true), Forme::Cases(c) if c.len() == 3));
    assert!(matches!(e.forme_de_la_selection(&sel, false), Forme::Boite));

    assert!(e.atelier.choisir("poser"));
    let Some(Commande::Appliquer { forme, .. }) = e.demande_operation() else {
        panic!()
    };
    assert!(matches!(forme, Forme::Cases(c) if c.len() == 3));
    assert!(e.atelier.choisir("deplacer"));
    let Some(Commande::Appliquer { forme, .. }) = e.demande_operation() else {
        panic!()
    };
    assert!(
        matches!(forme, Forme::Boite),
        "« déplacer » a reçu une forme"
    );
}

/// Le Ctrl+F d'Axiom et Suppr : la forme de la sélection, du bloc en main ou
/// de l'air.
#[test]
fn remplir_et_vider_gardent_la_forme() {
    let mut e = etat();
    assert_eq!(e.agir(Action::Remplir), Reaction::Prise);
    assert!(e.demande.is_none());
    assert!(e.message.contains("aucune sélection"), "{}", e.message);

    e.poser_cases(Some(en_l()));
    e.bloc_tirage = "minecraft:bricks".into();
    e.agir(Action::Remplir);
    let c = e.demande.take().expect("Ctrl+F remplit");
    assert_eq!(bloc_de(&c), Some(&Valeur::texte("minecraft:bricks")));
    assert!(matches!(
        c,
        Commande::Appliquer {
            op: "poser",
            forme: Forme::Cases(_),
            ..
        }
    ));
    e.agir(Action::Vider);
    let c = e.demande.take().expect("Suppr vide");
    assert_eq!(bloc_de(&c), Some(&Valeur::texte("minecraft:air")));
    assert!(matches!(
        c,
        Commande::Appliquer {
            forme: Forme::Cases(_),
            ..
        }
    ));
}

/// **Deux nombres, deux champs.** Le volume d'une forme libre est celui de sa
/// BOÎTE — ce qu'une opération sans forme touchera — et ses cases se
/// comptent à part. Confondus, la carte affichait « 3 cases · boîte de 3
/// blocs », et le verdict d'un `//move` annonçait la boîte au nombre de cases.
#[test]
fn une_forme_libre_dit_ses_cases_et_sa_boite() {
    let mut e = etat();
    e.poser_cases(Some(en_l()));
    let r = e.resume_selection().unwrap();
    assert_eq!(r.cases, Some(3));
    assert_eq!(r.volume, 4, "le volume est celui de la BOÎTE");

    assert!(e.atelier.choisir("poser"));
    let notes = e.atelier.verdict(Some(&r));
    assert!(
        notes
            .iter()
            .any(|n| n.texte() == "forme libre : ne touche que les 3 cases sélectionnées"),
        "{notes:?}"
    );
    assert!(e.atelier.choisir("deplacer"));
    let notes = e.atelier.verdict(Some(&r));
    assert!(
        notes.iter().any(|n| matches!(
            n,
            Note::Attention(t) if t.contains("(4 blocs)") && t.contains("3 cases")
        )),
        "{notes:?}"
    );
}

// ── la baguette ─────────────────────────────────────────────────────────────

/// La baguette prend ce qui est BÂTI : le plan de référence n'est pas un bloc.
#[test]
fn la_baguette_part_du_bloc_vise_jamais_du_plan() {
    let mut e = etat();
    assert!(e.demande_baguette(Combinaison::Remplacer).is_none());
    assert!(e.message.contains("aucun bloc"), "{}", e.message);

    e.vise.case = Some(BlockPos::new(16, 63, 0));
    e.vise.sur_le_plan = true;
    assert!(e.demande_baguette(Combinaison::Remplacer).is_none());

    viser(&mut e, 3, 4, 5);
    e.reglage_baguette.portee = 9;
    let Some(Commande::Baguette {
        depart,
        reglage,
        hauteur,
        combinaison,
    }) = e.demande_baguette(Combinaison::Ajouter)
    else {
        panic!()
    };
    assert_eq!(depart, BlockPos::new(3, 4, 5));
    assert_eq!(reglage.portee, 9, "les réglages de la fiche partent avec");
    assert_eq!(hauteur, Height::MODERNE);
    assert_eq!(combinaison, Combinaison::Ajouter);
}

/// La lecture se borne à la hauteur du MONDE ouvert — 1.18.2 quand il ne dit
/// rien, la version que ce projet sert d'abord.
#[test]
fn la_hauteur_du_monde_suit_sa_version() {
    let mut e = etat();
    assert_eq!(e.hauteur_du_monde(), Height::MODERNE);
    e.echanges.version_monde = Some(2586); // 1.16.5
    assert_eq!(e.hauteur_du_monde(), Height::ANCIENNE);
    e.echanges.version_monde = Some(2833);
    assert_eq!(e.hauteur_du_monde(), Height::ANCIENNE);
    e.echanges.version_monde = Some(2834);
    assert_eq!(e.hauteur_du_monde(), Height::MODERNE);
}

// ── le pinceau ──────────────────────────────────────────────────────────────

/// Gauche continue une forme déjà peinte mais REMPLACE une boîte — compléter
/// une boîte au pinceau surprendrait ; Ctrl force l'ajout ; droit retire.
#[test]
fn le_pinceau_continue_une_forme_et_remplace_une_boite() {
    let mut e = etat();
    assert_eq!(
        e.combinaison_du_pinceau(false, false),
        Combinaison::Remplacer
    );
    assert_eq!(e.combinaison_du_pinceau(true, false), Combinaison::Ajouter);
    assert_eq!(e.combinaison_du_pinceau(false, true), Combinaison::Retirer);
    assert_eq!(e.combinaison_du_pinceau(true, true), Combinaison::Retirer);
    e.poser_cases(Some(en_l()));
    assert_eq!(e.combinaison_du_pinceau(false, false), Combinaison::Ajouter);
}

#[test]
fn un_trait_de_selection_se_combine_au_lacher() {
    let mut e = etat();
    e.pinceau.rayon = 0;
    let but = But::Selection(Combinaison::Remplacer);
    assert!(!e.commencer_trait(but.clone(), false), "rien de visé");
    viser(&mut e, 0, 0, 0);
    assert!(e.commencer_trait(but.clone(), false));
    assert!(!e.commencer_trait(but, false), "un trait à la fois");
    viser(&mut e, 4, 0, 2);
    e.prolonger_trait();

    // Le bouton qui n'a pas commencé le trait ne le finit pas.
    assert!(e.finir_trait(true).is_none());
    assert!(e.trait_en_cours.is_some());

    assert!(
        e.finir_trait(false).is_none(),
        "une sélection ne part pas au moteur"
    );
    assert!(e.trait_en_cours.is_none());
    let c = e
        .cases
        .as_ref()
        .expect("un trait en biais n'est pas une boîte");
    assert!(c.contient(BlockPos::new(0, 0, 0)) && c.contient(BlockPos::new(4, 0, 2)));
    assert!(
        e.message.starts_with("pinceau (remplacer)"),
        "{}",
        e.message
    );
}

/// **Un trait de peinture est UNE opération**, donc un seul Ctrl+Z pour le
/// défaire — et il porte toutes les cases du trait, pas sa boîte.
#[test]
fn un_trait_de_peinture_part_en_une_seule_operation() {
    let mut e = etat();
    e.pinceau.rayon = 1;
    viser(&mut e, 0, 0, 0);
    assert!(e.commencer_trait(
        But::Peinture {
            bloc: "minecraft:stone".into()
        },
        false
    ));
    viser(&mut e, 10, 0, 0);
    e.prolonger_trait();
    let n = e.trait_en_cours.as_ref().unwrap().trait_.cases().len();
    let Some(Commande::Appliquer {
        op,
        params,
        sel,
        forme,
        ..
    }) = e.finir_trait(false)
    else {
        panic!()
    };
    assert_eq!(op, "peindre");
    assert_eq!(params.get("bloc"), Some(&Valeur::texte("minecraft:stone")));
    let Forme::Cases(c) = forme else { panic!() };
    assert_eq!(c.len(), n, "tout le trait, en une fois");
    assert!(
        u128::from(c.len()) < sel.volume(),
        "des cases, pas la boîte"
    );
    assert_eq!(Some(sel), c.bornes());
    assert_eq!(
        (sel.min.x, sel.max.x),
        (-1, 11),
        "le rayon déborde des bouts"
    );
}

/// Peindre repeint ce qui est bâti : sur le plan de référence il n'y a rien.
/// Y SÉLECTIONNER, si — c'est un sol de travail.
#[test]
fn peindre_ne_commence_pas_sur_le_plan() {
    let mut e = etat();
    e.vise.case = Some(BlockPos::new(16, 63, 0));
    e.vise.sur_le_plan = true;
    assert!(!e.commencer_trait(
        But::Peinture {
            bloc: "minecraft:stone".into()
        },
        false
    ));
    assert!(e.message.contains("bâti"), "{}", e.message);
    assert!(e.commencer_trait(But::Selection(Combinaison::Remplacer), false));
}

#[test]
fn echap_abandonne_le_trait() {
    let mut e = etat();
    viser(&mut e, 0, 0, 0);
    assert!(e.commencer_trait(But::Selection(Combinaison::Remplacer), false));
    assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Prise);
    assert!(e.trait_en_cours.is_none());
    assert!(e.finir_trait(false).is_none());
    assert_eq!(
        e.selection.boite(),
        None,
        "le trait abandonné n'a rien sélectionné"
    );
}

// ── les tracés : mur et dalle ───────────────────────────────────────────────

fn conception(o: Outil) -> Etat {
    let mut e = etat();
    e.mode = Mode::Conception;
    e.choisir_outil(o);
    e.plan.y = 64;
    e
}

/// Un clic de tracé là où la souris montre le plan.
fn cliquer(e: &mut Etat, x: i32, z: i32) -> Option<Commande> {
    e.vise.au_niveau = Some([x, z]);
    e.cliquer_trace()
}

#[test]
fn un_outil_de_trace_allume_le_plan_et_repart_a_zero() {
    let mut e = etat();
    e.plan.actif = false;
    e.choisir_outil(Outil::Mur);
    assert!(e.plan.actif, "le mur se pose SUR le plan : il faut le voir");
    cliquer(&mut e, 0, 0);
    e.choisir_outil(Outil::Mur);
    assert_eq!(
        e.polyligne.points.len(),
        1,
        "reprendre le même outil ne jette rien"
    );
    e.choisir_outil(Outil::Dalle);
    assert!(
        e.polyligne.points.is_empty(),
        "un autre outil repart à zéro"
    );
}

#[test]
fn un_clic_de_trace_sans_plan_dit_pourquoi() {
    let mut e = conception(Outil::Mur);
    e.vise.au_niveau = None;
    assert!(e.cliquer_trace().is_none());
    assert!(
        e.message.contains("n'est pas sous le curseur"),
        "{}",
        e.message
    );
    e.plan.actif = false;
    assert!(e.cliquer_trace().is_none());
    assert!(e.message.contains("l'allumer"), "{}", e.message);
}

/// **Le mur commence SUR le plan** : `y = 64` sépare la case 63 de la 64, et
/// la première rangée du mur est en 64. Un clic sur le dernier point finit.
#[test]
fn un_mur_monte_depuis_le_plan() {
    let mut e = conception(Outil::Mur);
    e.bloc_tirage = "minecraft:bricks".into();
    assert!(cliquer(&mut e, 0, 0).is_none());
    // Un peu de travers : le segment se couche sur l'axe.
    assert!(cliquer(&mut e, 7, 1).is_none());
    assert_eq!(e.polyligne.points, vec![[0, 0], [7, 0]]);
    let Some(c) = cliquer(&mut e, 7, 0) else {
        panic!("{}", e.message)
    };
    assert_eq!(bloc_de(&c), Some(&Valeur::texte("minecraft:bricks")));
    let Commande::Appliquer { op, sel, forme, .. } = c else {
        panic!()
    };
    assert_eq!(op, "poser");
    assert_eq!(sel, b([0, 64, 0], [7, 67, 0]));
    let Forme::Cases(cases) = forme else { panic!() };
    assert_eq!(
        cases.len(),
        8 * 4,
        "huit de long, quatre de haut, un d'épaisseur"
    );
    assert!(e.polyligne.points.is_empty(), "le tracé est parti");
}

/// **La dalle pend SOUS le plan** — on marche dessus en 64, là où le mur du
/// même niveau commence — et un clic sur le premier point la ferme.
#[test]
fn une_dalle_pend_sous_le_plan_et_se_ferme_sur_le_premier_point() {
    let mut e = conception(Outil::Dalle);
    for [x, z] in [[0, 0], [4, 0], [4, 3], [0, 3]] {
        assert!(cliquer(&mut e, x, z).is_none(), "{}", e.message);
    }
    let Some(Commande::Appliquer { sel, forme, .. }) = cliquer(&mut e, 0, 0) else {
        panic!("{}", e.message)
    };
    assert_eq!(sel, b([0, 63, 0], [4, 63, 3]));
    let Forme::Cases(c) = forme else { panic!() };
    assert_eq!(c.len(), 5 * 4, "le contour est compris");
}

/// Refusé, le tracé RESTE : on corrige le dernier point au lieu de tout
/// recliquer.
#[test]
fn un_trace_refuse_garde_ses_points() {
    let mut e = conception(Outil::Mur);
    e.polyligne.points = vec![[0, 0], [1_000_000, 0], [1_000_000, 1_000_000]];
    assert!(e.finir_trace(false).is_none());
    assert!(e.message.contains("trop long"), "{}", e.message);
    assert_eq!(e.polyligne.points.len(), 3);
}

#[test]
fn au_plafond_le_mur_s_arrete_au_plafond() {
    let mut e = conception(Outil::Mur);
    e.plan.y = 318;
    e.polyligne.points = vec![[0, 0]];
    let Some(Commande::Appliquer { sel, .. }) = e.finir_trace(false) else {
        panic!("{}", e.message)
    };
    assert_eq!((sel.min.y, sel.max.y), (318, 319), "deux rangées tiennent");
    e.plan.y = PLAN_Y.1;
    e.polyligne.points = vec![[0, 0]];
    assert!(e.finir_trace(false).is_none());
    assert!(e.message.contains("plafond"), "{}", e.message);
    assert_eq!(e.polyligne.points.len(), 1);
}

#[test]
fn au_fond_la_dalle_s_arrete_au_fond() {
    let mut e = conception(Outil::Dalle);
    e.dalle.epaisseur = 5;
    e.plan.y = -62;
    e.polyligne.points = vec![[0, 0]];
    let Some(Commande::Appliquer { sel, .. }) = e.finir_trace(false) else {
        panic!("{}", e.message)
    };
    assert_eq!((sel.min.y, sel.max.y), (-64, -63));
    e.plan.y = PLAN_Y.0;
    e.polyligne.points = vec![[0, 0]];
    assert!(e.finir_trace(false).is_none());
    assert!(e.message.contains("fond"), "{}", e.message);
}

// ── la saisie chiffrée et le clavier ────────────────────────────────────────

/// **Pendant un tracé, un chiffre est une LONGUEUR** ; avant le premier
/// point, il prend une case de la barre, comme partout ailleurs.
#[test]
fn une_longueur_se_tape_pendant_le_trace() {
    let mut e = conception(Outil::Mur);
    assert_eq!(e.touche(Touche::Chiffre(3), false, false), Reaction::Prise);
    assert_eq!(e.barre.active, 2);
    assert!(e.saisie.vide());

    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([3, 1]); // la souris montre l'est
    assert_eq!(e.touche(Touche::Chiffre(1), false, false), Reaction::Prise);
    assert_eq!(e.touche(Touche::Chiffre(2), false, false), Reaction::Prise);
    assert_eq!(e.saisie.texte, "12");
    assert_eq!(
        e.barre.active, 2,
        "un chiffre de longueur ne change pas de bloc"
    );

    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    assert_eq!(
        e.polyligne.points,
        vec![[0, 0], [11, 0]],
        "douze blocs, bouts compris"
    );
    assert!(e.saisie.vide());
    assert!(
        e.demande.is_none(),
        "une longueur pose un point, elle ne finit rien"
    );
}

#[test]
fn une_longueur_nulle_ou_d_un_bloc_ne_pose_rien() {
    let mut e = conception(Outil::Mur);
    cliquer(&mut e, 5, 5);
    e.vise.au_niveau = Some([9, 5]);
    e.touche(Touche::Chiffre(0), false, false);
    e.touche(Touche::Entree, false, false);
    assert!(e.message.contains("à partir de 1"), "{}", e.message);
    assert!(e.saisie.vide());
    assert_eq!(e.polyligne.points.len(), 1);

    // Un bloc : le point lui-même. Le reposer FINIRAIT le tracé.
    e.touche(Touche::Chiffre(1), false, false);
    e.touche(Touche::Entree, false, false);
    assert!(
        e.demande.is_none(),
        "le tracé est parti sur une longueur de 1"
    );
    assert_eq!(e.polyligne.points.len(), 1);
    assert!(e.message.contains("point lui-même"), "{}", e.message);
}

#[test]
fn retour_arriere_efface_la_saisie_puis_les_points() {
    let mut e = conception(Outil::Mur);
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 4, 0);
    e.touche(Touche::Chiffre(1), false, false);
    e.touche(Touche::Chiffre(2), false, false);
    assert_eq!(e.touche(Touche::Retour, false, false), Reaction::Prise);
    assert_eq!(e.saisie.texte, "1");
    e.touche(Touche::Retour, false, false);
    assert!(e.saisie.vide());
    assert_eq!(
        e.polyligne.points.len(),
        2,
        "la saisie d'abord, les points ensuite"
    );
    assert_eq!(e.touche(Touche::Retour, false, false), Reaction::Prise);
    assert_eq!(e.polyligne.points.len(), 1);
    e.touche(Touche::Retour, false, false);
    assert!(e.polyligne.points.is_empty());
    assert_eq!(
        e.touche(Touche::Retour, false, false),
        Reaction::Rien,
        "plus rien à retirer : la touche n'est pas prise"
    );
}

#[test]
fn ctrl_et_un_chiffre_ne_tapent_pas_de_longueur() {
    let mut e = conception(Outil::Mur);
    cliquer(&mut e, 0, 0);
    assert_eq!(e.touche(Touche::Chiffre(4), true, false), Reaction::Rien);
    assert!(e.saisie.vide());
}

#[test]
fn entree_finit_le_trace() {
    let mut e = conception(Outil::Dalle);
    for [x, z] in [[0, 0], [3, 0], [3, 3]] {
        cliquer(&mut e, x, z);
    }
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    assert!(matches!(
        e.demande,
        Some(Commande::Appliquer { op: "poser", .. })
    ));
}

/// **Une touche tenue ne rejoue que ce qui se répète** : Ctrl+F tenu remplit
/// UNE fois, pas soixante par seconde ; Ctrl+Z tenu remonte l'historique.
#[test]
fn une_touche_tenue_ne_rejoue_que_ce_qui_se_repete() {
    let mut e = etat();
    e.poser_cases(Some(en_l()));
    assert_eq!(e.touche(Touche::Lettre('f'), true, false), Reaction::Prise);
    assert!(e.demande.take().is_some());
    assert_eq!(
        e.touche(Touche::Lettre('f'), true, true),
        Reaction::Prise,
        "prise quand même : sinon la répétition retomberait sur le vol"
    );
    assert!(e.demande.is_none());
    assert_eq!(e.touche(Touche::Lettre('z'), true, true), Reaction::Prise);
    assert!(matches!(e.demande, Some(Commande::Annuler)));
}

/// Échap abandonne ce qui est en cours, et ne quitte que quand il n'y a plus
/// rien à abandonner.
#[test]
fn echap_abandonne_d_abord_et_quitte_ensuite() {
    let mut e = conception(Outil::Mur);
    cliquer(&mut e, 0, 0);
    assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Prise);
    assert!(e.polyligne.points.is_empty());
    assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Quitter);
}

#[test]
fn coller_copier_et_tout_deselectionner() {
    let mut e = etat();
    e.agir(Action::Copier);
    assert!(e.demande.is_none());
    assert!(e.message.contains("rien à copier"), "{}", e.message);

    e.poser_cases(Some(en_l()));
    e.agir(Action::Copier);
    assert!(matches!(e.demande.take(), Some(Commande::Copier { .. })));

    assert_eq!(e.agir(Action::Coller), Reaction::Prise);
    assert!(
        e.mode == Mode::Conception,
        "coller est un outil de Conception"
    );
    assert!(e.outil == Outil::Coller);

    e.agir(Action::ToutDeselectionner);
    assert!(e.selection.boite().is_none() && e.cases.is_none());
}

// ── les niveaux ─────────────────────────────────────────────────────────────

/// **Le plan est la seule hauteur en service** ; un niveau en est un repère
/// nommé. Le niveau qui porte le plan l'emmène quand on le règle.
#[test]
fn un_niveau_porte_le_plan_et_le_plan_le_suit() {
    let mut e = etat();
    e.plan.actif = false;
    let i = e.niveaux.ajouter(PLAN_Y.1);
    e.activer_niveau(i);
    assert!(e.plan.actif);
    assert_eq!(e.plan.y, 69);
    assert_eq!(e.niveau_du_plan(), Some(i));

    e.regler_niveau(i, 80);
    assert_eq!(e.plan.y, 80, "le niveau qui porte le plan l'emmène");
    e.regler_niveau(0, 10);
    assert_eq!(e.plan.y, 80, "un autre niveau ne le touche pas");
    e.regler_niveau(0, 10_000);
    assert_eq!(e.niveaux.liste[0].y, PLAN_Y.1, "serré au plafond du monde");

    e.activer_niveau(99);
    assert_eq!(e.niveaux.actif, i, "hors de la liste : rien");
}

// ── la barre de blocs ───────────────────────────────────────────────────────

/// La case active RETIENT le bloc en main, d'où qu'il vienne — pipette,
/// champ tapé, proposition.
#[test]
fn la_case_active_retient_le_bloc_en_main() {
    let mut e = etat();
    e.choisir_case(3);
    assert_eq!(e.barre.active, 3);
    assert_eq!(e.bloc_tirage, e.barre.cases[3]);

    e.bloc_tirage = "minefield:chaise_bois".into();
    e.retenir_en_main();
    assert_eq!(e.barre.cases[3], "minefield:chaise_bois");

    let avant = e.barre.cases.clone();
    e.choisir_case(42);
    assert_eq!(e.barre.cases, avant);
    assert_eq!(
        (e.barre.active, e.bloc_tirage.as_str()),
        (3, "minefield:chaise_bois")
    );
}

// ── l'historique ────────────────────────────────────────────────────────────

#[test]
fn l_historique_ne_se_recopie_qu_a_version_neuve() {
    let mut e = etat();
    let ligne = |id: u64| LigneHistorique {
        id,
        label: format!("op {id}"),
        reprise: false,
    };
    let h = Historique {
        entrees: vec![ligne(1)],
        curseur: 1,
        version: 1,
    };
    e.suivre_historique(h.clone());
    assert_eq!(e.historique, h);
    e.suivre_historique(Historique {
        entrees: Vec::new(),
        curseur: 0,
        version: 1,
    });
    assert_eq!(e.historique, h, "même version : rien n'est recopié");
    let h2 = Historique {
        entrees: vec![ligne(1), ligne(2)],
        curseur: 2,
        version: 2,
    };
    e.suivre_historique(h2.clone());
    assert_eq!(e.historique, h2);
    assert!(matches!(
        e.demande_remonter(Some(1)),
        Commande::Remonter { apres: Some(1) }
    ));
}
