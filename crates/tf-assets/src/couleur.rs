//! **La couleur d'un bloc**, telle qu'on la voit de loin — et l'espace où
//! deux couleurs se COMPARENT.
//!
//! Sert à l'assistant de dégradé, le
//! [*Gradient Helper*](https://axiomdocs.moulberry.com/builder/gradienthelper.html)
//! d'Axiom : choisir, entre deux blocs, ceux dont la couleur fait la
//! transition. Trois choix portent tout, et chacun a son piège :
//!
//! - **La moyenne se fait en lumière LINÉAIRE**, chaque pixel pesant son
//!   alpha (`Tuile::moyenne_lineaire`) : vu de loin, un damier noir et blanc
//!   est un gris de 0,5 linéaire — 188 en sRGB —, pas les 128 de la moyenne
//!   des octets. Moyennés en sRGB, tous les blocs contrastés sortiraient trop
//!   sombres, et le dégradé leur préférerait un bloc trop clair.
//! - **Une face pèse ce qu'elle MONTRE** : son aire, fois la part que sa
//!   texture masque (`Tuile::couverture`), sa teinte comprise. Une dalle pèse
//!   ses côtés à moitié ; la frange d'herbe posée sur les côtés de
//!   `grass_block` ne pèse que ce qu'elle couvre — à l'aire seule, elle
//!   pèserait autant que la terre qu'elle borde, et le bloc sortirait vert ;
//!   et l'herbe est verte alors que sa tuile est GRISE.
//! - **Deux couleurs se comparent en OKLab** (Björn Ottosson, 2020), où une
//!   même distance se VOIT à peu près pareille partout. En sRGB, un écart de
//!   bleus sombres compterait autant qu'un écart de jaunes clairs, qu'on
//!   distingue bien mieux.

use crate::apparence::{en_lineaire, teinte_finale, Teintes};
use crate::atlas::Atlas;
use crate::catalogue::{indice_cube_plein, Catalogue};
use crate::modele::{self, ModeleResolu};

/// sRGB (un octet) → linéaire, de 0 à 1 — calculé UNE fois. 256 entrées
/// valent mieux qu'une puissance par canal et par pixel, sur les 3 556
/// textures d'un pack.
pub fn table_lineaire() -> &'static [f32; 256] {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| en_lineaire(i as f32 / 255.0)))
}

/// Une composante LINÉAIRE ramenée en octet sRGB, arrondie au plus proche —
/// la courbe exacte du standard, seuil compris, l'inverse de
/// [`table_lineaire`]. Bornée : une couleur interpolée peut sortir de la
/// gamme, un octet non — et c'est la conversion `as` qui borne : elle SATURE
/// (sous 0 → 0, au-delà de 255 → 255, NaN → 0). Un serrage de plus, avant ou
/// après la courbe, ne changerait aucun octet.
pub fn en_srgb8(c: f32) -> u8 {
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

/// sRGB LINÉAIRE → OKLab : `[L, a, b]`, L de 0 (noir) à 1 (blanc).
///
/// Les matrices d'Ottosson, telles qu'il les publie pour du sRGB linéaire —
/// en `f64` dedans, parce que la racine cubique amplifie l'arrondi des
/// sombres. Le blanc tombe sur `[1, 0, 0]` et tout gris sur `a = b = 0` : ce
/// sont les propriétés que `tests/couleur.rs` exige, avec les valeurs de
/// référence de la spécification CSS Color 4 pour le rouge, le vert et le
/// bleu purs.
pub fn oklab(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c.map(f64::from);
    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
    .map(|v| v as f32)
}

/// OKLab → sRGB LINÉAIRE, l'inverse de [`oklab`]. Une couleur interpolée
/// peut sortir de la gamme : rien n'est borné ici, c'est à l'affichage
/// ([`en_srgb8`]) de le faire.
pub fn lineaire_de_oklab(lab: [f32; 3]) -> [f32; 3] {
    let [ll, a, b] = lab.map(f64::from);
    let l = ll + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m = ll - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s = ll - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
    .map(|v| v as f32)
}

/// L'écart PERÇU entre deux couleurs OKLab : leur distance.
pub fn ecart(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// La couleur d'un bloc, et ce qui le range pour les filtres de l'assistant.
#[derive(Debug, Clone, PartialEq)]
pub struct CouleurDeBloc {
    /// `minecraft:stone` — le NOM, sans état : la couleur est celle de son
    /// premier modèle, ce que le bloc montre sous son état par défaut.
    pub nom: String,
    /// Vue de loin, en lumière linéaire, de 0 à 1.
    pub lineaire: [f32; 3],
    /// La même, en OKLab — là où elle se compare.
    pub oklab: [f32; 3],
    /// Un cuboïde REMPLIT la case (`indice_cube_plein`) : la règle même du
    /// mailleur, jamais un nom.
    pub cube: bool,
    /// On ne voit pas au travers. Pour un cube, aucune face À RAS du bord de
    /// son cuboïde plein n'est trouée — la règle de `blocs_translucides`, qui
    /// laisse `grass_block` opaque malgré sa frange ; pour le reste, aucune
    /// face n'est trouée : un escalier de chêne est opaque, une fleur non.
    pub opaque: bool,
    /// Toutes ses faces portent la MÊME texture : une pierre, pas une bûche.
    pub une_texture: bool,
}

/// La couleur de chaque bloc d'un pack, rangée par NOM.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Couleurs {
    blocs: Vec<CouleurDeBloc>,
}

impl Couleurs {
    /// Une table depuis ses blocs. Rangée par nom ; un nom en double garde
    /// sa PREMIÈRE couleur — l'ordre d'une pile de packs, où le premier
    /// recouvre les suivants.
    pub fn depuis(mut blocs: Vec<CouleurDeBloc>) -> Couleurs {
        blocs.sort_by(|a, b| a.nom.cmp(&b.nom));
        blocs.dedup_by(|suivant, premier| suivant.nom == premier.nom);
        Couleurs { blocs }
    }

    /// Tous les blocs, par nom.
    pub fn blocs(&self) -> &[CouleurDeBloc] {
        &self.blocs
    }

    /// La couleur d'un bloc, par son NOM — sans état.
    pub fn de(&self, nom: &str) -> Option<&CouleurDeBloc> {
        self.blocs
            .binary_search_by(|b| b.nom.as_str().cmp(nom))
            .ok()
            .map(|i| &self.blocs[i])
    }

    pub fn len(&self) -> usize {
        self.blocs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blocs.is_empty()
    }
}

/// **La couleur de chaque bloc du pack**, depuis le catalogue et un atlas qui
/// porte TOUTES ses textures — celui que `blocs_translucides` lit déjà au
/// chargement : la table ne relit pas un seul PNG.
///
/// Un bloc sans face visible (l'air, la fumée, un fluide que le pack ne
/// dessine pas) n'a pas de couleur, et n'est pas dans la table : un dégradé
/// ne peut pas le proposer. Une face teintée prend la teinte de son bloc
/// (`Teintes::pour`) — celle des plaines tant qu'on ne lit pas les biomes, un
/// RÉGLAGE qui se nomme comme tel.
pub fn couleurs_des_blocs(cat: &Catalogue, atlas: &Atlas, teintes: &Teintes) -> Couleurs {
    let blocs = cat
        .blocs()
        .filter_map(|(nom, _)| {
            let m = cat.modele_de(nom)?;
            couleur_du_modele(nom, m, atlas, teintes)
        })
        .collect();
    Couleurs::depuis(blocs)
}

/// La couleur d'un modèle : la moyenne de ses faces, chacune pesant ce
/// qu'elle MONTRE — son aire, fois la part que sa texture masque.
pub fn couleur_du_modele(
    nom: &str,
    m: &ModeleResolu,
    atlas: &Atlas,
    teintes: &Teintes,
) -> Option<CouleurDeBloc> {
    let cuboides = modele::cuboides(m);
    let plein = indice_cube_plein(&cuboides);
    let teinte = teinte_finale(teintes.pour(nom));
    let mut somme = [0f64; 3];
    let mut poids = 0f64;
    let mut premiere: Option<&str> = None;
    let mut une_texture = true;
    let mut troue = false;
    let mut troue_au_bord = false;
    for (i, e) in m.elements.iter().enumerate() {
        let bas: [f32; 3] = std::array::from_fn(|k| e.from[k].min(e.to[k]));
        let haut: [f32; 3] = std::array::from_fn(|k| e.from[k].max(e.to[k]));
        for (f, fd) in &e.faces {
            let Some(c) = atlas
                .couche(&fd.texture)
                .and_then(|k| atlas.couches.get(k as usize))
            else {
                continue;
            };
            // L'aire de la face : les deux axes de son plan. Une croix de
            // fleur n'a pas d'épaisseur, ses faces de chant ne montrent rien.
            let axe = f.axe();
            let aire: f32 = (0..3)
                .filter(|&k| k != axe)
                .map(|k| haut[k] - bas[k])
                .product();
            let w = f64::from(aire) * f64::from(c.couverture);
            // Une face qu'on ne sait pas peser ne compte pas : une aire
            // indéfinie (NaN) ou infinie — un pack vient du disque d'un
            // utilisateur, et une seule ferait de la moyenne un NaN.
            if !w.is_finite() || w <= 0.0 {
                continue;
            }
            let t = if fd.tintindex.is_some() {
                teinte
            } else {
                [1.0; 3]
            };
            for k in 0..3 {
                somme[k] += w * f64::from(c.moyenne_lineaire[k] * t[k]);
            }
            poids += w;
            match premiere {
                None => premiere = Some(&fd.texture),
                Some(p) if p != fd.texture => une_texture = false,
                Some(_) => {}
            }
            if c.transparente {
                troue = true;
                // Le cuboïde qui REMPLIT la case a toutes ses faces à ras
                // du bord (`Cuboide::remplit`) : un trou y donne sur le
                // voisin.
                if plein == Some(i) {
                    troue_au_bord = true;
                }
            }
        }
    }
    // Chaque face comptée pèse plus que rien : zéro veut dire aucune.
    if poids <= 0.0 {
        return None;
    }
    let lineaire = somme.map(|s| (s / poids) as f32);
    Some(CouleurDeBloc {
        nom: nom.to_string(),
        lineaire,
        oklab: oklab(lineaire),
        cube: plein.is_some(),
        opaque: if plein.is_some() {
            !troue_au_bord
        } else {
            !troue
        },
        une_texture,
    })
}
