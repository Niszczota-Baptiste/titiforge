//! **L'occupation d'un état, en huitièmes de case.**
//!
//! Une case coupée en deux dans chaque sens fait huit HUITIÈMES ; un état en
//! remplit certains : un cube les huit, une dalle les quatre du bas, un
//! escalier six, un quart de bloc deux, une dalle verticale les quatre d'un
//! côté. C'est ce qu'un lissage doit savoir pour poser, sur une pente, la
//! forme qui épouse la surface : il compare l'occupation VISÉE à celle de
//! chaque forme proposée (`tf_ops::lissage_formes`).
//!
//! Elle se DÉRIVE du pack — des cuboïdes des modèles, tournés comme la
//! variante le dit —, jamais d'une table écrite à la main : la moitié des
//! formes du serveur n'existent pas en vanilla (dalles et escaliers
//! verticaux, quarts de bloc), et un escalier tourné n'a pas le même
//! escalier dans ses huitièmes.
//!
//! Un huitième est plein quand les cuboïdes en couvrent AU MOINS la moitié —
//! le volume de chaque cuboïde dans le huitième, additionné. Deux cuboïdes
//! qui se chevauchent compteraient deux fois leur recouvrement : les formes
//! qu'on lisse n'en ont pas, et pour les autres l'occupation ne sert à rien.
//!
//! Bit d'un huitième : `y*4 + z*2 + x`, l'ordre YZX des sections.

use tf_mesh::Cuboide;

use crate::blockstates::Blockstate;
use crate::Catalogue;

/// Les huit huitièmes.
pub const PLEINE: u8 = 0xFF;

/// Le côté d'un huitième, en seizièmes de bloc.
const DEMI: f32 = 8.0;

/// Le bit du huitième `(x, y, z)`, chacun 0 ou 1.
pub fn bit(x: usize, y: usize, z: usize) -> u8 {
    1 << (y * 4 + z * 2 + x)
}

/// **Les huitièmes que des cuboïdes remplissent** (en seizièmes, comme les
/// modèles) : au moins la moitié du volume de chacun.
pub fn huitiemes(cuboides: &[Cuboide]) -> u8 {
    let mut m = 0u8;
    for y in 0..2 {
        for z in 0..2 {
            for x in 0..2 {
                let bas = [x as f32 * DEMI, y as f32 * DEMI, z as f32 * DEMI];
                let mut volume = 0.0f32;
                for c in cuboides {
                    let mut v = 1.0f32;
                    for ((&lo, &hi), &b) in c.min.iter().zip(&c.max).zip(&bas) {
                        v *= (hi.min(b + DEMI) - lo.max(b)).max(0.0);
                    }
                    volume += v;
                }
                if volume >= DEMI * DEMI * DEMI / 2.0 {
                    m |= bit(x, y, z);
                }
            }
        }
    }
    m
}

/// **L'occupation d'un état** — `None` si le pack ne connaît pas le bloc ;
/// `Some(0)` s'il ne dessine rien (de l'air, un modèle vide).
pub fn occupation(cat: &Catalogue, nom: &str, etat: &[(String, String)]) -> Option<u8> {
    let bs = cat.blockstate(nom)?;
    Some(occupation_des(cat, bs.pour(etat).into_iter()))
}

/// Les huitièmes que des variantes posées ensemble remplissent.
fn occupation_des<'a>(
    cat: &Catalogue,
    variantes: impl Iterator<Item = &'a crate::blockstates::Variante>,
) -> u8 {
    let mut cub: Vec<Cuboide> = Vec::new();
    for v in variantes {
        // Un modèle que le pack ne résout pas ne dessine rien : il ne remplit
        // rien non plus.
        if let Some(m) = cat.modele(&v.modele) {
            cub.extend(crate::rotation::tourner(
                crate::modele::cuboides(m),
                v.x,
                v.y,
            ));
        }
    }
    huitiemes(&cub)
}

/// **Chaque état que le blockstate DÉCLARE, et son occupation**, dans
/// l'ordre où il les déclare.
///
/// En `variants`, un état par clé — la première variante d'une liste tirée au
/// hasard, qui a la forme des autres. En `multipart`, les propriétés
/// désignent des morceaux qui s'ajoutent ; toutes leurs combinaisons
/// feraient des centaines d'états pour un quart de bloc : on déclare chaque
/// propriété SEULE, à chacune de ses valeurs — `edge=bottom_east` est un
/// quart de bloc, `north=true` l'un de ses prolongements —, dans l'ordre des
/// RÈGLES. Cet ordre départage deux états de même occupation : le quart de
/// bloc du serveur déclare ses arêtes avant ses `center_axis_*`, que le codex
/// dessine avec le modèle d'une arête — le premier déclaré est l'arête.
pub fn occupations_declarees(cat: &Catalogue, bs: &Blockstate) -> Vec<(Vec<(String, String)>, u8)> {
    match bs {
        Blockstate::Variants(v) => v
            .iter()
            .map(|(cle, vars)| {
                let props: Vec<(String, String)> = cle
                    .split(',')
                    .filter_map(|p| p.split_once('='))
                    .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                    .collect();
                (props, occupation_des(cat, vars.iter().take(1)))
            })
            .collect(),
        Blockstate::Multipart(regles) => {
            let mut etats: Vec<Vec<(String, String)>> = Vec::new();
            for r in regles {
                for (k, vals) in r.quand.iter().chain(r.ou.iter().flatten()) {
                    for v in vals {
                        let e = vec![(k.trim().to_string(), v.trim().to_string())];
                        if !k.trim().is_empty() && !etats.contains(&e) {
                            etats.push(e);
                        }
                    }
                }
            }
            etats
                .into_iter()
                .map(|etat| {
                    let o = occupation_des(cat, bs.pour(&etat).into_iter());
                    (etat, o)
                })
                .collect()
        }
    }
}
