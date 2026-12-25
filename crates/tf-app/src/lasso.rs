//! **Le lasso d'Axiom** : un contour tracé À L'ÉCRAN, projeté sur les blocs
//! qu'on voit.
//!
//! Pur, comme `gestes.rs` : le contour est une liste de pixels, le monde un
//! prédicat, la caméra une valeur. Ni fenêtre ni GPU — un test entoure un
//! mur et compte ce qui est pris.
//!
//! **Ce qu'on prend est ce qu'on VOIT**, pas ce qui est dans le cône du
//! contour : entourer la façade d'une maison ne doit pas emporter le mur du
//! fond ni le sous-sol. Une profondeur réglable épaissit ensuite la peau vers
//! l'intérieur (« trois blocs de façade »).
//!
//! Deux chemins, selon la caméra :
//!
//! - **en orthogonale ALIGNÉE sur un axe** — la vue en plan, une élévation —,
//!   le contour se ramène au plan de l'œil : chaque COLONNE de la grille dont
//!   le centre est dans le contour donne sa première case derrière la coupe.
//!   C'est exact à toute échelle, y compris quand un bloc fait moins d'un
//!   pixel — et c'est en plan qu'on entoure une parcelle, en élévation une
//!   façade. Les rayons semés n'y suffiraient pas : la couche que la coupe
//!   tranche n'a aucune face tournée vers l'œil, la diffusion ne la
//!   rattraperait jamais.
//! - **en perspective**, on sème des rayons sous le contour, puis une
//!   DIFFUSION le long de la surface vue rattrape ce que l'échantillonnage a
//!   sauté. Sans elle, un flanc de montagne lointain, où un bloc fait un tiers
//!   de pixel, sortirait en pointillés : un rayon par pixel n'en touche qu'un
//!   sur neuf.

use crate::gestes::Combinaison;
use tf_ops::Ensemble;
use tf_render::Camera;
use tf_world::coords::BlockPos;

/// Deux points plus proches que ça, en pixels physiques, n'en font qu'un : la
/// souris en envoie des centaines par seconde, et un contour de dix mille
/// points n'entoure pas mieux qu'un de mille.
pub const ECART_MIN: f32 = 3.0;
/// Au-delà, le contour se DÉCIME — un point sur deux — plutôt que de grandir :
/// un lasso qui fait vingt fois le tour de l'écran reste un contour, pas une
/// fuite de mémoire.
pub const POINTS_MAX: usize = 4096;
/// Les rayons qu'un lasso en perspective peut semer. Au-delà, le pas
/// d'échantillonnage s'élargit, et la diffusion rattrape ce qu'il saute.
pub const RAYONS_MAX: usize = 160_000;
/// Les cases que la diffusion peut examiner. Au-delà elle s'arrête, et le
/// résultat se dit TRONQUÉ — jamais une sélection partielle sans le dire.
pub const EXAMENS_MAX: usize = 3_000_000;
/// Les colonnes qu'un lasso en plan peut couvrir : une carte de deux mille
/// blocs de côté, entourée d'un geste.
pub const COLONNES_MAX: usize = 4_000_000;
/// Ce qu'un rayon de VÉRIFICATION remonte vers l'œil, en blocs. Une case que
/// la diffusion atteint touche une case déjà vue : ce qui pourrait la cacher
/// est donc PROCHE — un surplomb, un mur adjacent. Remonter tout le rayon
/// coûterait la distance entière par case, pour des occultations lointaines
/// qui ne tombent que sur des arêtes.
pub const VERIFICATION: f32 = 32.0;
/// La profondeur la plus grande qu'on règle.
pub const PROFONDEUR_MAX: u32 = 64;

/// **Une boîte de cases** — min inclus, max EXCLU — hors de laquelle rien
/// n'est plein. La coque la tire des sections de la scène
/// (`Monde::emprise_pleine`).
///
/// Sans elle, un rayon qui ne touche rien marche jusqu'à la portée de la
/// caméra : mesuré sur un bâtiment de 16 × 16 chunks, l'écran entier entouré
/// en biais coûtait **trois secondes**, presque toutes à traverser du vide
/// au-delà du bâti. Le résultat est le MÊME avec ou sans — un test le croise.
pub type Emprise = ([i32; 3], [i32; 3]);

/// **Le contour en cours de tracé.**
#[derive(Debug, Clone, PartialEq)]
pub struct Lasso {
    /// En pixels PHYSIQUES depuis le haut à gauche : l'unité de la souris et
    /// de `ndc_du_pixel`. L'interface divise par l'échelle pour dessiner.
    pub points: Vec<[f32; 2]>,
    /// Ce que le contour fera à la sélection, décidé au clic.
    pub combinaison: Combinaison,
}

impl Lasso {
    pub fn new(depart: [f32; 2], combinaison: Combinaison) -> Lasso {
        Lasso {
            points: vec![depart],
            combinaison,
        }
    }

    /// Ajoute un point s'il est assez loin du dernier. Rend faux sinon.
    pub fn ajouter(&mut self, p: [f32; 2]) -> bool {
        if !(p[0].is_finite() && p[1].is_finite()) {
            return false;
        }
        if let Some(d) = self.points.last() {
            if (p[0] - d[0]).hypot(p[1] - d[1]) < ECART_MIN {
                return false;
            }
        }
        self.points.push(p);
        if self.points.len() > POINTS_MAX {
            // Un sur deux, le premier gardé : le contour garde son départ.
            let mut i = 0usize;
            self.points.retain(|_| {
                i += 1;
                i % 2 == 1
            });
        }
        true
    }

    /// L'aire entourée, en pixels² — la formule du lacet, en valeur absolue.
    /// Un contour qui se croise compte ses boucles avec leur signe : ce n'est
    /// qu'un ordre de grandeur, et c'est ce qu'on lui demande.
    pub fn aire(&self) -> f32 {
        aire(&self.points)
    }

    /// Ce point est-il DANS le contour ? Règle pair-impair : une boucle dans
    /// la boucle est un trou, comme dans tout logiciel de dessin.
    pub fn contient(&self, p: [f32; 2]) -> bool {
        contient(&self.points, p)
    }
}

/// L'aire d'un polygone, en valeur absolue.
pub fn aire(poly: &[[f32; 2]]) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut s = 0.0f64;
    for (i, a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        s += a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64;
    }
    (s.abs() * 0.5) as f32
}

/// Pair-impair, le polygone refermé de son dernier point au premier.
pub fn contient(poly: &[[f32; 2]], p: [f32; 2]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut dedans = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        // Demi-ouvert en y : un sommet posé pile sur la ligne ne compte
        // qu'une fois, sinon il ferait basculer le résultat deux fois.
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                dedans = !dedans;
            }
        }
        j = i;
    }
    dedans
}

/// **Les points d'une grille qui tombent dans le polygone**, ligne par
/// ligne : les croisements d'une ligne avec les côtés, triés, se prennent
/// par paires. O(lignes × côtés + points), là où tester chaque point contre
/// chaque côté coûterait O(points × côtés) — un contour de quatre mille
/// côtés sur cent mille points, c'est la différence entre une milliseconde
/// et une seconde.
///
/// La grille est `decalage + k × pas` sur les deux axes. `f` rend faux pour
/// s'arrêter (un budget épuisé).
pub fn parcourir(poly: &[[f32; 2]], decalage: f32, pas: f32, mut f: impl FnMut([f32; 2]) -> bool) {
    if poly.len() < 3 || pas <= 0.0 || !pas.is_finite() {
        return;
    }
    let (y0, y1) = poly
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| {
            (a.min(p[1]), b.max(p[1]))
        });
    let mut xs: Vec<f32> = Vec::new();
    let mut k = ((y0 - decalage) / pas).ceil();
    loop {
        let y = decalage + k * pas;
        if y > y1 {
            return;
        }
        xs.clear();
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[j]);
            if (a[1] > y) != (b[1] > y) {
                xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            }
            j = i;
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for paire in xs.chunks_exact(2) {
            let mut i = ((paire[0] - decalage) / pas).ceil();
            loop {
                let x = decalage + i * pas;
                if x >= paire[1] {
                    break;
                }
                if !f([x, y]) {
                    return;
                }
                i += 1.0;
            }
        }
        k += 1.0;
    }
}

/// Combien de points de la grille tombent dans le polygone — sans les
/// énumérer : par plage, c'est une soustraction.
pub fn compter(poly: &[[f32; 2]], decalage: f32, pas: f32) -> usize {
    if poly.len() < 3 || pas <= 0.0 || !pas.is_finite() {
        return 0;
    }
    let (y0, y1) = poly
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| {
            (a.min(p[1]), b.max(p[1]))
        });
    let mut n = 0usize;
    let mut xs: Vec<f32> = Vec::new();
    let mut k = ((y0 - decalage) / pas).ceil();
    loop {
        let y = decalage + k * pas;
        if y > y1 {
            return n;
        }
        xs.clear();
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[j]);
            if (a[1] > y) != (b[1] > y) {
                xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            }
            j = i;
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for paire in xs.chunks_exact(2) {
            let debut = ((paire[0] - decalage) / pas).ceil();
            let fin = ((paire[1] - decalage) / pas).ceil();
            n = n.saturating_add((fin - debut).max(0.0) as usize);
        }
        k += 1.0;
    }
}

/// **Un masque de pixels** : le contour rastérisé une fois, interrogé en
/// O(1). La diffusion pose la question « ce point est-il dans le contour ? »
/// pour chaque case qu'elle examine — des millions de fois ; contre un
/// contour de quatre mille côtés, ce serait des milliards d'opérations.
#[derive(Debug, Clone)]
pub struct Masque {
    largeur: usize,
    hauteur: usize,
    bits: Vec<u64>,
    pleins: usize,
}

impl Masque {
    /// Un pixel est dedans quand son CENTRE l'est.
    pub fn new(poly: &[[f32; 2]], taille: [u32; 2]) -> Masque {
        let (largeur, hauteur) = (taille[0] as usize, taille[1] as usize);
        let mut m = Masque {
            largeur,
            hauteur,
            bits: vec![0; (largeur * hauteur).div_ceil(64)],
            pleins: 0,
        };
        parcourir(poly, 0.5, 1.0, |p| {
            let (x, y) = (p[0] as usize, p[1] as usize);
            if x < largeur && y < hauteur && p[0] >= 0.0 && p[1] >= 0.0 {
                let i = y * largeur + x;
                if m.bits[i / 64] & (1 << (i % 64)) == 0 {
                    m.bits[i / 64] |= 1 << (i % 64);
                    m.pleins += 1;
                }
            }
            true
        });
        m
    }

    pub fn contient(&self, p: [f32; 2]) -> bool {
        if !(p[0] >= 0.0 && p[1] >= 0.0) {
            return false;
        }
        let (x, y) = (p[0] as usize, p[1] as usize);
        if x >= self.largeur || y >= self.hauteur {
            return false;
        }
        let i = y * self.largeur + x;
        self.bits[i / 64] & (1 << (i % 64)) != 0
    }

    /// Les pixels dedans.
    pub fn pleins(&self) -> usize {
        self.pleins
    }
}

/// **Ce qu'un lasso a relevé.**
#[derive(Debug, Clone, Default)]
pub struct Releve {
    pub cases: Ensemble,
    /// Rayons lancés, semis et vérifications — ce que le geste a COÛTÉ.
    pub rayons: usize,
    /// Le pas du semis : en pixels en perspective, 1 bloc par colonnes.
    pub pas: f32,
    /// Un budget a coupé le relevé : la sélection est PARTIELLE.
    pub tronque: bool,
    /// Le relevé est passé par les COLONNES de la grille (une vue
    /// orthogonale alignée sur un axe : le plan, une élévation).
    pub par_colonnes: bool,
}

/// **Les cases déjà examinées**, un bit par case, rangées par SECTION — et la
/// dernière section consultée gardée sous la main : la diffusion avance de
/// voisine en voisine, donc presque toujours dans la même. Un
/// `HashSet<[i32; 3]>` hachait trois entiers à chaque examen, six par case
/// prise.
#[derive(Default)]
struct Vus {
    index: std::collections::HashMap<[i32; 3], usize>,
    bits: Vec<[u64; 64]>,
    dernier: Option<([i32; 3], usize)>,
}

impl Vus {
    /// Marque la case ; vrai si elle ne l'était pas encore.
    fn marquer(&mut self, c: [i32; 3]) -> bool {
        // `>> 4` est une division PLANCHER sur un entier signé : la case −1
        // est dans la section −1.
        let s = [c[0] >> 4, c[1] >> 4, c[2] >> 4];
        let i = match self.dernier {
            Some((k, i)) if k == s => i,
            _ => {
                let n = self.bits.len();
                let i = *self.index.entry(s).or_insert(n);
                if i == n {
                    self.bits.push([0; 64]);
                }
                self.dernier = Some((s, i));
                i
            }
        };
        let l = (((c[1] & 15) << 8) | ((c[2] & 15) << 4) | (c[0] & 15)) as usize;
        let (m, b) = (l >> 6, 1u64 << (l & 63));
        let neuf = self.bits[i][m] & b == 0;
        self.bits[i][m] |= b;
        neuf
    }
}

/// Le pixel (depuis le haut à gauche) d'une position NDC.
fn pixel_du_ndc(ndc: [f32; 2], taille: [u32; 2]) -> [f32; 2] {
    [
        (ndc[0] + 1.0) * 0.5 * taille[0] as f32,
        (1.0 - ndc[1]) * 0.5 * taille[1] as f32,
    ]
}

fn centre(c: [i32; 3]) -> [f32; 3] {
    [c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5]
}

fn normaliser(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 0.0 {
        [v[0] / n, v[1] / n, v[2] / n]
    } else {
        v
    }
}

/// **L'axe le long duquel regarde une caméra orthogonale**, si elle en suit
/// un : Y pour la vue en plan, X ou Z pour une élévation. Le contour s'y
/// ramène aux colonnes de la grille.
fn axe_orthogonal(camera: &Camera) -> Option<usize> {
    camera.ortho?;
    let avant = camera.base().0;
    (0..3).find(|&k| avant[k].abs() > 0.999)
}

/// Épaissit la peau vers l'intérieur : derrière la case touchée, le long de
/// la face par laquelle le rayon est entré, tant que c'est plein.
fn epaissir(
    cases: &mut Ensemble,
    touche: [i32; 3],
    face: Option<tf_mesh::forme::Face>,
    profondeur: u32,
    visible: &dyn Fn([i32; 3]) -> bool,
) {
    cases.inserer(BlockPos::new(touche[0], touche[1], touche[2]));
    let Some(f) = face else { return };
    let p = f.pas();
    for k in 1..profondeur.min(PROFONDEUR_MAX) as i32 {
        let c = [
            touche[0] - p[0] * k,
            touche[1] - p[1] * k,
            touche[2] - p[2] * k,
        ];
        if !visible(c) {
            break;
        }
        cases.inserer(BlockPos::new(c[0], c[1], c[2]));
    }
}

/// `viser`, borné à l'emprise : un rayon qui ne la croise pas ne lit rien,
/// et celui qui la traverse s'arrête en la quittant.
///
/// La marche part un bloc AVANT l'entrée : la première case lue est dehors,
/// donc vide, et la face d'entrée reste celle que le rayon traverse vraiment
/// — c'est elle qui oriente la profondeur. Un œil DANS l'emprise part de
/// l'œil, comme sans emprise.
fn viser_borne(
    o: [f32; 3],
    d: [f32; 3],
    portee: f32,
    visible: &dyn Fn([i32; 3]) -> bool,
    emprise: Option<Emprise>,
) -> Option<tf_render::viser::Touche> {
    let Some((min, max)) = emprise else {
        return tf_render::viser::viser(o, d, portee, visible);
    };
    let (mut t0, mut t1) = (0.0f32, portee);
    for k in 0..3 {
        let (a, b) = (min[k] as f32, max[k] as f32);
        if d[k] == 0.0 {
            if o[k] < a || o[k] >= b {
                return None;
            }
            continue;
        }
        let (ta, tb) = ((a - o[k]) / d[k], (b - o[k]) / d[k]);
        let (ta, tb) = if ta <= tb { (ta, tb) } else { (tb, ta) };
        t0 = t0.max(ta);
        t1 = t1.min(tb);
        // Une plage vide — ou indéfinie : un NaN ne se compare à rien, et la
        // marche ne s'arrêterait qu'au garde-fou de pas.
        if t0.partial_cmp(&t1).is_none_or(|o| o.is_gt()) {
            return None;
        }
    }
    let debut = (t0 - 1.0).max(0.0);
    let depart = [
        o[0] + d[0] * debut,
        o[1] + d[1] * debut,
        o[2] + d[2] * debut,
    ];
    let fin = (t1 + 1e-3).min(portee) - debut;
    let mut t = tf_render::viser::viser(depart, d, fin, visible)?;
    t.distance += debut;
    Some(t)
}

/// **Le relevé d'un lasso.** `visible` dit si une case arrête le regard ET
/// peut être prise — la coupe y est déjà appliquée par l'appelant.
/// `emprise`, si on l'a, ne change rien au résultat : seulement au coût.
pub fn relever(
    poly: &[[f32; 2]],
    camera: &Camera,
    taille: [u32; 2],
    profondeur: u32,
    visible: &dyn Fn([i32; 3]) -> bool,
    emprise: Option<Emprise>,
) -> Releve {
    if poly.len() < 3 || taille[0] == 0 || taille[1] == 0 || aire(poly) < 1.0 {
        return Releve::default();
    }
    match axe_orthogonal(camera) {
        Some(k) => relever_en_colonnes(poly, camera, k, taille, profondeur, visible, emprise),
        None => relever_en_vue(poly, camera, taille, profondeur, visible, emprise),
    }
}

/// **En orthogonale alignée sur l'axe `k`** : le contour ramené au plan de
/// l'œil, une colonne par bloc — verticale en plan, horizontale en
/// élévation.
fn relever_en_colonnes(
    poly: &[[f32; 2]],
    camera: &Camera,
    k: usize,
    taille: [u32; 2],
    profondeur: u32,
    visible: &dyn Fn([i32; 3]) -> bool,
    emprise: Option<Emprise>,
) -> Releve {
    let aspect = taille[0] as f32 / taille[1] as f32;
    // Les deux axes du plan de l'œil. Leur ordre ne compte pas : dedans ou
    // dehors ne dépend pas du sens dans lequel on lit le contour.
    let (a, b) = match k {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    // Chaque sommet du contour, posé dans le plan de l'œil : en orthogonale
    // alignée, l'origine du rayon d'un pixel EST sa colonne.
    let plan: Vec<[f32; 2]> = poly
        .iter()
        .map(|p| {
            let ndc = tf_render::ndc_du_pixel(*p, taille);
            let (o, _) = camera.rayon(ndc, aspect);
            [o[a], o[b]]
        })
        .collect();
    let mut r = Releve {
        pas: 1.0,
        par_colonnes: true,
        ..Releve::default()
    };
    if compter(&plan, 0.5, 1.0) > COLONNES_MAX {
        r.tronque = true;
    }
    let (avant, _, _) = camera.base();
    let depart = camera.oeil[k];
    let portee = camera.loin.max(1.0);
    let mut colonnes = 0usize;
    parcourir(&plan, 0.5, 1.0, |q| {
        colonnes += 1;
        if colonnes > COLONNES_MAX {
            return false;
        }
        r.rayons += 1;
        let mut o = [0.0; 3];
        (o[a], o[b], o[k]) = (q[0], q[1], depart);
        if let Some(t) = viser_borne(o, avant, portee, visible, emprise) {
            epaissir(&mut r.cases, t.case, t.face, profondeur, visible);
        }
        true
    });
    r
}

/// **En perspective** : un semis de rayons, puis la diffusion.
fn relever_en_vue(
    poly: &[[f32; 2]],
    camera: &Camera,
    taille: [u32; 2],
    profondeur: u32,
    visible: &dyn Fn([i32; 3]) -> bool,
    emprise: Option<Emprise>,
) -> Releve {
    let aspect = taille[0] as f32 / taille[1] as f32;
    let masque = Masque::new(poly, taille);
    let mut r = Releve::default();
    if masque.pleins() == 0 {
        return r;
    }
    // Le pas qui tient dans le budget : la racine du rapport, puis on
    // élargit tant que le compte exact dépasse.
    let mut pas = (masque.pleins() as f32 / RAYONS_MAX as f32).sqrt().max(1.0);
    while compter(poly, pas * 0.5, pas) > RAYONS_MAX {
        pas *= 1.25;
    }
    r.pas = pas;
    let portee = camera.loin.max(1.0);

    let mut vues = Vus::default();
    let mut file: Vec<[i32; 3]> = Vec::new();
    parcourir(poly, pas * 0.5, pas, |p| {
        let ndc = tf_render::ndc_du_pixel(p, taille);
        let (o, d) = camera.rayon(ndc, aspect);
        r.rayons += 1;
        if let Some(t) = viser_borne(o, d, portee, visible, emprise) {
            if vues.marquer(t.case) {
                epaissir(&mut r.cases, t.case, t.face, profondeur, visible);
                file.push(t.case);
            }
        }
        true
    });

    // La DIFFUSION : de chaque case vue vers ses six voisines, tant qu'elles
    // sont pleines, dans le contour, et que rien de proche ne les cache.
    let mut examens = 0usize;
    while let Some(c) = file.pop() {
        for p in [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ] {
            let n = [c[0] + p[0], c[1] + p[1], c[2] + p[2]];
            if !vues.marquer(n) {
                continue;
            }
            examens += 1;
            if examens > EXAMENS_MAX {
                r.tronque = true;
                return r;
            }
            if !visible(n) {
                continue;
            }
            let Some(ndc) = camera.projeter(centre(n), aspect) else {
                continue;
            };
            if !masque.contient(pixel_du_ndc(ndc, taille)) {
                continue;
            }
            // La face par laquelle on la VOIT oriente aussi la profondeur.
            let Some(face) = face_vue(n, camera, visible, emprise, &mut r.rayons) else {
                continue;
            };
            epaissir(&mut r.cases, n, Some(face), profondeur, visible);
            file.push(n);
        }
    }
    r
}

/// **La face par laquelle on VOIT une case**, s'il y en a une : découverte
/// (sa voisine ne bouche pas le regard), tournée vers l'œil, et dont le
/// centre voit l'œil sans rien de proche entre les deux.
///
/// La vérification part de la FACE, pas du centre de la case. Partie du
/// centre, elle traverse la voisine du même sol dès que le regard rase à
/// plus de 45° de la normale — et un terrain vu en biais, le cas ordinaire,
/// sortait en pointillés. Elle s'arrête aussi à l'ŒIL : au-delà, ce qu'elle
/// trouverait serait DERRIÈRE la caméra — dans une pièce, le mur du dos
/// cacherait celui qu'on regarde.
/// Une face exposée d'une case, candidate à voir l'œil.
struct Candidate {
    /// Le cosinus entre sa normale et la direction de l'œil : la plus
    /// franche se vérifie d'abord.
    cos: f32,
    face: tf_mesh::forme::Face,
    centre: [f32; 3],
    vers_l_oeil: [f32; 3],
    /// Où la vérification s'arrête : au-delà, ce serait DERRIÈRE l'œil.
    jusqu_a_l_oeil: f32,
}

fn face_vue(
    n: [i32; 3],
    camera: &Camera,
    visible: &dyn Fn([i32; 3]) -> bool,
    emprise: Option<Emprise>,
    rayons: &mut usize,
) -> Option<tf_mesh::forme::Face> {
    let m = centre(n);
    let avant = camera.base().0;
    let mut candidates: Vec<Candidate> = Vec::with_capacity(3);
    for f in tf_mesh::forme::FACES {
        let s = f.pas();
        if visible([n[0] + s[0], n[1] + s[1], n[2] + s[2]]) {
            continue;
        }
        let c = [
            m[0] + 0.5 * s[0] as f32,
            m[1] + 0.5 * s[1] as f32,
            m[2] + 0.5 * s[2] as f32,
        ];
        // Vers l'œil — ou, en orthogonale, à rebours du regard jusqu'au plan
        // de l'œil.
        let (d, jusqu_a_l_oeil) = match camera.ortho {
            Some(_) => {
                let d = [-avant[0], -avant[1], -avant[2]];
                let t = (camera.oeil[0] - c[0]) * d[0]
                    + (camera.oeil[1] - c[1]) * d[1]
                    + (camera.oeil[2] - c[2]) * d[2];
                (d, t)
            }
            None => {
                let v = [
                    camera.oeil[0] - c[0],
                    camera.oeil[1] - c[1],
                    camera.oeil[2] - c[2],
                ];
                let t = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                (normaliser(v), t)
            }
        };
        let cos = d[0] * s[0] as f32 + d[1] * s[1] as f32 + d[2] * s[2] as f32;
        if cos > 1e-4 && jusqu_a_l_oeil > 0.0 {
            candidates.push(Candidate {
                cos,
                face: f,
                centre: c,
                vers_l_oeil: d,
                jusqu_a_l_oeil,
            });
        }
    }
    // La plus franchement tournée vers l'œil d'abord : c'est presque
    // toujours elle, et un rayon qui ne touche rien coûte toute sa portée.
    candidates.sort_by(|a, b| b.cos.total_cmp(&a.cos));
    for Candidate {
        face: f,
        centre: c,
        vers_l_oeil: d,
        jusqu_a_l_oeil: t,
        ..
    } in candidates
    {
        *rayons += 1;
        let portee = t.min(VERIFICATION);
        // La case elle-même est écartée : partie de sa face, un arrondi peut
        // poser l'origine de son côté du plan.
        let cache = viser_borne(c, d, portee, &|q| q != n && visible(q), emprise);
        if cache.is_none() {
            return Some(f);
        }
    }
    None
}
