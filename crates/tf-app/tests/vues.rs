//! **Les vues enregistrées** — les *Saved Views* d'Axiom : des endroits
//! nommés, en onglets, qu'une vue RETIENT quand on la quitte et où elle
//! RAMÈNE quand on y revient ; épinglée, elle ramène toujours au même
//! endroit.
//!
//! Ce que ces tests tiennent : la règle d'Axiom pas à pas ; des noms qui ne
//! se confondent jamais ; un onglet retiré ou déplacé qui ne change pas de
//! vue active sous la main ; un fichier qui rend les vues AU BIT PRÈS et
//! refuse au moindre doute ; et la décision qui porte tout — le fichier vit
//! À CÔTÉ des séances, parce qu'une séance sans travail efface son dossier
//! en se fermant.

mod commun;

use commun::{semer, Jetable};
use tf_app::etat::{Etat, PlanDeReference, Reaction, VueElevation, VuePlan, DEMI_PLAN, PLAN_Y};
use tf_app::gestes::{Action, Niveau, Touche};
use tf_app::vues::{self, Cadrage, Lecture, Vues, NOM_MAX, PRINCIPALE, VUES_MAX};
use tf_render::controles::{Orbite, Vue, DISTANCE_ORBITE, PENTE_MAX};
use tf_world::selection::Direction;
use tf_world::{Fermeture, Seance};

/// Un cadrage reconnaissable à son numéro : deux numéros différents ne
/// donnent jamais le même, sur aucun champ. Un impair est en plan, un pair
/// (sauf 0) en élévation — jamais les deux, ce que la coque ne fait pas. Un
/// sur cinq (2, 7…) est en ORBITE : son vol en est alors la conséquence,
/// comme dans la coque.
fn cadrage(k: i32) -> Cadrage {
    let f = k as f32;
    let regards = [
        Direction::MoinsZ,
        Direction::PlusX,
        Direction::PlusZ,
        Direction::MoinsX,
    ];
    let (cap, pente) = (0.1 * f, -0.05 * f);
    let orbite = (k % 5 == 2).then_some(Orbite {
        pivot: [f * 3.0 + 0.125, 60.0 + f, f * 2.0 - 0.5],
        distance: 3.0 + f,
    });
    Cadrage {
        vol: match orbite {
            Some(o) => o.vue(cap, pente),
            None => Vue {
                position: [f * 10.0 + 0.25, 64.0 + f, -f * 7.5],
                cap,
                pente,
            },
        },
        orbite,
        plan: (k % 2 == 1).then_some(VuePlan {
            centre: [f, -f],
            demi: 16.0 + f,
            cap: -0.3 * f,
        }),
        elevation: (k % 2 == 0 && k != 0).then(|| {
            VueElevation::nouvelle(
                [f / 3.0 + 0.5, 64.0 - f / 7.0, -f * 1.0e-3],
                16.0 + f / 3.0,
                regards[(k / 2).rem_euclid(4) as usize],
            )
            .unwrap()
        }),
        reference: PlanDeReference {
            actif: k % 3 == 0,
            y: 10 * k,
        },
        coupe_3d: k % 4 == 1,
    }
}

fn noms(v: &Vues) -> Vec<String> {
    v.liste().iter().map(|x| x.nom.clone()).collect()
}

fn nom_actif(v: &Vues) -> String {
    v.liste()[v.active()].nom.clone()
}

/// `n` vues, « Principale » puis « Vue 2 »… chacune à son cadrage, et
/// l'active choisie.
fn vues_de(n: usize, active: usize) -> Vues {
    let mut v = Vues::principale(cadrage(0));
    for k in 1..n {
        // L'active retient où l'on est (k − 1) et la neuve y naît ; puis on
        // vole jusqu'à k, que la neuve retient : la vue k est au cadrage k.
        v.ajouter(cadrage(k as i32 - 1)).unwrap();
        v.retenir(cadrage(k as i32));
    }
    v.aller(active, cadrage(n as i32 - 1));
    v
}

// ── la règle d'Axiom ────────────────────────────────────────────────────────

#[test]
fn un_monde_s_ouvre_sur_sa_vue_principale() {
    let v = Vues::principale(cadrage(0));
    assert_eq!(noms(&v), [PRINCIPALE]);
    assert_eq!(v.active(), 0);
    assert!(!v.liste()[0].epinglee);
    assert_eq!(v.liste()[0].cadrage, cadrage(0));
    assert!(!v.is_empty());
}

/// **Une vue retient où l'on était en la quittant, et y ramène** — des
/// onglets de caméra. Reprendre celle où l'on est ne fait rien, et surtout
/// ne retient rien : c'est en la QUITTANT qu'elle retient.
#[test]
fn une_vue_retient_ou_on_la_quitte() {
    let mut v = Vues::principale(cadrage(0));
    assert_eq!(v.ajouter(cadrage(1)), Ok(1));
    assert_eq!(
        v.liste()[0].cadrage,
        cadrage(1),
        "la vue qu'on quitte retient où l'on est"
    );
    assert_eq!(
        v.liste()[1].cadrage,
        cadrage(1),
        "la neuve naît là où l'on est"
    );
    assert_eq!(v.active(), 1, "et elle devient l'active");

    assert_eq!(v.aller(0, cadrage(2)), Some(cadrage(1)));
    assert_eq!(v.active(), 0);
    assert_eq!(v.liste()[1].cadrage, cadrage(2));
    assert_eq!(v.aller(1, cadrage(3)), Some(cadrage(2)));
    assert_eq!(v.liste()[0].cadrage, cadrage(3));

    let avant = v.clone();
    assert_eq!(v.aller(1, cadrage(4)), None, "on y est");
    assert_eq!(v, avant, "rien ne bouge, rien n'est retenu");
    assert_eq!(v.aller(9, cadrage(5)), None, "une vue qui n'existe pas");
    assert_eq!(v, avant);
}

/// **Épinglée, une vue ramène toujours au même endroit** — et recliquer son
/// onglet alors qu'on y est y ramène encore, le conseil d'Axiom. Épingler
/// l'ACTIVE l'épingle là où l'on regarde ; une autre, là où elle ramène déjà.
#[test]
fn une_vue_epinglee_ramene_toujours_au_meme_endroit() {
    let mut v = Vues::principale(cadrage(0));
    v.ajouter(cadrage(1)).unwrap();
    assert_eq!(v.epingler(1, cadrage(2)), Some(true));
    assert_eq!(v.liste()[1].cadrage, cadrage(2), "épinglée là où l'on EST");

    assert_eq!(v.aller(0, cadrage(3)), Some(cadrage(1)));
    assert_eq!(
        v.liste()[1].cadrage,
        cadrage(2),
        "la quitter ne la déplace plus"
    );
    assert_eq!(v.aller(1, cadrage(4)), Some(cadrage(2)));
    assert_eq!(
        v.aller(1, cadrage(5)),
        Some(cadrage(2)),
        "recliquée sur place : retour à l'épingle"
    );
    assert_eq!(v.liste()[1].cadrage, cadrage(2));

    assert_eq!(v.epingler(0, cadrage(6)), Some(true));
    assert_eq!(
        v.liste()[0].cadrage,
        cadrage(4),
        "une autre vue s'épingle là où on l'a quittée, pas là où l'on est"
    );

    assert_eq!(v.epingler(1, cadrage(7)), Some(false));
    assert_eq!(
        v.liste()[1].cadrage,
        cadrage(2),
        "désépingler ne bouge rien"
    );
    assert_eq!(v.aller(0, cadrage(8)), Some(cadrage(4)));
    assert_eq!(
        v.liste()[1].cadrage,
        cadrage(8),
        "désépinglée, elle retient de nouveau"
    );
    assert_eq!(v.epingler(5, cadrage(9)), None);
}

// ── les noms ────────────────────────────────────────────────────────────────

/// **Une vue neuve prend le premier nom libre**, à la casse près : deux
/// onglets « vue 4 » et « Vue 4 » côte à côte ne se distingueraient pas.
#[test]
fn une_vue_neuve_prend_le_premier_nom_libre() {
    let mut v = Vues::principale(cadrage(0));
    v.ajouter(cadrage(0)).unwrap();
    v.ajouter(cadrage(0)).unwrap();
    assert_eq!(noms(&v), ["Principale", "Vue 2", "Vue 3"]);
    v.renommer(1, "vue 4").unwrap();
    v.ajouter(cadrage(0)).unwrap();
    assert_eq!(noms(&v), ["Principale", "vue 4", "Vue 3", "Vue 5"]);
    v.retirer(2).unwrap();
    for _ in 0..6 {
        v.ajouter(cadrage(0)).unwrap();
    }
    let mut cles: Vec<String> = noms(&v).iter().map(|n| n.to_lowercase()).collect();
    cles.sort();
    cles.dedup();
    assert_eq!(
        cles.len(),
        v.len(),
        "jamais deux fois le même nom : {:?}",
        noms(&v)
    );
}

#[test]
fn pas_plus_de_vues_que_le_plafond() {
    let mut v = Vues::principale(cadrage(0));
    for k in 1..VUES_MAX {
        assert_eq!(v.ajouter(cadrage(k as i32)), Ok(k));
    }
    let avant = v.clone();
    assert!(v.ajouter(cadrage(1)).is_err());
    assert_eq!(v, avant, "refusée, elle ne retient même pas où l'on est");
}

/// **Un nom se vérifie** : les blancs du bord partent ; vide, sur deux
/// lignes, trop long ou déjà pris, il se REFUSE — et la vue garde le sien.
#[test]
fn un_nom_de_vue_se_verifie() {
    let mut v = Vues::principale(cadrage(0));
    v.ajouter(cadrage(0)).unwrap();
    assert_eq!(v.renommer(1, "  Donjon  "), Ok(()));
    assert_eq!(v.liste()[1].nom, "Donjon", "les blancs du bord partent");
    for nom in [
        "",
        "   ",
        "deux\nlignes",
        "tab\tulation",
        "PRINCIPALE",
        "principale",
    ] {
        assert!(v.renommer(1, nom).is_err(), "{nom:?} accepté");
        assert_eq!(v.liste()[1].nom, "Donjon", "refusé, le nom reste");
    }
    // Des CARACTÈRES, pas des octets : 32 syllabes de hangeul en font 96.
    let long = "성".repeat(NOM_MAX);
    assert_eq!(v.renommer(1, &long), Ok(()));
    assert!(v.renommer(1, &format!("{long}성")).is_err());
    assert_eq!(
        v.renommer(0, "PRINCIPALE"),
        Ok(()),
        "son propre nom n'est pas un doublon"
    );
    assert!(v.renommer(7, "ailleurs").is_err());
}

// ── retirer, déplacer ───────────────────────────────────────────────────────

/// **Retirer une vue ne change jamais de vue sous la main** — sauf l'active
/// elle-même, qui passe à sa voisine de gauche, comme un onglet qu'on ferme.
/// La dernière reste : on regarde toujours depuis quelque part.
#[test]
fn retirer_une_vue_garde_l_active_ou_passe_a_sa_voisine() {
    let mut v = vues_de(4, 2);
    assert_eq!(nom_actif(&v), "Vue 3");
    assert_eq!(v.retirer(3), Ok(None), "après l'active : rien à faire");
    assert_eq!(nom_actif(&v), "Vue 3");
    assert_eq!(
        v.retirer(0),
        Ok(None),
        "avant l'active : elle glisse d'un cran"
    );
    assert_eq!(nom_actif(&v), "Vue 3");
    assert_eq!(noms(&v), ["Vue 2", "Vue 3"]);
    let gauche = v.liste()[0].cadrage;
    assert_eq!(
        v.retirer(1),
        Ok(Some(gauche)),
        "l'active : sa voisine de gauche"
    );
    assert_eq!(nom_actif(&v), "Vue 2");
    assert!(v.retirer(0).is_err(), "la dernière reste");
    assert_eq!(v.len(), 1);
    assert!(v.retirer(4).is_err());

    let mut v = vues_de(3, 0);
    let droite = v.liste()[1].cadrage;
    assert_eq!(
        v.retirer(0),
        Ok(Some(droite)),
        "la première active : sa voisine de droite"
    );
    assert_eq!(nom_actif(&v), "Vue 2");

    // Au milieu, c'est la GAUCHE — celle de droite glisserait sous la
    // souris.
    let mut v = vues_de(4, 2);
    let gauche = v.liste()[1].cadrage;
    assert_eq!(v.retirer(2), Ok(Some(gauche)));
    assert_eq!(nom_actif(&v), "Vue 2");
}

/// **Déplacer pose la vue à la place DITE, et l'active reste la même VUE** —
/// pour chaque départ, chaque arrivée, chaque active. Le cran de trop des
/// glisser-déposer (l'indice vu à l'écran compte encore l'élément qu'on
/// déplace) est exclu par la définition : `vers` se compte dans la liste
/// d'arrivée.
#[test]
fn deplacer_pose_a_la_place_dite_et_garde_l_active() {
    for active in 0..5 {
        for i in 0..5 {
            for vers in 0..5 {
                let mut v = vues_de(5, active);
                let actif = nom_actif(&v);
                let bouge = v.liste()[i].nom.clone();
                let reste: Vec<String> = noms(&v).into_iter().filter(|n| *n != bouge).collect();
                let ok = v.deplacer(i, vers);
                assert_eq!(ok, i != vers, "{i} → {vers}");
                assert_eq!(v.liste()[vers].nom, bouge, "{i} → {vers} : à la place dite");
                let autres: Vec<String> = noms(&v).into_iter().filter(|n| *n != bouge).collect();
                assert_eq!(
                    autres, reste,
                    "{i} → {vers} : les autres gardent leur ordre"
                );
                assert_eq!(nom_actif(&v), actif, "{i} → {vers}, active {active}");
            }
        }
    }
    let mut v = vues_de(5, 0);
    assert!(!v.deplacer(0, 5));
    assert!(!v.deplacer(5, 0));
}

// ── le fichier ──────────────────────────────────────────────────────────────

fn bits(c: &Cadrage) -> Vec<u32> {
    let mut v: Vec<u32> = c.vol.position.iter().map(|f| f.to_bits()).collect();
    v.extend([c.vol.cap.to_bits(), c.vol.pente.to_bits()]);
    if let Some(p) = c.plan {
        v.extend([p.centre[0], p.centre[1], p.demi, p.cap].map(f32::to_bits));
    }
    if let Some(e) = c.elevation {
        v.extend([e.centre[0], e.centre[1], e.centre[2], e.demi].map(f32::to_bits));
        v.extend(e.regard().pas().map(|p| p as u32));
    }
    if let Some(o) = c.orbite {
        v.extend([o.pivot[0], o.pivot[1], o.pivot[2], o.distance].map(f32::to_bits));
    }
    v
}

fn quatre_vues_variees() -> Vues {
    let mut v = Vues::principale(cadrage(0));
    for (k, nom) in [
        (1, "Tour nord"),
        (2, "Cour d'honneur"),
        (3, "성벽 — l'ouest"),
    ] {
        v.ajouter(cadrage(k)).unwrap();
        v.renommer(k as usize, nom).unwrap();
    }
    // Les deux bornes du plan de référence se relisent : le bas ci-dessous,
    // le haut ici — et −0, que `==` confond avec 0. ÉPINGLÉE à ce cadrage :
    // sinon la vue suivante le lui ferait oublier, l'active retenant où
    // l'on est quand on en ajoute une.
    let mut haut = cadrage(3);
    haut.vol.position[1] = -0.0;
    haut.reference = PlanDeReference {
        actif: false,
        y: PLAN_Y.1,
    };
    // Et une élévation à des flottants qui ne s'écrivent pas en peu de
    // chiffres, au zoom le plus serré — la borne que le plan ne prend pas.
    haut.plan = None;
    haut.elevation = VueElevation::nouvelle(
        [f32::MAX, -1.0 / 3.0, -f32::MIN_POSITIVE],
        DEMI_PLAN.0,
        Direction::MoinsZ,
    );
    v.retenir(haut);
    v.epingler(3, haut);
    // Des flottants qui ne s'écrivent pas en peu de chiffres. `0.1 + 0.2`
    // n'en était pas un : en f32 il vaut 0,3 tout rond (en f64, non), et une
    // écriture à trois décimales le relisait au bit près.
    let etrange = Cadrage {
        vol: Vue {
            position: [1.0 / 3.0, -200.0 / 3.0, 1.0e-30],
            cap: std::f32::consts::PI * 7.0,
            pente: PENTE_MAX,
        },
        orbite: None,
        plan: Some(VuePlan {
            centre: [f32::MAX, f32::MIN_POSITIVE],
            demi: DEMI_PLAN.1,
            cap: -1.0e-45,
        }),
        elevation: None,
        reference: PlanDeReference {
            actif: true,
            y: PLAN_Y.0,
        },
        coupe_3d: true,
    };
    v.ajouter(etrange).unwrap();
    v.epingler(2, cadrage(0));
    v.aller(1, etrange);
    // Ce que la fixture prétend porter, elle le porte : une vue qui en
    // retient une autre en route perdrait la valeur qu'on voulait relire —
    // c'est arrivé à la borne haute, et rien ne rougissait.
    let c: Vec<Cadrage> = v.liste().iter().map(|x| x.cadrage).collect();
    assert!(
        c.iter().any(|c| c.reference.y == PLAN_Y.1),
        "la borne haute"
    );
    assert!(
        c.iter().any(|c| c.reference.y == PLAN_Y.0),
        "la borne basse"
    );
    assert!(c.iter().any(|c| c.orbite.is_some()), "une vue en orbite");
    let elevations: Vec<VueElevation> = c.iter().filter_map(|c| c.elevation).collect();
    assert!(
        elevations.iter().any(|e| e.demi == DEMI_PLAN.0),
        "l'élévation au zoom le plus serré"
    );
    assert!(
        elevations.len() >= 2
            && elevations
                .iter()
                .any(|e| e.regard() != elevations[0].regard()),
        "deux élévations, deux regards : {elevations:?}"
    );
    for (i, a) in c.iter().enumerate() {
        for b in &c[..i] {
            assert_ne!(a, b, "deux vues de la fixture au même cadrage");
        }
    }
    v
}

/// **Une vue rouverte est la même vue, au bit près** — noms à espaces,
/// accents, hangeul ; et réécrite, le même texte.
#[test]
fn le_fichier_rend_les_memes_vues_au_bit_pres() {
    let v = quatre_vues_variees();
    let t = vues::encoder(&v);
    let r = vues::decoder(&t).expect("le fichier se relit");
    assert_eq!(r, v);
    for (a, b) in r.liste().iter().zip(v.liste()) {
        assert_eq!(bits(&a.cadrage), bits(&b.cadrage), "{}", a.nom);
    }
    assert_eq!(vues::encoder(&r), t, "réécrit, le même texte");
    // Un éditeur de texte sous Windows : fins de ligne CRLF, ligne vide en
    // plus à la fin.
    let windows = format!("{}\r\n", t.replace('\n', "\r\n"));
    assert_eq!(vues::decoder(&windows), Some(v));
}

/// Le texte, champ `champ` de la ligne `ligne` remplacé — les champs d'une
/// ligne de vue : 0 « vue », 1 épinglée, 2 à 4 la position, 5 cap, 6 pente,
/// 7 plan, 8 référence active, 9 sa hauteur, 10 coupe, 11 élévation, 12
/// orbite, 13 le nom.
fn changer(t: &str, ligne: usize, champ: usize, valeur: &str) -> String {
    let mut lignes: Vec<String> = t.lines().map(str::to_string).collect();
    let mut champs: Vec<String> = lignes[ligne].splitn(14, ' ').map(str::to_string).collect();
    champs[champ] = valeur.to_string();
    lignes[ligne] = champs.join(" ");
    lignes.join("\n") + "\n"
}

/// **Au moindre doute, le fichier ne se relit pas** : une vue à moitié
/// comprise ramènerait ailleurs que là où on l'a laissée. Chaque faute est
/// prise une à une sur un fichier par ailleurs valide.
#[test]
fn au_moindre_doute_le_fichier_ne_se_relit_pas() {
    let v = vues_de(3, 1);
    let t = vues::encoder(&v);
    assert_eq!(vues::decoder(&t), Some(v.clone()), "le témoin se relit");
    // Les lignes : 0 l'en-tête, 1 l'active, 2 à 4 les vues, 5 la fin. La
    // vue 1 (ligne 3) a un plan : son champ 7 a quatre nombres ; la vue 2
    // (ligne 4), une élévation — son champ 11 en a quatre et un regard — et
    // une orbite, son champ 12.
    // TÉMOINS : changer un champ pour une valeur juste se relit — sans eux,
    // un décodeur qui refuserait tout passerait ce test.
    for (ligne, champ, valeur) in [
        (4, 11, "1,2,3,16,sud"),
        (4, 11, "-"),
        (3, 11, "-"),
        (4, 7, "-"),
        (4, 12, "-"),
        (3, 13, "Un nom"),
    ] {
        assert!(
            vues::decoder(&changer(&t, ligne, champ, valeur)).is_some(),
            "témoin ligne {ligne}, champ {champ} = « {valeur} »"
        );
    }
    let mut fautes: Vec<(String, String)> = vec![
        (
            "version à venir".into(),
            t.replace("titiforge-vues 3", "titiforge-vues 4"),
        ),
        (
            "version zéro".into(),
            t.replace("titiforge-vues 3", "titiforge-vues 0"),
        ),
        (
            "version illisible".into(),
            t.replace("titiforge-vues 3", "titiforge-vues trois"),
        ),
        (
            "version collée".into(),
            t.replace("titiforge-vues 3", "titiforge-vues3"),
        ),
        (
            "en-tête".into(),
            t.replace("titiforge-vues 3", "titiforge 3"),
        ),
        (
            "active hors liste".into(),
            t.replace("active 1", "active 3"),
        ),
        ("active négative".into(), t.replace("active 1", "active -1")),
        (
            "active illisible".into(),
            t.replace("active 1", "active un"),
        ),
        ("sans fin".into(), t.replace("fin\n", "")),
        ("après la fin".into(), format!("{t}vue\n")),
        ("ligne inconnue".into(), t.replace("fin\n", "vue?\nfin\n")),
        (
            "aucune vue".into(),
            "titiforge-vues 3\nactive 0\nfin\n".into(),
        ),
    ];
    for (nom, champ, valeur) in [
        ("épinglée ni 0 ni 1", 1, "2"),
        ("x NaN", 2, "NaN"),
        ("y infini", 3, "inf"),
        ("z −infini", 4, "-inf"),
        ("cap qui déborde", 5, "1e40"),
        ("pente au-delà de la verticale", 6, "1.6"),
        ("pente au-delà, vers le bas", 6, "-1.6"),
        ("plan à trois nombres", 7, "1,2,3"),
        ("plan à cinq nombres", 7, "1,2,16,4,5"),
        ("plan trop large", 7, "1,2,3000,4"),
        ("plan trop serré", 7, "1,2,1,4"),
        ("plan NaN", 7, "1,2,NaN,4"),
        ("référence ni 0 ni 1", 8, "oui"),
        ("référence trop haute", 9, "321"),
        ("référence trop basse", 9, "-65"),
        ("référence non entière", 9, "1.5"),
        ("coupe ni 0 ni 1", 10, "2"),
        // Une élévation JUSTE, sur une vue en plan : les deux à la fois ne
        // sortent d'aucune bascule.
        ("plan et élévation", 11, "1,2,3,16,nord"),
        ("nom vide", 13, ""),
        ("nom à blanc devant", 13, " Vue 2"),
        ("nom déjà pris", 13, "principale"),
        ("nom trop long", 13, &"x".repeat(NOM_MAX + 1)),
    ] {
        fautes.push((nom.into(), changer(&t, 3, champ, valeur)));
    }
    // Les fautes d'orbite se prennent sur la vue qui en a une. Un œil qui
    // n'est pas derrière son pivot ne sort d'aucun geste ; une distance hors
    // bornes non plus, même avec l'œil qui va avec — calculé ici.
    let o = v.liste()[2].cadrage.orbite.expect("la vue 2 est en orbite");
    let (cap, pente) = (v.liste()[2].cadrage.vol.cap, v.liste()[2].cadrage.vol.pente);
    let [ox, oy, oz] = o.pivot;
    for (nom, valeur) in [
        ("orbite à trois nombres", format!("{ox},{oy},{oz}")),
        (
            "orbite à cinq nombres",
            format!("{ox},{oy},{oz},{},1", o.distance),
        ),
        ("orbite NaN", format!("NaN,{oy},{oz},{}", o.distance)),
        ("orbite infinie", format!("{ox},{oy},{oz},inf")),
        (
            "œil qui n'est pas derrière son pivot",
            format!("{},{oy},{oz},{}", ox + 1.0, o.distance),
        ),
        (
            "œil plus loin que l'orbite",
            format!("{ox},{oy},{oz},{}", o.distance * 2.0),
        ),
    ] {
        fautes.push((nom.into(), changer(&t, 4, 12, &valeur)));
    }
    for (nom, distance) in [
        ("orbite trop proche", DISTANCE_ORBITE.0 * 0.5),
        ("orbite trop lointaine", DISTANCE_ORBITE.1 * 2.0),
    ] {
        let hors = Orbite {
            pivot: o.pivot,
            distance,
        };
        let w = hors.vue(cap, pente);
        let mut x = changer(&t, 4, 12, &format!("{ox},{oy},{oz},{distance}"));
        for (k, c) in w.position.iter().enumerate() {
            x = changer(&x, 4, 2 + k, &c.to_string());
        }
        fautes.push((nom.into(), x));
    }
    // Les fautes d'élévation se prennent sur la vue qui N'A PAS de plan :
    // sur l'autre, elles seraient refusées pour une autre raison.
    for (nom, valeur) in [
        ("élévation à quatre champs", "1,2,3,16"),
        ("élévation à six champs", "1,2,3,16,nord,1"),
        ("élévation sans regard", "1,2,3,16,"),
        ("élévation vers le haut", "1,2,3,16,haut"),
        ("élévation vers le bas", "1,2,3,16,bas"),
        ("élévation vers nulle part", "1,2,3,16,nord-est"),
        ("élévation en capitales", "1,2,3,16,Nord"),
        ("élévation trop large", "1,2,3,3000,nord"),
        ("élévation trop serrée", "1,2,3,1,nord"),
        ("élévation NaN", "NaN,2,3,16,nord"),
        ("élévation infinie", "1,inf,3,16,nord"),
        ("élévation au zoom NaN", "1,2,3,NaN,nord"),
    ] {
        fautes.push((nom.into(), changer(&t, 4, 11, valeur)));
    }
    let mut trop = vues::encoder(&vues_de(VUES_MAX, 0));
    trop = trop.replace(
        "fin\n",
        &format!(
            "{}fin\n",
            t.lines()
                .nth(2)
                .unwrap()
                .replace("Principale", "Encore une")
                + "\n"
        ),
    );
    fautes.push(("une vue de trop".into(), trop));
    for (nom, texte) in &fautes {
        assert_eq!(vues::decoder(texte), None, "{nom} : se relit\n{texte}");
    }
}

/// **Un fichier coupé ne se relit pas**, où qu'on le coupe — au milieu d'un
/// nom il donnerait sinon une vue au nom raccourci. Seule la coupure du
/// dernier saut de ligne garde tout.
#[test]
fn un_fichier_coupe_ne_se_relit_pas() {
    let v = quatre_vues_variees();
    let t = vues::encoder(&v);
    for n in (0..t.len()).filter(|&n| t.is_char_boundary(n)) {
        match vues::decoder(&t[..n]) {
            None => {}
            Some(r) => assert!(
                n == t.len() - 1 && r == v,
                "coupé à {n} octets, il se relit : {:?}",
                &t[..n]
            ),
        }
    }
}

/// **Un fichier de la version 1 se relit encore** — écrit avant que les
/// vues retiennent l'élévation : il n'en porte aucune, rend les mêmes vues,
/// et se RÉÉCRIT en version 2. Le texte est tapé tel que l'ancien encodeur
/// l'écrivait, pas fabriqué par celui d'aujourd'hui.
#[test]
fn un_fichier_de_la_version_1_se_relit_encore() {
    let v1 = "titiforge-vues 1\nactive 1\n\
              vue 0 0.5 70 0.5 0 0 - 0 64 0 Principale\n\
              vue 1 1 2 3 0.1 -0.05 1,-1,17,-0.3 1 10 1 Tour nord\n\
              fin\n";
    let v = vues::decoder(v1).expect("la version 1 se relit");
    assert_eq!(noms(&v), ["Principale", "Tour nord"]);
    assert_eq!(v.active(), 1);
    let tour = &v.liste()[1];
    assert!(tour.epinglee);
    assert_eq!(tour.cadrage.vol.position, [1.0, 2.0, 3.0]);
    assert_eq!(
        tour.cadrage.plan,
        Some(VuePlan {
            centre: [1.0, -1.0],
            demi: 17.0,
            cap: -0.3,
        })
    );
    assert_eq!(
        tour.cadrage.reference,
        PlanDeReference { actif: true, y: 10 }
    );
    assert!(tour.cadrage.coupe_3d);
    assert!(v.liste().iter().all(|x| x.cadrage.elevation.is_none()));
    let t = vues::encoder(&v);
    assert!(t.starts_with("titiforge-vues 3\n"), "{t}");
    assert_eq!(vues::decoder(&t), Some(v), "réécrit, il se relit pareil");
    // Une ligne de la version 2 sous un en-tête de version 1 garde son
    // élévation dans le NOM — « - Tour » —, et une de la version 1 sous un
    // en-tête de version 2 ne se lit pas : son nom n'est pas une élévation.
    assert_eq!(
        vues::decoder(&v1.replace("titiforge-vues 1", "titiforge-vues 2")),
        None
    );
}

/// **Un fichier de la version 2 se relit encore** — écrit avant que les
/// vues retiennent l'orbite : ses vues n'en ont aucune, leur élévation
/// reste, et il se RÉÉCRIT en version 3. Tapé tel que l'encodeur de la
/// version 2 l'écrivait.
#[test]
fn un_fichier_de_la_version_2_se_relit_encore() {
    let v2 = "titiforge-vues 2\nactive 0\n\
              vue 0 0.5 70 0.5 0 0 - 0 64 0 - Principale\n\
              vue 0 1 2 3 0.1 -0.05 - 1 10 0 4,65,6,16,sud Cour\n\
              fin\n";
    let v = vues::decoder(v2).expect("la version 2 se relit");
    assert_eq!(noms(&v), ["Principale", "Cour"]);
    assert!(v.liste().iter().all(|x| x.cadrage.orbite.is_none()));
    let e = v.liste()[1].cadrage.elevation.expect("son élévation reste");
    assert_eq!(
        (e.centre, e.demi, e.regard()),
        ([4.0, 65.0, 6.0], 16.0, Direction::PlusZ)
    );
    let t = vues::encoder(&v);
    assert!(t.starts_with("titiforge-vues 3\n"), "{t}");
    assert_eq!(vues::decoder(&t), Some(v), "réécrit, il se relit pareil");
    // Une ligne de la version 2 sous un en-tête de version 3 ne se lit pas :
    // son nom n'est pas une orbite.
    assert_eq!(
        vues::decoder(&v2.replace("titiforge-vues 2", "titiforge-vues 3")),
        None
    );
}

// ── le disque ───────────────────────────────────────────────────────────────

/// **Le fichier d'un monde vit À CÔTÉ des séances, sous la même clé** : le
/// même monde, le même fichier ; deux mondes du même nom dans deux dossiers,
/// deux fichiers.
#[test]
fn le_fichier_des_vues_est_a_cote_des_seances_sous_leur_cle() {
    let donnees = Jetable::neuf("vues-donnees");
    let seances = donnees.chemin().join("seances");
    let a = Jetable::neuf("vues-a");
    let b = Jetable::neuf("vues-b");
    for d in [a.chemin(), b.chemin()] {
        std::fs::create_dir_all(d.join("monde")).unwrap();
    }
    let (ma, mb) = (a.chemin().join("monde"), b.chemin().join("monde"));
    let f = vues::fichier_de(&seances, &ma).unwrap();
    let seance = tf_world::session::dossier_de(&seances, &ma);
    assert!(
        f.starts_with(donnees.chemin().join("vues")),
        "{}",
        f.display()
    );
    assert!(
        !f.starts_with(&seance),
        "jamais DANS la séance : {}",
        f.display()
    );
    assert_eq!(f.extension().unwrap(), "txt");
    assert_eq!(f.file_stem(), seance.file_name(), "la clé de la séance");
    assert_eq!(
        vues::fichier_de(&seances, &a.chemin().join("monde").join("..").join("monde")),
        Some(f.clone()),
        "le même monde par un autre chemin : le même fichier"
    );
    assert_ne!(
        vues::fichier_de(&seances, &mb),
        Some(f),
        "un autre monde du même nom"
    );
}

/// **La décision qui porte tout** : une séance qui n'a plus rien à reprendre
/// efface son dossier en se fermant — après chaque « Écrire dans la save ».
/// Les vues, elles, restent.
#[test]
fn les_vues_survivent_a_une_seance_effacee() {
    let donnees = Jetable::neuf("vues-survie");
    let seances = donnees.chemin().join("seances");
    let monde = Jetable::neuf("vues-survie-monde");
    semer(monde.chemin(), 1, 1);
    let (s, _, _) = Seance::ouvrir(&seances, monde.chemin()).unwrap();
    let f = vues::fichier_de(&seances, monde.chemin()).unwrap();
    let v = quatre_vues_variees();
    vues::ecrire(&f, &vues::encoder(&v)).unwrap();
    assert!(
        matches!(s.fermer().unwrap(), Fermeture::Effacee),
        "rien en attente : la séance s'efface"
    );
    assert!(!tf_world::session::dossier_de(&seances, monde.chemin()).exists());
    match vues::lire(&f) {
        Lecture::Lues(r) => assert_eq!(r, v),
        autre => panic!("les vues ont disparu avec la séance : {autre:?}"),
    }
}

/// **Lire et écrire** : absent n'est pas une faute ; l'écriture crée ses
/// dossiers et ne laisse rien derrière elle ; illisible, le fichier part à
/// côté au lieu d'être écrasé.
#[test]
fn lire_et_ecrire_le_fichier_des_vues() {
    let d = Jetable::neuf("vues-disque");
    let f = d.chemin().join("profond").join("vues").join("m.txt");
    assert!(matches!(vues::lire(&f), Lecture::Absent));
    let v = vues_de(3, 2);
    vues::ecrire(&f, &vues::encoder(&v)).unwrap();
    assert!(matches!(vues::lire(&f), Lecture::Lues(r) if r == v));
    let restes: Vec<_> = std::fs::read_dir(f.parent().unwrap())
        .unwrap()
        .map(|x| x.unwrap().file_name())
        .collect();
    assert_eq!(
        restes,
        [std::ffi::OsString::from("m.txt")],
        "aucun fichier temporaire"
    );
    vues::ecrire(&f, &vues::encoder(&vues_de(2, 0))).unwrap();
    assert!(
        matches!(vues::lire(&f), Lecture::Lues(r) if r == vues_de(2, 0)),
        "réécrit par-dessus"
    );

    std::fs::write(&f, "n'importe quoi").unwrap();
    let Lecture::Illisible(de_cote) = vues::lire(&f) else {
        panic!("un fichier illisible doit se dire");
    };
    assert_eq!(
        std::fs::read_to_string(&de_cote).unwrap(),
        "n'importe quoi",
        "mis de côté, intact"
    );
    assert!(!f.exists());
    assert!(matches!(vues::lire(&f), Lecture::Absent));

    // Des octets qui ne sont pas du texte : un contenu fautif, mis de côté.
    std::fs::write(&f, [0xff, 0xfe, 0x00, b'v']).unwrap();
    let lu = vues::lire(&f);
    assert!(lu.laisse_ecrire());
    let Lecture::Illisible(de_cote) = lu else {
        panic!("des octets qui ne sont pas du texte : {lu:?}");
    };
    assert_eq!(std::fs::read(&de_cote).unwrap(), [0xff, 0xfe, 0x00, b'v']);
    for lu in [Lecture::Absent, Lecture::Lues(vues_de(1, 0))] {
        assert!(lu.laisse_ecrire(), "{lu:?}");
    }
}

/// **Un fichier qu'on n'a pas pu LIRE ne s'écrase pas** — ni mis de côté :
/// rien ne dit qu'il est abîmé. Sous Windows, l'antivirus qui l'ouvre au
/// mauvais moment suffit ; écrire par-dessus en partant perdrait des vues
/// parfaitement bonnes.
#[test]
fn un_fichier_qu_on_n_a_pas_pu_lire_ne_s_ecrase_pas() {
    let d = Jetable::neuf("vues-inaccessible");
    // Un dossier là où le fichier devrait être : il ne s'ouvre pas.
    let f = d.chemin().join("m.txt");
    std::fs::create_dir_all(f.join("dedans")).unwrap();
    let lu = vues::lire(&f);
    assert!(matches!(lu, Lecture::Inaccessible(_)), "{lu:?}");
    assert!(!lu.laisse_ecrire(), "rien ne s'écrira par-dessus");
    assert!(f.join("dedans").is_dir(), "laissé tel quel");

    // Illisible, mais impossible à mettre de côté : il reste où il est.
    let g = d.chemin().join("n.txt");
    std::fs::write(&g, "abîmé").unwrap();
    std::fs::create_dir_all(d.chemin().join("n.txt.illisible").join("occupe")).unwrap();
    let lu = vues::lire(&g);
    assert!(matches!(lu, Lecture::Inaccessible(_)), "{lu:?}");
    assert!(!lu.laisse_ecrire());
    assert_eq!(std::fs::read_to_string(&g).unwrap(), "abîmé", "intact");

    let mut e = etat();
    let ici = e.cadrage();
    e.message = "monde ouvert : Essai".into();
    e.nouvelle_vue();
    e.message = "monde ouvert : Essai".into();
    e.reprendre_vues(Lecture::Inaccessible("accès refusé".into()));
    assert_eq!(e.vues, Vues::principale(ici));
    assert!(
        e.message.starts_with("monde ouvert : Essai · "),
        "{}",
        e.message
    );
    assert!(e.message.contains("accès refusé"), "{}", e.message);
    assert!(e.message.contains("rien ne s'écrira"), "{}", e.message);
}

// ── l'état ──────────────────────────────────────────────────────────────────

fn etat() -> Etat {
    Etat::cadre([0.0; 3], [64.0; 3], 1.0)
}

fn modele() -> tf_render::Camera {
    tf_render::Camera {
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    }
}

/// **Ctrl+T enregistre, Ctrl+1 ramène l'IMAGE entière** — le vol, le plan,
/// le plan de référence et la coupe : une vue « Étage » en plan coupe à
/// l'étage, la règle de Revit.
#[test]
fn ctrl_t_puis_ctrl_1_ramene_l_image_entiere() {
    let mut e = etat();
    e.vue = Vue::nouvelle([5.0, 70.0, -3.0], 0.4, -0.2);
    e.plan = PlanDeReference { actif: true, y: 70 };
    e.agir(Action::VueEnPlan);
    assert!(e.en_plan.is_some());
    let a = (e.camera(&modele()), e.cadrage());
    assert_eq!(e.touche(Touche::Lettre('t'), true, false), Reaction::Prise);
    assert_eq!(e.vues.len(), 2);
    assert_eq!(
        e.message,
        "vue « Vue 2 » enregistrée — Ctrl+2 pour y revenir"
    );

    e.agir(Action::VueEnPlan);
    e.vue = Vue::nouvelle([-40.0, 90.0, 12.0], -2.0, 0.6);
    e.plan = PlanDeReference {
        actif: true,
        y: 100,
    };
    e.coupe_3d = true;
    let b = (e.camera(&modele()), e.cadrage());
    assert_ne!(a.0, b.0);

    e.touche(Touche::Chiffre(1), true, false);
    assert_eq!(e.vues.active(), 0);
    assert_eq!(
        (e.camera(&modele()), e.cadrage()),
        a,
        "Ctrl+1 : l'image de la principale"
    );
    assert_eq!(e.message, "vue « Principale »");
    e.touche(Touche::Chiffre(2), true, false);
    assert_eq!(
        (e.camera(&modele()), e.cadrage()),
        b,
        "Ctrl+2 : celle de la vue 2"
    );
    e.touche(Touche::Chiffre(2), true, false);
    assert_eq!(e.message, "vue « Vue 2 » : on y est");
}

/// **Une vue enregistrée en élévation y ramène**, et une vue est en plan OU
/// en élévation : aller à l'une quitte l'autre, dans les deux sens.
#[test]
fn une_vue_en_elevation_y_ramene() {
    let mut e = etat();
    e.vue = Vue::nouvelle([5.0, 70.0, -3.0], 0.4, -0.2);
    e.agir(Action::VueEnElevation);
    let a = (e.camera(&modele()), e.cadrage());
    assert!(a.1.elevation.is_some() && a.1.plan.is_none(), "{:?}", a.1);
    assert_eq!(e.touche(Touche::Lettre('t'), true, false), Reaction::Prise);

    // Dans la vue 2 : retour au vol, puis le plan.
    e.agir(Action::VueEnElevation);
    assert!(e.en_elevation.is_none());
    e.plan = PlanDeReference { actif: true, y: 70 };
    e.agir(Action::VueEnPlan);
    let b = (e.camera(&modele()), e.cadrage());
    assert!(b.1.plan.is_some() && b.1.elevation.is_none(), "{:?}", b.1);

    e.touche(Touche::Chiffre(1), true, false);
    assert_eq!(
        (e.camera(&modele()), e.cadrage()),
        a,
        "Ctrl+1 : l'élévation, à l'identique"
    );
    assert!(e.en_plan.is_none(), "l'élévation chasse le plan");
    e.touche(Touche::Chiffre(2), true, false);
    assert_eq!((e.camera(&modele()), e.cadrage()), b, "Ctrl+2 : le plan");
    assert!(e.en_elevation.is_none(), "le plan chasse l'élévation");
}

/// **Le niveau actif suit le plan de la vue** : l'inspecteur montre l'étage
/// comme si on l'avait choisi. Un plan qu'aucun niveau ne porte laisse le
/// niveau tel quel.
#[test]
fn le_niveau_actif_suit_le_plan_de_la_vue() {
    let mut e = etat();
    e.niveaux.liste = vec![
        Niveau {
            nom: "Rez".into(),
            y: 64,
        },
        Niveau {
            nom: "Étage".into(),
            y: 69,
        },
    ];
    e.activer_niveau(0);
    e.nouvelle_vue();
    e.activer_niveau(1);
    e.aller_a_la_vue(0);
    assert_eq!((e.plan.y, e.niveaux.actif), (64, 0));
    e.aller_a_la_vue(1);
    assert_eq!((e.plan.y, e.niveaux.actif), (69, 1));
    e.plan.y = 200;
    e.aller_a_la_vue(0);
    e.aller_a_la_vue(1);
    assert_eq!(e.plan.y, 200);
    assert_eq!(
        e.niveaux.actif, 0,
        "200 n'est aucun niveau : il reste celui d'avant"
    );
}

#[test]
fn une_vue_absente_le_dit_et_ne_bouge_rien() {
    let mut e = etat();
    let avant = e.cadrage();
    e.touche(Touche::Chiffre(5), true, false);
    assert_eq!(
        e.message,
        "pas de vue n° 5 — Ctrl+T en enregistre une là où l'on est"
    );
    assert_eq!(e.cadrage(), avant);
    // Au-delà de neuf, pas de raccourci à promettre.
    for _ in 0..9 {
        e.nouvelle_vue();
    }
    assert_eq!(e.message, "vue « Vue 10 » enregistrée");
}

/// **Renommer passe par l'état** : un nom refusé laisse la vue intacte, le
/// dit, et n'a rien à écrire.
#[test]
fn renommer_une_vue_par_l_etat() {
    let mut e = etat();
    e.nouvelle_vue();
    assert!(e.vues_a_garder().is_some(), "une vue de plus : à écrire");
    assert!(e.vues_a_garder().is_none(), "une fois");
    e.commencer_renommage(1);
    assert_eq!(e.renommage_vue, Some((1, "Vue 2".to_string())));
    e.renommage_vue.as_mut().unwrap().1 = "Donjon".into();
    e.finir_renommage();
    assert_eq!(e.vues.liste()[1].nom, "Donjon");
    assert_eq!(e.message, "vue renommée « Donjon »");
    assert!(e.renommage_vue.is_none());
    assert!(e.vues_a_garder().is_some());

    e.commencer_renommage(1);
    e.renommage_vue.as_mut().unwrap().1 = "principale".into();
    e.finir_renommage();
    assert_eq!(e.vues.liste()[1].nom, "Donjon");
    assert_eq!(e.message, "« principale » est déjà le nom d'une vue");
    assert!(e.renommage_vue.is_none(), "le champ se referme");
    assert!(e.vues_a_garder().is_none(), "refusé : rien à écrire");
    e.commencer_renommage(4);
    assert!(e.renommage_vue.is_none(), "une vue qui n'existe pas");
}

/// **Épingler, retirer, déplacer par l'état** : chacun le dit, chacun a
/// quelque chose à écrire ; retirer l'active ramène l'image de sa voisine.
#[test]
fn epingler_retirer_deplacer_par_l_etat() {
    let mut e = etat();
    e.vue = Vue::nouvelle([1.0, 80.0, 1.0], 0.2, -0.4);
    let a = e.cadrage();
    e.nouvelle_vue();
    e.vue = Vue::nouvelle([90.0, 75.0, 30.0], 1.2, -0.1);
    e.vues_a_garder();

    e.epingler_vue(1);
    assert!(e.vues.liste()[1].epinglee);
    assert!(e.message.contains("épinglée"), "{}", e.message);
    assert!(e.vues_a_garder().is_some());
    e.epingler_vue(1);
    assert!(e.message.contains("désépinglée"), "{}", e.message);

    e.nouvelle_vue();
    e.vues_a_garder();
    e.deplacer_vue(2, 2);
    assert!(e.vues_a_garder().is_none(), "à sa place : rien à écrire");
    e.deplacer_vue(2, 0);
    assert_eq!(noms(&e.vues), ["Vue 3", "Principale", "Vue 2"]);
    assert_eq!(nom_actif(&e.vues), "Vue 3");
    assert!(e.vues_a_garder().is_some(), "déplacée : à écrire");

    e.aller_a_la_vue(1);
    assert_eq!(e.cadrage(), a);
    assert!(e.vues_a_garder().is_some(), "changer de vue : à écrire");
    e.aller_a_la_vue(1);
    assert!(e.vues_a_garder().is_none(), "sur place : rien à écrire");
    e.aller_a_la_vue(2);
    e.vues_a_garder();
    e.retirer_vue(2);
    assert_eq!(e.message, "vue « Vue 2 » retirée");
    assert_eq!(nom_actif(&e.vues), "Principale", "sa voisine de gauche");
    assert_eq!(e.cadrage(), a, "et son image");
    assert!(e.vues_a_garder().is_some(), "une vue de moins : à écrire");
    e.retirer_vue(0);
    e.vues_a_garder();
    e.retirer_vue(0);
    assert_eq!(e.vues.len(), 1);
    assert_eq!(
        e.message,
        "la dernière vue reste — on regarde toujours depuis quelque part"
    );
    assert!(e.vues_a_garder().is_none(), "refusé : rien à écrire");
}

/// **Un autre monde repart de sa vue principale** : les vues de l'ancien
/// regardaient SES coordonnées.
#[test]
fn un_autre_monde_repart_de_sa_vue_principale() {
    let mut e = etat();
    e.nouvelle_vue();
    e.commencer_renommage(1);
    e.recadrer([100.0; 3], [200.0; 3], 1.5);
    assert_eq!(noms(&e.vues), [PRINCIPALE]);
    assert_eq!(e.vues.liste()[0].cadrage, e.cadrage());
    assert!(e.renommage_vue.is_none());
    assert!(
        e.vues_a_garder().is_none(),
        "rien à écrire : ce ne sont pas encore SES vues"
    );
}

/// **Rouvrir un monde reprend sa vue active** — l'image comprise ; sans
/// fichier, la principale là où l'ouverture a cadré ; illisible, on le dit
/// sans taire ce que l'ouverture venait de dire.
#[test]
fn rouvrir_un_monde_reprend_sa_vue_active() {
    let v = vues_de(3, 1);
    let mut e = etat();
    // Ce qui traînait de l'autre monde — un renommage, une écriture en
    // attente — ne survit pas à l'ouverture.
    e.nouvelle_vue();
    e.commencer_renommage(1);
    e.reprendre_vues(Lecture::Lues(v.clone()));
    assert!(e.renommage_vue.is_none());
    assert_eq!(e.vues, v);
    assert_eq!(e.cadrage(), v.liste()[1].cadrage);
    assert!(e.vues_a_garder().is_none(), "rien de neuf à écrire");

    // Sans fichier, la principale SEULE : les vues qui traînaient ne
    // survivent pas, même quand l'appelant n'a pas recadré avant.
    let mut e = etat();
    let ici = e.cadrage();
    e.nouvelle_vue();
    e.nouvelle_vue();
    e.reprendre_vues(Lecture::Absent);
    assert_eq!(e.vues, Vues::principale(ici));

    e.nouvelle_vue();
    e.message = "monde ouvert : Essai".into();
    e.reprendre_vues(Lecture::Illisible("/donnees/vues/m.txt.illisible".into()));
    assert_eq!(e.vues, Vues::principale(ici));
    assert!(
        e.message.starts_with("monde ouvert : Essai · "),
        "{}",
        e.message
    );
    assert!(e.message.contains("m.txt.illisible"), "{}", e.message);
}

/// **En partant, la vue active retient où l'on est** : on rouvre là où l'on
/// a fermé.
#[test]
fn en_partant_la_vue_active_retient_ou_l_on_est() {
    let mut e = etat();
    e.nouvelle_vue();
    e.vue = Vue::nouvelle([1.0, 2.0, 3.0], 0.5, 0.25);
    let t = e.vues_en_partant();
    assert!(e.vues_a_garder().is_none(), "écrit : plus rien en attente");
    let r = vues::decoder(&t).unwrap();
    assert_eq!(r.active(), 1);
    assert_eq!(r.liste()[1].cadrage, e.cadrage());
}
