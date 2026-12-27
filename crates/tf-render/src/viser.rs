//! **Quel bloc, et quelle FACE, sous le curseur.**
//!
//! Tout ce qui se fait à la souris en dépend : poser un coin de sélection,
//! poser un bloc, en casser un, pousser-tirer une face, accrocher une
//! inférence. Sans ça, une coque ne peut rien faire d'autre que voler.
//!
//! ## Pourquoi ce n'est pas « l'intersection d'un rayon et d'une boîte »
//!
//! Un monde Minefield fait quatre-vingts milliards de blocs. On ne teste pas
//! un rayon contre chacun : on MARCHE de case en case le long du rayon, en
//! sautant à chaque fois au prochain plan de grille — l'algorithme
//! d'Amanatides et Woo. Le coût est celui de la DISTANCE parcourue, pas du
//! monde, et il ne visite que des cases que le rayon traverse vraiment.
//!
//! ## Le monde arrive par une couture, jamais par un `import`
//!
//! `viser` prend un prédicat « cette case arrête-t-elle le rayon ? ». C'est la
//! même frontière que `Formes` pour le mailleur : ce qui a besoin de savoir
//! *où* vivent les données passe par là. La sélection veut arrêter sur ce qui
//! n'est pas de l'air ; un outil de terrain voudra peut-être traverser les
//! feuillages ; un greffon décidera autre chose. Aucun des trois n'a à
//! modifier ce fichier.

use tf_mesh::forme::Face;

/// Ce qu'un rayon a touché.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touche {
    /// La case ARRÊTÉE — celle qui a dit « stop ». C'est le bloc qu'on casse,
    /// qu'on remplace, dont on lit l'état.
    pub case: [i32; 3],
    /// La case d'AVANT, celle d'où le rayon venait. C'est là qu'on pose.
    ///
    /// Rendue plutôt que recalculée par l'appelant, et c'est un piège payé
    /// dans `ExeWorldEdit` : *poser et effacer ne visent pas la même case*.
    /// Un rayon touche une FACE, donc un plan entre deux cases, et laisser
    /// chacun refaire le pas de son côté donne un outil qui pose un bloc dans
    /// le mur une fois sur deux. `None` si le rayon partait déjà DANS un
    /// solide : il n'y a pas de case d'avant.
    pub avant: Option<[i32; 3]>,
    /// La face par laquelle on est ENTRÉ dans `case`, vue de l'extérieur.
    ///
    /// `None` au même cas : partant de l'intérieur d'un solide, on n'a
    /// traversé aucune face.
    pub face: Option<Face>,
    /// Distance parcourue le long du rayon, dans l'unité de `direction`
    /// — donc en blocs si elle est normalisée.
    pub distance: f32,
}

/// Le nombre de cases qu'on accepte de traverser, quoi qu'il arrive.
///
/// Un garde-fou et non une portée : la portée se donne en `portee`. Il est là
/// pour le cas dégénéré — une direction quasi nulle, un `NaN` venu d'une
/// caméra mal initialisée — où les pas deviennent infinitésimaux et la boucle
/// ne finit jamais. Une boucle qui ne finit pas fige la fenêtre, et personne
/// ne sait dire pourquoi.
pub const PAS_MAX: u32 = 16_384;

/// Marche le long d'un rayon et rend la première case qui l'arrête.
///
/// `origine` est un point MONDE en flottants (l'œil), `direction` n'a pas
/// besoin d'être normalisée mais `portee` et `distance` s'expriment dans son
/// unité — la normaliser est donc ce qu'on veut neuf fois sur dix.
///
/// `arrete` reçoit une case et dit si le rayon s'y arrête.
pub fn viser(
    origine: [f32; 3],
    direction: [f32; 3],
    portee: f32,
    arrete: &dyn Fn([i32; 3]) -> bool,
) -> Option<Touche> {
    // Une direction nulle ou non finie ne vise rien. Le dire ici plutôt que
    // de laisser les divisions produire des `NaN` : `NaN` compare faux dans
    // les DEUX sens, donc la boucle ne s'arrêterait sur aucune condition.
    if !direction.iter().all(|c| c.is_finite())
        || !origine.iter().all(|c| c.is_finite())
        || direction.iter().all(|c| *c == 0.0)
        || !portee.is_finite()
        || portee <= 0.0
    {
        return None;
    }

    // La case de départ. Division PLANCHER : le bloc −0,5 est dans la case
    // −1, pas la case 0. C'est l'invariant du dépôt, et il vaut ici comme
    // pour les régions.
    let mut case = [
        origine[0].floor() as i32,
        origine[1].floor() as i32,
        origine[2].floor() as i32,
    ];

    // On part peut-être DANS un solide — la caméra est dans un mur. Le dire
    // tout de suite : il n'y a ni face traversée ni case d'avant, et inventer
    // l'une des deux ferait poser un bloc à un endroit arbitraire.
    if arrete(case) {
        return Some(Touche {
            case,
            avant: None,
            face: None,
            distance: 0.0,
        });
    }

    let mut pas = [0i32; 3];
    // Distance le long du rayon jusqu'au prochain plan de grille, par axe.
    let mut prochain = [f32::INFINITY; 3];
    // Ce que coûte la traversée d'une case entière, par axe.
    let mut delta = [f32::INFINITY; 3];

    for k in 0..3 {
        if direction[k] > 0.0 {
            pas[k] = 1;
            delta[k] = 1.0 / direction[k];
            prochain[k] = ((case[k] + 1) as f32 - origine[k]) / direction[k];
        } else if direction[k] < 0.0 {
            pas[k] = -1;
            delta[k] = -1.0 / direction[k];
            prochain[k] = (case[k] as f32 - origine[k]) / direction[k];
        }
        // Une composante EXACTEMENT nulle laisse `INFINITY` : le rayon ne
        // franchit jamais un plan de cet axe, donc il n'est jamais le
        // minimum. C'est ce qui rend un rayon parfaitement axial — un
        // utilisateur qui regarde droit devant — juste sans cas particulier.
    }

    let mut distance = 0.0f32;
    for _ in 0..PAS_MAX {
        // L'axe dont le plan arrive le plus tôt.
        let axe = if prochain[0] < prochain[1] && prochain[0] < prochain[2] {
            0
        } else if prochain[1] < prochain[2] {
            1
        } else {
            2
        };
        if prochain[axe] > portee {
            return None;
        }
        distance = prochain[axe];
        let precedente = case;
        case[axe] += pas[axe];
        prochain[axe] += delta[axe];

        if arrete(case) {
            // La face TRAVERSÉE est celle du côté d'où l'on vient : en
            // avançant vers +X on entre par la face −X. L'inverser ferait
            // poser les blocs de l'autre côté du mur, ce qui se lit « l'outil
            // vise à côté » et ne désigne pas la cause.
            let face = match (axe, pas[axe] > 0) {
                (0, true) => Face::MoinsX,
                (0, false) => Face::PlusX,
                (1, true) => Face::MoinsY,
                (1, false) => Face::PlusY,
                (2, true) => Face::MoinsZ,
                _ => Face::PlusZ,
            };
            return Some(Touche {
                case,
                avant: Some(precedente),
                face: Some(face),
                distance,
            });
        }
    }
    // Le garde-fou a parlé : plutôt rendre « rien » qu'une case tirée au sort
    // après seize mille pas.
    let _ = distance;
    None
}

/// **Là où un rayon rencontre le PLAN DE RÉFÉRENCE** `y = h` — pour viser
/// dans un monde où il n'y a rien à toucher.
///
/// Dans un monde vide, un rayon ne rencontre aucun bloc : sans plan, on ne
/// pourrait poser ni un coin de sélection, ni un bloc, ni un composant. Le
/// plan joue le rôle d'un SOL : venu d'au-dessus, on touche le dessus de la
/// case juste sous lui, et l'on poserait sur lui ; venu d'en dessous,
/// l'inverse. C'est la forme exacte d'une touche de bloc — `case`, `avant`,
/// `face` — donc tout ce qui vise s'en sert sans le savoir.
///
/// `h` est une frontière de cases : le plan `y = 64` sépare la case 63 de la
/// 64. `None` si le rayon est parallèle au plan, s'en éloigne, ou le
/// rencontre au-delà de la portée.
pub fn viser_plan(origine: [f32; 3], direction: [f32; 3], portee: f32, h: i32) -> Option<Touche> {
    viser_frontiere(origine, direction, portee, 1, h)
}

/// **Là où un rayon rencontre une FRONTIÈRE de cases** perpendiculaire à
/// `axe` (0 = X, 1 = Y, 2 = Z) : le plan `coordonnée = h`, entre la case
/// `h − 1` et la case `h`. Le plan de référence en est le cas `axe = 1` ;
/// le pan d'un mur, celui d'une face quelconque, en sont les autres — c'est
/// ce que vise un outil qui TRACE sur la face d'un mur.
///
/// Même forme de réponse : `case` est la case de l'autre côté du plan vu
/// depuis l'origine, `avant` celle d'où l'on vient, `face` celle par
/// laquelle on entre. Mêmes refus : parallèle, derrière, au-delà de la
/// portée, ou un rayon qui n'est pas un nombre.
pub fn viser_frontiere(
    origine: [f32; 3],
    direction: [f32; 3],
    portee: f32,
    axe: usize,
    h: i32,
) -> Option<Touche> {
    if axe > 2 || !direction.iter().all(|c| c.is_finite()) || !origine.iter().all(|c| c.is_finite())
    {
        return None;
    }
    // Parallèle, la division rend un infini ou `NaN` — l'œil posé sur le
    // plan —, que la portée refuse. Pas de garde « presque parallèle » : un
    // rayon RASANT coupe le plan là où le demi-monde plein l'arrêterait, et
    // le refuser ferait dire « rien » à la frontière là où le monde dit « un
    // bloc ».
    let t = (h as f32 - origine[axe]) / direction[axe];
    if !(t > 0.0 && t <= portee) {
        return None;
    }
    let mut case = [0i32; 3];
    for (k, c) in case.iter_mut().enumerate() {
        *c = (origine[k] + direction[k] * t).floor() as i32;
    }
    let mut avant = case;
    // Venu du côté des coordonnées croissantes, on entre par la face +axe
    // dans la case d'en dessous ; venu de l'autre côté, l'inverse — la règle
    // de la traversée de `viser`, sur un seul plan.
    let face = if direction[axe] < 0.0 {
        case[axe] = h - 1;
        avant[axe] = h;
        [Face::PlusX, Face::PlusY, Face::PlusZ][axe]
    } else {
        case[axe] = h;
        avant[axe] = h - 1;
        [Face::MoinsX, Face::MoinsY, Face::MoinsZ][axe]
    };
    Some(Touche {
        case,
        avant: Some(avant),
        face: Some(face),
        distance: t,
    })
}

/// **Le point de l'écran sous un pixel de souris**, en coordonnées
/// normalisées : ce que [`rayon_ecran`] prend.
///
/// Le sens vertical se retourne ICI, une fois : une souris compte ses pixels
/// depuis le HAUT, l'espace normalisé compte depuis le BAS. Laisser chaque
/// appelant refaire `1 - 2 * y / hauteur`, c'était autant d'endroits où
/// retrouver le signe — et un axe inversé donne un outil qui vise
/// symétriquement, plausible et faux.
///
/// `pixel` est en pixels PHYSIQUES, comme la taille de la surface : c'est ce
/// que la fenêtre donne pour les deux. Mélanger des pixels logiques et une
/// taille physique ferait viser d'autant plus à côté que l'écran est mis à
/// l'échelle — juste sur la machine du développeur, faux sur un portable.
pub fn ndc_du_pixel(pixel: [f32; 2], taille: [u32; 2]) -> [f32; 2] {
    let (l, h) = (taille[0].max(1) as f32, taille[1].max(1) as f32);
    [pixel[0] / l * 2.0 - 1.0, 1.0 - pixel[1] / h * 2.0]
}

/// La direction d'un rayon partant de l'œil vers un point de l'ÉCRAN.
///
/// `ndc` est en coordonnées normalisées : −1 à gauche et en BAS, +1 à droite
/// et en haut. Le centre de l'écran est `[0, 0]`. Depuis une souris, on les
/// obtient par [`ndc_du_pixel`] — c'est lui qui retourne le sens vertical.
pub fn rayon_ecran(camera: &crate::camera::Camera, ndc: [f32; 2], aspect: f32) -> [f32; 3] {
    camera.rayon(ndc, aspect).1
}
