//! **Les notes** — un texte et sa flèche posés sur une face : les étiquettes
//! de Revit, le texte à repère de SketchUp.
//!
//! Ce que ces tests tiennent : la pointe d'une flèche est SUR la face
//! annotée, pas dedans ni devant ; un texte et un décalage tenables, quoi
//! qu'on tape ou glisse ; un fichier qui rend les notes AU BIT PRÈS et
//! refuse au moindre doute — il vit À CÔTÉ des séances, comme les vues ; les
//! gestes de l'outil, croisés à la VISÉE réelle ; et le relevé de chaque
//! image, croisé à `Camera::projeter` et à la règle des shaders pour la
//! coupe (`Coupe::ote`) — jamais à des chiffres recopiés.

mod commun;

use commun::{semer, Jetable};
use tf_app::etat::{Etat, Outil, PlanDeReference, RepereDeNote, SousLeCurseur};
use tf_app::fichier_de_monde::Lecture;
use tf_app::gestes::Action;
use tf_app::notes::{self, Note, Notes, DECALAGE_MAX, DECALAGE_PAR_DEFAUT, NOTES_MAX, TEXTE_MAX};
use tf_render::controles::{Mode, Vue};
use tf_world::coords::BlockPos;
use tf_world::selection::{Direction, DIRECTIONS};
use tf_world::{Fermeture, Seance};

fn bp(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn centre(c: BlockPos) -> [f32; 3] {
    [c.x as f32 + 0.5, c.y as f32 + 0.5, c.z as f32 + 0.5]
}

fn voisine(c: BlockPos, d: Direction) -> BlockPos {
    let p = d.pas();
    bp(c.x + p[0], c.y + p[1], c.z + p[2])
}

// ── la note ─────────────────────────────────────────────────────────────────

/// **La pointe est au milieu de la face annotée** : à mi-chemin des centres
/// de la case et de sa voisine par cette face — donc sur le plan qui les
/// sépare. Ni dedans, où la case la cacherait, ni devant, où elle
/// flotterait.
#[test]
fn la_pointe_est_au_milieu_de_la_face() {
    for c in [bp(3, -5, 7), bp(-1, -64, -1), bp(0, 0, 0)] {
        for d in DIRECTIONS {
            let n = Note {
                case: c,
                face: d,
                decalage: [0, 0],
                texte: "x".into(),
            };
            let (a, b) = (centre(c), centre(voisine(c, d)));
            let milieu: [f32; 3] = std::array::from_fn(|k| (a[k] + b[k]) / 2.0);
            assert_eq!(n.pointe(), milieu, "{c:?} face {}", d.nom());
        }
    }
}

/// **La face d'une note est celle qui sépare la case de celle d'avant** —
/// et rien quand elles ne sont pas voisines par une face : une face inventée
/// désignerait le mauvais côté du mur.
#[test]
fn la_face_vient_de_la_case_d_avant() {
    let c = bp(10, -20, 30);
    for d in DIRECTIONS {
        assert_eq!(notes::face_entre(c, voisine(c, d)), Some(d), "{}", d.nom());
    }
    for avant in [
        c,
        bp(11, -19, 30),
        bp(12, -20, 30),
        bp(11, -20, 31),
        bp(9, -21, 29),
    ] {
        assert_eq!(notes::face_entre(c, avant), None, "{avant:?}");
    }
}

/// **Un texte de note se vérifie** : les blancs du bord partent, l'intérieur
/// reste ; vide, trop long ou porteur d'un caractère de contrôle, il se
/// refuse. La longueur se compte en CARACTÈRES : une note en hangeul ou
/// accentuée tient autant qu'une note en ASCII.
#[test]
fn un_texte_de_note_se_verifie() {
    assert_eq!(
        notes::verifier_texte("  Porte  du donjon \u{3000}"),
        Ok("Porte  du donjon".into())
    );
    // U+0085 (NEL) est un blanc ET un contrôle : au bord il part, dedans il
    // casserait une ligne.
    assert_eq!(notes::verifier_texte("\u{85}x"), Ok("x".into()));
    for refuse in [
        "", "   ", "\u{3000}", "a\nb", "a\tb", "a\rb", "a\u{7f}b", "a\u{85}b",
    ] {
        assert!(notes::verifier_texte(refuse).is_err(), "{refuse:?}");
    }
    let accentue = "é".repeat(TEXTE_MAX);
    assert!(
        accentue.len() > TEXTE_MAX,
        "témoin : plus d'octets que de caractères"
    );
    assert_eq!(notes::verifier_texte(&accentue), Ok(accentue.clone()));
    assert_eq!(
        notes::verifier_texte("한국어 건물 · 성벽"),
        Ok("한국어 건물 · 성벽".into())
    );
    assert!(notes::verifier_texte(&format!("{accentue}é")).is_err());
    assert!(notes::verifier_texte(&"a".repeat(TEXTE_MAX + 1)).is_err());
    let m = notes::verifier_texte("").unwrap_err();
    assert!(m.contains("texte"), "dit pour un humain : {m}");
}

/// **Un décalage tenable** : arrondi au point, borné sur chaque axe ; ce
/// qu'egui n'a pas su placer (`NaN`) vaut zéro, l'infini s'arrête au bord.
#[test]
fn un_decalage_se_borne() {
    let m = DECALAGE_MAX;
    assert_eq!(notes::borner_decalage([2.4, -2.6]), [2, -3]);
    assert_eq!(notes::borner_decalage([2.5, -2.5]), [3, -3]);
    assert_eq!(notes::borner_decalage([1e9, -1e9]), [m, -m]);
    assert_eq!(
        notes::borner_decalage([f32::INFINITY, f32::NEG_INFINITY]),
        [m, -m]
    );
    assert_eq!(notes::borner_decalage([f32::NAN, 7.0]), [0, 7]);
    assert_eq!(
        notes::borner_decalage([m as f32, -(m as f32)]),
        [m, -m],
        "la borne elle-même se garde"
    );
}

/// **Poser une note** : elle prend le rang suivant, son texte vérifié, son
/// décalage borné ; refusée, la liste ne bouge pas. Jamais plus de
/// [`NOTES_MAX`], et la dernière place se prend.
#[test]
fn poser_une_note() {
    let mut n = Notes::default();
    assert!(n.is_empty());
    assert_eq!(
        n.ajouter(bp(1, 2, 3), Direction::PlusY, [5, -6], "  Porte "),
        Ok(0)
    );
    assert_eq!(
        n.ajouter(bp(1, 2, 3), Direction::MoinsZ, [9999, -9999], "Nord"),
        Ok(1)
    );
    assert_eq!(
        n.liste()[0],
        Note {
            case: bp(1, 2, 3),
            face: Direction::PlusY,
            decalage: [5, -6],
            texte: "Porte".into(),
        }
    );
    assert_eq!(n.liste()[1].decalage, [DECALAGE_MAX, -DECALAGE_MAX]);
    let avant = n.clone();
    assert!(n
        .ajouter(bp(0, 0, 0), Direction::PlusX, [0, 0], " ")
        .is_err());
    assert_eq!(n, avant, "refusée, rien ne bouge");

    let mut n = Notes::default();
    for k in 0..NOTES_MAX {
        assert_eq!(
            n.ajouter(bp(k as i32, 0, 0), Direction::PlusY, [0, 0], "x"),
            Ok(k)
        );
    }
    let plein = n.clone();
    let m = n
        .ajouter(bp(-1, 0, 0), Direction::PlusY, [0, 0], "x")
        .unwrap_err();
    assert!(m.contains(&NOTES_MAX.to_string()), "{m}");
    assert_eq!(n, plein);
}

/// **Retirer, changer, déplacer** : par rang, ou toutes celles d'une case
/// quelle que soit leur face — les autres gardent leur ordre. Changer un
/// texte le vérifie comme à la pose ; déplacer borne, et dit si l'étiquette
/// a bougé.
#[test]
fn retirer_changer_deplacer() {
    let mut n = Notes::default();
    let c = bp(4, 5, 6);
    for (case, face, t) in [
        (c, Direction::PlusY, "a"),
        (bp(0, 0, 0), Direction::PlusX, "b"),
        (c, Direction::MoinsX, "c"),
        (bp(4, 5, 7), Direction::PlusY, "d"),
    ] {
        n.ajouter(case, face, [0, 0], t).unwrap();
    }
    let textes = |n: &Notes| {
        n.liste()
            .iter()
            .map(|x| x.texte.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(n.retirer_de(c), 2);
    assert_eq!(textes(&n), ["b", "d"]);
    assert_eq!(n.retirer_de(c), 0);

    assert_eq!(n.modifier(1, "  e "), Ok(()));
    assert_eq!(textes(&n), ["b", "e"]);
    assert!(n.modifier(1, "").is_err());
    assert!(n.modifier(2, "f").is_err(), "une note qui n'existe pas");
    assert_eq!(textes(&n), ["b", "e"]);

    assert!(n.deplacer(0, [10, 20]));
    assert!(!n.deplacer(0, [10, 20]), "déjà là");
    assert!(n.deplacer(0, [DECALAGE_MAX + 1, 0]));
    assert_eq!(n.liste()[0].decalage, [DECALAGE_MAX, 0]);
    assert!(
        !n.deplacer(0, [DECALAGE_MAX + 50, 0]),
        "borné, il n'a pas bougé"
    );
    assert!(!n.deplacer(5, [1, 1]));

    assert_eq!(n.retirer(0).map(|x| x.texte), Some("b".into()));
    assert_eq!(n.retirer(1), None);
    assert_eq!(textes(&n), ["e"]);
}

/// **Des notes tapées d'un coup** — ce que la capture prend : la case, la
/// face par son nom, le texte ; le reste se refuse en le nommant.
#[test]
fn des_notes_se_tapent() {
    let n =
        notes::depuis_texte(" 0,-10,0 haut Porte du donjon ; 8,-10,3   Nord   À  finir;").unwrap();
    assert_eq!(n.len(), 2);
    assert_eq!(
        n.liste()[0],
        Note {
            case: bp(0, -10, 0),
            face: Direction::PlusY,
            decalage: DECALAGE_PAR_DEFAUT,
            texte: "Porte du donjon".into(),
        }
    );
    assert_eq!(n.liste()[1].face, Direction::MoinsZ);
    assert_eq!(n.liste()[1].texte, "À  finir");
    assert!(notes::depuis_texte("").unwrap().is_empty());
    for (faux, cite) in [
        ("1,2 haut x", "1,2"),
        ("a,b,c haut x", "a,b,c"),
        ("1,2,3,4 haut x", "1,2,3,4"),
        ("1,2,3 dessus x", "dessus"),
        ("1,2,3 haut", "1,2,3 haut"),
        ("1,2,3", "n'est pas une face"),
    ] {
        let m = notes::depuis_texte(faux).unwrap_err();
        assert!(m.contains(cite), "{faux:?} : {m}");
    }
}

// ── le fichier ──────────────────────────────────────────────────────────────

/// Des notes qui exercent chaque champ : coordonnées négatives et loin de
/// l'origine, les six faces, les décalages aux bornes, des textes à espaces
/// doubles, en hangeul, qui ressemblent à des champs ou au mot `fin`.
fn notes_variees() -> Notes {
    let mut n = Notes::default();
    let lignes = [
        (bp(-30_000_000, -64, 29_999_999), "Bout du monde"),
        (bp(0, 319, 0), "fin"),
        (bp(12, -10, -3), "12 34 haut 5"),
        (bp(1, 2, 3), "deux  espaces"),
        (bp(-1, -1, -1), "한국어 건물 · 성벽"),
        (bp(7, 8, 9), "note 1 2 3 haut 0 0 piège"),
    ];
    for (k, (c, t)) in lignes.into_iter().enumerate() {
        let d = [
            [DECALAGE_MAX, -DECALAGE_MAX],
            [-DECALAGE_MAX, DECALAGE_MAX],
            [0, 0],
            [28, -36],
            [-1, 1],
            [399, -7],
        ][k];
        n.ajouter(c, DIRECTIONS[k], d, t).unwrap();
    }
    n
}

/// **Le fichier rend les mêmes notes au bit près** — et le texte qu'il
/// écrit est celui qu'il relit.
#[test]
fn le_fichier_rend_les_memes_notes_au_bit_pres() {
    let n = notes_variees();
    let t = notes::encoder(&n);
    assert_eq!(notes::decoder(&t), Some(n.clone()));
    assert_eq!(notes::encoder(&notes::decoder(&t).unwrap()), t);
    let vide = Notes::default();
    assert_eq!(notes::encoder(&vide), "titiforge-notes 1\nfin\n");
    assert_eq!(notes::decoder(&notes::encoder(&vide)), Some(vide));
    // Un éditeur de texte sous Windows réécrit les fins de ligne : ça se
    // relit pareil.
    assert_eq!(notes::decoder(&t.replace('\n', "\r\n")), Some(n));
}

/// Le texte `t` où le champ `champ` (séparé par des espaces) de la ligne
/// `ligne` vaut `valeur`.
fn changer(t: &str, ligne: usize, champ: usize, valeur: &str) -> String {
    let mut lignes: Vec<String> = t.lines().map(String::from).collect();
    let mut champs: Vec<&str> = lignes[ligne].split(' ').collect();
    champs[champ] = valeur;
    lignes[ligne] = champs.join(" ");
    let mut s = lignes.join("\n");
    s.push('\n');
    s
}

/// **Au moindre doute, le fichier ne se relit pas** : une note à moitié
/// comprise désignerait autre chose que ce qu'on a annoté.
#[test]
fn au_moindre_doute_le_fichier_ne_se_relit_pas() {
    let t = notes::encoder(&notes_variees());
    assert!(notes::decoder(&t).is_some(), "témoin");
    // La troisième note : `note 12 -10 -3 bas 0 0 12 34 haut 5`.
    let fautes = [
        t.replacen("titiforge-notes 1", "titiforge-vues 1", 1),
        t.replacen("titiforge-notes 1", "titiforge-notes", 1),
        t.replacen("titiforge-notes 1", "titiforge-notes 0", 1),
        t.replacen("titiforge-notes 1", "titiforge-notes 2", 1),
        t.replacen("titiforge-notes 1", "titiforge-notes  1", 1),
        t.replacen("titiforge-notes 1", "titiforge-notes 1 ", 1),
        changer(&t, 3, 0, "Note"),
        changer(&t, 3, 1, "12.5"),
        changer(&t, 3, 2, "99999999999"),
        changer(&t, 3, 3, ""),
        changer(&t, 3, 4, "Bas"),
        changer(&t, 3, 4, "dessous"),
        changer(&t, 3, 5, &(DECALAGE_MAX + 1).to_string()),
        changer(&t, 3, 6, &(-DECALAGE_MAX - 1).to_string()),
        changer(&t, 3, 6, "x"),
        // Un texte qui ne ressortirait pas tel quel : précédé d'un blanc.
        changer(&t, 3, 7, " 12"),
        t.replacen(" 0 0 12 34 haut 5", " 0 0", 1),
        t.replacen(" 0 0 12 34 haut 5", " 0 0 ", 1),
        t.replacen("12 34 haut 5", &"y".repeat(TEXTE_MAX + 1), 1),
        t.replacen("12 34 haut 5", "12\t34", 1),
        t.replacen("fin\n", "", 1).replacen("\nfin\n", "\n", 1),
        format!("{t}note 0 0 0 haut 0 0 après la fin\n"),
        t.replacen("\nnote 1 2 3", "\n\nnote 1 2 3", 1),
    ];
    for (k, f) in fautes.iter().enumerate() {
        assert_eq!(notes::decoder(f), None, "faute {k} relue : {f:?}");
    }
    // Ce qui n'est pas un doute : des lignes vides après `fin`, les bornes
    // exactes d'un décalage.
    assert!(notes::decoder(&format!("{t}\n\n  \n")).is_some());
    assert!(notes::decoder(&changer(&t, 3, 5, &DECALAGE_MAX.to_string())).is_some());

    // Le plafond de notes vaut aussi pour ce qui vient du disque.
    let ligne = "note 0 0 0 haut 0 0 x\n";
    let fichier = |k: usize| format!("titiforge-notes 1\n{}fin\n", ligne.repeat(k));
    assert_eq!(
        notes::decoder(&fichier(NOTES_MAX)).map(|n| n.len()),
        Some(NOTES_MAX)
    );
    assert_eq!(notes::decoder(&fichier(NOTES_MAX + 1)), None);
}

/// **Un fichier coupé ne se relit pas**, où qu'on le coupe — au milieu d'un
/// texte il donnerait sinon une note au texte raccourci. Seule la coupure du
/// dernier saut de ligne garde tout.
#[test]
fn un_fichier_coupe_ne_se_relit_pas() {
    let n = notes_variees();
    let t = notes::encoder(&n);
    for k in (0..t.len()).filter(|&k| t.is_char_boundary(k)) {
        if let Some(r) = notes::decoder(&t[..k]) {
            assert!(
                k == t.len() - 1 && r == n,
                "coupé à {k} octets, il se relit : {:?}",
                &t[..k]
            );
        }
    }
}

/// **Le fichier des notes vit À CÔTÉ des séances, sous leur clé** — comme
/// celui des vues, sans jamais être le même.
#[test]
fn le_fichier_des_notes_est_a_cote_des_seances_sous_leur_cle() {
    let donnees = Jetable::neuf("notes-donnees");
    let seances = donnees.chemin().join("seances");
    let a = Jetable::neuf("notes-a");
    let b = Jetable::neuf("notes-b");
    for d in [a.chemin(), b.chemin()] {
        std::fs::create_dir_all(d.join("monde")).unwrap();
    }
    let (ma, mb) = (a.chemin().join("monde"), b.chemin().join("monde"));
    let f = notes::fichier_de(&seances, &ma).unwrap();
    let seance = tf_world::session::dossier_de(&seances, &ma);
    assert!(
        f.starts_with(donnees.chemin().join("notes")),
        "{}",
        f.display()
    );
    assert!(!f.starts_with(&seance), "jamais DANS la séance");
    assert_eq!(f.extension().unwrap(), "txt");
    assert_eq!(f.file_stem(), seance.file_name(), "la clé de la séance");
    assert_ne!(
        tf_app::vues::fichier_de(&seances, &ma),
        Some(f.clone()),
        "les vues ont leur propre fichier"
    );
    assert_eq!(
        notes::fichier_de(&seances, &ma.join("..").join("monde")),
        Some(f.clone()),
        "le même monde par un autre chemin"
    );
    assert_ne!(notes::fichier_de(&seances, &mb), Some(f));
}

/// **Les notes survivent à une séance effacée** — une séance sans travail
/// efface son dossier en se fermant, après chaque « Écrire dans la save ».
#[test]
fn les_notes_survivent_a_une_seance_effacee() {
    let donnees = Jetable::neuf("notes-survie");
    let seances = donnees.chemin().join("seances");
    let monde = Jetable::neuf("notes-survie-monde");
    semer(monde.chemin(), 1, 1);
    let (s, _, _) = Seance::ouvrir(&seances, monde.chemin()).unwrap();
    let f = notes::fichier_de(&seances, monde.chemin()).unwrap();
    let n = notes_variees();
    notes::ecrire(&f, &notes::encoder(&n)).unwrap();
    assert!(matches!(s.fermer().unwrap(), Fermeture::Effacee));
    match notes::lire(&f) {
        Lecture::Lues(r) => assert_eq!(r, n),
        autre => panic!("les notes ont disparu avec la séance : {autre:?}"),
    }
}

/// **Lire et écrire** : absent n'est pas une faute ; illisible, le fichier
/// part à côté ; qu'on n'a pas pu lire, il reste où il est et rien ne
/// s'écrira par-dessus.
#[test]
fn lire_et_ecrire_le_fichier_des_notes() {
    let d = Jetable::neuf("notes-disque");
    let f = d.chemin().join("profond").join("notes").join("m.txt");
    assert!(matches!(notes::lire(&f), Lecture::Absent));
    let n = notes_variees();
    notes::ecrire(&f, &notes::encoder(&n)).unwrap();
    assert!(matches!(notes::lire(&f), Lecture::Lues(r) if r == n));
    let restes: Vec<_> = std::fs::read_dir(f.parent().unwrap())
        .unwrap()
        .map(|x| x.unwrap().file_name())
        .collect();
    assert_eq!(
        restes,
        [std::ffi::OsString::from("m.txt")],
        "aucun temporaire"
    );

    // Un fichier de VUES là où l'on attend des notes : illisible ici.
    std::fs::write(&f, "titiforge-vues 2\nfin\n").unwrap();
    let Lecture::Illisible(de_cote) = notes::lire(&f) else {
        panic!("un fichier illisible doit se dire");
    };
    assert_eq!(
        std::fs::read_to_string(&de_cote).unwrap(),
        "titiforge-vues 2\nfin\n"
    );
    assert!(!f.exists());

    let g = d.chemin().join("dossier.txt");
    std::fs::create_dir_all(g.join("dedans")).unwrap();
    let lu = notes::lire(&g);
    assert!(matches!(lu, Lecture::Inaccessible(_)), "{lu:?}");
    assert!(!lu.laisse_ecrire());
    assert!(g.join("dedans").is_dir(), "laissé tel quel");
}

// ── l'état ──────────────────────────────────────────────────────────────────

fn modele() -> tf_render::Camera {
    tf_render::Camera {
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    }
}

const ASPECT: f32 = 1.5;

/// Un mur nord-sud en x = 20, de y 60 à 79 et de z −10 à 9 ; l'œil à vingt
/// blocs, à hauteur, le regard vers l'est.
fn mur(q: [i32; 3]) -> bool {
    q[0] == 20 && (60..80).contains(&q[1]) && (-10..10).contains(&q[2])
}

fn devant_le_mur() -> Etat {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 70.5, 0.5], 0.0, 0.0);
    e.agir(Action::Outil(Outil::Note));
    e
}

fn relever(e: &mut Etat, souris: Option<[f32; 2]>) {
    relever_dans(e, souris, &mur);
}

fn relever_dans(e: &mut Etat, souris: Option<[f32; 2]>, solide: &dyn Fn([i32; 3]) -> bool) {
    let c = e.camera(&modele());
    e.relever_vise(&c, ASPECT, souris, PORTEE, solide);
}

const PORTEE: f32 = 256.0;

/// **Le témoin de l'occultation, par une autre voie que la marche de
/// cases** : le segment de l'œil à la pointe, échantillonné au cent-
/// millième de sa longueur ; cachée si un point d'AVANT la pointe tombe dans
/// une case pleine que la coupe laisse voir. Une caméra en perspective :
/// tous les rayons partent de l'œil. Au-delà de la portée, on ne sait pas.
fn cachee_au_temoin(
    cam: &tf_render::Camera,
    pointe: [f32; 3],
    solide: &dyn Fn([i32; 3]) -> bool,
) -> bool {
    let o = cam.oeil;
    let d = [pointe[0] - o[0], pointe[1] - o[1], pointe[2] - o[2]];
    let longueur = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if longueur > PORTEE {
        return false;
    }
    let n = 100_000;
    // La pointe est SUR la frontière de sa case : on s'arrête un vingtième de
    // bloc avant, bien plus loin que l'arrondi, bien plus près que le demi-bloc
    // qu'un bloc posé devant la face ferait traverser.
    let jusqu_a = 1.0 - 0.05 / longueur;
    (0..n).any(|i| {
        let t = i as f32 / n as f32;
        if t >= jusqu_a {
            return false;
        }
        let q = [0, 1, 2].map(|k| (o[k] + d[k] * t).floor() as i32);
        solide(q) && cam.coupe.is_none_or(|c| c.laisse_voir(q))
    })
}

/// **La note se pose sur la face visée, et sa flèche retombe sous la
/// souris** : le rayon du centre de l'image touche le mur au milieu de la
/// face ouest de (20, 70, 0) — la pointe même de la note. La jonction
/// entière : visée, pose, relevé, caméra.
#[test]
fn la_note_se_pose_sur_la_face_visee_et_retombe_sous_la_souris() {
    let mut e = devant_le_mur();
    relever(&mut e, Some([0.0, 0.0]));
    assert_eq!(e.vise.case, Some(bp(20, 70, 0)), "témoin : le mur visé");
    e.texte_de_note = "  Porte du donjon ".into();
    e.poser_note();
    let n = &e.notes.liste()[0];
    assert_eq!((n.case, n.face), (bp(20, 70, 0), Direction::MoinsX));
    assert_eq!(n.texte, "Porte du donjon");
    assert_eq!(n.decalage, DECALAGE_PAR_DEFAUT);
    assert_eq!(
        e.note_choisie,
        Some(0),
        "la fiche montre ce qu'on vient de poser"
    );
    assert_eq!(e.saisie_de_note, "Porte du donjon");
    assert!(
        e.message.contains("ouest") && e.message.contains("Porte du donjon"),
        "{}",
        e.message
    );
    assert!(e.notes_a_garder().is_some());
    assert!(e.notes_a_garder().is_none(), "écrit : plus rien en attente");

    relever(&mut e, Some([0.0, 0.0]));
    assert_eq!(e.reperes_de_notes.len(), 1);
    let r = &e.reperes_de_notes[0];
    assert!(
        r.ndc[0].abs() < 1e-5 && r.ndc[1].abs() < 1e-5,
        "sous la souris : {:?}",
        r.ndc
    );
    assert_eq!(
        (r.note, r.decalage, r.texte.as_str(), r.choisie),
        (0, DECALAGE_PAR_DEFAUT, "Porte du donjon", true)
    );

    // Ailleurs sur le mur : la face de la case visée, quelle qu'elle soit.
    relever(&mut e, Some([0.4, -0.3]));
    let (c, p) = (e.vise.case.unwrap(), e.vise.pose.unwrap());
    e.texte_de_note = "Fenêtre".into();
    e.poser_note();
    let n = &e.notes.liste()[1];
    assert_eq!((n.case, voisine(n.case, n.face)), (c, p));
}

/// **Sans texte, sans visée, rien ne se pose** — et le message dit pourquoi.
/// Sur le plan de référence, une note se pose : c'est un sol où l'on bâtit.
#[test]
fn une_note_ne_se_pose_pas_sur_rien() {
    let mut e = devant_le_mur();
    relever(&mut e, Some([0.0, 0.0]));
    e.texte_de_note = "   ".into();
    e.poser_note();
    assert!(e.notes.is_empty());
    assert!(e.message.contains("texte"), "{}", e.message);
    assert!(e.notes_a_garder().is_none());

    e.texte_de_note = "Porte".into();
    e.vise = SousLeCurseur::default();
    e.poser_note();
    assert!(e.notes.is_empty());
    assert!(e.message.contains("rien sous le curseur"), "{}", e.message);

    // Une case d'avant qui n'est pas voisine : pas de face, pas de note.
    e.vise.case = Some(bp(0, 0, 0));
    e.vise.pose = Some(bp(1, 1, 0));
    e.poser_note();
    assert!(e.notes.is_empty());

    // Le plan de référence, à y = 64 : la note se pose sur sa face haute.
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.plan = PlanDeReference { actif: true, y: 64 };
    e.vue = Vue::nouvelle([0.5, 80.0, 0.5], 0.0, -std::f32::consts::FRAC_PI_4);
    e.agir(Action::Outil(Outil::Note));
    let c = e.camera(&modele());
    e.relever_vise(&c, ASPECT, Some([0.0, 0.0]), 256.0, &|_: [i32; 3]| false);
    assert!(e.vise.sur_le_plan, "témoin : sur le plan");
    e.texte_de_note = "Cour".into();
    e.poser_note();
    assert_eq!(e.notes.len(), 1);
    assert_eq!(e.notes.liste()[0].face, Direction::PlusY);
    assert_eq!(e.notes.liste()[0].pointe()[1], 64.0, "sur le plan lui-même");
}

/// **Le clic droit retire les notes de la case visée**, toutes faces, et
/// rien d'autre.
#[test]
fn le_clic_droit_retire_les_notes_de_la_case_visee() {
    let mut e = devant_le_mur();
    for (c, f, t) in [
        (bp(20, 70, 0), Direction::MoinsX, "a"),
        (bp(20, 70, 0), Direction::PlusY, "b"),
        (bp(20, 71, 0), Direction::MoinsX, "c"),
    ] {
        e.notes.ajouter(c, f, [0, 0], t).unwrap();
    }
    e.choisir_note(2);
    relever(&mut e, Some([0.0, 0.0]));
    e.retirer_notes_visees();
    assert_eq!(e.notes.len(), 1);
    assert_eq!(e.notes.liste()[0].texte, "c");
    assert_eq!(e.note_choisie, None, "les rangs ont glissé");
    assert_eq!(e.message, "2 notes retirées");
    assert!(e.notes_a_garder().is_some());
    e.retirer_notes_visees();
    assert_eq!(e.message, "aucune note sur cette case");
    assert!(e.notes_a_garder().is_none(), "rien n'a changé");
    e.vise = SousLeCurseur::default();
    e.retirer_notes_visees();
    assert_eq!(e.notes.len(), 1);
}

/// **Choisir une note** met l'outil Note en main — en Conception — et sa
/// fiche montre son texte ; changer ce texte le vérifie, le refus reprend
/// l'ancien, et un texte inchangé n'écrit rien.
#[test]
fn choisir_puis_changer_le_texte_d_une_note() {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.notes
        .ajouter(bp(1, 1, 1), Direction::PlusY, [0, 0], "Porte")
        .unwrap();
    assert_eq!(e.mode, Mode::Edition, "témoin");
    e.choisir_note(3);
    assert_eq!(e.note_choisie, None, "une note qui n'existe pas");
    e.choisir_note(0);
    assert_eq!((e.mode, e.outil), (Mode::Conception, Outil::Note));
    // La Note reste l'outil de la Conception quand on repasse en Édition :
    // un clic sur une étiquette doit quand même y ramener, sinon la fiche
    // qui montre son texte reste cachée et le clic semble ne rien faire.
    e.choisir_mode(Mode::Edition);
    assert_eq!((e.mode, e.outil), (Mode::Edition, Outil::Note), "témoin");
    e.choisir_note(0);
    assert_eq!(e.mode, Mode::Conception, "l'Édition ne montre pas la fiche");
    assert_eq!(
        (e.note_choisie, e.saisie_de_note.as_str()),
        (Some(0), "Porte")
    );

    e.saisie_de_note = "  Porte  ".into();
    e.valider_saisie_de_note();
    assert!(e.notes_a_garder().is_none(), "inchangé : rien à écrire");

    e.saisie_de_note = " Porte nord ".into();
    e.valider_saisie_de_note();
    assert_eq!(e.notes.liste()[0].texte, "Porte nord");
    assert_eq!(e.saisie_de_note, "Porte nord");
    assert!(e.notes_a_garder().is_some());

    e.saisie_de_note = "\t".into();
    e.valider_saisie_de_note();
    assert_eq!(e.notes.liste()[0].texte, "Porte nord");
    assert_eq!(e.saisie_de_note, "Porte nord", "le refus reprend l'ancien");
    assert!(e.message.starts_with("note : "), "{}", e.message);
    assert!(e.notes_a_garder().is_none());
}

/// **Retirer une note garde le choix sur la MÊME note** : les rangs qui
/// suivent glissent d'un cran ; la choisie retirée n'est plus choisie.
#[test]
fn retirer_une_note_garde_le_choix_sur_la_meme_note() {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    for k in 0..6 {
        e.notes
            .ajouter(bp(k, 0, 0), Direction::PlusY, [0, 0], &format!("n{k}"))
            .unwrap();
    }
    e.choisir_note(3);
    e.retirer_note(1);
    assert_eq!(e.note_choisie, Some(2));
    assert_eq!(e.notes.liste()[2].texte, "n3", "toujours la même note");
    e.retirer_note(4);
    assert_eq!(
        e.note_choisie,
        Some(2),
        "une note après elle ne la déplace pas"
    );
    e.retirer_note(2);
    assert_eq!(e.note_choisie, None);
    assert_eq!(e.message, "note retirée : « n3 »");
    let avant = e.notes.clone();
    e.notes_a_garder();
    e.retirer_note(9);
    assert_eq!(e.notes, avant);
    assert!(e.notes_a_garder().is_none());
}

/// **Glisser une étiquette** la borne, et n'écrit que si elle a bougé.
#[test]
fn glisser_une_etiquette() {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.notes
        .ajouter(bp(0, 0, 0), Direction::PlusY, [0, 0], "a")
        .unwrap();
    e.glisser_note(0, [12.4, -7.6]);
    assert_eq!(e.notes.liste()[0].decalage, [12, -8]);
    assert!(e.notes_a_garder().is_some());
    e.glisser_note(0, [12.0, -8.0]);
    assert!(e.notes_a_garder().is_none(), "pas bougé");
    e.glisser_note(0, [f32::INFINITY, f32::NAN]);
    assert_eq!(e.notes.liste()[0].decalage, [DECALAGE_MAX, 0]);
    e.glisser_note(7, [1.0, 1.0]);
}

/// **Rouvrir un monde reprend ses notes** ; sans fichier, aucune ;
/// illisible ou inaccessible, aucune non plus, et on le DIT à la suite de
/// ce que l'ouverture vient de dire.
#[test]
fn rouvrir_un_monde_reprend_ses_notes() {
    let n = notes_variees();
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.notes
        .ajouter(bp(0, 0, 0), Direction::PlusY, [0, 0], "d'avant")
        .unwrap();
    e.choisir_note(0);
    // Un geste qui attend d'être écrit — la coque l'écrit d'abord, mais
    // l'état ne doit pas compter sur elle : ce qu'on vient de lire est ce que
    // porte le disque, et le récrire aussitôt n'aurait aucun sens.
    e.glisser_note(0, [12.0, 0.0]);
    assert!(e.notes_a_ecrire, "témoin : le glisser attend d'être écrit");
    e.reprendre_notes(Lecture::Lues(n.clone()));
    assert_eq!(e.notes, n);
    assert_eq!(e.note_choisie, None);
    assert!(e.saisie_de_note.is_empty());
    assert!(e.notes_a_garder().is_none(), "rien de neuf à écrire");

    e.reprendre_notes(Lecture::Absent);
    assert!(e.notes.is_empty());

    e.notes = n.clone();
    e.message = "monde ouvert : Essai".into();
    e.reprendre_notes(Lecture::Illisible("/donnees/notes/m.txt.illisible".into()));
    assert!(e.notes.is_empty());
    assert!(
        e.message.starts_with("monde ouvert : Essai · "),
        "{}",
        e.message
    );
    assert!(e.message.contains("m.txt.illisible"), "{}", e.message);

    e.notes = n;
    e.message.clear();
    e.glisser_note(0, [-12.0, 0.0]);
    assert!(e.notes_a_ecrire, "témoin");
    e.reprendre_notes(Lecture::Inaccessible("accès refusé".into()));
    assert!(e.notes.is_empty());
    assert!(
        e.notes_a_garder().is_none(),
        "rien ne part par-dessus un fichier qu'on n'a pas pu lire"
    );
    assert!(e.message.contains("accès refusé"), "{}", e.message);
    assert!(e.message.contains("rien ne s'écrira"), "{}", e.message);
    assert!(!e.message.starts_with(" · "), "{}", e.message);
}

/// **Un autre monde repart sans notes** : celles de l'ancien sont écrites
/// avant (la coque), et aucune ne traîne — ni choisie, ni à l'écran.
#[test]
fn un_autre_monde_repart_sans_notes() {
    let mut e = devant_le_mur();
    relever(&mut e, Some([0.0, 0.0]));
    e.texte_de_note = "Porte".into();
    e.poser_note();
    relever(&mut e, Some([0.0, 0.0]));
    assert_eq!(e.reperes_de_notes.len(), 1, "témoin");
    e.recadrer([100.0; 3], [200.0; 3], 1.5);
    assert!(e.notes.is_empty());
    assert_eq!(e.note_choisie, None);
    assert!(e.saisie_de_note.is_empty());
    assert!(e.reperes_de_notes.is_empty());
    assert!(e.notes_a_garder().is_none(), "ce ne sont pas SES notes");
    assert_eq!(
        e.texte_de_note, "Porte",
        "un choix de l'utilisateur, pas du monde"
    );
}

// ── le relevé ───────────────────────────────────────────────────────────────

/// **Chaque note se relève où la caméra met sa pointe** — croisé à
/// `Camera::projeter`, pas à des chiffres. Derrière l'œil ou hors de
/// l'image, rien : une étiquette collée au bord désignerait ce qu'on ne voit
/// pas. Cachées, aucune.
#[test]
fn les_notes_se_relevent_ou_la_camera_met_leur_pointe() {
    let mut e = devant_le_mur();
    let cases = [
        (bp(20, 70, 0), Direction::MoinsX),   // en face
        (bp(20, 75, -6), Direction::MoinsX),  // en haut à gauche
        (bp(10, 66, 3), Direction::PlusY),    // plus près, en bas
        (bp(-20, 70, 0), Direction::PlusX),   // derrière l'œil
        (bp(20, 70, 200), Direction::MoinsX), // loin sur le côté, hors image
        (bp(2, 70, 0), Direction::MoinsX),    // tout près, en face
        (bp(20, 70, 0), Direction::PlusX),    // le dos du mur : cachée
        (bp(30, 70, 2), Direction::MoinsX),   // derrière le mur : cachée
        (bp(20, 72, 0), Direction::PlusY),    // sous le bloc d'au-dessus : cachée
    ];
    for (k, (c, f)) in cases.into_iter().enumerate() {
        e.notes
            .ajouter(c, f, [k as i32, -(k as i32)], &format!("n{k}"))
            .unwrap();
    }
    e.choisir_note(2);
    relever(&mut e, None);
    let cam = e.camera(&modele());
    let attendus: Vec<RepereDeNote> = e
        .notes
        .liste()
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let ndc = cam.projeter(n.pointe(), ASPECT)?;
            (ndc[0].abs() <= 1.0 && ndc[1].abs() <= 1.0).then(|| RepereDeNote {
                note: i,
                ndc,
                decalage: n.decalage,
                texte: n.texte.clone(),
                choisie: i == 2,
                cachee: cachee_au_temoin(&cam, n.pointe(), &mur),
            })
        })
        .collect();
    assert_eq!(
        attendus.iter().map(|r| r.note).collect::<Vec<_>>(),
        [0, 1, 2, 5, 6, 7, 8],
        "témoin : derrière l'œil et hors de l'image, pas de repère"
    );
    assert_eq!(
        attendus
            .iter()
            .filter(|r| r.cachee)
            .map(|r| r.note)
            .collect::<Vec<_>>(),
        [6, 7, 8],
        "témoin : le mur cache ce qui est derrière lui, et rien d'autre"
    );
    assert_eq!(e.reperes_de_notes, attendus);

    e.montrer_notes = false;
    relever(&mut e, None);
    assert!(e.reperes_de_notes.is_empty(), "cachées");
}

/// **La coupe ôte les notes qu'elle ôte** — la règle des shaders
/// (`Coupe::ote`) sur la POINTE, pas `laisse_voir` sur la case : la face
/// haute d'un bloc que la coupe tranche est ôtée avec lui, même si le bas du
/// bloc reste à l'écran.
#[test]
fn la_coupe_ote_les_notes_qu_elle_ote() {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 70.5, 0.5], 0.0, 0.0);
    e.plan = PlanDeReference { actif: true, y: 68 };
    e.coupe_3d = true;
    let h = e.hauteur_de_coupe().unwrap();
    // La case qui contient la coupe : tranchée, son bas reste visible.
    let tranchee = h.floor() as i32;
    assert!(h > tranchee as f32, "témoin : la coupe passe DANS la case");
    for y in tranchee - 3..=tranchee + 3 {
        for f in [Direction::PlusY, Direction::MoinsX] {
            e.notes
                .ajouter(bp(20, y, 0), f, [0, 0], &format!("{y} {}", f.nom()))
                .unwrap();
        }
    }
    relever(&mut e, None);
    let cam = e.camera(&modele());
    let coupe = cam.coupe.expect("témoin : la vue est coupée");
    let vus: Vec<usize> = e.reperes_de_notes.iter().map(|r| r.note).collect();
    let attendus: Vec<usize> = e
        .notes
        .liste()
        .iter()
        .enumerate()
        .filter(|(_, n)| !coupe.ote(n.pointe()))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(vus, attendus);
    let haute_tranchee = e
        .notes
        .liste()
        .iter()
        .position(|n| n.case.y == tranchee && n.face == Direction::PlusY)
        .unwrap();
    assert!(
        coupe.laisse_voir([20, tranchee, 0]),
        "témoin : le bloc se voit"
    );
    assert!(!vus.contains(&haute_tranchee), "sa face haute, non");
    assert!(
        vus.len() > 2 && vus.len() < e.notes.len(),
        "témoin : des deux côtés"
    );
    // Ce qui reste : la face ouest se voit, la face haute d'un bloc sous un
    // bloc que la coupe laisse est cachée par lui — tranché compris.
    for r in &e.reperes_de_notes {
        let n = &e.notes.liste()[r.note];
        assert_eq!(
            r.cachee,
            cachee_au_temoin(&cam, n.pointe(), &mur),
            "{}",
            n.texte
        );
        assert_eq!(r.cachee, n.face == Direction::PlusY, "témoin : {}", n.texte);
    }
}

/// **Une note derrière quelque chose est CACHÉE, et la coupe la découvre** —
/// un bloc posé sur la ligne de l'œil à la pointe la cache ; ôté par la
/// coupe, il ne cache plus rien ; tranché, son bas se voit et cache encore.
/// Au-delà de la portée de la visée, on ne l'affirme pas.
#[test]
fn une_note_derriere_un_bloc_est_cachee_et_la_coupe_la_decouvre() {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 70.5, 0.5], 0.0, 0.0);
    // Sur le sol, loin devant : la ligne de l'œil descend de 70,5 à 64, et
    // traverse (2, 70, 0) — au-dessus d'une coupe à 69,5 — puis (9, 69, 0),
    // la case que cette coupe tranche.
    e.notes
        .ajouter(bp(40, 63, 0), Direction::PlusY, [0, 0], "sol")
        .unwrap();
    // Dans l'axe de l'œil, à 299,5 blocs : plus loin que la visée.
    e.notes
        .ajouter(bp(300, 70, 0), Direction::MoinsX, [0, 0], "loin")
        .unwrap();
    let haut = |q: [i32; 3]| q == [2, 70, 0];
    let tranche = |q: [i32; 3]| q == [9, 69, 0];
    let cachees = |e: &Etat| {
        e.reperes_de_notes
            .iter()
            .map(|r| (r.note, r.cachee))
            .collect::<Vec<_>>()
    };

    relever_dans(&mut e, None, &|_| false);
    assert_eq!(cachees(&e), [(0, false), (1, false)], "rien devant");
    relever_dans(&mut e, None, &haut);
    assert_eq!(
        cachees(&e),
        [(0, true), (1, false)],
        "la visée ne voit pas à 299 blocs"
    );
    let cam = e.camera(&modele());
    assert!(
        cachee_au_temoin(&cam, e.notes.liste()[0].pointe(), &haut),
        "témoin"
    );
    relever_dans(&mut e, None, &tranche);
    assert_eq!(cachees(&e), [(0, true), (1, false)]);

    e.plan = PlanDeReference { actif: true, y: 68 };
    e.coupe_3d = true;
    assert_eq!(
        e.hauteur_de_coupe(),
        Some(69.5),
        "témoin : la coupe passe dans (9, 69, 0)"
    );
    relever_dans(&mut e, None, &haut);
    assert_eq!(
        cachees(&e),
        [(0, false)],
        "ôté par la coupe, il ne cache plus ; « loin » est ôté"
    );
    relever_dans(&mut e, None, &tranche);
    assert_eq!(cachees(&e), [(0, true)], "tranché, son bas se voit");
    let cam = e.camera(&modele());
    let n = &e.notes.liste()[0];
    assert!(cachee_au_temoin(&cam, n.pointe(), &tranche));
    assert!(!cachee_au_temoin(&cam, n.pointe(), &haut));
}

/// **En plan, un toit cache ce qui est dessous, sur toute la profondeur que
/// le plan montre** — sans niveau, l'œil du plan est au-dessus de tout ce
/// que le jeu laisse bâtir, et ses rayons descendent : une note à plus de
/// 256 blocs sous lui se juge quand même, la portée est celle du plan. Un
/// niveau coupe le toit, et la découvre ; une table sous la coupe la cache
/// encore.
#[test]
fn en_plan_un_toit_cache_les_notes_et_le_niveau_les_decouvre() {
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.notes
        .ajouter(bp(40, 60, 0), Direction::PlusY, [0, 0], "sol")
        .unwrap();
    e.basculer_plan();
    let p = e.en_plan.as_mut().expect("témoin : en plan");
    p.centre = [40.5, 0.5];
    p.demi = 32.0;
    let toit = |q: [i32; 3]| q == [40, 100, 0];
    let table = |q: [i32; 3]| q == [40, 66, 0];
    let cachees = |e: &Etat| {
        e.reperes_de_notes
            .iter()
            .map(|r| r.cachee)
            .collect::<Vec<_>>()
    };

    relever_dans(&mut e, None, &toit);
    let cam = e.camera(&modele());
    assert!(
        cam.ortho.is_some() && cam.coupe.is_none(),
        "témoin : un plan sans niveau"
    );
    assert!(
        cam.oeil[1] - 61.0 > PORTEE,
        "témoin : la pointe est plus loin que la visée ne porte en vol"
    );
    assert_eq!(cachees(&e), [true], "le toit cache la note");
    relever_dans(&mut e, None, &|_| false);
    assert_eq!(cachees(&e), [false], "sans toit, rien");

    e.plan = PlanDeReference { actif: true, y: 68 };
    relever_dans(&mut e, None, &toit);
    assert!(
        e.camera(&modele()).coupe.is_some(),
        "témoin : le niveau coupe le plan"
    );
    assert_eq!(cachees(&e), [false], "le niveau ôte le toit");
    relever_dans(&mut e, None, &table);
    assert_eq!(cachees(&e), [true], "la table, sous la coupe, cache encore");
}

/// **Le relevé ne lit que les cases entre l'œil et chaque pointe** — une
/// note hors de l'image ne coûte rien, une note cachée s'arrête au premier
/// bloc, et cacher les notes coupe tout. La visée lit le monde à chaque
/// image : ce que les notes y ajoutent se COMPTE.
#[test]
fn le_releve_des_notes_ne_lit_que_leur_ligne_de_vue() {
    use std::cell::Cell;
    let mut e = Etat::cadre([0.0; 3], [8.0; 3], 1.0);
    e.vue = Vue::nouvelle([0.5, 70.5, 0.5], 0.0, 0.0);
    let lectures = Cell::new(0usize);
    let compter = |q: [i32; 3]| {
        lectures.set(lectures.get() + 1);
        mur(q)
    };
    // Derrière l'œil et hors de l'image : rien à lire.
    e.notes
        .ajouter(bp(-20, 70, 0), Direction::PlusX, [0, 0], "dos")
        .unwrap();
    e.notes
        .ajouter(bp(20, 70, 200), Direction::MoinsX, [0, 0], "côté")
        .unwrap();
    relever_dans(&mut e, None, &compter);
    assert!(e.reperes_de_notes.is_empty(), "témoin");
    assert_eq!(lectures.get(), 0, "ni la visée, sans souris, ni les notes");

    // En face, à vingt blocs : une rangée de vingt cases, la sienne exclue.
    e.notes
        .ajouter(bp(20, 70, 0), Direction::MoinsX, [0, 0], "face")
        .unwrap();
    relever_dans(&mut e, None, &compter);
    assert!(
        lectures.get() <= 21,
        "{} lectures pour 20 cases",
        lectures.get()
    );
    // Derrière le mur, à cent blocs : la marche s'arrête AU mur.
    lectures.set(0);
    e.notes.retirer(2);
    e.notes
        .ajouter(bp(100, 70, 0), Direction::MoinsX, [0, 0], "derrière")
        .unwrap();
    relever_dans(&mut e, None, &compter);
    assert_eq!(
        e.reperes_de_notes
            .iter()
            .map(|r| r.cachee)
            .collect::<Vec<_>>(),
        [true]
    );
    assert!(
        lectures.get() <= 21,
        "{} lectures : au-delà du mur",
        lectures.get()
    );

    lectures.set(0);
    e.montrer_notes = false;
    relever_dans(&mut e, None, &compter);
    assert_eq!(lectures.get(), 0, "cachées, elles ne coûtent rien");
}
