//! **Les vignettes des blocs, côté application** : la clé d'un bloc, la
//! génération qui sépare deux packs, et le calcul en FOND — une capture les
//! attend, la fenêtre non. Le dessin lui-même se teste dans `tf-assets`.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use tf_app::vignettes::{nom_du_bloc, Vignettes};
use tf_assets::catalogue::{textures_citees, Disposition};
use tf_assets::{Atlas, Catalogue, Dossier, Teintes};

/// **La clé d'un bloc est son NOM** : sans état, avec son espace de noms.
#[test]
fn la_cle_d_un_bloc_est_son_nom() {
    for (cle, nom) in [
        ("stone", "minecraft:stone"),
        ("minecraft:stone", "minecraft:stone"),
        ("minecraft:oak_stairs[facing=east]", "minecraft:oak_stairs"),
        ("minecraft:oak_log|axis=x", "minecraft:oak_log"),
        ("  minefield:chaise[facing=north] ", "minefield:chaise"),
        ("oak_stairs[facing=east]", "minecraft:oak_stairs"),
    ] {
        assert_eq!(nom_du_bloc(cle), nom, "« {cle} »");
    }
}

/// **Une génération par table, partagée par ses clones** : c'est elle qui
/// sépare les textures de deux packs, jamais une adresse.
#[test]
fn une_generation_par_table() {
    let a = Vignettes::default();
    let b = Vignettes::default();
    assert_ne!(a.generation(), b.generation());
    assert_eq!(a.clone().generation(), a.generation());
    // Une table vide est PRÊTE : rien n'attend un fil jamais lancé.
    assert!(a.pretes());
    assert_eq!(a.attendre(), 0);
    assert!(a.de("minecraft:stone").is_none());
}

/// Un pack d'un bloc, écrit à la main.
fn pack() -> (PathBuf, Catalogue, Atlas) {
    let d = std::env::temp_dir().join(format!(
        "tf-vignettes-app-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let ecrire = |chemin: &str, octets: &[u8]| {
        let p = d.join(chemin);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, octets).unwrap();
    };
    let mut png = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png, 2, 2);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&[[120u8, 120, 120, 255]; 4].concat())
            .unwrap();
    }
    ecrire("assets/minecraft/textures/block/pierre.png", &png);
    ecrire(
        "assets/minecraft/blockstates/pierre.json",
        br#"{"variants":{"":{"model":"minecraft:block/pierre"}}}"#,
    );
    ecrire(
        "assets/minecraft/models/block/pierre.json",
        br#"{"elements":[{"from":[0,0,0],"to":[16,16,16],"faces":{
            "up":{"texture":"block/pierre"},"south":{"texture":"block/pierre"},
            "east":{"texture":"block/pierre"}}}]}"#,
    );
    let src = Dossier::ouvrir(&d).unwrap();
    let mut cat = Catalogue::new(Disposition::Pack);
    cat.charger_pack(&src).unwrap();
    cat.resoudre_modeles(&src);
    let atlas = Atlas::batir(&src, textures_citees(&cat), &|n| {
        Disposition::Pack.chemins_texture(n)
    });
    (d, cat, atlas)
}

/// **Dessinées en fond, attendues par qui en a besoin** : une fois prêtes,
/// chaque bloc du pack a la sienne, sous son nom court comme sous son état.
#[test]
fn dessinees_en_fond_puis_attendues() {
    let (d, cat, atlas) = pack();
    let directes = Vignettes::calculer(&cat, &atlas, &Teintes::default());
    assert_eq!(directes.len(), 1);
    let v = Vignettes::en_fond(Arc::new(cat), atlas, Teintes::default());
    assert_eq!(v.attendre(), 1);
    assert!(v.pretes());
    let pierre = v.de("pierre").expect("la vignette de la pierre");
    assert_eq!(Some(pierre), v.de("minecraft:pierre[forme=taillee]"));
    assert_eq!(
        Some(pierre),
        directes.get("minecraft:pierre"),
        "la même qu'en direct"
    );
    assert!(v.de("minecraft:absente").is_none());
    let _ = fs::remove_dir_all(d);
}
