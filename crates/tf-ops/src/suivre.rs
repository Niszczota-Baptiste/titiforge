//! **Suivre un tracé** — le *Suivez-moi* de SketchUp : le PROFIL qu'est la
//! sélection, une tranche dessinée en travers du chemin, balayé le long d'une
//! DIRECTRICE horizontale. Chaque colonne prend la case du profil à SA
//! distance du tracé, à la même hauteur : une muraille et son chemin de ronde
//! le long des remparts, les gradins d'une arène elliptique, une corniche
//! autour d'un toit, un fossé autour d'un château.
//!
//! ## La distance au tracé
//!
//! C'est la révolution (`axe.rs`) généralisée — là-bas la distance à un AXE,
//! ici la distance SIGNÉE à une directrice : positive à DROITE du sens de
//! parcours (l'est vers le sud, comme `Rot90`), au-dehors d'un cercle, d'un
//! arc ou d'une ellipse. Le profil se lit par la même règle que la pose :
//! chacune de ses cases prend la distance de SA colonne. Il reste donc en
//! place, et le sens d'une polyligne ne change rien — profil et colonnes
//! changent de signe ensemble.
//!
//! - **Une polyligne** : la distance perpendiculaire au tronçon le plus
//!   proche, arrondie au bloc en entiers (`Distance` : il n'y a jamais de
//!   demi-bloc à départager). Le plus proche se choisit à la distance
//!   EXACTE — l'arrondi met souvent deux tronçons au même bloc, et au coin
//!   d'un virage serré, de part et d'autre du mur. Un coin qui tourne d'au
//!   plus 120° se prolonge en ONGLET — le coin carré d'un rempart. Plus
//!   serré, l'onglet ferait une pointe de plus de deux fois la largeur, et
//!   le coin s'ARRONDIT autour du sommet. Les bouts d'une polyligne ouverte
//!   sont FRANCS : au-delà, rien.
//! - **Un cercle** : `rayon_arrondi − R`, la règle de la révolution. Suivre
//!   un cercle autour de son centre EST une révolution, au bloc près.
//! - **Un arc** : le cercle, coupé aux deux rayons où le mur de l'arc
//!   s'arrête (`figure::AngleDArc`).
//! - **Une ellipse** : les ellipses de la figure dont la boîte grandit d'un
//!   bloc par côté et par couche. Exactes sur les deux axes, un peu serrées
//!   entre les deux — 0,996 bloc par couche pour une arène de 1,2 : 1, 0,94
//!   à 2 : 1. Le vrai décalage d'une ellipse n'est pas une ellipse, et sa
//!   distance demanderait de résoudre une quartique.
//!
//! Sur un tronçon en biais, une couche n'a pas toujours un bloc d'épaisseur
//! — à 45°, les distances valent `m / √2` et s'arrondissent en 0, 1, 1, 2,
//! 3, 4, 4… —, mais la LARGEUR du profil est gardée : c'est la distance
//! euclidienne qu'on arrondit, pas un compte de cases.
//!
//! ## Les états, les coffres
//!
//! Un état tourne du quart le plus proche de l'angle entre la NORMALE du
//! tracé à sa case du profil et celle de la colonne qu'il remplit : rien le
//! long d'un tronçon, un quart à chaque coin d'un rectangle — ce que la
//! révolution fait autour de son axe. Les coffres du profil se répètent sur
//! chaque colonne qui prend leur case.
//!
//! ## Ce que ça coûte
//!
//! La BANDE, jamais sa boîte. Une muraille autour d'une ville de 2 000 blocs
//! n'est pas une ville : ses colonnes se comptent rangée par rangée, sur le
//! seul tracé, et se refusent au-delà du plafond AVANT d'être regardées
//! ([`Champ::tuiles`]) ; puis elles se posent une RÉGION à la fois
//! ([`Champ::bande_dans`]), en un collage chacune, qui ne décode que les
//! chunks où il écrit (`plan::Visee`). La mémoire tient une région, quelle
//! que soit la longueur du tracé. Mesuré (`examples/suivre.rs`).

use std::collections::{BTreeMap, BTreeSet};

use tf_anvil::Interner;
use tf_blocks::Transfo;
use tf_world::coords::{BBox, BlockPos};
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

use crate::axe::{
    quart_entre, rayon_arrondi, sauter, Arrivee, Bornes, CaseDuProfil, Extrait, Tour, Tournes,
};
use crate::catalogue::sans_accent;
use crate::edition::{
    coller, echouer, extrait_de_forme, verifier_materialisable, Erreur, Pas, RapportRegion,
    OCTETS_COPIE,
};
use crate::elements::POINTS_MAX;
use crate::figure::{AngleDArc, ANGLE_MAX, ANGLE_MIN, COTE_MAX, RAYON_MAX};
use crate::forme::Forme;

/// Le plus loin qu'un point de tracé puisse être de l'origine, sur chaque
/// axe : la bordure du monde.
pub const BORD: i32 = 30_000_000;

/// Les huit directions d'un arc, dans l'ordre des huitièmes de tour de
/// `figure::arc` : l'est, puis dans le sens de `Rot90`.
pub const HUITIEMES: [&str; 8] = [
    "est",
    "sud-est",
    "sud",
    "sud-ouest",
    "ouest",
    "nord-ouest",
    "nord",
    "nord-est",
];

/// La plus grande distance qu'une colonne puisse avoir d'une ellipse pour
/// qu'on la cherche : 2²⁶ blocs, plus que le diamètre du monde. Au-delà,
/// aucune bande ne passerait le plafond — et les carrés de la recherche
/// sortiraient de 128 bits.
const DISTANCE_MAX: i64 = 1 << 26;

/// **Le chemin que suit le profil**, horizontal, en colonnes `[x, z]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Directrice {
    /// Des points reliés par des segments ; fermée, le dernier revient au
    /// premier.
    Polyligne { points: Vec<[i32; 2]>, fermee: bool },
    /// Le cercle de la figure (`figure::cercle`).
    Cercle { centre: [i32; 2], rayon: u32 },
    /// L'arc de la figure (`figure::arc`) : `angle` degrés centrés sur la
    /// direction `huitieme`.
    Arc {
        centre: [i32; 2],
        rayon: u32,
        huitieme: u32,
        angle: u32,
    },
    /// L'ellipse de la figure (`figure::ellipse`), par deux coins opposés de
    /// sa boîte.
    Ellipse { a: [i32; 2], b: [i32; 2] },
}

impl Directrice {
    /// **Une directrice TAPÉE**, dans la syntaxe qu'elle affiche :
    /// `0,0 10,0 10,10 fermé`, `cercle 5,5 10`, `arc 5,5 10 120 sud`,
    /// `ellipse 0,0 20,10`. Les mots se tapent sans accent ; ce qui ne se
    /// lit pas est refusé en disant la syntaxe attendue.
    ///
    /// Seule la SYNTAXE se juge ici : un demi-tour, un rayon trop grand se
    /// lisent, et c'est le normaliseur du catalogue qui les refuse
    /// ([`Directrice::normaliser`]) — une fiche montre ainsi la raison
    /// exacte, avec les mots du moteur, au lieu d'un tracé qui ne se lit pas.
    /// Tout ce que [`Display`](std::fmt::Display) écrit se relit à
    /// l'identique, sauf le tracé vide.
    pub fn lire(texte: &str) -> Result<Directrice, String> {
        let mots: Vec<&str> = texte.split_whitespace().collect();
        let Some((tete, reste)) = mots.split_first() else {
            return Err(String::from(
                "un tracé : des points « x,z », ou « cercle », « arc », « ellipse »",
            ));
        };
        Ok(match sans_accent(tete).as_str() {
            "cercle" => match reste {
                [c, r] => Directrice::Cercle {
                    centre: point(c)?,
                    rayon: entier(r, "un rayon")?,
                },
                _ => return Err(String::from("un cercle : « cercle x,z rayon »")),
            },
            "arc" => match reste {
                [c, r, a, h] => Directrice::Arc {
                    centre: point(c)?,
                    rayon: entier(r, "un rayon")?,
                    angle: entier(a, "un angle")?,
                    huitieme: huitieme(h)?,
                },
                _ => return Err(String::from("un arc : « arc x,z rayon angle direction »")),
            },
            "ellipse" => match reste {
                [a, b] => Directrice::Ellipse {
                    a: point(a)?,
                    b: point(b)?,
                },
                _ => {
                    return Err(String::from(
                        "une ellipse : « ellipse x,z x,z », deux coins opposés",
                    ))
                }
            },
            _ => {
                let (fermee, points) = match mots.split_last() {
                    Some((m, avant)) if sans_accent(m) == "ferme" => (true, avant),
                    _ => (false, &mots[..]),
                };
                Directrice::Polyligne {
                    points: points.iter().map(|m| point(m)).collect::<Result<_, _>>()?,
                    fermee,
                }
            }
        })
    }

    /// **Ce que le moteur accepte de suivre**, ramené à une seule écriture —
    /// idempotent, comme le normaliseur du catalogue qui l'appelle.
    ///
    /// Une polyligne perd ses points répétés (et, fermée, le dernier s'il
    /// revient au premier), puis doit garder deux points distincts — trois
    /// fermée. Un DEMI-TOUR est refusé : revenu sur ses pas, le tracé n'a
    /// plus de côté, et la distance n'a plus de signe. Un cercle et un arc
    /// ont un rayon de 1 à [`RAYON_MAX`], une ellipse des côtés d'au plus
    /// [`COTE_MAX`] — les plafonds des figures que la coque trace —, et ses
    /// coins se rangent du plus petit au plus grand.
    pub fn normaliser(self) -> Result<Directrice, String> {
        let dans_le_monde = |[x, z]: [i32; 2]| {
            if x.unsigned_abs() > BORD.unsigned_abs() || z.unsigned_abs() > BORD.unsigned_abs() {
                Err(format!(
                    "{x},{z} est au-delà de la bordure du monde (± {BORD})"
                ))
            } else {
                Ok(())
            }
        };
        let rayon = |r: u32| {
            if (1..=RAYON_MAX).contains(&r) {
                Ok(())
            } else {
                Err(format!(
                    "un rayon va de 1 à {RAYON_MAX} blocs — {r} demandé"
                ))
            }
        };
        Ok(match self {
            Directrice::Polyligne { points, fermee } => {
                let points = sans_doublons(&points, fermee);
                let (min, nom) = if fermee { (3, "fermé") } else { (2, "ouvert") };
                if points.len() < min {
                    return Err(format!("un tracé {nom} a au moins {min} points distincts"));
                }
                if points.len() > POINTS_MAX {
                    return Err(format!(
                        "un tracé a au plus {POINTS_MAX} points — {} donnés",
                        points.len()
                    ));
                }
                for &p in &points {
                    dans_le_monde(p)?;
                }
                let n = points.len();
                let sommets = if fermee { 0..n } else { 1..n - 1 };
                for i in sommets {
                    let (a, v, b) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
                    let (u, w) = (ecart_de(a, v), ecart_de(v, b));
                    if vectoriel(u, w) == 0 && scalaire(u, w) < 0 {
                        return Err(format!(
                            "le tracé revient sur ses pas en {},{} : un demi-tour n'a pas de côté",
                            v[0], v[1]
                        ));
                    }
                }
                Directrice::Polyligne { points, fermee }
            }
            Directrice::Cercle { centre, rayon: r } => {
                dans_le_monde(centre)?;
                rayon(r)?;
                Directrice::Cercle { centre, rayon: r }
            }
            Directrice::Arc {
                centre,
                rayon: r,
                huitieme,
                angle,
            } => {
                dans_le_monde(centre)?;
                rayon(r)?;
                if !(ANGLE_MIN..=ANGLE_MAX).contains(&angle) {
                    return Err(format!(
                        "un arc va de {ANGLE_MIN} à {ANGLE_MAX}° — {angle}° demandés ; \
                         un tour entier, c'est le cercle"
                    ));
                }
                Directrice::Arc {
                    centre,
                    rayon: r,
                    huitieme: huitieme % 8,
                    angle,
                }
            }
            Directrice::Ellipse { a, b } => {
                dans_le_monde(a)?;
                dans_le_monde(b)?;
                for (cote, axe) in [(a[0].abs_diff(b[0]), "x"), (a[1].abs_diff(b[1]), "z")] {
                    if cote >= COTE_MAX {
                        return Err(format!(
                            "une ellipse a au plus {COTE_MAX} blocs de côté — {} en {axe}",
                            u64::from(cote) + 1
                        ));
                    }
                }
                Directrice::Ellipse {
                    a: [a[0].min(b[0]), a[1].min(b[1])],
                    b: [a[0].max(b[0]), a[1].max(b[1])],
                }
            }
        })
    }

    /// **La même directrice vue par une symétrie** : chaque point comme une
    /// CASE (`point`), la direction d'un arc par la partie linéaire
    /// (`vecteur`). Pas normalisée : le catalogue le fera, et refusera ce
    /// que l'image aurait poussé hors du monde.
    pub fn image(
        &self,
        point: impl Fn([i32; 2]) -> [i32; 2],
        vecteur: impl Fn(i64, i64) -> (i64, i64),
    ) -> Directrice {
        match self {
            Directrice::Polyligne { points, fermee } => Directrice::Polyligne {
                points: points.iter().map(|&p| point(p)).collect(),
                fermee: *fermee,
            },
            Directrice::Cercle { centre, rayon } => Directrice::Cercle {
                centre: point(*centre),
                rayon: *rayon,
            },
            Directrice::Arc {
                centre,
                rayon,
                huitieme,
                angle,
            } => {
                let v = vecteur(
                    DIRECTIONS[*huitieme as usize % 8].0,
                    DIRECTIONS[*huitieme as usize % 8].1,
                );
                Directrice::Arc {
                    centre: point(*centre),
                    rayon: *rayon,
                    huitieme: DIRECTIONS
                        .iter()
                        .position(|&d| d == v)
                        .map_or(*huitieme, |i| i as u32),
                    angle: *angle,
                }
            }
            Directrice::Ellipse { a, b } => Directrice::Ellipse {
                a: point(*a),
                b: point(*b),
            },
        }
    }

    /// **Le champ de distances** de la directrice, compilé une fois. Total :
    /// une directrice qui n'est pas normalisée ne fait pas paniquer — ses
    /// points répétés ne comptent pas, et un tracé sans deux points
    /// distincts n'a de distance nulle part.
    pub fn champ(&self) -> Champ {
        match self {
            Directrice::Polyligne { points, fermee } => {
                let p: Vec<(i64, i64)> = sans_doublons(points, *fermee)
                    .iter()
                    .map(|&[x, z]| (i64::from(x), i64::from(z)))
                    .collect();
                let n = p.len();
                // Moins de deux points distincts : aucun tronçon, donc aucune
                // distance — le normaliseur l'a refusé, le champ reste total.
                if n < 2 {
                    return Champ(Genre::Polyligne {
                        candidats: Vec::new(),
                    });
                }
                let troncon = |i: usize| {
                    let (a, b) = (p[i], p[(i + 1) % n]);
                    let t = (b.0 - a.0, b.1 - a.1);
                    Troncon {
                        a,
                        t,
                        l2: i128::from(t.0).pow(2) + i128::from(t.1).pow(2),
                    }
                };
                let nt = if *fermee { n } else { n - 1 };
                let mut candidats: Vec<Candidat> =
                    (0..nt).map(|i| Candidat::Troncon(troncon(i))).collect();
                let sommets = if *fermee { 0..n } else { 1..n - 1 };
                for i in sommets {
                    let (entrant, sortant) = (troncon((i + n - 1) % n), troncon(i));
                    let (u, w) = (entrant.t, sortant.t);
                    let tour =
                        i128::from(u.0) * i128::from(w.1) - i128::from(u.1) * i128::from(w.0);
                    // Deux tronçons alignés : leurs bandes se touchent sur la
                    // perpendiculaire au sommet, et le coin ne répondrait
                    // jamais — `p · u > 0` et `p · w < 0` s'excluent quand `w`
                    // prolonge `u`, et le demi-tour est refusé par le
                    // normaliseur. Garde de coût, sans effet sur le résultat.
                    if tour == 0 {
                        continue;
                    }
                    let j = Jointure {
                        v: p[i],
                        u,
                        w,
                        lu: entrant.l2,
                        lw: sortant.l2,
                        // Le DEHORS du coin : à gauche d'un virage à droite.
                        signe: -(tour.signum() as i64),
                    };
                    let ps = i128::from(u.0) * i128::from(w.0) + i128::from(u.1) * i128::from(w.1);
                    // Au plus 120° : cos ≥ −½, soit `4 (u·w) |u·w| ≥ −|u|² |w|²`
                    // — toujours vrai d'un produit scalaire positif. L'égalité,
                    // 120° pile, n'existe pas entre vecteurs ENTIERS : leur
                    // tangente est rationnelle, celle de 120° vaut −√3.
                    candidats.push(if 4 * ps * ps.abs() >= -(j.lu * j.lw) {
                        Candidat::Onglet(j)
                    } else {
                        Candidat::Rond(j)
                    });
                }
                Champ(Genre::Polyligne { candidats })
            }
            Directrice::Cercle { centre, rayon } => Champ(Genre::Cercle {
                centre: (i64::from(centre[0]), i64::from(centre[1])),
                rayon: i64::from(*rayon),
                arc: None,
            }),
            Directrice::Arc {
                centre,
                rayon,
                huitieme,
                angle,
            } => Champ(Genre::Cercle {
                centre: (i64::from(centre[0]), i64::from(centre[1])),
                rayon: i64::from(*rayon),
                arc: Some(AngleDArc::nouveau(*huitieme, *angle)),
            }),
            Directrice::Ellipse { a, b } => Champ(Genre::Ellipse {
                x0: i64::from(a[0].min(b[0])),
                z0: i64::from(a[1].min(b[1])),
                sx: i64::from(a[0].abs_diff(b[0])) + 1,
                sz: i64::from(a[1].abs_diff(b[1])) + 1,
            }),
        }
    }
}

/// **Le tracé VIDE** : ce qu'un champ montre avant qu'on tape. Le normaliseur
/// le refuse en disant ce qui manque.
impl Default for Directrice {
    fn default() -> Directrice {
        Directrice::Polyligne {
            points: Vec::new(),
            fermee: false,
        }
    }
}

/// **Une directrice, dite comme on la tape** — et elle se relit
/// ([`Directrice::lire`]).
impl std::fmt::Display for Directrice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let p = |[x, z]: [i32; 2]| format!("{x},{z}");
        match self {
            Directrice::Polyligne { points, fermee } => {
                let mots: Vec<String> = points.iter().map(|&q| p(q)).collect();
                write!(
                    f,
                    "{}{}",
                    mots.join(" "),
                    if *fermee { " fermé" } else { "" }
                )
            }
            Directrice::Cercle { centre, rayon } => write!(f, "cercle {} {rayon}", p(*centre)),
            Directrice::Arc {
                centre,
                rayon,
                huitieme,
                angle,
            } => write!(
                f,
                "arc {} {rayon} {angle} {}",
                p(*centre),
                HUITIEMES[*huitieme as usize % 8]
            ),
            Directrice::Ellipse { a, b } => write!(f, "ellipse {} {}", p(*a), p(*b)),
        }
    }
}

/// Les directions des huit huitièmes, en entiers : celles qu'une symétrie
/// envoie l'une sur l'autre.
const DIRECTIONS: [(i64, i64); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

fn point(m: &str) -> Result<[i32; 2], String> {
    let faux = || format!("« {m} » n'est pas un point « x,z »");
    let (x, z) = m.split_once(',').ok_or_else(faux)?;
    Ok([
        x.parse().map_err(|_| faux())?,
        z.parse().map_err(|_| faux())?,
    ])
}

fn entier(m: &str, quoi: &str) -> Result<u32, String> {
    m.parse().map_err(|_| format!("« {m} » n'est pas {quoi}"))
}

fn huitieme(m: &str) -> Result<u32, String> {
    let cle = sans_accent(m);
    HUITIEMES
        .iter()
        .position(|h| *h == cle)
        .map(|i| i as u32)
        .ok_or_else(|| {
            format!(
                "« {m} » n'est pas une direction d'arc — {}",
                HUITIEMES.join(", ")
            )
        })
}

/// Les points sans répétition consécutive — et, fermée, sans le dernier
/// s'il revient au premier.
fn sans_doublons(points: &[[i32; 2]], fermee: bool) -> Vec<[i32; 2]> {
    let mut p = points.to_vec();
    p.dedup();
    while fermee && p.len() > 1 && p.first() == p.last() {
        p.pop();
    }
    p
}

fn ecart_de(a: [i32; 2], b: [i32; 2]) -> [i64; 2] {
    [
        i64::from(b[0]) - i64::from(a[0]),
        i64::from(b[1]) - i64::from(a[1]),
    ]
}

fn vectoriel(u: [i64; 2], w: [i64; 2]) -> i128 {
    i128::from(u[0]) * i128::from(w[1]) - i128::from(u[1]) * i128::from(w[0])
}

fn scalaire(u: [i64; 2], w: [i64; 2]) -> i128 {
    i128::from(u[0]) * i128::from(w[0]) + i128::from(u[1]) * i128::from(w[1])
}

// ── le champ ───────────────────────────────────────────────────────────────

/// **L'écart d'une colonne au tracé** : sa distance signée, arrondie au
/// bloc, et la NORMALE — la direction où la distance croît, dont les états
/// tournent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ecart {
    pub d: i64,
    pub normale: (i64, i64),
}

/// Le champ de distances d'une directrice ([`Directrice::champ`]).
pub struct Champ(Genre);

enum Genre {
    /// Les CANDIDATS d'une polyligne — ses tronçons, puis ses coins, dans cet
    /// ordre : à distance égale, le premier l'emporte.
    Polyligne { candidats: Vec<Candidat> },
    /// Un cercle ; coupé par l'angle d'un arc s'il y en a un.
    Cercle {
        centre: (i64, i64),
        rayon: i64,
        arc: Option<AngleDArc>,
    },
    /// L'ellipse de la boîte de coin `(x0, z0)` et de côtés `sx × sz`.
    Ellipse { x0: i64, z0: i64, sx: i64, sz: i64 },
}

/// Un tronçon `a → a + t`, et `|t|²`.
#[derive(Debug, Clone, Copy)]
struct Troncon {
    a: (i64, i64),
    t: (i64, i64),
    l2: i128,
}

/// Le coin en `v` entre le tronçon qui arrive (`u`) et celui qui part
/// (`w`), et le signe de son DEHORS.
#[derive(Debug, Clone, Copy)]
struct Jointure {
    v: (i64, i64),
    u: (i64, i64),
    w: (i64, i64),
    lu: i128,
    lw: i128,
    signe: i64,
}

/// Ce qui peut donner sa distance à une colonne d'une polyligne.
#[derive(Debug, Clone, Copy)]
enum Candidat {
    Troncon(Troncon),
    /// Un coin d'au plus 120°, prolongé en onglet.
    Onglet(Jointure),
    /// Un coin plus serré, arrondi autour de son sommet.
    Rond(Jointure),
}

/// **Une distance, au bloc et exacte, sans un flottant** : `|c| / √l2` pour
/// une ligne, `√n` pour un sommet.
///
/// `bloc`, l'arrondi que rend l'écart, vaut pour une ligne le plus grand `k`
/// tel que `(2k − 1)² ≤ 4c² / l2` : la racine entière de ce quotient, `m`,
/// donne `k = ⌊(m + 1) / 2⌋`. Une égalité — une distance à un demi-bloc
/// pile — n'arrive jamais : sur un tronçon droit `c / √l2` est entier ;
/// ailleurs, `√l2` est irrationnel, ou l'hypoténuse d'un triangle
/// pythagoricien primitif, impaire, et `2c = (2k + 1) · l` ne tient pas en
/// entiers. Les deux arrondis possibles d'un demi ne se départagent donc
/// jamais — ni pour un sommet ([`rayon_arrondi`]) : l'arrondi est le même
/// partout.
///
/// `n / q`, le carré EXACT, départage deux candidats que l'arrondi met au
/// même bloc : dans un virage de plus de 90°, une case juste au-dehors du
/// second tronçon, à 0,7 bloc de lui, est à un bloc pile du premier,
/// AU-DEDANS — l'arrondi les mettait tous deux à un bloc, de signes
/// contraires, et le premier l'emportait : la case prenait la colonne du
/// profil de l'autre côté du mur.
///
/// Un écart de colonnes tient en 33 bits, un tronçon en 27 (`BORD`) : `4c²`
/// en 122, `l2` en 53.
#[derive(Debug, Clone, Copy)]
struct Distance {
    bloc: u64,
    n: u128,
    q: u128,
}

impl Distance {
    /// À une ligne : `c` est le produit vectoriel du tronçon par la colonne,
    /// `l2` le carré de sa longueur.
    fn de(c: i128, l2: i128) -> Distance {
        let (n, q) = (c.unsigned_abs().pow(2), l2.unsigned_abs());
        Distance {
            bloc: (4 * n / q).isqrt().div_ceil(2) as u64,
            n,
            q,
        }
    }

    /// **Plus proche que `autre` ?** Un bloc de moins l'est toujours — garde
    /// de coût : l'arrondi croît avec la distance, qui dirait la même chose
    /// après deux divisions. Au même bloc, les parties entières des carrés,
    /// puis leurs restes en produits croisés : un reste est sous son
    /// dénominateur, donc le produit tient en 106 bits. À égalité exacte,
    /// non.
    fn avant(self, autre: Distance) -> bool {
        if self.bloc != autre.bloc {
            return self.bloc < autre.bloc;
        }
        let (e, f) = (self.n / self.q, autre.n / autre.q);
        e < f || (e == f && (self.n % self.q) * autre.q < (autre.n % autre.q) * self.q)
    }
}

/// Les entiers `p` tels que `lo ≤ m · p ≤ hi` : `(début, fin)`, vide si
/// `début > fin` — et tous, si `m` est nul et que zéro y est.
fn entre(lo: i128, hi: i128, m: i128) -> (i128, i128) {
    if m == 0 {
        return if lo <= 0 && 0 <= hi {
            (i128::MIN, i128::MAX)
        } else {
            (1, 0)
        };
    }
    let (lo, hi, m) = if m < 0 { (-hi, -lo, -m) } else { (lo, hi, m) };
    (-(-lo).div_euclid(m), hi.div_euclid(m))
}

/// Ce que Suivre répond quand aucune colonne du profil n'est le long du
/// tracé — l'opération, et la coque qui le dit avant d'envoyer.
pub const HORS_DU_TRACE: &str = "aucune case du profil n'est le long du tracé — un tracé \
                                 ouvert s'arrête net à ses deux bouts. Le prolonger jusqu'à \
                                 la sélection, ou le fermer";

/// **La bande que ces écarts demandent** : le plus petit et le plus grand,
/// ou `None` s'il n'y en a aucun. L'opération la lit sur les colonnes du
/// profil qui portent quelque chose ; l'aperçu de la coque sur toutes
/// celles de la sélection — une bande AU PLUS, qui contient la vraie.
pub fn etendue(ecarts: impl IntoIterator<Item = Ecart>) -> Option<(i64, i64)> {
    ecarts.into_iter().fold(None, |b, e| {
        Some(b.map_or((e.d, e.d), |(lo, hi): (i64, i64)| {
            (lo.min(e.d), hi.max(e.d))
        }))
    })
}

/// **Le plus de colonnes qu'une bande puisse faire parcourir** : 2²⁶, soit
/// quelque dix secondes de distances à calculer. Une muraille autour d'un
/// monde de 20 000 blocs de côté, large de soixante, en parcourt cinq
/// millions ; un profil posé loin du tracé, ou un tracé à travers tout le
/// monde, des milliards.
pub const COLONNES_MAX: u64 = 1 << 26;

/// Le côté d'une TUILE : celui d'une région. Chaque tuile se pose en un
/// collage, qui n'ouvre et ne réécrit qu'elle.
pub const TUILE: i64 = 512;

/// Tout le plan, `[x0, x1, z0, z1]`.
const PARTOUT: [i64; 4] = [i64::MIN, i64::MAX, i64::MIN, i64::MAX];

/// Le rectangle `[x0, x1, z0, z1]` de la tuile `(tz, tx)`.
fn rectangle((tz, tx): (i64, i64)) -> [i64; 4] {
    [
        tx * TUILE,
        tx * TUILE + TUILE - 1,
        tz * TUILE,
        tz * TUILE + TUILE - 1,
    ]
}

/// Les rangées du carré de demi-côté `r` autour de `v`, dans `dans` — qu'il
/// touche toujours : une tuile ne reçoit que les sources qui y passent.
fn carre(v: (i64, i64), r: i64, dans: [i64; 4]) -> impl Iterator<Item = (i64, i64, i64)> {
    let (x0, x1) = ((v.0 - r).max(dans[0]), (v.0 + r).min(dans[1]));
    let (z0, z1) = ((v.1 - r).max(dans[2]), (v.1 + r).min(dans[3]));
    (z0..=z1).map(move |z| (z, x0, x1))
}

/// Les morceaux d'une rangée `z`, rognés aux colonnes `gauche..=droite`.
/// Un morceau vide ne propose aucune colonne : le sauter n'épargne qu'une
/// tuile où rien ne passe. Garde de coût, sans effet sur la bande.
fn rogner(
    z: i64,
    morceaux: [Option<(i64, i64)>; 2],
    gauche: i64,
    droite: i64,
) -> impl Iterator<Item = (i64, i64, i64)> {
    morceaux.into_iter().flatten().filter_map(move |(a, b)| {
        let (x0, x1) = (a.max(gauche), b.min(droite));
        (x0 <= x1).then_some((z, x0, x1))
    })
}

/// Un vecteur ramené sous 2⁴⁰ par moitiés, vers zéro : sa direction à 2⁻⁴⁰
/// près, et ses symétries EXACTES — `(a, −a)` reste une diagonale. Seule la
/// normale d'une ellipse loin de sa courbe en a besoin.
fn reduire(mut x: i128, mut z: i128) -> (i64, i64) {
    while x.abs() >= 1 << 40 || z.abs() >= 1 << 40 {
        x /= 2;
        z /= 2;
    }
    (x as i64, z as i64)
}

impl Troncon {
    /// La colonne se projette-t-elle sur le tronçon, et à quelle distance ?
    fn proposer(&self, x: i64, z: i64) -> Option<Proposition> {
        let (px, pz) = (i128::from(x - self.a.0), i128::from(z - self.a.1));
        let (tx, tz) = (i128::from(self.t.0), i128::from(self.t.1));
        let s = px * tx + pz * tz;
        if s < 0 || s > self.l2 {
            return None;
        }
        let c = tx * pz - tz * px;
        let distance = Distance::de(c, self.l2);
        Some((
            Ecart {
                d: distance.bloc as i64 * c.signum() as i64,
                normale: (-self.t.1, self.t.0),
            },
            distance,
        ))
    }

    /// **Les colonnes où le tronçon peut rendre une distance arrondie d'au
    /// plus `w`**, rangée par rangée et dans `dans` : `(z, x0, x1)`. Une bande
    /// en biais ne paie que ses colonnes — sa boîte en compterait le carré de
    /// la longueur.
    ///
    /// En écrivant `p = a t + b n`, `n` la normale : la projection tombe sur
    /// le tronçon (`0 ≤ a ≤ 1`, exact) et `|t × p| = |b| l2` reste sous `h`,
    /// qui dépasse `(w + ½) √l2` — `⌊√((2w + 1)² l2) / 2⌋ + 1`. Les rangées :
    /// `pz = a tz + b tx`, donc `⌊h |tx| / l2⌋` au-delà des bouts. Ce qui
    /// passe le filtre est une SURFACE de la bande cherchée : l'arrondi exact
    /// tranche ensuite, colonne par colonne.
    fn rangees(&self, w: i64, dans: [i64; 4]) -> impl Iterator<Item = (i64, i64, i64)> + '_ {
        let (tx, tz) = (i128::from(self.t.0), i128::from(self.t.1));
        let h = (i128::from(2 * w + 1).pow(2) * self.l2).isqrt() / 2 + 1;
        let mz = (h * tx.abs() / self.l2) as i64;
        // Le rectangle, en coordonnées du tronçon ; PARTOUT y sature.
        let gauche = i128::from(dans[0].saturating_sub(self.a.0));
        let droite = i128::from(dans[1].saturating_sub(self.a.0));
        let debut = (self.t.1.min(0) - mz).max(dans[2].saturating_sub(self.a.1));
        let fin = (self.t.1.max(0) + mz).min(dans[3].saturating_sub(self.a.1));
        (debut..=fin).filter_map(move |pz| {
            let q = i128::from(pz);
            // 0 ≤ p · t ≤ l2, puis −h ≤ t × p ≤ h — l'une des deux est
            // bornée, un tronçon n'est pas un point.
            let (a0, a1) = entre(-q * tz, self.l2 - q * tz, tx);
            let (b0, b1) = entre(tx * q - h, tx * q + h, tz);
            let (lo, hi) = (a0.max(b0).max(gauche), a1.min(b1).min(droite));
            // Une rangée vide ne propose rien : la sauter n'épargne qu'une
            // tuile où rien ne passe. Dans tout le plan, chaque rangée de
            // `debut..=fin` coupe le parallélogramme, donc `lo ≤ hi + 1` —
            // zéro colonne comptée ; dans une tuile, `x0..=x1` ne parcourt
            // rien. Garde de coût, sans effet sur la bande.
            (lo <= hi).then(|| (self.a.1 + pz, self.a.0 + lo as i64, self.a.0 + hi as i64))
        })
    }
}

impl Jointure {
    /// Le coin ne répond qu'au-DELÀ des deux tronçons — passé le bout du
    /// premier, avant le début du second : ce que ni l'un ni l'autre ne
    /// projette. Un virage n'y laisse que son dehors.
    ///
    /// Les inégalités larges ne changeraient RIEN : sur la perpendiculaire au
    /// bout d'un tronçon (`p · u = 0`, ou `p · w = 0`), ce tronçon projette
    /// encore la colonne, à la distance `|p|` arrondie — celle que l'onglet y
    /// rend (le bord prolongé de l'autre est plus près), et celle de
    /// l'arrondi (`rayon_arrondi` est l'arrondi de `|p|`). À égalité, le
    /// tronçon passe AVANT le coin : le coin n'y répondrait jamais.
    fn p_dans_le_coin(&self, x: i64, z: i64) -> Option<(i128, i128)> {
        let p = (i128::from(x - self.v.0), i128::from(z - self.v.1));
        let le_long = |t: (i64, i64)| p.0 * i128::from(t.0) + p.1 * i128::from(t.1);
        (le_long(self.u) > 0 && le_long(self.w) < 0).then_some(p)
    }

    /// L'onglet : le plus loin des deux bords prolongés — le coin carré
    /// d'un rempart. Au plus 120°, le plus loin est toujours au-dehors de
    /// son bord, et la pointe ne passe pas deux fois la largeur. Le plus
    /// loin à la distance EXACTE — de part et d'autre de la bissectrice, la
    /// normale de son côté —, le tronçon qui arrive à égalité.
    fn onglet(&self, x: i64, z: i64) -> Option<Proposition> {
        let p = self.p_dans_le_coin(x, z)?;
        let bord = |t: (i64, i64), l2: i128| {
            Distance::de(i128::from(t.0) * p.1 - i128::from(t.1) * p.0, l2)
        };
        let (du, dw) = (bord(self.u, self.lu), bord(self.w, self.lw));
        let (distance, t) = if du.avant(dw) {
            (dw, self.w)
        } else {
            (du, self.u)
        };
        Some((
            Ecart {
                d: self.signe * distance.bloc as i64,
                normale: (-t.1, t.0),
            },
            distance,
        ))
    }

    /// L'arrondi : la distance au sommet, la règle du cercle.
    fn rond(&self, x: i64, z: i64) -> Option<Proposition> {
        self.p_dans_le_coin(x, z)?;
        let v = (x - self.v.0, z - self.v.1);
        let distance = Distance {
            bloc: rayon_arrondi(v.0, v.1),
            n: u128::from(v.0.unsigned_abs()).pow(2) + u128::from(v.1.unsigned_abs()).pow(2),
            q: 1,
        };
        Some((
            Ecart {
                d: self.signe * distance.bloc as i64,
                normale: (self.signe * v.0, self.signe * v.1),
            },
            distance,
        ))
    }
}

/// Ce qu'un candidat propose à une colonne : son écart, et la distance
/// qui le départage.
type Proposition = (Ecart, Distance);

impl Candidat {
    fn proposer(&self, x: i64, z: i64) -> Option<Proposition> {
        match self {
            Candidat::Troncon(t) => t.proposer(x, z),
            Candidat::Onglet(j) => j.onglet(x, z),
            Candidat::Rond(j) => j.rond(x, z),
        }
    }

    /// Le demi-côté du carré, autour de son sommet, où un coin peut rendre
    /// une distance arrondie d'au plus `w` — c'est-à-dire de moins de
    /// `w + ½`, il n'y a pas d'égalité.
    ///
    /// Un ARRONDI : `dx² + dz² ≤ w² + w < (w + 1)²`, donc `w`. Un ONGLET : sa
    /// pointe est à `(w + ½) / cos(φ / 2)` du sommet pour un virage de `φ`,
    /// et `φ ≤ 120°` la tient sous `2w + 1`, donc `2w` — atteint : un coin
    /// droit en diagonale, `w = 1`, répond en `(0, 2)`.
    fn rayon(&self, w: i64) -> i64 {
        match self {
            Candidat::Onglet(_) => 2 * w,
            _ => w,
        }
    }
}

/// La rangée `z` de la couche `d` d'une ellipse : `(x0, x1)`, ou rien. La
/// règle d'[`ecart_ellipse`], résolue en `X` : `X² ≤ A² (B² − Z²) / B²`.
fn rangee_de_couche(x0: i64, z0: i64, sx: i64, sz: i64, d: i64, z: i64) -> Option<(i64, i64)> {
    let (a, b) = (i128::from(sx + 2 * d), i128::from(sz + 2 * d));
    let gz = i128::from(2 * (z - z0) + 1 - sz);
    if a < 1 || b < 1 || gz * gz > b * b {
        return None;
    }
    let m = (a * a * (b * b - gz * gz) / (b * b)).isqrt() as i64;
    // `|2 (x − x0) + 1 − sx| ≤ m`.
    let debut = (sx - 1 - m).div_euclid(2) + (sx - 1 - m).rem_euclid(2);
    let fin = (sx - 1 + m).div_euclid(2);
    Some((x0 + debut, x0 + fin))
}

impl Champ {
    /// **L'écart de la colonne `(x, z)`**, ou rien si le tracé ne la
    /// couvre pas — au-delà du bout d'une polyligne ouverte, hors de l'angle
    /// d'un arc ou sur son centre, trop loin d'une ellipse.
    ///
    /// Une polyligne rend le candidat le plus PROCHE, à la distance exacte —
    /// à égalité exacte, le premier, dans l'ordre des tronçons puis des
    /// coins.
    pub fn ecart(&self, x: i64, z: i64) -> Option<Ecart> {
        match &self.0 {
            Genre::Polyligne { candidats } => {
                let mut meilleur: Option<Proposition> = None;
                for p in candidats.iter().filter_map(|c| c.proposer(x, z)) {
                    if meilleur.is_none_or(|m| p.1.avant(m.1)) {
                        meilleur = Some(p);
                    }
                }
                meilleur.map(|(e, _)| e)
            }
            Genre::Cercle { centre, rayon, arc } => {
                let v = (x - centre.0, z - centre.1);
                if let Some(a) = arc {
                    if v == (0, 0) || !a.contient([v.0, v.1]) {
                        return None;
                    }
                }
                Some(Ecart {
                    d: rayon_arrondi(v.0, v.1) as i64 - rayon,
                    normale: v,
                })
            }
            Genre::Ellipse { x0, z0, sx, sz } => ecart_ellipse(*x0, *z0, *sx, *sz, x, z),
        }
    }

    /// Combien de SOURCES proposent des colonnes : les candidats d'une
    /// polyligne, l'anneau d'un cercle ou d'une ellipse. Ce que coûte un
    /// [`Champ::ecart`] : la coque y mesure ce qu'un aperçu peut payer.
    pub fn sources(&self) -> usize {
        match &self.0 {
            Genre::Polyligne { candidats } => candidats.len(),
            _ => 1,
        }
    }

    /// **Les rangées `(z, x0, x1)` que la source `i` propose dans `dans`**
    /// pour une bande de `dmin` à `dmax` — toutes les colonnes où elle peut
    /// rendre une distance d'au plus `max(|dmin|, |dmax|)`, rangées par
    /// `(z, x)` et sans se recouvrir.
    ///
    /// Un tronçon : ses rangées exactes ([`Troncon::rangees`]) ; un coin : son
    /// carré ([`Candidat::rayon`]). Un cercle ou une ellipse : l'ANNEAU entre
    /// deux couches, sans une colonne de trop — celles d'au plus `dmax`, moins
    /// celles d'au plus `dmin − 1`, deux morceaux par rangée.
    fn rangees(
        &self,
        i: usize,
        dmin: i64,
        dmax: i64,
        dans: [i64; 4],
    ) -> Box<dyn Iterator<Item = (i64, i64, i64)> + '_> {
        match &self.0 {
            Genre::Polyligne { candidats } => {
                let w = dmin.abs().max(dmax.abs());
                match &candidats[i] {
                    Candidat::Troncon(t) => Box::new(t.rangees(w, dans)),
                    c @ (Candidat::Onglet(j) | Candidat::Rond(j)) => {
                        Box::new(carre(j.v, c.rayon(w), dans))
                    }
                }
            }
            &Genre::Cercle { centre, rayon, .. } => {
                // Un rayon arrondi d'au plus `k` : `dx² + dz² ≤ k (k + 1)`.
                let carre = |k: i64| i128::from(k) * i128::from(k + 1);
                let (dehors, dedans) = (rayon + dmax, rayon + dmin - 1);
                let debut = (-dehors).max(dans[2].saturating_sub(centre.1));
                let fin = dehors.min(dans[3].saturating_sub(centre.1));
                Box::new((debut..=fin).flat_map(move |dz| {
                    let dz2 = i128::from(dz).pow(2);
                    let wo = (carre(dehors) - dz2).isqrt() as i64;
                    let trou = (dedans >= 0 && dz2 <= carre(dedans))
                        .then(|| (carre(dedans) - dz2).isqrt() as i64);
                    let morceaux = match trou {
                        Some(wi) => [Some((-wo, -wi - 1)), Some((wi + 1, wo))],
                        None => [Some((-wo, wo)), None],
                    };
                    let morceaux = morceaux.map(|m| m.map(|(a, b)| (centre.0 + a, centre.0 + b)));
                    rogner(centre.1 + dz, morceaux, dans[0], dans[1])
                }))
            }
            &Genre::Ellipse { x0, z0, sx, sz } => {
                let debut = (z0 - dmax).max(dans[2]);
                let fin = (z0 + sz - 1 + dmax).min(dans[3]);
                Box::new((debut..=fin).flat_map(move |z| {
                    let couche = |d: i64| rangee_de_couche(x0, z0, sx, sz, d, z);
                    // Les couches s'emboîtent : la seconde est un trou dans
                    // la première.
                    let morceaux = match (couche(dmax), couche(dmin - 1)) {
                        (Some((o0, o1)), Some((i0, i1))) => {
                            [Some((o0, i0 - 1)), Some((i1 + 1, o1))]
                        }
                        (Some(o), None) => [Some(o), None],
                        (None, _) => [None, None],
                    };
                    rogner(z, morceaux, dans[0], dans[1])
                }))
            }
        }
    }

    /// **Les tuiles où la bande de `dmin` à `dmax` a des colonnes**, et pour
    /// chacune les sources qui y en proposent — dans l'ordre, puisqu'à
    /// distance égale la première l'emporte. Une tuile est une région : la
    /// pose se fait tuile par tuile ([`Champ::bande_dans`]).
    ///
    /// Rien n'est encore regardé, seulement COMPTÉ, rangée par rangée : au-delà
    /// de `plafond` colonnes, on s'arrête avant d'en regarder une seule, et
    /// l'erreur rend ce qu'on avait compté. Un profil posé loin du tracé, ou
    /// un tracé à travers tout le monde, ne fait pas balayer des milliards de
    /// colonnes — et la tuile suivante sait que le compte tient.
    pub fn tuiles(
        &self,
        dmin: i64,
        dmax: i64,
        plafond: u64,
    ) -> Result<BTreeMap<(i64, i64), BTreeSet<usize>>, u64> {
        let mut vus = 0u64;
        let mut tuiles: BTreeMap<(i64, i64), BTreeSet<usize>> = BTreeMap::new();
        for i in 0..self.sources() {
            for (z, x0, x1) in self.rangees(i, dmin, dmax, PARTOUT) {
                vus = vus.saturating_add((x1 - x0 + 1) as u64);
                if vus > plafond {
                    return Err(vus);
                }
                let tz = z.div_euclid(TUILE);
                for tx in x0.div_euclid(TUILE)..=x1.div_euclid(TUILE) {
                    tuiles.entry((tz, tx)).or_default().insert(i);
                }
            }
        }
        Ok(tuiles)
    }

    /// **Les colonnes de la bande dans la tuile `tuile`**, rangées par
    /// `(z, x)` : exactement celles où [`Champ::ecart`] rend une distance de
    /// `dmin` à `dmax`, avec le même écart — croisé case par case dans
    /// `tests/suivre.rs`. `sources` vient de [`Champ::tuiles`].
    ///
    /// Chaque source propose ses rangées, et la colonne garde la plus
    /// proche, à la distance exacte — à égalité exacte, la première. Une
    /// source plus proche qu'une autre a un arrondi au plus égal, donc au
    /// plus `max(|dmin|, |dmax|)` quand l'autre est dans la bande : elle a
    /// proposé la colonne, et rien de ce que la recherche directe trouverait
    /// ne manque.
    pub fn bande_dans(
        &self,
        dmin: i64,
        dmax: i64,
        tuile: (i64, i64),
        sources: &BTreeSet<usize>,
    ) -> Vec<((i64, i64), Ecart)> {
        let dans = rectangle(tuile);
        let dedans = |e: &Ecart| (dmin..=dmax).contains(&e.d);
        let candidats = match &self.0 {
            Genre::Polyligne { candidats } if sources.len() > 1 => candidats,
            // Seule à proposer des colonnes ici — un cercle, un arc, une
            // ellipse n'en ont qu'une —, une source n'a personne pour les lui
            // disputer, et ses rangées ne se recouvrent pas : pas de carte.
            // Pour une polyligne, garde de coût, sans effet sur le résultat.
            genre => {
                let mut v = Vec::new();
                for &i in sources {
                    for (z, x0, x1) in self.rangees(i, dmin, dmax, dans) {
                        v.extend((x0..=x1).filter_map(|x| {
                            let e = match genre {
                                Genre::Polyligne { candidats } => candidats[i].proposer(x, z)?.0,
                                _ => self.ecart(x, z)?,
                            };
                            dedans(&e).then_some(((x, z), e))
                        }));
                    }
                }
                return v;
            }
        };
        let mut meilleurs: BTreeMap<(i64, i64), Proposition> = BTreeMap::new();
        for &i in sources {
            for (z, x0, x1) in self.rangees(i, dmin, dmax, dans) {
                for x in x0..=x1 {
                    let Some(p) = candidats[i].proposer(x, z) else {
                        continue;
                    };
                    meilleurs
                        .entry((z, x))
                        .and_modify(|m| {
                            if p.1.avant(m.1) {
                                *m = p;
                            }
                        })
                        .or_insert(p);
                }
            }
        }
        meilleurs
            .into_iter()
            .filter(|(_, (e, _))| dedans(e))
            .map(|((z, x), (e, _))| ((x, z), e))
            .collect()
    }
}

/// **L'écart à l'ellipse de la boîte `sx × sz` de coin `(x0, z0)`** : la plus
/// petite couche `d` dont l'ellipse — celle de la boîte agrandie de `d` par
/// côté — contient la colonne.
///
/// En demi-blocs centrés, `X = 2 (x − x0) + 1 − sx`, la couche `d` contient
/// la colonne si `X² B² + Z² A² ≤ A² B²`, avec `A = sx + 2d` et `B = sz +
/// 2d` : la règle de `figure::ellipse` dans sa boîte agrandie, où `X` ne
/// change pas. Les couches s'emboîtent — `A` et `B` croissent —, donc la
/// plus petite se trouve par dichotomie, entre la première qui n'est pas
/// vide et `max(|X|, |Z|)`, qui contient toujours la colonne (`A > 2 |X|`).
/// La normale est le gradient, `(X B², Z A²)`.
fn ecart_ellipse(x0: i64, z0: i64, sx: i64, sz: i64, x: i64, z: i64) -> Option<Ecart> {
    let (gx, gz) = (2 * (x - x0) + 1 - sx, 2 * (z - z0) + 1 - sz);
    // Plus loin que `DISTANCE_MAX` : `A < |X|`, hors de toute couche
    // cherchée.
    if gx.abs() > 2 * DISTANCE_MAX + sx || gz.abs() > 2 * DISTANCE_MAX + sz {
        return None;
    }
    let (gx, gz) = (i128::from(gx), i128::from(gz));
    let dans = |d: i64| {
        let (a, b) = (i128::from(sx + 2 * d), i128::from(sz + 2 * d));
        a >= 1 && b >= 1 && gx * gx * b * b + gz * gz * a * a <= a * a * b * b
    };
    // La première couche qui n'est pas vide : `A ≥ 1` et `B ≥ 1`.
    let premiere = -((sx.min(sz) - 1) / 2);
    let (mut sans, mut avec) = (premiere - 1, gx.abs().max(gz.abs()) as i64);
    while avec - sans > 1 {
        let milieu = sans + (avec - sans) / 2;
        if dans(milieu) {
            avec = milieu;
        } else {
            sans = milieu;
        }
    }
    let (a, b) = (i128::from(sx + 2 * avec), i128::from(sz + 2 * avec));
    Some(Ecart {
        d: avec,
        normale: reduire(gx * b * b, gz * a * a),
    })
}

// ── l'opération ─────────────────────────────────────────────────────────────

/// **Balaie le profil qu'est la sélection le long de `directrice`** : chaque
/// colonne de la bande prend la case du profil à SA distance du tracé, à la
/// même hauteur.
///
/// Le profil se lit comme sa SILHOUETTE, comme celui d'une révolution : à
/// distance et hauteur égales, une case bâtie l'emporte sur l'air, et la
/// première bâtie dans l'ordre YZX sur les suivantes. Une colonne du profil
/// que le tracé ne couvre pas — au-delà du bout d'une polyligne ouverte —
/// ne compte pas ; si AUCUNE ne compte, l'opération le dit plutôt que de ne
/// rien faire en silence. La bande se compte avant d'être regardée — au-delà
/// de [`COLONNES_MAX`] colonnes, elle est refusée, comme un profil si haut
/// qu'une région ne se matérialiserait pas —, puis se pose RÉGION par
/// région : l'arrivée de chacune ne prend que les colonnes que le profil y
/// remplit, un collage chacune, et le tout fait une entrée de journal. Une
/// région qui refuse ses écritures défait celles d'avant.
#[allow(clippy::too_many_arguments)]
pub(crate) fn suivre<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    forme: &Forme,
    directrice: &Directrice,
    pas: Pas,
    interner: &mut Interner,
    regle: &dyn Fn(&str, Transfo) -> Option<String>,
) -> Result<Tour, Erreur> {
    let champ = directrice.champ();
    let pas = Pas { d: [0; 3], ..pas };
    let (presse, pas) = extrait_de_forme(staging, dim, folder, sel, forme, pas, interner)?;
    let (vide, pas) = sauter(pas);
    let air = interner.intern("minecraft:air");
    let ext = Extrait::nouveau(&presse, sel.min, vide);
    let [sx, sy, _] = presse.taille;
    let mut tour = Tour {
        taille: presse.taille,
        ..Tour::default()
    };

    // ── 1. l'écart de chaque colonne du profil qui porte quelque chose
    let ecarts: Vec<Option<Ecart>> = (0..ext.aire())
        .map(|c| {
            ext.pleine[c]
                .then(|| {
                    champ.ecart(
                        i64::from(sel.min.x) + (c % sx as usize) as i64,
                        i64::from(sel.min.z) + (c / sx as usize) as i64,
                    )
                })
                .flatten()
        })
        .collect();
    let Some((dmin, dmax)) = etendue(ecarts.iter().flatten().copied()) else {
        if ext.pleine.contains(&true) {
            return Err(Erreur::Refus {
                operation: "Suivre",
                pourquoi: HORS_DU_TRACE,
            });
        }
        return Ok(tour);
    };

    // ── 2. le plafond, AVANT de regarder la moindre colonne
    let tuiles =
        champ
            .tuiles(dmin, dmax, COLONNES_MAX)
            .map_err(|colonnes| Erreur::TropDeColonnes {
                operation: "Suivre",
                colonnes,
                plafond: COLONNES_MAX,
            })?;
    // Et une région ENTIÈRE, à la hauteur du profil, doit se matérialiser :
    // l'arrivée d'une tuile n'en sort pas. Après la première écriture, plus
    // rien ne peut refuser que l'écriture elle-même.
    let region = BBox::new(
        BlockPos::new(0, sel.min.y, 0),
        BlockPos::new(TUILE as i32 - 1, sel.max.y, TUILE as i32 - 1),
    );
    verifier_materialisable(&region, OCTETS_COPIE)?;

    // ── 3. le profil : une case par (écart, hauteur)
    let mut profil: Vec<Vec<Option<CaseDuProfil>>> =
        vec![vec![None; sy as usize]; (dmax - dmin + 1) as usize];
    for y in 0..sy {
        for (c, e) in ecarts.iter().enumerate() {
            let Some(e) = e else {
                continue;
            };
            let s = ext.etat(c, y);
            if s == vide {
                continue;
            }
            let place = &mut profil[(e.d - dmin) as usize][y as usize];
            // L'air ne tient jamais sa place, comme dans une révolution.
            if place.is_none_or(|p| !p.bati) {
                *place = Some(CaseDuProfil {
                    etat: s,
                    bati: s != air,
                    depuis: e.normale,
                    colonne: c,
                });
            }
        }
    }
    let porte: Vec<bool> = profil
        .iter()
        .map(|couches| couches.iter().any(Option::is_some))
        .collect();

    // ── 4. la pose, région par région : les colonnes de la bande que le
    // profil y remplit, une arrivée, un collage
    let mut tournes = Tournes::nouveau(&presse, vide);
    let mut total = RapportRegion::default();
    for (&tuile, sources) in &tuiles {
        let mut bornes = Bornes::VIDES;
        let carte: Vec<((i64, i64), Ecart)> = champ
            .bande_dans(dmin, dmax, tuile, sources)
            .into_iter()
            // Un écart où le profil ne porte rien n'a rien à recevoir : le
            // garder élargirait l'arrivée pour rien. Garde de coût, sans
            // effet sur ce qui s'écrit.
            .filter(|(_, e)| porte[(e.d - dmin) as usize])
            .inspect(|&((x, z), _)| bornes.prendre(x, z))
            .collect();
        if carte.is_empty() {
            continue;
        }
        // Ni hors des coordonnées — le plafond tient toute colonne de la
        // bande à moins de cent millions de blocs du tracé —, ni trop grosse :
        // une région entière se matérialise, vérifié avant d'écrire.
        let boite = bornes
            .boite(sel)
            .expect("une tuile tient dans les coordonnées et se matérialise");
        let mut arr = Arrivee::vide(&boite, vide);
        for y in 0..sy {
            for &((x, z), e) in &carte {
                let Some(p) = profil[(e.d - dmin) as usize][y as usize] else {
                    continue;
                };
                let d = arr.colonne(x, z);
                let q = quart_entre(p.depuis, e.normale);
                arr.poser(d, y, tournes.etat(q, p.etat, interner, regle));
                // Un coffre posé sur de l'air n'a pas de bloc qui le porte :
                // il ne se répète pas.
                if !p.bati {
                    continue;
                }
                if let Some(ent) = ext.entite(p.colonne, y) {
                    arr.suivre(d, y, ent);
                }
            }
        }
        tour.entites += arr.presse.entites.len();
        match coller(staging, dim, folder, &arr.presse, arr.coin, pas, interner) {
            Ok(r) => total.absorber(r),
            Err(e) => return Err(echouer(staging, &total, e)),
        }
    }
    tour.rapport = total;
    tour.intacts = tournes.intacts.into_iter().collect();
    Ok(tour)
}
