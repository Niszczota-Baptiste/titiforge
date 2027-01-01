//! **Choisir un bloc : ce qui est proposé, et dans quel ordre.**
//!
//! Sans fenêtre : l'ordre des propositions EST la fonction — la première est
//! celle qu'Entrée prend. Un ordre qui dépendrait de l'ordre d'entrée ou d'un
//! hasard de table se lirait « l'outil est instable ».

use tf_app::nuancier::{Candidat, Nuancier, Origine, MAX_RECENTS};
use tf_ops::catalogue::{descripteur, Params, Valeur};

const PACK: [&str; 7] = [
    "minecraft:stone",
    "minecraft:stone_bricks",
    "minecraft:cobblestone",
    "minecraft:oak_stairs",
    "minecraft:dark_oak_stairs",
    "minecraft:oak_planks",
    "minefield:chaise_oak",
];

/// Une table d'états de scène : l'ordre est celui où le décodeur les a
/// rencontrés, pas un ordre alphabétique.
const MONDE: [&str; 4] = [
    "minecraft:stone",
    "minecraft:oak_stairs|facing=east,half=bottom,shape=straight,waterlogged=false",
    "minecraft:air",
    "minecraft:oak_stairs|facing=west,half=top,shape=straight,waterlogged=false",
];

fn nuancier() -> Nuancier {
    let mut n = Nuancier::new(PACK);
    n.suivre_monde(0, MONDE.iter().copied(), MONDE.len());
    n
}

fn cles(v: &[Candidat]) -> Vec<&str> {
    v.iter().map(|c| c.cle.as_str()).collect()
}

#[test]
fn sans_rien_tape_le_vise_puis_les_recents_puis_le_monde() {
    let mut n = nuancier();
    n.utiliser("minecraft:cobblestone");
    n.utiliser("minecraft:oak_planks");
    let v = n.chercher("", Some("minefield:chaise_oak|facing=north"), 20);
    assert_eq!(
        cles(&v)[..3],
        [
            "minefield:chaise_oak|facing=north",
            "minecraft:oak_planks",
            "minecraft:cobblestone"
        ]
    );
    assert_eq!(v[0].origine, Origine::Vise);
    assert_eq!(v[1].origine, Origine::Recent);
    assert!(v[3..].iter().all(|c| c.origine == Origine::Monde));
    assert_eq!(v.len(), 3 + MONDE.len(), "le pack entier n'est pas proposé");
    // Ce qu'on montre, et donc ce qu'on écrit dans le champ, est la syntaxe
    // du jeu — celle qu'on tape.
    assert_eq!(v[0].affiche, "minefield:chaise_oak[facing=north]");
}

#[test]
fn la_correspondance_classe_avant_l_origine() {
    let n = nuancier();
    let v = n.chercher("stone", None, 20);
    // Exact (le chemin vaut « stone »), puis préfixe, puis début de mot
    // (« cobble|stone » ne commence pas par stone : c'est un CONTENU).
    assert_eq!(
        cles(&v),
        [
            "minecraft:stone",
            "minecraft:stone_bricks",
            "minecraft:cobblestone"
        ]
    );
    assert_eq!(
        v[0].origine,
        Origine::Monde,
        "à rang égal, le monde passe avant le pack — et un bloc ne se propose \
         qu'une fois, sous sa meilleure origine"
    );
}

#[test]
fn les_etats_du_monde_passent_avant_le_nom_nu() {
    // « oak_stairs » : les états que le JEU a écrits d'abord — ce qu'un
    // //replace doit viser pour ne rien rater — puis le nom nu du pack. Entre
    // deux états, le plus court : `half=top` avant `half=bottom`, et non
    // l'ordre où la scène les a rencontrés.
    let v = nuancier().chercher("oak_stairs", None, 20);
    let c = cles(&v);
    assert_eq!(
        c[..3],
        [
            "minecraft:oak_stairs|facing=west,half=top,shape=straight,waterlogged=false",
            "minecraft:oak_stairs|facing=east,half=bottom,shape=straight,waterlogged=false",
            "minecraft:oak_stairs",
        ]
    );
    // « dark_oak_stairs » ne commence pas par « oak_stairs » : il n'est même
    // pas un début de mot, seulement un contenu.
    assert_eq!(c.last(), Some(&"minecraft:dark_oak_stairs"));
}

#[test]
fn plusieurs_mots_et_la_syntaxe_du_jeu_se_comprennent() {
    let n = nuancier();
    let v = n.chercher("oak stairs", None, 20);
    assert!(cles(&v).contains(&"minecraft:dark_oak_stairs"));
    assert!(
        !cles(&v).contains(&"minecraft:oak_planks"),
        "« stairs » manque"
    );
    // Chaque mot compte : « oak » COMMENCE le premier nom et n'est qu'un mot
    // du second. Ne garder que le pire des deux mots les mettait à égalité,
    // et la longueur départageait alors en faveur du plus court — le moins
    // bon. Les noms sont choisis pour que la longueur tire dans le MAUVAIS
    // sens, sinon le test ne distinguerait pas les deux règles.
    let m = Nuancier::new([
        "minecraft:oak_stairs_bien_longues",
        "minecraft:x_oak_stairs",
    ]);
    assert_eq!(
        cles(&m.chercher("oak stairs", None, 5)),
        [
            "minecraft:oak_stairs_bien_longues",
            "minecraft:x_oak_stairs"
        ]
    );

    // Un début d'état tapé à la main trouve les états qui le portent.
    let v = n.chercher("minecraft:oak_stairs[facing=west", None, 20);
    assert_eq!(
        cles(&v),
        ["minecraft:oak_stairs|facing=west,half=top,shape=straight,waterlogged=false"]
    );
    // Un espace de noms seul liste ses blocs.
    let v = n.chercher("minefield:", None, 20);
    assert_eq!(cles(&v), ["minefield:chaise_oak"]);
    // Les majuscules ne comptent pas : les identifiants du jeu n'en ont pas.
    assert_eq!(
        cles(&n.chercher("STONE_B", None, 20)),
        ["minecraft:stone_bricks"]
    );
    assert!(n.chercher("rien_de_tel", None, 20).is_empty());
}

#[test]
fn l_ordre_est_total_et_borne() {
    let n = nuancier();
    let a = n.chercher("o", None, 50);
    // Un nuancier construit dans l'ordre inverse propose la même liste.
    let mut inverse = Nuancier::new(PACK.iter().rev());
    inverse.suivre_monde(0, MONDE.iter().rev().copied(), MONDE.len());
    assert_eq!(a, inverse.chercher("o", None, 50));
    assert_eq!(n.chercher("o", None, 2), a[..2]);
}

#[test]
fn les_recents_montent_en_tete_sans_doublon_et_restent_bornes() {
    let mut n = Nuancier::new(PACK);
    assert!(
        n.utiliser("Stone"),
        "canonique : « Stone » est minecraft:stone"
    );
    assert!(
        !n.utiliser("minecraft:stone"),
        "déjà en tête : rien ne change"
    );
    assert!(!n.utiliser("minecraft:air"), "l'air est toujours proposé");
    assert!(
        !n.utiliser("oak_stairs[facing"),
        "illisible : pas un récent"
    );
    for i in 0..MAX_RECENTS + 2 {
        n.utiliser(&format!("minefield:bloc_{i}"));
    }
    assert_eq!(n.recents().len(), MAX_RECENTS);
    assert_eq!(
        n.recents()[0],
        format!("minefield:bloc_{}", MAX_RECENTS + 1)
    );
    assert!(!n.recents().contains(&"minecraft:stone".to_string()));
    n.utiliser("minefield:bloc_5");
    assert_eq!(n.recents()[0], "minefield:bloc_5");
    assert_eq!(
        n.recents()
            .iter()
            .filter(|r| *r == "minefield:bloc_5")
            .count(),
        1
    );

    // Ils survivent à un aller-retour par le texte, et un fichier retouché à
    // la main n'empêche rien.
    let mut m = Nuancier::new(PACK);
    m.relire_recents(&(n.recents_en_texte() + "n'importe quoi[\nminecraft:air\n"));
    assert_eq!(m.recents(), n.recents());
    // « stone » et « minecraft:stone » sont le même bloc : une seule place.
    m.relire_recents("minecraft:stone\nStone\nminecraft:dirt\n");
    assert_eq!(m.recents(), ["minecraft:stone", "minecraft:dirt"]);
}

#[test]
fn une_operation_note_tous_ses_blocs() {
    let mut n = Nuancier::new(PACK);
    let d = descripteur("remplacer").unwrap();
    let mut p = Params::new();
    p.poser("de", Valeur::texte("minecraft:stone"));
    p.poser("vers", Valeur::texte("oak_stairs[facing=east]"));
    assert!(n.utiliser_params(d, &p));
    assert_eq!(
        n.recents(),
        ["minecraft:oak_stairs|facing=east", "minecraft:stone"]
    );

    let d = descripteur("melanger").unwrap();
    let mut p = Params::new();
    p.poser(
        "melange",
        Valeur::Melange(vec![(3, "cobblestone".into()), (1, "stone".into())]),
    );
    n.utiliser_params(d, &p);
    assert_eq!(
        n.recents()[..2],
        ["minecraft:stone", "minecraft:cobblestone"]
    );
}

#[test]
fn un_bloc_inconnu_du_pack_et_du_monde_se_signale() {
    let n = nuancier();
    assert!(n.connu("minecraft:stone"));
    assert!(
        n.connu("minecraft:oak_stairs|facing=north,half=bottom,shape=straight"),
        "le NOM est dans le pack : l'état se juge au jeu, pas ici"
    );
    assert!(n.connu("minecraft:air"));
    assert!(!n.connu("minecraft:stonee"), "une faute de frappe");
    assert!(!n.connu("minefield:chaise"));
    // Sans pack chargé, on ne juge rien : tout serait « inconnu ».
    assert!(Nuancier::default().connu("minecraft:stonee"));
}

#[test]
fn le_monde_se_suit_par_la_fin_et_se_reprend_quand_la_table_change() {
    let mut n = Nuancier::new(PACK);
    n.suivre_monde(0, MONDE[..2].iter().copied(), 2);
    assert_eq!(n.monde_vus(), 2);
    assert_eq!(n.chercher("", None, 50).len(), 2);
    // La table a grandi : seuls les nouveaux sont lus — les deux premiers
    // ne se dédoublent pas.
    n.suivre_monde(0, MONDE.iter().copied(), MONDE.len());
    assert_eq!(n.chercher("", None, 50).len(), MONDE.len());
    // Rien n'a bougé : rien n'est lu — l'itérateur n'est même pas parcouru.
    n.suivre_monde(
        0,
        std::iter::from_fn(|| panic!("relue sans avoir bougé")),
        MONDE.len(),
    );

    // Une table RECHARGÉE, même plus longue, n'est pas la suite de
    // l'ancienne : ses premiers états ne sont pas ceux qu'on a vus.
    let neuve = [
        "minefield:chaise_oak",
        "minecraft:dirt",
        "minecraft:gravel",
        "minecraft:sand",
        "minecraft:clay",
    ];
    n.suivre_monde(1, neuve.into_iter(), neuve.len());
    let mut attendu = neuve.to_vec();
    attendu.sort_unstable();
    assert_eq!(cles(&n.chercher("", None, 50)), attendu);

    // Et une table plus COURTE que ce qu'on a vu repart de zéro, même sous
    // le même numéro.
    n.suivre_monde(1, ["minecraft:stone"].into_iter(), 1);
    assert_eq!(cles(&n.chercher("", None, 50)), ["minecraft:stone"]);

    // Changer de pack garde les récents : c'est une habitude, pas un monde.
    n.utiliser("minecraft:cobblestone");
    n.repartir(["minecraft:dirt"]);
    assert_eq!(n.recents(), ["minecraft:cobblestone"]);
    assert_eq!(n.monde_vus(), 0);
    assert!(!n.connu("minecraft:stone"));
}

/// **Un bloc à état tapé NU dans « Remplacer » ne vise rien, et se dit.**
/// Le jeu écrit toujours `grass_block[snowy=false]` : un habitué de
/// WorldEdit qui tape `grass_block` verrait l'opération réussir sans rien
/// changer — ou ne changer que les escaliers que titiforge a posés NUS, en
/// laissant ceux du jeu. Le conseil ne parle que quand c'est vrai — un état
/// complet, un nom que le monde ne porte que nu, un nom absent, le champ
/// d'ARRIVÉE, une autre opération se taisent —, et le suivre garde ce qui a
/// été tapé.
#[test]
fn un_bloc_a_etat_tape_nu_dans_un_masque_exact_se_signale() {
    use tf_app::etat::Etat;

    // Trié, `grass_block_x|…` précède les états de l'herbe et `gravel` les
    // suit : le compte doit s'arrêter aux deux bords.
    let monde = [
        "minecraft:gravel",
        "minecraft:grass_block|snowy=true",
        "minecraft:grass_block_x|a=b",
        "minecraft:dirt",
        "minecraft:grass_block|snowy=false",
        "minecraft:oak_stairs",
        "minecraft:oak_stairs|facing=east,half=bottom,shape=straight,waterlogged=false",
        "minecraft:cobblestone",
        "minecraft:grass",
    ];
    let mut n = Nuancier::new(["minecraft:grass_block", "minecraft:dirt"]);
    n.suivre_monde(7, monde.iter().copied(), monde.len());
    assert_eq!(n.etats_sous_le_nom("minecraft:grass_block"), Some(2));
    assert_eq!(
        n.etats_sous_le_nom("minecraft:grass_block|snowy=true"),
        None
    );
    assert_eq!(n.etats_sous_le_nom("minecraft:oak_stairs"), Some(1));
    assert_eq!(
        n.etats_sous_le_nom("minecraft:cobblestone"),
        None,
        "nu seulement"
    );
    assert_eq!(n.etats_sous_le_nom("minecraft:stone"), None, "absent");
    assert_eq!(n.etats_sous_le_nom("minecraft:grass"), None);
    assert!(n.porte("minecraft:oak_stairs"));
    assert!(!n.porte("minecraft:grass_block"));

    let mut e = Etat::cadre([0.0; 3], [16.0; 3], 1.0);
    e.nuancier = n;
    fn taper(e: &mut Etat, cle: &'static str, t: &str) {
        e.atelier.params.poser(cle, Valeur::texte(t));
    }
    assert!(e.atelier.choisir("remplacer"));
    taper(&mut e, "de", "grass_block");
    taper(&mut e, "vers", "dirt");
    let c = e.conseil_d_etat().expect("l'herbe tapée nue ne vise rien");
    assert_eq!((c.param, c.etats, c.par_nom), ("de", 2, "remplacer-etat"));
    assert_eq!(c.nom, "minecraft:grass_block");
    assert!(!c.nu_aussi);
    assert!(c.texte().contains("« grass_block »"), "{}", c.texte());
    assert!(c.texte().contains("n'en trouvera aucun"), "{}", c.texte());
    assert!(c.texte().contains(c.label()), "{}", c.texte());

    // Le nom NU et des états : le masque ne vise que les nus, et le dit.
    taper(&mut e, "de", "oak_stairs");
    let c = e
        .conseil_d_etat()
        .expect("les escaliers du jeu seraient laissés");
    assert!(c.nu_aussi);
    assert_eq!(c.etats, 1);
    assert!(c.texte().contains("les laissera"), "{}", c.texte());

    for (de, pourquoi) in [
        ("grass_block[snowy=false]", "un état complet vise juste"),
        ("cobblestone", "le monde ne le porte que nu"),
        ("stone", "absent du monde : rien à remplacer, rien à dire"),
    ] {
        taper(&mut e, "de", de);
        assert_eq!(e.conseil_d_etat(), None, "{pourquoi}");
    }
    // Le champ d'ARRIVÉE n'est pas un masque : poser l'herbe nue est juste.
    taper(&mut e, "de", "dirt");
    taper(&mut e, "vers", "grass_block");
    assert_eq!(e.conseil_d_etat(), None);
    // Ni une autre opération.
    assert!(e.atelier.choisir("poser"));
    taper(&mut e, "bloc", "grass_block");
    assert_eq!(e.conseil_d_etat(), None);
    assert!(!e.suivre_conseil_d_etat(), "rien à suivre");
    assert_eq!(e.atelier.op(), "poser");

    // Suivre le conseil : la même saisie, sur l'opération qui vise le nom.
    assert!(e.atelier.choisir("remplacer"));
    taper(&mut e, "de", "grass_block");
    taper(&mut e, "vers", "dirt");
    assert!(e.suivre_conseil_d_etat());
    assert_eq!(e.atelier.op(), "remplacer-etat");
    assert_eq!(e.atelier.valeur("de"), Valeur::texte("grass_block"));
    assert_eq!(e.atelier.valeur("vers"), Valeur::texte("dirt"));
    assert_eq!(e.conseil_d_etat(), None, "l'autre voie vise par nom");
    assert!(e.message.contains("tous leurs états"), "{}", e.message);
}

/// Un nuancier aux blocs du serveur NOMMÉS, comme la coque le monte avec la
/// liste embarquée (`minefield::fiches`).
fn nuancier_nomme() -> Nuancier {
    let mut n = Nuancier::new([
        "minecraft:stone",
        "minecraft:oak_planks",
        "minefield:inkwell_with_feather",
        "minefield:oak_chair",
        "minefield:feather_duster",
        "minefield:quill",
    ]);
    n.decrire([
        (
            "minefield:inkwell_with_feather",
            "Encrier avec plume",
            "Alchimie",
        ),
        ("minefield:oak_chair", "Chaise en chêne", "Décoration"),
        ("minefield:feather_duster", "Plumeau", "Décoration"),
        ("minefield:quill", "Plume", "Divers"),
    ]);
    n
}

/// **Le nom français se cherche, sans casse ni accent** — « encrier »,
/// « ENCRIER », « chene », « chaise chêne » —, comme dans le sélecteur du
/// site. Sans les fiches, les mêmes mots ne trouvent rien : c'est bien le nom
/// qui répond.
#[test]
fn le_nom_francais_se_cherche_sans_casse_ni_accent() {
    let n = nuancier_nomme();
    let premier = |q: &str| n.chercher(q, None, 5).first().map(|c| c.cle.clone());
    assert_eq!(
        premier("encrier").as_deref(),
        Some("minefield:inkwell_with_feather")
    );
    assert_eq!(
        premier("ENCRIER").as_deref(),
        Some("minefield:inkwell_with_feather")
    );
    assert_eq!(premier("chene").as_deref(), Some("minefield:oak_chair"));
    assert_eq!(
        premier("chaise chêne").as_deref(),
        Some("minefield:oak_chair")
    );
    assert_eq!(
        premier("haise").as_deref(),
        Some("minefield:oak_chair"),
        "au milieu d'un mot"
    );
    assert!(
        n.chercher("encrier table", None, 5).is_empty(),
        "chaque mot doit répondre"
    );
    let nu = Nuancier::new(["minefield:inkwell_with_feather", "minefield:oak_chair"]);
    assert!(
        nu.chercher("encrier", None, 5).is_empty(),
        "témoin : sans nom français"
    );
    assert!(nu.chercher("chaise", None, 5).is_empty());
}

/// **Un mot entier du nom passe avant un début de mot, qui passe avant un
/// bout de mot** — « plume » : la Plume, puis le Plumeau ; et l'identifiant
/// tapé en entier passe avant tout nom français.
#[test]
fn le_nom_francais_se_classe_mot_entier_debut_puis_milieu() {
    let n = nuancier_nomme();
    let cles =
        |q: &str| -> Vec<String> { n.chercher(q, None, 10).into_iter().map(|c| c.cle).collect() };
    let plume = cles("plume");
    assert_eq!(
        &plume[..3],
        [
            "minefield:quill",
            "minefield:inkwell_with_feather",
            "minefield:feather_duster"
        ],
        "Plume et « avec plume » (mot entier), puis Plumeau (début) : {plume:?}"
    );
    let lum = cles("lume");
    assert_eq!(lum.len(), 3, "le milieu d'un mot répond aussi : {lum:?}");
    let pl = cles("plum");
    assert_eq!(
        pl,
        [
            "minefield:quill",
            "minefield:feather_duster",
            "minefield:inkwell_with_feather"
        ],
        "trois débuts de mot à égalité : la clé la plus courte d'abord"
    );
    // L'identifiant tapé en entier (rang 0) passe avant le mot entier d'un
    // nom (rang 1) — même face à une clé plus courte, qui gagnerait une
    // égalité.
    let mut m = Nuancier::new(["minefield:plume", "minefield:a"]);
    m.decrire([("minefield:a", "Plume", "Divers")]);
    let ordre: Vec<String> = m
        .chercher("plume", None, 5)
        .into_iter()
        .map(|c| c.cle)
        .collect();
    assert_eq!(ordre, ["minefield:plume", "minefield:a"]);
}

/// **La fiche se lit par le NOM** : un état n'y change rien ; un bloc sans
/// fiche n'a ni nom ni catégorie ; un changement de monde les garde.
#[test]
fn la_fiche_se_lit_par_le_nom_et_survit_au_changement_de_monde() {
    let mut n = nuancier_nomme();
    assert_eq!(
        n.nom_francais("minefield:oak_chair|facing=east"),
        Some("Chaise en chêne")
    );
    assert_eq!(
        n.categorie("minefield:oak_chair|facing=east"),
        Some("Décoration")
    );
    assert_eq!(n.nom_francais("minecraft:stone"), None);
    assert_eq!(n.categorie("minecraft:stone"), None);
    n.decrire([("minefield:vide", "", "")]);
    assert_eq!(
        n.nom_francais("minefield:vide"),
        None,
        "un nom vide n'est pas un nom"
    );
    assert_eq!(n.categorie("minefield:vide"), None);
    let mut n = nuancier_nomme();
    n.repartir(["minefield:oak_chair"]);
    assert_eq!(
        n.nom_francais("minefield:oak_chair"),
        Some("Chaise en chêne")
    );
    assert_eq!(n.chercher("chaise", None, 5).len(), 1);
}

/// **Les rayons du catalogue** : tous, les blocs du jeu, ceux du serveur,
/// puis chaque catégorie de la plus fournie à la moins fournie — l'ordre
/// alphabétique départage —, chacun avec son compte ; un rayon vide n'est
/// pas proposé.
#[test]
fn les_rayons_comptent_le_pack() {
    use tf_app::nuancier::Rayon;
    let n = nuancier_nomme();
    assert_eq!(
        n.rayons(),
        vec![
            (Rayon::Tout, 7),
            (Rayon::Minecraft, 3),
            (Rayon::Minefield, 4),
            (Rayon::Categorie("Décoration".into()), 2),
            (Rayon::Categorie("Alchimie".into()), 1),
            (Rayon::Categorie("Divers".into()), 1),
        ],
        "l'air compte parmi les blocs du jeu"
    );
    let vanilla = Nuancier::new(["minecraft:stone"]);
    assert_eq!(
        vanilla.rayons(),
        vec![(Rayon::Tout, 2), (Rayon::Minecraft, 2)],
        "sans bloc du serveur, ni rayon Minefield ni catégorie"
    );
    // Un bloc d'un TROISIÈME espace de noms — un mod — n'est ni du jeu ni du
    // serveur : il n'est que dans « tous ».
    let mele = Nuancier::new(["minecraft:stone", "autre:bloc", "minefield:a"]);
    assert_eq!(
        mele.rayons(),
        vec![
            (Rayon::Tout, 4),
            (Rayon::Minecraft, 2),
            (Rayon::Minefield, 1)
        ]
    );
    assert_eq!(
        Rayon::Categorie("Alchimie".into()).nom(),
        "Minefield › Alchimie"
    );
    assert_eq!(Rayon::Tout.nom(), "Tous les blocs");
}

/// **Le catalogue range dans le rayon choisi**, qu'on cherche ou non : le
/// pack dans son ordre, ou ce qui répond, dans l'ordre de la recherche ; au
/// plus `max`.
#[test]
fn le_catalogue_range_et_cherche_dans_un_rayon() {
    use tf_app::nuancier::Rayon;
    let n = nuancier_nomme();
    let mf = n.catalogue("", &Rayon::Minefield, 100);
    assert_eq!(
        mf,
        [
            "minefield:feather_duster",
            "minefield:inkwell_with_feather",
            "minefield:oak_chair",
            "minefield:quill"
        ]
    );
    assert_eq!(
        n.catalogue("", &Rayon::Minecraft, 100),
        ["minecraft:air", "minecraft:oak_planks", "minecraft:stone"]
    );
    assert_eq!(n.catalogue("", &Rayon::Tout, 100).len(), 7);
    assert_eq!(n.catalogue("", &Rayon::Tout, 2).len(), 2, "au plus max");
    assert_eq!(
        n.catalogue("", &Rayon::Categorie("Décoration".into()), 100),
        ["minefield:feather_duster", "minefield:oak_chair"]
    );
    assert_eq!(
        n.catalogue("plume", &Rayon::Categorie("Décoration".into()), 100),
        ["minefield:feather_duster"]
    );
    assert_eq!(
        n.catalogue("plume", &Rayon::Tout, 100),
        n.chercher("plume", None, 100)
            .into_iter()
            .map(|c| c.cle)
            .collect::<Vec<_>>(),
        "dans l'ordre de la recherche"
    );
    assert_eq!(
        n.catalogue("plume", &Rayon::Tout, 1),
        ["minefield:quill"],
        "au plus max, les premiers"
    );
    assert!(n.catalogue("chaise", &Rayon::Minecraft, 100).is_empty());
    assert!(n
        .catalogue("", &Rayon::Categorie("Rien".into()), 100)
        .is_empty());
}

/// **Le titre et la bulle d'un bloc** : le nom français s'il y en a un — la
/// bulle y ajoute l'identifiant et la catégorie —, le nom court sinon.
#[test]
fn le_titre_et_la_bulle_disent_le_nom_francais() {
    let mut n = nuancier_nomme();
    assert_eq!(
        n.titre("minefield:oak_chair|facing=east"),
        "Chaise en chêne"
    );
    assert_eq!(n.titre("minecraft:oak_planks"), "oak planks");
    assert_eq!(
        n.titre("minefield:inconnu"),
        "m·inconnu",
        "le nom court d'un bloc du serveur"
    );
    assert_eq!(
        n.bulle("minefield:oak_chair"),
        "Chaise en chêne\nminefield:oak_chair · Décoration"
    );
    assert_eq!(n.bulle("minecraft:stone"), "stone — minecraft:stone");
    n.decrire([("minefield:seul", "Seul", "")]);
    assert_eq!(
        n.bulle("minefield:seul"),
        "Seul\nminefield:seul",
        "sans catégorie"
    );
    n.decrire([("minefield:sans_nom", "", "Divers")]);
    assert_eq!(
        n.bulle("minefield:sans_nom"),
        "m·sans nom — minefield:sans_nom"
    );
}

/// **Un mot qui répond par l'identifiant ET par le nom prend le MEILLEUR des
/// deux rangs** : « rouge » est un début de mot de `aa_rouge` (2) mais un mot
/// entier de « Rouge » (1) — à égalité avec `rouge_long_nom` (1, par
/// l'identifiant), la clé la plus courte passe d'abord. Le pire des deux
/// l'aurait mise derrière.
#[test]
fn le_meilleur_des_deux_rangs_compte() {
    let mut n = Nuancier::new(["minefield:aa_rouge", "minefield:rouge_long_nom"]);
    n.decrire([("minefield:aa_rouge", "Rouge", "Divers")]);
    let ordre: Vec<String> = n
        .chercher("rouge", None, 5)
        .into_iter()
        .map(|c| c.cle)
        .collect();
    assert_eq!(ordre, ["minefield:aa_rouge", "minefield:rouge_long_nom"]);
}
