//! **La nomenclature compte des OBJETS, pas des cases.** Une porte occupe
//! deux cases et demande une porte ; une dalle double en occupe une et en
//! demande deux ; une torche murale est une torche. Chaque test ici dit ce
//! qu'une règle VEUT DIRE, et le vérifie sur ce qui la distingue de sa
//! voisine — la clôture qui porte des faces sans en payer, le mur qui n'est
//! pas un support mural.

use tf_ops::catalogue::AIRS;
use tf_ops::nomenclature::{
    demande, en_texte, nomenclature, ranger, taille_de_pile, Demande, Ligne, Nomenclature,
    Rangement, SansObjet, CASES_PAR_BOITE,
};

fn objets(cle: &str) -> Vec<(String, u32)> {
    match demande(cle) {
        Demande::Objets(v) => v,
        autre => panic!("{cle} : {autre:?}"),
    }
}

fn un(objet: &str, n: u32) -> Vec<(String, u32)> {
    vec![(objet.to_string(), n)]
}

/// La nomenclature de quelques états, tous d'une case.
fn liste(cles: &[&str]) -> Nomenclature {
    nomenclature(cles.iter().map(|c| (*c, 1)))
}

fn total_de(n: &Nomenclature, objet: &str) -> u64 {
    n.lignes
        .iter()
        .filter(|l| l.objet == objet)
        .map(|l| l.quantite)
        .sum()
}

// ── ce qu'une case demande ──────────────────────────────────────────────────

/// **Un objet sur deux cases se compte UNE fois** : la porte par le bas, la
/// grande plante par le bas, le lit par le pied — dans tout espace de noms,
/// parce que c'est la propriété qui le dit, pas le nom.
#[test]
fn un_objet_sur_deux_cases_se_compte_une_fois() {
    for (bas, haut) in [
        (
            "minecraft:oak_door|facing=north,half=lower,hinge=left,open=false,powered=false",
            "minecraft:oak_door|facing=north,half=upper,hinge=left,open=false,powered=false",
        ),
        (
            "minecraft:sunflower|half=lower",
            "minecraft:sunflower|half=upper",
        ),
        (
            "minefield:copper_door|facing=east,half=lower",
            "minefield:copper_door|facing=east,half=upper",
        ),
        (
            "minecraft:red_bed|facing=south,occupied=false,part=foot",
            "minecraft:red_bed|facing=south,occupied=false,part=head",
        ),
    ] {
        assert_eq!(demande(haut), Demande::Rien, "{haut}");
        let n = liste(&[bas, haut]);
        assert_eq!(n.total(), 1, "{bas} : {n:?}");
    }
    // Une moitié BASSE d'escalier ou de trappe n'a rien d'une porte : sa
    // propriété `half` vaut `bottom`/`top`, et chacune est un objet.
    let n = liste(&[
        "minecraft:oak_stairs|facing=east,half=top,shape=straight",
        "minecraft:oak_trapdoor|facing=east,half=bottom,open=false",
    ]);
    assert_eq!(n.total(), 2);
}

/// **Une dalle double en demande deux**, une simple une — vanilla ou
/// `minefield:*`. Un coffre a aussi un `type` (`left`, `right`) : chaque
/// moitié d'un grand coffre est un coffre.
#[test]
fn une_dalle_double_en_demande_deux() {
    assert_eq!(
        objets("minecraft:stone_slab|type=double,waterlogged=false"),
        un("minecraft:stone_slab", 2)
    );
    assert_eq!(
        objets("minecraft:stone_slab|type=bottom,waterlogged=false"),
        un("minecraft:stone_slab", 1)
    );
    assert_eq!(
        objets("minefield:steel_slab|type=double"),
        un("minefield:steel_slab", 2)
    );
    assert_eq!(
        objets("minecraft:chest|facing=north,type=left,waterlogged=false"),
        un("minecraft:chest", 1)
    );
}

/// **Un `minefield:*` est son propre objet**, quoi que son nom évoque : un
/// nom qui serait une culture, un support mural, un pot fleuri ou un fluide
/// en vanilla reste lui-même. C'est l'invariant n° 3 : son namespace,
/// jamais.
#[test]
fn un_bloc_minefield_est_son_propre_objet() {
    for nom in [
        "minefield:wheat",
        "minefield:oak_wall_sign",
        "minefield:wall_torch",
        "minefield:potted_rose",
        "minefield:water",
        "minefield:fire",
        "minefield:piston_head",
        "minefield:red_candle_cake",
        "minefield:copper_cauldron",
        "minefield:air",
    ] {
        assert_eq!(objets(nom), un(nom, 1), "{nom}");
    }
    // Ses propriétés n'y changent rien non plus, sauf celles qui disent
    // combien de cases font l'objet.
    assert_eq!(
        objets("minefield:glow_lichen|north=true,up=true"),
        un("minefield:glow_lichen", 1)
    );
    assert_eq!(
        objets("minefield:sea_pickle|pickles=3"),
        un("minefield:sea_pickle", 1)
    );
}

/// **Un support mural est l'objet qui se pose au sol** : la même torche,
/// le même panneau, la même tête — c'est l'objet qu'on tient qui choisit
/// la forme au moment de la poser. Un MUR, lui, n'est pas un support.
#[test]
fn un_support_mural_est_l_objet_pose_au_sol() {
    for (mural, sol) in [
        ("minecraft:wall_torch|facing=north", "minecraft:torch"),
        (
            "minecraft:soul_wall_torch|facing=east",
            "minecraft:soul_torch",
        ),
        (
            "minecraft:redstone_wall_torch|facing=west,lit=true",
            "minecraft:redstone_torch|lit=true",
        ),
        (
            "minecraft:oak_wall_sign|facing=south,waterlogged=false",
            "minecraft:oak_sign|rotation=0,waterlogged=false",
        ),
        (
            "minecraft:red_wall_banner|facing=north",
            "minecraft:red_banner|rotation=4",
        ),
        (
            "minecraft:skeleton_wall_skull|facing=east",
            "minecraft:skeleton_skull|rotation=0",
        ),
        (
            "minecraft:dragon_wall_head|facing=east",
            "minecraft:dragon_head|rotation=0",
        ),
        (
            "minecraft:dead_brain_coral_wall_fan|facing=north,waterlogged=true",
            "minecraft:dead_brain_coral_fan|waterlogged=true",
        ),
    ] {
        assert_eq!(demande(mural), demande(sol), "{mural}");
        assert!(!objets(sol)[0].0.contains("wall"), "{sol}");
    }
    assert_eq!(
        objets("minecraft:cobblestone_wall|east=low,north=none,south=none,up=true,waterlogged=false,west=tall"),
        un("minecraft:cobblestone_wall", 1)
    );
}

/// **Un pot fleuri demande le pot ET la plante** — la plante telle qu'on la
/// poserait seule. Deux plantes n'existent en objet que sous un autre nom
/// que celui qui suit `potted_` : l'azalée, fleurie ou non.
#[test]
fn un_pot_fleuri_demande_le_pot_et_la_plante() {
    for plante in [
        "poppy",
        "cactus",
        "bamboo",
        "oak_sapling",
        "crimson_roots",
        "dead_bush",
    ] {
        let pot = objets(&format!("minecraft:potted_{plante}"));
        let seule = objets(&format!("minecraft:{plante}"));
        assert_eq!(
            pot,
            [("minecraft:flower_pot".to_string(), 1), seule[0].clone()],
            "{plante}"
        );
    }
    assert_eq!(
        objets("minecraft:potted_azalea_bush")[1],
        ("minecraft:azalea".to_string(), 1)
    );
    assert_eq!(
        objets("minecraft:potted_flowering_azalea_bush")[1],
        ("minecraft:flowering_azalea".to_string(), 1)
    );
    // Le pot vide est un pot.
    assert_eq!(
        objets("minecraft:flower_pot"),
        un("minecraft:flower_pot", 1)
    );
}

/// **Ce qui pousse se plante par sa graine ou son fruit**, et le corps d'une
/// plante qui s'allonge est la même plante : un champ de blé demande des
/// graines, un pied de carotte une carotte, une tige de varech du varech.
/// Ce que le jeu ne dit que dans son code — une table, chaque entrée ici.
#[test]
fn ce_qui_pousse_se_plante_par_sa_graine() {
    for (bloc, objet) in [
        ("wheat|age=7", "wheat_seeds"),
        ("carrots|age=2", "carrot"),
        ("potatoes|age=0", "potato"),
        ("beetroots|age=3", "beetroot_seeds"),
        ("melon_stem|age=4", "melon_seeds"),
        ("attached_melon_stem|facing=east", "melon_seeds"),
        ("pumpkin_stem|age=1", "pumpkin_seeds"),
        ("attached_pumpkin_stem|facing=north", "pumpkin_seeds"),
        ("cocoa|age=2,facing=west", "cocoa_beans"),
        ("sweet_berry_bush|age=3", "sweet_berries"),
        ("cave_vines|age=0,berries=true", "glow_berries"),
        ("cave_vines_plant|berries=false", "glow_berries"),
        ("bamboo_sapling", "bamboo"),
        ("kelp_plant", "kelp"),
        ("twisting_vines_plant", "twisting_vines"),
        ("weeping_vines_plant", "weeping_vines"),
        ("big_dripleaf_stem|facing=north,waterlogged=false", "big_dripleaf"),
        ("tall_seagrass|half=lower", "seagrass"),
        ("redstone_wire|east=side,north=none,power=0,south=none,west=up", "redstone"),
        ("tripwire|attached=false,disarmed=false,east=true,north=false,powered=false,south=false,west=true", "string"),
        ("powder_snow", "powder_snow_bucket"),
        ("farmland|moisture=7", "dirt"),
        ("dirt_path", "dirt"),
    ] {
        assert_eq!(
            objets(&format!("minecraft:{bloc}")),
            un(&format!("minecraft:{objet}"), 1),
            "{bloc}"
        );
    }
    // La plante qui porte DÉJÀ son nom d'objet reste elle-même.
    for b in [
        "kelp|age=3",
        "sugar_cane|age=0",
        "nether_wart|age=2",
        "bamboo|age=0,leaves=none,stage=0",
    ] {
        let nom = b.split('|').next().unwrap();
        assert_eq!(
            objets(&format!("minecraft:{b}")),
            un(&format!("minecraft:{nom}"), 1)
        );
    }
}

/// **Une case peut porter plusieurs objets du même** : trois bougies, quatre
/// cornichons, deux œufs, cinq couches de neige — et chaque face couverte
/// d'un lichen ou d'une liane. Une CLÔTURE porte les mêmes propriétés de
/// faces pour dire à qui elle se relie : elle ne coûte qu'une clôture.
#[test]
fn une_case_peut_porter_plusieurs_objets() {
    for n in 1..=4u32 {
        assert_eq!(
            objets(&format!(
                "minecraft:candle|candles={n},lit=false,waterlogged=false"
            )),
            un("minecraft:candle", n)
        );
        assert_eq!(
            objets(&format!(
                "minecraft:red_candle|candles={n},lit=true,waterlogged=false"
            )),
            un("minecraft:red_candle", n)
        );
        assert_eq!(
            objets(&format!(
                "minecraft:sea_pickle|pickles={n},waterlogged=true"
            )),
            un("minecraft:sea_pickle", n)
        );
        assert_eq!(
            objets(&format!("minecraft:turtle_egg|eggs={n},hatch=0")),
            un("minecraft:turtle_egg", n)
        );
    }
    for n in 1..=8u32 {
        assert_eq!(
            objets(&format!("minecraft:snow|layers={n}")),
            un("minecraft:snow", n)
        );
    }
    // Un compte forgé à zéro — le jeu n'en écrit pas — reste UN objet : le
    // bloc est là, et une ligne « 0 » ne dirait rien de ce qu'il faut réunir.
    assert_eq!(
        objets("minecraft:candle|candles=0,lit=false,waterlogged=false"),
        un("minecraft:candle", 1)
    );
    assert_eq!(
        objets("minecraft:glow_lichen|down=true,east=false,north=true,south=false,up=true,waterlogged=false,west=false"),
        un("minecraft:glow_lichen", 3)
    );
    assert_eq!(
        objets("minecraft:vine|east=true,north=false,south=false,up=false,west=true"),
        un("minecraft:vine", 2)
    );
    // Une liane écrite sans aucune face reste une liane.
    assert_eq!(objets("minecraft:vine"), un("minecraft:vine", 1));
    assert_eq!(
        objets("minecraft:oak_fence|east=true,north=true,south=true,waterlogged=false,west=true"),
        un("minecraft:oak_fence", 1)
    );
}

/// **Un fluide SOURCE se pose au seau ; ce qui coule vient de lui.** Une
/// colonne de bulles est de l'eau source que le bloc d'en dessous a changée.
#[test]
fn un_fluide_source_se_pose_au_seau() {
    assert_eq!(
        objets("minecraft:water|level=0"),
        un("minecraft:water_bucket", 1)
    );
    assert_eq!(objets("minecraft:water"), un("minecraft:water_bucket", 1));
    assert_eq!(
        objets("minecraft:lava|level=0"),
        un("minecraft:lava_bucket", 1)
    );
    for niveau in [1, 7, 8, 15] {
        assert_eq!(
            demande(&format!("minecraft:water|level={niveau}")),
            Demande::Rien
        );
        assert_eq!(
            demande(&format!("minecraft:lava|level={niveau}")),
            Demande::Rien
        );
    }
    assert_eq!(
        objets("minecraft:bubble_column|drag=true"),
        un("minecraft:water_bucket", 1)
    );
}

/// **Un chaudron plein est un chaudron**, un gâteau à bougie un gâteau ET
/// une bougie de sa couleur.
#[test]
fn chaudrons_et_gateaux_a_bougie() {
    for c in [
        "water_cauldron|level=3",
        "lava_cauldron",
        "powder_snow_cauldron|level=1",
        "cauldron",
    ] {
        assert_eq!(
            objets(&format!("minecraft:{c}")),
            un("minecraft:cauldron", 1),
            "{c}"
        );
    }
    assert_eq!(
        objets("minecraft:candle_cake|lit=false"),
        [
            ("minecraft:cake".to_string(), 1),
            ("minecraft:candle".to_string(), 1)
        ]
    );
    assert_eq!(
        objets("minecraft:light_blue_candle_cake|lit=true"),
        [
            ("minecraft:cake".to_string(), 1),
            ("minecraft:light_blue_candle".to_string(), 1)
        ]
    );
    assert_eq!(objets("minecraft:cake|bites=3"), un("minecraft:cake", 1));
}

/// **L'air, la tête d'un piston et un piston en mouvement ne demandent
/// rien** — les trois airs par la liste que « peindre » et la baguette
/// lisent, et le piston compte sa tête.
#[test]
fn ce_qu_un_autre_compte_ne_demande_rien() {
    for a in AIRS {
        assert_eq!(demande(a), Demande::Rien, "{a}");
    }
    assert_eq!(
        demande("minecraft:piston_head|facing=up,short=false,type=normal"),
        Demande::Rien
    );
    assert_eq!(
        demande("minecraft:moving_piston|facing=up,type=sticky"),
        Demande::Rien
    );
    let n = liste(&[
        "minecraft:piston|extended=true,facing=up",
        "minecraft:piston_head|facing=up,short=false,type=normal",
    ]);
    assert_eq!(
        n.lignes,
        [Ligne {
            objet: "minecraft:piston".into(),
            quantite: 1
        }]
    );
}

/// **Ce qu'aucun objet ne pose est NOMMÉ à part**, sous son nom sans
/// propriétés : deux âges du même feu font une ligne, et rien n'entre dans
/// la liste d'objets.
#[test]
fn ce_qu_aucun_objet_ne_pose_est_nomme_a_part() {
    for b in [
        "fire",
        "soul_fire",
        "nether_portal",
        "end_portal",
        "end_gateway",
        "frosted_ice",
    ] {
        assert_eq!(
            demande(&format!("minecraft:{b}")),
            Demande::SansObjet,
            "{b}"
        );
    }
    let n = nomenclature([
        (
            "minecraft:fire|age=0,east=false,north=false,south=false,up=false,west=false",
            3,
        ),
        (
            "minecraft:fire|age=15,east=false,north=false,south=false,up=false,west=false",
            2,
        ),
        ("minecraft:nether_portal|axis=x", 6),
        ("minecraft:obsidian", 10),
    ]);
    assert_eq!(
        n.sans_objet,
        [
            SansObjet {
                bloc: "minecraft:nether_portal".into(),
                cases: 6
            },
            SansObjet {
                bloc: "minecraft:fire".into(),
                cases: 5
            },
        ]
    );
    assert_eq!(
        n.lignes,
        [Ligne {
            objet: "minecraft:obsidian".into(),
            quantite: 10
        }]
    );
}

// ── la liste ────────────────────────────────────────────────────────────────

/// **Les états d'un même objet font une ligne**, et la liste ne dépend que
/// de ce qu'on lui donne — pas de l'ordre : par quantité décroissante, puis
/// par identifiant. Une case qui demande deux objets compte dans deux lignes.
#[test]
fn la_liste_ne_depend_que_de_son_contenu() {
    let etats = [
        (
            "minecraft:oak_stairs|facing=east,half=bottom,shape=straight",
            40,
        ),
        (
            "minecraft:oak_stairs|facing=west,half=top,shape=outer_left",
            2,
        ),
        ("minecraft:stone", 42),
        ("minecraft:potted_poppy", 3),
        ("minecraft:poppy", 1),
        ("minecraft:torch", 7),
        ("minecraft:wall_torch|facing=north", 5),
        ("minecraft:candle|candles=3,lit=false,waterlogged=false", 2),
        ("minecraft:air", 1000),
    ];
    let n = nomenclature(etats);
    let attendu: Vec<(&str, u64)> = vec![
        ("minecraft:oak_stairs", 42),
        ("minecraft:stone", 42),
        ("minecraft:torch", 12),
        // Deux cases de trois bougies : six bougies.
        ("minecraft:candle", 6),
        ("minecraft:poppy", 4),
        ("minecraft:flower_pot", 3),
    ];
    let vu: Vec<(&str, u64)> = n
        .lignes
        .iter()
        .map(|l| (l.objet.as_str(), l.quantite))
        .collect();
    assert_eq!(vu, attendu);
    assert_eq!(n.total(), 42 + 42 + 12 + 6 + 4 + 3);
    assert!(n.sans_objet.is_empty());
    // Dans l'autre sens, et en morceaux : la même liste.
    let mut inverse: Vec<(&str, u64)> = etats.iter().rev().copied().collect();
    inverse.push(("minecraft:stone", 0));
    assert_eq!(nomenclature(inverse), n);
    let morceaux = etats
        .iter()
        .flat_map(|&(c, k)| std::iter::repeat_n((c, 1), k as usize));
    assert_eq!(nomenclature(morceaux), n);
    assert_eq!(total_de(&n, "minecraft:air"), 0);
}

// ── ranger ──────────────────────────────────────────────────────────────────

/// **Une pile est ce que le jeu en tient dans une case** : 64, sauf ce
/// qu'il fixe autrement pour un objet qui se pose — et un objet d'un autre
/// espace de noms compte 64, le serveur ne publie pas les siennes.
#[test]
fn une_pile_est_ce_que_le_jeu_tient_dans_une_case() {
    for o in [
        "red_bed",
        "white_bed",
        "cake",
        "shulker_box",
        "lime_shulker_box",
        "water_bucket",
        "powder_snow_bucket",
    ] {
        assert_eq!(taille_de_pile(&format!("minecraft:{o}")), 1, "{o}");
    }
    for o in ["oak_sign", "warped_sign", "red_banner", "white_banner"] {
        assert_eq!(taille_de_pile(&format!("minecraft:{o}")), 16, "{o}");
    }
    for o in [
        "stone",
        "oak_door",
        "torch",
        "bucket",
        "bedrock",
        "cake_candle",
        "sign_post",
    ] {
        assert_eq!(taille_de_pile(&format!("minecraft:{o}")), 64, "{o}");
    }
    assert_eq!(taille_de_pile("minefield:steel_bed"), 64);
    assert_eq!(taille_de_pile("minefield:oak_sign"), 64);
}

/// **Ranger rend la quantité, et range au plus serré** : des boîtes
/// pleines, moins d'une boîte de piles, moins d'une pile de reste.
#[test]
fn ranger_rend_la_quantite_au_plus_serre() {
    for pile in [1u64, 16, 64] {
        for q in (0..5000u64).chain([1_000_000, 123_456_789]) {
            let r = ranger(q, pile);
            assert_eq!(
                r.boites * CASES_PAR_BOITE * pile + r.piles * pile + r.reste,
                q,
                "{q}/{pile}"
            );
            assert!(r.piles < CASES_PAR_BOITE, "{q}/{pile} : {r:?}");
            assert!(
                r.reste < pile || (pile == 1 && r.reste == 0),
                "{q}/{pile} : {r:?}"
            );
        }
    }
    // Une pile nulle ne divise pas par zéro : elle vaut une.
    assert_eq!(ranger(5, 0), ranger(5, 1));
    assert_eq!(CASES_PAR_BOITE, 27);
}

/// **Le rangement se lit sans zéros**, au pluriel quand il y en a plusieurs.
#[test]
fn un_rangement_se_lit_sans_zeros() {
    let t = |boites, piles, reste| {
        Rangement {
            boites,
            piles,
            reste,
        }
        .texte()
    };
    assert_eq!(t(0, 0, 0), "0");
    assert_eq!(t(0, 0, 9), "9");
    assert_eq!(t(0, 1, 0), "1 pile");
    assert_eq!(t(0, 2, 3), "2 piles · 3");
    assert_eq!(t(1, 0, 0), "1 boîte");
    assert_eq!(t(2, 24, 8), "2 boîtes · 24 piles · 8");
    assert_eq!(t(3, 0, 1), "3 boîtes · 1");
}

/// **Le texte se colle dans un tableur et se relit** : un en-tête, une
/// ligne par objet, cinq colonnes séparées par des tabulations, dont les
/// trois dernières REDONNENT la quantité ; puis les cases sans objet.
#[test]
fn le_texte_se_colle_dans_un_tableur() {
    let n = nomenclature([
        ("minecraft:stone", 3_000),
        ("minecraft:oak_sign|rotation=0,waterlogged=false", 40),
        (
            "minecraft:red_bed|facing=north,occupied=false,part=foot",
            30,
        ),
        ("minecraft:fire|age=1", 2),
    ]);
    let texte = en_texte(&n);
    let mut lignes = texte.lines();
    assert_eq!(lignes.next(), Some("objet\tquantité\tboîtes\tpiles\treste"));
    for l in &n.lignes {
        let cols: Vec<&str> = lignes.next().unwrap().split('\t').collect();
        assert_eq!(cols.len(), 5);
        assert_eq!(cols[0], l.objet);
        let v: Vec<u64> = cols[1..].iter().map(|c| c.parse().unwrap()).collect();
        assert_eq!(v[0], l.quantite);
        let pile = taille_de_pile(&l.objet);
        assert_eq!(
            v[1] * CASES_PAR_BOITE * pile + v[2] * pile + v[3],
            l.quantite
        );
    }
    assert_eq!(lignes.next(), Some(""));
    assert_eq!(lignes.next(), Some("sans objet\tcases"));
    assert_eq!(lignes.next(), Some("minecraft:fire\t2"));
    assert_eq!(lignes.next(), None);
    assert!(texte.ends_with('\n'));
    // Sans cases sans objet, pas d'en-tête de trop.
    let seul = en_texte(&nomenclature([("minecraft:stone", 1)]));
    assert_eq!(
        seul,
        "objet\tquantité\tboîtes\tpiles\treste\nminecraft:stone\t1\t0\t0\t1\n"
    );
}
