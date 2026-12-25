//! Une caméra, et rien de plus qu'il n'en faut.

use bytemuck::{Pod, Zeroable};

/// Ce que les shaders reçoivent. Tout en `vec4` : la correspondance avec le
/// WGSL se LIT au lieu de reposer sur les règles de bourrage (un `vec3`
/// s'aligne sur seize octets — piège déjà payé).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct CameraGpu {
    pub vue_projection: [[f32; 4]; 4],
    /// L'œil en coordonnées HOMOGÈNES. `w = 1` : un point, celui d'une
    /// perspective. `w = 0` : une DIRECTION, vers l'observateur — celle d'une
    /// projection orthogonale, où tous les rayons sont parallèles. Le shader
    /// en tire « vers l'œil » d'une seule écriture, `oeil.xyz − monde × w`,
    /// sans brancher sur la projection.
    pub oeil: [f32; 4],
    /// La COUPE : `xyz` sa normale, `w` sa distance — tout à zéro sans
    /// coupe. Le shader ôte ce qui est du côté de la normale, au-delà de la
    /// distance (voir [`Coupe`]).
    pub coupe: [f32; 4],
}

/// **Une coupe** : le demi-espace qui ne se dessine pas — tout point `p` du
/// côté de la `normale` au-delà de `distance` (`normale · p > distance`).
///
/// La vue en plan coupe à l'HORIZONTALE (la normale vers le haut, on ôte le
/// dessus) ; une élévation coupée, à la VERTICALE (la normale vers l'œil, on
/// ôte ce qui est devant). Ce qu'elle tranche se remplit d'un aplat, le
/// poché, et ce qu'elle ôte ne se vise pas : une seule règle pour l'image et
/// pour la souris ([`Coupe::laisse_voir`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coupe {
    /// Unitaire, du côté de ce qu'on ÔTE.
    pub normale: [f32; 3],
    pub distance: f32,
}

impl Coupe {
    /// Rien au-dessus de `y` : la coupe d'un plan.
    pub fn horizontale(y: f32) -> Coupe {
        Coupe {
            normale: [0.0, 1.0, 0.0],
            distance: y,
        }
    }

    /// **Rien devant un plan vertical** : celui qui passe par `point`, face
    /// à un regard horizontal de direction `regard` — ce qui est entre l'œil
    /// et le plan est ôté. La composante verticale du regard est ignorée :
    /// une élévation regarde à l'horizontale.
    pub fn verticale(point: [f32; 3], regard: [f32; 3]) -> Coupe {
        let n = normaliser([-regard[0], 0.0, -regard[2]]);
        Coupe {
            normale: n,
            distance: produit_scalaire(n, point),
        }
    }

    /// La hauteur d'une coupe horizontale — `None` pour une autre.
    pub fn hauteur(&self) -> Option<f32> {
        (self.normale == [0.0, 1.0, 0.0]).then_some(self.distance)
    }

    /// Ce point est-il ôté ? — la règle du shader, à l'identique.
    pub fn ote(&self, p: [f32; 3]) -> bool {
        produit_scalaire(self.normale, p) > self.distance
    }

    /// **Un bloc se voit-il encore ?** — s'il en reste un morceau en deçà de
    /// la coupe : son coin le plus BAS selon la normale n'est pas ôté. Un
    /// bloc entièrement ôté n'est pas à l'écran ; le viser ferait casser,
    /// poser ou sélectionner ce qu'on ne voit pas.
    pub fn laisse_voir(&self, q: [i32; 3]) -> bool {
        let mut bas = 0.0;
        for (n, q) in self.normale.into_iter().zip(q) {
            // Le coin qui minimise `n · p` : la face basse de la case si la
            // normale monte sur cet axe, la face haute sinon.
            let c = q as f32 + if n < 0.0 { 1.0 } else { 0.0 };
            bas += n * c;
        }
        bas < self.distance
    }

    /// **Resserre une emprise de cases** — `min` inclus, `max` exclu — sur
    /// ce que la coupe laisse voir, quand elle suit un axe, sans jamais la
    /// retourner. Exactement : une case gardée est une case que
    /// [`Coupe::laisse_voir`] montre. Une coupe penchée la laisse telle
    /// quelle : plus large que nécessaire, jamais fausse.
    pub fn resserrer(&self, mut min: [i32; 3], mut max: [i32; 3]) -> ([i32; 3], [i32; 3]) {
        for k in 0..3 {
            let seul = (0..3).all(|j| j == k || self.normale[j] == 0.0);
            if !seul {
                continue;
            }
            if self.normale[k] == 1.0 {
                // Visible : `q < d`, donc tout ce qui est sous `⌈d⌉`.
                max[k] = max[k].min(self.distance.ceil() as i32).max(min[k]);
            } else if self.normale[k] == -1.0 {
                // Visible : `−(q + 1) < d`, c'est-à-dire `q > −d − 1`, donc à
                // partir de `⌊−d⌋`.
                min[k] = min[k].max((-self.distance).floor() as i32).min(max[k]);
            }
        }
        (min, max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub oeil: [f32; 3],
    pub cible: [f32; 3],
    /// Champ de vision vertical, en radians — sans effet en projection
    /// orthogonale.
    pub fov: f32,
    pub proche: f32,
    pub loin: f32,
    /// Le HAUT de l'écran, dans le monde : le haut du monde, sauf quand le
    /// regard est vertical. Il est alors colinéaire au regard, leur produit
    /// vectoriel est nul et la base de la vue dégénère — l'image tournerait
    /// d'un quart de tour sans prévenir. La vue en plan le donne donc :
    /// c'est le nord de l'écran.
    pub haut: [f32; 3],
    /// `Some(demi_hauteur)` : une projection ORTHOGONALE, l'image couvrant
    /// `2 × demi_hauteur` blocs de haut. `None` : la perspective du vol.
    pub ortho: Option<f32>,
    /// Le demi-espace qui ne se dessine pas — la COUPE d'un plan ou d'une
    /// élévation. Ce qu'elle tranche se remplit d'un aplat (le poché), au
    /// lieu de laisser voir l'envers des faces.
    pub coupe: Option<Coupe>,
}

impl Default for Camera {
    /// Une perspective de 50°, sans coupe, qui regarde vers le sud depuis
    /// l'origine. Ce qui sert à quelque chose se pose champ par champ — le
    /// défaut évite seulement de recopier les champs qu'un appelant n'a pas
    /// à connaître.
    fn default() -> Camera {
        Camera {
            oeil: [0.0; 3],
            cible: [0.0, 0.0, 1.0],
            fov: 50f32.to_radians(),
            proche: 0.1,
            loin: 4096.0,
            haut: [0.0, 1.0, 0.0],
            ortho: None,
            coupe: None,
        }
    }
}

fn soustraire(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn produit_vectoriel(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// D'où un cadrage regarde une boîte quand rien ne dit d'où : du sud-est, un
/// peu au-dessus — trois faces visibles, aucune de face.
pub const TROIS_QUARTS: [f32; 3] = [0.62, 0.45, 0.65];

fn normaliser(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n < 1e-9 {
        return [0.0, 0.0, 1.0];
    }
    [v[0] / n, v[1] / n, v[2] / n]
}

fn produit_scalaire(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Camera {
    /// Cadre la caméra sur une boîte, vue de trois quarts.
    ///
    /// La distance se calcule depuis le RAYON de la boîte et le champ de
    /// vision : la deviner ferait sortir le build du cadre dès qu'il change de
    /// taille, et c'est précisément ce qu'une capture automatique doit éviter.
    pub fn cadrer(min: [f32; 3], max: [f32; 3], aspect: f32) -> Camera {
        Camera::cadrer_depuis(min, max, aspect, TROIS_QUARTS)
    }

    /// **Le même cadrage, depuis un autre côté** : l'œil part du centre de la
    /// boîte dans la direction `vers_l_oeil`, à la distance où la boîte tient
    /// dans l'image. C'est ce qui montre une note posée sur une face NORD
    /// depuis le nord — de trois quarts, on la verrait par le dos du bloc.
    ///
    /// Une direction nulle ou qui n'est pas un nombre retombe sur les trois
    /// quarts : un œil posé sur le centre ne regarderait nulle part.
    pub fn cadrer_depuis(
        min: [f32; 3],
        max: [f32; 3],
        aspect: f32,
        vers_l_oeil: [f32; 3],
    ) -> Camera {
        let centre = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        ];
        let demi = [
            (max[0] - min[0]) * 0.5,
            (max[1] - min[1]) * 0.5,
            (max[2] - min[2]) * 0.5,
        ];
        let rayon = (demi[0] * demi[0] + demi[1] * demi[1] + demi[2] * demi[2])
            .sqrt()
            .max(1.0);
        let fov = 50f32.to_radians();
        // Le champ HORIZONTAL est le plus serré quand l'image est haute : on
        // prend le plus contraignant des deux, sinon un build large déborde.
        let fov_utile = if aspect < 1.0 {
            2.0 * ((fov * 0.5).tan() * aspect).atan()
        } else {
            fov
        };
        let distance = rayon / (fov_utile * 0.5).sin() * 1.15;
        let n2 = produit_scalaire(vers_l_oeil, vers_l_oeil);
        let dir = normaliser(if n2.is_finite() && n2 > 1e-12 {
            vers_l_oeil
        } else {
            TROIS_QUARTS
        });
        Camera {
            oeil: [
                centre[0] + dir[0] * distance,
                centre[1] + dir[1] * distance,
                centre[2] + dir[2] * distance,
            ],
            cible: centre,
            fov,
            proche: (distance * 0.01).max(0.05),
            loin: distance * 4.0 + rayon * 4.0,
            ..Camera::default()
        }
    }

    /// La base de la vue : `(avant, droite, haut)`, orthonormée.
    ///
    /// UNE fois, ici : la matrice et le rayon sous le curseur s'en servent
    /// tous les deux, et deux copies divergeraient sur un signe — le rayon
    /// viserait à côté de ce que l'image montre, de plus en plus loin du
    /// centre.
    pub fn base(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let avant = normaliser(soustraire(self.cible, self.oeil));
        let droite = normaliser(produit_vectoriel(avant, self.haut));
        let haut = produit_vectoriel(droite, avant);
        (avant, droite, haut)
    }

    /// **Le rayon sous un point de l'écran** : son ORIGINE et sa direction.
    ///
    /// `ndc` va de −1 à +1, le bas et la gauche en négatif. En perspective,
    /// tous les rayons partent de l'œil. En projection orthogonale, ils ont
    /// tous la MÊME direction et partent de points différents : un rayon qui
    /// partirait de l'œil viserait le centre de l'image quel que soit le
    /// curseur — juste au centre, faux partout ailleurs.
    pub fn rayon(&self, ndc: [f32; 2], aspect: f32) -> ([f32; 3], [f32; 3]) {
        let (avant, droite, haut) = self.base();
        match self.ortho {
            Some(demi) => {
                let (dx, dy) = (ndc[0] * demi * aspect, ndc[1] * demi);
                let mut o = self.oeil;
                for k in 0..3 {
                    o[k] += droite[k] * dx + haut[k] * dy;
                }
                (o, avant)
            }
            None => {
                // La demi-hauteur du plan à une unité : la même tangente que
                // la matrice de projection. Un facteur différent ferait viser
                // à côté du curseur, de plus en plus loin du centre — le
                // défaut qu'on croit être un décalage de souris.
                let t = (self.fov * 0.5).tan();
                let mut d = [0.0f32; 3];
                for k in 0..3 {
                    d[k] = avant[k] + droite[k] * (ndc[0] * t * aspect) + haut[k] * (ndc[1] * t);
                }
                (self.oeil, normaliser(d))
            }
        }
    }

    /// **L'inverse de [`Camera::rayon`]** : où un point du monde tombe à
    /// l'écran, en NDC (−1 à gauche et en bas, +1 à droite et en haut).
    /// `None` pour un point derrière l'œil, ou dans son plan — sa projection
    /// n'existe pas, et la renvoyer quand même la retournerait à l'écran.
    ///
    /// Construite sur la même [`Camera::base`] et la même tangente que le
    /// rayon : c'est ce qui garantit qu'un point vu sous un pixel revient sur
    /// ce pixel, ce qu'un test croise. Une seconde formule — tirée de la
    /// matrice, par exemple — finirait par en différer d'un facteur, et le
    /// lasso sélectionnerait à côté de ce qu'on a entouré.
    pub fn projeter(&self, p: [f32; 3], aspect: f32) -> Option<[f32; 2]> {
        let (avant, droite, haut) = self.base();
        let v = [
            p[0] - self.oeil[0],
            p[1] - self.oeil[1],
            p[2] - self.oeil[2],
        ];
        let (x, y) = (produit_scalaire(v, droite), produit_scalaire(v, haut));
        match self.ortho {
            Some(demi) => {
                let (lx, ly) = (demi * aspect, demi);
                (lx > 0.0 && ly > 0.0).then(|| [x / lx, y / ly])
            }
            None => {
                let z = produit_scalaire(v, avant);
                if z <= 1e-6 {
                    return None;
                }
                let t = (self.fov * 0.5).tan();
                Some([x / (z * t * aspect), y / (z * t)])
            }
        }
    }

    pub fn gpu(&self, aspect: f32) -> CameraGpu {
        let (avant, droite, haut) = self.base();

        // Vue : la base inversée, appliquée à l'œil.
        let vue = [
            [droite[0], haut[0], -avant[0], 0.0],
            [droite[1], haut[1], -avant[1], 0.0],
            [droite[2], haut[2], -avant[2], 0.0],
            [
                -produit_scalaire(droite, self.oeil),
                -produit_scalaire(haut, self.oeil),
                produit_scalaire(avant, self.oeil),
                1.0,
            ],
        ];

        // Projection en profondeur 0..1 — la convention de wgpu, pas celle
        // d'OpenGL. Se tromper de convention donne une image où TOUT est
        // derrière le plan proche, donc noire, sans la moindre erreur.
        let proj = match self.ortho {
            None => {
                let f = 1.0 / (self.fov * 0.5).tan();
                let a = self.loin / (self.proche - self.loin);
                [
                    [f / aspect, 0.0, 0.0, 0.0],
                    [0.0, f, 0.0, 0.0],
                    [0.0, 0.0, a, -1.0],
                    [0.0, 0.0, a * self.proche, 0.0],
                ]
            }
            // Orthogonale : `w` reste 1, donc la taille à l'écran ne dépend
            // plus de la distance — deux murs de même largeur ont la même
            // largeur, à n'importe quelle hauteur. La profondeur va de 0 au
            // plan proche à 1 au plan lointain, linéairement.
            Some(demi) => {
                let demi = demi.max(1e-3);
                let p = 1.0 / (self.loin - self.proche).max(1e-3);
                [
                    [1.0 / (demi * aspect), 0.0, 0.0, 0.0],
                    [0.0, 1.0 / demi, 0.0, 0.0],
                    [0.0, 0.0, -p, 0.0],
                    [0.0, 0.0, -self.proche * p, 1.0],
                ]
            }
        };

        let mut vp = [[0.0f32; 4]; 4];
        for i in 0..4 {
            for j in 0..4 {
                let mut s = 0.0;
                for k in 0..4 {
                    s += vue[i][k] * proj[k][j];
                }
                vp[i][j] = s;
            }
        }
        CameraGpu {
            vue_projection: vp,
            oeil: match self.ortho {
                None => [self.oeil[0], self.oeil[1], self.oeil[2], 1.0],
                Some(_) => [-avant[0], -avant[1], -avant[2], 0.0],
            },
            coupe: match self.coupe {
                Some(c) => [c.normale[0], c.normale[1], c.normale[2], c.distance],
                None => [0.0; 4],
            },
        }
    }
}
