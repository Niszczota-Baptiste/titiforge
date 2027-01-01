//! **Les favoris, les palettes nommées, et les propriétés du bloc actif** —
//! purs, sans écran.

use tf_app::palettes::{
    avec_propriete, decouper, nom_propre, Palettes, BLOCS_PAR_PALETTE_MAX, FAVORIS_MAX, NOM_MAX,
    PALETTES_MAX,
};

#[test]
fn l_etoile_se_pose_et_se_retire_une_fois() {
    let mut p = Palettes::default();
    assert!(p.basculer_favori("minecraft:stone"));
    assert!(p.basculer_favori("minecraft:oak_stairs|facing=east"));
    assert!(p.est_favori("minecraft:stone"));
    assert_eq!(
        p.favoris(),
        ["minecraft:stone", "minecraft:oak_stairs|facing=east"]
    );
    assert!(!p.basculer_favori("minecraft:stone"), "retirée");
    assert!(!p.est_favori("minecraft:stone"));
    assert_eq!(p.favoris(), ["minecraft:oak_stairs|facing=east"]);
    // Une clé qui ne tient pas sur une ligne sans espace n'est pas une clé.
    assert!(!p.basculer_favori("minecraft:oak planks"));
    assert!(!p.basculer_favori(""));
    assert_eq!(p.favoris().len(), 1);
}

/// **Au plafond, l'étoile ne se pose pas** — et le dit ; en retirer une
/// refait de la place.
#[test]
fn les_favoris_ont_un_plafond() {
    let mut p = Palettes::default();
    for k in 0..FAVORIS_MAX {
        assert!(p.basculer_favori(&format!("minefield:bloc_{k}")));
    }
    assert!(!p.basculer_favori("minecraft:stone"), "au plafond");
    assert!(!p.est_favori("minecraft:stone"));
    assert!(!p.basculer_favori("minefield:bloc_0"), "on en retire un");
    assert!(p.basculer_favori("minecraft:stone"), "la place est revenue");
}

#[test]
fn un_favori_se_deplace() {
    let mut p = Palettes::default();
    for b in ["a:a", "a:b", "a:c", "a:d"] {
        p.basculer_favori(b);
    }
    p.deplacer_favori(0, 2);
    assert_eq!(p.favoris(), ["a:b", "a:c", "a:a", "a:d"]);
    p.deplacer_favori(3, 0);
    assert_eq!(p.favoris(), ["a:d", "a:b", "a:c", "a:a"]);
    p.deplacer_favori(1, 99);
    assert_eq!(p.favoris(), ["a:d", "a:c", "a:a", "a:b"], "au bout");
    p.deplacer_favori(9, 0);
    assert_eq!(p.favoris().len(), 4, "hors de la liste : rien");
}

/// **Un nom de palette** : non vide, une ligne, pas trop long ; les blancs
/// du bord partent.
#[test]
fn un_nom_de_palette_se_verifie() {
    assert_eq!(nom_propre("  Sable  ").unwrap(), "Sable");
    assert!(nom_propre("   ").is_err());
    assert!(nom_propre("a\tb").is_err(), "une tabulation");
    assert!(
        nom_propre(&"é".repeat(NOM_MAX)).is_ok(),
        "en caractères, pas en octets"
    );
    assert!(nom_propre(&"é".repeat(NOM_MAX + 1)).is_err());
}

#[test]
fn les_palettes_nommees_se_creent_se_renomment_et_se_remplissent() {
    let mut p = Palettes::default();
    assert_eq!(p.nom_suivant(), "Palette 1");
    let sable = p.nouvelle("Sable").unwrap();
    let pierre = p.nouvelle("Pierre").unwrap();
    assert_eq!((sable, pierre), (0, 1));
    assert!(
        p.nouvelle("sable").is_err(),
        "deux noms égaux à la casse près"
    );
    assert!(p.ajouter(sable, "minecraft:sand"));
    assert!(p.ajouter(sable, "minecraft:sandstone"));
    assert!(!p.ajouter(sable, "minecraft:sand"), "une fois");
    assert!(!p.ajouter(7, "minecraft:sand"), "pas de telle palette");
    assert_eq!(
        p.nommees()[sable].blocs,
        ["minecraft:sand", "minecraft:sandstone"]
    );
    assert!(p.retirer(sable, "minecraft:sand"));
    assert!(!p.retirer(sable, "minecraft:sand"));
    assert!(p.renommer(pierre, "Sable").is_err(), "déjà pris");
    assert!(
        p.renommer(sable, "SABLE").is_ok(),
        "son propre nom, autre casse"
    );
    assert_eq!(p.nommees()[sable].nom, "SABLE");
    assert!(p.renommer(9, "X").is_err());
    assert_eq!(p.supprimer(sable).map(|x| x.nom), Some("SABLE".into()));
    assert_eq!(p.nommees().len(), 1);
    assert!(p.supprimer(5).is_none());
    assert_eq!(p.nom_suivant(), "Palette 1");
    p.nouvelle("Palette 1").unwrap();
    assert_eq!(p.nom_suivant(), "Palette 2", "le premier nom LIBRE");
}

#[test]
fn les_palettes_ont_leurs_plafonds() {
    let mut p = Palettes::default();
    for k in 0..PALETTES_MAX {
        p.nouvelle(&format!("P{k}")).unwrap();
    }
    assert!(p.nouvelle("Une de trop").is_err());
    for k in 0..BLOCS_PAR_PALETTE_MAX {
        assert!(p.ajouter(0, &format!("minefield:b{k}")));
    }
    assert!(!p.ajouter(0, "minecraft:stone"), "palette pleine");
}

/// **Le fichier rend les mêmes palettes au bit près** — noms accentués, en
/// hangeul, avec des espaces ; clés à état.
#[test]
fn le_fichier_rend_les_memes_palettes() {
    let mut p = Palettes::default();
    p.basculer_favori("minecraft:stone");
    p.basculer_favori("minefield:inlaid_stone_bricks|facing=north,variant=2");
    let i = p.nouvelle("Vallée du Nord").unwrap();
    p.ajouter(i, "minecraft:grass_block");
    p.ajouter(i, "minecraft:oak_stairs|facing=east,half=top");
    let j = p.nouvelle("한국어 건물").unwrap();
    p.ajouter(j, "minecraft:bricks");
    p.nouvelle("Vide").unwrap();
    let t = p.encoder();
    assert!(t.starts_with("titiforge-palettes 1\n"));
    assert_eq!(Palettes::decoder(&t), Some(p.clone()));
    assert_eq!(Palettes::decoder(&t).unwrap().encoder(), t);
    assert_eq!(
        Palettes::decoder("titiforge-palettes 1\n"),
        Some(Palettes::default())
    );
}

/// **Au moindre doute, le fichier ne se relit pas** — une palette à moitié
/// comprise serait à moitié juste, et la prochaine écriture effacerait le
/// reste.
#[test]
fn au_moindre_doute_les_palettes_ne_se_relisent_pas() {
    let en_tete = "titiforge-palettes 1\n";
    for faux in [
        "",
        "titiforge-palettes 2\nfavori minecraft:stone\n",
        "palettes\n",
        &format!("{en_tete}etoile minecraft:stone\n"),
        &format!("{en_tete}bloc minecraft:stone\n"),
        &format!("{en_tete}favori minecraft:stone\nfavori minecraft:stone\n"),
        &format!("{en_tete}favori minecraft:oak planks\n"),
        &format!("{en_tete}palette Sable\npalette sable\n"),
        &format!("{en_tete}palette  Sable\n"),
        &format!("{en_tete}palette \n"),
        &format!("{en_tete}palette Sable\nbloc minecraft:sand\nbloc minecraft:sand\n"),
        &format!("{en_tete}favori\n"),
    ] {
        assert_eq!(Palettes::decoder(faux), None, "{faux:?}");
    }
    let trop: String = (0..=FAVORIS_MAX)
        .map(|k| format!("favori minefield:b{k}\n"))
        .collect();
    assert_eq!(
        Palettes::decoder(&format!("{en_tete}{trop}")),
        None,
        "au-delà du plafond"
    );
}

/// **Une propriété du bloc actif** : posée, remplacée, retirée — la clé
/// reste TRIÉE, par la règle de tout le dépôt, et sans propriété c'est le
/// nom seul.
#[test]
fn une_propriete_se_regle_sur_la_cle_triee() {
    assert_eq!(decouper("minecraft:stone"), ("minecraft:stone", vec![]));
    assert_eq!(
        decouper("minecraft:oak_stairs|facing=east,half=top"),
        (
            "minecraft:oak_stairs",
            vec![("facing", "east"), ("half", "top")]
        )
    );
    let escalier = "minecraft:oak_stairs|facing=east,half=top";
    assert_eq!(
        avec_propriete(escalier, "facing", Some("north")),
        "minecraft:oak_stairs|facing=north,half=top"
    );
    assert_eq!(
        avec_propriete(escalier, "shape", Some("outer_left")),
        "minecraft:oak_stairs|facing=east,half=top,shape=outer_left",
        "triée : shape après half"
    );
    assert_eq!(
        avec_propriete(escalier, "aaa", Some("1")),
        "minecraft:oak_stairs|aaa=1,facing=east,half=top"
    );
    assert_eq!(
        avec_propriete(escalier, "half", None),
        "minecraft:oak_stairs|facing=east"
    );
    assert_eq!(
        avec_propriete("minecraft:oak_stairs|facing=east", "facing", None),
        "minecraft:oak_stairs",
        "plus de propriété : le nom seul"
    );
    assert_eq!(
        avec_propriete("minecraft:grass_block", "snowy", Some("true")),
        "minecraft:grass_block|snowy=true"
    );
    assert_eq!(
        avec_propriete("minecraft:grass_block", "snowy", None),
        "minecraft:grass_block",
        "retirer ce qui n'y est pas ne change rien"
    );
}
