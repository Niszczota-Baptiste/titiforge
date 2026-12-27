//! **La nomenclature** : ce qu'une sélection demande de RÉUNIR, objet par
//! objet — les *nomenclatures* de Revit, une liste de matériaux.
//!
//! Le recensement (`recensement.rs`) compte des CASES par état ; ce module
//! les convertit en OBJETS, pur et sans monde. Ce n'est pas la même chose, et
//! l'écart n'a rien d'un détail : une porte occupe deux cases et demande UNE
//! porte, une dalle double en occupe une et en demande DEUX, une torche
//! murale n'existe pas comme objet — c'est une torche —, et trois bougies sur
//! une case sont trois bougies.
//!
//! Les règles se lisent sur les PROPRIÉTÉS quand le jeu les y met — `half`,
//! `part`, `type` — et valent alors pour tout espace de noms : mesuré sur le
//! codex du serveur, les 11 blocs `minefield:*` qui ont une moitié haute sont
//! des portes, et les 165 qui ont un `type=double` des dalles. Ce que le jeu
//! ne dit que dans son CODE — l'objet d'une torche murale, d'un pot fleuri,
//! d'une culture — s'écrit ici, une fois, et pour `minecraft:` seulement :
//! un `minefield:*` n'est jamais remappé vanilla, son objet est lui-même.
//!
//! Ce qu'aucun objet ne pose — un feu, un portail — n'est pas converti en un
//! objet deviné : il est compté à part, et NOMMÉ.

use std::collections::BTreeMap;

use crate::catalogue::AIRS;

/// Une ligne : un objet, et combien il en faut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    /// L'identifiant de l'objet, espace de noms compris (`minecraft:torch`).
    pub objet: String,
    pub quantite: u64,
}

/// Des cases qu'aucun objet ne pose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SansObjet {
    /// Le bloc, sans ses propriétés : deux états du même feu sont une ligne.
    pub bloc: String,
    pub cases: u64,
}

/// Ce que la nomenclature rend.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Nomenclature {
    /// Par quantité décroissante, puis par identifiant : l'ordre ne dépend
    /// que du contenu, jamais de l'ordre du recensement.
    pub lignes: Vec<Ligne>,
    /// Par nombre de cases décroissant, puis par bloc.
    pub sans_objet: Vec<SansObjet>,
}

impl Nomenclature {
    /// Les objets à réunir, toutes lignes confondues.
    pub fn total(&self) -> u64 {
        self.lignes.iter().map(|l| l.quantite).sum()
    }
}

/// Ce que demande UNE case d'un état.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Demande {
    /// Rien : de l'air, la moitié d'un objet que l'autre moitié compte déjà
    /// — le haut d'une porte, la tête d'un lit, la tête d'un piston —, ou un
    /// fluide qui COULE, que sa source a déjà payé.
    Rien,
    /// Des objets : un le plus souvent, deux pour un pot fleuri (le pot ET la
    /// plante), N du même pour trois bougies ou une dalle double.
    Objets(Vec<(String, u32)>),
    /// Aucun objet ne pose ce bloc.
    SansObjet,
}

/// Les blocs vanilla qu'aucun objet ne pose : ils s'allument, s'ouvrent ou
/// fondent.
const SANS_OBJET: [&str; 6] = [
    "fire",
    "soul_fire",
    "nether_portal",
    "end_portal",
    "end_gateway",
    "frosted_ice",
];

/// Les blocs vanilla qu'un AUTRE bloc compte : la tête d'un piston déployé
/// est au piston, et un piston en mouvement n'existe que le temps d'un coup.
const COMPTES_AILLEURS: [&str; 2] = ["piston_head", "moving_piston"];

/// Les blocs vanilla dont l'objet porte un AUTRE nom — ce que le jeu ne dit
/// que dans son code. Les supports muraux (`*_wall_*`), les pots fleuris
/// (`potted_*`), les chaudrons pleins et les gâteaux à bougie suivent une
/// règle, pas cette table.
const AUTRE_OBJET: [(&str, &str); 23] = [
    // Ce qui pousse se plante par sa graine, ou par son fruit.
    ("wheat", "wheat_seeds"),
    ("carrots", "carrot"),
    ("potatoes", "potato"),
    ("beetroots", "beetroot_seeds"),
    ("melon_stem", "melon_seeds"),
    ("attached_melon_stem", "melon_seeds"),
    ("pumpkin_stem", "pumpkin_seeds"),
    ("attached_pumpkin_stem", "pumpkin_seeds"),
    ("cocoa", "cocoa_beans"),
    ("sweet_berry_bush", "sweet_berries"),
    ("cave_vines", "glow_berries"),
    ("cave_vines_plant", "glow_berries"),
    ("bamboo_sapling", "bamboo"),
    // Le corps d'une plante qui pousse en longueur est la même plante.
    ("kelp_plant", "kelp"),
    ("twisting_vines_plant", "twisting_vines"),
    ("weeping_vines_plant", "weeping_vines"),
    ("big_dripleaf_stem", "big_dripleaf"),
    ("tall_seagrass", "seagrass"),
    // Ce qui se pose sous une autre forme.
    ("redstone_wire", "redstone"),
    ("tripwire", "string"),
    ("powder_snow", "powder_snow_bucket"),
    // Ce qu'on POSE pour l'obtenir : un champ labouré, un chemin se posent
    // en terre, puis se travaillent à l'outil.
    ("farmland", "dirt"),
    ("dirt_path", "dirt"),
];

/// Les plantes en pot dont l'objet n'est pas le nom qui suit `potted_`.
const PLANTE_EN_POT: [(&str, &str); 2] = [
    ("azalea_bush", "azalea"),
    ("flowering_azalea_bush", "flowering_azalea"),
];

/// Les propriétés qui comptent PLUSIEURS objets du même dans une case :
/// trois bougies, quatre cornichons de mer, deux œufs, cinq couches de neige.
const COMPTES: [&str; 4] = ["candles", "pickles", "eggs", "layers"];

/// Les blocs dont chaque FACE couverte a coûté un objet : une case de lichen
/// sur trois faces en a pris trois. Une clôture porte les mêmes propriétés
/// pour dire à qui elle se relie et ne coûte rien de plus — d'où une liste,
/// et pas une règle sur les propriétés.
const PAR_FACE: [&str; 2] = ["glow_lichen", "vine"];

/// Les faces que `PAR_FACE` compte.
const FACES: [&str; 6] = ["north", "south", "east", "west", "up", "down"];

/// **Ce que demande une case de l'état `cle`** — la clé d'identité du
/// dépôt, `nom|k=v,…`.
pub fn demande(cle: &str) -> Demande {
    let (nom, props) = tf_anvil::split_key(cle);
    if AIRS.contains(&nom) {
        return Demande::Rien;
    }
    let prop = |k: &str| props.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
    // L'autre moitié compte l'objet : la porte et les grandes plantes par
    // le bas, le lit par le pied.
    if prop("half") == Some("upper") || prop("part") == Some("head") {
        return Demande::Rien;
    }
    let fois = if prop("type") == Some("double") { 2 } else { 1 };
    let Some(court) = nom.strip_prefix("minecraft:") else {
        // Un `minefield:*` — ou tout autre espace de noms — est son propre
        // objet.
        return Demande::Objets(vec![(nom.to_string(), fois)]);
    };
    if SANS_OBJET.contains(&court) {
        return Demande::SansObjet;
    }
    if COMPTES_AILLEURS.contains(&court) {
        return Demande::Rien;
    }
    let vanilla = |c: &str| format!("minecraft:{c}");
    // Un fluide : la SOURCE se pose au seau, ce qui coule vient d'elle. Une
    // colonne de bulles est de l'eau source changée par le bloc d'en dessous.
    if court == "water" || court == "lava" {
        return match prop("level") {
            None | Some("0") => Demande::Objets(vec![(vanilla(&format!("{court}_bucket")), 1)]),
            Some(_) => Demande::Rien,
        };
    }
    if court == "bubble_column" {
        return Demande::Objets(vec![(vanilla("water_bucket"), 1)]);
    }
    if let Some(plante) = court.strip_prefix("potted_") {
        let plante = PLANTE_EN_POT
            .iter()
            .find(|(p, _)| *p == plante)
            .map_or(plante, |(_, o)| o);
        return Demande::Objets(vec![(vanilla("flower_pot"), 1), (vanilla(plante), 1)]);
    }
    if let Some(bougie) = court.strip_suffix("_cake") {
        if bougie == "candle" || bougie.ends_with("_candle") {
            return Demande::Objets(vec![(vanilla("cake"), 1), (vanilla(bougie), 1)]);
        }
    }
    if court.ends_with("_cauldron") {
        return Demande::Objets(vec![(vanilla("cauldron"), 1)]);
    }
    let mut n = fois;
    for c in COMPTES {
        if let Some(v) = prop(c).and_then(|v| v.parse::<u32>().ok()) {
            n = v.max(1);
        }
    }
    if PAR_FACE.contains(&court) {
        let faces = FACES.iter().filter(|f| prop(f) == Some("true")).count() as u32;
        n = faces.max(1);
    }
    Demande::Objets(vec![(vanilla(&objet_vanilla(court)), n)])
}

/// L'objet d'un bloc vanilla : la table, puis les supports muraux — une
/// torche murale est une torche, un panneau mural un panneau, une tête
/// murale une tête —, sinon lui-même.
fn objet_vanilla(court: &str) -> String {
    if let Some((_, o)) = AUTRE_OBJET.iter().find(|(b, _)| *b == court) {
        return (*o).to_string();
    }
    if let Some(reste) = court.strip_prefix("wall_") {
        return reste.to_string();
    }
    if let Some((avant, apres)) = court.split_once("_wall_") {
        return format!("{avant}_{apres}");
    }
    court.to_string()
}

/// **La nomenclature d'un recensement** : des `(clé d'état, cases)`, dans
/// n'importe quel ordre — une clé peut revenir.
pub fn nomenclature<'a>(etats: impl IntoIterator<Item = (&'a str, u64)>) -> Nomenclature {
    let mut objets: BTreeMap<String, u64> = BTreeMap::new();
    let mut sans: BTreeMap<String, u64> = BTreeMap::new();
    for (cle, cases) in etats {
        match demande(cle) {
            Demande::Rien => {}
            Demande::SansObjet => {
                let (nom, _) = tf_anvil::split_key(cle);
                *sans.entry(nom.to_string()).or_default() += cases;
            }
            Demande::Objets(v) => {
                for (objet, n) in v {
                    *objets.entry(objet).or_default() += cases * u64::from(n);
                }
            }
        }
    }
    let mut lignes: Vec<Ligne> = objets
        .into_iter()
        .map(|(objet, quantite)| Ligne { objet, quantite })
        .collect();
    lignes.sort_by(|a, b| {
        b.quantite
            .cmp(&a.quantite)
            .then_with(|| a.objet.cmp(&b.objet))
    });
    let mut sans_objet: Vec<SansObjet> = sans
        .into_iter()
        .map(|(bloc, cases)| SansObjet { bloc, cases })
        .collect();
    sans_objet.sort_by(|a, b| b.cases.cmp(&a.cases).then_with(|| a.bloc.cmp(&b.bloc)));
    Nomenclature { lignes, sans_objet }
}

/// **Combien d'un objet tiennent dans une case d'inventaire.** Le pack ne le
/// dit pas, c'est le code du jeu : 64, sauf ce qu'il fixe autrement pour un
/// objet qui se POSE — un lit, un gâteau, une boîte de shulker, un seau plein
/// à 1 ; un panneau, une bannière à 16. Un objet d'un autre espace de noms
/// compte 64 : le serveur ne publie pas les siennes.
pub fn taille_de_pile(objet: &str) -> u64 {
    let Some(court) = objet.strip_prefix("minecraft:") else {
        return 64;
    };
    if court.ends_with("_bed")
        || court == "cake"
        || court == "shulker_box"
        || court.ends_with("_shulker_box")
        || court.ends_with("_bucket")
    {
        1
    } else if court.ends_with("_sign") || court.ends_with("_banner") {
        16
    } else {
        64
    }
}

/// Les cases d'une boîte de shulker — l'unité de transport du jeu.
pub const CASES_PAR_BOITE: u64 = 27;

/// **Une quantité rangée** : en boîtes de shulker pleines, en piles pleines,
/// puis le reste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rangement {
    pub boites: u64,
    pub piles: u64,
    pub reste: u64,
}

/// Range `quantite` objets dont la pile est `pile` : les boîtes d'abord, les
/// piles qui restent, puis ce qui ne fait pas une pile.
pub fn ranger(quantite: u64, pile: u64) -> Rangement {
    let pile = pile.max(1);
    let boite = pile * CASES_PAR_BOITE;
    Rangement {
        boites: quantite / boite,
        piles: quantite % boite / pile,
        reste: quantite % pile,
    }
}

impl Rangement {
    /// « 2 boîtes · 24 piles · 8 », sans les zéros ; « 0 » pour rien.
    pub fn texte(&self) -> String {
        let pluriel = |n: u64, mot: &str| format!("{n} {mot}{}", if n > 1 { "s" } else { "" });
        let mut morceaux = Vec::new();
        if self.boites > 0 {
            morceaux.push(pluriel(self.boites, "boîte"));
        }
        if self.piles > 0 {
            morceaux.push(pluriel(self.piles, "pile"));
        }
        if self.reste > 0 || morceaux.is_empty() {
            morceaux.push(self.reste.to_string());
        }
        morceaux.join(" · ")
    }
}

/// **La nomenclature en texte, à coller dans un tableur** : un en-tête, puis
/// une ligne par objet — identifiant, quantité, boîtes, piles, reste —,
/// séparés par des tabulations ; les cases sans objet suivent, sous leur
/// propre en-tête.
pub fn en_texte(n: &Nomenclature) -> String {
    let mut s = String::from("objet\tquantité\tboîtes\tpiles\treste\n");
    for l in &n.lignes {
        let r = ranger(l.quantite, taille_de_pile(&l.objet));
        s.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            l.objet, l.quantite, r.boites, r.piles, r.reste
        ));
    }
    if !n.sans_objet.is_empty() {
        s.push_str("\nsans objet\tcases\n");
        for b in &n.sans_objet {
            s.push_str(&format!("{}\t{}\n", b.bloc, b.cases));
        }
    }
    s
}
