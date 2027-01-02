//! **La couleur d'un bloc**, et l'espace où deux couleurs se comparent.
//!
//! OKLab se croise à une voie INDÉPENDANTE : la forme qu'Ottosson publie
//! depuis XYZ, avec une autre première matrice, elle-même ancrée à la table
//! d'exemples qu'il donne — puis aux valeurs de référence de la
//! spécification CSS Color 4. Recopier la matrice dans le test ne prouverait
//! rien : une faute de frappe y serait recopiée avec.
//!
//! La couleur des blocs se teste sur un pack écrit à la main, qui reproduit
//! les cas DIFFICILES : une bûche à deux textures, une dalle qui pèse ses
//! côtés à moitié, une frange d'herbe qui ne couvre qu'un quart de sa face,
//! une fleur sans épaisseur.

use std::fs;
use std::path::{Path, PathBuf};

use tf_assets::catalogue::{textures_citees, Disposition};
use tf_assets::couleur::{
    couleurs_des_blocs, ecart, en_srgb8, lineaire_de_oklab, oklab, table_lineaire, CouleurDeBloc,
    Couleurs,
};
use tf_assets::texture::decoder;
use tf_assets::{Atlas, Catalogue, Dossier, Teintes};

fn proche(a: [f32; 3], b: [f32; 3], tol: f32) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= tol)
}

// ── OKLab, par une voie indépendante ────────────────────────────────────────

/// sRGB linéaire → XYZ (D65) : la matrice du standard sRGB.
fn xyz(c: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = c;
    [
        0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b,
        0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b,
        0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b,
    ]
}

/// XYZ → OKLab, la forme qu'Ottosson publie DEPUIS XYZ — sa matrice M1
/// n'est pas celle que `oklab` emploie, M2 si.
fn oklab_par_xyz(x: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = x;
    let l = (0.818_933_010_1 * x + 0.361_866_742_4 * y - 0.128_859_713_7 * z).cbrt();
    let m = (0.032_984_543_6 * x + 0.929_311_871_5 * y + 0.036_145_638_7 * z).cbrt();
    let s = (0.048_200_301_8 * x + 0.264_366_269_1 * y + 0.633_851_707_0 * z).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

#[test]
fn la_voie_par_xyz_rend_la_table_d_ottosson() {
    // La table d'exemples de son article, aux trois décimales qu'il donne.
    for (x, lab) in [
        ([0.950, 1.000, 1.089], [1.000, 0.000, 0.000]),
        ([1.000, 0.000, 0.000], [0.450, 1.236, -0.019]),
        ([0.000, 1.000, 0.000], [0.922, -0.671, 0.263]),
        ([0.000, 0.000, 1.000], [0.153, -1.415, -0.449]),
    ] {
        let v = oklab_par_xyz(x);
        for k in 0..3 {
            assert!(
                (v[k] - lab[k]).abs() < 1.5e-3,
                "{x:?} → {v:?}, attendu {lab:?}"
            );
        }
    }
}

#[test]
fn oklab_rejoint_la_voie_independante_partout() {
    let mut pire = 0f64;
    for r in 0..=10 {
        for g in 0..=10 {
            for b in 0..=10 {
                let c = [r, g, b].map(|v| v as f64 / 10.0);
                let a = oklab(c.map(|v| v as f32));
                let t = oklab_par_xyz(xyz(c));
                for k in 0..3 {
                    pire = pire.max((a[k] as f64 - t[k]).abs());
                }
            }
        }
    }
    // Les deux voies ne diffèrent que par l'arrondi des matrices publiées.
    assert!(pire < 2e-3, "écart maximal {pire}");
}

#[test]
fn les_primaires_valent_celles_de_css_color_4() {
    for (c, attendu) in [
        ([1.0, 0.0, 0.0], [0.627_955, 0.224_863, 0.125_846]),
        ([0.0, 1.0, 0.0], [0.866_440, -0.233_888, 0.179_498]),
        ([0.0, 0.0, 1.0], [0.452_014, -0.032_457, -0.311_528]),
    ] {
        let v = oklab(c);
        assert!(
            proche(v, attendu, 2e-5),
            "{c:?} → {v:?}, attendu {attendu:?}"
        );
    }
}

#[test]
fn le_blanc_et_les_gris_sont_sur_l_axe_neutre() {
    assert!(proche(oklab([1.0; 3]), [1.0, 0.0, 0.0], 1e-4));
    assert_eq!(oklab([0.0; 3]), [0.0; 3], "le noir");
    let mut avant = -1.0;
    for i in 1..=100 {
        let g = i as f32 / 100.0;
        let [l, a, b] = oklab([g; 3]);
        assert!(a.abs() < 1e-4 && b.abs() < 1e-4, "gris {g} : a {a}, b {b}");
        assert!(l > avant, "la clarté monte avec la lumière");
        avant = l;
    }
}

#[test]
fn oklab_fait_l_aller_retour() {
    for r in 0..=10 {
        for g in 0..=10 {
            for b in 0..=10 {
                let c = [r, g, b].map(|v| v as f32 / 10.0);
                let retour = lineaire_de_oklab(oklab(c));
                assert!(proche(retour, c, 2e-5), "{c:?} → {retour:?}");
            }
        }
    }
}

#[test]
fn l_ecart_est_une_distance() {
    let (a, b, c) = (
        oklab([0.2, 0.4, 0.1]),
        oklab([0.9, 0.1, 0.5]),
        oklab([0.5; 3]),
    );
    assert_eq!(ecart(a, a), 0.0);
    assert_eq!(ecart(a, b), ecart(b, a));
    assert!(ecart(a, c) <= ecart(a, b) + ecart(b, c));
    assert!((ecart([0.0; 3], [0.3, 0.4, 0.0]) - 0.5).abs() < 1e-6);
}

#[test]
fn un_octet_srgb_fait_l_aller_retour() {
    let t = table_lineaire();
    for v in 0..=255u8 {
        assert_eq!(en_srgb8(t[v as usize]), v);
    }
    assert_eq!((t[0], t[255]), (0.0, 1.0));
    // Une couleur interpolée sort de la gamme ; un octet, jamais.
    assert_eq!(
        [
            en_srgb8(-0.2),
            en_srgb8(1.7),
            en_srgb8(f32::NAN),
            en_srgb8(f32::INFINITY),
            en_srgb8(f32::NEG_INFINITY)
        ],
        [0, 255, 0, 255, 0]
    );
}

// ── la moyenne d'une texture ────────────────────────────────────────────────

fn png(cote: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
    assert_eq!(pixels.len(), (cote * cote) as usize);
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

fn uni(c: [u8; 4]) -> Vec<u8> {
    png(2, &[c; 4])
}

#[test]
fn un_damier_vu_de_loin_est_un_gris_lineaire() {
    let (n, b) = ([0, 0, 0, 255], [255, 255, 255, 255]);
    let t = decoder(&png(2, &[n, b, b, n]), "damier").unwrap();
    assert_eq!(t.moyenne_lineaire, [0.5; 3], "la lumière s'additionne");
    assert_eq!(t.moyenne, [127.5; 3], "les octets, eux, disent 128");
    assert_eq!(en_srgb8(0.5), 188);
    assert_eq!(t.couverture, 1.0);
}

#[test]
fn chaque_pixel_pese_son_alpha() {
    let t = decoder(
        &png(
            2,
            &[
                [255, 0, 0, 255],
                [0, 255, 0, 51],
                [9, 9, 9, 0],
                [200, 200, 200, 0],
            ],
        ),
        "frange",
    )
    .unwrap();
    // Rouge plein, vert à un cinquième, deux pixels sans couleur.
    let attendu = [1.0 / 1.2, 0.2 / 1.2, 0.0];
    assert!(
        proche(t.moyenne_lineaire, attendu, 1e-6),
        "{:?}",
        t.moyenne_lineaire
    );
    assert!((t.couverture - 1.2 / 4.0).abs() < 1e-6, "{}", t.couverture);
    let vide = decoder(&uni([10, 20, 30, 0]), "vide").unwrap();
    assert_eq!((vide.moyenne_lineaire, vide.couverture), ([0.0; 3], 0.0));
}

// ── la couleur des blocs ────────────────────────────────────────────────────

struct TempDir(PathBuf);

impl TempDir {
    fn new(nom: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "tf-couleur-{nom}-{}-{:?}",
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
    /// Un bloc à une variante, et son modèle.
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
    fn texture(&self, nom: &str, png: &[u8]) {
        self.ecrire(&format!("assets/minecraft/textures/block/{nom}.png"), png);
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Un cuboïde et ses faces, `(face, texture, teintée)`.
fn element(from: [f32; 3], to: [f32; 3], faces: &[(&str, &str, bool)]) -> String {
    let faces: Vec<String> = faces
        .iter()
        .map(|(f, t, teinte)| {
            let ti = if *teinte { r#","tintindex":0"# } else { "" };
            format!(r#""{f}":{{"texture":"block/{t}"{ti}}}"#)
        })
        .collect();
    format!(
        r#"{{"from":{from:?},"to":{to:?},"faces":{{{}}}}}"#,
        faces.join(",")
    )
}

fn modele(elements: &[String]) -> String {
    format!(r#"{{"elements":[{}]}}"#, elements.join(","))
}

const SIX: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

fn cube(textures: [&str; 6]) -> String {
    let faces: Vec<(&str, &str, bool)> = SIX
        .iter()
        .zip(textures)
        .map(|(f, t)| (*f, t, false))
        .collect();
    modele(&[element([0.0; 3], [16.0; 3], &faces)])
}

/// Le pack des cas difficiles, et sa table.
fn table() -> Couleurs {
    let d = TempDir::new("blocs");
    let (blanc, noir) = ([255, 255, 255, 255], [0, 0, 0, 255]);
    d.texture("blanc", &uni(blanc));
    d.texture("noir", &uni(noir));
    d.texture("gris", &uni([200, 200, 200, 255]));
    d.texture("terre", &uni([150, 100, 60, 255]));
    d.texture("verre", &uni([220, 240, 255, 128]));
    // La frange d'herbe : un pixel gris sur quatre, le reste vide.
    d.texture(
        "frange",
        &png(
            2,
            &[
                [180, 180, 180, 255],
                [0, 0, 0, 0],
                [0, 0, 0, 0],
                [0, 0, 0, 0],
            ],
        ),
    );
    d.texture(
        "fleur",
        &png(
            2,
            &[
                [255, 0, 0, 255],
                [0, 0, 0, 0],
                [0, 0, 0, 0],
                [255, 0, 0, 255],
            ],
        ),
    );

    d.bloc("pierre", &cube(["gris"; 6]));
    d.bloc(
        "buche",
        &cube(["blanc", "blanc", "noir", "noir", "noir", "noir"]),
    );
    d.bloc(
        "dalle",
        &modele(&[element(
            [0.0; 3],
            [16.0, 8.0, 16.0],
            &[
                ("down", "blanc", false),
                ("up", "blanc", false),
                ("north", "noir", false),
                ("south", "noir", false),
                ("west", "noir", false),
                ("east", "noir", false),
            ],
        )]),
    );
    d.bloc("vitre", &cube(["verre"; 6]));
    let cotes = |t: &'static str, teinte: bool| -> Vec<(&'static str, &'static str, bool)> {
        ["north", "south", "west", "east"]
            .iter()
            .map(|f| (*f, t, teinte))
            .collect()
    };
    let mut faces_herbe = vec![("up", "blanc", true), ("down", "terre", false)];
    faces_herbe.extend(cotes("terre", false));
    d.bloc(
        // Le nom du JEU : c'est lui qui dit que la face teintée l'est en
        // herbe — un bloc que le jeu ne teint pas garderait sa texture.
        "grass_block",
        &modele(&[
            element([0.0; 3], [16.0; 3], &faces_herbe),
            element([0.0; 3], [16.0; 3], &cotes("frange", true)),
        ]),
    );
    d.bloc(
        "coquelicot",
        &modele(&[element(
            [0.8, 0.0, 8.0],
            [15.2, 16.0, 8.0],
            &[
                ("north", "fleur", false),
                ("south", "fleur", false),
                ("east", "fleur", false),
            ],
        )]),
    );
    // Un plan sans épaisseur DANS un cube : ses faces de chant n'ont pas
    // d'aire, et leur texture ne compte pas.
    d.bloc(
        "chant",
        &modele(&[
            element([0.0; 3], [16.0; 3], &SIX.map(|f| (f, "gris", false))),
            element(
                [0.0, 0.0, 8.0],
                [16.0, 16.0, 8.0],
                &[("north", "gris", false), ("up", "verre", false)],
            ),
        ]),
    );
    // Deux éléments qu'aucun f32 ne sait peser : 1e39 n'y tient pas (le
    // premier commence et finit à l'infini, l'aire de sa face n'est pas un
    // nombre), et 6e38 de long non plus (l'aire du second est infinie). Un
    // pack vient du disque d'un utilisateur : il ne doit pas empoisonner le
    // bloc.
    d.bloc(
        "demesure",
        &modele(&[
            element([0.0; 3], [16.0; 3], &SIX.map(|f| (f, "gris", false))),
            r#"{"from":[1e39,0,0],"to":[1e39,16,16],"faces":{"north":{"texture":"block/noir"}}}"#
                .to_string(),
            r#"{"from":[-3e38,0,8],"to":[3e38,16,8],"faces":{"north":{"texture":"block/blanc"}}}"#
                .to_string(),
        ]),
    );
    d.bloc("fumee", r#"{}"#);
    d.bloc("fantome", &cube(["absente"; 6]));
    d.bloc(
        "rapiece",
        &cube(["gris", "gris", "gris", "gris", "gris", "absente"]),
    );

    let src = Dossier::ouvrir(d.path()).unwrap();
    let mut cat = Catalogue::new(Disposition::Pack);
    cat.charger_pack(&src).unwrap();
    cat.resoudre_modeles(&src);
    let atlas = Atlas::batir(&src, textures_citees(&cat), &|n| {
        Disposition::Pack.chemins_texture(n)
    });
    couleurs_des_blocs(&cat, &atlas, &Teintes::default())
}

fn bloc<'a>(t: &'a Couleurs, nom: &str) -> &'a CouleurDeBloc {
    t.de(&format!("minecraft:{nom}"))
        .unwrap_or_else(|| panic!("{nom} absent de la table"))
}

fn lin(octet: u8) -> f32 {
    table_lineaire()[octet as usize]
}

#[test]
fn un_cube_d_une_seule_texture_a_sa_couleur() {
    let t = table();
    let p = bloc(&t, "pierre");
    assert_eq!(p.lineaire, [lin(200); 3]);
    assert_eq!(p.oklab, oklab(p.lineaire));
    assert!(p.cube && p.opaque && p.une_texture, "{p:?}");
}

#[test]
fn chaque_face_pese_son_aire() {
    let t = table();
    // Deux faces blanches, quatre noires, de même aire.
    let b = bloc(&t, "buche");
    assert!(proche(b.lineaire, [1.0 / 3.0; 3], 1e-6), "{:?}", b.lineaire);
    assert!(b.cube && b.opaque && !b.une_texture, "{b:?}");
    // La dalle : dessus et dessous pèsent 256 chacun, ses quatre côtés à
    // moitié, 128 — autant de blanc que de noir.
    let d = bloc(&t, "dalle");
    assert!(proche(d.lineaire, [0.5; 3], 1e-6), "{:?}", d.lineaire);
    assert!(!d.cube && d.opaque && !d.une_texture, "{d:?}");
}

#[test]
fn ce_qu_on_voit_au_travers_n_est_pas_opaque() {
    let t = table();
    let v = bloc(&t, "vitre");
    assert!(v.cube && !v.opaque && v.une_texture, "{v:?}");
    // La fleur : rouge, sans épaisseur, trouée — ses faces de chant ne
    // montrent rien et ne pèsent rien.
    let f = bloc(&t, "coquelicot");
    assert_eq!(f.lineaire, [1.0, 0.0, 0.0]);
    assert!(!f.cube && !f.opaque, "{f:?}");
}

#[test]
fn une_frange_teintee_ne_pese_que_ce_qu_elle_couvre() {
    let t = table();
    let h = bloc(&t, "grass_block");
    let vert = tf_assets::apparence::teinte_finale(Teintes::default().herbe);
    let terre = [150, 100, 60].map(lin);
    let gris = lin(180);
    // Dessus blanc teinté : 256 ; dessous et côtés de terre : 5 × 256 ;
    // la frange, teintée, sur les quatre côtés, un quart de chacun.
    let attendu: [f32; 3] = std::array::from_fn(|k| {
        (256.0 * vert[k] + 5.0 * 256.0 * terre[k] + 4.0 * 64.0 * gris * vert[k])
            / (6.0 * 256.0 + 4.0 * 64.0)
    });
    assert!(
        proche(h.lineaire, attendu, 1e-5),
        "{:?} contre {attendu:?}",
        h.lineaire
    );
    // La frange trouée n'est pas à ras du cuboïde PLEIN : le bloc bouche.
    assert!(h.cube && h.opaque && !h.une_texture, "{h:?}");
}

#[test]
fn sans_face_visible_un_bloc_n_a_pas_de_couleur() {
    let t = table();
    for nom in ["fumee", "fantome"] {
        assert!(t.de(&format!("minecraft:{nom}")).is_none(), "{nom}");
    }
    // Une face dont la texture manque ne compte pas ; les autres, si.
    let r = bloc(&t, "rapiece");
    assert_eq!(r.lineaire, [lin(200); 3]);
    assert_eq!(
        t.len(),
        9,
        "{:?}",
        t.blocs().iter().map(|b| &b.nom).collect::<Vec<_>>()
    );
}

#[test]
fn une_face_sans_aire_ne_compte_pas() {
    let t = table();
    let c = bloc(&t, "chant");
    assert_eq!(c.lineaire, [lin(200); 3]);
    assert!(c.cube && c.opaque && c.une_texture, "{c:?}");
}

#[test]
fn une_face_qu_on_ne_sait_pas_peser_ne_compte_pas() {
    let t = table();
    let d = bloc(&t, "demesure");
    assert_eq!(d.lineaire, [lin(200); 3], "{d:?}");
    assert!(
        d.une_texture,
        "ni la face noire ni la blanche n'ont été pesées : {d:?}"
    );
}

#[test]
fn la_table_se_range_par_nom_et_garde_la_premiere_couleur() {
    let c = |nom: &str, v: f32| CouleurDeBloc {
        nom: nom.into(),
        lineaire: [v; 3],
        oklab: oklab([v; 3]),
        cube: true,
        opaque: true,
        une_texture: true,
    };
    let t = Couleurs::depuis(vec![c("b", 0.1), c("a", 0.2), c("b", 0.3), c("c", 0.4)]);
    let noms: Vec<&str> = t.blocs().iter().map(|b| b.nom.as_str()).collect();
    assert_eq!(noms, ["a", "b", "c"]);
    assert_eq!(t.de("b").unwrap().lineaire, [0.1; 3], "la première");
    assert!(t.de("d").is_none() && !t.is_empty());
}
