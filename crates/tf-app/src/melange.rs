//! **Le mélange pondéré, tel qu'on le règle à la souris** — la palette d'un
//! générateur de sentiers : une grille de blocs, chacun son POIDS ; la
//! molette en met plus ou moins, un clic le retire, la recherche en ajoute,
//! et « Assortir » propose le bloc dont la couleur va avec ce qui est déjà
//! là.
//!
//! Pur : un mélange est la valeur même du catalogue (`Valeur::Melange`,
//! `(poids, bloc)`), et chaque geste la réécrit — l'interface ne fait que
//! les appeler. « Assortir » n'a rien d'un tirage : c'est le bloc le plus
//! PROCHE, en OKLab, de la couleur moyenne du mélange, que le mélange n'a
//! pas encore. Le même mélange propose donc toujours le même bloc, et le
//! proposer l'ajoute : la moyenne bouge, le clic suivant en propose un
//! autre.

use tf_assets::couleur::{ecart, oklab, Couleurs};

use crate::vignettes::nom_du_bloc;

/// Le poids le plus lourd d'un bloc : celui que le formulaire permettait
/// déjà de taper.
pub const POIDS_MAX: u32 = 1000;

/// **Ajoute un bloc** au mélange — d'un poids de plus s'il y est déjà, par
/// son NOM ET son état : deux entrées pour le même bloc se liraient comme
/// deux blocs. Un texte vide n'ajoute rien.
pub fn ajouter(entrees: &mut Vec<(u32, String)>, cle: &str) -> bool {
    let cle = cle.trim();
    if cle.is_empty() {
        return false;
    }
    match entrees.iter_mut().find(|(_, b)| b == cle) {
        Some((poids, _)) => *poids = (*poids + 1).min(POIDS_MAX),
        None => entrees.push((1, cle.to_string())),
    }
    true
}

/// **Le poids d'une entrée, plus ou moins `pas`** — la molette. Jamais
/// moins d'UN : un bloc à zéro ne pose rien mais reste affiché, ce qui se
/// lit comme un bloc qui compte ; on le retire d'un clic. Jamais plus que
/// [`POIDS_MAX`].
pub fn ajuster(entrees: &mut [(u32, String)], i: usize, pas: i64) -> bool {
    let Some((poids, _)) = entrees.get_mut(i) else {
        return false;
    };
    let nouveau = (*poids as i64 + pas).clamp(1, POIDS_MAX as i64) as u32;
    let change = nouveau != *poids;
    *poids = nouveau;
    change
}

/// La part de chaque entrée, de 0 à 1 ; toutes à zéro si rien ne pèse.
pub fn parts(entrees: &[(u32, String)]) -> Vec<f32> {
    let total: u64 = entrees.iter().map(|(p, _)| *p as u64).sum();
    entrees
        .iter()
        .map(|(p, _)| {
            if total == 0 {
                0.0
            } else {
                *p as f32 / total as f32
            }
        })
        .collect()
}

/// **Le bloc qui va avec le mélange** : le plus proche, en OKLab, de sa
/// couleur moyenne — pondérée, mêlée en LINÉAIRE —, parmi les cubes opaques
/// du pack que le mélange n'a pas encore — `stone` et `minecraft:stone[…]`
/// sont le même bloc (`nom_du_bloc`). À égalité, le premier nom dans
/// l'ordre de la table, qui est rangée : le même mélange donne toujours le
/// même bloc. `None` quand aucun bloc du mélange n'a de couleur connue, ou
/// qu'il ne reste rien à proposer.
pub fn assortir(entrees: &[(u32, String)], couleurs: &Couleurs) -> Option<String> {
    let mut somme = [0f64; 3];
    let mut poids = 0f64;
    for (p, cle) in entrees {
        if let Some(c) = couleurs.de(&nom_du_bloc(cle)) {
            for (s, l) in somme.iter_mut().zip(c.lineaire) {
                *s += *p as f64 * l as f64;
            }
            poids += *p as f64;
        }
    }
    if poids <= 0.0 {
        return None;
    }
    let cible = oklab(somme.map(|s| (s / poids) as f32));
    let deja: Vec<String> = entrees.iter().map(|(_, b)| nom_du_bloc(b)).collect();
    couleurs
        .blocs()
        .iter()
        .filter(|b| b.cube && b.opaque && !deja.contains(&b.nom))
        .map(|b| (ecart(b.oklab, cible), &b.nom))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n.clone())
}
