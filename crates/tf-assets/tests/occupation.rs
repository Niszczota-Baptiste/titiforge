//! **L'occupation d'un état en huitièmes**, sur un pack écrit à la main qui
//! reprend les formes du serveur : le cube, la dalle (en bas, en haut,
//! VERTICALE par une rotation de 90° autour de X), l'escalier et ses quatre
//! orientations, l'escalier vertical, le quart de bloc en `multipart`, un
//! modèle vide — et un angle NÉGATIF, que le serveur écrit.

use std::fs;
use std::path::{Path, PathBuf};

use tf_assets::catalogue::Disposition;
use tf_assets::occupation::{bit, huitiemes, occupation, occupations_declarees, PLEINE};
use tf_assets::{Catalogue, Dossier};

struct TempDir(PathBuf);

impl TempDir {
    fn new(nom: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "tf-occupation-{nom}-{}-{:?}",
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
    fn ecrire(&self, chemin: &str, texte: &str) {
        let p = self.0.join(chemin);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, texte).unwrap();
    }
    fn modele(&self, nom: &str, elements: &[([f32; 3], [f32; 3])]) {
        let e: Vec<String> = elements
            .iter()
            .map(|(a, b)| {
                format!(
                    r#"{{"from":[{},{},{}],"to":[{},{},{}],"faces":{{"up":{{"texture":"block/x"}}}}}}"#,
                    a[0], a[1], a[2], b[0], b[1], b[2]
                )
            })
            .collect();
        self.ecrire(
            &format!("assets/minecraft/models/block/{nom}.json"),
            &format!(r#"{{"elements":[{}]}}"#, e.join(",")),
        );
    }
    fn etats(&self, nom: &str, json: &str) {
        self.ecrire(&format!("assets/minecraft/blockstates/{nom}.json"), json);
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pack() -> (TempDir, Catalogue) {
    let d = TempDir::new("formes");
    d.modele("pierre", &[([0.0; 3], [16.0; 3])]);
    d.modele("dalle", &[([0.0; 3], [16.0, 8.0, 16.0])]);
    d.modele("dalle_haut", &[([0.0, 8.0, 0.0], [16.0; 3])]);
    // L'escalier du jeu : la dalle du bas, et la moitié EST du haut.
    d.modele(
        "escalier",
        &[
            ([0.0; 3], [16.0, 8.0, 16.0]),
            ([8.0, 8.0, 0.0], [16.0, 16.0, 16.0]),
        ],
    );
    // Le quart de bloc du serveur : une barre le long de l'arête basse EST.
    d.modele("quart", &[([8.0, 0.0, 0.0], [16.0, 8.0, 16.0])]);
    d.modele("vide", &[]);
    d.etats(
        "pierre",
        r#"{"variants":{"":{"model":"minecraft:block/pierre"}}}"#,
    );
    d.etats(
        "dalle",
        r#"{"variants":{
            "type=bottom,vertical=false":{"model":"minecraft:block/dalle"},
            "type=top,vertical=false":{"model":"minecraft:block/dalle_haut"},
            "type=double,vertical=false":{"model":"minecraft:block/pierre"},
            "type=bottom,vertical=true":{"model":"minecraft:block/dalle","x":90},
            "type=top,vertical=true":{"model":"minecraft:block/dalle_haut","x":90}
        }}"#,
    );
    d.etats(
        "escalier",
        r#"{"variants":{
            "facing=east,half=bottom,vertical=false":{"model":"minecraft:block/escalier"},
            "facing=south,half=bottom,vertical=false":{"model":"minecraft:block/escalier","y":90},
            "facing=west,half=bottom,vertical=false":{"model":"minecraft:block/escalier","y":180},
            "facing=north,half=bottom,vertical=false":{"model":"minecraft:block/escalier","y":270},
            "facing=east,half=top,vertical=false":{"model":"minecraft:block/escalier","x":180},
            "facing=east,half=bottom,vertical=true":{"model":"minecraft:block/escalier","x":90}
        }}"#,
    );
    d.etats(
        "quart",
        r#"{"multipart":[
            {"when":{"edge":"bottom_east"},"apply":{"model":"minecraft:block/quart","y":360}},
            {"when":{"edge":"bottom_west"},"apply":{"model":"minecraft:block/quart","y":180}},
            {"when":{"edge":"top_east"},"apply":{"model":"minecraft:block/quart","x":180}},
            {"when":{"edge":"north_east"},"apply":{"model":"minecraft:block/quart","x":90,"y":270}},
            {"when":{"north":"true"},"apply":{"model":"minecraft:block/quart","x":-90}},
            {"when":{"north":"true"},"apply":{"model":"minecraft:block/quart","x":-90}}
        ]}"#,
    );
    // Une liste de variantes tirées au hasard : la première dit la forme.
    d.etats(
        "hasard",
        r#"{"variants":{"":[
            {"model":"minecraft:block/dalle"},
            {"model":"minecraft:block/dalle","x":90}
        ]}}"#,
    );
    d.etats(
        "vide",
        r#"{"variants":{"":{"model":"minecraft:block/vide"}}}"#,
    );
    let src = Dossier::ouvrir(d.path()).unwrap();
    let mut cat = Catalogue::new(Disposition::Pack);
    cat.charger_pack(&src).unwrap();
    cat.resoudre_modeles(&src);
    (d, cat)
}

fn etat(paires: &[(&str, &str)]) -> Vec<(String, String)> {
    paires
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Les huitièmes d'une liste de (x, y, z).
fn masque(cases: &[(usize, usize, usize)]) -> u8 {
    cases.iter().fold(0, |m, &(x, y, z)| m | bit(x, y, z))
}

/// La rangée du bas, celle du haut, et chaque côté : ce que les tests
/// nomment, écrit une fois.
const BAS: u8 = 0x0F;
const HAUT: u8 = 0xF0;

fn cote_est() -> u8 {
    masque(&[(1, 0, 0), (1, 0, 1), (1, 1, 0), (1, 1, 1)])
}

/// **Le bit d'un huitième suit l'ordre YZX des sections**, et un cube les
/// remplit tous : le bas, c'est les quatre premiers bits.
#[test]
fn le_bit_d_un_huitieme_suit_l_ordre_yzx() {
    assert_eq!(bit(0, 0, 0), 1);
    assert_eq!(bit(1, 0, 0), 2);
    assert_eq!(bit(0, 0, 1), 4);
    assert_eq!(bit(0, 1, 0), 16);
    assert_eq!(masque(&[(0, 0, 0), (1, 0, 0), (0, 0, 1), (1, 0, 1)]), BAS);
    assert_eq!(BAS | HAUT, PLEINE);
}

/// **Un huitième est plein à partir de la MOITIÉ de son volume** : une
/// dalle de 4 seizièmes ne remplit rien, une de 8 remplit le bas ; deux
/// morceaux disjoints s'additionnent.
#[test]
fn un_huitieme_est_plein_a_partir_de_la_moitie() {
    use tf_mesh::Cuboide;
    let c = |min: [f32; 3], max: [f32; 3]| Cuboide {
        min,
        max,
        ..Cuboide::PLEIN
    };
    assert_eq!(huitiemes(&[c([0.0; 3], [16.0, 3.9, 16.0])]), 0);
    assert_eq!(
        huitiemes(&[c([0.0; 3], [16.0, 4.0, 16.0])]),
        BAS,
        "la moitié pile"
    );
    assert_eq!(huitiemes(&[c([0.0; 3], [16.0, 8.0, 16.0])]), BAS);
    assert_eq!(
        huitiemes(&[
            c([0.0; 3], [16.0, 2.0, 16.0]),
            c([0.0, 2.0, 0.0], [16.0, 4.0, 16.0])
        ]),
        BAS,
        "deux morceaux s'additionnent"
    );
    assert_eq!(huitiemes(&[]), 0);
    // Un poteau au coin sud-est, ajouté à une dalle trop mince : il ne
    // remplit que SON huitième — deux axes où il est dehors ne font pas un
    // volume positif.
    assert_eq!(
        huitiemes(&[
            c([0.0; 3], [16.0, 3.0, 16.0]),
            c([12.0, 0.0, 12.0], [16.0, 8.0, 16.0])
        ]),
        bit(1, 0, 1)
    );
    assert_eq!(huitiemes(&[Cuboide::PLEIN]), PLEINE);
}

/// **Les formes du serveur, par la règle du pack** : le cube, la dalle en
/// bas et en haut, la dalle VERTICALE (tournée de 90° sur X, elle occupe le
/// côté NORD), l'escalier dans ses quatre orientations — sa moitié haute du
/// côté où il regarde —, l'escalier du haut et l'escalier vertical, le
/// modèle vide. Le sens des rotations est celui du jeu : `x = 90` envoie le
/// NORD vers le bas, donc le bas vers le SUD — c'est ce qui fait regarder un
/// piston vers le bas.
#[test]
fn les_formes_du_pack_remplissent_leurs_huitiemes() {
    let (_d, cat) = pack();
    let o = |nom: &str, p: &[(&str, &str)]| occupation(&cat, &format!("minecraft:{nom}"), &etat(p));
    assert_eq!(o("pierre", &[]), Some(PLEINE));
    assert_eq!(
        o("dalle", &[("type", "bottom"), ("vertical", "false")]),
        Some(BAS)
    );
    assert_eq!(
        o("dalle", &[("type", "top"), ("vertical", "false")]),
        Some(HAUT)
    );
    assert_eq!(
        o("dalle", &[("type", "double"), ("vertical", "false")]),
        Some(PLEINE)
    );
    let nord = masque(&[(0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0)]);
    let sud = !nord;
    assert_eq!(
        o("dalle", &[("type", "bottom"), ("vertical", "true")]),
        Some(sud),
        "la dalle du bas, redressée contre le sud"
    );
    assert_eq!(
        o("dalle", &[("type", "top"), ("vertical", "true")]),
        Some(nord)
    );

    let marche = |haut: u8| Some(BAS | haut);
    let est = HAUT & cote_est();
    assert_eq!(
        o(
            "escalier",
            &[
                ("facing", "east"),
                ("half", "bottom"),
                ("vertical", "false")
            ]
        ),
        marche(est)
    );
    let sud_haut = HAUT & sud;
    assert_eq!(
        o(
            "escalier",
            &[
                ("facing", "south"),
                ("half", "bottom"),
                ("vertical", "false")
            ]
        ),
        marche(sud_haut)
    );
    let ouest_haut = HAUT & !cote_est();
    assert_eq!(
        o(
            "escalier",
            &[
                ("facing", "west"),
                ("half", "bottom"),
                ("vertical", "false")
            ]
        ),
        marche(ouest_haut)
    );
    let nord_haut = HAUT & nord;
    assert_eq!(
        o(
            "escalier",
            &[
                ("facing", "north"),
                ("half", "bottom"),
                ("vertical", "false")
            ]
        ),
        marche(nord_haut)
    );
    // Retourné (x = 180) : le plein en haut, la marche en bas, à l'est.
    assert_eq!(
        o(
            "escalier",
            &[("facing", "east"), ("half", "top"), ("vertical", "false")]
        ),
        Some(HAUT | (BAS & cote_est()))
    );
    // Vertical (x = 90) : la dalle du bas passe au sud, la moitié haute à
    // l'est devient la colonne nord-est — un L vu d'en haut, sur toute la
    // hauteur.
    let vertical = o(
        "escalier",
        &[("facing", "east"), ("half", "bottom"), ("vertical", "true")],
    )
    .unwrap();
    let colonne_nord_est = nord & cote_est();
    assert_eq!(vertical, sud | colonne_nord_est, "{vertical:08b}");
    assert_eq!(o("vide", &[]), Some(0));
    assert_eq!(o("absent", &[]), None, "un bloc inconnu du pack");
}

/// **Le quart de bloc, en `multipart`** : chaque arête place la barre, et
/// un angle NÉGATIF se lit — `x: -90` est un quart de tour, pas zéro.
#[test]
fn le_quart_de_bloc_suit_son_arete_et_l_angle_negatif_se_lit() {
    let (_d, cat) = pack();
    let o = |p: &[(&str, &str)]| occupation(&cat, "minecraft:quart", &etat(p)).unwrap();
    let bas_est = BAS & cote_est();
    assert_eq!(o(&[("edge", "bottom_east")]), bas_est);
    assert_eq!(o(&[("edge", "bottom_west")]), BAS & !cote_est());
    assert_eq!(o(&[("edge", "top_east")]), HAUT & cote_est());
    let colonne = o(&[("edge", "north_east")]);
    assert_eq!(
        colonne.count_ones(),
        2,
        "une colonne d'angle : {colonne:08b}"
    );
    assert!(
        colonne & BAS != 0 && colonne & HAUT != 0,
        "sur toute la hauteur"
    );
    let prolongement = o(&[("north", "true")]);
    assert_ne!(
        prolongement, bas_est,
        "x = -90 n'est pas zéro : le morceau se redresse"
    );
    assert_eq!(prolongement.count_ones(), 2);
}

/// **Chaque état DÉCLARÉ et son occupation** : une clé de `variants` par
/// état, et en `multipart` chaque propriété seule, à chacune de ses valeurs.
#[test]
fn les_etats_declares_portent_leur_occupation() {
    let (_d, cat) = pack();
    let dalle = occupations_declarees(&cat, cat.blockstate("minecraft:dalle").unwrap());
    assert_eq!(dalle.len(), 5);
    assert!(dalle.contains(&(etat(&[("type", "bottom"), ("vertical", "false")]), BAS)));
    let quart = occupations_declarees(&cat, cat.blockstate("minecraft:quart").unwrap());
    let cles: Vec<&Vec<(String, String)>> = quart.iter().map(|(e, _)| e).collect();
    assert_eq!(quart.len(), 5, "{cles:?}");
    assert!(quart.contains(&(etat(&[("edge", "bottom_east")]), BAS & cote_est())));
    assert!(cles.iter().all(|e| e.len() == 1), "une propriété à la fois");
    // Dans l'ordre des RÈGLES, pas des noms : `top_east` avant `north_east`.
    // Une règle répétée ne déclare pas l'état deux fois.
    assert_eq!(
        cles,
        [
            &etat(&[("edge", "bottom_east")]),
            &etat(&[("edge", "bottom_west")]),
            &etat(&[("edge", "top_east")]),
            &etat(&[("edge", "north_east")]),
            &etat(&[("north", "true")]),
        ]
    );
    let hasard = occupations_declarees(&cat, cat.blockstate("minecraft:hasard").unwrap());
    assert_eq!(
        hasard,
        vec![(Vec::new(), BAS)],
        "la première variante de la liste"
    );
    let pierre = occupations_declarees(&cat, cat.blockstate("minecraft:pierre").unwrap());
    assert_eq!(pierre, vec![(Vec::new(), PLEINE)]);
}
