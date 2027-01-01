//! **La vignette d'un bloc**, sur un pack écrit à la main qui reproduit les
//! cas DIFFICILES : un cube à trois textures (chaque face vue à sa place,
//! avec son ombrage), une dalle qui doit REMPLIR son icône, deux cuboïdes
//! dont le plus proche doit passer devant, une face teintée, une croix de
//! plante qui ne se dessine qu'à plat, un modèle sans rien à dessiner.

use std::fs;
use std::path::{Path, PathBuf};

use tf_assets::catalogue::{textures_citees, Disposition};
use tf_assets::couleur::{en_srgb8, table_lineaire};
use tf_assets::vignette::{vignette, Vignette, OMBRE_DESSUS, OMBRE_EST, OMBRE_SUD};
use tf_assets::{Atlas, Catalogue, Dossier};

fn png(cote: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, cote, cote);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&pixels.concat())
            .unwrap();
    }
    out
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(nom: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "tf-vignette-{nom}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn ecrire(&self, chemin: &str, octets: &[u8]) {
        let p = self.0.join(chemin);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, octets).unwrap();
    }
    fn bloc(&self, nom: &str, modele: &str) {
        self.ecrire(
            &format!("assets/minecraft/blockstates/{nom}.json"),
            format!(r#"{{"variants":{{"":{{"model":"minecraft:block/{nom}"}}}}}}"#).as_bytes(),
        );
        self.ecrire(
            &format!("assets/minecraft/models/block/{nom}.json"),
            modele.as_bytes(),
        );
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ROUGE: [u8; 4] = [220, 40, 40, 255];
const VERT: [u8; 4] = [40, 200, 60, 255];
const BLEU: [u8; 4] = [40, 80, 220, 255];
const GRIS: [u8; 4] = [128, 128, 128, 255];
const BLANC: [u8; 4] = [255, 255, 255, 255];

/// Un élément, ses faces nommées et leur texture (`*` : teintée).
fn element(from: [f32; 3], to: [f32; 3], faces: &[(&str, &str)]) -> String {
    let f: Vec<String> = faces
        .iter()
        .map(|(face, tex)| match tex.strip_prefix('*') {
            Some(t) => format!(r#""{face}":{{"texture":"block/{t}","tintindex":0}}"#),
            None => format!(r#""{face}":{{"texture":"block/{tex}"}}"#),
        })
        .collect();
    format!(
        r#"{{"from":{from:?},"to":{to:?},"faces":{{{}}}}}"#,
        f.join(",")
    )
}

const SIX: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

fn modele(elements: &[String]) -> String {
    format!(r#"{{"elements":[{}]}}"#, elements.join(","))
}

/// Le pack d'essai, son catalogue et son atlas.
fn pack() -> (TempDir, Catalogue, Atlas) {
    let d = TempDir::new("pack");
    for (nom, c) in [
        ("rouge", ROUGE),
        ("vert", VERT),
        ("bleu", BLEU),
        ("gris", GRIS),
    ] {
        d.ecrire(
            &format!("assets/minecraft/textures/block/{nom}.png"),
            &png(2, &[c; 4]),
        );
    }
    // Un damier de quatre couleurs : le coin (0, 0) de la texture en rouge,
    // (1, 0) en vert, (0, 1) en bleu, (1, 1) en blanc — ce qui dit le SENS.
    d.ecrire(
        "assets/minecraft/textures/block/quatre.png",
        &png(2, &[ROUGE, VERT, BLEU, BLANC]),
    );
    d.bloc(
        "sens",
        &modele(&[element(
            [0.0; 3],
            [16.0; 3],
            &[("up", "quatre"), ("south", "quatre"), ("east", "gris")],
        )]),
    );
    // Une fleur : son centre plein, ses coins transparents.
    let (f, o) = ([250, 220, 30, 255], [0, 0, 0, 0]);
    d.ecrire(
        "assets/minecraft/textures/block/fleur.png",
        &png(2, &[o, f, f, o]),
    );
    d.bloc(
        "trois",
        &modele(&[element(
            [0.0; 3],
            [16.0; 3],
            &[
                ("down", "gris"),
                ("up", "rouge"),
                ("north", "gris"),
                ("south", "vert"),
                ("west", "gris"),
                ("east", "bleu"),
            ],
        )]),
    );
    d.bloc(
        "dalle",
        &modele(&[element(
            [0.0; 3],
            [16.0, 8.0, 16.0],
            &SIX.map(|f| (f, "gris")),
        )]),
    );
    // Au fond (nord) un mur bleu, devant (sud) un muret rouge plus bas.
    d.bloc(
        "deux",
        &modele(&[
            element([0.0; 3], [16.0, 16.0, 8.0], &SIX.map(|f| (f, "bleu"))),
            element(
                [0.0, 0.0, 8.0],
                [16.0, 8.0, 16.0],
                &SIX.map(|f| (f, "rouge")),
            ),
        ]),
    );
    d.bloc(
        "herbe",
        &modele(&[element([0.0; 3], [16.0; 3], &SIX.map(|f| (f, "*gris")))]),
    );
    d.bloc(
        "croix",
        r#"{"elements":[
            {"from":[0.8,0,8],"to":[15.2,16,8],"rotation":{"origin":[8,8,8],"axis":"y","angle":45},
             "faces":{"north":{"texture":"block/fleur"},"south":{"texture":"block/fleur"}}},
            {"from":[8,0,0.8],"to":[8,16,15.2],"rotation":{"origin":[8,8,8],"axis":"y","angle":45},
             "faces":{"west":{"texture":"block/fleur"},"east":{"texture":"block/fleur"}}}]}"#,
    );
    d.bloc(
        "herbe_haute",
        r#"{"elements":[
            {"from":[0.8,0,8],"to":[15.2,16,8],"rotation":{"origin":[8,8,8],"axis":"y","angle":45},
             "faces":{"north":{"texture":"block/fleur","tintindex":0}}}]}"#,
    );
    // Un cube ordinaire, et un élément aux bornes démesurées — un pack vient
    // du disque d'un utilisateur.
    d.bloc(
        "demesure",
        &modele(&[
            element([0.0; 3], [16.0; 3], &SIX.map(|f| (f, "gris"))),
            r#"{"from":[0,0,0],"to":[1e39,16,16],"faces":{"up":{"texture":"block/rouge"}}}"#
                .to_string(),
        ]),
    );
    d.bloc("fumee", "{}");
    d.bloc(
        "fantome",
        &modele(&[element([0.0; 3], [16.0; 3], &SIX.map(|f| (f, "absente")))]),
    );

    let src = Dossier::ouvrir(d.path()).unwrap();
    let mut cat = Catalogue::new(Disposition::Pack);
    cat.charger_pack(&src).unwrap();
    cat.resoudre_modeles(&src);
    let atlas = Atlas::batir(&src, textures_citees(&cat), &|n| {
        Disposition::Pack.chemins_texture(n)
    });
    (d, cat, atlas)
}

fn de(cat: &Catalogue, atlas: &Atlas, nom: &str, teinte: [f32; 3]) -> Option<Vignette> {
    let m = cat
        .modele_de(&format!("minecraft:{nom}"))
        .expect("le modèle");
    vignette(m, atlas, teinte, 32)
}

/// La couleur qu'une face doit montrer : sa texture, fois son ombrage, en
/// linéaire.
fn attendu(c: [u8; 4], ombre: f32) -> [u8; 3] {
    let l = table_lineaire();
    [0, 1, 2].map(|k| en_srgb8(l[c[k] as usize] * ombre))
}

fn proche(p: [u8; 4], c: [u8; 3]) -> bool {
    p[3] == 255 && (0..3).all(|k| (p[k] as i32 - c[k] as i32).abs() <= 1)
}

/// **Chaque face vue est à sa place, avec son ombrage** : le dessus en haut,
/// le sud en bas à gauche, l'est en bas à droite ; les coins sont vides.
#[test]
fn un_cube_montre_son_dessus_son_sud_et_son_est() {
    let (_d, cat, atlas) = pack();
    let v = de(&cat, &atlas, "trois", [1.0; 3]).expect("une vignette");
    assert_eq!((v.cote, v.rgba.len()), (32, 32 * 32 * 4));
    let (c, q) = (16, 8);
    assert!(
        proche(v.pixel(c, q), attendu(ROUGE, OMBRE_DESSUS)),
        "dessus : {:?}",
        v.pixel(c, q)
    );
    assert!(
        proche(v.pixel(q, c + q / 2), attendu(VERT, OMBRE_SUD)),
        "sud : {:?}",
        v.pixel(q, c + 4)
    );
    assert!(
        proche(v.pixel(32 - q, c + q / 2), attendu(BLEU, OMBRE_EST)),
        "est : {:?}",
        v.pixel(32 - q, c + 4)
    );
    for (x, y) in [(0, 0), (31, 0), (0, 31), (31, 31)] {
        assert_eq!(v.pixel(x, y)[3], 0, "le coin ({x}, {y}) est vide");
    }
    // Le gris (nord, ouest, dessous) ne se voit nulle part.
    let gris = [
        attendu(GRIS, OMBRE_DESSUS),
        attendu(GRIS, OMBRE_SUD),
        attendu(GRIS, OMBRE_EST),
    ];
    for y in 0..32 {
        for x in 0..32 {
            assert!(
                !gris.iter().any(|g| proche(v.pixel(x, y), *g)),
                "({x}, {y})"
            );
        }
    }
}

/// **Une vignette se cadre sur ce qu'elle dessine** : une dalle remplit la
/// hauteur de son icône, comme le cube — au pixel de marge près.
#[test]
fn une_dalle_remplit_son_icone() {
    let (_d, cat, atlas) = pack();
    for nom in ["dalle", "trois"] {
        let v = de(&cat, &atlas, nom, [1.0; 3]).unwrap();
        let lignes: Vec<u32> = (0..32)
            .filter(|&y| (0..32).any(|x| v.pixel(x, y)[3] > 0))
            .collect();
        let colonnes: Vec<u32> = (0..32)
            .filter(|&x| (0..32).any(|y| v.pixel(x, y)[3] > 0))
            .collect();
        let (h, l) = (
            lignes.last().unwrap() - lignes[0] + 1,
            colonnes.last().unwrap() - colonnes[0] + 1,
        );
        // La plus grande des deux étendues prend les 30 pixels utiles, et
        // la marge d'un pixel tient des DEUX côtés.
        assert!(h.max(l) >= 29, "{nom} : {l} × {h}");
        assert!(lignes[0] >= 1 && colonnes[0] >= 1, "{nom} : la marge");
        assert!(
            *lignes.last().unwrap() <= 30 && *colonnes.last().unwrap() <= 30,
            "{nom} : la marge du bas et de droite"
        );
    }
}

/// **Le plus proche passe devant** : le muret rouge du sud cache le bas du
/// mur bleu qui est derrière lui.
#[test]
fn le_cuboide_le_plus_proche_passe_devant() {
    let (_d, cat, atlas) = pack();
    let v = de(&cat, &atlas, "deux", [1.0; 3]).unwrap();
    // Le bas de l'icône, au milieu : le dessus puis le sud du muret — TOUTE
    // la colonne. Le bas du mur bleu est juste derrière le dessus du muret :
    // peint dans le mauvais ordre, il passerait devant.
    let rouge = [
        attendu(ROUGE, OMBRE_DESSUS),
        attendu(ROUGE, OMBRE_SUD),
        attendu(ROUGE, OMBRE_EST),
    ];
    // À l'arête de deux faces rouges, un pixel mêle leurs deux ombrages :
    // il reste OPAQUE et rouge — le bleu de derrière n'y transparaît pas.
    for y in 17..=29 {
        let p = v.pixel(16, y);
        assert!(
            p[3] == 255 && p[0] > 3 * p[2],
            "(16, {y}) : {p:?}, le muret devant"
        );
    }
    assert!(
        (17..=29).any(|y| rouge.iter().any(|r| proche(v.pixel(16, y), *r))),
        "la colonne passe par les faces du muret"
    );
    // En haut, seul le mur bleu dépasse.
    let haut = v.pixel(16, 4);
    assert!(
        [OMBRE_DESSUS, OMBRE_SUD, OMBRE_EST]
            .iter()
            .any(|&o| proche(haut, attendu(BLEU, o))),
        "{haut:?}"
    );
}

/// **Une face teintée prend la teinte du bloc** ; une face qui ne l'est pas,
/// non — c'est la même règle que la couleur des blocs.
#[test]
fn une_face_teintee_prend_la_teinte() {
    let (_d, cat, atlas) = pack();
    let teinte = [0.2, 0.9, 0.3];
    let v = de(&cat, &atlas, "herbe", teinte).unwrap();
    let l = table_lineaire();
    let g = l[GRIS[0] as usize];
    let dessus = [0, 1, 2].map(|k| en_srgb8(g * teinte[k]));
    assert!(
        proche(v.pixel(16, 8), dessus),
        "{:?} contre {dessus:?}",
        v.pixel(16, 8)
    );
    let sans = de(&cat, &atlas, "trois", teinte).unwrap();
    assert!(
        proche(sans.pixel(16, 8), attendu(ROUGE, OMBRE_DESSUS)),
        "pas de tintindex"
    );
}

/// **Une croix de plante se montre à plat** : sa texture, agrandie, ses
/// parties transparentes restées transparentes.
#[test]
fn une_croix_se_montre_a_plat() {
    let (_d, cat, atlas) = pack();
    let v = de(&cat, &atlas, "croix", [1.0; 3]).expect("à plat");
    // La fleur : transparente en haut à gauche et en bas à droite.
    assert_eq!(v.pixel(4, 4)[3], 0);
    assert_eq!(v.pixel(27, 27)[3], 0);
    assert_eq!(v.pixel(27, 4), [250, 220, 30, 255]);
    assert_eq!(v.pixel(4, 27), [250, 220, 30, 255]);
}

/// **Rien à dessiner, pas de vignette** — un modèle sans élément, ou dont
/// aucune texture n'est dans l'atlas ; et une taille nulle.
#[test]
fn rien_a_dessiner_pas_de_vignette() {
    let (_d, cat, atlas) = pack();
    assert_eq!(de(&cat, &atlas, "fumee", [1.0; 3]), None);
    assert_eq!(de(&cat, &atlas, "fantome", [1.0; 3]), None);
    let m = cat.modele_de("minecraft:trois").unwrap();
    assert_eq!(vignette(m, &atlas, [1.0; 3], 0), None);
    // Et une autre taille se dessine aussi.
    assert_eq!(
        vignette(m, &atlas, [1.0; 3], 17).unwrap().rgba.len(),
        17 * 17 * 4
    );
}

/// **La même entrée rend les mêmes octets** : une vignette se garde, elle ne
/// doit pas changer d'un calcul à l'autre.
#[test]
fn une_vignette_est_deterministe() {
    let (_d, cat, atlas) = pack();
    for nom in ["trois", "dalle", "deux", "herbe", "croix"] {
        assert_eq!(
            de(&cat, &atlas, nom, [0.5; 3]),
            de(&cat, &atlas, nom, [0.5; 3]),
            "{nom}"
        );
    }
}

/// **Les bords sont adoucis** : un pixel que le dessin ne couvre qu'en
/// partie est à demi transparent — quatre échantillons par pixel, pas un.
#[test]
fn les_bords_sont_adoucis() {
    let (_d, cat, atlas) = pack();
    let v = de(&cat, &atlas, "trois", [1.0; 3]).unwrap();
    let partiels = v
        .rgba
        .chunks_exact(4)
        .filter(|p| p[3] > 0 && p[3] < 255)
        .count();
    assert!(partiels >= 20, "{partiels} pixels de bord adoucis");
    assert!(v.couverts() > 500, "le cube couvre l'essentiel de l'icône");
}

/// **Un élément démesuré ne se dessine pas, et n'efface pas le reste** :
/// sans la garde, le cadre deviendrait infini et toute l'icône disparaîtrait.
#[test]
fn un_element_demesure_n_efface_pas_le_reste() {
    let (_d, cat, atlas) = pack();
    let v = de(&cat, &atlas, "demesure", [1.0; 3]).expect("le cube se dessine");
    assert!(
        proche(v.pixel(16, 8), attendu(GRIS, OMBRE_DESSUS)),
        "{:?}",
        v.pixel(16, 8)
    );
}

/// **À plat aussi, une face teintée prend la teinte** — l'herbe haute est
/// une croix grise que le jeu teint.
#[test]
fn a_plat_la_teinte_s_applique() {
    let (_d, cat, atlas) = pack();
    let teinte = [0.5, 1.0, 0.25];
    let v = de(&cat, &atlas, "herbe_haute", teinte).unwrap();
    let l = table_lineaire();
    let f = [250u8, 220, 30];
    let c = [0, 1, 2].map(|k| en_srgb8(l[f[k] as usize] * teinte[k]));
    assert!(
        proche(v.pixel(27, 4), c),
        "{:?} contre {c:?}",
        v.pixel(27, 4)
    );
}

/// **Chaque texture se pose dans le SENS du jeu.** Sur le dessus, `u` court
/// vers l'est et `v` vers le sud : le coin (0, 0) de la texture est au
/// nord-ouest — le sommet HAUT de l'icône —, (1, 0) au nord-est — à droite
/// —, (0, 1) au sud-ouest — à gauche —, (1, 1) au sud-est, au centre. Sur le
/// sud, `u` vers l'est et `v` vers le BAS : le coin (0, 0) en haut à gauche
/// de la face. Une texture transposée rendrait les mêmes couleurs ailleurs.
#[test]
fn chaque_texture_se_pose_dans_le_sens_du_jeu() {
    let (_d, cat, atlas) = pack();
    let v = de(&cat, &atlas, "sens", [1.0; 3]).unwrap();
    let dessus = |c| attendu(c, OMBRE_DESSUS);
    for ((x, y), c, ou) in [
        ((16, 3), ROUGE, "le sommet haut : nord-ouest"),
        ((26, 8), VERT, "à droite : nord-est"),
        ((6, 8), BLEU, "à gauche : sud-ouest"),
        ((16, 13), BLANC, "au centre : sud-est"),
    ] {
        assert!(
            proche(v.pixel(x, y), dessus(c)),
            "dessus, {ou} : {:?}",
            v.pixel(x, y)
        );
    }
    // Le sud, en bas à gauche de l'icône : rouge en haut à gauche, blanc en
    // bas à droite de la face.
    let sud = |c| attendu(c, OMBRE_SUD);
    for ((x, y), c, ou) in [
        ((4, 14), ROUGE, "en haut à gauche"),
        ((12, 19), VERT, "en haut à droite"),
        ((4, 22), BLEU, "en bas à gauche"),
        ((12, 27), BLANC, "en bas à droite"),
    ] {
        assert!(
            proche(v.pixel(x, y), sud(c)),
            "sud, {ou} : {:?}",
            v.pixel(x, y)
        );
    }
}
