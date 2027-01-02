//! **Les outils d'Axiom et de Revit, tels que l'état les DÉCIDE.**
//!
//! Sélection en cases, baguette, pinceau, mur, dalle, saisie chiffrée,
//! niveaux, barre de blocs, historique : tout ce que la coque fait de ces
//! gestes passe par `Etat`, en types purs. Ces tests n'ouvrent ni fenêtre ni
//! monde — la visée est posée à la main, comme la souris la poserait.

use tf_app::etat::{Bande, Etat, Note, Outil, Reaction, PLAN_Y};
use tf_app::gestes::{
    courbe, Action, But, Combinaison, ModeDeTrace, OutilSelection, Sculpture, Touche,
};
use tf_app::moteur::{ActionElement, Commande, Historique, LigneHistorique};
use tf_ops::catalogue::Valeur;
use tf_ops::elements::{self, Choix, Element, Gabarit, GabaritMur, Implantation, TypeElement};
use tf_ops::suivre::Directrice;
use tf_ops::{Ensemble, Forme};
use tf_render::controles::Mode;
use tf_world::coords::{BBox, BlockPos, Height};
use tf_world::source::Dimension;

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
    // « déplacer » en prend une aussi : un lasso déplace ce qu'il entoure.
    assert!(e.atelier.choisir("deplacer"));
    let Some(Commande::Appliquer { forme, .. }) = e.demande_operation() else {
        panic!()
    };
    assert!(matches!(forme, Forme::Cases(c) if c.len() == 3));
    // `//stack` répète la BOÎTE, et ne reçoit donc rien.
    assert!(e.atelier.choisir("empiler"));
    let Some(Commande::Appliquer { forme, .. }) = e.demande_operation() else {
        panic!()
    };
    assert!(
        matches!(forme, Forme::Boite),
        "« empiler » a reçu une forme"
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
    assert!(e.atelier.choisir("empiler"));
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

// ── la sculpture ────────────────────────────────────────────────────────────

/// **Un bouton, un geste ; un geste, une opération** — sur les cases du
/// trait, jamais sa boîte, et en UNE commande. Ajouter pose le bloc EN MAIN,
/// creuser peint de l'AIR, lisser emporte les réglages de la fiche — ceux du
/// lissage EN FORMES quand son interrupteur est allumé.
#[test]
fn chaque_geste_de_sculpture_part_par_son_operation() {
    for (ctrl, droit, en_formes, geste) in [
        (false, false, false, Sculpture::Ajouter),
        (false, true, false, Sculpture::Creuser),
        (true, false, false, Sculpture::Lisser),
        (true, false, true, Sculpture::LisserFormes),
        // Ctrl ne change pas le sens du bouton droit, « en formes » non plus.
        (true, true, false, Sculpture::Creuser),
        (true, true, true, Sculpture::Creuser),
        // Sans Ctrl, « en formes » n'est pas un lissage : gauche ajoute.
        (false, false, true, Sculpture::Ajouter),
    ] {
        let mut e = etat();
        e.pinceau.rayon = 1;
        e.bloc_tirage = "minecraft:gold_block".into();
        e.lissage.poser("rayon", Valeur::Entier(5));
        e.sculpture_en_formes = en_formes;
        e.lissage_formes
            .poser("matiere", Valeur::texte("minecraft:stone_bricks"));
        viser(&mut e, 0, 0, 0);
        e.vise.pose = Some(BlockPos::new(0, 1, 0));
        assert!(e.commencer_sculpture(ctrl, droit), "{geste:?}");
        assert!(
            !e.commencer_sculpture(ctrl, droit),
            "un trait ne commence pas par-dessus un autre"
        );
        viser(&mut e, 8, 0, 0);
        e.vise.pose = Some(BlockPos::new(8, 1, 0));
        e.prolonger_trait();
        let n = e.trait_en_cours.as_ref().unwrap().trait_.cases().len();
        assert!(
            e.finir_trait(!droit).is_none(),
            "relâcher l'AUTRE bouton ne finit pas le trait"
        );
        let Some(Commande::Sculpter {
            geste: g,
            params,
            sel,
            forme,
            ..
        }) = e.finir_trait(droit)
        else {
            panic!("{geste:?}")
        };
        assert_eq!(g, geste);
        let bloc = match geste {
            Sculpture::Ajouter => Some(Valeur::texte("minecraft:gold_block")),
            Sculpture::Creuser => Some(Valeur::texte("minecraft:air")),
            Sculpture::Lisser | Sculpture::LisserFormes => None,
        };
        assert_eq!(params.get("bloc").cloned(), bloc, "{geste:?}");
        if geste == Sculpture::Lisser {
            assert_eq!(params, e.lissage, "les réglages de la fiche, tels quels");
            assert_eq!(params.get("rayon"), Some(&Valeur::Entier(5)));
        }
        if geste == Sculpture::LisserFormes {
            assert_eq!(
                params, e.lissage_formes,
                "les réglages EN FORMES de la fiche"
            );
            assert_eq!(
                params.get("matiere"),
                Some(&Valeur::texte("minecraft:stone_bricks"))
            );
        }
        let Forme::Cases(c) = forme else { panic!() };
        assert_eq!(c.len(), n, "tout le trait, en une fois");
        assert!(
            u128::from(c.len()) < sel.volume(),
            "des cases, pas la boîte"
        );
        assert_eq!(Some(sel), c.bornes());
    }
}

/// Chaque geste part par une opération du CATALOGUE qui accepte une forme :
/// sans elle, l'exécuteur écrirait le trait dans sa BOÎTE.
#[test]
fn chaque_geste_de_sculpture_a_une_operation_qui_prend_une_forme() {
    for g in Sculpture::TOUTES {
        let d = tf_ops::catalogue::descripteur(g.op()).unwrap();
        assert!(d.cout.forme, "{} : {}", g.nom(), g.op());
    }
}

/// **Ajouter suit la case où l'on POSERAIT** — la matière avance DEVANT la
/// surface visée, elle ne la remplace pas — et c'est le seul geste qui
/// commence sur le plan de référence : dans un monde vide, c'est là que la
/// matière naît. Creuser et lisser travaillent ce qui est bâti, et sur le
/// plan il n'y a rien.
#[test]
fn ajouter_suit_la_pose_et_seul_commence_sur_le_plan() {
    let mut e = etat();
    e.pinceau.rayon = 0;
    viser(&mut e, 4, 0, 0);
    e.vise.pose = Some(BlockPos::new(4, 1, 0));
    assert!(e.commencer_sculpture(false, false));
    let c = e.trait_en_cours.take().unwrap().trait_.fin();
    assert!(c.contient(BlockPos::new(4, 1, 0)), "devant la surface");
    assert!(!c.contient(BlockPos::new(4, 0, 0)), "pas DANS la surface");
    for (ctrl, droit) in [(false, true), (true, false)] {
        assert!(e.commencer_sculpture(ctrl, droit));
        let c = e.trait_en_cours.take().unwrap().trait_.fin();
        assert!(c.contient(BlockPos::new(4, 0, 0)), "la surface elle-même");
        assert!(!c.contient(BlockPos::new(4, 1, 0)));
    }

    let mut e = etat();
    e.pinceau.rayon = 0;
    e.vise.case = Some(BlockPos::new(16, 63, 0));
    e.vise.pose = Some(BlockPos::new(16, 64, 0));
    e.vise.sur_le_plan = true;
    assert!(!e.commencer_sculpture(false, true));
    assert!(e.message.contains("creuser"), "{}", e.message);
    assert!(!e.commencer_sculpture(true, false));
    assert!(e.message.contains("lisser"), "{}", e.message);
    assert!(
        e.commencer_sculpture(false, false),
        "ajouter naît sur le plan"
    );
    // Le trait d'ajout continue sur le plan, et c'est la case de POSE qu'il
    // suit au prolongement aussi : toutes ses cases sont posées SUR le plan,
    // aucune dessous. (Le bout seul ne le dirait pas : une ligne reliée par
    // les faces passe aussi par la case du dessus.)
    e.vise.case = Some(BlockPos::new(20, 63, 0));
    e.vise.pose = Some(BlockPos::new(20, 64, 0));
    e.prolonger_trait();
    let c = e.trait_en_cours.take().unwrap().trait_.fin();
    assert!(
        c.contient(BlockPos::new(20, 64, 0)),
        "le trait suit la main"
    );
    let b = c.bornes().unwrap();
    assert_eq!((b.min.y, b.max.y), (64, 64), "sur le plan, jamais dessous");
}

/// Un trait de creusement qui passe au-dessus du vide s'y SUSPEND, comme la
/// peinture : il ne creuse pas le plan, il reprend quand il retrouve de la
/// matière.
#[test]
fn creuser_se_suspend_au_dessus_du_plan() {
    let mut e = etat();
    e.pinceau.rayon = 0;
    viser(&mut e, 0, 0, 0);
    assert!(e.commencer_sculpture(false, true));
    e.vise.case = Some(BlockPos::new(30, 63, 0));
    e.vise.pose = Some(BlockPos::new(30, 64, 0));
    e.vise.sur_le_plan = true;
    e.prolonger_trait();
    let c = e.trait_en_cours.take().unwrap().trait_.fin();
    assert_eq!(c.len(), 1, "rien de creusé sur le plan");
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

/// L'outil en main, dans SON mode — celui que le rail et sa lettre donnent.
fn en_main(o: Outil) -> Etat {
    let mut e = etat();
    e.choisir_outil(o);
    e.plan.y = 64;
    e
}

/// Un clic de tracé là où la souris montre le plan.
fn cliquer(e: &mut Etat, x: i32, z: i32) -> Option<Commande> {
    e.vise.au_niveau = Some([x, z]);
    e.cliquer_trace()
}

/// **Ce qu'un tracé envoyé dessinera** — par le rendu du MOTEUR : le type
/// vient du choix s'il est neuf, du document publié sinon. Ce que l'état
/// envoie se juge sur ce que le monde recevra, pas sur la forme du message.
fn rendu_du_trace(e: &Etat, c: &Commande) -> (BBox, elements::Rendu) {
    let Commande::Element(ActionElement::Tracer {
        choix,
        implantation,
        monde,
    }) = c
    else {
        panic!("pas un tracé : {c:?}")
    };
    let gabarit = match choix {
        Choix::Nouveau { gabarit, .. } => gabarit.normaliser().unwrap(),
        Choix::Existant(id) => e.elements.doc.type_(*id).unwrap().gabarit.clone(),
    };
    let t = TypeElement {
        id: 1,
        nom: "t".into(),
        gabarit,
    };
    let el = Element {
        id: 2,
        type_id: 1,
        dim: Dimension::Overworld,
        monde: *monde,
        implantation: implantation.clone(),
    };
    let r = elements::rendre(&t, &el).unwrap();
    (r.tout().bornes().unwrap(), r)
}

fn mur_de(remplissage: &str, epaisseur: u32, hauteur: u32) -> Gabarit {
    Gabarit::Mur(GabaritMur {
        remplissage: remplissage.into(),
        cadre: None,
        entraxe: 0,
        epaisseur,
        hauteur,
    })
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
    let mut e = en_main(Outil::Mur);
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
/// la première rangée du mur est en 64. Un clic sur le dernier point finit —
/// et le mur est celui du TYPE en main, pas du bloc en main.
#[test]
fn un_mur_monte_depuis_le_plan() {
    let mut e = en_main(Outil::Mur);
    e.bloc_tirage = "minecraft:dirt".into();
    e.type_mur.gabarit = mur_de("bricks", 1, 4);
    assert!(cliquer(&mut e, 0, 0).is_none());
    // Un peu de travers : le segment se couche sur l'axe.
    assert!(cliquer(&mut e, 7, 1).is_none());
    assert_eq!(e.polyligne.points, vec![[0, 0], [7, 0]]);
    let Some(c) = cliquer(&mut e, 7, 0) else {
        panic!("{}", e.message)
    };
    let Commande::Element(ActionElement::Tracer {
        choix,
        implantation,
        ..
    }) = &c
    else {
        panic!("{c:?}")
    };
    assert_eq!(
        choix,
        &Choix::Nouveau {
            nom: "Mur de pierre".into(),
            gabarit: mur_de("minecraft:bricks", 1, 4),
        },
        "un modèle part en type NEUF, gabarit normalisé"
    );
    assert_eq!(
        implantation,
        &Implantation::Mur {
            points: vec![[0, 0], [7, 0]],
            ferme: false,
            base: 64
        }
    );
    let (bornes, r) = rendu_du_trace(&e, &c);
    assert_eq!(bornes, b([0, 64, 0], [7, 67, 0]));
    assert_eq!(
        r.cases(),
        8 * 4,
        "huit de long, quatre de haut, un d'épaisseur"
    );
    assert_eq!(r.couches[0].0, "minecraft:bricks", "le remplissage du type");
    assert!(e.polyligne.points.is_empty(), "le tracé est parti");
}

/// **La dalle pend SOUS le plan** — on marche dessus en 64, là où le mur du
/// même niveau commence — et un clic sur le premier point la ferme.
#[test]
fn une_dalle_pend_sous_le_plan_et_se_ferme_sur_le_premier_point() {
    let mut e = en_main(Outil::Dalle);
    for [x, z] in [[0, 0], [4, 0], [4, 3], [0, 3]] {
        assert!(cliquer(&mut e, x, z).is_none(), "{}", e.message);
    }
    let Some(c) = cliquer(&mut e, 0, 0) else {
        panic!("{}", e.message)
    };
    let (bornes, r) = rendu_du_trace(&e, &c);
    assert_eq!(bornes, b([0, 63, 0], [4, 63, 3]));
    assert_eq!(r.cases(), 5 * 4, "le contour est compris");
}

/// Refusé, le tracé RESTE : on corrige le dernier point au lieu de tout
/// recliquer.
#[test]
fn un_trace_refuse_garde_ses_points() {
    let mut e = en_main(Outil::Mur);
    e.polyligne.points = vec![[0, 0], [1_000_000, 0], [1_000_000, 1_000_000]];
    assert!(e.finir_trace(false).is_none());
    assert!(e.message.contains("trop long"), "{}", e.message);
    assert_eq!(e.polyligne.points.len(), 3);
}

#[test]
fn au_plafond_le_mur_s_arrete_au_plafond() {
    let mut e = en_main(Outil::Mur);
    e.plan.y = 318;
    e.polyligne.points = vec![[0, 0]];
    let Some(c) = e.finir_trace(false) else {
        panic!("{}", e.message)
    };
    let (sel, _) = rendu_du_trace(&e, &c);
    assert_eq!((sel.min.y, sel.max.y), (318, 319), "deux rangées tiennent");
    e.plan.y = PLAN_Y.1;
    e.polyligne.points = vec![[0, 0]];
    assert!(e.finir_trace(false).is_none());
    assert!(e.message.contains("plafond"), "{}", e.message);
    assert_eq!(e.polyligne.points.len(), 1);
}

#[test]
fn au_fond_la_dalle_s_arrete_au_fond() {
    let mut e = en_main(Outil::Dalle);
    if let Gabarit::Dalle(g) = &mut e.type_dalle.gabarit {
        g.epaisseur = 5;
    }
    e.plan.y = -62;
    e.polyligne.points = vec![[0, 0]];
    let Some(c) = e.finir_trace(false) else {
        panic!("{}", e.message)
    };
    let (sel, _) = rendu_du_trace(&e, &c);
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
    let mut e = en_main(Outil::Mur);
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
    let mut e = en_main(Outil::Mur);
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
    let mut e = en_main(Outil::Mur);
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

/// Ctrl et un chiffre vont à une VUE enregistrée — jamais dans la longueur
/// qu'on tape, et le tracé en cours survit au voyage : on change de point de
/// vue au milieu d'un mur pour mieux viser le coin suivant.
#[test]
fn ctrl_et_un_chiffre_ne_tapent_pas_de_longueur() {
    let mut e = en_main(Outil::Mur);
    cliquer(&mut e, 0, 0);
    assert_eq!(e.touche(Touche::Chiffre(4), true, false), Reaction::Prise);
    assert!(e.saisie.vide());
    assert!(e.message.starts_with("pas de vue n° 4"), "{}", e.message);
    e.nouvelle_vue();
    e.touche(Touche::Chiffre(1), true, false);
    assert_eq!(e.vues.active(), 0, "Ctrl+1 : la première vue");
    assert!(e.saisie.vide());
    assert_eq!(e.polyligne.points.len(), 1, "le tracé continue");
}

#[test]
fn entree_finit_le_trace() {
    let mut e = en_main(Outil::Dalle);
    for [x, z] in [[0, 0], [3, 0], [3, 3]] {
        cliquer(&mut e, x, z);
    }
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    assert!(matches!(
        e.demande,
        Some(Commande::Element(ActionElement::Tracer { .. }))
    ));
}

// ── les deux modes ──────────────────────────────────────────────────────────

/// **Un outil n'est que dans un mode, et le prendre y fait passer** — par
/// le rail, la lettre ou un menu, tous passent par `choisir_outil`. Les deux
/// modes ont leurs outils, et aucun n'est vide.
#[test]
fn un_outil_fait_passer_dans_son_mode() {
    for o in Outil::TOUS {
        for depart in [Mode::Edition, Mode::Conception] {
            let mut e = etat();
            e.choisir_mode(depart);
            e.choisir_outil(o);
            assert_eq!(e.mode, o.mode(), "{o:?} depuis {depart:?}");
            assert_eq!(e.outil_en_main(), Some(o), "{o:?} depuis {depart:?}");
            assert!(e.tient(o));
        }
    }
    for m in [Mode::Edition, Mode::Conception] {
        assert!(
            Outil::TOUS.iter().any(|o| o.mode() == m),
            "{m:?} sans outil"
        );
    }
    // Les outils de SÉLECTION sont au Monde, et lâchent l'outil tenu.
    let mut e = en_main(Outil::Mur);
    e.agir(Action::Selection(OutilSelection::Lasso));
    assert_eq!((e.mode, e.outil_en_main()), (Mode::Edition, None));
    assert_eq!(e.outil_selection, OutilSelection::Lasso);
}

/// **Chaque mode retrouve ce qu'il avait en main** : le mur au Dessin, le
/// pinceau au Monde — ou l'outil de sélection, qui n'est pas un outil.
#[test]
fn chaque_mode_retrouve_ce_qu_il_avait_en_main() {
    let mut e = etat();
    assert_eq!(
        (e.mode, e.outil_en_main()),
        (Mode::Edition, None),
        "au départ"
    );
    e.choisir_outil(Outil::Mur);
    e.choisir_outil(Outil::Peindre);
    e.choisir_mode(Mode::Conception);
    assert_eq!(e.outil_en_main(), Some(Outil::Mur));
    e.choisir_mode(Mode::Edition);
    assert_eq!(e.outil_en_main(), Some(Outil::Peindre));
    e.agir(Action::Selection(OutilSelection::Baguette));
    e.choisir_mode(Mode::Conception);
    assert_eq!(e.outil_en_main(), Some(Outil::Mur));
    e.choisir_mode(Mode::Edition);
    assert_eq!(e.outil_en_main(), None, "la baguette, pas le pinceau");
    assert_eq!(e.outil_selection, OutilSelection::Baguette);
    // Rester dans son mode ne change rien.
    e.choisir_mode(Mode::Edition);
    assert_eq!(e.outil_en_main(), None);
    // Revenu au Dessin, le mur retrouvé rallume le plan où l'on trace.
    e.plan.actif = false;
    e.choisir_mode(Mode::Conception);
    assert!(e.plan.actif, "un outil de tracé retrouvé allume le plan");
}

/// **Les points d'un tracé attendent l'autre mode** : un pinceau pris au
/// Monde ne les lâche pas, mais ils n'agissent pas tant que le mur n'est
/// pas en main — ni Entrée, ni Retour arrière, ni les chiffres. Revenu au
/// Dessin, Entrée pose le mur qu'on traçait. Un autre outil du DESSIN, lui,
/// les lâche.
#[test]
fn les_points_d_un_trace_attendent_l_autre_mode() {
    let mut e = en_main(Outil::Mur);
    for [x, z] in [[0, 0], [5, 0], [5, 5]] {
        cliquer(&mut e, x, z);
    }
    e.agir(Action::Outil(Outil::Peindre));
    assert_eq!(e.polyligne.points.len(), 3, "ils attendent");
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    assert!(
        e.demande.is_none(),
        "Entrée ne pose pas un mur qu'on ne voit pas"
    );
    e.agir(Action::RetirerPoint);
    assert_eq!(e.polyligne.points.len(), 3, "Retour arrière n'y touche pas");
    e.touche(Touche::Chiffre(4), false, false);
    assert!(e.saisie.vide(), "un chiffre n'est pas une longueur ici");

    e.choisir_mode(Mode::Conception);
    assert!(e.tient(Outil::Mur));
    assert_eq!(e.polyligne.points.len(), 3);
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    assert!(matches!(
        e.demande,
        Some(Commande::Element(ActionElement::Tracer { .. }))
    ));

    // Au Monde avec un outil de SÉLECTION en main, le mur reste l'outil
    // RETENU : Entrée ne doit pas l'envoyer pour autant.
    let mut e = en_main(Outil::Mur);
    for [x, z] in [[0, 0], [5, 0], [5, 5]] {
        cliquer(&mut e, x, z);
    }
    e.choisir_mode(Mode::Edition);
    assert_eq!(e.outil_en_main(), None, "la boîte en main");
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    assert!(e.demande.is_none(), "Entrée n'envoie pas le mur retenu");
    assert_eq!(e.polyligne.points.len(), 3);

    let mut e = en_main(Outil::Mur);
    cliquer(&mut e, 0, 0);
    e.agir(Action::Outil(Outil::Dalle));
    assert!(
        e.polyligne.points.is_empty(),
        "un outil du même mode les lâche"
    );
}

/// **Un geste tenu ne passe pas d'un mode à l'autre** : le tirage rend la
/// sélection de départ, même quand la main tenait un outil de sélection.
#[test]
fn un_geste_tenu_ne_change_pas_de_mode() {
    let mut e = en_main(Outil::Mur);
    e.touche(Touche::Lettre('r'), false, false);
    cliquer(&mut e, 0, 0);
    e.touche(Touche::Chiffre(7), false, false);
    assert!(!e.saisie.vide());
    e.choisir_mode(Mode::Edition);
    assert!(e.saisie.vide(), "ce qui était tapé part avec le mode");
}

// ── le rectangle ────────────────────────────────────────────────────────────

/// Les points que le tracé envoyé emporte, et s'il est fermé.
fn points_du_trace(c: &Commande) -> (Vec<[i32; 2]>, Option<bool>) {
    match c {
        Commande::Element(ActionElement::Tracer { implantation, .. }) => match implantation {
            Implantation::Mur { points, ferme, .. } => (points.clone(), Some(*ferme)),
            Implantation::Dalle { points, .. } | Implantation::Toit { points, .. } => {
                (points.clone(), None)
            }
            Implantation::Ouverture { .. } => panic!("une ouverture n'a pas de points"),
        },
        _ => panic!("pas un tracé : {c:?}"),
    }
}

/// **Deux coins, une pièce** : le premier clic pose un coin, le second
/// envoie un mur FERMÉ sur les quatre sommets — ce qu'une polyligne aurait
/// demandé en cinq clics.
#[test]
fn un_mur_en_rectangle_part_au_second_coin_et_se_ferme() {
    let mut e = en_main(Outil::Mur);
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Rectangle));
    assert!(cliquer(&mut e, 0, 0).is_none());
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    let c = cliquer(&mut e, 6, 4).expect("le second coin pose la pièce");
    assert_eq!(
        points_du_trace(&c),
        (vec![[0, 0], [6, 0], [6, 4], [0, 4]], Some(true))
    );
    assert!(e.polyligne.points.is_empty(), "le tracé est parti");
    // Ce que le monde recevra : la pièce entière, ses deux bouts compris.
    let (bornes, _) = rendu_du_trace(&e, &c);
    assert_eq!((bornes.min.x, bornes.max.x), (0, 6));
    assert_eq!((bornes.min.z, bornes.max.z), (0, 4));
}

/// **Le second coin ne se couche pas sur un axe** : un rectangle long et
/// plat visé de loin tomberait dans les 22,5° et sortirait en segment.
#[test]
fn le_second_coin_ne_se_couche_pas() {
    let mut e = en_main(Outil::Mur);
    e.mode_de_trace = ModeDeTrace::Rectangle;
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([40, 3]);
    assert_eq!(e.point_de_trace(), Some([40, 3]));
    assert_eq!(
        e.figure_en_cours(),
        Some(Ok(vec![[0, 0], [40, 0], [40, 3], [0, 3]]))
    );
    // En polyligne, le même point se couche — c'est bien le mode qui décide.
    e.mode_de_trace = ModeDeTrace::Polyligne;
    assert_eq!(e.point_de_trace(), Some([40, 0]));
    assert!(e.figure_en_cours().is_none());
}

/// Un rectangle d'une case de large est un SEGMENT ouvert, d'une case en
/// tout un poteau — jamais un mur qui repasse sur lui-même.
#[test]
fn un_rectangle_aplati_part_ouvert() {
    let mut e = en_main(Outil::Mur);
    e.mode_de_trace = ModeDeTrace::Rectangle;
    cliquer(&mut e, 2, 2);
    let c = cliquer(&mut e, 2, 9).unwrap();
    assert_eq!(points_du_trace(&c), (vec![[2, 2], [2, 9]], Some(false)));
    cliquer(&mut e, 5, 5);
    let c = cliquer(&mut e, 5, 5).unwrap();
    assert_eq!(points_du_trace(&c), (vec![[5, 5]], Some(false)));
}

/// **« 5,3 » puis Entrée** : une pièce de 5 sur 3 depuis le premier coin,
/// du côté que montre la souris.
#[test]
fn une_piece_se_tape_en_deux_dimensions() {
    let mut e = en_main(Outil::Dalle);
    e.mode_de_trace = ModeDeTrace::Rectangle;
    cliquer(&mut e, 10, 10);
    e.vise.au_niveau = Some([0, 20]); // vers l'ouest et le sud
    for t in [Touche::Chiffre(5), Touche::Virgule, Touche::Chiffre(3)] {
        assert_eq!(e.touche(t, false, false), Reaction::Prise);
    }
    assert_eq!(e.saisie.texte, "5,3");
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().expect("Entrée pose la pièce");
    assert_eq!(
        points_du_trace(&c).0,
        vec![[10, 10], [6, 10], [6, 12], [10, 12]]
    );
    assert!(e.saisie.vide());

    // « 4 » seul : un carré, et sans souris sur le plan, vers l'est et le
    // sud — un rectangle tapé n'a pas besoin de direction.
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = None;
    e.touche(Touche::Chiffre(4), false, false);
    e.touche(Touche::Entree, false, false);
    let c = e.demande.take().unwrap();
    assert_eq!(points_du_trace(&c).0, vec![[0, 0], [3, 0], [3, 3], [0, 3]]);
}

/// La virgule n'a de sens qu'en rectangle : ailleurs elle est PRISE (sinon
/// elle tomberait sur un raccourci) et dit pourquoi elle ne fait rien.
#[test]
fn une_virgule_hors_rectangle_ne_separe_rien() {
    let mut e = en_main(Outil::Mur);
    cliquer(&mut e, 0, 0);
    e.touche(Touche::Chiffre(5), false, false);
    assert_eq!(e.touche(Touche::Virgule, false, false), Reaction::Prise);
    assert_eq!(e.saisie.texte, "5");
    assert!(e.message.contains("une seule longueur"), "{}", e.message);
}

/// **Un rectangle refusé RESTE sur son premier coin** : le clic suivant en
/// repose un autre, comme une polyligne refusée garde ses points.
#[test]
fn un_rectangle_refuse_garde_son_premier_coin() {
    let mut e = en_main(Outil::Mur);
    e.mode_de_trace = ModeDeTrace::Rectangle;
    e.plan.y = PLAN_Y.1; // au plafond : le mur n'a plus où monter
    cliquer(&mut e, 0, 0);
    assert!(cliquer(&mut e, 4, 4).is_none());
    assert!(e.message.contains("plafond"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
}

/// **La bascule ne jette rien en silence** : au milieu d'une polyligne de
/// plusieurs points, elle passe à la COURBE, qui les garde tous — elle se
/// clique pareil —, puis refuse d'aller plus loin et dit quoi faire ; avec
/// un seul point, ce point devient le premier coin.
#[test]
fn la_bascule_refuse_de_jeter_une_polyligne() {
    let mut e = en_main(Outil::Mur);
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 5, 0);
    assert_eq!(e.touche(Touche::Lettre('r'), false, false), Reaction::Prise);
    assert_eq!(e.mode_de_trace, ModeDeTrace::Courbe);
    assert_eq!(e.polyligne.points.len(), 2);
    assert_eq!(e.touche(Touche::Lettre('r'), false, false), Reaction::Prise);
    assert_eq!(e.mode_de_trace, ModeDeTrace::Courbe);
    assert_eq!(e.polyligne.points.len(), 2);
    assert!(e.message.contains("finir ou abandonner"), "{}", e.message);

    e.retirer_point();
    assert!(e.basculer_trace());
    assert_eq!(e.mode_de_trace, ModeDeTrace::Rectangle);
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    let c = cliquer(&mut e, 3, 3).unwrap();
    assert_eq!(points_du_trace(&c).0.len(), 4);
}

// ── les figures ─────────────────────────────────────────────────────────────

/// Les colonnes d'une figure, telles que la face du générateur les couvre.
fn colonnes_de(points: &[[i32; 2]]) -> std::collections::BTreeSet<[i32; 2]> {
    tf_ops::trace::dalle(points, 0, 1)
        .unwrap()
        .rangees()
        .iter()
        .flat_map(|&(z, x0, x1)| (x0..=x1).map(move |x| [x, z]))
        .collect()
}

/// **Deux points, la figure du générateur** — pour le mur, la dalle et le
/// toit, et dans chacun des trois modes : ce qui part est EXACTEMENT ce que
/// `tf_ops::figure` rend, fermé, et ce que la dalle couvre est la figure.
#[test]
fn chaque_figure_part_au_second_point_telle_que_le_generateur_la_rend() {
    use tf_ops::figure;
    let centre = [3, -2];
    let cas = [
        (
            ModeDeTrace::Ellipse,
            [-14, 9],
            figure::ellipse(centre, [-14, 9]),
        ),
        (ModeDeTrace::Cercle, [10, 4], figure::cercle(centre, 9)),
        (
            ModeDeTrace::Polygone,
            [3, -13],
            figure::polygone(centre, 11, 8, figure::pas_le_plus_proche(8, 0, -11)),
        ),
    ];
    for o in [Outil::Mur, Outil::Dalle, Outil::Toit] {
        for (m, second, attendu) in &cas {
            let attendu = attendu.clone().unwrap();
            assert!(attendu.len() > 4, "{m:?} : une vraie figure");
            let mut e = en_main(o);
            assert!(e.choisir_mode_de_trace(*m));
            assert!(cliquer(&mut e, centre[0], centre[1]).is_none());
            assert_eq!(e.polyligne.points, vec![centre]);
            let nom = if m.depuis_le_centre() {
                "centre"
            } else {
                "coin 1"
            };
            assert!(
                e.message.starts_with(&format!("{nom} : x 3, z -2")),
                "{o:?} {m:?} : {}",
                e.message
            );
            e.vise.au_niveau = Some(*second);
            assert_eq!(
                e.figure_en_cours(),
                Some(Ok(attendu.clone())),
                "{o:?} {m:?}"
            );
            let c = cliquer(&mut e, second[0], second[1])
                .unwrap_or_else(|| panic!("{o:?} {m:?} : {}", e.message));
            let (points, ferme) = points_du_trace(&c);
            assert_eq!(points, attendu, "{o:?} {m:?}");
            if o == Outil::Mur {
                assert_eq!(ferme, Some(true), "{m:?} : une figure est une pièce");
            }
            assert!(e.polyligne.points.is_empty(), "le tracé est parti");
            // Ce que le monde recevra, par le rendu du MOTEUR : la dalle est
            // la figure colonne pour colonne, le mur (d'épaisseur 1) son bord
            // en 8-voisinage, et le toit la couvre, débord compris.
            let (_, r) = rendu_du_trace(&e, &c);
            let couvertes: std::collections::BTreeSet<[i32; 2]> =
                r.tout().cases().map(|q| [q.x, q.z]).collect();
            let figure = colonnes_de(&attendu);
            match o {
                Outil::Dalle => assert_eq!(couvertes, figure, "{m:?}"),
                Outil::Mur => {
                    let bord: std::collections::BTreeSet<[i32; 2]> = figure
                        .iter()
                        .copied()
                        .filter(|&[x, z]| {
                            (-1..=1)
                                .any(|dx| (-1..=1).any(|dz| !figure.contains(&[x + dx, z + dz])))
                        })
                        .collect();
                    assert_eq!(couvertes, bord, "{m:?}");
                }
                _ => assert!(couvertes.is_superset(&figure), "{m:?}"),
            }
        }
    }
}

/// Les cases du disque de rayon `r` autour de `centre` dont le centre est à
/// moins de `demi` degrés du NORD — calculé autrement que le générateur :
/// en flottants, par l'angle de chaque case.
fn vers_le_nord(centre: [i32; 2], demi: f64) -> impl Fn(&[i32; 2]) -> bool {
    move |&[x, z]| {
        let (dx, dz) = (f64::from(x - centre[0]), f64::from(z - centre[1]));
        let ecart = (dz.atan2(dx).to_degrees() + 90.0).rem_euclid(360.0);
        [x, z] == centre || ecart.min(360.0 - ecart) <= demi + 1e-9
    }
}

/// **L'arc : un mur courbe OUVERT, une surface en part de tarte.** Le mur
/// part comme une polyligne finie sur son dernier point — sa corde n'est
/// pas posée — et le monde reçoit l'anneau du cercle dans l'angle, rien
/// d'autre ; la dalle reçoit le disque dans l'angle, et le toit le couvre.
/// La fiche et la barre disent lequel des deux part.
#[test]
fn l_arc_part_ouvert_pour_un_mur_et_en_secteur_pour_une_surface() {
    use std::collections::BTreeSet;
    use tf_ops::figure;
    let centre = [3, -2];
    let second = [3, -12];
    let disque = colonnes_de(&figure::cercle(centre, 10).unwrap());
    let anneau: BTreeSet<[i32; 2]> = disque
        .iter()
        .copied()
        .filter(|&[x, z]| (-1..=1).any(|dx| (-1..=1).any(|dz| !disque.contains(&[x + dx, z + dz]))))
        .collect();
    let dans_l_angle = vers_le_nord(centre, 60.0);
    for o in [Outil::Mur, Outil::Dalle, Outil::Toit] {
        let mut e = en_main(o);
        e.angle_de_l_arc = 120;
        assert!(e.choisir_mode_de_trace(ModeDeTrace::Arc));
        let nom = if o == Outil::Mur { "arc" } else { "secteur" };
        assert!(
            e.message.contains(&format!("tracé en {nom} de 120°")),
            "{o:?} : {}",
            e.message
        );
        assert_eq!(e.figure_fermee(), o != Outil::Mur, "{o:?}");
        assert!(cliquer(&mut e, centre[0], centre[1]).is_none());
        assert!(
            e.message.starts_with("centre : x 3, z -2")
                && e.message.contains(&format!("le {nom} de 120°")),
            "{o:?} : {}",
            e.message
        );
        let attendu = if o == Outil::Mur {
            figure::arc(centre, 10, 6, 120)
        } else {
            figure::secteur(centre, 10, 6, 120)
        }
        .unwrap();
        e.vise.au_niveau = Some(second);
        assert_eq!(e.figure_en_cours(), Some(Ok(attendu.clone())), "{o:?}");
        let c = cliquer(&mut e, second[0], second[1])
            .unwrap_or_else(|| panic!("{o:?} : {}", e.message));
        let (points, ferme) = points_du_trace(&c);
        assert_eq!(points, attendu, "{o:?}");
        let (_, r) = rendu_du_trace(&e, &c);
        let couvertes: BTreeSet<[i32; 2]> = r.tout().cases().map(|q| [q.x, q.z]).collect();
        let secteur: BTreeSet<[i32; 2]> = disque.iter().copied().filter(&dans_l_angle).collect();
        match o {
            Outil::Mur => {
                assert_eq!(ferme, Some(false), "un mur en arc n'a pas de corde");
                let arc: BTreeSet<[i32; 2]> =
                    anneau.iter().copied().filter(&dans_l_angle).collect();
                assert_eq!(couvertes, arc);
                // La corde passerait par le milieu des deux bouts.
                assert!(!couvertes.contains(&[3, -7]));
            }
            Outil::Dalle => assert_eq!(couvertes, secteur),
            _ => assert!(couvertes.is_superset(&secteur)),
        }
    }
}

/// **Un rayon tapé, puis Entrée** : le cercle ne regarde pas la souris ; le
/// polygone se tourne vers elle, et sans elle met un côté face au nord.
#[test]
fn un_rayon_se_tape_pour_un_cercle_et_un_polygone() {
    use tf_ops::figure;
    let mut e = en_main(Outil::Mur);
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([3, 40]);
    for t in [Touche::Chiffre(1), Touche::Chiffre(2)] {
        assert_eq!(e.touche(t, false, false), Reaction::Prise);
    }
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().expect("Entrée pose le cercle");
    assert_eq!(points_du_trace(&c).0, figure::cercle([0, 0], 12).unwrap());
    assert!(e.saisie.vide());

    e.choisir_mode_de_trace(ModeDeTrace::Polygone);
    e.cotes_du_polygone = 6;
    for (vers, pas) in [
        (None, figure::pas_le_plus_proche(6, 0, 0)),
        (Some([10, -30]), figure::pas_le_plus_proche(6, 0, -40)),
    ] {
        cliquer(&mut e, 10, 10);
        e.vise.au_niveau = vers;
        e.touche(Touche::Chiffre(9), false, false);
        e.touche(Touche::Entree, false, false);
        let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
        assert_eq!(
            points_du_trace(&c).0,
            figure::polygone([10, 10], 9, 6, pas).unwrap(),
            "{vers:?}"
        );
    }
    // Zéro n'est pas un rayon : refusé, en le disant, sans perdre le centre.
    cliquer(&mut e, 0, 0);
    e.touche(Touche::Chiffre(0), false, false);
    e.touche(Touche::Entree, false, false);
    assert!(e.demande.is_none());
    assert!(e.message.contains("un rayon"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    assert!(e.saisie.vide(), "le zéro refusé est oublié");
}

/// **Un rayon tapé tourne l'arc vers la souris** — au nord sans elle —, et
/// le mur part ouvert ; la dalle, elle, reçoit le secteur.
#[test]
fn un_rayon_se_tape_pour_un_arc() {
    use tf_ops::figure;
    for o in [Outil::Mur, Outil::Dalle] {
        let mut e = en_main(o);
        e.choisir_mode_de_trace(ModeDeTrace::Arc);
        for (vers, huitieme) in [(None, 6), (Some([30, 31]), 1)] {
            cliquer(&mut e, 10, 10);
            e.vise.au_niveau = vers;
            e.touche(Touche::Chiffre(9), false, false);
            e.touche(Touche::Entree, false, false);
            let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
            let (points, ferme) = points_du_trace(&c);
            let attendu = if o == Outil::Mur {
                figure::arc([10, 10], 9, huitieme, 180)
            } else {
                figure::secteur([10, 10], 9, huitieme, 180)
            };
            assert_eq!(points, attendu.unwrap(), "{o:?} {vers:?}");
            assert_eq!(ferme, (o == Outil::Mur).then_some(false), "{o:?}");
        }
    }
}

/// **Une ellipse se tape comme un rectangle** : « 21,15 », depuis le premier
/// coin et du côté de la souris — l'ellipse inscrite dans CETTE boîte.
#[test]
fn une_ellipse_se_tape_en_deux_dimensions() {
    let mut e = en_main(Outil::Dalle);
    e.choisir_mode_de_trace(ModeDeTrace::Ellipse);
    cliquer(&mut e, 10, 10);
    e.vise.au_niveau = Some([0, 20]);
    for t in [
        Touche::Chiffre(2),
        Touche::Chiffre(1),
        Touche::Virgule,
        Touche::Chiffre(1),
        Touche::Chiffre(5),
        Touche::Entree,
    ] {
        assert_eq!(e.touche(t, false, false), Reaction::Prise);
    }
    let c = e.demande.take().expect("Entrée pose l'ellipse");
    let coin = tf_app::gestes::coin_tape([10, 10], [0, 20], 21, 15).unwrap();
    assert_eq!(coin, [-10, 24]);
    assert_eq!(
        points_du_trace(&c).0,
        tf_ops::figure::ellipse([10, 10], coin).unwrap()
    );
}

/// **Un seul nombre pour un rayon** : la virgule est prise — sinon elle
/// tomberait sur un raccourci — et dit pourquoi elle ne sépare rien.
#[test]
fn une_virgule_en_cercle_ne_separe_rien() {
    for m in [ModeDeTrace::Cercle, ModeDeTrace::Polygone] {
        let mut e = en_main(Outil::Mur);
        e.choisir_mode_de_trace(m);
        cliquer(&mut e, 0, 0);
        e.touche(Touche::Chiffre(5), false, false);
        assert_eq!(e.touche(Touche::Virgule, false, false), Reaction::Prise);
        assert_eq!(e.saisie.texte, "5");
        assert!(e.message.contains("le rayon"), "{m:?} : {}", e.message);
    }
}

/// **Entrée sans chiffre fait le clic** vers la souris : une figure n'a que
/// son premier point, il n'y a rien d'autre à « finir ».
#[test]
fn entree_pose_la_figure_vers_la_souris() {
    let mut e = en_main(Outil::Mur);
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([5, 0]);
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().expect("Entrée pose le cercle");
    assert_eq!(
        points_du_trace(&c).0,
        tf_ops::figure::cercle([0, 0], 5).unwrap()
    );
}

/// **Trop grande, la figure se refuse AVANT de partir** — la fiche le dit
/// dès la souris (`figure_en_cours`), le clic le redit — et garde son
/// centre : le clic suivant en repose une autre.
#[test]
fn une_figure_trop_grande_garde_son_premier_point() {
    let mut e = en_main(Outil::Mur);
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([600, 0]);
    assert!(matches!(e.figure_en_cours(), Some(Err(_))));
    assert!(cliquer(&mut e, 600, 0).is_none());
    assert!(e.message.contains("trop grande"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    assert!(cliquer(&mut e, 20, 0).is_some(), "{}", e.message);
    // Un rayon TAPÉ trop grand : refusé de même, et oublié — sinon le
    // chiffre suivant s'y ajouterait, « 600 » puis « 6005 ».
    cliquer(&mut e, 0, 0);
    for t in [Touche::Chiffre(6), Touche::Chiffre(0), Touche::Chiffre(0)] {
        e.touche(t, false, false);
    }
    e.touche(Touche::Entree, false, false);
    assert!(e.demande.is_none());
    assert!(e.message.contains("trop grande"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    assert!(e.saisie.vide(), "le rayon refusé est oublié");
}

/// **La barre d'état dit les deux clics de la figure** — pas les « sommets »
/// d'une polyligne —, pour le mur, la dalle, le toit et le volume ; en
/// polyligne, et pour tout autre outil, la légende de l'outil.
#[test]
fn la_barre_dit_les_deux_clics_de_la_figure() {
    for o in [Outil::Mur, Outil::Dalle, Outil::Toit, Outil::Volume] {
        let mut e = en_main(o);
        assert_eq!(e.legende(), o.legende(), "{o:?} en polyligne");
        let mut vues = std::collections::BTreeSet::new();
        // La courbe se clique comme la polyligne : la légende de l'outil.
        e.choisir_mode_de_trace(ModeDeTrace::Courbe);
        assert_eq!(e.legende(), o.legende(), "{o:?} en courbe");
        for m in ModeDeTrace::TOUS.into_iter().filter(|m| !m.par_points()) {
            e.choisir_mode_de_trace(m);
            let l = e.legende().into_owned();
            let clics = m.deux_clics().expect("une figure a deux clics");
            assert!(l.contains(clics), "{o:?} {m:?} : {l}");
            assert!(l.contains("gauche") && l.contains("droit"), "{l}");
            assert_eq!(l.contains("tirer ou pousser"), o == Outil::Volume, "{l}");
            assert_eq!(l.contains("choisir l'élément"), o != Outil::Volume, "{l}");
            assert!(vues.insert(l), "{o:?} : deux figures, une légende");
        }
    }
    // Un autre outil garde la sienne, quel que soit le mode de tracé ; et un
    // outil de SÉLECTION en main parle pour lui, même quand l'outil retenu
    // trace une figure.
    let mut e = en_main(Outil::Forme);
    e.mode_de_trace = ModeDeTrace::Cercle;
    assert_eq!(e.legende(), Outil::Forme.legende());
    for o in [Outil::Forme, Outil::Mur, Outil::Volume] {
        let mut e = en_main(o);
        e.mode_de_trace = ModeDeTrace::Cercle;
        e.choisir_selection(OutilSelection::Boite);
        assert_eq!(e.legende(), e.outil_selection.legende(), "{o:?}");
    }
    assert_eq!(ModeDeTrace::Polyligne.deux_clics(), None);
}

/// **R fait le tour des modes** en gardant le point posé — il devient le
/// coin ou le centre —, et chacun dit comment il se trace ; au milieu d'une
/// polyligne, il refuse.
#[test]
fn r_fait_le_tour_des_modes_et_garde_le_point_pose() {
    let mut e = en_main(Outil::Dalle);
    cliquer(&mut e, 0, 0);
    e.touche(Touche::Chiffre(4), false, false);
    for (m, mot) in [
        (ModeDeTrace::Courbe, "tracé en courbe"),
        (ModeDeTrace::Rectangle, "rectangle"),
        (ModeDeTrace::Ellipse, "ellipse"),
        (ModeDeTrace::Cercle, "le centre"),
        (ModeDeTrace::Polygone, "polygone à 8 côtés"),
        (ModeDeTrace::Arc, "secteur de 180°"),
        (ModeDeTrace::Polyligne, "par points"),
    ] {
        assert_eq!(e.touche(Touche::Lettre('r'), false, false), Reaction::Prise);
        assert_eq!(e.mode_de_trace, m);
        assert!(e.message.contains(mot), "{m:?} : {}", e.message);
        assert_eq!(e.polyligne.points, vec![[0, 0]]);
        assert!(e.saisie.vide(), "{m:?} : une saisie ne change pas de sens");
    }
    cliquer(&mut e, 5, 0);
    assert!(!e.choisir_mode_de_trace(ModeDeTrace::Cercle));
    assert_eq!(e.mode_de_trace, ModeDeTrace::Polyligne);
    assert!(e.message.contains("finir ou abandonner"), "{}", e.message);
    assert_eq!(e.polyligne.points.len(), 2);
}

// ── les lettres d'outils ────────────────────────────────────────────────────

/// **Une lettre prend son outil ET son mode** : une touche qui ne ferait
/// rien hors de son mode serait une touche qu'on croit cassée.
#[test]
fn une_lettre_prend_l_outil_et_passe_dans_son_mode() {
    let mut e = etat();
    assert_eq!(e.mode, Mode::Edition);
    assert_eq!(e.touche(Touche::Lettre('m'), false, false), Reaction::Prise);
    assert_eq!((e.mode, e.outil), (Mode::Conception, Outil::Mur));
    assert!(e.plan.actif, "un outil de tracé allume le plan");

    assert_eq!(e.touche(Touche::Lettre('b'), false, false), Reaction::Prise);
    assert_eq!(e.mode, Mode::Edition);
    assert_eq!(e.outil_selection, OutilSelection::Baguette);

    // Chaque outil, par SA lettre lue dans la table : rien n'est recopié. Il
    // passe dans SON mode, et la main le tient.
    for o in Outil::TOUS {
        let r = tf_app::gestes::raccourci_de(Action::Outil(o)).unwrap();
        e.touche(r.touche, r.ctrl, false);
        assert_eq!(
            (e.mode, e.outil_en_main()),
            (o.mode(), Some(o)),
            "{}",
            r.combinaison()
        );
    }
    for o in OutilSelection::TOUS {
        let r = tf_app::gestes::raccourci_de(Action::Selection(o)).unwrap();
        e.touche(r.touche, r.ctrl, false);
        assert_eq!((e.mode, e.outil_selection), (Mode::Edition, o));
    }
}

/// Pendant un tracé, les chiffres sont une longueur — mais une LETTRE reste
/// un raccourci : changer d'outil abandonne le tracé, il ne l'écrit pas.
#[test]
fn changer_d_outil_abandonne_le_trace() {
    let mut e = en_main(Outil::Mur);
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 5, 0);
    e.touche(Touche::Lettre('n'), false, false);
    assert_eq!(e.outil, Outil::Dalle);
    assert!(e.polyligne.points.is_empty());
    assert!(e.demande.is_none(), "rien n'est parti au moteur");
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

/// **Échap abandonne ce qui est en cours, et ne quitte JAMAIS.** Il quittait
/// quand il n'y avait plus rien à abandonner : deux Échap de trop pour lâcher
/// un geste, et la fenêtre disparaissait. Sans rien à lâcher, il le DIT — et
/// dit comment fermer.
#[test]
fn echap_abandonne_et_ne_quitte_jamais() {
    let mut e = en_main(Outil::Mur);
    cliquer(&mut e, 0, 0);
    assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Prise);
    assert!(e.polyligne.points.is_empty());
    for _ in 0..3 {
        assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Prise);
        assert!(!e.quitter, "Échap ne doit jamais fermer la fenêtre");
        assert!(e.message.contains("rien à abandonner"), "{}", e.message);
        assert!(e.message.contains("Quitter"), "{}", e.message);
    }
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

    assert_eq!(e.agir(Action::Outil(Outil::Coller)), Reaction::Prise);
    assert!(e.mode == Mode::Edition, "coller est un outil du Monde");
    assert!(e.tient(Outil::Coller));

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

// ── le type de mur ──────────────────────────────────────────────────────────

use std::sync::Arc;
use tf_app::etat::{EtatDuType, TypeEnMain};
use tf_app::moteur::Elements;
use tf_ops::elements::{Categorie, Document, GabaritDalle};

fn colombage(remplissage: &str) -> Gabarit {
    Gabarit::Mur(GabaritMur {
        remplissage: remplissage.into(),
        cadre: Some("minecraft:oak_log".into()),
        entraxe: 4,
        epaisseur: 1,
        hauteur: 4,
    })
}

fn un_type(id: u64, nom: &str, gabarit: Gabarit) -> TypeElement {
    TypeElement {
        id,
        nom: nom.into(),
        gabarit: gabarit.normaliser().unwrap(),
    }
}

fn un_mur(id: u64, type_id: u64, points: Vec<[i32; 2]>) -> Element {
    Element {
        id,
        type_id,
        dim: Dimension::Overworld,
        monde: Height::MODERNE,
        implantation: Implantation::Mur {
            points,
            ferme: false,
            base: 64,
        },
    }
}

/// Ce que le fil publierait : un document et sa version.
fn publier(e: &mut Etat, version: u64, types: Vec<TypeElement>, elements: Vec<Element>) {
    let prochain = types
        .iter()
        .map(|t| t.id)
        .chain(elements.iter().map(|e| e.id))
        .max()
        .unwrap_or(0)
        + 1;
    e.suivre_elements(Elements {
        doc: Arc::new(Document {
            prochain,
            types,
            elements,
        }),
        erreur: None,
        version,
    });
}

fn tracer_un_segment(e: &mut Etat) -> Option<Commande> {
    e.polyligne.points = vec![[0, 0], [5, 0]];
    e.finir_trace(false)
}

/// L'action sur les éléments qu'une commande porte — `Commande` ne se
/// compare pas, `ActionElement` si.
fn action(c: Option<Commande>) -> Option<ActionElement> {
    match c? {
        Commande::Element(a) => Some(a),
        c => panic!("pas une action sur les éléments : {c:?}"),
    }
}

fn choix_de(c: &Commande) -> &Choix {
    match c {
        Commande::Element(ActionElement::Tracer { choix, .. }) => choix,
        _ => panic!("pas un tracé : {c:?}"),
    }
}

/// **Le premier tracé crée le type ; la publication lui donne son numéro** —
/// par la règle même du moteur (`type_identique`). Le tracé suivant le
/// désigne : il ne crée pas un second « Mur de pierre ».
#[test]
fn le_premier_trace_cree_le_type_et_la_publication_lui_donne_son_numero() {
    let mut e = en_main(Outil::Mur);
    assert_eq!(e.type_mur.id, None);
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::Neuf);
    let c = tracer_un_segment(&mut e).expect("un modèle se trace");
    let Choix::Nouveau { nom, gabarit } = choix_de(&c) else {
        panic!("{c:?}")
    };
    assert_eq!(nom, "Mur de pierre");
    let t = un_type(1, nom, gabarit.clone());
    publier(&mut e, 1, vec![t], vec![un_mur(2, 1, vec![[0, 0], [5, 0]])]);
    assert_eq!(e.type_mur.id, Some(1), "la publication le retrouve");
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);
    let c = tracer_un_segment(&mut e).unwrap();
    assert_eq!(choix_de(&c), &Choix::Existant(1));
    // La dalle n'a pas pris le type du mur : chacun garde le sien.
    assert_eq!(e.type_dalle.id, None);
}

/// Un modèle dont le NOM est pris par un type différent part sous un nom
/// libre — celui que le moteur lui donnera, donc celui sous lequel la
/// publication le retrouvera.
#[test]
fn un_nom_pris_par_un_autre_type_part_sous_un_nom_libre() {
    let mut e = en_main(Outil::Mur);
    publier(
        &mut e,
        1,
        vec![un_type(1, "Mur de pierre", colombage("oak_planks"))],
        vec![],
    );
    assert_eq!(e.type_mur.id, None, "même nom, autre gabarit : pas lui");
    let c = tracer_un_segment(&mut e).unwrap();
    let Choix::Nouveau { nom, .. } = choix_de(&c) else {
        panic!("{c:?}")
    };
    assert_eq!(nom, "Mur de pierre (2)");
    assert_eq!(e.type_mur.nom, "Mur de pierre (2)");
}

/// **Des modifications en attente refusent le tracé** — sinon un mur partirait
/// avec un type que le document ne connaît pas encore, ou avec l'ancien sans
/// le dire. Le tracé reste ; « Mettre à jour » applique, « Annuler » jette.
/// Un nom seul ne change aucun bloc : il ne bloque rien.
#[test]
fn un_type_modifie_refuse_le_trace_jusqu_a_la_mise_a_jour() {
    let mut e = en_main(Outil::Mur);
    publier(
        &mut e,
        1,
        vec![un_type(1, "Colombage", colombage("oak_planks"))],
        vec![
            un_mur(2, 1, vec![[0, 0], [5, 0]]),
            un_mur(3, 1, vec![[0, 9], [5, 9]]),
        ],
    );
    e.choisir_type(1);
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);
    assert_eq!(action(e.demande_mettre_a_jour_type(Categorie::Mur)), None);

    // « oak_planks » tapé vaut le « minecraft:oak_planks » du document.
    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.remplissage = "oak_planks".into();
    }
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);

    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.remplissage = "spruce_planks".into();
    }
    assert_eq!(
        e.etat_du_type(Categorie::Mur),
        EtatDuType::Modifie { elements: 2 }
    );
    assert!(tracer_un_segment(&mut e).is_none());
    assert!(e.message.contains("Mettre à jour"), "{}", e.message);
    assert_eq!(e.polyligne.points.len(), 2, "le tracé reste");
    assert_eq!(
        action(e.demande_mettre_a_jour_type(Categorie::Mur)),
        Some(ActionElement::ModifierType {
            id: 1,
            nom: "Colombage".into(),
            gabarit: colombage("spruce_planks"),
        })
    );

    e.annuler_modifications(Categorie::Mur);
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);

    // Un nom effacé GARDE le nom — la règle de la mise à jour : rien à
    // appliquer.
    e.type_mur.nom = "  ".into();
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);
    e.type_mur.nom = "Pan de bois".into();
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::Renomme);
    let c = tracer_un_segment(&mut e).expect("un nom ne bloque pas");
    assert_eq!(choix_de(&c), &Choix::Existant(1));
    assert!(e.demande_mettre_a_jour_type(Categorie::Mur).is_some());

    // Un champ qui ne se lit pas le dit, et refuse.
    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.epaisseur = 0;
    }
    assert!(matches!(
        e.etat_du_type(Categorie::Mur),
        EtatDuType::Invalide(_)
    ));
    assert!(tracer_un_segment(&mut e).is_none());
    assert!(e.message.contains("épaisseur"), "{}", e.message);
    e.dupliquer_type(Categorie::Mur);
    assert!(e.demande.is_none(), "un type illisible ne se duplique pas");
    assert!(e.message.starts_with("dupliquer"), "{}", e.message);
}

/// **Un document illisible refuse tout tracé** : le moteur n'écrirait rien
/// par-dessus, et un mur posé que le document ne connaîtrait pas ne suivrait
/// jamais son type.
#[test]
fn un_document_illisible_refuse_le_trace() {
    let mut e = en_main(Outil::Mur);
    e.suivre_elements(Elements {
        doc: Arc::default(),
        erreur: Some("document des murs et dalles illisible : abîmé".into()),
        version: 1,
    });
    assert!(tracer_un_segment(&mut e).is_none());
    assert!(e.message.contains("rien n'y sera écrit"), "{}", e.message);
    assert_eq!(e.polyligne.points.len(), 2, "le tracé reste");
}

/// **Un modèle que le monde a déjà, c'est LUI** — choisi dans la liste, il
/// montre ses éléments ; rendu identique à la main, le tracé le désigne au
/// lieu d'en créer un second.
#[test]
fn un_modele_que_le_monde_a_deja_est_retrouve() {
    let mut e = en_main(Outil::Mur);
    let pierre = TypeEnMain::modele(Categorie::Mur, 0);
    publier(
        &mut e,
        1,
        vec![un_type(1, &pierre.nom, pierre.gabarit.clone())],
        vec![un_mur(2, 1, vec![[0, 0], [5, 0]])],
    );
    e.choisir_modele(Categorie::Mur, 1);
    assert_eq!(e.type_mur.id, None, "le colombage n'y est pas");
    e.choisir_modele(Categorie::Mur, 0);
    assert_eq!(e.type_mur.id, Some(1));
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);

    // Rendu identique à la main, sans publication entre-temps.
    e.choisir_modele(Categorie::Mur, 1);
    e.type_mur.nom = pierre.nom.clone();
    e.type_mur.gabarit = pierre.gabarit.clone();
    let c = tracer_un_segment(&mut e).unwrap();
    assert_eq!(choix_de(&c), &Choix::Existant(1));
}

/// **Le document change sous le type : les champs le suivent** — un Ctrl+Z,
/// une mise à jour qui revient. Sauf si des modifications de l'utilisateur
/// attendaient : elles ne sont pas écrasées en silence.
#[test]
fn le_type_suit_le_document_sauf_modifications_en_attente() {
    let mut e = en_main(Outil::Mur);
    let doc = |e: &mut Etat, v: u64, remplissage: &str| {
        publier(
            e,
            v,
            vec![un_type(1, "Colombage", colombage(remplissage))],
            vec![un_mur(2, 1, vec![[0, 0], [5, 0]])],
        )
    };
    doc(&mut e, 1, "oak_planks");
    e.choisir_type(1);

    doc(&mut e, 2, "spruce_planks");
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);
    assert_eq!(e.type_mur.gabarit, colombage("minecraft:spruce_planks"));

    // Une version déjà vue ne se relit pas.
    doc(&mut e, 2, "birch_planks");
    assert_eq!(e.type_mur.gabarit, colombage("minecraft:spruce_planks"));
    // Un second changement, toujours sans modification : suivi aussi — ce
    // qu'on a vu en dernier est le document d'AVANT, pas celui du choix.
    doc(&mut e, 3, "birch_planks");
    assert_eq!(e.type_mur.gabarit, colombage("minecraft:birch_planks"));

    // Des modifications attendent : un document qui change ne les écrase pas.
    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.remplissage = "dark_oak_planks".into();
    }
    doc(&mut e, 4, "acacia_planks");
    assert_eq!(
        e.etat_du_type(Categorie::Mur),
        EtatDuType::Modifie { elements: 1 }
    );
    if let Gabarit::Mur(g) = &e.type_mur.gabarit {
        assert_eq!(g.remplissage, "dark_oak_planks");
    }
    // La mise à jour demandée revient : à jour, sans rien perdre — et le
    // champ montre ce que le document a retenu, sous sa forme canonique.
    doc(&mut e, 5, "dark_oak_planks");
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);
    assert_eq!(e.type_mur.gabarit, colombage("minecraft:dark_oak_planks"));

    // Une publication qui ne change pas CE type ne touche pas aux champs :
    // « oak_log » tapé reste « oak_log » sous les doigts de l'utilisateur.
    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.cadre = Some("oak_log".into());
    }
    doc(&mut e, 6, "dark_oak_planks");
    if let Gabarit::Mur(g) = &e.type_mur.gabarit {
        assert_eq!(g.cadre.as_deref(), Some("oak_log"));
    }

    // Un Ctrl+Z défait la création du type : plus de numéro, les champs
    // restent — le prochain tracé le recrée.
    publier(&mut e, 7, vec![], vec![]);
    assert_eq!(e.type_mur.id, None);
    assert_eq!(e.type_mur.nom, "Colombage");
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::Neuf);
}

/// **Dupliquer fait un type NEUF depuis les champs** — c'est ainsi qu'on
/// change quelques murs sans changer tous les autres. L'original ne reçoit
/// rien.
#[test]
fn dupliquer_cree_un_type_neuf_depuis_les_champs() {
    let mut e = en_main(Outil::Mur);
    publier(
        &mut e,
        1,
        vec![un_type(1, "Colombage", colombage("oak_planks"))],
        vec![un_mur(2, 1, vec![[0, 0], [5, 0]])],
    );
    e.choisir_type(1);
    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.remplissage = "spruce_planks".into();
    }
    e.dupliquer_type(Categorie::Mur);
    assert_eq!(
        action(e.demande.take()),
        Some(ActionElement::CreerType {
            nom: "Colombage (2)".into(),
            gabarit: colombage("minecraft:spruce_planks"),
        })
    );
    assert_eq!(e.type_mur.id, None);
    assert_eq!(e.type_mur.nom, "Colombage (2)");
    publier(
        &mut e,
        2,
        vec![
            un_type(1, "Colombage", colombage("oak_planks")),
            un_type(3, "Colombage (2)", colombage("spruce_planks")),
        ],
        vec![un_mur(2, 1, vec![[0, 0], [5, 0]])],
    );
    assert_eq!(e.type_mur.id, Some(3));
    assert_eq!(e.etat_du_type(Categorie::Mur), EtatDuType::AJour);
}

/// Un type ne se supprime que si plus rien ne l'emploie — la fiche grise le
/// bouton, et l'état ne construit pas la commande.
#[test]
fn un_type_ne_se_supprime_que_s_il_n_est_plus_employe() {
    let mut e = en_main(Outil::Mur);
    let types = vec![un_type(1, "Colombage", colombage("oak_planks"))];
    publier(
        &mut e,
        1,
        types.clone(),
        vec![un_mur(2, 1, vec![[0, 0], [5, 0]])],
    );
    e.choisir_type(1);
    assert_eq!(action(e.demande_supprimer_type(Categorie::Mur)), None);
    publier(&mut e, 2, types, vec![]);
    assert_eq!(
        action(e.demande_supprimer_type(Categorie::Mur)),
        Some(ActionElement::SupprimerType { id: 1 })
    );
}

/// **L'élément sous le curseur** se retire, et donne son type — l'outil suit
/// sa catégorie. Le dernier posé gagne là où deux se croisent ; sur le plan,
/// il n'y a que de l'air.
#[test]
fn l_element_vise_se_retire_et_donne_son_type() {
    let mut e = en_main(Outil::Mur);
    let dalle = Element {
        id: 4,
        type_id: 3,
        dim: Dimension::Overworld,
        monde: Height::MODERNE,
        implantation: Implantation::Dalle {
            points: vec![[20, 0], [24, 0], [24, 4], [20, 4]],
            haut: 63,
        },
    };
    publier(
        &mut e,
        1,
        vec![
            un_type(1, "Colombage", colombage("oak_planks")),
            un_type(
                3,
                "Plancher",
                Gabarit::Dalle(GabaritDalle {
                    remplissage: "oak_planks".into(),
                    bordure: None,
                    epaisseur: 1,
                }),
            ),
        ],
        vec![un_mur(2, 1, vec![[0, 0], [10, 0]]), dalle],
    );
    viser(&mut e, 5, 65, 0);
    assert_eq!(e.element_vise().map(|el| el.id), Some(2));
    assert_eq!(
        action(e.demande_retirer_vise()),
        Some(ActionElement::Supprimer { id: 2 })
    );
    viser(&mut e, 5, 69, 0);
    assert!(e.element_vise().is_none(), "au-dessus du mur");
    viser(&mut e, 5, 65, 0);
    e.vise.sur_le_plan = true;
    assert!(e.element_vise().is_none(), "le plan n'est pas un mur");

    viser(&mut e, 21, 63, 1);
    e.prendre_type_vise();
    assert_eq!(e.outil, Outil::Dalle, "l'outil suit la catégorie");
    assert_eq!(e.type_dalle.id, Some(3));
    assert_eq!(e.type_dalle.nom, "Plancher");
    assert!(e.message.contains("Plancher"), "{}", e.message);
}

/// Un autre monde : ses numéros ne sont plus les nôtres, mais le type en main
/// garde ses champs — un choix de l'utilisateur.
#[test]
fn changer_de_monde_oublie_les_numeros_mais_garde_les_champs() {
    let mut e = en_main(Outil::Mur);
    publier(
        &mut e,
        1,
        vec![un_type(1, "Colombage", colombage("oak_planks"))],
        vec![],
    );
    e.choisir_type(1);
    e.recadrer([0.0; 3], [8.0; 3], 1.0);
    assert_eq!(e.type_mur.id, None);
    assert_eq!(e.type_mur.nom, "Colombage");
    assert!(e.elements.doc.types.is_empty());
    // Le nouveau monde a SON « Colombage » identique : il est retrouvé.
    publier(
        &mut e,
        1,
        vec![un_type(7, "Colombage", colombage("oak_planks"))],
        vec![],
    );
    assert_eq!(e.type_mur.id, Some(7));
}

/// Décocher le cadre garde son bloc de côté ; le recocher le rend.
#[test]
fn le_cadre_decoche_garde_son_bloc() {
    let mut e = en_main(Outil::Mur);
    e.choisir_modele(Categorie::Mur, 1);
    let cadre = |e: &Etat| match &e.type_mur.gabarit {
        Gabarit::Mur(g) => g.cadre.clone(),
        _ => unreachable!(),
    };
    assert!(cadre(&e).is_some(), "le colombage a un cadre");
    // Un cadre CHANGÉ, puis décoché : c'est lui qui revient, pas le défaut.
    if let Gabarit::Mur(g) = &mut e.type_mur.gabarit {
        g.cadre = Some("minecraft:stripped_spruce_log".into());
    }
    e.type_mur.basculer_cadre(false);
    assert_eq!(cadre(&e), None);
    e.type_mur.basculer_cadre(true);
    assert_eq!(cadre(&e).as_deref(), Some("minecraft:stripped_spruce_log"));
}

// ── les ouvertures ──────────────────────────────────────────────────────────

use tf_app::etat::Familles;
use tf_ops::elements::{GabaritOuverture, GenreOuverture};

/// Un mur de briques de 11 cases le long de l'axe X, à z = 0, pied à y = 64,
/// quatre de haut : le n° 2, de type n° 1.
fn avec_un_mur(o: Outil) -> Etat {
    let mut e = en_main(o);
    publier(
        &mut e,
        1,
        vec![un_type(1, "Briques", mur_de("bricks", 1, 4))],
        vec![un_mur(2, 1, vec![[0, 0], [10, 0]])],
    );
    e
}

fn porte_de(bloc: Option<&str>, largeur: u32) -> Gabarit {
    Gabarit::Ouverture(GabaritOuverture {
        genre: GenreOuverture::Porte,
        remplissage: bloc.map(str::to_string),
        relier: false,
        largeur,
        hauteur: 2,
        allege: 0,
    })
}

/// Les familles d'un petit pack : une vitre, une porte, un mur de pierre
/// (qui se relie en `low`/`tall`, jamais en `true`), de la pierre.
fn familles() -> Familles {
    use std::collections::{BTreeMap, BTreeSet};
    let v = |paires: &[(&str, &[&str])]| -> BTreeMap<String, BTreeSet<String>> {
        paires
            .iter()
            .map(|(k, vs)| (k.to_string(), vs.iter().map(|s| s.to_string()).collect()))
            .collect()
    };
    let cote: &[&str] = &["true"];
    let mur: &[&str] = &["none", "low", "tall"];
    Familles::depuis([
        (
            "minecraft:glass_pane",
            v(&[
                ("north", cote),
                ("south", cote),
                ("east", cote),
                ("west", cote),
            ]),
        ),
        (
            "minecraft:cobblestone_wall",
            v(&[("north", mur), ("south", mur), ("east", mur), ("west", mur)]),
        ),
        (
            "minecraft:oak_door",
            v(&[
                ("facing", &["north", "east"]),
                ("half", &["lower", "upper"]),
                ("hinge", &["left", "right"]),
            ]),
        ),
        (
            "minecraft:oak_stairs",
            v(&[
                ("facing", &["north", "east", "south", "west"]),
                ("half", &["bottom", "top"]),
                (
                    "shape",
                    &[
                        "straight",
                        "inner_left",
                        "inner_right",
                        "outer_left",
                        "outer_right",
                    ],
                ),
            ]),
        ),
        // Un escalier Minefield à UNE forme de coin : pas un escalier de toit.
        (
            "minefield:vieil_escalier",
            v(&[
                ("facing", &["north", "east", "south", "west"]),
                ("half", &["bottom", "top"]),
                ("shape", &["straight", "outer"]),
            ]),
        ),
        ("minecraft:stone", v(&[])),
    ])
}

/// **La porte sous le curseur** : le mur visé, le pan qui passe dessous, et
/// la position qui centre la porte sur la case visée. Ce que la vue montre et
/// ce que le clic envoie sont la MÊME fonction — l'implantation envoyée doit
/// donc tomber dans la boîte montrée.
#[test]
fn une_porte_se_pose_centree_sur_la_case_visee() {
    let mut e = avec_un_mur(Outil::Ouverture);
    e.type_ouverture.gabarit = porte_de(Some("oak_door"), 1);
    viser(&mut e, 4, 65, 0);
    let (imp, boite) = e.ouverture_visee().expect("un mur est visé");
    assert_eq!(
        imp,
        Implantation::Ouverture {
            hote: 2,
            segment: 0,
            debut: 4,
            retourne: false,
            miroir: false
        }
    );
    assert_eq!((boite.min.x, boite.max.x), (4, 4));
    assert_eq!(
        (boite.min.y, boite.max.y),
        (64, 65),
        "deux de haut, au pied"
    );
    let Some(ActionElement::Tracer {
        choix,
        implantation,
        ..
    }) = action(e.demande_ouverture())
    else {
        panic!("{}", e.message)
    };
    assert_eq!(implantation, imp, "le clic envoie ce que la vue montre");
    assert!(matches!(choix, Choix::Nouveau { .. }), "{choix:?}");
}

/// Une double porte visée près du bout du mur se serre contre le jambage au
/// lieu d'être refusée : on vise un mur, pas une case exacte.
#[test]
fn une_ouverture_visee_au_bout_du_mur_se_serre_contre_le_jambage() {
    let mut e = avec_un_mur(Outil::Ouverture);
    e.type_ouverture.gabarit = porte_de(Some("spruce_door"), 2);
    viser(&mut e, 10, 64, 0);
    let (imp, boite) = e.ouverture_visee().expect("serrée, elle tient");
    let Implantation::Ouverture { debut, .. } = imp else {
        panic!("{imp:?}")
    };
    // Onze cases, un de jambage à chaque bout : la porte finit en x = 9.
    assert_eq!(debut, 8);
    assert_eq!((boite.min.x, boite.max.x), (8, 9));
}

/// **Rien sous le curseur, rien qui parte** — et chaque refus dit pourquoi.
#[test]
fn une_ouverture_sans_mur_se_refuse_en_le_disant() {
    let mut e = avec_un_mur(Outil::Ouverture);
    assert!(e.ouverture_visee().is_err(), "rien n'est visé");
    viser(&mut e, 4, 65, 5);
    let m = e.ouverture_visee().unwrap_err();
    assert!(m.contains("pas de mur typé"), "{m}");
    assert!(e.demande_ouverture().is_none());
    assert!(e.message.contains("pas de mur typé"), "{}", e.message);

    // Sur le plan : de l'air n'est pas un mur, même pile sous le mur.
    viser(&mut e, 4, 65, 0);
    e.vise.sur_le_plan = true;
    assert!(e.demande_ouverture().is_none());

    // Une baie plus large que le mur moins ses jambages.
    e.vise.sur_le_plan = false;
    e.type_ouverture.gabarit = Gabarit::Ouverture(GabaritOuverture {
        genre: GenreOuverture::Fenetre,
        remplissage: None,
        relier: false,
        largeur: 10,
        hauteur: 1,
        allege: 1,
    });
    let m = e.ouverture_visee().unwrap_err();
    assert!(m.contains("12 case(s)"), "11 cases, il en faut 12 : {m}");
}

/// **Le clic droit retourne** la prochaine ouverture, et l'implantation le
/// porte — c'est la porte posée qui s'en souvient, pas son type.
#[test]
fn le_clic_droit_retourne_l_ouverture() {
    let mut e = avec_un_mur(Outil::Ouverture);
    e.type_ouverture.gabarit = porte_de(Some("oak_door"), 1);
    viser(&mut e, 4, 65, 0);
    e.retourner_ouverture();
    assert!(e.message.contains("autre côté"), "{}", e.message);
    let Ok((
        Implantation::Ouverture {
            retourne, miroir, ..
        },
        _,
    )) = e.ouverture_visee()
    else {
        panic!()
    };
    assert!(retourne && !miroir);
    e.retourner_ouverture();
    let Ok((Implantation::Ouverture { retourne, .. }, _)) = e.ouverture_visee() else {
        panic!()
    };
    assert!(!retourne, "un second clic la remet");
}

/// Une porte déjà posée ne CACHE pas son mur : viser la porte, c'est viser
/// le mur — sinon on ne pourrait pas percer une fenêtre à côté d'une porte
/// visée par la tranche.
#[test]
fn une_porte_posee_ne_cache_pas_son_mur() {
    let mut e = avec_un_mur(Outil::Ouverture);
    publier(
        &mut e,
        2,
        vec![
            un_type(1, "Briques", mur_de("bricks", 1, 4)),
            un_type(3, "Porte", porte_de(Some("oak_door"), 1)),
        ],
        vec![
            un_mur(2, 1, vec![[0, 0], [10, 0]]),
            Element {
                id: 4,
                type_id: 3,
                dim: Dimension::Overworld,
                monde: Height::MODERNE,
                implantation: Implantation::Ouverture {
                    hote: 2,
                    segment: 0,
                    debut: 4,
                    retourne: false,
                    miroir: false,
                },
            },
        ],
    );
    viser(&mut e, 4, 64, 0);
    assert_eq!(
        e.element_vise().map(|el| el.id),
        Some(4),
        "la porte est visée"
    );
    let (imp, _) = e.ouverture_visee().expect("son mur reste visable");
    assert!(matches!(imp, Implantation::Ouverture { hote: 2, .. }));

    // Et « prendre son type » sur la porte passe à l'outil Ouverture.
    e.choisir_outil(Outil::Mur);
    e.prendre_type_vise();
    assert_eq!(e.outil, Outil::Ouverture);
    assert_eq!(e.type_ouverture.id, Some(3));
}

/// **Les familles du pack** : une vitre se relie, un mur de pierre AUSSI
/// mais pas en `true` — il n'en est donc pas —, une porte a une charnière,
/// et un nom porte ses propriétés sans changer de famille.
#[test]
fn les_familles_se_lisent_dans_ce_que_le_pack_declare() {
    let f = familles();
    assert!(f.se_relie("minecraft:glass_pane"));
    assert!(f.se_relie("minecraft:glass_pane|east=true,north=false"));
    assert!(
        !f.se_relie("minecraft:cobblestone_wall"),
        "low/tall, pas true"
    );
    assert_eq!(f.est_une_porte("minecraft:oak_door"), Some(true));
    assert_eq!(f.est_une_porte("minecraft:stone"), Some(false));
    assert_eq!(f.peut_se_relier("minecraft:stone"), Some(false));
    // Sans pack, on ne sait pas — et on ne prétend pas savoir.
    let rien = Familles::default();
    assert_eq!(rien.est_une_porte("minecraft:stone"), None);
    assert_eq!(rien.peut_se_relier("minecraft:stone"), None);
}

/// **Le pack décide du raccord** : changer le bloc d'une fenêtre coche
/// « relier » pour une vitre et le décoche pour un bloc de verre.
#[test]
fn le_raccord_d_une_vitre_suit_le_pack() {
    let mut e = avec_un_mur(Outil::Ouverture);
    e.familles = familles();
    e.choisir_modele(Categorie::Ouverture, 2);
    let relier = |e: &Etat| match &e.type_ouverture.gabarit {
        Gabarit::Ouverture(g) => g.relier,
        _ => unreachable!(),
    };
    if let Gabarit::Ouverture(g) = &mut e.type_ouverture.gabarit {
        g.remplissage = Some("minecraft:stone".into());
    }
    e.bloc_d_ouverture_change();
    assert!(!relier(&e), "la pierre ne se relie pas");
    if let Gabarit::Ouverture(g) = &mut e.type_ouverture.gabarit {
        g.remplissage = Some("glass_pane".into());
    }
    e.bloc_d_ouverture_change();
    assert!(relier(&e), "une vitre tapée sans namespace se relie");
}

/// **Ce que le pack interdit ne part pas** : une porte en pierre écrirait une
/// charnière à un bloc qui n'en a pas, une pierre « reliée » des connexions
/// qu'elle n'a pas. La fiche le dit, le clic le refuse, rien n'est envoyé.
#[test]
fn le_pack_refuse_une_porte_qui_n_en_est_pas_une() {
    let mut e = avec_un_mur(Outil::Ouverture);
    e.familles = familles();
    viser(&mut e, 4, 65, 0);
    e.type_ouverture.gabarit = porte_de(Some("stone"), 1);
    let a = e
        .avertissement_ouverture()
        .expect("la pierre n'est pas une porte");
    assert!(a.contains("n'est pas une porte"), "{a}");
    assert!(e.demande_ouverture().is_none());
    assert_eq!(e.message, a);

    e.type_ouverture.gabarit = Gabarit::Ouverture(GabaritOuverture {
        genre: GenreOuverture::Fenetre,
        remplissage: Some("stone".into()),
        relier: true,
        largeur: 1,
        hauteur: 1,
        allege: 1,
    });
    let a = e
        .avertissement_ouverture()
        .expect("la pierre ne se relie pas");
    assert!(a.contains("ne se relie pas"), "{a}");
    assert!(e.demande_ouverture().is_none());

    // Une vraie porte passe ; un passage n'a rien à vérifier.
    e.type_ouverture.gabarit = porte_de(Some("oak_door"), 1);
    assert_eq!(e.avertissement_ouverture(), None);
    assert!(e.demande_ouverture().is_some(), "{}", e.message);
    e.type_ouverture.gabarit = porte_de(None, 2);
    assert_eq!(e.avertissement_ouverture(), None);
}

/// **Décocher le bloc fait un passage** ; le recocher rend le bloc d'avant.
#[test]
fn le_bloc_d_une_ouverture_decoche_fait_un_passage() {
    let mut e = en_main(Outil::Ouverture);
    let bloc = |e: &Etat| match &e.type_ouverture.gabarit {
        Gabarit::Ouverture(g) => g.remplissage.clone(),
        _ => unreachable!(),
    };
    let avant = bloc(&e);
    assert!(avant.is_some(), "le premier modèle est une porte de chêne");
    e.type_ouverture.basculer_cadre(false);
    assert_eq!(bloc(&e), None);
    e.type_ouverture.basculer_cadre(true);
    assert_eq!(bloc(&e), avant);
}

/// **Le type d'ouverture en main suit le document**, comme celui du mur : le
/// modèle posé une première fois y trouve son numéro, puis prend les valeurs
/// du document quand elles changent sous lui (un Ctrl+Z, une mise à jour).
#[test]
fn le_type_d_ouverture_suit_le_document() {
    let mut e = avec_un_mur(Outil::Ouverture);
    assert_eq!(e.type_ouverture.id, None);
    let modele = TypeEnMain::modele(Categorie::Ouverture, 0);
    publier(
        &mut e,
        2,
        vec![
            un_type(1, "Briques", mur_de("bricks", 1, 4)),
            un_type(3, &modele.nom, modele.gabarit.clone()),
        ],
        vec![un_mur(2, 1, vec![[0, 0], [10, 0]])],
    );
    assert_eq!(e.type_ouverture.id, Some(3), "le premier posé est retrouvé");
    assert_eq!(e.etat_du_type(Categorie::Ouverture), EtatDuType::AJour);

    // Le document change sous lui : une porte double. Les champs suivent.
    publier(
        &mut e,
        3,
        vec![
            un_type(1, "Briques", mur_de("bricks", 1, 4)),
            un_type(3, &modele.nom, porte_de(Some("oak_door"), 2)),
        ],
        vec![un_mur(2, 1, vec![[0, 0], [10, 0]])],
    );
    let Gabarit::Ouverture(g) = &e.type_ouverture.gabarit else {
        panic!()
    };
    assert_eq!(g.largeur, 2, "les champs suivent le document");
}

// ── les toits ───────────────────────────────────────────────────────────────

use tf_app::scene::filaire_toit;
use tf_ops::elements::{FormeToit, GabaritToit, Orientation};

/// L'implantation d'un toit envoyé.
fn toit_du_trace(c: &Commande) -> (Vec<[i32; 2]>, i32, Orientation) {
    match c {
        Commande::Element(ActionElement::Tracer {
            implantation:
                Implantation::Toit {
                    points,
                    base,
                    orientation,
                },
            ..
        }) => (points.clone(), *base, *orientation),
        _ => panic!("pas un toit : {c:?}"),
    }
}

fn toit_de(forme: FormeToit, couverture: &str, debord: u32) -> Gabarit {
    Gabarit::Toit(GabaritToit {
        forme,
        couverture: couverture.into(),
        faitage: "minecraft:oak_slab".into(),
        pignons: None,
        debord,
        formes: None,
    })
}

/// **Un toit se trace comme une dalle** et pose ses marches du contour SUR
/// le plan — sur le haut des murs ; son débord descend en dessous. Ce qui est
/// vérifié est ce que le monde RECEVRA, par le rendu du moteur.
#[test]
fn un_toit_pose_ses_marches_sur_le_plan_et_son_debord_en_dessous() {
    let mut e = en_main(Outil::Toit);
    assert!(e.plan.actif, "le toit est un outil de tracé");
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Rectangle));
    assert!(cliquer(&mut e, 0, 0).is_none());
    let c = cliquer(&mut e, 9, 5).expect("le second coin pose le toit");
    let (points, base, o) = toit_du_trace(&c);
    assert_eq!(points, vec![[0, 0], [9, 0], [9, 5], [0, 5]]);
    assert_eq!(base, 64);
    assert_eq!(o, Orientation::Sud, "le long côté porte le faîtage");
    // Le premier modèle : deux pans d'épicéa, un bloc de débord.
    let (bornes, r) = rendu_du_trace(&e, &c);
    assert_eq!(
        bornes.min.y, 63,
        "le débord descend d'une marche sous le plan"
    );
    assert_eq!((bornes.min.x, bornes.max.x), (-1, 10));
    assert_eq!(
        r.bloc(BlockPos::new(4, 64, 0)),
        Some("minecraft:spruce_stairs|facing=south,half=bottom,shape=straight,waterlogged=false"),
        "la marche du contour est sur le plan, tournée vers le haut du toit"
    );
}

/// **Le faîtage court dans la longueur** : une emprise plus profonde que
/// large tourne ses pans vers l'est et l'ouest — sauf si la fiche a choisi.
#[test]
fn le_sens_d_un_toit_suit_l_emprise_sauf_choix() {
    let mut e = en_main(Outil::Toit);
    e.mode_de_trace = ModeDeTrace::Rectangle;
    cliquer(&mut e, 0, 0);
    let c = cliquer(&mut e, 3, 9).unwrap();
    assert_eq!(toit_du_trace(&c).2, Orientation::Est);
    e.pose_toit = Some(Orientation::Nord);
    cliquer(&mut e, 0, 0);
    let c = cliquer(&mut e, 3, 9).unwrap();
    assert_eq!(toit_du_trace(&c).2, Orientation::Nord, "le choix l'emporte");
    // Par points aussi : l'emprise se mesure sur ses sommets.
    e.pose_toit = None;
    e.mode_de_trace = ModeDeTrace::Polyligne;
    for [x, z] in [[0, 0], [12, 0], [12, 4]] {
        cliquer(&mut e, x, z);
    }
    let c = e.finir_trace(true).unwrap();
    assert_eq!(toit_du_trace(&c).2, Orientation::Sud);
}

/// **Des escaliers qui n'en sont pas ne partent pas** : leurs marches
/// recevraient `facing`, `half` et `shape`, un état qui n'existe pas. Un
/// escalier Minefield qui ne connaît qu'`outer` n'en est pas un non plus. La
/// fiche le dit, le tracé le refuse et garde son premier coin.
#[test]
fn le_pack_refuse_des_escaliers_qui_n_en_sont_pas() {
    let mut e = en_main(Outil::Toit);
    e.familles = familles();
    e.mode_de_trace = ModeDeTrace::Rectangle;
    for (couverture, refuse) in [
        ("stone", true),
        ("minefield:vieil_escalier", true),
        ("Oak_Stairs", false),
    ] {
        e.type_toit.gabarit = toit_de(FormeToit::Croupe, couverture, 0);
        let a = e.avertissement_toit();
        assert_eq!(a.is_some(), refuse, "{couverture} : {a:?}");
        cliquer(&mut e, 0, 0);
        let c = cliquer(&mut e, 5, 5);
        assert_eq!(c.is_none(), refuse, "{couverture}");
        if let Some(a) = a {
            assert!(a.contains("n'est pas un escalier"), "{a}");
            assert_eq!(e.message, a);
            assert_eq!(e.polyligne.points, vec![[0, 0]], "le premier coin reste");
            e.polyligne.points.clear();
        }
    }
    // Sans pack, on ne sait pas : rien n'est refusé.
    e.familles = Familles::default();
    e.type_toit.gabarit = toit_de(FormeToit::Croupe, "stone", 0);
    assert_eq!(e.avertissement_toit(), None);
}

#[test]
fn les_escaliers_se_lisent_dans_ce_que_le_pack_declare() {
    let f = familles();
    assert_eq!(f.est_un_escalier("minecraft:oak_stairs"), Some(true));
    assert_eq!(
        f.est_un_escalier("oak_stairs|facing=east,shape=straight"),
        Some(true)
    );
    assert_eq!(f.est_un_escalier("minefield:vieil_escalier"), Some(false));
    assert_eq!(f.est_un_escalier("minecraft:oak_door"), Some(false));
    assert_eq!(
        Familles::default().est_un_escalier("minecraft:oak_stairs"),
        None
    );
}

/// **Le type de toit suit le document**, comme les autres : le modèle posé
/// une première fois y trouve son numéro, puis suit ce qui change sous lui.
#[test]
fn le_type_de_toit_suit_le_document() {
    let mut e = en_main(Outil::Toit);
    let modele = TypeEnMain::modele(Categorie::Toit, 0);
    publier(
        &mut e,
        1,
        vec![un_type(3, &modele.nom, modele.gabarit.clone())],
        vec![],
    );
    assert_eq!(e.type_toit.id, Some(3), "le premier posé est retrouvé");
    assert_eq!(e.etat_du_type(Categorie::Toit), EtatDuType::AJour);
    publier(
        &mut e,
        2,
        vec![un_type(
            3,
            &modele.nom,
            toit_de(FormeToit::Appentis, "oak_stairs", 2),
        )],
        vec![],
    );
    let Gabarit::Toit(g) = &e.type_toit.gabarit else {
        panic!()
    };
    assert_eq!((g.forme, g.debord), (FormeToit::Appentis, 2));
}

/// **Un autre monde oublie les numéros de TOUS les types en main** — mur,
/// dalle, ouverture et toit. (Première écriture : seuls le mur et la dalle
/// étaient oubliés, et une ouverture désignait dans le nouveau monde le type
/// n° 3 de l'ancien.)
#[test]
fn changer_de_monde_oublie_tous_les_types_en_main() {
    let mut e = en_main(Outil::Toit);
    let types: Vec<TypeElement> = Categorie::TOUTES
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let m = TypeEnMain::modele(c, 0);
            un_type(i as u64 + 1, &m.nom, m.gabarit)
        })
        .collect();
    publier(&mut e, 1, types, vec![]);
    for c in Categorie::TOUTES {
        assert!(e.type_en_main(c).id.is_some(), "{} retrouvé", c.nom());
    }
    e.recadrer([0.0; 3], [8.0; 3], 1.0);
    for c in Categorie::TOUTES {
        assert_eq!(e.type_en_main(c).id, None, "{} oublié", c.nom());
    }
}

/// Décocher les pignons garde leur bloc ; les recocher le rend.
#[test]
fn les_pignons_decoches_gardent_leur_bloc() {
    let mut e = en_main(Outil::Toit);
    let pignons = |e: &Etat| match &e.type_toit.gabarit {
        Gabarit::Toit(g) => g.pignons.clone(),
        _ => unreachable!(),
    };
    assert!(pignons(&e).is_some(), "le premier modèle a des pignons");
    if let Gabarit::Toit(g) = &mut e.type_toit.gabarit {
        g.pignons = Some("minecraft:bricks".into());
    }
    e.type_toit.basculer_cadre(false);
    assert_eq!(pignons(&e), None);
    e.type_toit.basculer_cadre(true);
    assert_eq!(pignons(&e).as_deref(), Some("minecraft:bricks"));
    // Un modèle SANS pignons : les cocher donne le bloc par défaut d'un
    // PIGNON — des planches —, pas celui d'un cadre de mur (une bûche).
    e.choisir_modele(Categorie::Toit, 1);
    assert_eq!(pignons(&e), None);
    e.type_toit.basculer_cadre(true);
    assert_eq!(pignons(&e).as_deref(), Some("minecraft:oak_planks"));
}

// ── le filaire du toit ──────────────────────────────────────────────────────

fn segment_present(v: &[([f32; 3], [f32; 3])], a: [f32; 3], b: [f32; 3]) -> bool {
    v.iter()
        .any(|&(p, q)| (p == a && q == b) || (p == b && q == a))
}

/// Les segments d'un calque de lignes.
fn segments_de(l: &tf_render::Lignes) -> Vec<([f32; 3], [f32; 3])> {
    l.sommets
        .chunks(2)
        .map(|s| (s[0].position, s[1].position))
        .collect()
}

/// **Le toit se voit DEBOUT pendant qu'on le trace** : au second coin visé,
/// la vue montre son faîtage à la hauteur où il montera — ce que la scène
/// dessine est la fonction testée ci-dessous, branchée.
#[test]
fn le_filaire_du_toit_se_montre_pendant_le_trace() {
    let mut e = en_main(Outil::Toit);
    e.mode_de_trace = ModeDeTrace::Rectangle;
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([9, 5]);
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    // Deux pans d'épicéa, un bloc de débord : égouts à 63, faîtage à 67.
    assert!(
        segment_present(&v, [-1.0, 67.0, 3.0], [11.0, 67.0, 3.0]),
        "{v:?}"
    );
    // Une dalle tracée de même ne monte rien au-dessus du plan.
    let mut e = en_main(Outil::Dalle);
    e.mode_de_trace = ModeDeTrace::Rectangle;
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([9, 5]);
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    assert!(v.iter().all(|&(p, q)| p[1] < 65.0 && q[1] < 65.0));
}

/// **Un mur en arc se voit OUVERT** : ses marches au pied et au sommet,
/// mais pas sa corde — le mur ne la posera pas.
#[test]
fn un_mur_en_arc_se_voit_sans_sa_corde() {
    let mut e = en_main(Outil::Mur);
    e.choisir_mode_de_trace(ModeDeTrace::Arc);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([0, 8]);
    let f = tf_ops::figure::arc([0, 0], 8, 2, 180).unwrap();
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    let h = 64.0 + e.type_mur.hauteur().expect("un mur a sa hauteur") as f32;
    let y = 64.0_f32 + 0.03;
    let p = |q: [i32; 2], y: f32| [q[0] as f32 + 0.5, y, q[1] as f32 + 0.5];
    for w in f.windows(2) {
        assert!(segment_present(&v, p(w[0], y), p(w[1], y)), "pied {w:?}");
        assert!(segment_present(&v, p(w[0], h), p(w[1], h)), "sommet {w:?}");
    }
    let (premier, dernier) = (f[0], f[f.len() - 1]);
    for y in [y, h] {
        assert!(
            !segment_present(&v, p(dernier, y), p(premier, y)),
            "corde à {y} : {v:?}"
        );
    }
    // La même figure fermée l'aurait : c'est bien le mode qui la retire.
    let mut e = en_main(Outil::Dalle);
    e.choisir_mode_de_trace(ModeDeTrace::Arc);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([0, 8]);
    let s = tf_ops::figure::secteur([0, 0], 8, 2, 180).unwrap();
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    assert!(segment_present(&v, p(s[s.len() - 1], y), p(s[0], y)));
}

/// **Un mur en cercle se voit debout** : son anneau au pied ET au sommet,
/// sans montant à chaque marche — des dizaines de sommets feraient une
/// forêt. Un toit tracé en cercle ne montre pas le filaire d'un rectangle.
#[test]
fn un_mur_en_cercle_se_voit_en_deux_anneaux() {
    let mut e = en_main(Outil::Mur);
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([6, 0]);
    let f = tf_ops::figure::cercle([0, 0], 6).unwrap();
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    let h = 64.0 + e.type_mur.hauteur().expect("un mur a sa hauteur") as f32;
    let y = 64.0_f32 + 0.03;
    for i in 0..f.len() {
        let (a, b) = (f[i], f[(i + 1) % f.len()]);
        let p = |q: [i32; 2], y: f32| [q[0] as f32 + 0.5, y, q[1] as f32 + 0.5];
        assert!(segment_present(&v, p(a, y), p(b, y)), "pied {a:?}");
        assert!(segment_present(&v, p(a, h), p(b, h)), "sommet {a:?}");
    }
    let montants = v
        .iter()
        .filter(|(p, q)| p[0] == q[0] && p[2] == q[2] && p[1] != q[1])
        .count();
    assert_eq!(montants, 0, "{v:?}");

    let mut e = en_main(Outil::Toit);
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([6, 0]);
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    assert!(v.iter().all(|&(p, q)| p[1] < 65.0 && q[1] < 65.0), "{v:?}");
}

/// **L'aperçu d'une figure EST la figure** — fermée, d'un trait d'élastique —,
/// plus ce qui explique les deux clics : le rayon d'un cercle, d'un polygone
/// ou d'un secteur, du centre à la souris ; la boîte d'une ellipse, pâle ; et
/// la case visée, en ambre. Une ellipse aplatie est un segment, tracé une
/// fois et sans boîte ; un point ne trace rien que sa case.
#[test]
fn l_apercu_d_une_figure_de_dalle_est_la_figure() {
    use tf_ops::figure;
    let c = centre_plat;
    let cas: [(ModeDeTrace, [i32; 2], Vec<TraitPlat>); 6] = [
        (ModeDeTrace::Arc, [-5, -5], {
            let mut v = tour_plat(&figure::secteur([0, 0], 7, 5, 180).unwrap(), ELASTIQUE_PLAT);
            v.push(trait_plat(c([0, 0]), c([-5, -5]), ELASTIQUE_PLAT));
            v
        }),
        (ModeDeTrace::Cercle, [4, 3], {
            let mut v = tour_plat(&figure::cercle([0, 0], 5).unwrap(), ELASTIQUE_PLAT);
            v.push(trait_plat(c([0, 0]), c([4, 3]), ELASTIQUE_PLAT));
            v
        }),
        (ModeDeTrace::Polygone, [0, -6], {
            let p = figure::polygone([0, 0], 6, 8, figure::pas_le_plus_proche(8, 0, -6));
            let mut v = tour_plat(&p.unwrap(), ELASTIQUE_PLAT);
            v.push(trait_plat(c([0, 0]), c([0, -6]), ELASTIQUE_PLAT));
            v
        }),
        (ModeDeTrace::Ellipse, [9, 5], {
            let mut v = tour_plat(&figure::ellipse([0, 0], [9, 5]).unwrap(), ELASTIQUE_PLAT);
            v.extend(tour_plat(&[[0, 0], [9, 0], [9, 5], [0, 5]], PALE_PLAT));
            v
        }),
        (
            ModeDeTrace::Ellipse,
            [9, 0],
            vec![trait_plat(c([0, 0]), c([9, 0]), ELASTIQUE_PLAT)],
        ),
        (ModeDeTrace::Ellipse, [0, 0], Vec::new()),
    ];
    for (m, souris, mut attendu) in cas {
        let mut e = en_main(Outil::Dalle);
        e.choisir_mode_de_trace(m);
        cliquer(&mut e, 0, 0);
        e.vise.au_niveau = Some(souris);
        attendu.extend(carre_plat(souris));
        attendu.sort_unstable();
        assert_eq!(
            traits_plats(&tf_app::scene::geste_en_cours(&e)),
            attendu,
            "{m:?} vers {souris:?}"
        );
    }
}

/// **L'aperçu d'une polyligne de dalle** : ses côtés en ambre, l'élastique
/// jusqu'à la case visée — s'il y a une distance à couvrir —, la fermeture
/// légère dès trois points, et le carré de la case que le prochain clic
/// prendrait. Trait pour trait : rien de plus, rien de moins.
#[test]
fn l_apercu_d_une_polyligne_de_dalle_montre_la_case_visee() {
    let c = centre_plat;
    // Les points cliqués, la case visée, et les traits en plus du carré.
    type Cas = (&'static [[i32; 2]], [i32; 2], Vec<TraitPlat>);
    let cas: [Cas; 3] = [
        (
            &[[0, 0], [5, 0]],
            [5, 4],
            vec![
                trait_plat(c([0, 0]), c([5, 0]), AMBRE_PLAT),
                trait_plat(c([5, 0]), c([5, 4]), ELASTIQUE_PLAT),
            ],
        ),
        // Sur le dernier point, pas d'élastique : il n'y a rien à couvrir.
        (
            &[[0, 0], [5, 0]],
            [5, 0],
            vec![trait_plat(c([0, 0]), c([5, 0]), AMBRE_PLAT)],
        ),
        (
            &[[0, 0], [5, 0], [5, 4]],
            [0, 4],
            vec![
                trait_plat(c([0, 0]), c([5, 0]), AMBRE_PLAT),
                trait_plat(c([5, 0]), c([5, 4]), AMBRE_PLAT),
                trait_plat(c([5, 4]), c([0, 4]), ELASTIQUE_PLAT),
                trait_plat(c([5, 4]), c([0, 0]), ELASTIQUE_PLAT),
            ],
        ),
    ];
    for (points, souris, mut attendu) in cas {
        let mut e = en_main(Outil::Dalle);
        for p in points {
            cliquer(&mut e, p[0], p[1]);
        }
        assert_eq!(e.polyligne.points, points, "{}", e.message);
        e.vise.au_niveau = Some(souris);
        attendu.extend(carre_plat(souris));
        attendu.sort_unstable();
        assert_eq!(
            traits_plats(&tf_app::scene::geste_en_cours(&e)),
            attendu,
            "{points:?} vers {souris:?}"
        );
    }
}

/// Un trait d'aperçu à plat, comparable au bit près quel que soit son sens :
/// ses deux bouts triés, et sa couleur.
type TraitPlat = ([u32; 3], [u32; 3], u32);

/// La hauteur des traits d'un tracé sur le niveau 64 : un cheveu au-dessus.
const Y_PLAT: f32 = 64.0 + 0.03;
/// Les trois couleurs d'un tracé : ce qui est posé, ce qui suit la souris,
/// et la boîte d'une ellipse.
const AMBRE_PLAT: u32 = 0xff40_c4ff;
const ELASTIQUE_PLAT: u32 = 0xaa8c_dcff;
const PALE_PLAT: u32 = 0x508c_dcff;

/// Les couleurs sont celles de la scène, écrites en clair ici : un test qui
/// les recalculerait par `rgba` ne verrait pas qu'on les a changées.
#[test]
fn les_couleurs_du_trace_sont_celles_de_la_scene() {
    assert_eq!(AMBRE_PLAT, tf_render::rgba(255, 196, 64, 255));
    assert_eq!(ELASTIQUE_PLAT, tf_render::rgba(255, 220, 140, 170));
    assert_eq!(PALE_PLAT, tf_render::rgba(255, 220, 140, 80));
}

fn trait_plat(a: [f32; 3], b: [f32; 3], k: u32) -> TraitPlat {
    let (a, b) = (a.map(f32::to_bits), b.map(f32::to_bits));
    (a.min(b), a.max(b), k)
}

/// Le centre de la case `q`, là où le tracé la prend.
fn centre_plat(q: [i32; 2]) -> [f32; 3] {
    [q[0] as f32 + 0.5, Y_PLAT, q[1] as f32 + 0.5]
}

/// Le tour fermé de `coins`, d'une couleur.
fn tour_plat(coins: &[[i32; 2]], k: u32) -> Vec<TraitPlat> {
    let n = coins.len();
    (0..n)
        .map(|i| trait_plat(centre_plat(coins[i]), centre_plat(coins[(i + 1) % n]), k))
        .collect()
}

/// Le carré ambre de la case `q`, à plat.
fn carre_plat(q: [i32; 2]) -> Vec<TraitPlat> {
    let (x, z, y) = (q[0] as f32, q[1] as f32, Y_PLAT);
    let k = [
        [x, y, z],
        [x + 1.0, y, z],
        [x + 1.0, y, z + 1.0],
        [x, y, z + 1.0],
    ];
    (0..4)
        .map(|i| trait_plat(k[i], k[(i + 1) % 4], AMBRE_PLAT))
        .collect()
}

/// Les traits d'un calque, triés — chacun d'UNE couleur.
fn traits_plats(l: &tf_render::Lignes) -> Vec<TraitPlat> {
    let mut v: Vec<TraitPlat> = l
        .sommets
        .chunks(2)
        .map(|s| {
            assert_eq!(s[0].couleur, s[1].couleur, "un segment a UNE couleur");
            trait_plat(s[0].position, s[1].position, s[0].couleur)
        })
        .collect();
    v.sort_unstable();
    v
}

/// **L'emprise d'un toit est fermée, comme une dalle** : sa fermeture se
/// montre pendant le tracé. Un mur, lui, reste ouvert tant qu'on ne le ferme
/// pas.
#[test]
fn l_emprise_d_un_toit_se_montre_fermee() {
    for (outil, ferme) in [
        (Outil::Toit, true),
        (Outil::Dalle, true),
        (Outil::Mur, false),
    ] {
        let mut e = en_main(outil);
        for [x, z] in [[0, 0], [8, 0], [8, 6]] {
            cliquer(&mut e, x, z);
        }
        e.vise.au_niveau = Some([0, 6]);
        let v = segments_de(&tf_app::scene::geste_en_cours(&e));
        let y = 64.0_f32 + 0.03;
        assert_eq!(
            segment_present(&v, [8.5, y, 6.5], [0.5, y, 0.5]),
            ferme,
            "{}",
            outil.nom()
        );
    }
}

/// **Le bord HAUT d'un appentis est à l'opposé de celui qu'il regarde**, sur
/// les quatre orientations : un seul trait court au sommet, et il est du bon
/// côté.
#[test]
fn le_bord_haut_d_un_appentis_est_a_l_oppose_de_son_bas() {
    // (orientation, hauteur du bord haut, axe qui le porte, sa coordonnée)
    let cotes = [
        (Orientation::Sud, 74.0, 2, 0.0),
        (Orientation::Nord, 74.0, 2, 4.0),
        (Orientation::Est, 76.0, 0, 0.0),
        (Orientation::Ouest, 76.0, 0, 6.0),
    ];
    for (o, haut, axe, valeur) in cotes {
        let v = filaire_toit([0, 0], [5, 3], FormeToit::Appentis, o, 0, 70, 1.0);
        let au_sommet: Vec<_> = v
            .iter()
            .filter(|&&(p, q)| p[1] == haut && q[1] == haut)
            .collect();
        assert_eq!(au_sommet.len(), 1, "{o:?} : {v:?}");
        let (p, q) = *au_sommet[0];
        assert!(p[axe] == valeur && q[axe] == valeur, "{o:?} : {p:?} {q:?}");
    }
}

#[test]
fn le_filaire_dit_le_faitage_les_aretiers_et_le_bord_haut() {
    // En formes, le pan monte de la moitié de sa pente par bloc : à une
    // pente de 1, l'égout descend d'un demi-bloc par bloc de débord, et le
    // faîtage d'un deux-pans de 12 × 8 (débord compris) monte de 2 au-dessus.
    let w = filaire_toit(
        [0, 0],
        [9, 5],
        FormeToit::DeuxPans,
        Orientation::Sud,
        1,
        70,
        0.5,
    );
    assert!(
        segment_present(&w, [-1.0, 71.5, 3.0], [11.0, 71.5, 3.0]),
        "le faîtage à mi-pente : {w:?}"
    );
    assert!(
        segment_present(&w, [-1.0, 69.5, -1.0], [11.0, 69.5, -1.0]),
        "l'égout un demi-bloc sous le plan : {w:?}"
    );
    // 10 × 6 à deux pans : faîtage est-ouest, à mi-profondeur, trois blocs
    // au-dessus du plan.
    let v = filaire_toit(
        [0, 0],
        [9, 5],
        FormeToit::DeuxPans,
        Orientation::Sud,
        0,
        70,
        1.0,
    );
    assert!(segment_present(&v, [0.0, 73.0, 3.0], [10.0, 73.0, 3.0]));
    assert!(
        segment_present(&v, [0.0, 70.0, 0.0], [0.0, 73.0, 3.0]),
        "pignon"
    );
    let v = filaire_toit(
        [0, 0],
        [9, 5],
        FormeToit::DeuxPans,
        Orientation::Ouest,
        0,
        70,
        1.0,
    );
    assert!(
        segment_present(&v, [5.0, 75.0, 0.0], [5.0, 75.0, 6.0]),
        "nord-sud"
    );
    // À croupe : un faîtage raccourci des deux croupes, quatre arêtiers.
    let v = filaire_toit(
        [9, 5],
        [0, 0],
        FormeToit::Croupe,
        Orientation::Sud,
        0,
        70,
        1.0,
    );
    assert!(segment_present(&v, [3.0, 73.0, 3.0], [7.0, 73.0, 3.0]));
    assert!(segment_present(&v, [0.0, 70.0, 0.0], [3.0, 73.0, 3.0]));
    assert!(segment_present(&v, [10.0, 70.0, 6.0], [7.0, 73.0, 3.0]));
    // Un carré à croupe est une pointe : pas de faîtage.
    let v = filaire_toit(
        [0, 0],
        [3, 3],
        FormeToit::Croupe,
        Orientation::Sud,
        0,
        70,
        1.0,
    );
    assert_eq!(v.len(), 4 + 4, "les égouts et quatre arêtiers");
    assert!(v[4..].iter().all(|&(_, q)| q == [2.0, 72.0, 2.0]));
    // Un appentis regarde le sud : son bord haut est au nord.
    let v = filaire_toit(
        [0, 0],
        [5, 3],
        FormeToit::Appentis,
        Orientation::Sud,
        0,
        70,
        1.0,
    );
    assert!(segment_present(&v, [0.0, 74.0, 0.0], [6.0, 74.0, 0.0]));
    // Le débord élargit les égouts et les abaisse.
    let v = filaire_toit(
        [0, 0],
        [5, 3],
        FormeToit::Appentis,
        Orientation::Sud,
        1,
        70,
        1.0,
    );
    assert!(segment_present(&v, [-1.0, 69.0, -1.0], [7.0, 69.0, -1.0]));
}

/// **Le filaire monte à la hauteur du toit qu'il annonce** — par le rendu du
/// MOTEUR, sur les trois formes, les deux parités et avec du débord : la
/// marche la plus haute (ou la dalle de faîtage, une demi-case) arrive au
/// ras du plus haut trait. Deux moitiés justes chacune ne disent rien de
/// leur jonction.
#[test]
fn le_filaire_monte_a_la_hauteur_du_rendu() {
    for forme in FormeToit::TOUTES {
        for o in [Orientation::Sud, Orientation::Est] {
            for (b, debord) in [([9, 5], 0), ([8, 4], 0), ([6, 11], 1), ([7, 7], 2)] {
                let v = filaire_toit([0, 0], b, forme, o, debord, 70, 1.0);
                let haut = v
                    .iter()
                    .flat_map(|&(p, q)| [p[1], q[1]])
                    .fold(f32::MIN, f32::max);
                let t = TypeElement {
                    id: 1,
                    nom: "t".into(),
                    gabarit: toit_de(forme, "oak_stairs", debord).normaliser().unwrap(),
                };
                let el = Element {
                    id: 2,
                    type_id: 1,
                    dim: Dimension::Overworld,
                    monde: Height::MODERNE,
                    implantation: Implantation::Toit {
                        points: tf_app::gestes::rectangle([0, 0], b),
                        base: 70,
                        orientation: o,
                    },
                };
                let r = elements::rendre(&t, &el).unwrap();
                let max = r.tout().bornes().unwrap().max.y as f32;
                // Le dessus de la pièce la plus haute : une marche monte d'une
                // case entière, une dalle de faîtage d'une demie.
                let dessus = if r.couches.iter().any(|(cle, e)| {
                    cle == "minecraft:oak_slab" && e.bornes().unwrap().max.y as f32 == max
                }) {
                    max + 0.5
                } else {
                    max + 1.0
                };
                assert_eq!(haut, dessus, "{} {o:?} {b:?} débord {debord}", forme.nom());
            }
        }
    }
}

// ── le mètre ────────────────────────────────────────────────────────────────

fn metre() -> Etat {
    let mut e = etat();
    e.agir(Action::Outil(Outil::Metre));
    assert_eq!(e.outil, Outil::Metre);
    e
}

/// **Premier clic : un point. Second : la mesure se FIGE. Troisième : on
/// recommence** depuis la case visée — le mètre de SketchUp, sans menu.
#[test]
fn le_metre_pose_fige_puis_recommence() {
    let mut e = metre();
    viser(&mut e, 3, 64, 3);
    e.cliquer_metre();
    let m = e.metre.expect("un premier point");
    assert_eq!(
        (m.a, m.b, m.fige),
        (BlockPos::new(3, 64, 3), BlockPos::new(3, 64, 3), false)
    );

    viser(&mut e, 9, 64, 3);
    e.cliquer_metre();
    let m = e.metre.expect("une mesure");
    assert_eq!(
        (m.a, m.b, m.fige),
        (BlockPos::new(3, 64, 3), BlockPos::new(9, 64, 3), true)
    );
    assert!(e.message.contains("7 blocs est-ouest"), "{}", e.message);

    viser(&mut e, 0, 70, 0);
    e.cliquer_metre();
    let m = e.metre.expect("une mesure neuve");
    assert_eq!(
        (m.a, m.b, m.fige),
        (BlockPos::new(0, 70, 0), BlockPos::new(0, 70, 0), false)
    );
}

/// **Le ciel ne se mesure pas** : un clic dans le vide ne pose rien, ne fige
/// rien, et le dit.
#[test]
fn le_metre_ne_mesure_pas_le_ciel() {
    let mut e = metre();
    e.vise.case = None;
    e.cliquer_metre();
    assert!(e.metre.is_none());
    assert!(e.message.contains("rien sous le curseur"), "{}", e.message);

    viser(&mut e, 1, 2, 3);
    e.cliquer_metre();
    e.vise.case = None;
    e.cliquer_metre();
    let m = e.metre.expect("la mesure en cours reste");
    assert!(!m.fige, "un clic dans le ciel ne fige pas la mesure");
}

/// Le clic droit efface la mesure, figée ou non.
#[test]
fn le_clic_droit_du_metre_efface() {
    let mut e = metre();
    viser(&mut e, 1, 2, 3);
    e.cliquer_metre();
    viser(&mut e, 4, 2, 3);
    e.cliquer_metre();
    e.effacer_metre();
    assert!(e.metre.is_none());
    assert_eq!(e.message, "mesure effacée");
}

/// **Échap efface la mesure — APRÈS le geste en cours.** Un tracé commencé
/// s'abandonne d'abord, la mesure ensuite ; et sur rien, Échap dit où l'on
/// ferme, comme avant.
#[test]
fn echap_efface_la_mesure_apres_le_geste_en_cours() {
    let mut e = en_main(Outil::Mur);
    e.metre = Some(tf_app::gestes::Mesure {
        a: BlockPos::new(0, 64, 0),
        b: BlockPos::new(5, 64, 0),
        fige: true,
    });
    cliquer(&mut e, 0, 0);
    assert!(!e.polyligne.points.is_empty());
    e.agir(Action::Abandonner);
    assert!(e.polyligne.points.is_empty());
    assert!(e.metre.is_some(), "le tracé part d'abord");
    e.agir(Action::Abandonner);
    assert!(e.metre.is_none());
    assert_eq!(e.message, "mesure effacée");
    e.agir(Action::Abandonner);
    assert!(e.message.starts_with("rien à abandonner"), "{}", e.message);
}

/// **Changer d'outil garde une mesure FIGÉE** — on mesure, puis on construit
/// à cette distance — et lâche celle qui suivait encore la souris.
#[test]
fn changer_d_outil_garde_la_mesure_figee_seulement() {
    let mut e = metre();
    viser(&mut e, 1, 2, 3);
    e.cliquer_metre();
    e.agir(Action::Outil(Outil::Poser));
    assert!(e.metre.is_none(), "une mesure qui suit n'a plus de souris");

    let mut e = metre();
    viser(&mut e, 1, 2, 3);
    e.cliquer_metre();
    viser(&mut e, 1, 9, 3);
    e.cliquer_metre();
    e.agir(Action::Outil(Outil::Poser));
    let m = e.metre.expect("la mesure figée reste");
    assert_eq!(m.b, BlockPos::new(1, 9, 3));
    // Reprendre le mètre ne la touche pas non plus.
    e.agir(Action::Outil(Outil::Metre));
    assert_eq!(e.metre, Some(m));
}

/// **Un autre monde efface la mesure** : ses cases étaient celles de
/// l'ancien.
#[test]
fn un_autre_monde_efface_la_mesure() {
    let mut e = metre();
    viser(&mut e, 1, 2, 3);
    e.cliquer_metre();
    viser(&mut e, 4, 2, 3);
    e.cliquer_metre();
    e.recadrer([0.0; 3], [16.0; 3], 1.0);
    assert!(e.metre.is_none());
}

/// **Le calque du mètre** : un trait de centre à centre, les deux cases
/// encadrées ; la boîte mesurée en plus quand le trait est en diagonale. Le
/// trait prend la couleur de son axe quand il n'en suit qu'un.
#[test]
fn le_calque_du_metre_montre_le_trait_et_ses_cases() {
    use tf_app::gestes::Mesure;
    use tf_app::scene::{trait_du_metre, COULEURS_D_AXE};
    assert_eq!(trait_du_metre(None).len(), 0);
    // Un seul point : sa case encadrée, une fois.
    let point = Mesure::depuis(BlockPos::new(2, 64, 2));
    assert_eq!(trait_du_metre(Some(&point)).len(), 12);

    let m = Mesure {
        a: BlockPos::new(0, 64, 0),
        b: BlockPos::new(9, 64, 0),
        fige: true,
    };
    let l = trait_du_metre(Some(&m));
    let v = segments_de(&l);
    assert!(
        segment_present(&v, [0.5, 64.5, 0.5], [9.5, 64.5, 0.5]),
        "{v:?}"
    );
    // Un trait et deux cubes de douze arêtes : pas de boîte, elle serait le
    // trait lui-même.
    assert_eq!(l.len(), 1 + 2 * 12);
    let (r, g, b) = COULEURS_D_AXE[0];
    assert_eq!(l.sommets[0].couleur, tf_render::rgba(r, g, b, 255));

    let diag = Mesure {
        b: BlockPos::new(3, 66, 4),
        ..m
    };
    let l = trait_du_metre(Some(&diag));
    assert_eq!(
        l.len(),
        1 + 3 * 12,
        "la boîte mesurée s'ajoute en diagonale"
    );
    let (r, g, b) = COULEURS_D_AXE[1];
    let en_hauteur = Mesure {
        b: BlockPos::new(0, 70, 0),
        fige: false,
        ..m
    };
    let l = trait_du_metre(Some(&en_hauteur));
    // Pâle tant que le second point suit la souris.
    assert_eq!(l.sommets[0].couleur, tf_render::rgba(r, g, b, 170));
}

// ── la forme posée au clic ──────────────────────────────────────────────────

use tf_app::gestes::{GenreDeForme, Pivot};

/// L'outil Forme, la souris sur le dessus d'un sol bâti en (10, 64, 10).
fn forme() -> Etat {
    let mut e = en_main(Outil::Forme);
    assert_eq!(e.outil, Outil::Forme);
    viser(&mut e, 10, 64, 10);
    e.vise.pose = Some(BlockPos::new(10, 65, 10));
    e.bloc_tirage = "minecraft:stone".into();
    e
}

/// Le geste, et ses cases telles que le FIL les jugera.
fn geste(c: &Commande) -> (&str, &'static str, &Valeur, BBox, Forme) {
    match c {
        Commande::Geste {
            libelle,
            op,
            params,
            trace,
            ..
        } => {
            let (sel, forme) = trace.cases().expect("des cases");
            (
                libelle,
                op,
                params.get("bloc").expect("un bloc"),
                sel,
                forme,
            )
        }
        autre => panic!("un geste attendu, pas {autre:?}"),
    }
}

/// **Gauche pose, droit creuse, et le journal dit lequel** — une forme qui
/// part avec ses CASES et ses bornes exactes, jamais sa boîte.
#[test]
fn la_forme_se_pose_et_se_creuse_par_ses_cases() {
    let mut e = forme();
    // En formes, la forme part au HUITIÈME près, à « Poser en formes » ;
    // creuser reste creuser, par ses cases.
    e.forme_en_formes = true;
    match e.poser_forme(false) {
        Some(Commande::Geste {
            op,
            trace: tf_app::moteur::Trace::Forme { huitiemes, .. },
            ..
        }) => {
            assert_eq!(op, "poser-formes");
            assert!(huitiemes, "en formes, la forme part au huitième");
        }
        autre => panic!("{autre:?}"),
    }
    match e.poser_forme(true) {
        Some(Commande::Geste {
            trace: tf_app::moteur::Trace::Forme { huitiemes, .. },
            ..
        }) => assert!(!huitiemes, "creuser reste au bloc"),
        autre => panic!("{autre:?}"),
    }
    e.forme_en_formes = false;
    let c = e.poser_forme(false).expect("une forme posée");
    let (libelle, op, bloc, sel, f) = geste(&c);
    assert_eq!(libelle, "Poser une sphère");
    assert_eq!(op, "poser");
    assert_eq!(bloc, &Valeur::Texte("minecraft:stone".into()));
    // Assise sur le sol : de y = 65 à 73, centrée sur la colonne visée.
    assert_eq!(sel, b([6, 65, 6], [14, 73, 14]));
    let Forme::Cases(cases) = f else {
        panic!("les cases de la forme, pas {f:?}")
    };
    assert_eq!(cases.bornes(), Some(sel));
    assert!(cases.contient(BlockPos::new(10, 69, 10)));
    assert!(
        !cases.contient(BlockPos::new(6, 65, 6)),
        "le coin de la boîte"
    );

    // Droit : de l'air peint dans la matière, sous la surface.
    let c = e.poser_forme(true).expect("une forme creusée");
    let (libelle, op, bloc, sel, _) = geste(&c);
    assert_eq!(libelle, "Creuser une sphère");
    assert_eq!(op, "peindre");
    assert_eq!(bloc, &Valeur::Texte("minecraft:air".into()));
    assert_eq!(sel, b([6, 56, 6], [14, 64, 14]));

    // « Garder ce qui est bâti » : n'écrire que dans l'air.
    e.reglage_forme.garder = true;
    let c = e.poser_forme(false).unwrap();
    assert_eq!(geste(&c).1, "ajouter");
}

#[test]
fn la_forme_refuse_le_vide_et_ne_creuse_pas_le_plan() {
    let mut e = forme();
    e.vise.case = None;
    e.vise.pose = None;
    assert!(e.poser_forme(false).is_none());
    assert!(e.message.contains("viser une face"), "{}", e.message);

    // Sur le plan de référence, poser part de la case au-dessus du plan ;
    // creuser n'aurait que de l'air à creuser.
    let mut e = forme();
    e.vise.sur_le_plan = true;
    assert!(e.poser_forme(false).is_some());
    assert!(e.poser_forme(true).is_none());
    assert!(e.message.contains("plan de référence"), "{}", e.message);
}

#[test]
fn changer_de_forme_garde_les_proportions_des_tailles_liees() {
    let mut e = forme();
    assert!(e.reglage_forme.liees);
    e.choisir_genre_de_forme(GenreDeForme::Dome);
    assert_eq!(e.reglage_forme.taille, [9, 5, 9]);
    let c = e.poser_forme(false).unwrap();
    assert_eq!(geste(&c).0, "Poser un dôme");
    // Tailles séparées : la forme change, les tailles restent.
    e.reglage_forme.liees = false;
    e.reglage_forme.taille = [4, 12, 6];
    e.choisir_genre_de_forme(GenreDeForme::Cylindre);
    assert_eq!(e.reglage_forme.taille, [4, 12, 6]);
}

/// **L'aperçu dit ce que FERA chaque bouton** : ambre pour poser, rouge léger
/// pour creuser — un seul quand les deux visent la même boîte, aucun hors de
/// l'outil.
#[test]
fn le_calque_de_la_forme_montre_les_deux_boutons() {
    use tf_app::scene::filaire_de_la_forme;
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let mut e = forme();
    let l = filaire_de_la_forme(&e);
    assert!(l.len() > 100, "{} segments", l.len());
    let poses = l.sommets.iter().filter(|s| s.couleur == ambre).count();
    let creuses = l.sommets.iter().filter(|s| s.couleur >> 24 == 110).count();
    assert!(poses > 0 && creuses > 0, "{poses} / {creuses}");
    // L'aperçu de la pose reste dans sa boîte : du sol à neuf blocs au-dessus.
    for s in l.sommets.iter().filter(|s| s.couleur == ambre) {
        let [x, y, z] = s.position;
        assert!((6.0..=15.0).contains(&x) && (65.0..=74.0).contains(&y));
        assert!((6.0..=15.0).contains(&z));
    }

    e.reglage_forme.pivot = Pivot::Centree;
    let l = filaire_de_la_forme(&e);
    assert!(l
        .sommets
        .iter()
        .all(|s| s.couleur == ambre || s.couleur >> 24 == 60));

    // Un cube n'a que sa boîte : douze arêtes par aperçu.
    e.choisir_genre_de_forme(GenreDeForme::Cube);
    assert_eq!(filaire_de_la_forme(&e).len(), 12);

    e.choisir_outil(Outil::Poser);
    assert_eq!(filaire_de_la_forme(&e).len(), 0);
    let mut e = forme();
    e.choisir_selection(OutilSelection::Boite);
    assert_eq!(filaire_de_la_forme(&e).len(), 0, "un outil de sélection");
    let mut e = forme();
    e.choisir_mode(Mode::Conception);
    assert_eq!(filaire_de_la_forme(&e).len(), 0, "l'autre mode");
}

/// **L'aperçu et les cases ne peuvent pas se contredire** : chaque case
/// posée tombe dans la boîte de l'aperçu, pour chaque forme et chaque face.
#[test]
fn l_apercu_couvre_les_cases_posees() {
    use tf_app::scene::filaire_de_la_forme;
    for g in GenreDeForme::TOUS {
        for (case, pose) in [
            ([10, 64, 10], [10, 65, 10]),
            ([10, 64, 10], [10, 63, 10]),
            ([10, 64, 10], [11, 64, 10]),
            ([10, 64, 10], [10, 64, 9]),
        ] {
            let mut e = forme();
            e.choisir_genre_de_forme(g);
            viser(&mut e, case[0], case[1], case[2]);
            e.vise.pose = Some(BlockPos::new(pose[0], pose[1], pose[2]));
            let ambre = tf_render::rgba(255, 196, 64, 255);
            let l = filaire_de_la_forme(&e);
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for s in l
                .sommets
                .iter()
                .filter(|s| s.couleur & 0x00ff_ffff == ambre & 0x00ff_ffff)
            {
                for k in 0..3 {
                    lo[k] = lo[k].min(s.position[k]);
                    hi[k] = hi[k].max(s.position[k]);
                }
            }
            let c = e.poser_forme(false).unwrap();
            let Forme::Cases(cases) = geste(&c).4 else {
                panic!()
            };
            for p in cases.cases() {
                let q = [p.x as f32, p.y as f32, p.z as f32];
                for k in 0..3 {
                    assert!(
                        q[k] >= lo[k] - 1e-3 && q[k] + 1.0 <= hi[k] + 1e-3,
                        "{g:?} {pose:?} : {p:?} hors de l'aperçu {lo:?}..{hi:?}"
                    );
                }
            }
        }
    }
}

/// **L'aperçu se couche comme les cases** : sous un plafond, le cône pend —
/// son anneau en HAUT, contre le plafond, sa pointe en bas. Et sur le plan
/// de référence, il n'y a rien à creuser, donc pas d'aperçu rouge.
#[test]
fn l_apercu_d_un_cone_pend_sous_un_plafond() {
    use tf_app::scene::filaire_de_la_forme;
    let mut e = forme();
    e.choisir_genre_de_forme(GenreDeForme::Cone);
    e.vise.pose = Some(BlockPos::new(10, 63, 10));
    let (b, _) = e.placement_de_forme(false).unwrap();
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let l = filaire_de_la_forme(&e);
    let courbes: Vec<[f32; 3]> = l
        .sommets
        .iter()
        .filter(|s| s.couleur == ambre)
        .map(|s| s.position)
        .collect();
    let haut = b.max.y as f32 + 1.0;
    let bas = b.min.y as f32;
    let etendue = |y: f32| {
        let xs: Vec<f32> = courbes
            .iter()
            .filter(|p| (p[1] - y).abs() < 1e-3)
            .map(|p| p[0])
            .collect();
        xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min)
    };
    assert!(
        etendue(haut) > 8.0,
        "l'anneau contre le plafond : {}",
        etendue(haut)
    );
    assert!(
        etendue(bas).abs() < 1e-3,
        "la pointe en bas : {}",
        etendue(bas)
    );

    let mut e = forme();
    e.vise.sur_le_plan = true;
    let l = filaire_de_la_forme(&e);
    assert!(!l.is_empty());
    assert!(
        l.sommets.iter().all(|s| s.couleur >> 24 != 110),
        "rien à creuser"
    );
}

// ── le chemin ───────────────────────────────────────────────────────────────

fn chemin() -> Etat {
    let mut e = etat();
    e.agir(Action::Outil(Outil::Chemin));
    assert_eq!(
        (e.mode, e.outil_en_main()),
        (Mode::Edition, Some(Outil::Chemin))
    );
    e
}

/// La souris sur la face d'un bloc : `pose` est la case devant elle, celle
/// qu'un nœud prend.
fn viser_face(e: &mut Etat, case: [i32; 3], pose: [i32; 3]) {
    e.vise.case = Some(BlockPos::new(case[0], case[1], case[2]));
    e.vise.pose = Some(BlockPos::new(pose[0], pose[1], pose[2]));
    e.vise.sur_le_plan = false;
}

/// **Un clic, un nœud** — sur la case où l'on POSERAIT ; pour creuser, sur
/// la case VISÉE. Le même nœud deux fois de suite ne compte pas, le ciel
/// n'en donne aucun, et le plan n'en donne pas à creuser.
#[test]
fn un_clic_du_chemin_pose_un_noeud() {
    let mut e = chemin();
    viser_face(&mut e, [0, 63, 0], [0, 64, 0]);
    e.cliquer_chemin();
    assert!(
        e.message.contains("premier nœud en 0, 64, 0"),
        "{}",
        e.message
    );
    e.cliquer_chemin();
    assert_eq!(e.message, "ce nœud est déjà le dernier");
    viser_face(&mut e, [9, 63, 2], [9, 64, 2]);
    e.cliquer_chemin();
    assert_eq!(
        e.noeuds_chemin,
        [BlockPos::new(0, 64, 0), BlockPos::new(9, 64, 2)]
    );
    assert!(e.message.starts_with("2 nœuds"), "{}", e.message);

    e.vise = Default::default();
    e.cliquer_chemin();
    assert_eq!(e.noeuds_chemin.len(), 2);
    assert!(
        e.message.starts_with("rien sous le curseur"),
        "{}",
        e.message
    );

    e.reglage_chemin.creuser = true;
    viser_face(&mut e, [5, 60, 5], [5, 61, 5]);
    e.cliquer_chemin();
    assert_eq!(
        e.noeuds_chemin[2],
        BlockPos::new(5, 60, 5),
        "DANS la matière"
    );
    e.vise.sur_le_plan = true;
    e.cliquer_chemin();
    assert_eq!(e.noeuds_chemin.len(), 3);
    assert!(e.message.starts_with("rien à creuser"), "{}", e.message);
}

/// **Le chemin s'arrête à son plafond de nœuds**, et le dit.
#[test]
fn le_chemin_s_arrete_a_son_plafond_de_noeuds() {
    let mut e = chemin();
    for i in 0..=tf_app::chemin::NOEUDS_MAX as i32 {
        viser_face(&mut e, [i, 63, 0], [i, 64, 0]);
        e.cliquer_chemin();
    }
    assert_eq!(e.noeuds_chemin.len(), tf_app::chemin::NOEUDS_MAX);
    assert!(e.message.contains("au plus"), "{}", e.message);
    // L'aperçu n'ajoute pas un soixante-cinquième nœud au curseur.
    assert_eq!(e.noeuds_de_l_apercu().len(), tf_app::chemin::NOEUDS_MAX);
}

/// **Entrée pose le chemin** — UNE commande, sous le nom de son geste, du
/// bloc en main ; les nœuds passent dans `dernier_chemin`. Sans deux nœuds,
/// rien ne part, et la raison est dite.
#[test]
fn entree_pose_le_chemin() {
    let mut e = chemin();
    e.bloc_tirage = "minecraft:stone_bricks".into();
    viser_face(&mut e, [0, 63, 0], [0, 64, 0]);
    e.cliquer_chemin();
    e.agir(Action::Finir);
    assert!(e.demande.is_none());
    assert_eq!(e.message, "un chemin demande au moins deux nœuds");
    assert_eq!(e.noeuds_chemin.len(), 1, "le nœud reste");

    viser_face(&mut e, [10, 63, 0], [10, 64, 0]);
    e.cliquer_chemin();
    e.agir(Action::Finir);
    let Some(Commande::Geste {
        libelle,
        op,
        params,
        trace,
        ..
    }) = e.demande.take()
    else {
        panic!("un geste")
    };
    assert_eq!(libelle, "Poser un chemin (Catmull-Rom, 2 nœuds)");
    assert_eq!(op, "poser");
    assert_eq!(
        params.get("bloc"),
        Some(&Valeur::Texte("minecraft:stone_bricks".into()))
    );
    let tf_app::moteur::Trace::Chemin {
        noeuds, reglage, ..
    } = &trace
    else {
        panic!("{trace:?}")
    };
    assert_eq!(noeuds, &[BlockPos::new(0, 64, 0), BlockPos::new(10, 64, 0)]);
    assert_eq!(*reglage, e.reglage_chemin);
    let (bornes, _) = trace.cases().unwrap();
    assert_eq!(bornes, b([0, 64, 0], [10, 64, 0]));
    assert!(e.noeuds_chemin.is_empty());
    assert_eq!(e.dernier_chemin, *noeuds);

    // Garder ce qui est bâti : n'écrire que dans l'air. Creuser : de l'air
    // peint sur ce qui est bâti.
    for (garder, creuser, op_voulue, verbe) in [
        (true, false, "ajouter", "Poser"),
        (false, true, "peindre", "Creuser"),
        (true, true, "peindre", "Creuser"),
    ] {
        e.reglage_chemin.garder = garder;
        e.reglage_chemin.creuser = creuser;
        e.reprendre_chemin();
        let Some(Commande::Geste {
            libelle,
            op,
            params,
            ..
        }) = e.poser_chemin()
        else {
            panic!("un geste")
        };
        assert_eq!(op, op_voulue);
        assert!(libelle.starts_with(verbe), "{libelle}");
        if creuser {
            assert_eq!(
                params.get("bloc"),
                Some(&Valeur::Texte("minecraft:air".into()))
            );
        }
    }
}

/// **Le clic droit retire le dernier nœud** ; Retour arrière aussi, par la
/// même action que pour un tracé.
#[test]
fn le_clic_droit_du_chemin_retire_le_dernier_noeud() {
    let mut e = chemin();
    for x in [0, 5, 9] {
        viser_face(&mut e, [x, 63, 0], [x, 64, 0]);
        e.cliquer_chemin();
    }
    assert!(e.retirer_noeud());
    assert_eq!(e.noeuds_chemin.len(), 2);
    assert_eq!(e.message, "2 nœud(s)");
    assert_eq!(e.agir(Action::RetirerPoint), Reaction::Prise);
    assert_eq!(e.noeuds_chemin, [BlockPos::new(0, 64, 0)]);
    e.retirer_noeud();
    assert!(!e.retirer_noeud(), "plus rien à retirer");
    assert_eq!(e.agir(Action::RetirerPoint), Reaction::Rien);
}

/// **Échap abandonne le chemin** — avant la mesure, comme un tracé — et
/// « Reprendre » ne rend que le dernier chemin POSÉ.
#[test]
fn echap_abandonne_le_chemin() {
    let mut e = chemin();
    e.metre = Some(tf_app::gestes::Mesure {
        a: BlockPos::new(0, 64, 0),
        b: BlockPos::new(5, 64, 0),
        fige: true,
    });
    for x in [0, 5] {
        viser_face(&mut e, [x, 63, 0], [x, 64, 0]);
        e.cliquer_chemin();
    }
    e.agir(Action::Abandonner);
    assert!(e.noeuds_chemin.is_empty());
    assert_eq!(e.message, "chemin abandonné");
    assert!(e.metre.is_some(), "le chemin part d'abord");
    e.reprendre_chemin();
    assert!(e.noeuds_chemin.is_empty());
    assert_eq!(e.message, "aucun chemin posé à reprendre");
}

/// **Changer d'outil lâche les nœuds en main**, comme une polyligne : rien
/// ne les montrerait plus, et Entrée ne les poserait plus. Un outil de
/// l'AUTRE mode ne les lâche pas : ils attendent le retour au Monde. Le
/// dernier chemin POSÉ, lui, reste à reprendre — sauf dans un autre monde.
#[test]
fn changer_d_outil_lache_les_noeuds_en_main() {
    let mut e = chemin();
    for x in [0, 5] {
        viser_face(&mut e, [x, 63, 0], [x, 64, 0]);
        e.cliquer_chemin();
    }
    e.agir(Action::Finir);
    assert!(e.demande.take().is_some());
    viser_face(&mut e, [7, 63, 7], [7, 64, 7]);
    e.cliquer_chemin();
    e.agir(Action::Outil(Outil::Metre));
    e.agir(Action::Outil(Outil::Chemin));
    assert_eq!(
        e.noeuds_chemin,
        [BlockPos::new(7, 64, 7)],
        "le Dessin les garde"
    );
    e.agir(Action::Outil(Outil::Peindre));
    e.agir(Action::Outil(Outil::Chemin));
    assert!(e.noeuds_chemin.is_empty());
    e.reprendre_chemin();
    assert_eq!(
        e.noeuds_chemin,
        [BlockPos::new(0, 64, 0), BlockPos::new(5, 64, 0)]
    );
    e.recadrer([0.0; 3], [16.0; 3], 1.0);
    assert!(e.noeuds_chemin.is_empty() && e.dernier_chemin.is_empty());
}

/// **L'aperçu suit la souris** : le prochain nœud est la case visée, et la
/// courbe ne se refait que si un nœud ou la fiche change — elle se relit
/// à chaque image.
#[test]
fn l_apercu_du_chemin_suit_la_souris_et_se_garde() {
    let mut e = chemin();
    viser_face(&mut e, [0, 63, 0], [0, 64, 0]);
    e.cliquer_chemin();
    viser_face(&mut e, [8, 63, 0], [8, 64, 0]);
    assert_eq!(
        e.noeuds_de_l_apercu(),
        [BlockPos::new(0, 64, 0), BlockPos::new(8, 64, 0)]
    );
    let c = e.courbe_du_chemin();
    let c = c.as_ref().as_ref().unwrap();
    assert_eq!(*c.points.last().unwrap(), [8.5, 64.5, 0.5]);
    assert_eq!(e.echantillonnages_du_chemin(), 1);
    for _ in 0..10 {
        let _ = e.courbe_du_chemin();
    }
    assert_eq!(e.echantillonnages_du_chemin(), 1, "dix images, une courbe");
    viser_face(&mut e, [8, 63, 3], [8, 64, 3]);
    let _ = e.courbe_du_chemin();
    assert_eq!(
        e.echantillonnages_du_chemin(),
        2,
        "la souris a changé de case"
    );
    e.reglage_chemin.courbe = tf_app::chemin::Courbe::Bezier;
    let _ = e.courbe_du_chemin();
    assert_eq!(e.echantillonnages_du_chemin(), 3, "la fiche a changé");
    // Hors de l'outil, le curseur n'est pas un nœud.
    e.agir(Action::Outil(Outil::Poser));
    assert!(e.noeuds_de_l_apercu().is_empty());
}

/// **Dans l'autre mode, les nœuds en main ne se montrent pas — et
/// n'agissent pas** : Entrée ne pose pas un chemin qu'on ne voit pas,
/// Retour arrière n'en retire rien. Revenu au Monde, ils sont là — l'outil
/// aussi —, et Entrée les pose.
#[test]
fn dans_l_autre_mode_les_noeuds_du_chemin_dorment() {
    use tf_app::scene::apercu_du_chemin;
    let mut e = chemin();
    for x in [0, 5, 9] {
        viser_face(&mut e, [x, 63, 0], [x, 64, 0]);
        e.cliquer_chemin();
    }
    e.choisir_mode(Mode::Conception);
    e.agir(Action::Finir);
    assert!(e.demande.is_none(), "Entrée au Dessin");
    e.agir(Action::RetirerPoint);
    assert_eq!(e.noeuds_chemin.len(), 3, "Retour arrière au Dessin");
    assert!(apercu_du_chemin(&e).sommets.is_empty(), "rien à l'écran");
    e.choisir_mode(Mode::Edition);
    assert!(e.tient(Outil::Chemin), "le Monde rend son outil");
    assert!(!apercu_du_chemin(&e).sommets.is_empty());
    e.agir(Action::Finir);
    assert!(e.demande.is_some(), "Entrée au Monde");
}

/// **Un outil de sélection pris au Monde lâche les nœuds du chemin** : il
/// REMPLACE l'outil dans son mode — ce n'est pas un changement de mode.
#[test]
fn un_outil_de_selection_lache_les_noeuds_du_chemin() {
    let mut e = chemin();
    viser_face(&mut e, [0, 63, 0], [0, 64, 0]);
    e.cliquer_chemin();
    e.agir(Action::Selection(OutilSelection::Baguette));
    assert!(e.noeuds_chemin.is_empty());
    assert_eq!(e.outil_en_main(), None);
}

// ── le peintre en dégradé ───────────────────────────────────────────────────

fn params_degrade(c: &Commande) -> &tf_ops::catalogue::Params {
    match c {
        Commande::Appliquer { op, params, .. } => {
            assert_eq!(*op, "degrade");
            params
        }
        autre => panic!("{autre:?}"),
    }
}

/// **Le geste d'Axiom** : un premier clic pose le DÉPART, le suivant pose
/// l'ARRIVÉE là où il presse et commence un trait — qui part en UNE
/// opération, sur ses cases, entre les deux points figés à la pression.
#[test]
fn le_degrade_pose_le_depart_puis_peint_depuis_l_arrivee() {
    let mut e = en_main(Outil::Degrade);
    e.pinceau.rayon = 1;
    viser(&mut e, 0, 0, 0);
    assert!(
        !e.cliquer_degrade(false, false),
        "le premier clic ne peint pas"
    );
    assert_eq!(e.degrade.depart, Some(BlockPos::new(0, 0, 0)));
    assert!(e.trait_en_cours.is_none());

    viser(&mut e, 10, 0, 0);
    assert!(e.cliquer_degrade(false, false));
    assert_eq!(e.degrade.arrivee, Some(BlockPos::new(10, 0, 0)));
    viser(&mut e, 14, 0, 0);
    e.prolonger_trait();
    let n = e.trait_en_cours.as_ref().unwrap().trait_.cases().len();
    let c = e.finir_trait(false).expect("le trait part");
    let p = params_degrade(&c);
    assert_eq!(p.get("depuis"), Some(&Valeur::Vecteur([0, 0, 0])));
    assert_eq!(
        p.get("vers"),
        Some(&Valeur::Vecteur([10, 0, 0])),
        "l'arrivée est là où le trait a COMMENCÉ, pas là où il finit"
    );
    let Commande::Appliquer { forme, sel, .. } = &c else {
        unreachable!()
    };
    let Forme::Cases(cases) = forme else {
        panic!("{forme:?}")
    };
    assert_eq!(cases.len(), n, "tout le trait, en une fois");
    assert_eq!(Some(*sel), cases.bornes());
    // Ce qui part se construit : le moteur le lit comme la fiche l'a réglé.
    let mut i = tf_anvil::Interner::new();
    assert!(tf_ops::catalogue::construire("degrade", p, &mut i).is_ok());
    let d = tf_ops::catalogue::degrade_de(p, &mut i).unwrap();
    assert_eq!(d.bandes().len(), tf_app::etat::BLOCS_DU_DEGRADE.len());
}

/// **Les points sont figés à la PRESSION** : les changer pendant le trait —
/// la fiche reste ouverte — ne change pas ce que le trait peint.
#[test]
fn les_points_du_degrade_sont_figes_a_la_pression() {
    let mut e = en_main(Outil::Degrade);
    e.degrade.depart = Some(BlockPos::new(0, 0, 0));
    viser(&mut e, 8, 0, 0);
    assert!(e.cliquer_degrade(false, false));
    e.degrade.depart = Some(BlockPos::new(-50, 0, 0));
    e.degrade.arrivee = Some(BlockPos::new(50, 0, 0));
    let c = e.finir_trait(false).unwrap();
    let p = params_degrade(&c);
    assert_eq!(p.get("depuis"), Some(&Valeur::Vecteur([0, 0, 0])));
    assert_eq!(p.get("vers"), Some(&Valeur::Vecteur([8, 0, 0])));
}

/// **Ctrl + droit TIENT l'arrivée** : les traits suivants peignent vers
/// elle, d'où qu'ils partent ; Ctrl + gauche déplace le départ sans peindre.
#[test]
fn l_arrivee_tenue_ne_bouge_plus() {
    let mut e = en_main(Outil::Degrade);
    viser(&mut e, 0, 0, 0);
    e.cliquer_degrade(false, false);
    viser(&mut e, 0, 20, 0);
    assert!(!e.cliquer_degrade(true, true));
    assert!(e.degrade.tenue);
    assert_eq!(e.degrade.arrivee, Some(BlockPos::new(0, 20, 0)));

    viser(&mut e, 5, 5, 5);
    assert!(e.cliquer_degrade(false, false));
    let c = e.finir_trait(false).unwrap();
    assert_eq!(
        params_degrade(&c).get("vers"),
        Some(&Valeur::Vecteur([0, 20, 0]))
    );
    assert_eq!(e.degrade.arrivee, Some(BlockPos::new(0, 20, 0)));

    viser(&mut e, 0, -4, 0);
    assert!(
        !e.cliquer_degrade(true, false),
        "Ctrl + gauche ne peint pas"
    );
    assert_eq!(e.degrade.depart, Some(BlockPos::new(0, -4, 0)));
    assert!(e.trait_en_cours.is_none());
}

/// **Droit et Échap oublient les points** — Échap seulement quand l'outil
/// est en main : depuis un autre, il effacerait ce qu'on ne voit pas.
#[test]
fn le_clic_droit_et_echap_oublient_les_points_du_degrade() {
    let mut e = en_main(Outil::Degrade);
    let tenir = |e: &mut Etat| {
        e.degrade.depart = Some(BlockPos::new(0, 0, 0));
        e.degrade.arrivee = Some(BlockPos::new(9, 0, 0));
        e.degrade.tenue = true;
    };
    tenir(&mut e);
    viser(&mut e, 3, 3, 3);
    assert!(!e.cliquer_degrade(false, true));
    assert_eq!((e.degrade.depart, e.degrade.arrivee), (None, None));
    assert!(!e.degrade.tenue, "la tenue part avec l'arrivée");

    tenir(&mut e);
    assert_eq!(e.touche(Touche::Echap, false, false), Reaction::Prise);
    assert_eq!((e.degrade.depart, e.degrade.arrivee), (None, None));

    tenir(&mut e);
    e.choisir_outil(Outil::Peindre);
    e.touche(Touche::Echap, false, false);
    assert!(
        e.degrade.depart.is_some(),
        "Échap depuis un autre outil ne touche pas aux points du dégradé"
    );
}

/// **Ce que le moteur refuserait se refuse AVANT le trait**, avec ses mots :
/// deux fois la même case, un axe trop long, et — valide pour le moteur
/// mais inutile — un dégradé sans bloc.
#[test]
fn un_degrade_impossible_se_refuse_avant_le_trait() {
    let mut e = en_main(Outil::Degrade);
    e.degrade.depart = Some(BlockPos::new(0, 0, 0));
    viser(&mut e, 0, 0, 0);
    assert!(!e.cliquer_degrade(false, false));
    assert!(e.trait_en_cours.is_none());
    assert!(e.message.contains("même case"), "{}", e.message);

    viser(&mut e, tf_ops::degrade::AXE_MAX as i32 + 1, 0, 0);
    assert!(!e.cliquer_degrade(false, false));
    assert!(e.message.contains(" x "), "l'axe est nommé : {}", e.message);
    assert_eq!(e.degrade.arrivee, None, "un trait refusé ne pose rien");

    e.degrade.params.poser("blocs", Valeur::Melange(Vec::new()));
    viser(&mut e, 9, 0, 0);
    assert!(!e.cliquer_degrade(false, false));
    assert!(e.message.contains("aucun bloc"), "{}", e.message);
}

/// **« Appliquer à la sélection »** : le dégradé réglé sur TOUTE la
/// sélection, sa forme libre comprise — et rien sans les deux points.
#[test]
fn le_degrade_s_applique_a_toute_la_selection() {
    let mut e = en_main(Outil::Degrade);
    assert!(e.demande_degrade().is_none());
    assert!(e.message.contains("départ"), "{}", e.message);

    e.degrade.depart = Some(BlockPos::new(0, 0, 0));
    e.degrade.arrivee = Some(BlockPos::new(0, 30, 0));
    assert!(e.demande_degrade().is_none());
    assert!(e.message.contains("sélection"), "{}", e.message);

    let boite = b([-5, 0, -5], [5, 30, 5]);
    e.selection.poser_coin1(boite.min);
    e.selection.poser_coin2(boite.max);
    let c = e.demande_degrade().unwrap();
    let Commande::Appliquer { sel, forme, .. } = &c else {
        unreachable!()
    };
    assert_eq!(*sel, boite);
    assert_eq!(*forme, Forme::Boite);
    assert_eq!(
        params_degrade(&c).get("vers"),
        Some(&Valeur::Vecteur([0, 30, 0]))
    );

    e.poser_cases(Some(en_l()));
    let c = e.demande_degrade().unwrap();
    let Commande::Appliquer { forme, .. } = &c else {
        unreachable!()
    };
    assert!(matches!(forme, Forme::Cases(_)), "la forme libre part avec");
}

/// **L'aperçu suit le curseur, puis se fige** : sans départ, rien ; avec,
/// un trait jusqu'au curseur, pâle ; l'arrivée tenue, il est plein. En
/// sphère, la sphère d'arrivée s'ajoute.
#[test]
fn l_apercu_du_degrade_suit_le_curseur_puis_se_fige() {
    use tf_app::scene::apercu_du_degrade;
    let mut e = en_main(Outil::Degrade);
    viser(&mut e, 16, 0, 0);
    assert!(e.apercu_degrade().is_none());
    assert!(apercu_du_degrade(&e).sommets.is_empty());

    e.degrade.depart = Some(BlockPos::new(0, 0, 0));
    let a = e.apercu_degrade().unwrap();
    assert_eq!(a.arrivee, BlockPos::new(16, 0, 0));
    assert!(!a.posee);
    assert_eq!(a.debuts, vec![0.0, 0.25, 0.5, 0.75], "quatre bandes égales");
    let l = apercu_du_degrade(&e);
    let v = segments_de(&l);
    assert!(
        segment_present(&v, [0.5, 0.5, 0.5], [16.5, 0.5, 0.5]),
        "{v:?}"
    );
    // Le trait, deux cases, trois graduations carrées.
    assert_eq!(l.len(), 1 + 2 * 12 + 3 * 4);
    assert_eq!(l.sommets[0].couleur >> 24, 170, "pâle tant qu'il suit");

    e.degrade.arrivee = Some(BlockPos::new(16, 0, 0));
    e.degrade.tenue = true;
    viser(&mut e, 40, 40, 40);
    let a = e.apercu_degrade().unwrap();
    assert!(a.posee);
    assert_eq!(
        a.arrivee,
        BlockPos::new(16, 0, 0),
        "tenue, elle ne suit plus"
    );
    assert_eq!(apercu_du_degrade(&e).sommets[0].couleur >> 24, 255);

    e.degrade.params.poser("forme", Valeur::texte("sphère"));
    assert!(e.apercu_degrade().unwrap().sphere);
    assert_eq!(apercu_du_degrade(&e).len(), 1 + 2 * 12 + 3 * 4 + 3 * 64);

    // Hors de l'outil, l'aperçu se tait.
    e.choisir_outil(Outil::Peindre);
    assert!(apercu_du_degrade(&e).sommets.is_empty());
}

/// **Les graduations de l'aperçu tombent là où le bloc CHANGE** — la
/// jonction entre la géométrie de la vue (centres de cases, fraction du
/// trait) et le choix du moteur : chaque plan gradué passe entre le centre
/// de la dernière case d'un bloc et celui de la première du suivant, le
/// second compris. Croisé sur le dégradé NET que le trait enverrait.
#[test]
fn les_graduations_de_l_apercu_tombent_ou_le_bloc_change() {
    use tf_app::scene::apercu_du_degrade;
    let mut e = en_main(Outil::Degrade);
    e.degrade.params.poser("passage", Valeur::texte("net"));
    e.degrade.params.poser(
        "blocs",
        Valeur::Melange(vec![
            (1, "minecraft:stone".into()),
            (3, "minecraft:dirt".into()),
            (2, "minecraft:sand".into()),
        ]),
    );
    e.degrade.depart = Some(BlockPos::new(3, 0, 0));
    e.degrade.arrivee = Some(BlockPos::new(40, 0, 0));
    e.degrade.tenue = true;

    // Les plans gradués : les segments à x CONSTANT et non entier — les
    // arêtes des deux cases encadrées tombent sur des entiers.
    let mut graduations: Vec<f32> = segments_de(&apercu_du_degrade(&e))
        .into_iter()
        .filter(|(p, q)| p[0] == q[0] && p[0].fract() != 0.0)
        .map(|(p, _)| p[0])
        .collect();
    graduations.dedup();
    assert_eq!(
        graduations.len(),
        2,
        "trois blocs, deux relais : {graduations:?}"
    );

    let p = e
        .degrade
        .params_entre(BlockPos::new(3, 0, 0), BlockPos::new(40, 0, 0));
    let t = tf_ops::catalogue::degrade_de(&p, &mut tf_anvil::Interner::new())
        .unwrap()
        .compiler();
    let bande = |x: i32| t.indice(x, 0, 0, 7).unwrap();
    let relais: Vec<i32> = (4..=40).filter(|&x| bande(x) != bande(x - 1)).collect();
    assert_eq!(relais.len(), 2, "{relais:?}");
    for (g, x) in graduations.iter().zip(&relais) {
        let centre = *x as f32 + 0.5;
        assert!(
            centre - 1.0 < *g && *g <= centre,
            "graduation à {g}, relais du moteur à la case {x}"
        );
    }
}

// ── le peintre à bruit ──────────────────────────────────────────────────────

fn params_bruit(c: &Commande) -> &tf_ops::catalogue::Params {
    match c {
        Commande::Appliquer { op, params, .. } => {
            assert_eq!(*op, "bruit");
            params
        }
        autre => panic!("{autre:?}"),
    }
}

/// **Un trait de bruit est UNE opération** : le clic gauche commence le
/// trait sur ce qui est bâti, il part sur ses cases, et le moteur le lit
/// comme la fiche l'a réglé — la palette d'un premier bruit comprise.
#[test]
fn un_trait_de_bruit_part_en_une_operation() {
    let mut e = en_main(Outil::Bruit);
    e.pinceau.rayon = 1;
    viser(&mut e, 0, 0, 0);
    assert!(e.cliquer_bruit(false));
    viser(&mut e, 6, 0, 0);
    e.prolonger_trait();
    let n = e.trait_en_cours.as_ref().unwrap().trait_.cases().len();
    let c = e.finir_trait(false).expect("le trait part");
    let p = params_bruit(&c);
    assert_eq!(*p, e.bruit.params);
    let Commande::Appliquer {
        forme, sel, seed, ..
    } = &c
    else {
        unreachable!()
    };
    assert_eq!(*seed, e.seed);
    let Forme::Cases(cases) = forme else {
        panic!("{forme:?}")
    };
    assert_eq!(cases.len(), n, "tout le trait, en une fois");
    assert_eq!(Some(*sel), cases.bornes());
    let mut i = tf_anvil::Interner::new();
    assert!(tf_ops::catalogue::construire("bruit", p, &mut i).is_ok());
    let b = tf_ops::catalogue::bruit_de(p, &mut i).unwrap();
    let voulu: Vec<(u32, String)> = tf_app::etat::BLOCS_DU_BRUIT
        .iter()
        .map(|(l, n)| (*l, n.to_string()))
        .collect();
    let lu: Vec<(u32, String)> = b
        .bandes()
        .iter()
        .map(|(l, id)| (*l, i.resolve(*id).unwrap().to_string()))
        .collect();
    assert_eq!(lu, voulu);
    // Le bruit peint ce qui est BÂTI : le plan n'est pas un départ.
    let mut e = en_main(Outil::Bruit);
    e.vise.case = Some(BlockPos::new(0, 63, 0));
    e.vise.sur_le_plan = true;
    assert!(!e.cliquer_bruit(false));
    assert!(e.message.contains("bâti"), "{}", e.message);
}

/// **Le motif est figé à la PRESSION** : changer la fiche pendant le trait
/// ne change pas ce qu'il peint, et un clic droit pendant le trait ne tire
/// pas d'autre motif.
#[test]
fn le_motif_du_bruit_est_fige_a_la_pression() {
    let mut e = en_main(Outil::Bruit);
    viser(&mut e, 0, 0, 0);
    let avant = e.bruit.params.clone();
    assert!(e.cliquer_bruit(false));
    assert!(!e.cliquer_bruit(true), "le droit ne commence rien");
    assert_eq!(e.bruit.variante(), 0, "pas d'autre motif pendant le trait");
    e.bruit.params.poser("genre", Valeur::texte("cellules"));
    e.bruit.params.poser("variante", Valeur::Entier(5));
    let c = e.finir_trait(false).unwrap();
    assert_eq!(*params_bruit(&c), avant);
}

/// **Le clic droit tire le motif SUIVANT** — même champ, mêmes parts — et
/// revient au premier après le dernier, la borne lue dans le descripteur.
/// Le motif voyage dans les paramètres : un trait le porte, donc le
/// journal le rejoue.
#[test]
fn le_clic_droit_du_bruit_tire_le_motif_suivant() {
    let mut e = en_main(Outil::Bruit);
    assert!(!e.cliquer_bruit(true));
    assert!(e.trait_en_cours.is_none());
    assert_eq!(e.bruit.variante(), 1);
    assert!(e.message.contains("motif n° 1"), "{}", e.message);
    e.cliquer_bruit(true);
    assert_eq!(e.bruit.variante(), 2);

    let max = tf_ops::bruit::VARIANTE_MAX as i64;
    e.bruit.params.poser("variante", Valeur::Entier(max));
    e.cliquer_bruit(true);
    assert_eq!(e.bruit.variante(), 0, "après le dernier, le premier");

    e.bruit.params.poser("variante", Valeur::Entier(3));
    viser(&mut e, 0, 0, 0);
    assert!(e.cliquer_bruit(false));
    let c = e.finir_trait(false).unwrap();
    let p = params_bruit(&c);
    assert_eq!(p.get("variante"), Some(&Valeur::Entier(3)));
    let mut i = tf_anvil::Interner::new();
    let b = tf_ops::catalogue::bruit_de(p, &mut i).unwrap();
    assert_eq!(b.champ().variante, 3, "le motif arrive au champ");
}

/// **Ce que le moteur refuserait se refuse AVANT le trait**, avec ses
/// mots — et un bruit sans bloc, valide pour le moteur mais inutile.
#[test]
fn un_bruit_impossible_se_refuse_avant_le_trait() {
    let mut e = en_main(Outil::Bruit);
    viser(&mut e, 0, 0, 0);
    e.bruit.params.poser("blocs", Valeur::Melange(Vec::new()));
    assert!(!e.cliquer_bruit(false));
    assert!(e.trait_en_cours.is_none());
    assert!(e.message.contains("aucun bloc"), "{}", e.message);

    let trop = vec![(1, "minecraft:stone".to_string()); tf_ops::degrade::BANDES_MAX + 1];
    e.bruit.params.poser("blocs", Valeur::Melange(trop));
    e.message.clear();
    assert!(!e.cliquer_bruit(false));
    assert!(e.trait_en_cours.is_none());
    assert!(
        !e.message.is_empty() && !e.message.contains("aucun bloc"),
        "{}",
        e.message
    );
    assert!(e.apercu_bruit().is_err(), "l'aperçu dit la même chose");
}

/// **« Appliquer à la sélection »** : le bruit réglé sur TOUTE la
/// sélection, sa forme libre comprise.
#[test]
fn le_bruit_s_applique_a_toute_la_selection() {
    let mut e = en_main(Outil::Bruit);
    assert!(e.demande_bruit().is_none());
    assert!(e.message.contains("sélection"), "{}", e.message);

    let boite = b([-5, 0, -5], [5, 30, 5]);
    e.selection.poser_coin1(boite.min);
    e.selection.poser_coin2(boite.max);
    let c = e.demande_bruit().unwrap();
    let Commande::Appliquer { sel, forme, .. } = &c else {
        unreachable!()
    };
    assert_eq!(*sel, boite);
    assert_eq!(*forme, Forme::Boite);
    assert_eq!(*params_bruit(&c), e.bruit.params);

    e.poser_cases(Some(en_l()));
    let c = e.demande_bruit().unwrap();
    let Commande::Appliquer { forme, .. } = &c else {
        unreachable!()
    };
    assert!(matches!(forme, Forme::Cases(_)), "la forme libre part avec");
}

/// **L'aperçu montre le choix du MOTEUR** — point pour point, croisé au
/// tirage que l'opération ferait, par sa propre lecture des paramètres —,
/// centré sur la sélection, et assez large pour quatre motifs.
#[test]
fn l_apercu_du_bruit_est_le_choix_du_moteur() {
    use tf_app::etat::COTE_APERCU_BRUIT as N;
    let mut e = en_main(Outil::Bruit);
    e.seed = 77;
    e.bruit.params.poser("passage", Valeur::texte("doux"));
    let boite = b([100, 10, -40], [140, 30, 0]);
    e.selection.poser_coin1(boite.min);
    e.selection.poser_coin2(boite.max);
    let a = e.apercu_bruit().unwrap();
    assert_eq!(a.pas, 1, "échelle 16 : quatre motifs tiennent en 64 blocs");
    assert_eq!(a.origine, BlockPos::new(120 - 32, 20, -20 - 32));
    assert_eq!(a.bandes.len(), N * N);
    let mut i = tf_anvil::Interner::new();
    let t = tf_ops::catalogue::bruit_de(&e.bruit.params, &mut i)
        .unwrap()
        .compiler();
    for ligne in 0..N {
        for colonne in 0..N {
            let (x, z) = (a.origine.x + colonne as i32, a.origine.z + ligne as i32);
            assert_eq!(
                Some(a.bandes[ligne * N + colonne] as usize),
                t.indice(x, a.origine.y, z, 77),
                "en {x}, {z}"
            );
        }
    }
    let noms: Vec<&str> = a.blocs.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(noms[0], "minecraft:stone");
    assert_eq!(a.blocs.len(), tf_app::etat::BLOCS_DU_BRUIT.len());
    // Une grande échelle élargit la tranche plutôt que de n'en montrer
    // qu'une tache.
    e.bruit.params.poser("echelle", Valeur::Entier(100));
    let a = e.apercu_bruit().unwrap();
    assert_eq!(a.pas, 7, "400 blocs en 64 points");
    assert_eq!(a.origine.x, 120 - 32 * 7);
}

/// **L'aperçu se garde, sur deux étages** : la répartition se MESURE quand
/// les paramètres changent, la tranche se refait quand la sélection ou la
/// graine bouge — et rien ne se refait d'une image à l'autre.
#[test]
fn l_apercu_du_bruit_ne_se_refait_que_s_il_le_faut() {
    let mut e = en_main(Outil::Bruit);
    let premier = e.apercu_bruit().unwrap();
    assert_eq!(e.calculs_du_bruit(), (1, 1));
    for _ in 0..5 {
        assert!(std::sync::Arc::ptr_eq(&premier, &e.apercu_bruit().unwrap()));
    }
    assert_eq!(
        e.calculs_du_bruit(),
        (1, 1),
        "une image de plus ne coûte rien"
    );

    e.selection.poser_coin1(BlockPos::new(200, 0, 200));
    e.selection.poser_coin2(BlockPos::new(210, 0, 210));
    e.apercu_bruit().unwrap();
    assert_eq!(
        e.calculs_du_bruit(),
        (1, 2),
        "la sélection bouge : la tranche"
    );
    e.seed += 1;
    e.apercu_bruit().unwrap();
    assert_eq!(e.calculs_du_bruit(), (1, 3), "la graine : la tranche");

    e.cliquer_bruit(true);
    let autre = e.apercu_bruit().unwrap();
    assert_eq!(e.calculs_du_bruit(), (2, 4), "un autre motif : tout");
    assert_ne!(autre.bandes, premier.bandes);
}

// ── l'élément choisi : ses propriétés d'instance ────────────────────────────

use tf_app::etat::{hauteur_sur_le_plan, EtatDeLElement};
use tf_app::navigateur::Destination;

/// Le mur de briques n° 2 d'`avec_un_mur`, une dalle n° 4 de type n° 3 à
/// côté, et une porte n° 6 de type n° 5 percée dans le mur, en case 4 :
/// trois catégories sous la main.
fn trois_elements(o: Outil) -> Etat {
    let mut e = en_main(o);
    publier(
        &mut e,
        1,
        trois_types(),
        vec![mur_a(64), dalle_4(), porte_6(4)],
    );
    e
}

fn trois_types() -> Vec<TypeElement> {
    vec![
        un_type(1, "Briques", mur_de("bricks", 1, 4)),
        un_type(
            3,
            "Plancher",
            Gabarit::Dalle(GabaritDalle {
                remplissage: "oak_planks".into(),
                bordure: None,
                epaisseur: 1,
            }),
        ),
        un_type(5, "Porte", porte_de(Some("oak_door"), 1)),
    ]
}

/// Le mur n° 2, pied à `base`.
fn mur_a(base: i32) -> Element {
    let mut m = un_mur(2, 1, vec![[0, 0], [10, 0]]);
    if let Implantation::Mur { base: b, .. } = &mut m.implantation {
        *b = base;
    }
    m
}

fn dalle_4() -> Element {
    Element {
        id: 4,
        type_id: 3,
        dim: Dimension::Overworld,
        monde: Height::MODERNE,
        implantation: Implantation::Dalle {
            points: vec![[20, 0], [24, 0], [24, 4], [20, 4]],
            haut: 63,
        },
    }
}

fn porte_6(debut: u32) -> Element {
    Element {
        id: 6,
        type_id: 5,
        dim: Dimension::Overworld,
        monde: Height::MODERNE,
        implantation: Implantation::Ouverture {
            hote: 2,
            segment: 0,
            debut,
            retourne: false,
            miroir: false,
        },
    }
}

fn choisi(e: &Etat) -> Option<u64> {
    e.element_choisi.as_ref().map(|ch| ch.id())
}

fn champs(e: &mut Etat) -> &mut tf_app::etat::ElementChoisi {
    e.element_choisi.as_mut().expect("un élément est choisi")
}

fn refus(e: &Etat) -> String {
    match e.etat_de_l_element() {
        Some(EtatDeLElement::Refus(m)) => m,
        x => panic!("pas un refus : {x:?}"),
    }
}

/// **Ctrl + gauche choisit l'élément sous le curseur** — sa fiche s'ouvre et
/// l'inspecteur y va. Quelle que soit sa catégorie, sans changer d'outil :
/// on choisit ce qu'on VISE. Dans le vide, le choix se lâche, puis le vide
/// dit comment choisir.
#[test]
fn ctrl_gauche_choisit_l_element_vise_et_le_vide_le_lache() {
    let mut e = trois_elements(Outil::Mur);
    viser(&mut e, 8, 65, 0);
    e.choisir_element_vise();
    assert_eq!(choisi(&e), Some(2));
    assert!(e.montrer_element, "sa fiche passe devant");
    assert_eq!(
        e.message,
        "choisi : le mur n° 2 « Briques » — ses propriétés sont dans la fenêtre Élément"
    );
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::AJour));
    assert!(e.demande.is_none(), "choisir n'envoie rien");

    for (x, y, z, id) in [(21, 63, 1, 4), (4, 64, 0, 6)] {
        viser(&mut e, x, y, z);
        e.choisir_element_vise();
        assert_eq!(choisi(&e), Some(id));
    }
    assert_eq!(e.outil, Outil::Mur, "choisir ne change pas d'outil");

    e.vise.case = None;
    e.choisir_element_vise();
    assert_eq!(choisi(&e), None);
    assert_eq!(e.message, "plus d'élément choisi");
    e.choisir_element_vise();
    assert!(
        e.message.starts_with("aucun élément typé sous le curseur"),
        "{}",
        e.message
    );
    // Le plan de référence n'est pas un élément, même sur un mur.
    viser(&mut e, 8, 65, 0);
    e.vise.sur_le_plan = true;
    e.choisir_element_vise();
    assert_eq!(choisi(&e), None);
}

/// **Les champs attendent « Appliquer »**, comme ceux d'un type : la commande
/// porte EXACTEMENT les champs, « Rétablir » les rend au document, et un
/// décalage se compte depuis le document — deux réglages ne s'additionnent
/// pas. Un pas qui sortirait des coordonnées ne bouge rien.
#[test]
fn les_champs_de_l_element_attendent_appliquer() {
    let mut e = trois_elements(Outil::Mur);
    assert!(e.choisir_element(2));
    assert_eq!(action(e.demande_modifier_element()), None, "rien n'attend");
    champs(&mut e).regler_hauteur(66);
    e.decaler_element([3, -2]);
    e.decaler_element([1, 5]);
    assert_eq!(
        champs(&mut e).decalage(),
        Some([1, 5]),
        "depuis le document"
    );
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::Modifie));
    let attendu = ActionElement::Modifier {
        id: 2,
        type_id: 1,
        implantation: Implantation::Mur {
            points: vec![[1, 5], [11, 5]],
            ferme: false,
            base: 66,
        },
    };
    assert_eq!(action(e.demande_modifier_element()), Some(attendu));
    assert!(e.demande.is_none(), "l'état construit, le bouton envoie");

    e.message.clear();
    e.decaler_element([i32::MAX, 0]);
    assert_eq!(champs(&mut e).decalage(), Some([1, 5]), "rien n'a bougé");
    assert_eq!(
        e.message,
        "le mur ne va pas si loin : le tracé sortirait des coordonnées du monde"
    );
    // Jusqu'au bord exact, en revanche, il va.
    assert_eq!(champs(&mut e).decaler([i32::MIN, 0]), Ok(()));
    assert_eq!(champs(&mut e).decalage(), Some([i32::MIN, 0]));

    e.retablir_element();
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::AJour));
    assert_eq!(action(e.demande_modifier_element()), None);
    assert_eq!(
        action(e.demande_retirer_element()),
        Some(ActionElement::Supprimer { id: 2 })
    );

    // Sur l'autre axe aussi — la dalle va jusqu'à z = 4 : le tracé entier,
    // ou rien.
    assert!(e.choisir_element(4));
    e.decaler_element([0, i32::MAX]);
    assert_eq!(champs(&mut e).decalage(), Some([0, 0]), "rien n'a bougé");
    assert_eq!(
        e.message,
        "la dalle ne va pas si loin : le tracé sortirait des coordonnées du monde"
    );
}

/// Rechoisir l'élément choisi garde ce qu'on y a tapé ; en choisir un autre
/// l'oublie — et le dit, en bon français, quelle que soit la catégorie. Ce
/// qui n'attendait rien, ou qu'on garde, ne se dit pas oublié.
#[test]
fn rechoisir_garde_les_champs_et_changer_d_element_le_dit() {
    let mut e = trois_elements(Outil::Mur);
    e.choisir_element(2);
    // D'un élément à l'autre sans rien avoir tapé : rien n'est oublié.
    assert!(e.choisir_element(4));
    assert_eq!(
        e.message,
        "choisi : la dalle n° 4 « Plancher » — ses propriétés sont dans la fenêtre Élément"
    );
    e.choisir_element(2);
    champs(&mut e).regler_hauteur(70);
    e.montrer_element = false;
    assert!(e.choisir_element(2));
    assert_eq!(champs(&mut e).hauteur(), Some(70), "ce qu'on a tapé reste");
    assert_eq!(
        e.message, "choisi : le mur n° 2 « Briques » — ses propriétés sont dans la fenêtre Élément",
        "et le message ne le dit pas oublié"
    );
    assert!(e.montrer_element, "mais sa fiche repasse devant");

    assert!(e.choisir_element(4));
    assert_eq!(
        e.message,
        "choisi : la dalle n° 4 « Plancher » — les modifications non appliquées du mur n° 2 \
         « Briques » sont oubliées"
    );
    champs(&mut e).regler_hauteur(70);
    assert!(e.oublier_element_choisi());
    assert_eq!(
        e.message,
        "plus d'élément choisi — les modifications non appliquées de la dalle n° 4 « Plancher » \
         sont oubliées"
    );
    assert!(!e.oublier_element_choisi(), "plus rien à lâcher");
}

/// **Les champs suivent le document** quand rien n'attend — une annulation
/// qui remonte le mur se voit dans la fiche ; ce qu'on a tapé, si, attend
/// toujours, comparé au document NEUF. L'élément qui disparaît lâche le
/// choix, et le message le dit APRÈS ce que l'action disait.
#[test]
fn l_element_choisi_suit_le_document() {
    let mut e = trois_elements(Outil::Mur);
    e.choisir_element(2);
    publier(&mut e, 2, trois_types(), vec![mur_a(66), dalle_4()]);
    assert_eq!(champs(&mut e).hauteur(), Some(66), "rien n'attendait");
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::AJour));

    champs(&mut e).regler_hauteur(70);
    publier(&mut e, 3, trois_types(), vec![mur_a(64), dalle_4()]);
    assert_eq!(champs(&mut e).hauteur(), Some(70), "ce qu'on a tapé attend");
    assert_eq!(champs(&mut e).vu(), &mur_a(64), "comparé au document neuf");
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::Modifie));
    // Le document rejoint les champs : plus rien n'attend.
    publier(&mut e, 4, trois_types(), vec![mur_a(70), dalle_4()]);
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::AJour));

    e.message = "Retirer le mur n° 2 « Briques »".into();
    publier(&mut e, 5, trois_types(), vec![dalle_4()]);
    assert_eq!(choisi(&e), None);
    assert_eq!(
        e.message,
        "Retirer le mur n° 2 « Briques » · l'élément n° 2 n'est plus là — plus d'élément choisi"
    );
    // Sans compte rendu devant, la phrase est seule.
    e.choisir_element(4);
    e.message.clear();
    publier(&mut e, 6, trois_types(), vec![]);
    assert_eq!(
        e.message,
        "l'élément n° 4 n'est plus là — plus d'élément choisi"
    );

    // Un document qui bouge sous un déplacement en attente : l'écart peut
    // dépasser ce qu'un `i32` tient. Il s'affiche à la borne — jamais
    // retourné de l'autre côté du monde.
    publier(&mut e, 7, trois_types(), vec![dalle_4()]);
    assert!(e.choisir_element(4));
    assert_eq!(champs(&mut e).decaler([i32::MIN, 0]), Ok(()));
    let mut loin = dalle_4();
    if let Implantation::Dalle { points, .. } = &mut loin.implantation {
        points.iter_mut().for_each(|q| q[0] += 20);
    }
    publier(&mut e, 8, trois_types(), vec![loin]);
    assert_eq!(champs(&mut e).decalage(), Some([i32::MIN, 0]));
}

/// **Échap lâche l'élément choisi — après le geste en cours** : pendant un
/// tracé, il abandonne le tracé, pas ce qu'on regarde à côté.
#[test]
fn echap_abandonne_le_trace_avant_de_lacher_l_element() {
    let mut e = trois_elements(Outil::Mur);
    e.choisir_element(2);
    e.polyligne.points = vec![[0, 5]];
    assert!(e.abandonner());
    assert_eq!(e.message, "tracé abandonné");
    assert_eq!(choisi(&e), Some(2));
    assert!(e.abandonner());
    assert_eq!(choisi(&e), None);
    assert_eq!(e.message, "plus d'élément choisi");
}

/// On ne choisit que ce qu'on regarde : un élément d'une autre dimension, ou
/// absent, se refuse en le disant. Le navigateur, lui, montre ET choisit ;
/// un autre monde lâche le choix — ses numéros ne sont plus les nôtres.
#[test]
fn on_ne_choisit_que_ce_qu_on_regarde() {
    let mut e = trois_elements(Outil::Mur);
    let mut ailleurs = un_mur(7, 1, vec![[0, 0], [4, 0]]);
    ailleurs.dim = Dimension::Nether;
    publier(&mut e, 2, trois_types(), vec![mur_a(64), ailleurs]);
    assert!(!e.choisir_element(7));
    assert_eq!(e.message, "l'élément n° 7 est dans une autre dimension");
    assert!(!e.choisir_element(99));
    assert_eq!(e.message, "l'élément n° 99 n'est plus dans ce monde");
    assert_eq!(choisi(&e), None);

    e.aller_a(Destination::Element(2));
    assert_eq!(choisi(&e), Some(2));
    assert!(e.montrer_element);
    assert!(
        e.message
            .ends_with(" — choisi, sa fiche est dans la fenêtre Élément"),
        "{}",
        e.message
    );
    e.recadrer([0.0; 3], [8.0; 3], 1.0);
    assert_eq!(choisi(&e), None);
    assert!(!e.montrer_element);
}

/// **Ce que le moteur refuserait se dit AVANT d'envoyer**, par SA règle
/// (`verifier_modification`) — les phrases sont les siennes : un type d'une
/// autre catégorie, un type disparu, une ouverture qui ne tiendrait pas ou
/// qui changerait de mur ; puis l'emprise : un élément sorti du monde. Rien
/// ne part, et rien ne s'attend en ambre.
#[test]
fn la_fiche_refuse_ce_que_le_moteur_refuserait() {
    let mut e = trois_elements(Outil::Mur);
    e.choisir_element(2);
    champs(&mut e).type_id = 3;
    assert_eq!(refus(&e), "un mur ne se pose pas avec un type de dalle");
    assert_eq!(action(e.demande_modifier_element()), None);
    assert_eq!(e.emprise_en_attente(), None, "rien à dessiner en attente");
    champs(&mut e).type_id = 99;
    assert_eq!(refus(&e), "aucun type n° 99 dans le document");
    e.retablir_element();
    champs(&mut e).regler_hauteur(400);
    assert_eq!(
        refus(&e),
        "le mur sortirait des bornes du monde : rien à y dessiner"
    );
    assert_eq!(e.emprise_en_attente(), None);

    // La porte : glisser hors de son pan se refuse, la retourner non.
    e.choisir_element(6);
    assert_eq!(e.debuts_de_l_ouverture_choisie(), Some((1, 9)));
    // Les cases possibles sont celles du type TAPÉ : une porte double en a
    // une de moins, avant même qu'on applique.
    let mut avec_double = trois_types();
    avec_double.push(un_type(7, "Porte double", porte_de(Some("oak_door"), 2)));
    publier(
        &mut e,
        2,
        avec_double,
        vec![mur_a(64), dalle_4(), porte_6(4)],
    );
    champs(&mut e).type_id = 7;
    assert_eq!(e.debuts_de_l_ouverture_choisie(), Some((1, 8)));
    e.retablir_element();
    // Elle ne se DÉPLACE pas : son mur la porte, sa case la fait glisser.
    e.decaler_element([1, 0]);
    assert_eq!(
        e.message,
        "une ouverture ne se déplace pas : son mur la porte — sa case la fait glisser le long \
         du pan"
    );
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::AJour));
    let ouverture = |e: &mut Etat, f: &dyn Fn(&mut u64, &mut u32, &mut bool)| {
        if let Implantation::Ouverture {
            hote,
            debut,
            retourne,
            ..
        } = &mut champs(e).implantation
        {
            f(hote, debut, retourne);
        }
    };
    ouverture(&mut e, &|_, d, _| *d = 10);
    assert!(refus(&e).contains("ne tient pas"), "{}", refus(&e));
    ouverture(&mut e, &|_, d, _| *d = 9);
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::Modifie));
    e.retablir_element();
    ouverture(&mut e, &|_, _, r| *r = true);
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::Modifie));
    ouverture(&mut e, &|h, _, _| *h = 4);
    assert!(
        refus(&e).contains("reste dans son mur (n° 2)"),
        "{}",
        refus(&e)
    );
}

/// **La boîte d'arrivée suit les CHAMPS**, la boîte bleue le document : la
/// vue montre les deux, et seulement quand une modification attend.
#[test]
fn la_vue_montre_l_element_choisi_et_ou_il_irait() {
    use tf_app::scene::{contour_de_l_element_choisi, AMBRE_EN_ATTENTE, BLEU_ELEMENT_CHOISI};
    let mut e = trois_elements(Outil::Mur);
    assert!(contour_de_l_element_choisi(&e).sommets.is_empty());
    e.choisir_element(2);
    assert_eq!(e.emprise_en_attente(), None, "rien n'attend");
    let l = contour_de_l_element_choisi(&e);
    assert_eq!(l.len(), 12, "une boîte");
    let couleur = |(r, g, b): (u8, u8, u8)| tf_render::rgba(r, g, b, 255);
    assert!(l
        .sommets
        .iter()
        .all(|s| s.couleur == couleur(BLEU_ELEMENT_CHOISI)));
    let bornes = |l: &tf_render::Lignes, c: u32| {
        let p: Vec<[f32; 3]> = l
            .sommets
            .iter()
            .filter(|s| s.couleur == c)
            .map(|s| s.position)
            .collect();
        let m = |k: usize, f: fn(f32, f32) -> f32| p.iter().map(|q| q[k]).fold(p[0][k], f);
        (
            [m(0, f32::min), m(1, f32::min), m(2, f32::min)],
            [m(0, f32::max), m(1, f32::max), m(2, f32::max)],
        )
    };
    assert_eq!(
        bornes(&l, couleur(BLEU_ELEMENT_CHOISI)),
        ([0.0, 64.0, 0.0], [11.0, 68.0, 1.0]),
        "le mur : onze cases, quatre de haut"
    );
    champs(&mut e).regler_hauteur(70);
    e.decaler_element([2, 3]);
    let b = e.emprise_en_attente().expect("une modification attend");
    let l = contour_de_l_element_choisi(&e);
    assert_eq!(l.len(), 24, "les deux boîtes");
    let (min, max) = b.coins();
    assert_eq!(bornes(&l, couleur(AMBRE_EN_ATTENTE)), (min, max));
    assert_eq!((min, max), ([2.0, 70.0, 3.0], [13.0, 74.0, 4.0]));
}

/// **« Sur le niveau » suit la règle du tracé** : un mur et un toit partent
/// DU plan, une dalle pend dessous ; une ouverture n'a pas de niveau, son
/// mur la porte. Le niveau se nomme quand le plan en est un.
#[test]
fn sur_le_niveau_pose_comme_le_trace() {
    let mut e = trois_elements(Outil::Mur);
    for (c, attendu) in [
        (Categorie::Mur, Some(70)),
        (Categorie::Toit, Some(70)),
        (Categorie::Dalle, Some(69)),
        (Categorie::Ouverture, None),
    ] {
        assert_eq!(hauteur_sur_le_plan(c, 70), attendu, "{c:?}");
    }
    assert_eq!(
        hauteur_sur_le_plan(Categorie::Dalle, i32::MIN),
        Some(i32::MIN)
    );
    e.choisir_element(4);
    assert_eq!(
        e.niveau_pour_l_element(),
        Some((63, "« Niveau 0 »".to_string())),
        "le plan est au niveau 0, à 64"
    );
    e.plan.y = 70;
    assert_eq!(
        e.niveau_pour_l_element(),
        Some((69, "le plan (y = 70)".to_string()))
    );
    e.poser_l_element_sur_le_niveau();
    assert_eq!(champs(&mut e).hauteur(), Some(69));
    // Et c'est la hauteur qu'un tracé de dalle prendrait sur ce plan.
    e.choisir_outil(Outil::Dalle);
    e.polyligne.points = vec![[30, 0], [33, 0], [33, 3]];
    let c = e.finir_trace(true).expect("le tracé part");
    let Commande::Element(ActionElement::Tracer {
        implantation: Implantation::Dalle { haut, .. },
        ..
    }) = c
    else {
        panic!("pas une dalle : {c:?}");
    };
    assert_eq!(Some(haut), champs(&mut e).hauteur());
    e.choisir_element(6);
    assert_eq!(
        e.niveau_pour_l_element(),
        None,
        "une porte n'a pas de niveau"
    );
    e.poser_l_element_sur_le_niveau();
    assert_eq!(e.etat_de_l_element(), Some(EtatDeLElement::AJour));
}

/// « Prendre son type » prend le type du DOCUMENT — pas celui des champs —
/// et l'outil de sa catégorie.
#[test]
fn prendre_le_type_de_l_element_choisi() {
    let mut e = trois_elements(Outil::Mur);
    e.choisir_element(4);
    champs(&mut e).type_id = 1;
    e.prendre_type_de_l_element();
    assert_eq!(e.outil, Outil::Dalle);
    assert_eq!(e.type_dalle.id, Some(3));
    assert_eq!(champs(&mut e).type_id, 1, "les champs n'ont pas bougé");
}

// ── le pot de peinture ──────────────────────────────────────────────────────

/// Le pot en main, la souris sur le dessus d'un sol bâti en (10, 64, 10).
fn pot() -> Etat {
    let mut e = en_main(Outil::PotDePeinture);
    viser_face(&mut e, [10, 64, 10], [10, 65, 10]);
    e.bloc_tirage = "minecraft:glass".into();
    e.reglage_remplissage.portee = 4;
    e
}

/// Le geste du pot : son libellé, son opération, son départ, sa face, et
/// la boîte qu'il lira.
fn geste_du_pot(c: &Commande) -> (&str, &'static str, Valeur, Valeur, BBox) {
    match c {
        Commande::Geste {
            libelle,
            op,
            params,
            trace,
            ..
        } => {
            let (sel, forme) = trace.cases().expect("des cases");
            assert_eq!(forme, Forme::Boite, "le pot lit une BOÎTE");
            (
                libelle,
                op,
                params.get("depart").cloned().expect("un départ"),
                params.get("face").cloned().expect("une face"),
                sel,
            )
        }
        autre => panic!("un geste attendu, pas {autre:?}"),
    }
}

/// **Gauche remplit le vide DEVANT la face, droit remplace le bloc VISÉ** —
/// la portée autour du départ, la face visée pour le plan d'« à plat ».
#[test]
fn le_pot_part_devant_la_face_ou_du_bloc_vise() {
    use tf_world::selection::Direction;
    let mut e = pot();
    let c = e.remplir_ici(false).expect("un remplissage");
    let (libelle, op, depart, face, sel) = geste_du_pot(&c);
    assert_eq!(libelle, "Pot de peinture · volume");
    assert_eq!(op, "remplissage");
    assert_eq!(depart, Valeur::Vecteur([10, 65, 10]));
    assert_eq!(face, Valeur::Direction(Direction::PlusY));
    assert_eq!(sel, b([6, 61, 6], [14, 69, 14]));
    let Commande::Geste { params, .. } = &c else {
        unreachable!()
    };
    assert_eq!(params.get("bloc"), Some(&Valeur::texte("minecraft:glass")));
    assert_eq!(params.get("bord"), Some(&Valeur::texte("refuser")));
    // Le compte demandé dans la barre d'état part avec le geste.
    for compter in [true, false] {
        e.compter = compter;
        let c = e.remplir_ici(false).unwrap();
        assert!(matches!(c, Commande::Geste { compter: x, .. } if x == compter));
    }

    // Droit : le bloc visé lui-même.
    let c = e.remplir_ici(true).expect("un remplacement");
    let (_, _, depart, face, sel) = geste_du_pot(&c);
    assert_eq!(depart, Valeur::Vecteur([10, 64, 10]));
    assert_eq!(face, Valeur::Direction(Direction::PlusY));
    assert_eq!(sel, b([6, 60, 6], [14, 68, 14]));

    // Sur le flanc ouest d'un mur, la face regarde vers l'ouest.
    viser_face(&mut e, [10, 64, 10], [9, 64, 10]);
    e.reglage_remplissage.etendue = tf_ops::remplissage::Etendue::APlat;
    let c = e.remplir_ici(false).unwrap();
    let (libelle, _, depart, face, _) = geste_du_pot(&c);
    assert_eq!(libelle, "Pot de peinture · à plat");
    assert_eq!(depart, Valeur::Vecteur([9, 64, 10]));
    assert_eq!(face, Valeur::Direction(Direction::MoinsX));
}

/// **Le pot refuse le vide, ne remplace pas le plan, et ne sort pas du
/// monde** — chaque refus DIT pourquoi, et n'envoie rien.
#[test]
fn le_pot_refuse_le_vide_le_plan_et_le_dehors_du_monde() {
    use tf_world::selection::Direction;
    let mut e = pot();
    e.vise.case = None;
    e.vise.pose = None;
    assert!(e.remplir_ici(false).is_none());
    assert!(e.message.contains("viser une face"), "{}", e.message);
    assert!(e.remplir_ici(true).is_none());
    assert!(e.message.contains("viser une face"), "{}", e.message);

    // Sur le plan de référence, il y a du vide à remplir, posé sur le plan
    // — la face regarde vers le haut —, et rien à remplacer.
    let mut e = pot();
    e.vise.sur_le_plan = true;
    let c = e.remplir_ici(false).expect("le vide posé sur le plan");
    assert_eq!(geste_du_pot(&c).3, Valeur::Direction(Direction::PlusY));
    assert!(e.remplir_ici(true).is_none());
    assert!(e.message.contains("plan de référence"), "{}", e.message);

    // Au-dessus du plafond du monde.
    let mut e = pot();
    let haut = e.hauteur_du_monde().max_y;
    viser_face(&mut e, [10, haut, 10], [10, haut + 1, 10]);
    assert!(e.remplir_ici(false).is_none());
    assert!(e.message.contains("hors du monde"), "{}", e.message);
    assert!(
        e.remplir_ici(true).is_some(),
        "le bloc visé, lui, est dedans"
    );
}

/// **La portée ne se montre qu'avec le pot en main**, autour de la case où
/// le clic gauche partirait — et c'est la boîte que le geste lira.
#[test]
fn la_portee_du_pot_ne_se_montre_qu_avec_son_outil() {
    let mut e = pot();
    let portee = e.portee_du_pot().expect("la portée");
    let c = e.remplir_ici(false).unwrap();
    assert_eq!(geste_du_pot(&c).4, portee);
    e.choisir_outil(Outil::Peindre);
    assert_eq!(e.portee_du_pot(), None);
    e.choisir_outil(Outil::PotDePeinture);
    e.choisir_selection(OutilSelection::Boite);
    assert_eq!(e.portee_du_pot(), None, "un outil de sélection en main");
    e.choisir_outil(Outil::PotDePeinture);
    e.choisir_mode(Mode::Conception);
    assert_eq!(e.portee_du_pot(), None, "l'autre mode");
}

/// **Une fuite se MARQUE, une écriture l'efface** — un nouveau remplissage
/// aussi, et Échap ; un échec qui n'est pas une fuite la laisse.
#[test]
fn une_fuite_se_marque_et_s_efface() {
    use tf_app::moteur::Reponse;
    use tf_ops::remplissage::Sortie;
    use tf_world::selection::Direction;
    let mut e = pot();
    let fuite = Reponse::Fuite {
        texte: "fuite".into(),
        case: BlockPos::new(3, 4, 5),
        sortie: Direction::MoinsZ,
    };
    let marque = Some(Sortie {
        case: BlockPos::new(3, 4, 5),
        direction: Direction::MoinsZ,
    });
    e.suivre_fuite(&fuite);
    assert_eq!(e.fuite, marque);
    e.suivre_fuite(&Reponse::Echec("autre chose".into()));
    e.suivre_fuite(&Reponse::Note("une note".into()));
    assert_eq!(e.fuite, marque, "ce qui n'écrit rien ne bouche rien");

    let fait = Reponse::Fait {
        op: "Poser".into(),
        resume: String::new(),
        bornes: None,
        zones: Vec::new(),
    };
    e.suivre_fuite(&fait);
    assert_eq!(
        e.fuite, None,
        "le monde a changé : le passage est peut-être bouché"
    );
    for r in [
        Reponse::Defait {
            label: "Poser".into(),
            bornes: None,
            zones: Vec::new(),
        },
        Reponse::Refait {
            label: "Poser".into(),
            bornes: None,
            zones: Vec::new(),
        },
    ] {
        e.suivre_fuite(&fuite);
        e.suivre_fuite(&r);
        assert_eq!(e.fuite, None, "{r:?}");
    }

    e.suivre_fuite(&fuite);
    assert!(e.remplir_ici(false).is_some());
    assert_eq!(e.fuite, None, "un autre remplissage part");

    e.suivre_fuite(&fuite);
    assert!(e.abandonner());
    assert_eq!(e.fuite, None);
    assert!(e.message.contains("fuite"), "{}", e.message);
}

/// **La fuite se marque en ROUGE, avec son sens** — un contour un peu plus
/// grand que la case, pour ne pas se confondre avec celui du bloc visé, et
/// un trait d'un bloc et demi qui part de son centre vers le DEHORS ; la
/// portée, pâle, exactement sur les cases qu'elle lira.
#[test]
fn la_fuite_se_marque_en_rouge_avec_son_sens() {
    use tf_app::scene::{portee_et_fuite, ROUGE_FUITE};
    use tf_ops::remplissage::Sortie;
    use tf_world::selection::DIRECTIONS;
    assert!(portee_et_fuite(None, None).sommets.is_empty());
    let (r, g, bl) = ROUGE_FUITE;
    let rouge = tf_render::rgba(r, g, bl, 255);
    for direction in DIRECTIONS {
        let f = Sortie {
            case: BlockPos::new(3, -2, 7),
            direction,
        };
        let l = portee_et_fuite(None, Some(f));
        assert_eq!(l.sommets.len(), 24 + 2, "douze arêtes et un trait");
        assert!(l.sommets.iter().all(|s| s.couleur == rouge));
        // Le contour enveloppe la case, d'un peu — moins d'un dixième.
        for s in &l.sommets[..24] {
            for (k, (bas, v)) in [3.0f32, -2.0, 7.0].into_iter().zip(s.position).enumerate() {
                let ecart = (v - bas).min(bas + 1.0 - v);
                assert!(
                    (-0.1..0.0).contains(&ecart),
                    "{direction:?} axe {k} : {v} n'est ni juste dehors ni sur un bord"
                );
            }
        }
        // Le trait : du centre de la case, vers la sortie.
        let pas = direction.pas();
        let centre = [3.5f32, -1.5, 7.5];
        assert_eq!(l.sommets[24].position, centre);
        let bout = [0, 1, 2].map(|k| centre[k] + 1.5 * pas[k] as f32);
        assert_eq!(l.sommets[25].position, bout, "{direction:?}");
    }

    let portee = b([-4, 60, 2], [4, 68, 10]);
    let l = portee_et_fuite(Some(portee), None);
    assert_eq!(l.sommets.len(), 24);
    let alpha = |c: u32| c >> 24;
    assert!(l.sommets.iter().all(|s| alpha(s.couleur) < 128), "pâle");
    let (min, max) = portee.coins();
    for s in &l.sommets {
        for k in 0..3 {
            assert!(
                s.position[k] == min[k] || s.position[k] == max[k],
                "{:?} hors des coins de la portée",
                s.position
            );
        }
    }
}

// ── le tampon ───────────────────────────────────────────────────────────────

/// Le tampon en main, la souris sur le DESSUS d'un bloc.
fn tampon_en_main() -> Etat {
    let mut e = etat();
    e.agir(Action::Outil(Outil::Tampon));
    assert_eq!(
        (e.mode, e.outil_en_main()),
        (Mode::Edition, Some(Outil::Tampon))
    );
    viser_face(&mut e, [10, 64, 10], [10, 65, 10]);
    e
}

fn presse(taille: [u32; 3], version: u64) -> tf_app::moteur::PressePapiers {
    tf_app::moteur::PressePapiers {
        taille: Some(taille),
        source: "porte.schem".into(),
        version,
        ..Default::default()
    }
}

fn plan_de_bibliotheque(relatif: &str) -> tf_app::bibliotheque::Plan {
    tf_app::bibliotheque::Plan {
        relatif: relatif.into(),
        chemin: std::path::Path::new("/plans").join(relatif),
        octets: 0,
        modifie: std::time::SystemTime::UNIX_EPOCH,
    }
}

/// **Ce que l'aperçu montre est ce que le clic envoie** — clic après clic,
/// l'orientation tirée change, la boîte suit, et le fil recalculerait la
/// même boîte sur la même taille. Chaque pose passe au tirage SUIVANT ; la
/// souris qui bouge déplace la boîte sans rien retirer au sort.
#[test]
fn ce_que_l_apercu_du_tampon_montre_est_ce_que_le_clic_envoie() {
    use tf_world::selection::Direction;
    let mut e = tampon_en_main();
    e.suivre_presse(presse([3, 2, 5], 1));
    e.seed = 42;
    e.reglage_tampon.tourner = true;
    let mut vues = std::collections::HashSet::new();
    for _ in 0..24 {
        let apercu = e.pose_du_tampon().expect("de quoi poser");
        assert_eq!(e.contour_d_arrivee(), Some(apercu.boite));
        let tirage = e.reglage_tampon.tirage;
        let Some(Commande::Tamponner {
            plan,
            pose,
            face,
            transfo,
            avec_air,
        }) = e.tamponner_ici()
        else {
            panic!("une pose du tampon")
        };
        assert_eq!(
            (plan, pose, face),
            (None, BlockPos::new(10, 65, 10), Direction::PlusY)
        );
        assert_eq!(transfo, apercu.transfo);
        assert!(!avec_air, "l'air ne se pose pas sans qu'on le demande");
        assert_eq!(
            tf_app::tampon::boite(
                pose,
                face,
                tf_app::tampon::taille_orientee([3, 2, 5], transfo)
            ),
            Some(apercu.boite),
            "le fil pose où l'aperçu le montre"
        );
        assert_eq!(e.reglage_tampon.tirage, tirage + 1);
        vues.insert(transfo);
    }
    assert_eq!(
        vues.len(),
        4,
        "les quatre quarts de tour, et rien d'autre : {vues:?}"
    );
    e.reglage_tampon.avec_air = true;
    assert!(
        matches!(
            e.tamponner_ici(),
            Some(Commande::Tamponner { avec_air: true, .. })
        ),
        "« poser aussi l'air » part avec la pose"
    );
    let avant = e.pose_du_tampon().unwrap();
    viser_face(&mut e, [30, 70, -4], [31, 70, -4]);
    let apres = e.pose_du_tampon().unwrap();
    assert_eq!((apres.transfo, apres.taille), (avant.transfo, avant.taille));
    assert_eq!(apres.face, Direction::PlusX);
    assert_ne!(apres.boite, avant.boite);
}

/// **Le clic droit tire autre chose, Ctrl + droit revient** — ce n'est qu'un
/// numéro, et revenir redonne exactement ce qu'on avait vu, au bout des
/// entiers compris.
#[test]
fn le_clic_droit_du_tampon_tire_autre_chose_et_ctrl_revient() {
    let mut e = tampon_en_main();
    e.suivre_presse(presse([3, 2, 5], 1));
    e.reglage_tampon.tourner = true;
    e.reglage_tampon.retourner = true;
    let vu = e.pose_du_tampon().unwrap();
    e.autre_tirage(false);
    assert_eq!(e.reglage_tampon.tirage, 1);
    let suivant = e.pose_du_tampon().unwrap();
    assert_eq!(e.message, format!("tampon : {}", suivant.decrire()));
    assert!(
        e.message.starts_with("tampon : « porte.schem », "),
        "{}",
        e.message
    );
    e.autre_tirage(true);
    assert_eq!(e.pose_du_tampon(), Ok(vu));
    e.autre_tirage(true);
    assert_eq!(e.reglage_tampon.tirage, u32::MAX, "pas de débordement");
    assert!(e.tamponner_ici().is_some());
    assert_eq!(e.reglage_tampon.tirage, 0);
}

/// **Sans hasard, le tampon pose dans l'orientation qu'on a choisie** —
/// Ctrl+R la tourne comme celle d'un collage, et la boîte s'échange ; avec
/// le hasard, l'orientation est tirée, et Ctrl+R DIT qu'il attendra.
#[test]
fn sans_hasard_le_tampon_prend_l_orientation_en_main() {
    use tf_blocks::Transfo;
    let mut e = tampon_en_main();
    e.suivre_presse(presse([3, 2, 5], 1));
    e.agir(Action::Tourner);
    assert_eq!(e.orientation, Some(Transfo::Rot90));
    assert_eq!(e.message, "orientation de la pose : quart de tour");
    for t in 0..10 {
        e.reglage_tampon.tirage = t;
        let p = e.pose_du_tampon().unwrap();
        assert_eq!(p.transfo, Some(Transfo::Rot90));
        assert_eq!(p.boite.size(), (5, 2, 3));
    }
    e.reglage_tampon.retourner = true;
    e.agir(Action::Tourner);
    assert_eq!(e.orientation, Some(Transfo::Rot180));
    assert!(e.message.contains("gardée pour plus tard"), "{}", e.message);
    let tirees: std::collections::HashSet<_> = (0..60)
        .map(|t| {
            e.reglage_tampon.tirage = t;
            e.pose_du_tampon().unwrap().transfo
        })
        .collect();
    assert_eq!(
        tirees,
        [None, Some(Transfo::MiroirX), Some(Transfo::MiroirZ)]
            .into_iter()
            .collect(),
        "retourner tire les miroirs, et ne tourne jamais"
    );
}

/// **La pose se dit en mots** — le plan, l'orientation, la boîte
/// d'ARRIVÉE : un quart de tour échange la largeur et la profondeur. La
/// fiche et la barre d'état l'écrivent telle quelle.
#[test]
fn la_pose_du_tampon_se_dit_en_mots() {
    use tf_blocks::Transfo::*;
    let mut e = tampon_en_main();
    e.suivre_presse(presse([3, 2, 5], 1));
    for (transfo, phrase) in [
        (None, "« porte.schem », telle quelle — 3 × 2 × 5"),
        (Some(Rot90), "« porte.schem », quart de tour — 5 × 2 × 3"),
        (Some(Rot180), "« porte.schem », demi-tour — 3 × 2 × 5"),
        (
            Some(Rot270),
            "« porte.schem », trois quarts de tour — 5 × 2 × 3",
        ),
        (
            Some(MiroirX),
            "« porte.schem », miroir est-ouest — 3 × 2 × 5",
        ),
        (
            Some(MiroirZ),
            "« porte.schem », miroir nord-sud — 3 × 2 × 5",
        ),
    ] {
        e.orientation = transfo;
        assert_eq!(e.pose_du_tampon().unwrap().decrire(), phrase);
    }
}

/// **Les plans de la bibliothèque passent au tampon par le fil** — en
/// prendre un demande au fil la liste ENTIÈRE, et le tampon passe aux plans ;
/// tant que le fil n'a pas lu un plan, son tirage attend et le dit ; un plan
/// qui ne se lit pas le dit au tirage qui le désigne, sans rien envoyer.
#[test]
fn le_tampon_prend_ses_plans_dans_la_bibliotheque() {
    let mut e = tampon_en_main();
    let (chene, bouleau) = (
        plan_de_bibliotheque("arbres/chene.schem"),
        plan_de_bibliotheque("arbres/bouleau.litematic"),
    );
    e.ajouter_au_tampon(&chene);
    assert_eq!(e.reglage_tampon.source, tf_app::tampon::Source::Plans);
    assert_eq!(e.message, "« chene » dans le tampon");
    assert!(matches!(
        e.demande.take(),
        Some(Commande::ChargerPlans { chemins }) if chemins == [chene.chemin.clone()]
    ));
    e.ajouter_au_tampon(&chene);
    assert_eq!(e.message, "« chene » : déjà dans le tampon");
    assert!(e.demande.is_none(), "rien de neuf à lire");
    e.ajouter_au_tampon(&bouleau);
    assert!(matches!(
        e.demande.take(),
        Some(Commande::ChargerPlans { chemins })
            if chemins == [chene.chemin.clone(), bouleau.chemin.clone()]
    ));
    let attente = e.pose_du_tampon().unwrap_err();
    assert!(attente.ends_with(" : en cours de lecture"), "{attente}");
    assert!(e.tamponner_ici().is_none());
    assert_eq!(e.message, attente);
    assert_eq!(e.reglage_tampon.tirage, 0, "rien posé, rien tiré");

    let illisible = "« bouleau.litematic » : illisible".to_string();
    e.recevoir_plans(vec![
        (chene.chemin.clone(), Ok([3, 7, 3])),
        (bouleau.chemin.clone(), Err(illisible.clone())),
    ]);
    assert_eq!(e.message, illisible);
    let (mut chenes, mut refus) = (0, 0);
    for t in 0..40 {
        e.reglage_tampon.tirage = t;
        match e.pose_du_tampon() {
            Ok(p) => {
                assert_eq!((p.nom.as_str(), p.taille), ("chene", [3, 7, 3]));
                assert_eq!(p.plan.as_ref(), Some(&chene.chemin));
                let Some(Commande::Tamponner { plan, .. }) = e.tamponner_ici() else {
                    panic!("une pose")
                };
                assert_eq!(plan, Some(chene.chemin.clone()));
                chenes += 1;
            }
            Err(m) => {
                assert_eq!(m, illisible);
                refus += 1;
            }
        }
    }
    assert!(chenes > 5 && refus > 5, "{chenes} chênes, {refus} refus");
    e.reglage_tampon.plans[1].poids = tf_app::tampon::POIDS_MAX;
    e.reglage_tampon.plans[0].poids = 1;
    let refus = (0..200)
        .filter(|&t| {
            e.reglage_tampon.tirage = t;
            e.pose_du_tampon().is_err()
        })
        .count();
    assert!(refus > 150, "neuf fois plus de bouleaux : {refus} sur 200");

    e.retirer_du_tampon(2);
    assert_eq!(e.reglage_tampon.plans.len(), 2, "hors de la liste : rien");
    assert!(e.demande.is_none());
    e.retirer_du_tampon(0);
    assert_eq!(e.message, "« chene » retiré du tampon");
    assert!(matches!(
        e.demande.take(),
        Some(Commande::ChargerPlans { chemins }) if chemins == [bouleau.chemin.clone()]
    ));
    e.retirer_du_tampon(0);
    let vide = e.pose_du_tampon().unwrap_err();
    assert!(vide.starts_with("aucun plan dans le tampon"), "{vide}");
}

/// **Le tampon dit pourquoi il ne pose rien** — un presse-papiers vide,
/// rien sous le curseur, une boîte qui ne tiendrait pas — et sur le plan de
/// référence, il pose DESSUS.
#[test]
fn le_tampon_dit_pourquoi_il_ne_pose_rien() {
    use tf_world::selection::Direction;
    let mut e = tampon_en_main();
    let vide = e.pose_du_tampon().unwrap_err();
    assert!(vide.starts_with("le presse-papiers est vide"), "{vide}");
    assert!(e.tamponner_ici().is_none());
    assert_eq!(e.message, vide);
    e.suivre_presse(presse([3, 2, 5], 1));
    e.vise.case = None;
    e.vise.pose = None;
    assert_eq!(e.pose_du_tampon(), Err("rien sous le curseur".into()));
    e.vise.pose = Some(BlockPos::new(0, 0, 0));
    e.vise.sur_le_plan = true;
    assert_eq!(e.pose_du_tampon().unwrap().face, Direction::PlusY);
    viser_face(&mut e, [0, i32::MAX - 1, 0], [0, i32::MAX, 0]);
    assert_eq!(
        e.pose_du_tampon(),
        Err("« porte.schem » ne tient pas ici".into())
    );
}

/// **Un presse-papiers neuf garde le tampon en main** — ce qu'on vient de
/// copier ou d'importer, c'est pour le semer : le tampon le prend pour
/// source. Tout autre outil passe au collage, comme avant.
#[test]
fn un_presse_papiers_neuf_garde_le_tampon_en_main() {
    let mut e = tampon_en_main();
    e.reglage_tampon.source = tf_app::tampon::Source::Plans;
    e.suivre_presse(presse([3, 2, 5], 1));
    assert_eq!(e.outil, Outil::Tampon);
    assert_eq!(e.reglage_tampon.source, tf_app::tampon::Source::Presse);
    e.agir(Action::Outil(Outil::Poser));
    e.suivre_presse(presse([3, 2, 5], 2));
    assert_eq!(
        (e.mode, e.outil_en_main()),
        (Mode::Edition, Some(Outil::Coller))
    );
    // Un outil de sélection en main, le tampon retenu ne garde rien : le
    // collage passe. Au Dessin de même, et Coller fait passer au Monde.
    let mut e = tampon_en_main();
    e.choisir_selection(OutilSelection::Boite);
    e.suivre_presse(presse([3, 2, 5], 1));
    assert_eq!(
        (e.mode, e.outil_en_main()),
        (Mode::Edition, Some(Outil::Coller))
    );
    let mut e = tampon_en_main();
    e.choisir_outil(Outil::Mur);
    e.suivre_presse(presse([3, 2, 5], 1));
    assert_eq!(
        (e.mode, e.outil_en_main()),
        (Mode::Edition, Some(Outil::Coller))
    );
}

/// **Le repère du tampon se dessine avec le tampon, et sur sa pose** — deux
/// traits ambrés, le L de `tampon::repere` posé sur la boîte de l'aperçu ;
/// rien avec un autre outil, rien quand il n'y a rien à poser.
#[test]
fn le_repere_du_tampon_se_dessine_sur_sa_pose() {
    use tf_app::scene::{repere_du_tampon, COULEURS_D_AXE};
    let mut e = tampon_en_main();
    assert!(
        repere_du_tampon(&e).sommets.is_empty(),
        "presse-papiers vide"
    );
    e.suivre_presse(presse([3, 2, 5], 1));
    e.reglage_tampon.tourner = true;
    e.reglage_tampon.retourner = true;
    // Les axes du PLAN, aux couleurs de SketchUp : x rouge, z bleu.
    let couleur = |(r, g, b): (u8, u8, u8)| tf_render::rgba(r, g, b, 255);
    let (rouge, bleu) = (couleur(COULEURS_D_AXE[0]), couleur(COULEURS_D_AXE[2]));
    for t in 0..12 {
        e.reglage_tampon.tirage = t;
        let p = e.pose_du_tampon().unwrap();
        let [coin, long, court] = tf_app::tampon::repere(p.boite, p.taille, p.transfo).unwrap();
        let l = repere_du_tampon(&e);
        assert_eq!(segments_de(&l), [(coin, long), (coin, court)], "tirage {t}");
        let couleurs: Vec<u32> = l.sommets.iter().map(|s| s.couleur).collect();
        assert_eq!(couleurs, [rouge, rouge, bleu, bleu], "tirage {t}");
    }
    e.agir(Action::Outil(Outil::Coller));
    assert!(
        repere_du_tampon(&e).sommets.is_empty(),
        "pas le tampon en main"
    );
}

// ── la nomenclature ─────────────────────────────────────────────────────────

/// Un relevé tel que le fil le rendrait.
fn releve(etats: &[(&str, u64)], presse: Option<u64>) -> tf_app::moteur::Releve {
    tf_app::moteur::Releve::depuis(
        "la sélection".into(),
        tf_ops::recensement::Recensement {
            etats: etats.iter().map(|&(k, n)| (k.to_string(), n)).collect(),
            sections: [1, 0, 0],
            chunks_absents: 0,
        },
        presse,
    )
}

/// Le numéro d'une demande de nomenclature.
fn numero_de(c: Option<Commande>) -> u64 {
    match c {
        Some(Commande::Recenser { numero, .. }) => numero,
        c => panic!("une demande de nomenclature, pas {c:?}"),
    }
}

/// Demande la nomenclature de la sélection, et la reçoit.
fn recenser_la_selection(e: &mut Etat) {
    let n = numero_de(e.demande_nomenclature_de_la_selection());
    e.recevoir_nomenclature(n, Ok(releve(&[("minecraft:stone", 3)], None)));
}

/// **Une nomenclature ne part que s'il y a de quoi recenser**, et sinon le
/// DIT ; chaque demande porte un numéro neuf, et ce qu'elle recense : la
/// sélection sous sa FORME — des cases restent des cases —, ou le
/// presse-papiers.
#[test]
fn une_nomenclature_ne_part_que_s_il_y_a_de_quoi_recenser() {
    use tf_app::moteur::ARecenser;
    let mut e = etat();
    assert!(e.demande_nomenclature_de_la_selection().is_none());
    assert_eq!(e.message, "rien à recenser : aucune sélection");
    assert!(e.demande_nomenclature_du_presse_papiers().is_none());
    assert!(
        e.message
            .starts_with("rien à recenser : le presse-papiers est vide"),
        "{}",
        e.message
    );
    assert_eq!(e.nomenclature.numero, 0, "rien n'est parti");

    e.poser_cases(Some(en_l()));
    let c = e.demande_nomenclature_de_la_selection();
    let Some(Commande::Recenser {
        numero: 1,
        quoi:
            ARecenser::Selection {
                sel,
                forme: Forme::Cases(cases),
            },
    }) = c
    else {
        panic!("la sélection en cases, n° 1 : {c:?}")
    };
    assert_eq!(sel, b([0, 0, 0], [1, 0, 1]));
    assert!(*cases == en_l(), "les trois cases, pas leur boîte");
    e.suivre_presse(presse([2, 1, 2], 5));
    let c = e.demande_nomenclature_du_presse_papiers();
    assert!(
        matches!(
            c,
            Some(Commande::Recenser {
                numero: 2,
                quoi: ARecenser::PressePapiers
            })
        ),
        "{c:?}"
    );
}

/// **Seule la DERNIÈRE nomenclature demandée se montre, et une fois.** Deux
/// demandes peuvent être en vol : la plus ancienne, arrivée après — avant ou
/// après la plus récente —, décrirait une sélection qu'on a quittée ; une
/// seconde réponse au même numéro ne recense plus rien de demandé.
#[test]
fn seule_la_derniere_nomenclature_demandee_se_montre() {
    let mut e = etat();
    e.poser_cases(Some(en_l()));
    let un = numero_de(e.demande_nomenclature_de_la_selection());
    let deux = numero_de(e.demande_nomenclature_de_la_selection());
    assert_eq!((un, deux), (1, 2));
    e.message = "avant".into();
    let ancien = releve(&[("minecraft:stone", 3)], None);
    e.recevoir_nomenclature(un, Ok(ancien.clone()));
    assert!(
        e.nomenclature.releve.is_none(),
        "la première arrive trop tard"
    );
    assert_eq!(e.message, "avant");
    assert!(
        !e.nomenclature.montrer,
        "ce qui ne se montre pas ne fait pas défiler"
    );

    let r = releve(&[("minecraft:dirt", 2), ("minecraft:air", 1)], None);
    e.recevoir_nomenclature(deux, Ok(r.clone()));
    assert_eq!(e.nomenclature.releve.as_deref(), Some(&r));
    assert_eq!(e.message, r.texte());
    assert!(
        e.nomenclature.montrer,
        "la liste qui arrive allonge la section : l'inspecteur l'y ramène"
    );
    e.nomenclature.montrer = false;
    e.recevoir_nomenclature(un, Ok(ancien.clone()));
    e.recevoir_nomenclature(deux, Ok(ancien.clone()));
    assert_eq!(
        e.nomenclature.releve.as_deref(),
        Some(&r),
        "ni l'ancienne, ni une seconde réponse"
    );
    assert!(
        !e.nomenclature.montrer,
        "ni l'une ni l'autre ne fait défiler"
    );

    // **Un relevé raté revient sous son numéro** : il le DIT, la demande
    // retombe — plus rien n'est « en cours » —, et la liste d'avant reste à
    // l'écran avec ce qu'elle recensait.
    let trois = numero_de(e.demande_nomenclature_de_la_selection());
    e.occupe = true;
    assert!(e.nomenclature_en_cours(), "demandé, le fil au travail");
    e.recevoir_nomenclature(deux, Ok(r.clone()));
    assert!(
        e.nomenclature_en_cours(),
        "une ancienne réponse ne la sert pas"
    );
    e.recevoir_nomenclature(trois, Err("nomenclature : région illisible".into()));
    assert!(!e.nomenclature_en_cours(), "servie, même ratée");
    assert_eq!(e.message, "nomenclature : région illisible");
    assert_eq!(
        e.nomenclature.releve.as_deref(),
        Some(&r),
        "celle d'avant reste"
    );
    assert!(!e.nomenclature.montrer, "rien de neuf à montrer");
    assert_eq!(
        e.nomenclature_perimee(),
        None,
        "elle recense toujours la même"
    );
    e.recevoir_nomenclature(trois, Ok(ancien.clone()));
    assert_eq!(
        e.nomenclature.releve.as_deref(),
        Some(&r),
        "une seconde réponse au numéro raté ne sert plus rien"
    );
    // Une commande qui PANIQUE rend un échec anonyme, jamais sous le
    // numéro : sans travail en cours, rien ne se dit « en cours ».
    let quatre = numero_de(e.demande_nomenclature_de_la_selection());
    assert!(e.nomenclature_en_cours());
    e.occupe = false;
    assert!(
        !e.nomenclature_en_cours(),
        "{quatre} : le fil ne travaille plus"
    );
}

/// **Changer de monde oublie la nomenclature** — et une réponse encore en
/// vol pour l'ancien monde ne se montre JAMAIS : ni tout de suite, ni après
/// une demande neuve, qui prend un numéro qu'aucune demande de l'ancien
/// monde n'a porté.
#[test]
fn changer_de_monde_oublie_la_nomenclature() {
    let mut e = etat();
    e.poser_cases(Some(en_l()));
    recenser_la_selection(&mut e);
    assert!(e.nomenclature.releve.is_some());
    let en_vol = numero_de(e.demande_nomenclature_de_la_selection());
    e.recadrer([0.0; 3], [16.0; 3], 1.0);
    assert!(e.nomenclature.releve.is_none(), "l'ancien relevé s'efface");
    assert_eq!(e.nomenclature_perimee(), None);
    let ancienne = releve(&[("minecraft:stone", 3)], None);
    e.recevoir_nomenclature(en_vol, Ok(ancienne.clone()));
    assert!(e.nomenclature.releve.is_none(), "arrivée tout de suite");

    e.poser_cases(Some(en_l()));
    let neuf = numero_de(e.demande_nomenclature_de_la_selection());
    assert!(
        neuf > en_vol,
        "un numéro jamais porté : {neuf} après {en_vol}"
    );
    e.recevoir_nomenclature(en_vol, Ok(ancienne));
    assert!(
        e.nomenclature.releve.is_none(),
        "arrivée après la demande neuve"
    );
    let r = releve(&[("minecraft:dirt", 1)], None);
    e.recevoir_nomenclature(neuf, Ok(r.clone()));
    assert_eq!(e.nomenclature.releve.as_deref(), Some(&r));
}

/// **Une nomenclature dit quand elle ne décrit plus ce qu'elle recense** —
/// sans disparaître : la sélection a changé (sa boîte OU sa forme, ou il n'y
/// en a plus), le monde a été écrit, le presse-papiers n'est plus le même.
/// Revenue à la même sélection, elle redevient juste ; un nouveau relevé
/// efface la marque. Le presse-papiers garde sa propre copie : écrire le
/// monde ne le change pas.
#[test]
fn une_nomenclature_dit_quand_elle_est_perimee() {
    use tf_app::moteur::Reponse;
    let mut e = etat();
    assert_eq!(e.nomenclature_perimee(), None, "rien d'affiché");
    e.poser_cases(Some(en_l()));
    let n = numero_de(e.demande_nomenclature_de_la_selection());
    assert_eq!(e.nomenclature_perimee(), None, "rien de reçu");
    e.recevoir_nomenclature(n, Ok(releve(&[("minecraft:stone", 3)], None)));
    assert_eq!(e.nomenclature_perimee(), None);

    let change = Some("la sélection a changé depuis");
    let boite = e.selection.boite().unwrap();
    e.poser_cases(Some(Ensemble::depuis_boite(&boite)));
    assert_eq!(e.selection.boite(), Some(boite), "la même boîte…");
    assert_eq!(e.nomenclature_perimee(), change, "… une autre forme");
    e.poser_cases(Some(en_l()));
    assert_eq!(e.nomenclature_perimee(), None, "revenue à la même");
    viser(&mut e, 9, 9, 9);
    assert!(e.poser_coin(true));
    assert_eq!(e.nomenclature_perimee(), change, "une autre boîte");
    e.poser_cases(None);
    assert_eq!(e.nomenclature_perimee(), change, "plus de sélection");
    e.poser_cases(Some(en_l()));

    let zone = b([0, 0, 0], [1, 1, 1]);
    for r in [
        Reponse::Note("lu".into()),
        Reponse::Rien("rien à faire".into()),
        Reponse::Echec("non".into()),
    ] {
        e.suivre_nomenclature(&r);
        assert_eq!(e.nomenclature_perimee(), None, "{r:?} n'écrit rien");
    }
    let ecrit = Some("le monde a changé depuis");
    for r in [
        Reponse::Fait {
            op: "poser".into(),
            resume: String::new(),
            bornes: Some(zone),
            zones: vec![zone],
        },
        Reponse::Defait {
            label: "Poser".into(),
            bornes: Some(zone),
            zones: vec![zone],
        },
        Reponse::Refait {
            label: "Poser".into(),
            bornes: Some(zone),
            zones: vec![zone],
        },
    ] {
        recenser_la_selection(&mut e);
        assert_eq!(e.nomenclature_perimee(), None);
        e.suivre_nomenclature(&r);
        assert_eq!(e.nomenclature_perimee(), ecrit, "{r:?}");
    }
    viser(&mut e, 9, 9, 9);
    assert!(e.poser_coin(true));
    assert_eq!(e.nomenclature_perimee(), change, "la sélection d'abord");
    recenser_la_selection(&mut e);
    assert_eq!(e.nomenclature_perimee(), None, "un nouveau relevé efface");

    e.suivre_presse(presse([2, 1, 2], 5));
    let n = numero_de(e.demande_nomenclature_du_presse_papiers());
    e.recevoir_nomenclature(n, Ok(releve(&[("minecraft:oak_door", 2)], Some(5))));
    assert_eq!(e.nomenclature_perimee(), None);
    e.suivre_nomenclature(&Reponse::Fait {
        op: "poser".into(),
        resume: String::new(),
        bornes: Some(zone),
        zones: vec![zone],
    });
    e.poser_cases(None);
    assert_eq!(
        e.nomenclature_perimee(),
        None,
        "ni le monde, ni la sélection ne changent le presse-papiers"
    );
    e.suivre_presse(presse([2, 1, 2], 6));
    assert_eq!(
        e.nomenclature_perimee(),
        Some("le presse-papiers a changé depuis")
    );
}

// ── Suivre ──────────────────────────────────────────────────────────────────

/// Suivre en main, la sélection — le PROFIL — de `a` à `b`.
fn suivre_avec(a: [i32; 3], c: [i32; 3]) -> Etat {
    let mut e = en_main(Outil::Suivre);
    e.selection.poser_coin1(BlockPos::new(a[0], a[1], a[2]));
    e.selection.poser_coin2(BlockPos::new(c[0], c[1], c[2]));
    e
}

/// Le tracé qu'une commande de Suivre emporte, et la sélection qui la porte.
fn trace_de(c: &Commande) -> (Directrice, BBox) {
    let Commande::Appliquer {
        op: "suivre",
        params,
        sel,
        ..
    } = c
    else {
        panic!("pas un Suivre : {c:?}");
    };
    let Some(Valeur::Directrice(d)) = params.get("trace") else {
        panic!("sans tracé : {params:?}");
    };
    (d.clone(), *sel)
}

fn ligne(points: &[[i32; 2]], fermee: bool) -> Directrice {
    Directrice::Polyligne {
        points: points.to_vec(),
        fermee,
    }
}

/// **Le tracé part avec la sélection pour profil** : le dernier point
/// recliqué — ou Entrée — finit une polyligne OUVERTE, le premier la FERME ;
/// Suivre l'envoie au catalogue telle quelle, avec la sélection, et repart
/// à zéro.
#[test]
fn suivre_balaie_la_selection_le_long_du_trace_clique() {
    let mut e = suivre_avec([0, 60, 0], [0, 70, 3]);
    e.compter = !e.compter;
    e.seed = 0x5eed;
    assert!(cliquer(&mut e, 0, 0).is_none());
    assert!(cliquer(&mut e, 8, 0).is_none());
    // Une longueur commencée part avec le tracé : le suivant ne commence pas
    // avec un chiffre en attente.
    e.touche(Touche::Chiffre(3), false, false);
    assert_eq!(e.saisie.texte, "3");
    let c = cliquer(&mut e, 8, 0).unwrap_or_else(|| panic!("{}", e.message));
    let (d, sel) = trace_de(&c);
    assert_eq!(d, ligne(&[[0, 0], [8, 0]], false));
    assert_eq!(sel, b([0, 60, 0], [0, 70, 3]));
    assert!(e.polyligne.points.is_empty(), "le tracé est parti");
    assert!(e.saisie.vide(), "la longueur commencée est partie avec lui");
    let Commande::Appliquer { compter, seed, .. } = &c else {
        unreachable!()
    };
    assert_eq!((*compter, *seed), (e.compter, 0x5eed), "ceux du projet");

    for [x, z] in [[0, 0], [8, 0], [8, 8]] {
        assert!(cliquer(&mut e, x, z).is_none(), "{}", e.message);
    }
    let c = cliquer(&mut e, 0, 0).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(trace_de(&c).0, ligne(&[[0, 0], [8, 0], [8, 8]], true));

    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 0, 9);
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(trace_de(&c).0, ligne(&[[0, 0], [0, 9]], false));
}

/// **Le profil part sous sa FORME** — les cases d'une sélection libre, pas
/// sa boîte : un profil en L reste un L le long du tracé.
#[test]
fn suivre_emporte_la_forme_de_la_selection() {
    let mut e = en_main(Outil::Suivre);
    e.poser_cases(Some(en_l()));
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 8, 0);
    let c = cliquer(&mut e, 8, 0).unwrap_or_else(|| panic!("{}", e.message));
    let Commande::Appliquer { forme, .. } = &c else {
        panic!("{c:?}")
    };
    assert!(
        matches!(forme, Forme::Cases(c) if c.len() == 3),
        "{forme:?}"
    );
}

/// **L'aperçu de Suivre prolonge le tracé jusqu'à la souris**, dès le
/// premier point ; la souris sur le dernier point n'en ajoute pas un second
/// — un seul point n'est pas encore un tracé, et pas une erreur à dire. Avec
/// un autre outil, rien : la bande ne se dessine pas sous un mur.
#[test]
fn l_apercu_de_suivre_prolonge_le_trace_jusqu_a_la_souris() {
    let mut e = suivre_avec([4, 60, -2], [4, 70, 2]);
    assert_eq!(e.directrice_en_cours(), None);
    cliquer(&mut e, 0, 0);
    assert_eq!(e.directrice_en_cours(), None, "la souris sur le seul point");
    e.vise.au_niveau = Some([8, 0]);
    assert_eq!(
        e.directrice_en_cours(),
        Some(Ok(ligne(&[[0, 0], [8, 0]], false)))
    );
    cliquer(&mut e, 8, 0);
    e.vise.au_niveau = Some([8, 6]);
    assert_eq!(
        e.directrice_en_cours(),
        Some(Ok(ligne(&[[0, 0], [8, 0], [8, 6]], false)))
    );

    let mut m = en_main(Outil::Mur);
    m.selection.poser_coin1(BlockPos::new(4, 60, -2));
    m.selection.poser_coin2(BlockPos::new(4, 70, 2));
    cliquer(&mut m, 0, 0);
    m.vise.au_niveau = Some([8, 0]);
    assert_eq!(m.directrice_en_cours(), None, "un mur n'a pas de bande");
}

/// **Sans profil, rien ne part** : le tracé reste, et la phrase dit quoi
/// sélectionner.
#[test]
fn suivre_sans_selection_garde_le_trace_et_dit_quoi_faire() {
    let mut e = en_main(Outil::Suivre);
    assert!(e.selection.boite().is_none());
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 8, 0);
    assert!(cliquer(&mut e, 8, 0).is_none());
    assert!(e.message.contains("PROFIL"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, 0], [8, 0]]);
    assert_eq!(e.bande_de(&ligne(&[[0, 0], [8, 0]], false)), None);
}

/// **Ce que le moteur refuserait se refuse avant d'envoyer, avec SES mots** :
/// un tracé ouvert s'arrête net à ses deux bouts, et un profil posé avant
/// son départ n'a aucune colonne le long de lui. Le tracé reste, pour être
/// prolongé.
#[test]
fn un_profil_hors_du_trace_se_refuse_avant_d_envoyer() {
    let mut e = suivre_avec([-20, 60, 0], [-20, 70, 3]);
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 8, 0);
    assert_eq!(
        e.bande_de(&ligne(&[[0, 0], [8, 0]], false)),
        Some(Bande::HorsDuTrace)
    );
    assert!(cliquer(&mut e, 8, 0).is_none());
    assert_eq!(e.message, tf_ops::suivre::HORS_DU_TRACE);
    assert_eq!(e.polyligne.points, vec![[0, 0], [8, 0]]);
    // Prolongé jusqu'au profil, il part.
    e.polyligne.points.insert(0, [-30, 0]);
    let d = ligne(&[[-30, 0], [0, 0], [8, 0]], false);
    assert_eq!(e.bande_de(&d), Some(Bande::De(0, 3)));
    assert!(e.finir_trace(false).is_some(), "{}", e.message);
}

/// **La bande se lit à DROITE du sens de marche, et au-dehors d'un cercle**,
/// en blocs, sur les colonnes de la sélection — recalculée ici depuis la
/// définition, en flottants.
#[test]
fn la_bande_dit_de_combien_le_profil_s_ecarte_du_trace() {
    let e = suivre_avec([2, 60, -2], [3, 70, 5]);
    // Vers l'est, la droite est le sud : z positif.
    assert_eq!(
        e.bande_de(&ligne(&[[0, 0], [8, 0]], false)),
        Some(Bande::De(-2, 5))
    );
    assert_eq!(
        e.bande_de(&ligne(&[[8, 0], [0, 0]], false)),
        Some(Bande::De(-5, 2))
    );
    // Un cercle de rayon 10 centré à dix blocs à l'ouest : chaque colonne à
    // sa distance au centre, arrondie, moins le rayon.
    let ecarts: Vec<i64> = (2..=3)
        .flat_map(|x| (-2..=5).map(move |z| (x, z)))
        .map(|(x, z): (i32, i32)| (f64::from(x + 10).hypot(f64::from(z)).round() as i64) - 10)
        .collect();
    let (lo, hi) = (*ecarts.iter().min().unwrap(), *ecarts.iter().max().unwrap());
    assert!(lo > 0, "au-dehors du cercle");
    let cercle = Directrice::Cercle {
        centre: [-10, 0],
        rayon: 10,
    };
    assert_eq!(e.bande_de(&cercle), Some(Bande::De(lo, hi)));
}

/// **La bande se mesure une fois** par tracé et par sélection : la fiche et
/// la vue la relisent à chaque image. Au-delà de ce qu'un aperçu paie, elle
/// ne se mesure pas — et le tracé part quand même, le moteur comptera.
#[test]
fn la_bande_de_l_apercu_se_garde_et_se_plafonne() {
    let mut e = suivre_avec([2, 60, -2], [3, 70, 5]);
    let d = ligne(&[[0, 0], [8, 0]], false);
    let avant = e.mesures_de_bande();
    for _ in 0..5 {
        assert_eq!(e.bande_de(&d), Some(Bande::De(-2, 5)));
    }
    assert_eq!(
        e.mesures_de_bande(),
        avant + 1,
        "une mesure pour cinq lectures"
    );
    e.selection.poser_coin2(BlockPos::new(3, 70, 6));
    assert_eq!(e.bande_de(&d), Some(Bande::De(-2, 6)));
    assert_eq!(e.mesures_de_bande(), avant + 2, "la sélection a changé");
    let autre = ligne(&[[0, 0], [9, 0]], false);
    assert_eq!(e.bande_de(&autre), Some(Bande::De(-2, 6)));
    assert_eq!(e.mesures_de_bande(), avant + 3, "le tracé a changé");

    // Le plafond au plus juste : `ECARTS_APERCU` colonnes contre une seule
    // source se mesurent encore, une rangée de plus ne se mesure pas.
    let long = (tf_app::etat::ECARTS_APERCU / 64) as i32;
    let d = ligne(&[[0, 0], [2 * long, 0]], false);
    let e = suivre_avec([0, 60, -32], [long - 1, 70, 31]);
    assert_eq!(e.bande_de(&d), Some(Bande::De(-32, 31)));
    let e = suivre_avec([0, 60, -32], [long - 1, 70, 32]);
    assert_eq!(e.bande_de(&d), Some(Bande::TropGrande));

    // 300 × 300 colonnes, chacune contre trois sources au moins : trop.
    let mut e = suivre_avec([0, 60, 0], [299, 70, 299]);
    let d = ligne(&[[0, 0], [8, 0]], false);
    assert_eq!(e.bande_de(&d), Some(Bande::TropGrande));
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 8, 0);
    let c = cliquer(&mut e, 8, 0).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(trace_de(&c).0, d);
}

/// **Une figure part au second point, telle que le MOTEUR la parcourt** : le
/// polygone par ses sommets, fermé ; l'arc ouvert, tourné vers la souris ;
/// le cercle et l'ellipse aux mesures tapées. L'aperçu dit la figure qui
/// part.
#[test]
fn une_figure_de_suivre_part_telle_que_le_moteur_la_parcourt() {
    use tf_ops::figure;
    let mut e = suivre_avec([0, 60, 0], [12, 70, 0]);
    e.choisir_mode_de_trace(ModeDeTrace::Polygone);
    e.cotes_du_polygone = 6;
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([9, 2]);
    let pas = figure::pas_le_plus_proche(6, 9, 2);
    let sommets = figure::sommets_du_polygone([0, 0], 9, 6, pas).unwrap();
    assert_eq!(e.figure_en_cours(), Some(Ok(sommets.clone())));
    let attendu = ligne(&sommets, true);
    assert_eq!(e.directrice_en_cours(), Some(Ok(attendu.clone())));
    let c = cliquer(&mut e, 9, 2).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(trace_de(&c).0, attendu);

    e.choisir_mode_de_trace(ModeDeTrace::Arc);
    e.angle_de_l_arc = 120;
    cliquer(&mut e, 0, 0);
    // L'aperçu de l'arc reste OUVERT, comme celui d'un mur : la directrice
    // est la courbe, pas la part de tarte.
    assert!(!e.figure_fermee());
    let c = cliquer(&mut e, 9, 2).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(
        trace_de(&c).0,
        Directrice::Arc {
            centre: [0, 0],
            rayon: 9,
            huitieme: 0,
            angle: 120
        }
    );

    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([3, 40]);
    for t in [Touche::Chiffre(1), Touche::Chiffre(2), Touche::Entree] {
        assert_eq!(e.touche(t, false, false), Reaction::Prise);
    }
    let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(
        trace_de(&c).0,
        Directrice::Cercle {
            centre: [0, 0],
            rayon: 12
        }
    );

    e.choisir_mode_de_trace(ModeDeTrace::Ellipse);
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([20, 9]);
    for t in [
        Touche::Chiffre(2),
        Touche::Chiffre(1),
        Touche::Virgule,
        Touche::Chiffre(1),
        Touche::Chiffre(5),
        Touche::Entree,
    ] {
        assert_eq!(e.touche(t, false, false), Reaction::Prise);
    }
    let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
    let coin = tf_app::gestes::coin_tape([0, 0], [20, 9], 21, 15).unwrap();
    assert_eq!(trace_de(&c).0, Directrice::Ellipse { a: [0, 0], b: coin });
    assert!(e.polyligne.points.is_empty());
}

/// La distance de `q` au plus proche segment de ces lignes.
/// **À l'intérieur d'un virage serré, le bord ne lance pas de pointe.** Les
/// deux bords décalés s'y croisent loin du coin — au-delà du plus court des
/// deux tronçons, où plus rien ne projette : l'aperçu ramène le coin sur la
/// bissectrice, au bout du plus court, et plus près du tracé que l'écart.
#[test]
fn a_l_interieur_d_un_virage_serre_le_coin_reste_au_bout_du_plus_court() {
    use tf_app::scene::bords_de_bande;
    // Plus de 160° de virage, à droite : le dedans est à droite (d > 0), et
    // le premier tronçon, de trois blocs, est le plus court.
    let (a, v, b) = ([0.0, 0.0], [3.0, 0.0], [0.0, 1.0]);
    let d = ligne(&[[0, 0], [3, 0], [0, 1]], false);
    let unitaire = |p: [f64; 2], q: [f64; 2]| {
        let l = (q[0] - p[0]).hypot(q[1] - p[1]);
        ([(q[0] - p[0]) / l, (q[1] - p[1]) / l], l)
    };
    let ((tu, lu), (tw, lw)) = (unitaire(a, v), unitaire(v, b));
    for e in 1..=6 {
        let bord = &bords_de_bande(&d, e, e)[0];
        assert_eq!(bord.len(), 3, "à {e} : un bout, le coin, un bout");
        let c = bord[1];
        let q = [c[0] - v[0], c[1] - v[1]];
        // Sa distance aux deux droites, et où il se projette sur chacune.
        let (du, dw) = (tu[0] * q[1] - tu[1] * q[0], tw[0] * q[1] - tw[1] * q[0]);
        let (su, sw) = (
            lu + tu[0] * q[0] + tu[1] * q[1],
            tw[0] * q[0] + tw[1] * q[1],
        );
        assert!(
            (du - dw).abs() < 1e-9,
            "à {e} : {c:?} hors de la bissectrice"
        );
        assert!(0.0 < du && du < e as f64, "à {e} : {c:?} à {du} du tracé");
        assert!(
            su.abs() < 1e-9 && sw <= lw,
            "à {e} : {c:?} se projette en {su} et {sw}, pas au bout du plus court"
        );
    }
}

fn distance_aux_lignes(lignes: &[Vec<[f64; 2]>], q: [f64; 2]) -> f64 {
    lignes
        .iter()
        .flat_map(|l| {
            l.windows(2)
                .map(|w| (w[0], w[1]))
                .chain(l.first().map(|&a| (a, a)))
        })
        .map(|(a, b)| {
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dz * dz;
            let t = if l2 == 0.0 {
                0.0
            } else {
                (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / l2).clamp(0.0, 1.0)
            };
            (q[0] - a[0] - t * dx).hypot(q[1] - a[1] - t * dz)
        })
        .fold(f64::INFINITY, f64::min)
}

/// **Les bords que la vue trace sont ceux du champ du moteur** : pour chaque
/// tracé et chaque écart `e`, le bord dessiné à `e` ne passe que sur des
/// cases que le moteur met à un bloc près de `e`, et chaque case que le
/// moteur met EXACTEMENT à `e` est à moins de trois quarts de bloc du bord —
/// coins en onglet ou arrondis, bouts francs, arcs coupés, ellipses. Croisé
/// à `Champ::ecart`, jamais à une liste de points. Une bande de deux écarts
/// borde les deux, et ses traits de bout joignent leurs extrémités.
///
/// Le second sens ne vaut que si chaque coin du côté de `e` ouvre au moins
/// 90° : dans un coin plus aigu, la distance ne croît le long de la
/// bissectrice qu'au sinus du demi-angle, et une case de la couche peut
/// être à plus d'un bloc de sa ligne — la ligne reste juste. Le virage de
/// 135° ne s'y vérifie donc qu'au-dehors.
#[test]
fn les_bords_de_la_bande_sont_ceux_du_champ_du_moteur() {
    use tf_app::scene::bords_de_bande;
    let cas: Vec<(Directrice, i64, i64, i64)> = vec![
        // Un rempart qui tourne à droite, puis à gauche.
        (
            ligne(&[[0, 0], [12, 0], [12, 10], [22, 10]], false),
            -4,
            4,
            4,
        ),
        // Un virage de 135° : au-dehors, le coin s'arrondit.
        (ligne(&[[0, 0], [14, 0], [4, 10]], false), -3, 3, 0),
        // Un pentagone en biais, fermé ; une enceinte carrée.
        (
            ligne(&[[10, 2], [1, 10], [-9, 4], [-7, -7], [5, -9]], true),
            -3,
            5,
            5,
        ),
        (ligne(&[[0, 0], [16, 0], [16, 16], [0, 16]], true), -5, 5, 5),
        (
            Directrice::Cercle {
                centre: [3, -2],
                rayon: 9,
            },
            -7,
            4,
            4,
        ),
        (
            Directrice::Arc {
                centre: [0, 0],
                rayon: 10,
                huitieme: 1,
                angle: 120,
            },
            -8,
            4,
            4,
        ),
        (
            Directrice::Arc {
                centre: [0, 0],
                rayon: 8,
                huitieme: 6,
                angle: 270,
            },
            -6,
            3,
            3,
        ),
        (
            Directrice::Ellipse {
                a: [0, 0],
                b: [20, 12],
            },
            -4,
            4,
            4,
        ),
    ];
    for (d, lo, hi, couvert) in cas {
        let champ = d.champ();
        let ecart = |x: f64, z: f64| champ.ecart(x as i64, z as i64).map(|e| e.d);
        for e in lo..=hi {
            let bords = bords_de_bande(&d, e, e);
            assert!(!bords.is_empty(), "{d} à {e}");
            for l in &bords {
                for w in l.windows(2) {
                    for k in 0..=4 {
                        let f = f64::from(k) / 4.0;
                        let q = [
                            w[0][0] + f * (w[1][0] - w[0][0]),
                            w[0][1] + f * (w[1][1] - w[0][1]),
                        ];
                        let pres = [q[0].floor(), q[0].ceil()].iter().any(|&x| {
                            [q[1].floor(), q[1].ceil()]
                                .iter()
                                .any(|&z| ecart(x, z).is_some_and(|v| (v - e).abs() <= 1))
                        });
                        assert!(
                            pres,
                            "{d} à {e} : le bord passe en {q:?}, loin de sa couche"
                        );
                    }
                }
            }
            for z in -40..=40 {
                for x in -40..=40 {
                    let (x, z) = (f64::from(x), f64::from(z));
                    if e <= couvert && ecart(x, z) == Some(e) {
                        let loin = distance_aux_lignes(&bords, [x, z]);
                        assert!(loin <= 0.75, "{d} à {e} : ({x}, {z}) à {loin:.2} du bord");
                    }
                }
            }
        }
        // Les deux bords, et des bouts qui les joignent : un trait à chaque
        // bout d'un tracé ouvert ou d'un arc, de l'extrémité d'un bord à celle
        // de l'autre ; aucun autour d'une boucle.
        let (bas, haut) = (
            bords_de_bande(&d, lo, lo)[0].clone(),
            bords_de_bande(&d, hi, hi)[0].clone(),
        );
        let bande = bords_de_bande(&d, lo, hi);
        assert!(bande.contains(&bas) && bande.contains(&haut), "{d}");
        let bouts: Vec<&Vec<[f64; 2]>> =
            bande.iter().filter(|l| **l != bas && **l != haut).collect();
        let ouvert = matches!(
            d,
            Directrice::Polyligne { fermee: false, .. } | Directrice::Arc { .. }
        );
        assert_eq!(bouts.len(), if ouvert { 2 } else { 0 }, "{d}");
        let pres = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-9;
        for (p, q) in [
            (bas[0], haut[0]),
            (bas[bas.len() - 1], haut[haut.len() - 1]),
        ] {
            assert!(
                !ouvert
                    || bouts.iter().any(|l| {
                        let (a, b) = (l[0], l[l.len() - 1]);
                        (pres(a, p) && pres(b, q)) || (pres(a, q) && pres(b, p))
                    }),
                "{d} : pas de trait de {p:?} à {q:?}"
            );
        }
    }
}

// ── Suivre, le tracé qui monte ──────────────────────────────────────────────

fn rampe(points: &[[i32; 2]], hauteurs: &[i32], fermee: bool) -> Directrice {
    Directrice::Montante {
        base: Box::new(ligne(points, fermee)),
        montee: tf_ops::suivre::Montee::Points(hauteurs.to_vec()),
    }
}

/// **Changer de couche entre deux clics fait MONTER le tracé** : chaque point
/// garde la hauteur du plan à son clic, comptée depuis le premier — trois
/// Page ↑, trois blocs. L'aperçu le dit avant le clic qui finit, part de la
/// hauteur du premier point, et retirer un point retire sa hauteur.
#[test]
fn suivre_monte_quand_la_couche_change_entre_deux_clics() {
    let mut e = suivre_avec([0, 60, 3], [0, 64, 3]);
    cliquer(&mut e, 0, 0);
    for _ in 0..3 {
        e.touche(Touche::PageHaut, false, false);
    }
    assert_eq!(e.plan.y, 67);
    e.vise.au_niveau = Some([8, 0]);
    let voulu = rampe(&[[0, 0], [8, 0]], &[0, 3], false);
    assert_eq!(e.directrice_en_cours(), Some(Ok(voulu.clone())));
    assert_eq!(
        e.hauteur_de_depart_du_trace(),
        64,
        "la hauteur du premier clic"
    );
    cliquer(&mut e, 8, 0);
    // Un point de plus, sur la même couche, puis retiré : sa hauteur part
    // avec lui.
    cliquer(&mut e, 8, 6);
    assert_eq!(e.polyligne.hauteurs, vec![64, 67, 67]);
    assert!(e.retirer_point());
    assert_eq!(e.polyligne.hauteurs, vec![64, 67]);
    let c = cliquer(&mut e, 8, 0).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(trace_de(&c).0, voulu);
    // Sans changer de couche, le tracé reste plat.
    let mut e = suivre_avec([0, 60, 3], [0, 64, 3]);
    cliquer(&mut e, 0, 0);
    cliquer(&mut e, 8, 0);
    let c = cliquer(&mut e, 8, 0).unwrap();
    assert_eq!(trace_de(&c).0, ligne(&[[0, 0], [8, 0]], false));
    assert_eq!(
        e.hauteur_de_depart_du_trace(),
        e.plan.y,
        "sans tracé : le plan"
    );
}

/// **Un cercle de Suivre s'enroule depuis le point qu'on clique** — la
/// montée de la fiche, ses tours et son sens ; un arc monte d'un bout à
/// l'autre, en un tour ; un polygone reste plat ; zéro, c'est à plat. Un
/// rayon tapé part vers la souris.
#[test]
fn un_cercle_de_suivre_s_enroule_depuis_le_point_clique() {
    use tf_app::gestes::MonteeDeSuivre;
    use tf_ops::suivre::Montee;
    let mut e = suivre_avec([9, 60, 0], [9, 64, 0]);
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    e.montee_de_suivre = MonteeDeSuivre {
        pas: 8,
        tours: 2,
        horaire: false,
    };
    cliquer(&mut e, 0, 0);
    // L'aperçu s'enroule déjà, vers la souris : ce que le clic enverra.
    e.vise.au_niveau = Some([0, -9]);
    let apercu = e.directrice_en_cours();
    let c = cliquer(&mut e, 0, -9).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(apercu, Some(Ok(trace_de(&c).0)), "l'aperçu est le clic");
    let cercle = Directrice::Cercle {
        centre: [0, 0],
        rayon: 9,
    };
    let spirale = |pas, tours, depuis, horaire| Montee::Spirale {
        pas,
        tours,
        depuis,
        horaire,
    };
    assert_eq!(
        trace_de(&c).0,
        Directrice::Montante {
            base: Box::new(cercle.clone()),
            montee: spirale(8, 2, 6, false),
        },
        "au nord, dans le sens antihoraire"
    );
    // Un rayon tapé : le départ est vers la souris.
    cliquer(&mut e, 0, 0);
    e.vise.au_niveau = Some([3, 40]);
    for t in [Touche::Chiffre(9), Touche::Entree] {
        e.touche(t, false, false);
    }
    let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(
        trace_de(&c).0,
        Directrice::Montante {
            base: Box::new(cercle),
            montee: spirale(8, 2, 2, false),
        },
        "vers le sud"
    );
    // L'arc : un tour, depuis son bout.
    e.choisir_mode_de_trace(ModeDeTrace::Arc);
    e.angle_de_l_arc = 120;
    cliquer(&mut e, 0, 0);
    let c = cliquer(&mut e, 9, 2).unwrap_or_else(|| panic!("{}", e.message));
    let Directrice::Montante { montee, .. } = trace_de(&c).0 else {
        panic!("l'arc monte")
    };
    assert_eq!(montee, spirale(8, 1, 0, false));
    // Un polygone reste plat, et zéro aussi.
    e.choisir_mode_de_trace(ModeDeTrace::Polygone);
    cliquer(&mut e, 0, 0);
    let c = cliquer(&mut e, 9, 2).unwrap_or_else(|| panic!("{}", e.message));
    assert!(matches!(trace_de(&c).0, Directrice::Polyligne { .. }));
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    e.montee_de_suivre.pas = 0;
    cliquer(&mut e, 0, 0);
    let c = cliquer(&mut e, 0, -9).unwrap();
    assert!(matches!(trace_de(&c).0, Directrice::Cercle { .. }));
}

/// **Les bords d'une bande qui monte sont relevés par le champ du moteur** :
/// chaque bout de segment à la hauteur que le champ donne à sa case ; à plat,
/// les segments de `bords_de_bande` à zéro ; une hélice d'un seul tenant —
/// aucun trait ne redescend d'un tour, chaque tour un pas plus haut.
#[test]
fn les_bords_d_une_bande_qui_monte_sont_releves() {
    use tf_app::scene::{bords_de_bande, bords_releves};
    use tf_ops::suivre::Montee;
    // À plat : les mêmes segments, à zéro.
    let d = ligne(&[[0, 0], [12, 0], [12, 10]], false);
    let plats: Vec<([f64; 3], [f64; 3])> = bords_de_bande(&d, -2, 3)
        .iter()
        .flat_map(|l| {
            l.windows(2)
                .map(|w| ([w[0][0], 0.0, w[0][1]], [w[1][0], 0.0, w[1][1]]))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(bords_releves(&d, -2, 3), plats);
    // Une rampe : chaque segment des bords, à la hauteur du champ, case par
    // case — et TOUS : une rampe ne saute pas.
    let r = rampe(&[[0, 0], [12, 0], [12, 10]], &[0, 6, 2], false);
    let champ = r.champ();
    assert_eq!(bords_releves(&r, -2, 3).len(), plats.len());
    for (a, b) in bords_releves(&r, -2, 3) {
        for p in [a, b] {
            if let Some(e) = champ.ecart(p[0].round() as i64, p[2].round() as i64) {
                assert_eq!(p[1], e.y as f64, "{p:?}");
            }
            assert!((0.0..=6.0).contains(&p[1]), "{p:?}");
        }
    }
    // Une hélice de trois tours, huit par tour.
    let h = Directrice::Montante {
        base: Box::new(Directrice::Cercle {
            centre: [0, 0],
            rayon: 10,
        }),
        montee: Montee::Spirale {
            pas: 8,
            tours: 3,
            depuis: 2,
            horaire: true,
        },
    };
    let s = bords_releves(&h, -1, 1);
    let plats = bords_de_bande(&h, -1, 1)
        .iter()
        .map(|l| l.len() - 1)
        .sum::<usize>();
    assert!(
        s.len() >= 3 * plats - 2 && s.len() <= 3 * plats,
        "{} pour {plats}",
        s.len()
    );
    for (a, b) in &s {
        assert!(
            (b[1] - a[1]).abs() <= 4.0,
            "un trait qui saute : {a:?} → {b:?}"
        );
        assert!((0.0..24.0).contains(&a[1]) && (0.0..24.0).contains(&b[1]));
    }
    let hauts = s.iter().filter(|(a, _)| a[1] >= 16.0).count();
    assert!(hauts * 4 > s.len(), "le troisième tour existe : {hauts}");
}

/// **Les bouts d'un arc qui monte restent à leur hauteur** : arrondis juste
/// hors de l'angle, ses derniers points et les deux traits qui le ferment
/// n'ont pas de hauteur au champ — ils prennent celle du point couvert le
/// plus proche. Le long de l'arc, la hauteur monte dans le sens de
/// l'hélice, du pied à la dernière marche ; chaque trait de bout est à la
/// hauteur des bords qu'il relie : celui du départ au pied, l'autre en haut.
#[test]
fn les_bouts_d_un_arc_qui_monte_restent_a_leur_hauteur() {
    use tf_app::scene::{bords_de_bande, bords_releves};
    use tf_ops::suivre::Montee;
    for (angle, huitieme, horaire) in [
        (120, 1, false),
        (200, 6, true),
        (45, 3, true),
        (90, 2, false),
    ] {
        let pas = 6;
        let d = Directrice::Montante {
            base: Box::new(Directrice::Arc {
                centre: [0, 0],
                rayon: 12,
                huitieme,
                angle,
            }),
            montee: Montee::Spirale {
                pas,
                tours: 1,
                depuis: 0,
                horaire,
            },
        };
        let cas = format!("arc {angle}° vers {huitieme}, horaire {horaire}");
        // Les segments relevés, rangés par bord dans l'ordre de
        // `bords_de_bande` : deux anneaux, puis deux traits de bout.
        let bords = bords_de_bande(&d, -1, 2);
        let s = bords_releves(&d, -1, 2);
        let mut k = 0;
        let mut hauteurs: Vec<Vec<f64>> = Vec::new();
        for b in &bords {
            let n = b.len() - 1;
            let mut h: Vec<f64> = s[k..k + n].iter().map(|(a, _)| a[1]).collect();
            h.push(s[k + n - 1].1[1]);
            k += n;
            hauteurs.push(h);
        }
        assert_eq!(k, s.len(), "{cas} : un segment par paire de points");
        let (pied, haut) = (0.0, f64::from(pas - 1));
        for h in &hauteurs[..2] {
            // Dans l'ordre de l'anneau (l'angle croît, le sens horaire),
            // la hauteur croît pour une hélice horaire.
            let suit = |a: f64, b: f64| if horaire { a <= b } else { a >= b };
            assert!(h.windows(2).all(|w| suit(w[0], w[1])), "{cas} : {h:?}");
            let (debut, fin) = (h[0], h[h.len() - 1]);
            assert_eq!(
                (debut, fin),
                if horaire { (pied, haut) } else { (haut, pied) },
                "{cas} : {h:?}"
            );
        }
        // Les traits de bout : au premier angle puis au second.
        assert_eq!(hauteurs[2], vec![hauteurs[0][0], hauteurs[1][0]], "{cas}");
        let derniers = |i: usize| hauteurs[i][hauteurs[i].len() - 1];
        assert_eq!(hauteurs[3], vec![derniers(0), derniers(1)], "{cas}");
    }
}

// ── les tracés en courbe ────────────────────────────────────────────────────

const NOEUDS: [[i32; 2]; 4] = [[0, 0], [12, 9], [24, 0], [36, 9]];

/// **Un tracé en courbe part par la courbe qui passe par ses points** —
/// celle de `gestes::courbe`, le seul calcul : ouverte quand on finit un
/// mur sur son dernier point, fermée sur le premier ; une dalle et un toit
/// la ferment toujours, finis où l'on voudra. Le rendu du MOTEUR couvre
/// chaque point cliqué, et la courbe a bien des sommets entre eux.
#[test]
fn un_trace_en_courbe_part_par_sa_courbe() {
    let ouverte = courbe(&NOEUDS, None, false).unwrap().0;
    let fermee = courbe(&NOEUDS, None, true).unwrap().0;
    assert!(ouverte.len() > NOEUDS.len(), "{ouverte:?}");
    let mut e = en_main(Outil::Mur);
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Courbe));
    assert!(e.message.starts_with("tracé en courbe"), "{}", e.message);
    for [x, z] in NOEUDS {
        assert!(cliquer(&mut e, x, z).is_none(), "{}", e.message);
        // Un point de courbe, pas le coin d'une figure.
        if e.polyligne.points.len() == 1 {
            assert!(e.message.starts_with("point 1 : x 0, z 0"), "{}", e.message);
        }
    }
    assert_eq!(
        e.polyligne.points,
        NOEUDS.to_vec(),
        "les points, pas la courbe"
    );
    let c = cliquer(&mut e, 36, 9).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(points_du_trace(&c), (ouverte, Some(false)));
    let (_, r) = rendu_du_trace(&e, &c);
    let couvertes: std::collections::BTreeSet<[i32; 2]> =
        r.tout().cases().map(|q| [q.x, q.z]).collect();
    for n in NOEUDS {
        assert!(couvertes.contains(&n), "{n:?}");
    }

    let mut e = en_main(Outil::Mur);
    e.choisir_mode_de_trace(ModeDeTrace::Courbe);
    for [x, z] in NOEUDS {
        cliquer(&mut e, x, z);
    }
    let c = cliquer(&mut e, 0, 0).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(points_du_trace(&c), (fermee.clone(), Some(true)));

    for o in [Outil::Dalle, Outil::Toit] {
        let mut e = en_main(o);
        e.choisir_mode_de_trace(ModeDeTrace::Courbe);
        for [x, z] in NOEUDS {
            cliquer(&mut e, x, z);
        }
        let c = cliquer(&mut e, 36, 9).unwrap_or_else(|| panic!("{o:?} : {}", e.message));
        assert_eq!(points_du_trace(&c).0, fermee, "{o:?} : fermée quand même");
    }
}

/// **L'aperçu d'un tracé en courbe EST la courbe qui partira** : les points
/// posés et la souris, au pied et au sommet du mur ; la souris sur le
/// dernier point, c'est celle qu'Entrée envoie. Elle ne se recalcule que
/// quand la souris change de case, et une dalle la montre fermée.
#[test]
fn l_apercu_d_un_trace_en_courbe_est_la_courbe_qui_partira() {
    let mut e = en_main(Outil::Mur);
    e.choisir_mode_de_trace(ModeDeTrace::Courbe);
    cliquer(&mut e, 0, 0);
    assert!(
        e.courbe_en_cours().is_none(),
        "un point, la souris dessus : pas de courbe"
    );
    for [x, z] in &NOEUDS[1..3] {
        cliquer(&mut e, *x, *z);
    }
    e.vise.au_niveau = Some(NOEUDS[3]);
    let attendu = courbe(&NOEUDS, None, false).unwrap().0;
    assert_eq!(e.courbe_en_cours().as_deref(), Some(&Ok(attendu.clone())));
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    let h = 64.0 + e.type_mur.hauteur().expect("un mur a sa hauteur") as f32;
    let y = 64.0_f32 + 0.03;
    let p = |q: [i32; 2], y: f32| [q[0] as f32 + 0.5, y, q[1] as f32 + 0.5];
    for w in attendu.windows(2) {
        assert!(segment_present(&v, p(w[0], y), p(w[1], y)), "pied {w:?}");
        assert!(segment_present(&v, p(w[0], h), p(w[1], h)), "sommet {w:?}");
    }
    assert!(
        !segment_present(&v, p(attendu[attendu.len() - 1], y), p(attendu[0], y)),
        "un mur ouvert n'a pas de fermeture"
    );
    let n = e.calculs_de_la_courbe();
    let _ = e.courbe_en_cours();
    let _ = tf_app::scene::geste_en_cours(&e);
    assert_eq!(
        e.calculs_de_la_courbe(),
        n,
        "la même souris ne la refait pas"
    );
    e.vise.au_niveau = Some([36, 10]);
    let _ = e.courbe_en_cours();
    assert_eq!(e.calculs_de_la_courbe(), n + 1, "une autre case, si");
    // Le dernier point posé, la souris dessus : c'est l'aperçu qu'Entrée
    // enverra — même la souris partie ailleurs : Entrée finit sur le dernier
    // point, il ne prend pas la souris.
    e.vise.au_niveau = Some(NOEUDS[3]);
    cliquer(&mut e, NOEUDS[3][0], NOEUDS[3][1]);
    let montre = e.courbe_en_cours().expect("une courbe en cours");
    e.vise.au_niveau = Some([50, -7]);
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(Ok(points_du_trace(&c).0), *montre);

    let mut e = en_main(Outil::Dalle);
    e.choisir_mode_de_trace(ModeDeTrace::Courbe);
    for [x, z] in &NOEUDS[..3] {
        cliquer(&mut e, *x, *z);
    }
    e.vise.au_niveau = Some(NOEUDS[3]);
    let f = courbe(&NOEUDS, None, true).unwrap().0;
    assert_eq!(e.courbe_en_cours().as_deref(), Some(&Ok(f.clone())));
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    assert!(
        segment_present(&v, p(f[f.len() - 1], y), p(f[0], y)),
        "fermée"
    );
}

/// **Suivre longe la courbe, et elle monte avec ses points** : chaque
/// sommet prend la hauteur que la courbe lui donne entre deux points
/// (`gestes::courbe`), comptée depuis le premier ; l'aperçu le dit avant le
/// clic, et la vue la relève. Sans changer de couche, elle reste à plat.
#[test]
fn suivre_longe_une_courbe_qui_monte() {
    let mut e = suivre_avec([0, 60, 3], [0, 64, 3]);
    e.choisir_mode_de_trace(ModeDeTrace::Courbe);
    cliquer(&mut e, 0, 0);
    for _ in 0..4 {
        e.touche(Touche::PageHaut, false, false);
    }
    cliquer(&mut e, 12, 8);
    cliquer(&mut e, 24, 0);
    let (p, h) = courbe(&[[0, 0], [12, 8], [24, 0]], Some(&[64, 68, 68]), false).unwrap();
    let relatives: Vec<i32> = h.unwrap().iter().map(|y| y - 64).collect();
    assert!(relatives.iter().any(|&y| y > 0 && y < 4), "{relatives:?}");
    let voulu = rampe(&p, &relatives, false);
    e.vise.au_niveau = Some([24, 0]);
    assert_eq!(e.directrice_en_cours(), Some(Ok(voulu.clone())));
    assert_eq!(e.hauteur_de_depart_du_trace(), 64);
    // La vue la RELÈVE : chaque sommet à la hauteur qui partira.
    let v = segments_de(&tf_app::scene::geste_en_cours(&e));
    let a = |i: usize| {
        [
            p[i][0] as f32 + 0.5,
            64.0 + relatives[i] as f32 + 0.03,
            p[i][1] as f32 + 0.5,
        ]
    };
    for i in 1..p.len() {
        assert!(
            segment_present(&v, a(i - 1), a(i)),
            "le sommet {i} à sa hauteur"
        );
    }
    let c = cliquer(&mut e, 24, 0).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(trace_de(&c).0, voulu);

    let mut e = suivre_avec([0, 60, 3], [0, 64, 3]);
    e.choisir_mode_de_trace(ModeDeTrace::Courbe);
    for [x, z] in NOEUDS {
        cliquer(&mut e, x, z);
    }
    let c = cliquer(&mut e, 0, 0).unwrap_or_else(|| panic!("{}", e.message));
    assert_eq!(
        trace_de(&c).0,
        ligne(&courbe(&NOEUDS, None, true).unwrap().0, true)
    );
}

/// **De la polyligne à la courbe, les points restent** : les deux se
/// cliquent point par point. Vers une figure, refusé au-delà d'un point —
/// une figure n'en a qu'un premier, et jeter les autres en silence serait
/// perdre ce qu'on vient de cliquer.
#[test]
fn passer_de_la_polyligne_a_la_courbe_garde_les_points() {
    let mut e = en_main(Outil::Mur);
    for [x, z] in [[0, 0], [10, 0], [10, 10]] {
        cliquer(&mut e, x, z);
    }
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Courbe));
    assert_eq!(e.polyligne.points, vec![[0, 0], [10, 0], [10, 10]]);
    assert!(!e.choisir_mode_de_trace(ModeDeTrace::Rectangle));
    assert_eq!(e.mode_de_trace, ModeDeTrace::Courbe);
    assert!(
        e.message.contains("une figure n'a qu'un premier point"),
        "{}",
        e.message
    );
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Polyligne));
    assert_eq!(e.polyligne.points.len(), 3);
}
