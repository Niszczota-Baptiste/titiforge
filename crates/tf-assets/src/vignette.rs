//! **La vignette d'un bloc** : ce qu'un inventaire en montre — le dessus et
//! deux côtés, vus d'en haut en isométrie —, tirée de SES faces et de SES
//! textures, pas d'une couleur moyenne. Trente nuances de gris se
//! ressemblent toutes ; une pierre taillée et une pierre lisse, non.
//!
//! **Tous les blocs ne sont pas des cubes** (le piège d'`ExeWorldEdit`) : une
//! dalle, un escalier, une chaise `minefield:*` se dessinent cuboïde par
//! cuboïde, chacun ses trois faces vues, triées en profondeur — sans tri, un
//! pied de chaise passerait devant l'assise. La vignette se CADRE sur les
//! bornes réelles de ce qu'elle dessine : un modèle déborde du bloc (un
//! dossier de chaise monte à 20 seizièmes), et une dalle remplit son icône au
//! lieu d'être un trait dans un coin.
//!
//! Les textures se posent par la RÈGLE DU JEU (`uv::poser`, `uv_au_point`) :
//! les uv déduites quand le modèle n'en déclare pas, la rotation de la face —
//! jamais une correction à l'œil. Une face teintée (`tintindex`) prend la
//! teinte du bloc : les textures d'herbe du jeu sont grises.
//!
//! Ce qu'on ne sait pas encore dessiner penché (les éléments tournés, dont
//! les croix des plantes) se montre À PLAT : la texture de sa première face,
//! comme le jeu le fait lui-même pour une fleur dans l'inventaire.
//!
//! Pur : un modèle résolu, un atlas, une teinte — aucune fenêtre, aucun
//! fichier. Les calculs se font en LINÉAIRE, comme la couleur des blocs
//! (`couleur.rs`) : mélanger des octets sRGB assombrirait chaque bord.

use tf_mesh::forme::Face;

use crate::atlas::Atlas;
use crate::couleur::{en_srgb8, table_lineaire};
use crate::modele::ModeleResolu;
use crate::rotation::IDENTITE;
use crate::uv::{poser, uv_au_point, uv_par_defaut};

/// Le côté d'une vignette par défaut, en pixels : assez pour la barre de
/// blocs d'un écran à haute densité, et 4 Ko par bloc.
pub const COTE: u32 = 32;

/// Ce qui éclaire chaque face vue : le dessus en plein, le sud un peu moins,
/// l'est le moins — l'ombrage d'un inventaire, qui fait lire le VOLUME.
pub const OMBRE_DESSUS: f32 = 1.0;
pub const OMBRE_SUD: f32 = 0.78;
pub const OMBRE_EST: f32 = 0.6;

/// Les faces qu'on voit d'en haut, côté sud-est, et leur ombrage.
const VUES: [(Face, f32); 3] = [
    (Face::PlusY, OMBRE_DESSUS),
    (Face::PlusZ, OMBRE_SUD),
    (Face::PlusX, OMBRE_EST),
];

/// Une marge d'un pixel autour du dessin : un bord collé au cadre se lit
/// comme un dessin rogné.
const MARGE: f32 = 1.0;

/// Chaque pixel est l'union de quatre échantillons : des bords lisses sans
/// flou de texture.
const ECHANTILLONS: u32 = 2;

/// **Une vignette** : des pixels sRGB, NON prémultipliés, ligne par ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vignette {
    pub cote: u32,
    pub rgba: Vec<u8>,
}

impl Vignette {
    /// Le pixel `(x, y)`, depuis le haut à gauche.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.cote + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    /// Combien de pixels le dessin couvre, même en partie.
    pub fn couverts(&self) -> usize {
        self.rgba.chunks_exact(4).filter(|p| p[3] > 0).count()
    }
}

/// La projection isométrique : l'œil vient de `(+1, +1, +1)`, donc le dessus,
/// le sud et l'est se voient. `u` vers la droite, `v` vers le BAS, en blocs.
fn projeter(p: [f32; 3]) -> [f32; 2] {
    const C: f32 = 0.866_025_4; // cos 30°
    [(p[0] - p[2]) * C, (p[0] + p[2]) * 0.5 - p[1]]
}

/// Une face prête à peindre : son parallélogramme à l'écran, et de quoi lire
/// sa texture en chacun de ses points.
struct Peinte {
    /// Le coin `(0, 0)` du plan de la face, puis ses deux côtés, à l'écran.
    origine: [f32; 2],
    cote_s: [f32; 2],
    cote_t: [f32; 2],
    posee: crate::uv::Posee,
    couche: usize,
    /// Ombrage fois teinte, en linéaire.
    facteur: [f32; 3],
    /// Pour le tri : plus c'est grand, plus c'est PRÈS de l'œil.
    profondeur: f32,
}

/// **La vignette d'un modèle**, `cote` pixels de côté ; `teinte` multiplie
/// les faces teintées (en linéaire). `None` quand rien ne se dessine : un
/// modèle sans face, ou dont aucune texture n'est dans l'atlas.
pub fn vignette(m: &ModeleResolu, atlas: &Atlas, teinte: [f32; 3], cote: u32) -> Option<Vignette> {
    if cote == 0 || atlas.cote == 0 {
        return None;
    }
    let mut faces = Vec::new();
    for e in &m.elements {
        // Un élément PENCHÉ ne se dessine pas encore : il tomberait à plat au
        // mauvais endroit. Un angle nul n'en est pas un.
        if e.rotation.is_some_and(|r| r.angle != 0.0) {
            continue;
        }
        let bas: [f32; 3] = std::array::from_fn(|k| e.from[k].min(e.to[k]));
        let haut: [f32; 3] = std::array::from_fn(|k| e.from[k].max(e.to[k]));
        if !bas.iter().chain(&haut).all(|v| v.is_finite()) {
            continue;
        }
        for (face, ombre) in VUES {
            let Some(fd) = e.faces.get(&face) else {
                continue;
            };
            let Some(couche) = atlas.couche(&fd.texture) else {
                continue;
            };
            let uv = fd.uv.unwrap_or_else(|| uv_par_defaut(face, e.from, e.to));
            let posee = poser(face, bas, haut, uv, fd.rotation, IDENTITE, false);
            let (au, av) = crate::uv::axes_du_plan(face);
            // Le plan de la face, en blocs : la coordonnée fixe est la borne
            // HAUTE — les trois faces vues regardent vers les `+`.
            let coin = |s: bool, t: bool| -> [f32; 3] {
                let mut p = haut;
                p[au] = if s { haut[au] } else { bas[au] };
                p[av] = if t { haut[av] } else { bas[av] };
                p.map(|v| v / 16.0)
            };
            let o = projeter(coin(false, false));
            let su = projeter(coin(true, false));
            let sv = projeter(coin(false, true));
            let centre = coin(true, true)
                .iter()
                .zip(coin(false, false))
                .map(|(a, b)| (a + b) / 2.0)
                .sum::<f32>();
            let t = if fd.tintindex.is_some() {
                teinte
            } else {
                [1.0; 3]
            };
            faces.push(Peinte {
                origine: o,
                cote_s: [su[0] - o[0], su[1] - o[1]],
                cote_t: [sv[0] - o[0], sv[1] - o[1]],
                posee,
                couche: couche as usize,
                facteur: t.map(|c| c * ombre),
                profondeur: centre,
            });
        }
    }
    if faces.is_empty() {
        return a_plat(m, atlas, teinte, cote);
    }
    // Du plus loin au plus près : le plus proche peint en dernier.
    faces.sort_by(|a, b| a.profondeur.total_cmp(&b.profondeur));

    // Le cadre : les bornes RÉELLES de ce qu'on dessine.
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for f in &faces {
        for p in [
            f.origine,
            [f.origine[0] + f.cote_s[0], f.origine[1] + f.cote_s[1]],
            [f.origine[0] + f.cote_t[0], f.origine[1] + f.cote_t[1]],
            [
                f.origine[0] + f.cote_s[0] + f.cote_t[0],
                f.origine[1] + f.cote_s[1] + f.cote_t[1],
            ],
        ] {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let etendue = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if !(etendue > 0.0 && etendue.is_finite()) {
        return None;
    }
    let utile = cote as f32 - 2.0 * MARGE;
    let echelle = utile / etendue;
    // Centré dans le carré, sur les deux axes.
    let decalage = [
        MARGE + (utile - (hi[0] - lo[0]) * echelle) / 2.0,
        MARGE + (utile - (hi[1] - lo[1]) * echelle) / 2.0,
    ];

    // **Chaque ÉCHANTILLON se compose seul**, puis les quatre d'un pixel se
    // moyennent à la fin. Composer face par face une couverture fractionnaire
    // laissait transparaître ce qui est DERRIÈRE la jonction de deux faces
    // voisines — le mur bleu sous l'arête d'un muret rouge, à 20 % : chaque
    // face ne couvrait que sa part du pixel, et l'autre part laissait passer
    // le fond.
    let n = ECHANTILLONS;
    let cote_fin = cote * n;
    let mut fine = vec![[0f32; 4]; (cote_fin * cote_fin) as usize];
    let lin = table_lineaire();
    for f in &faces {
        let det = f.cote_s[0] * f.cote_t[1] - f.cote_s[1] * f.cote_t[0];
        if det.abs() < 1e-9 {
            continue; // Vue de chant : une ligne, rien à peindre.
        }
        // La boîte de la face à l'écran, en pixels.
        let coins = [
            f.origine,
            [f.origine[0] + f.cote_s[0], f.origine[1] + f.cote_s[1]],
            [f.origine[0] + f.cote_t[0], f.origine[1] + f.cote_t[1]],
            [
                f.origine[0] + f.cote_s[0] + f.cote_t[0],
                f.origine[1] + f.cote_s[1] + f.cote_t[1],
            ],
        ]
        .map(|p| {
            [
                decalage[0] + (p[0] - lo[0]) * echelle,
                decalage[1] + (p[1] - lo[1]) * echelle,
            ]
        });
        let x0 = coins.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min);
        let x1 = coins.iter().map(|c| c[0]).fold(f32::NEG_INFINITY, f32::max);
        let y0 = coins.iter().map(|c| c[1]).fold(f32::INFINITY, f32::min);
        let y1 = coins.iter().map(|c| c[1]).fold(f32::NEG_INFINITY, f32::max);
        // En échantillons : `n` par pixel sur chaque axe.
        let nf = n as f32;
        let ex0 = ((x0 * nf).floor().max(0.0)) as u32;
        let ex1 = ((x1 * nf).ceil().min(cote_fin as f32)) as u32;
        let ey0 = ((y0 * nf).floor().max(0.0)) as u32;
        let ey1 = ((y1 * nf).ceil().min(cote_fin as f32)) as u32;
        let base = f.couche * (atlas.cote * atlas.cote * 4) as usize;
        for ey in ey0..ey1 {
            for ex in ex0..ex1 {
                // Le point de l'écran, ramené en blocs.
                let sx = (ex as f32 + 0.5) / nf;
                let sy = (ey as f32 + 0.5) / nf;
                let u = lo[0] + (sx - decalage[0]) / echelle - f.origine[0];
                let v = lo[1] + (sy - decalage[1]) / echelle - f.origine[1];
                // (u, v) = s · côté_s + t · côté_t.
                let s = (u * f.cote_t[1] - v * f.cote_t[0]) / det;
                let t = (f.cote_s[0] * v - f.cote_s[1] * u) / det;
                if !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&t) {
                    continue;
                }
                let [tu, tv] = uv_au_point(&f.posee, s, t);
                let texel = |x: f32| {
                    ((x / 16.0 * atlas.cote as f32).floor() as i64).clamp(0, atlas.cote as i64 - 1)
                        as usize
                };
                let k = base + (texel(tv) * atlas.cote as usize + texel(tu)) * 4;
                let Some(p) = atlas.pixels.get(k..k + 4) else {
                    continue;
                };
                let a = p[3] as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                // Par-dessus ce qui est déjà peint : prémultiplié.
                let d = &mut fine[(ey * cote_fin + ex) as usize];
                for c in 0..3 {
                    d[c] = lin[p[c] as usize] * f.facteur[c] * a + d[c] * (1.0 - a);
                }
                d[3] = a + d[3] * (1.0 - a);
            }
        }
    }
    // Les `n × n` échantillons d'un pixel, moyennés.
    let poids = 1.0 / (n * n) as f32;
    let mut toile = vec![[0f32; 4]; (cote * cote) as usize];
    for (i, px) in toile.iter_mut().enumerate() {
        let (x, y) = (i as u32 % cote, i as u32 / cote);
        for j in 0..n {
            for k in 0..n {
                let e = fine[((y * n + j) * cote_fin + x * n + k) as usize];
                for c in 0..4 {
                    px[c] += e[c] * poids;
                }
            }
        }
    }
    Some(en_vignette(cote, &toile))
}

/// Ce qui ne se dessine pas en volume, À PLAT : la texture de la première
/// face qui en a une, agrandie au plus proche voisin — l'icône d'une fleur
/// dans l'inventaire.
fn a_plat(m: &ModeleResolu, atlas: &Atlas, teinte: [f32; 3], cote: u32) -> Option<Vignette> {
    let (couche, teintee) = m.elements.iter().find_map(|e| {
        e.faces.values().find_map(|fd| {
            atlas
                .couche(&fd.texture)
                .map(|c| (c as usize, fd.tintindex.is_some()))
        })
    })?;
    let t = if teintee { teinte } else { [1.0; 3] };
    let lin = table_lineaire();
    let base = couche * (atlas.cote * atlas.cote * 4) as usize;
    let utile = cote as f32 - 2.0 * MARGE;
    let mut toile = vec![[0f32; 4]; (cote * cote) as usize];
    for py in 0..cote {
        for px in 0..cote {
            let (sx, sy) = (px as f32 + 0.5 - MARGE, py as f32 + 0.5 - MARGE);
            if !(0.0..utile).contains(&sx) || !(0.0..utile).contains(&sy) {
                continue;
            }
            let texel =
                |x: f32| ((x / utile * atlas.cote as f32) as usize).min(atlas.cote as usize - 1);
            let k = base + (texel(sy) * atlas.cote as usize + texel(sx)) * 4;
            let Some(p) = atlas.pixels.get(k..k + 4) else {
                continue;
            };
            let a = p[3] as f32 / 255.0;
            let d = &mut toile[(py * cote + px) as usize];
            for c in 0..3 {
                d[c] = lin[p[c] as usize] * t[c] * a;
            }
            d[3] = a;
        }
    }
    Some(en_vignette(cote, &toile))
}

/// Du linéaire prémultiplié aux octets sRGB non prémultipliés.
fn en_vignette(cote: u32, toile: &[[f32; 4]]) -> Vignette {
    let mut rgba = Vec::with_capacity(toile.len() * 4);
    for p in toile {
        if p[3] <= 0.0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        let a = p[3].min(1.0);
        for c in &p[..3] {
            rgba.push(en_srgb8((c / a).clamp(0.0, 1.0)));
        }
        rgba.push((a * 255.0).round() as u8);
    }
    Vignette { cote, rgba }
}
