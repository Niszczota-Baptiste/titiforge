//! **Le mélange pondéré, réglé à la souris** : ajouter, la molette, les
//! parts, et « Assortir » — le bloc le plus proche, en OKLab, de la couleur
//! moyenne du mélange. Sur une table de couleurs écrite à la main, où la
//! bonne réponse se calcule sans le code qu'on teste.

use tf_app::melange::{ajouter, ajuster, assortir, parts, POIDS_MAX};
use tf_assets::couleur::{oklab, table_lineaire, CouleurDeBloc, Couleurs};

fn bloc(nom: &str, rgb: [u8; 3], cube: bool, opaque: bool) -> CouleurDeBloc {
    let l = rgb.map(|c| table_lineaire()[c as usize]);
    CouleurDeBloc {
        nom: format!("minecraft:{nom}"),
        lineaire: l,
        oklab: oklab(l),
        cube,
        opaque,
        une_texture: true,
    }
}

fn table() -> Couleurs {
    Couleurs::depuis(vec![
        bloc("rouge", [255, 0, 0], true, true),
        bloc("rose", [255, 110, 110], true, true),
        bloc("bleu", [0, 0, 255], true, true),
        bloc("gris", [128, 128, 128], true, true),
        bloc("magenta", [225, 0, 140], true, true),
        bloc("violet", [110, 0, 230], true, true),
        // Plus proches du rouge que le rose, mais à écarter : une vitre
        // qu'on voit au travers, une dalle qui ne remplit pas sa case.
        bloc("vitre_rouge", [250, 5, 5], true, false),
        bloc("dalle_rouge", [252, 3, 3], false, true),
    ])
}

fn m(entrees: &[(u32, &str)]) -> Vec<(u32, String)> {
    entrees.iter().map(|&(p, b)| (p, b.to_string())).collect()
}

/// **Un bloc ne figure qu'une fois** : l'ajouter de nouveau l'alourdit d'un,
/// jusqu'au plafond ; un texte vide n'ajoute rien.
#[test]
fn ajouter_compte_un_bloc_une_fois() {
    let mut e = Vec::new();
    assert!(ajouter(&mut e, "minecraft:stone"));
    assert!(ajouter(&mut e, " minecraft:stone "));
    assert!(ajouter(&mut e, "minecraft:dirt"));
    assert_eq!(e, m(&[(2, "minecraft:stone"), (1, "minecraft:dirt")]));
    assert!(!ajouter(&mut e, "   "));
    assert_eq!(e.len(), 2);
    let mut plein = m(&[(POIDS_MAX, "minecraft:stone")]);
    ajouter(&mut plein, "minecraft:stone");
    assert_eq!(plein[0].0, POIDS_MAX, "le plafond tient");
}

/// **La molette reste entre UN et le plafond** — un bloc à zéro ne pose
/// rien mais resterait affiché ; on le retire d'un clic.
#[test]
fn la_molette_reste_entre_un_et_le_plafond() {
    let mut e = m(&[(3, "minecraft:stone"), (4, "minecraft:dirt")]);
    assert!(ajuster(&mut e, 0, 10));
    assert_eq!(e[0].0, 13);
    assert!(ajuster(&mut e, 1, -5));
    assert_eq!(e[1].0, 1, "jamais moins d'un");
    assert!(!ajuster(&mut e, 1, -1), "déjà à un : rien ne change");
    assert!(ajuster(&mut e, 0, 5000));
    assert_eq!(e[0].0, POIDS_MAX);
    assert!(!ajuster(&mut e, 0, 1), "déjà au plafond");
    assert!(!ajuster(&mut e, 7, 1), "une entrée qui n'existe pas");
    assert_eq!(e.len(), 2);
}

/// **Les parts font le tout**, et rien ne pèse quand tout est vide.
#[test]
fn les_parts_font_le_tout() {
    let p = parts(&m(&[(3, "a"), (1, "b")]));
    assert_eq!(p, vec![0.75, 0.25]);
    assert!(parts(&[]).is_empty());
    assert_eq!(parts(&m(&[(0, "a"), (0, "b")])), vec![0.0, 0.0]);
}

/// **« Assortir » propose la couleur la plus proche de la moyenne** — parmi
/// les cubes opaques que le mélange n'a pas : ni la vitre, ni la dalle,
/// pourtant plus proches du rouge que le rose.
#[test]
fn assortir_propose_la_couleur_la_plus_proche() {
    let t = table();
    assert_eq!(
        assortir(&m(&[(1, "minecraft:rouge")]), &t).as_deref(),
        Some("minecraft:rose")
    );
    // Un nom court est le même bloc : il ne se propose pas lui-même.
    assert_eq!(
        assortir(&m(&[(1, "rouge")]), &t).as_deref(),
        Some("minecraft:rose")
    );
    // La moyenne est PONDÉRÉE, et mêlée en linéaire : trois rouges et un
    // bleu font un magenta, un rouge et trois bleus un violet — sans les
    // poids, les deux mélanges donneraient la même couleur.
    assert_eq!(
        assortir(&m(&[(3, "minecraft:rouge"), (1, "minecraft:bleu")]), &t).as_deref(),
        Some("minecraft:magenta")
    );
    assert_eq!(
        assortir(&m(&[(1, "minecraft:rouge"), (3, "minecraft:bleu")]), &t).as_deref(),
        Some("minecraft:violet")
    );
}

/// **Proposer, c'est ajouter** : le même mélange propose toujours le même
/// bloc, et une fois ajouté, le suivant est un autre.
#[test]
fn assortir_ne_se_repete_pas() {
    let t = table();
    let mut e = m(&[(1, "minecraft:gris")]);
    let mut vus = Vec::new();
    for _ in 0..5 {
        let b = assortir(&e, &t).expect("il reste des blocs");
        assert_eq!(assortir(&e, &t), Some(b.clone()), "déterministe");
        assert!(!vus.contains(&b), "{b} deux fois");
        ajouter(&mut e, &b);
        vus.push(b);
    }
    // Six cubes opaques en tout : le dernier proposé, plus rien.
    assert_eq!(assortir(&e, &t), None);
}

/// **Rien à assortir** sans une couleur connue dans le mélange.
#[test]
fn rien_a_assortir_sans_couleur_connue() {
    let t = table();
    assert_eq!(assortir(&[], &t), None);
    assert_eq!(assortir(&m(&[(1, "minefield:inconnu")]), &t), None);
    assert_eq!(
        assortir(&m(&[(1, "minecraft:rouge")]), &Couleurs::default()),
        None
    );
}
