//! **LISSER EN FORMES** — le `//smooth` qui pose des escaliers, des dalles,
//! des quarts de bloc.
//!
//! Le lissage de `relief.rs` moyenne des hauteurs ENTIÈRES : la pente qu'il
//! rend est un escalier de blocs pleins, une marche d'une case tous les
//! quelques blocs. Celui-ci garde la surface FRACTIONNAIRE, puis habille
//! chaque case du bord avec la forme d'une FAMILLE — le bloc plein, ses
//! dalles et ses escaliers, droits ou VERTICAUX, ses quarts de bloc — qui
//! épouse le mieux la surface lisse.
//!
//! ## La règle, en huitièmes
//!
//! Une case coupée en deux dans chaque sens fait huit HUITIÈMES. La surface
//! dit lesquels sont sous elle : un huitième est plein quand la surface passe
//! au-dessus de son MILIEU, lue au centre de son quart de colonne par une
//! interpolation bilinéaire entre les centres des colonnes (poids 9, 3, 3, 1).
//! Chaque forme de la famille a son occupation, DÉRIVÉE du pack
//! (`tf_assets::occupation`, portée par la table des règles) : on pose celle
//! qui diffère de l'occupation visée du moins de huitièmes — à égalité, la
//! moins pleine, puis la première déclarée. Aucune table de formes écrite à
//! la main : la dalle verticale du serveur, son escalier vertical et son
//! quart de bloc s'y rangent comme l'escalier du jeu.
//!
//! Ne sont candidates que les formes qui tiennent DEBOUT : un huitième du
//! haut plein sur un huitième du bas vide (une dalle du haut, un escalier
//! retourné) est un surplomb, qu'aucune surface vue d'en haut ne demande.
//!
//! ## Les escaliers, par la règle du jeu
//!
//! Un escalier droit posé contre un escalier perpendiculaire, le jeu le
//! recalcule en marche intérieure ou extérieure à la première mise à jour
//! (`StairBlock.getStairsShape`). Écrire autre chose que ce qu'il
//! recalculerait, c'est un terrain qui change sous la main du joueur. Les
//! escaliers droits sont donc seuls candidats, et chaque escalier posé prend
//! ensuite la forme que la règle du jeu lui donne parmi les escaliers POSÉS
//! par l'opération — l'escalier vertical du serveur compte comme un voisin,
//! mais garde sa forme droite : on ne connaît pas la règle du serveur pour lui.
//!
//! ## Exact, donc rejouable
//!
//! Les hauteurs sont en VIRGULE FIXE (`UN` = un bloc), moyennées en entiers
//! par division euclidienne comme le lissage d'avant : deux machines rendent
//! le même monde, au bloc près.
//!
//! ## Ce qu'on touche
//!
//! Une colonne ne change qu'entre son ancien dessus et sa nouvelle surface :
//! ce qui passe au-dessus de la surface s'efface, ce qui passe sous elle se
//! remplit du bloc plein de la famille — jamais une grotte sous l'ancien
//! dessus —, et chaque case du bord prend sa forme. Une case entièrement sous
//! la surface garde sa matière, sauf si c'est une forme de la famille (une
//! dalle d'un lissage d'avant, que la surface a recouverte) : elle redevient
//! pleine. La hauteur se RELIT en comptant les formes de la famille pour ce
//! qu'elles remplissent : relisser un terrain déjà lissé ne le fait pas
//! monter d'une demi-case à chaque fois.

use std::collections::HashMap;

use tf_anvil::{Interner, StateId};
use tf_world::coords::{BBox, BlockPos, ChunkPos};
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

use crate::colonnes::{Colonnes, Portee};
use crate::edition::Erreur;
use crate::forme::Forme;
use crate::plan::{Etage, Operation, Rapport};
use crate::renommer::Noms;

/// Un bloc, en virgule fixe.
pub const UN: i64 = 1 << 12;

/// Aucune surface ici : une colonne sans sol ne se lisse pas et n'en tire
/// aucune voisine.
pub const SANS: i64 = i64::MIN;

/// Les huit huitièmes.
pub const PLEINE: u8 = 0xFF;

/// Le bit du huitième `(x, y, z)`, chacun 0 ou 1 — l'ordre YZX, celui de
/// `tf_assets::occupation`.
pub fn bit(x: usize, y: usize, z: usize) -> u8 {
    1 << (y * 4 + z * 2 + x)
}

/// **Une occupation qui tient debout** : aucun huitième du haut plein sur un
/// huitième du bas vide.
pub fn debout(o: u8) -> bool {
    (o >> 4) & !o & 0x0F == 0
}

/// **La hauteur qu'une occupation donne à sa case**, en `UN` : la moyenne de
/// ses quatre quarts de colonne — une demi-case pour un huitième du bas seul,
/// une case entière dès que celui du haut est plein. Pour une forme debout,
/// c'est son nombre de huitièmes sur huit.
pub fn hauteur_de(o: u8) -> i64 {
    let mut h = 0i64;
    for c in 0..4 {
        h += if o & (0x10 << c) != 0 {
            2
        } else if o & (1 << c) != 0 {
            1
        } else {
            0
        };
    }
    h * UN / 8
}

/// **Ce que l'utilisateur demande** : la matière, les formes qu'elle a le
/// droit de prendre, et le lissage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Demande {
    /// Le bloc PLEIN qui comble sous la surface.
    pub matiere: String,
    pub escaliers: bool,
    pub escaliers_verticaux: bool,
    pub dalles: bool,
    pub dalles_verticales: bool,
    pub quarts: bool,
    pub rayon: u32,
    pub passes: u32,
}

/// **Les noms où chercher la forme d'une matière**, dans l'ordre : le nom
/// lui-même, puis sans `_planks`, sans `_block`, sans son `s` final
/// (`stone_bricks` → `stone_brick_stairs`, `oak_planks` → `oak_slab`,
/// `quartz_block` → `quartz_stairs`) ; dans son espace de noms, puis celui du
/// jeu et celui du serveur — le quart de bloc de la pierre du jeu est
/// `minefield:stone_quarter_block`.
pub fn candidats(matiere: &str, suffixe: &str) -> Vec<String> {
    let nom = nom_de(matiere);
    let (ns, chemin) = nom.split_once(':').unwrap_or(("minecraft", nom));
    let mut bases = vec![chemin];
    for fin in ["_planks", "_block", "s"] {
        if let Some(b) = chemin.strip_suffix(fin).filter(|b| !b.is_empty()) {
            bases.push(b);
        }
    }
    let mut espaces = vec![ns];
    for e in ["minecraft", "minefield"] {
        if !espaces.contains(&e) {
            espaces.push(e);
        }
    }
    let mut v: Vec<String> = Vec::new();
    for b in bases {
        for e in &espaces {
            let n = format!("{e}:{b}{suffixe}");
            if !v.contains(&n) {
                v.push(n);
            }
        }
    }
    v
}

/// Les quatre directions horizontales, dans l'ordre horaire.
const FACINGS: [&str; 4] = ["north", "east", "south", "west"];

/// Le pas d'une direction horizontale.
const PAS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Les formes d'un escalier, dans l'ordre de [`Escalier::variantes`].
pub const FORMES_D_ESCALIER: [&str; 5] = [
    "straight",
    "inner_left",
    "inner_right",
    "outer_left",
    "outer_right",
];

/// Ce qu'un escalier posé dit à la règle du jeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escalier {
    /// 0 nord, 1 est, 2 sud, 3 ouest.
    pub facing: u8,
    /// `half=bottom`.
    pub bas: bool,
    /// Le jeu recalcule-t-il sa forme ? Non pour l'escalier VERTICAL du
    /// serveur, dont on ne connaît pas la règle : il reste droit.
    pub regle: bool,
    /// Sa clé sous chaque forme de [`FORMES_D_ESCALIER`], quand le pack la
    /// déclare ; sinon celle de la forme droite.
    pub variantes: [String; 5],
}

/// Une forme que la famille peut poser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormeDeFamille {
    pub cle: String,
    pub occupation: u8,
    pub escalier: Option<Escalier>,
}

/// Ce qu'une famille réunit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Famille {
    /// La clé du bloc plein.
    pub plein: String,
    /// Les formes qu'on peut poser : une par occupation — ni vide, ni pleine,
    /// debout —, dans l'ordre où elles départagent une égalité (dalles,
    /// escaliers, quarts ; puis l'ordre du pack).
    pub formes: Vec<FormeDeFamille>,
    /// Chaque état des blocs de la famille et son occupation, qu'on le pose
    /// ou non : c'est ce qui relit la hauteur d'une surface déjà habillée, et
    /// reconnaît une forme d'un lissage d'avant.
    pub connues: Vec<(String, u8)>,
    /// Les blocs dont une forme au moins sera posée, pour le DIRE :
    /// `("escaliers", "minecraft:stone_stairs")`. Un bloc trouvé dont rien ne
    /// sert — seules ses verticales demandées, et il n'en a pas — n'y est
    /// pas : ce qui manque est dans `absents`.
    pub blocs: Vec<(&'static str, String)>,
    /// Ce qu'on a demandé et que le pack n'a pas.
    pub absents: Vec<&'static str>,
}

/// Le nom d'une clé canonique (`nom|k=v`).
fn nom_de(cle: &str) -> &str {
    cle.split_once('|').map_or(cle, |(n, _)| n)
}

/// La valeur d'une propriété dans une clé canonique.
fn propriete<'a>(cle: &'a str, k: &str) -> Option<&'a str> {
    cle.split_once('|')?
        .1
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .find(|(a, _)| *a == k)
        .map(|(_, v)| v)
}

/// La même clé, une propriété changée — et retriée.
fn avec(cle: &str, k: &str, v: &str) -> String {
    let (nom, props) = cle.split_once('|').unwrap_or((cle, ""));
    let mut paires: Vec<(String, String)> = props
        .split(',')
        .filter_map(|kv| kv.split_once('='))
        .map(|(a, b)| {
            let b = if a == k { v } else { b };
            (a.to_string(), b.to_string())
        })
        .collect();
    tf_anvil::state_key(nom, &mut paires)
}

/// **La famille d'une matière, par ce que le pack déclare.**
///
/// La matière doit REMPLIR sa case : c'est elle qui comble sous la surface.
/// Chaque forme demandée se cherche par [`candidats`] ; une forme que le pack
/// n'a pas est ABSENTE — la famille le dit, l'opération pose ce qui existe.
/// Un refus nomme ce qui manque.
pub fn famille(noms: &dyn Noms, d: &Demande) -> Result<Famille, String> {
    famille_selon(noms, d, false)
}

/// **La famille dans TOUTES ses orientations** — ce qu'une forme habillée au
/// huitième près demande : en plus de ce qui tient debout, les dalles du
/// haut, les escaliers retournés, les quarts de bloc du haut, les formes
/// verticales tournées vers le bas. Les escaliers restent DROITS : leurs
/// coins, c'est la règle du jeu qui les donne, des deux moitiés.
pub fn famille_toutes(noms: &dyn Noms, d: &Demande) -> Result<Famille, String> {
    famille_selon(noms, d, true)
}

fn famille_selon(noms: &dyn Noms, d: &Demande, toutes: bool) -> Result<Famille, String> {
    let nom = nom_de(&d.matiere);
    let Some(etats) = noms.formes(nom) else {
        return Err(format!("« {} » est inconnu du pack", d.matiere));
    };
    // La matière telle que tapée, ou son premier état si elle n'en dit pas.
    let occupation = etats
        .iter()
        .find(|(cle, _)| *cle == d.matiere)
        .or_else(|| etats.first().filter(|_| nom == d.matiere))
        .map(|(_, o)| *o);
    if occupation != Some(PLEINE) {
        return Err(format!(
            "« {} » ne remplit pas sa case : le lissage comble sous la surface avec un bloc \
             PLEIN (de la pierre, pas un escalier)",
            d.matiere
        ));
    }
    let mut f = Famille {
        plein: d.matiere.clone(),
        formes: Vec::new(),
        connues: etats.to_vec(),
        blocs: vec![("plein", nom.to_string())],
        absents: Vec::new(),
    };
    // (genre, suffixe, droites voulues, verticales voulues, nom des verticales)
    let genres: [(&'static str, &str, bool, bool, &'static str); 3] = [
        (
            "dalles",
            "_slab",
            d.dalles,
            d.dalles_verticales,
            "dalles verticales",
        ),
        (
            "escaliers",
            "_stairs",
            d.escaliers,
            d.escaliers_verticaux,
            "escaliers verticaux",
        ),
        ("quarts de bloc", "_quarter_block", d.quarts, false, ""),
    ];
    let mut vues: Vec<u8> = Vec::new();
    for (genre, suffixe, droites, verticales, nom_vert) in genres {
        if !droites && !verticales {
            continue;
        }
        let Some((bloc, etats)) = candidats(nom, suffixe)
            .into_iter()
            .find_map(|c| noms.formes(&c).map(|e| (c, e)))
        else {
            f.absents.push(genre);
            continue;
        };
        for e in etats {
            if !f.connues.contains(e) {
                f.connues.push(e.clone());
            }
        }
        let avant = f.formes.len();
        let escaliers = suffixe == "_stairs";
        let mut verticales_vues = false;
        for (cle, o) in etats {
            let vertical = propriete(cle, "vertical") == Some("true");
            verticales_vues |= vertical;
            let voulue = if vertical { verticales } else { droites };
            let droite = !escaliers || propriete(cle, "shape").is_none_or(|s| s == "straight");
            let tient = toutes || debout(*o);
            if !voulue || !droite || *o == 0 || *o == PLEINE || !tient || vues.contains(o) {
                continue;
            }
            vues.push(*o);
            let escalier = if escaliers {
                escalier_de(cle, !vertical, etats)
            } else {
                None
            };
            f.formes.push(FormeDeFamille {
                cle: cle.clone(),
                occupation: *o,
                escalier,
            });
        }
        if f.formes.len() > avant {
            f.blocs.push((genre, bloc));
        }
        if verticales && !verticales_vues {
            f.absents.push(nom_vert);
        }
    }
    Ok(f)
}

/// Ce qu'un escalier dit à la règle du jeu, lu sur sa clé.
fn escalier_de(cle: &str, regle: bool, etats: &[(String, u8)]) -> Option<Escalier> {
    let facing = FACINGS
        .iter()
        .position(|f| Some(*f) == propriete(cle, "facing"))? as u8;
    let bas = propriete(cle, "half")? == "bottom";
    let variantes = FORMES_D_ESCALIER.map(|forme| {
        let k = avec(cle, "shape", forme);
        if etats.iter().any(|(c, _)| *c == k) {
            k
        } else {
            cle.to_string()
        }
    });
    Some(Escalier {
        facing,
        bas,
        regle,
        variantes,
    })
}

/// **La forme d'un escalier, par la règle du jeu**
/// (`StairBlock.getStairsShape`) : devant, un escalier de même moitié et
/// perpendiculaire fait une marche EXTÉRIEURE ; sinon derrière, une marche
/// INTÉRIEURE ; sinon droite. `peut` est le `canTakeShape` du jeu.
/// `escalier_en` dit l'escalier que l'opération pose en une case —
/// `(facing, du bas)` —, lu sur ce qu'elle pose, chunk voisin compris. Rend
/// le rang dans [`FORMES_D_ESCALIER`]. Une seule règle pour tout ce qui pose
/// des escaliers en formes.
pub fn forme_d_escalier(
    escalier_en: &dyn Fn(i32, i32, i32) -> Option<(u8, bool)>,
    (x, y, z): (i32, i32, i32),
    f: u8,
    bas: bool,
) -> usize {
    let (dx, dz) = PAS[f as usize];
    let meme_axe = |a: u8| a % 2 == f % 2;
    let antihoraire = (f + 3) % 4;
    let peut = |cote: u8| {
        let (cx, cz) = PAS[cote as usize];
        escalier_en(x + cx, y, z + cz) != Some((f, bas))
    };
    if let Some((d1, b1)) = escalier_en(x + dx, y, z + dz) {
        if b1 == bas && !meme_axe(d1) && peut((d1 + 2) % 4) {
            return if d1 == antihoraire { 3 } else { 4 };
        }
    }
    if let Some((d2, b2)) = escalier_en(x - dx, y, z - dz) {
        if b2 == bas && !meme_axe(d2) && peut(d2) {
            return if d2 == antihoraire { 1 } else { 2 };
        }
    }
    0
}

/// Ce qu'une case reçoit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choix {
    Vide,
    Plein,
    Forme(usize),
}

/// **La forme la plus proche d'une occupation visée** : le moins de
/// huitièmes différents ; à égalité, la MOINS pleine — une miette de surface
/// ne mérite pas un bloc —, puis la première des formes.
pub fn choisir(visee: u8, formes: &[u8]) -> Choix {
    let ecart = |o: u8| (o ^ visee).count_ones();
    let mut meilleur = (ecart(0), 0u32, Choix::Vide);
    for (i, &o) in formes.iter().enumerate() {
        let c = (ecart(o), o.count_ones());
        if c < (meilleur.0, meilleur.1) {
            meilleur = (c.0, c.1, Choix::Forme(i));
        }
    }
    if (ecart(PLEINE), 8) < (meilleur.0, meilleur.1) {
        meilleur = (ecart(PLEINE), 8, Choix::Plein);
    }
    meilleur.2
}

/// **La forme la plus proche qui COUVRE le plus** : le moins de huitièmes
/// différents ; à égalité, la PLUS pleine — celle qui laisse le moins de
/// huitièmes voulus dehors —, puis la première. Ce que l'habilleur prend
/// pour une case qui perdait un huitième.
pub fn choisir_couvrant(visee: u8, formes: &[u8]) -> Choix {
    let ecart = |o: u8| (o ^ visee).count_ones();
    let mut meilleur = (ecart(0), 0u32, Choix::Vide);
    for (i, &o) in formes.iter().enumerate() {
        let c = (ecart(o), o.count_ones());
        if c.0 < meilleur.0 || (c.0 == meilleur.0 && c.1 > meilleur.1) {
            meilleur = (c.0, c.1, Choix::Forme(i));
        }
    }
    if ecart(PLEINE) <= meilleur.0 {
        meilleur.2 = Choix::Plein;
    }
    meilleur.2
}

/// **Une surface en virgule fixe** : la hauteur du DESSUS de chaque colonne
/// (le plan sur lequel on marche), en `UN` par bloc, coordonnées monde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    pub x0: i32,
    pub z0: i32,
    pub largeur: u32,
    pub profondeur: u32,
    /// Une hauteur par colonne, en `z * largeur + x` ; [`SANS`] sans sol.
    pub s: Vec<i64>,
}

impl Surface {
    pub fn vide(x0: i32, z0: i32, largeur: u32, profondeur: u32) -> Surface {
        Surface {
            x0,
            z0,
            largeur,
            profondeur,
            s: vec![SANS; largeur as usize * profondeur as usize],
        }
    }

    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (dx, dz) = (x as i64 - self.x0 as i64, z as i64 - self.z0 as i64);
        if dx < 0 || dz < 0 || dx >= self.largeur as i64 || dz >= self.profondeur as i64 {
            return None;
        }
        Some(dz as usize * self.largeur as usize + dx as usize)
    }

    /// La hauteur d'une colonne, `None` hors de la carte ou sans sol.
    pub fn get(&self, x: i32, z: i32) -> Option<i64> {
        self.index(x, z).map(|i| self.s[i]).filter(|v| *v != SANS)
    }

    pub fn set(&mut self, x: i32, z: i32, v: i64) {
        if let Some(i) = self.index(x, z) {
            self.s[i] = v;
        }
    }

    /// **La surface moyennée** sur un carré de rayon `rayon`, `passes` fois.
    /// Une colonne sans sol ne participe ni ne reçoit ; la division est
    /// EUCLIDIENNE, comme celle du lissage d'avant — une hauteur négative est
    /// la norme depuis 1.18.
    pub fn lissee(&self, rayon: u32, passes: u32) -> Surface {
        let mut out = self.clone();
        let r = rayon as i64;
        if r == 0 {
            return out;
        }
        let (w, d) = (self.largeur as i64, self.profondeur as i64);
        for _ in 0..passes {
            let source = out.clone();
            for z in 0..d {
                for x in 0..w {
                    let i = (z * w + x) as usize;
                    if source.s[i] == SANS {
                        continue;
                    }
                    let (mut somme, mut n) = (0i64, 0i64);
                    for vz in (z - r).max(0)..=(z + r).min(d - 1) {
                        for vx in (x - r).max(0)..=(x + r).min(w - 1) {
                            let v = source.s[(vz * w + vx) as usize];
                            if v != SANS {
                                somme += v;
                                n += 1;
                            }
                        }
                    }
                    out.s[i] = somme.div_euclid(n);
                }
            }
        }
        out
    }

    /// **La surface au centre des quatre quarts de la colonne**, multipliée
    /// par 16 — l'interpolation bilinéaire entre les centres des colonnes :
    /// poids 9 pour la sienne, 3 pour chacune des deux voisines du côté du
    /// quart, 1 pour la diagonale. Une voisine sans sol ou hors de la carte
    /// prend la hauteur de la colonne : le bord ne s'effondre pas. Ordre :
    /// `(x, z)` = (0,0), (1,0), (0,1), (1,1). `None` sans sol.
    pub fn quarts(&self, x: i32, z: i32) -> Option<[i64; 4]> {
        let centre = self.get(x, z)?;
        let h = |a: i32, b: i32| self.get(a, b).unwrap_or(centre);
        let mut q = [0i64; 4];
        for (i, v) in q.iter_mut().enumerate() {
            let dx = if i & 1 == 1 { 1 } else { -1 };
            let dz = if i & 2 == 2 { 1 } else { -1 };
            *v = 9 * centre + 3 * h(x + dx, z) + 3 * h(x, z + dz) + h(x + dx, z + dz);
        }
        Some(q)
    }
}

/// **L'occupation visée de la case de hauteur `y`**, d'après les quarts de
/// sa colonne : un huitième du bas est plein quand la surface passe
/// STRICTEMENT au-dessus de `y + ¼` — elle le remplit alors à plus de
/// moitié —, un du haut au-dessus de `y + ¾`. Sur le seuil pile, le huitième
/// est à moitié plein : à égalité, la case la MOINS pleine, comme
/// [`choisir`]. C'est ce qui fait d'une rampe à 45° un escalier — elle passe
/// exactement sur les seuils —, au lieu d'un bloc plein coiffé d'un quart.
pub fn occupation_visee(quarts: &[i64; 4], y: i32) -> u8 {
    let base = 16 * (y as i64) * UN;
    let mut m = 0u8;
    for (i, &q) in quarts.iter().enumerate() {
        let (ox, oz) = (i & 1, i >> 1);
        if q > base + 4 * UN {
            m |= bit(ox, 0, oz);
        }
        if q > base + 12 * UN {
            m |= bit(ox, 1, oz);
        }
    }
    m
}

/// **Relève la surface** d'une boîte : le dessus de chaque colonne — sa
/// première case qui n'est pas de l'air, de haut en bas —, une forme de la
/// famille comptée pour ce qu'elle remplit (une dalle du bas : une
/// demi-case), un état de la famille qui ne remplit rien sauté comme l'air.
pub fn relever_surface<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    boite: &BBox,
    airs: &[StateId],
    connues: &HashMap<StateId, u8>,
    interner: &mut Interner,
) -> Result<Surface, Erreur> {
    let (sx, _, sz) = boite.size();
    let mut surface = Surface::vide(boite.min.x, boite.min.z, sx, sz);
    let extrait = crate::edition::copier_blocs(staging, dim, folder, boite, interner)?;
    let [ex, ey, ez] = extrait.taille;
    for z in 0..ez {
        for x in 0..ex {
            for y in (0..ey).rev() {
                let Some(id) = extrait.get(x, y, z) else {
                    continue;
                };
                if airs.contains(&id) || connues.get(&id) == Some(&0) {
                    continue;
                }
                let rempli = connues.get(&id).map_or(UN, |o| hauteur_de(*o));
                let y_monde = boite.min.y as i64 + y as i64;
                surface.set(
                    boite.min.x + x as i32,
                    boite.min.z + z as i32,
                    y_monde * UN + rempli,
                );
                break;
            }
        }
    }
    Ok(surface)
}

/// Un escalier prêt à poser : ce que la règle du jeu lit de lui, et son état
/// sous chacune des formes de [`FORMES_D_ESCALIER`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EscalierPose {
    pub facing: u8,
    pub bas: bool,
    /// Le jeu recalcule-t-il sa forme ?
    pub regle: bool,
    pub etats: [StateId; 5],
}

/// Une forme prête à poser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Posee {
    pub id: StateId,
    pub escalier: Option<EscalierPose>,
}

/// **Une famille prête à poser** : ses états internés dans la table du fil
/// — ce que l'écrivain compare et pose. Le lissage, le relief et le chemin
/// en formes la préparent par la même fonction : une seule lecture de la
/// famille, donc une seule façon de la poser.
pub struct Pret {
    pub airs: [StateId; 3],
    pub connues: HashMap<StateId, u8>,
    pub posees: Vec<Posee>,
    pub masques: Vec<u8>,
    pub plein: StateId,
}

/// Interne la famille dans la table du fil.
pub fn preparer(fam: &Famille, interner: &mut Interner) -> Pret {
    let airs = crate::catalogue::AIRS.map(|a| interner.intern(a));
    let connues = fam
        .connues
        .iter()
        .map(|(cle, o)| (interner.intern(cle), *o))
        .collect();
    let posees = fam
        .formes
        .iter()
        .map(|f| Posee {
            id: interner.intern(&f.cle),
            escalier: f.escalier.as_ref().map(|e| EscalierPose {
                facing: e.facing,
                bas: e.bas,
                regle: e.regle,
                etats: [0, 1, 2, 3, 4].map(|i| interner.intern(&e.variantes[i])),
            }),
        })
        .collect();
    Pret {
        airs,
        connues,
        posees,
        masques: fam.formes.iter().map(|f| f.occupation).collect(),
        plein: interner.intern(&fam.plein),
    }
}

impl Pret {
    /// L'écrivain de cette famille, pour cette surface voulue.
    pub fn ecrivain<'a>(
        &'a self,
        surface: &'a Surface,
        vide: StateId,
        compter: bool,
        forme: &'a Forme,
    ) -> LissageEnFormes<'a> {
        LissageEnFormes {
            surface,
            plein: self.plein,
            formes: &self.posees,
            masques: &self.masques,
            connues: &self.connues,
            airs: self.airs,
            vide,
            compter,
            forme,
        }
    }
}

/// **Les cases qu'un relief en formes a le droit d'écrire**, et leur boîte :
/// dans chaque colonne de la sélection dont la surface voulue diffère de la
/// surface lue — hors de l'emprise, la voulue EST la lue —, de la case de
/// la plus haute des deux surfaces à celle de la plus basse, et une de plus
/// dessous : une forme empilée sous le dessus, que la surface recouvre,
/// redevient pleine. Rien au-dessus : contre un voisin plus haut, la colonne
/// ne grimpe pas. Une règle PAR
/// COLONNE, jamais l'union des autres : au bord d'un ravin, les quarts d'une
/// colonne lisent la voisine du fond, et une boîte commune laisserait
/// l'écrivain creuser la berge de plusieurs blocs selon ce qu'il y a
/// ailleurs. `None` : rien ne change, rien à décoder.
pub fn cases_des_changements(
    lue: &Surface,
    voulue: &Surface,
    sel: &BBox,
) -> Option<(BBox, crate::ensemble::Ensemble)> {
    // La case qui porte une hauteur `s` est celle qui contient son dernier
    // huitième : `(s − 1) / UN`, à la division plancher.
    let case = |s: i64| (s - 1).div_euclid(UN);
    let mut e = crate::ensemble::Ensemble::new();
    let mut b: Option<BBox> = None;
    for z in sel.min.z..=sel.max.z {
        for x in sel.min.x..=sel.max.x {
            let (Some(a), Some(v)) = (lue.get(x, z), voulue.get(x, z)) else {
                continue;
            };
            if a == v {
                continue;
            }
            let bas = (case(a.min(v)) - 1).max(sel.min.y as i64) as i32;
            let haut = case(a.max(v)).min(sel.max.y as i64) as i32;
            if bas > haut {
                continue;
            }
            for y in bas..=haut {
                e.inserer(BlockPos::new(x, y, z));
            }
            for p in [BlockPos::new(x, bas, z), BlockPos::new(x, haut, z)] {
                match b.as_mut() {
                    Some(b) => b.extend(p),
                    None => b = Some(BBox::single(p)),
                }
            }
        }
    }
    b.map(|b| (b, e))
}

/// **L'opération** : elle applique une surface déjà lissée, colonne par
/// colonne.
pub struct LissageEnFormes<'a> {
    /// La surface voulue, une colonne de marge comprise : les quarts d'une
    /// colonne du bord lisent leurs voisines.
    pub surface: &'a Surface,
    pub plein: StateId,
    /// Les formes qu'on pose.
    pub formes: &'a [Posee],
    /// Leurs occupations, dans le même ordre : ce que [`choisir`] compare.
    pub masques: &'a [u8],
    /// Chaque état de la famille et son occupation.
    pub connues: &'a HashMap<StateId, u8>,
    pub airs: [StateId; 3],
    /// Ce qu'on pose en effaçant.
    pub vide: StateId,
    pub compter: bool,
    /// Où l'on a le droit d'écrire ; la surface, elle, se calcule sur toute
    /// la sélection.
    pub forme: &'a Forme,
}

impl LissageEnFormes<'_> {
    /// De l'air, ou un état de la famille qui ne remplit rien.
    fn vide_ici(&self, id: StateId) -> bool {
        self.airs.contains(&id) || self.connues.get(&id) == Some(&0)
    }

    /// Une forme de la famille — ni vide, ni pleine.
    fn partielle(&self, id: StateId) -> bool {
        self.connues
            .get(&id)
            .is_some_and(|o| *o != 0 && *o != PLEINE)
    }

    /// **La forme que l'opération pose en `(x, y, z)`**, s'il y en a une —
    /// une fonction de la SURFACE seule, donc lisible d'une colonne voisine,
    /// chunk voisin compris. C'est ce que la règle des escaliers interroge.
    fn forme_en(&self, sel: &BBox, x: i32, y: i32, z: i32) -> Option<usize> {
        if !sel.contains(BlockPos { x, y, z }) || !self.forme.contient(x, y, z) {
            return None;
        }
        let q = self.surface.quarts(x, z)?;
        match occupation_visee(&q, y) {
            0 | PLEINE => None,
            v => match choisir(v, self.masques) {
                Choix::Forme(i) => Some(i),
                _ => None,
            },
        }
    }

    /// L'escalier que l'opération pose en `(x, y, z)` : `(facing, bas)`.
    fn escalier_en(&self, sel: &BBox, x: i32, y: i32, z: i32) -> Option<(u8, bool)> {
        let i = self.forme_en(sel, x, y, z)?;
        self.formes[i].escalier.map(|e| (e.facing, e.bas))
    }

    /// **La forme d'un escalier, par la règle du jeu**
    /// (`StairBlock.getStairsShape`) : devant, un escalier de même moitié et
    /// perpendiculaire fait une marche EXTÉRIEURE ; sinon derrière, une
    /// marche INTÉRIEURE ; sinon droite. `peut` est le `canTakeShape` du jeu.
    /// Rend le rang dans [`FORMES_D_ESCALIER`].
    fn forme_d_escalier(&self, sel: &BBox, case: (i32, i32, i32), f: u8, bas: bool) -> usize {
        forme_d_escalier(&|x, y, z| self.escalier_en(sel, x, y, z), case, f, bas)
    }

    /// Ce que la case doit devenir — `None` : rien à y changer.
    fn cible(
        &self,
        sel: &BBox,
        case: (i32, i32, i32),
        visee: u8,
        actuel: StateId,
        au_dessus_du_dessus: bool,
    ) -> Option<StateId> {
        let vide = self.vide_ici(actuel);
        let choix = match visee {
            PLEINE => {
                return (vide && au_dessus_du_dessus || self.partielle(actuel))
                    .then_some(self.plein)
            }
            0 => Choix::Vide,
            v => choisir(v, self.masques),
        };
        match choix {
            Choix::Vide => (!self.airs.contains(&actuel)).then_some(self.vide),
            Choix::Plein => (vide || self.partielle(actuel)).then_some(self.plein),
            Choix::Forme(i) => Some(match self.formes[i].escalier {
                Some(e) if e.regle => e.etats[self.forme_d_escalier(sel, case, e.facing, e.bas)],
                _ => self.formes[i].id,
            }),
        }
    }
}

impl Operation for LissageEnFormes<'_> {
    fn appliquer(
        &self,
        _s: &mut tf_anvil::Section,
        _sel: &BBox,
        _p: tf_world::coords::SectionPos,
    ) -> Rapport {
        unreachable!("le lissage en formes travaille par colonne")
    }

    fn compte(&self) -> bool {
        self.compter
    }

    fn portee(&self) -> Portee {
        Portee::Colonne
    }

    fn appliquer_colonnes(&self, c: &mut Colonnes, sel: &BBox, chunk: ChunkPos) -> Rapport {
        let Some((cy0, cy1)) = c.bornes_y() else {
            return Rapport::RIEN;
        };
        let y0 = sel.min.y.max(cy0);
        let y1 = sel.max.y.min(cy1);
        if y0 > y1 {
            return Rapport::RIEN;
        }
        let (cx, cz) = (chunk.x * 16, chunk.z * 16);
        let (x0, x1) = (sel.min.x.max(cx), sel.max.x.min(cx + 15));
        let (z0, z1) = (sel.min.z.max(cz), sel.max.z.min(cz + 15));
        let mut ecrits = 0u64;
        let mut bornes: Option<BBox> = None;
        for wz in z0..=z1 {
            for wx in x0..=x1 {
                let Some(quarts) = self.surface.quarts(wx, wz) else {
                    continue;
                };
                let (lx, lz) = ((wx - cx) as usize, (wz - cz) as usize);
                let Some(dessus) = (y0..=y1)
                    .rev()
                    .find(|&wy| c.get(lx, wy, lz).is_some_and(|id| !self.vide_ici(id)))
                else {
                    continue;
                };
                // Le bas de l'ancien habillage : les formes de la famille
                // empilées sous le dessus, qu'une surface qui monte recouvre.
                let mut fond = dessus;
                while fond > y0 && c.get(lx, fond, lz).is_some_and(|id| self.partielle(id)) {
                    fond -= 1;
                }
                let (qmin, qmax) = (
                    quarts.iter().copied().min().unwrap_or(0),
                    quarts.iter().copied().max().unwrap_or(0),
                );
                // Pleines jusqu'à `plein_max`, vides à partir de `vide_min` ;
                // entre les deux, le bord.
                let plein_max = (qmin - 12 * UN).div_euclid(16 * UN);
                let vide_min = (qmax - 4 * UN).div_euclid(16 * UN) + 1;
                let bas = (plein_max + 1).min(fond as i64).max(y0 as i64);
                let haut = (vide_min - 1).max(dessus as i64).min(y1 as i64);
                for wy in bas..=haut {
                    let wy = wy as i32;
                    if !self.forme.contient(wx, wy, wz) {
                        continue;
                    }
                    let Some(actuel) = c.get(lx, wy, lz) else {
                        continue;
                    };
                    let visee = occupation_visee(&quarts, wy);
                    let Some(id) = self.cible(sel, (wx, wy, wz), visee, actuel, wy > dessus) else {
                        continue;
                    };
                    if c.set(lx, wy, lz, id) {
                        ecrits += 1;
                        let p = BlockPos {
                            x: wx,
                            y: wy,
                            z: wz,
                        };
                        match bornes.as_mut() {
                            Some(b) => b.extend(p),
                            None => bornes = Some(BBox::single(p)),
                        }
                    }
                }
            }
        }
        Rapport {
            etage: if ecrits == 0 {
                Etage::Rien
            } else {
                Etage::Bloc
            },
            blocs: self.compter.then_some(ecrits),
            bornes,
        }
    }
}

/// **L'habilleur au huitième près** : ce que chaque case du bord porte —
/// rien, le plein, ou une forme de la famille sous la variante que la règle
/// du jeu donne à un escalier —, choisi pour qu'AUCUN huitième demandé ne se
/// perde. D'abord la forme la plus proche (à égalité la moins pleine : une
/// miette de surface ne mérite pas un bloc) ; puis, pour chaque case dont la
/// forme posée — escalier tourné compris — laisse un huitième dehors, la
/// plus proche qui COUVRE à égalité ; puis le bloc plein. Une case montée
/// de cran peut changer la forme des escaliers voisins : on recommence tant
/// qu'une case perd un huitième. Les crans ne font que monter et le plein
/// couvre tout : c'est fini, et étanche — un toit, une coque, un tube n'ont
/// pas de trou.
pub struct Habilleur<'a> {
    huitiemes: &'a crate::huitiemes::Huitiemes,
    famille: &'a Famille,
    masques: Vec<u8>,
    /// L'occupation de chaque forme sous chaque variante d'escalier.
    occupations: Vec<[u8; 5]>,
    /// Le cran de chaque case qui a dû monter (0 sinon).
    crans: HashMap<BlockPos, u8>,
}

/// Ce qu'une case porte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Porte {
    Vide,
    Plein,
    /// La forme `i` de la famille, sous la variante `v` de
    /// [`FORMES_D_ESCALIER`] (0 : droite, ou pas un escalier).
    Forme(usize, usize),
}

impl<'a> Habilleur<'a> {
    pub fn nouveau(huitiemes: &'a crate::huitiemes::Huitiemes, famille: &'a Famille) -> Self {
        let connues: HashMap<&str, u8> = famille
            .connues
            .iter()
            .map(|(c, o)| (c.as_str(), *o))
            .collect();
        let occupations = famille
            .formes
            .iter()
            .map(|f| match &f.escalier {
                Some(e) if e.regle => e
                    .variantes
                    .each_ref()
                    .map(|k| *connues.get(k.as_str()).unwrap_or(&f.occupation)),
                _ => [f.occupation; 5],
            })
            .collect();
        let mut h = Habilleur {
            huitiemes,
            famille,
            masques: famille.formes.iter().map(|f| f.occupation).collect(),
            occupations,
            crans: HashMap::new(),
        };
        loop {
            let monter: Vec<BlockPos> = huitiemes
                .bord()
                .filter(|&(p, m)| {
                    m & !h.occupation(h.porte(p)) != 0 && h.crans.get(&p).copied().unwrap_or(0) < 2
                })
                .map(|(p, _)| p)
                .collect();
            if monter.is_empty() {
                break;
            }
            for p in monter {
                *h.crans.entry(p).or_insert(0) += 1;
            }
        }
        h
    }

    fn choix(&self, p: BlockPos) -> Choix {
        match (
            self.huitiemes.masque(p),
            self.crans.get(&p).copied().unwrap_or(0),
        ) {
            (0, _) => Choix::Vide,
            (PLEINE, _) | (_, 2..) => Choix::Plein,
            (m, 1) => choisir_couvrant(m, &self.masques),
            (m, _) => choisir(m, &self.masques),
        }
    }

    fn escalier_en(&self, x: i32, y: i32, z: i32) -> Option<(u8, bool)> {
        match self.choix(BlockPos { x, y, z }) {
            Choix::Forme(i) => self.famille.formes[i]
                .escalier
                .as_ref()
                .map(|e| (e.facing, e.bas)),
            _ => None,
        }
    }

    /// Ce que la case porte, escalier tourné par la règle du jeu.
    pub fn porte(&self, p: BlockPos) -> Porte {
        match self.choix(p) {
            Choix::Vide => Porte::Vide,
            Choix::Plein => Porte::Plein,
            Choix::Forme(i) => match &self.famille.formes[i].escalier {
                Some(e) if e.regle => {
                    let en = |x, y, z| self.escalier_en(x, y, z);
                    Porte::Forme(i, forme_d_escalier(&en, (p.x, p.y, p.z), e.facing, e.bas))
                }
                _ => Porte::Forme(i, 0),
            },
        }
    }

    /// Les huitièmes qu'une case porte.
    pub fn occupation(&self, porte: Porte) -> u8 {
        match porte {
            Porte::Vide => 0,
            Porte::Plein => PLEINE,
            Porte::Forme(i, v) => self.occupations[i][v],
        }
    }

    /// La clé de bloc de ce qu'une case porte — `None` : rien.
    pub fn cle(&self, porte: Porte) -> Option<&str> {
        match porte {
            Porte::Vide => None,
            Porte::Plein => Some(&self.famille.plein),
            Porte::Forme(i, v) => Some(match &self.famille.formes[i].escalier {
                Some(e) if e.regle => &e.variantes[v],
                _ => &self.famille.formes[i].cle,
            }),
        }
    }

    pub fn huitiemes(&self) -> &crate::huitiemes::Huitiemes {
        self.huitiemes
    }
}

/// **Ce qu'un [`Habilleur`] écrit dans le monde** — l'opération de « Poser
/// en formes » au huitième près.
pub struct HabitEnHuitiemes<'a> {
    pub habilleur: &'a Habilleur<'a>,
    pub pret: &'a Pret,
    pub garder: bool,
    pub compter: bool,
}

impl HabitEnHuitiemes<'_> {
    /// L'état que la case doit porter — `None` : elle reste vide.
    pub fn cible(&self, x: i32, y: i32, z: i32) -> Option<StateId> {
        match self.habilleur.porte(BlockPos { x, y, z }) {
            Porte::Vide => None,
            Porte::Plein => Some(self.pret.plein),
            Porte::Forme(i, v) => Some(match self.pret.posees[i].escalier {
                Some(e) if e.regle => e.etats[v],
                _ => self.pret.posees[i].id,
            }),
        }
    }
}

impl Operation for HabitEnHuitiemes<'_> {
    fn appliquer(
        &self,
        section: &mut tf_anvil::Section,
        sel: &BBox,
        pos: tf_world::coords::SectionPos,
    ) -> Rapport {
        let Some(bits) = self.habilleur.huitiemes().cases().bits(pos) else {
            return Rapport::RIEN;
        };
        let base = pos.min_block();
        let mut idx = section.unpack();
        let mut voulus: Vec<(usize, StateId)> = Vec::new();
        for i in 0..4096usize {
            if !bits.get(i) {
                continue;
            }
            let (x, y, z) = (
                base.x + (i & 15) as i32,
                base.y + (i >> 8) as i32,
                base.z + ((i >> 4) & 15) as i32,
            );
            if !sel.contains(BlockPos { x, y, z }) {
                continue;
            }
            let Some(id) = self.cible(x, y, z) else {
                continue;
            };
            let actuel = section.palette.get(idx[i] as usize).copied();
            if actuel == Some(id) {
                continue;
            }
            if self.garder && !actuel.is_some_and(|a| self.pret.airs.contains(&a)) {
                continue;
            }
            voulus.push((i, id));
        }
        if voulus.is_empty() {
            return Rapport::RIEN;
        }
        let mut bornes: Option<BBox> = None;
        for &(i, id) in &voulus {
            let j = match section.palette.iter().position(|&e| e == id) {
                Some(j) => j,
                None => {
                    section.palette.push(id);
                    section.palette.len() - 1
                }
            };
            idx[i] = j as u16;
            let p = BlockPos {
                x: base.x + (i & 15) as i32,
                y: base.y + (i >> 8) as i32,
                z: base.z + ((i >> 4) & 15) as i32,
            };
            match bornes.as_mut() {
                Some(b) => b.extend(p),
                None => bornes = Some(BBox::single(p)),
            }
        }
        section.repack(&idx);
        Rapport {
            etage: Etage::Bloc,
            blocs: self.compter.then_some(voulus.len() as u64),
            bornes,
        }
    }

    fn compte(&self) -> bool {
        self.compter
    }
}

/// **Ce qu'une famille lit du pack, FIGÉ** : les blocs que [`famille`]
/// consulte pour une matière — elle-même, puis la dalle, l'escalier et le
/// quart de bloc qu'il lui trouve —, chacun avec ses états et leur
/// occupation, dans l'ordre du pack. C'est une [`Noms`] à lui seul : la
/// famille se re-dérive DESSUS par la même fonction, au bit près, sans le
/// pack. Ce qu'un TYPE d'élément garde : son rendu doit se rejouer tel qu'il
/// a été écrit, même quand le pack change ou manque.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FamilleFigee {
    pub blocs: Vec<(String, Vec<(String, u8)>)>,
}

impl FamilleFigee {
    /// Ce que la famille de `matiere` lit dans `noms`, toutes les formes
    /// demandées : une demande plus étroite n'en lit qu'une partie. Vide si
    /// le pack ne connaît pas la matière.
    pub fn depuis(noms: &dyn Noms, matiere: &str) -> FamilleFigee {
        struct Releve<'a> {
            noms: &'a dyn Noms,
            vus: std::sync::Mutex<FamilleFigee>,
        }
        impl Noms for Releve<'_> {
            fn declarees(&self, nom: &str) -> Option<&tf_blocks::Declarees> {
                self.noms.declarees(nom)
            }
            fn formes(&self, nom: &str) -> Option<&[(String, u8)]> {
                let e = self.noms.formes(nom)?;
                let mut vus = self.vus.lock().unwrap_or_else(|p| p.into_inner());
                if !vus.blocs.iter().any(|(n, _)| n == nom) {
                    vus.blocs.push((nom.to_string(), e.to_vec()));
                }
                Some(e)
            }
        }
        let r = Releve {
            noms,
            vus: Default::default(),
        };
        let _ = famille_toutes(&r, &Demande::toute(matiere));
        r.vus.into_inner().unwrap_or_else(|p| p.into_inner())
    }

    /// Est-ce la famille de `matiere` ? Son premier bloc est la matière.
    pub fn est_celle_de(&self, matiere: &str) -> bool {
        self.blocs
            .first()
            .is_some_and(|(n, _)| n == nom_de(matiere))
    }
}

impl Noms for FamilleFigee {
    fn declarees(&self, _nom: &str) -> Option<&tf_blocks::Declarees> {
        None
    }

    fn formes(&self, nom: &str) -> Option<&[(String, u8)]> {
        self.blocs
            .iter()
            .find(|(n, _)| n == nom)
            .map(|(_, e)| e.as_slice())
    }
}

impl Demande {
    /// Toutes les formes de la matière, sans lissage.
    pub fn toute(matiere: &str) -> Demande {
        Demande {
            matiere: matiere.to_string(),
            escaliers: true,
            escaliers_verticaux: true,
            dalles: true,
            dalles_verticales: true,
            quarts: true,
            rayon: 0,
            passes: 0,
        }
    }
}

/// **L'habit au huitième près, par CLÉ de bloc** — le même choix que
/// [`HabitEnHuitiemes`] et la même règle du jeu pour les escaliers, rendu en
/// couches : ce que dessine un élément typé, qui n'écrit pas lui-même. Une
/// case que rien n'habille — une miette plus proche du vide que de toute
/// forme — n'y est pas. Les couches sont rangées par clé.
pub fn habit_en_cles(
    h: &crate::huitiemes::Huitiemes,
    f: &Famille,
) -> Vec<(String, crate::ensemble::Ensemble)> {
    use crate::ensemble::Ensemble;
    let habilleur = Habilleur::nouveau(h, f);
    // Par ce qu'elle porte, puis par clé : une clé se fabrique une fois par
    // forme, pas une fois par case.
    let mut par: std::collections::BTreeMap<(usize, usize), Ensemble> = Default::default();
    for p in h.cases().cases() {
        let k = match habilleur.porte(p) {
            Porte::Vide => continue,
            Porte::Plein => (usize::MAX, 0),
            Porte::Forme(i, v) => (i, v),
        };
        par.entry(k).or_default().inserer(p);
    }
    let mut couches: std::collections::BTreeMap<String, Ensemble> = Default::default();
    for ((i, v), e) in par {
        let porte = if i == usize::MAX {
            Porte::Plein
        } else {
            Porte::Forme(i, v)
        };
        if let Some(cle) = habilleur.cle(porte) {
            couches.entry(cle.to_string()).or_default().unir(&e);
        }
    }
    couches.into_iter().collect()
}
