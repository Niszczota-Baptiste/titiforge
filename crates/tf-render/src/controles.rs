//! Le pilotage de la caméra, et la répartition des boutons.
//!
//! **Par défaut, le point fixe est le JOUEUR, jamais le build.** Tourner fait
//! pivoter le regard autour de l'œil ; l'œil ne bouge pas. C'est ce que fait
//! Minecraft, donc ce que la main de quiconque construit sait déjà faire — et
//! une habitude de jeu ne se rééduque pas, elle se sert.
//!
//! **L'ORBITE est l'autre pilotage, et il se CHOISIT** ([`Orbite`]) : un point
//! qu'on désigne devient le point fixe, et l'œil tourne autour à distance — la
//! caméra de la CAO, à la souris seule. Une première orbite avait été écrite,
//! puis retirée : elle était IMPOSÉE, et devait décider d'un pivot à chaque
//! bascule de mode — le seul morceau de ce module qui était difficile à rendre
//! juste. Ici personne ne devine : c'est la main qui désigne le point, et
//! revenir au vol laisse l'œil exactement où l'orbite l'avait mené. Les
//! boutons ne changent pas de rôle — la molette enfoncée tourne, avec Maj
//! elle glisse, roulée elle avance (ou approche) ; gauche et droit restent aux
//! outils.
//!
//! ## La répartition des boutons
//!
//! | Geste | Effet |
//! |---|---|
//! | **Molette ENFONCÉE**, glisser | tourner le regard |
//! | Molette enfoncée + Maj, glisser | se déplacer de côté et en hauteur |
//! | Molette, rouler | avancer et reculer |
//! | **Clic gauche** | à la sélection et aux outils |
//! | **Clic droit** | à la sélection et aux outils |
//!
//! C'est la caméra de SketchUp (molette) et la sélection de WorldEdit (gauche
//! = coin 1, droit = coin 2) réunies sans se marcher dessus. Donner la caméra
//! au clic droit coûterait l'un des deux coins de WorldEdit, et c'est le geste
//! que tout utilisateur de WorldEdit connaît par cœur.
//!
//! Le piège en creux est celui d'`ExeWorldEdit` : *un outil qui coupe la
//! caméra entière enferme l'utilisateur*. Ici il ne peut pas se produire — la
//! caméra a un bouton à elle, qu'aucun outil ne prend.
//!
//! ## Ce que le module NE fait pas
//!
//! Il ne connaît ni fenêtre, ni `winit`, ni souris : il prend des ANGLES et
//! des distances déjà décidés, et rend une `Camera`. C'est la même frontière
//! que celle du mailleur avec les packs de ressources — ce qui se teste sans
//! écran doit pouvoir se tester sans écran.

use crate::camera::Camera;

/// Les deux modes de travail.
///
/// Nommés d'après ce qu'ils FONT, pas d'après les outils qu'ils imitent :
/// WorldEdit et MCEdit transforment ce qui existe, SketchUp permet de
/// concevoir. C'est la distinction de `docs/VISION.md`, et elle survivra aux
/// noms de ces trois logiciels.
///
/// **La caméra ne dépend PAS du mode** : vol ou orbite est un choix à part,
/// qui vaut dans les deux. Ce qui change est ce que font le clic gauche et le
/// clic droit — un VOLUME d'un côté, des ENTITÉS de l'autre. C'est pour ça que
/// le mode vit ici, avec la répartition des boutons, et pas dans la caméra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Transformer ce qui existe. Gauche et droit posent les deux coins d'une
    /// sélection, comme WorldEdit.
    #[default]
    Edition,
    /// Concevoir. Gauche et droit désignent des faces, des arêtes, des
    /// composants.
    Conception,
}

/// L'inclinaison maximale, à un cheveu de la verticale.
///
/// **Pas π/2 exactement.** À la verticale pile, la direction du regard est
/// colinéaire au « haut » du monde, leur produit vectoriel est nul, et la base
/// de la vue devient dégénérée : l'image bascule d'un quart de tour sans
/// prévenir. Un demi-degré de marge coûte ce qu'on ne voit pas et évite ce
/// qu'on ne comprend pas. Minecraft fait exactement pareil.
pub const PENTE_MAX: f32 = std::f32::consts::FRAC_PI_2 - 0.0087;

/// La direction que regardent un cap et une pente.
///
/// Une seule fois, ici : tout ce qui s'oriente s'en sert, et deux copies de la
/// même trigonométrie finissent par diverger sur un signe — c'est arrivé
/// quatre fois dans ce dépôt, sur les rotations de modèles.
/// **La DROITE de l'écran, posée à l'horizontale** : le regard de cap
/// `cap`, tourné d'un quart de tour dans le sens des aiguilles d'une montre
/// vu d'en haut — regarder l'est met le SUD à droite.
///
/// Une fonction, parce que le pas de côté et le panoramique la prenaient
/// chacun en recopie, et que la recopie était le côté GAUCHE : `D` faisait
/// aller à gauche, et le panoramique tirait le monde à l'inverse de la main.
/// Aucun test ne regardait le SENS d'un pas de côté, seulement qu'il restait
/// horizontal. C'est `Camera::base` qui décide de l'image ; un test croise
/// les deux.
pub fn cote_droit(cap: f32) -> [f32; 3] {
    let (s, c) = cap.sin_cos();
    [-s, 0.0, c]
}

pub fn direction(cap: f32, pente: f32) -> [f32; 3] {
    let (sc, cc) = cap.sin_cos();
    let (sp, cp) = pente.sin_cos();
    [cc * cp, sp, sc * cp]
}

/// Le cap et la pente d'une direction — l'inverse de `direction`.
pub fn angles(d: [f32; 3]) -> (f32, f32) {
    let plat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    (d[2].atan2(d[0]), d[1].atan2(plat))
}

/// Où est le joueur, et où il regarde. **Rien d'autre.**
///
/// Pas de pivot, pas de rayon, pas de cible : en vol, le point fixe est
/// l'œil. Tourner change les angles et laisse la position ; se déplacer change
/// la position et laisse les angles. Les deux gestes sont indépendants, et
/// c'est ce qui rend le pilotage prévisible. L'orbite ne l'enrichit pas : elle
/// la CONTRAINT ([`Orbite::vue`]), donc tout ce qui lit une `Vue` — l'image, la
/// visée, la résidence — n'a rien à savoir d'elle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vue {
    pub position: [f32; 3],
    /// Lacet, en radians. 0 regarde vers +X (l'Est), et croît vers +Z (le Sud).
    pub cap: f32,
    /// Tangage, en radians. Positif regarde vers le haut.
    pub pente: f32,
}

impl Vue {
    pub fn nouvelle(position: [f32; 3], cap: f32, pente: f32) -> Vue {
        Vue {
            position,
            cap,
            pente: pente.clamp(-PENTE_MAX, PENTE_MAX),
        }
    }

    /// Celle qui regarde une boîte, cadrée de trois quarts.
    ///
    /// Ce n'est PAS une orbite : on se pose au point d'où la boîte tient dans
    /// le cadre, et on regarde dans sa direction. Ensuite on vole, comme
    /// partout ailleurs.
    pub fn cadrer(min: [f32; 3], max: [f32; 3], aspect: f32) -> Vue {
        Vue::cadrer_depuis(min, max, aspect, crate::camera::TROIS_QUARTS)
    }

    /// Celle qui regarde une boîte depuis le côté `vers_l_oeil`
    /// ([`Camera::cadrer_depuis`]) — la même distance, un autre point de vue.
    pub fn cadrer_depuis(min: [f32; 3], max: [f32; 3], aspect: f32, vers_l_oeil: [f32; 3]) -> Vue {
        let c = Camera::cadrer_depuis(min, max, aspect, vers_l_oeil);
        let (cap, pente) = angles([
            c.cible[0] - c.oeil[0],
            c.cible[1] - c.oeil[1],
            c.cible[2] - c.oeil[2],
        ]);
        Vue::nouvelle(c.oeil, cap, pente)
    }

    /// **Tourner : le regard pivote, l'œil ne bouge pas.**
    ///
    /// La pente est BORNÉE, jamais enroulée. Passer par-dessus la tête
    /// retourne l'image, et c'est le défaut qu'on met des heures à décrire
    /// alors qu'il suffit de ne pas le permettre.
    pub fn tourner(&mut self, d_cap: f32, d_pente: f32) {
        self.cap += d_cap;
        self.pente = (self.pente + d_pente).clamp(-PENTE_MAX, PENTE_MAX);
    }

    /// Avancer de `avant` le long du regard, `droite` sur le côté, `haut`
    /// vers le ciel du MONDE.
    ///
    /// La verticale est celle du monde et pas celle de la caméra : sinon
    /// « monter » en regardant le sol fait reculer, ce que personne n'attend
    /// d'un vol de créatif. Le côté est pris dans le PLAN, pour la même
    /// raison — un pas de côté en piqué ne doit pas plonger.
    pub fn deplacer(&mut self, avant: f32, droite: f32, haut: f32) {
        let d = direction(self.cap, self.pente);
        let cote = cote_droit(self.cap);
        for k in 0..3 {
            self.position[k] += d[k] * avant + cote[k] * droite;
        }
        self.position[1] += haut;
    }

    /// Le panoramique de la molette enfoncée + Maj : de côté et en hauteur,
    /// dans le plan de l'écran.
    ///
    /// Le « haut » est ici celui de l'ÉCRAN, incliné comme le regard, parce
    /// qu'un panoramique suit la souris : tirer vers le haut de l'écran doit
    /// faire monter ce qu'on voit, pas partir à la verticale quand on regarde
    /// déjà le ciel.
    pub fn glisser(&mut self, droite: f32, haut: f32) {
        let d = direction(self.cap, self.pente);
        let cote = cote_droit(self.cap);
        let vrai_haut = [-d[0] * d[1], d[0] * d[0] + d[2] * d[2], -d[2] * d[1]];
        let n = (vrai_haut[0] * vrai_haut[0]
            + vrai_haut[1] * vrai_haut[1]
            + vrai_haut[2] * vrai_haut[2])
            .sqrt()
            .max(1e-6);
        for k in 0..3 {
            self.position[k] += cote[k] * droite + vrai_haut[k] / n * haut;
        }
    }

    /// La caméra correspondante. `modele` fournit le champ de vision et les
    /// plans — ce que le pilotage n'a pas à connaître.
    pub fn camera(&self, modele: &Camera) -> Camera {
        let d = direction(self.cap, self.pente);
        Camera {
            oeil: self.position,
            cible: [
                self.position[0] + d[0],
                self.position[1] + d[1],
                self.position[2] + d[2],
            ],
            ..*modele
        }
    }
}

/// Un cran de molette en orbite rapproche de 15 % : un FACTEUR, comme le zoom
/// du plan — le geste est le même le nez sur une porte et au-dessus d'une
/// ville (le piège du zoom à pas fixe, déjà payé).
pub const FACTEUR_ORBITE: f32 = 0.85;

/// Les distances de l'œil au pivot, en blocs : d'un bloc et demi — on
/// regarde une porte — à deux mille — une ville entière, comme le plan.
pub const DISTANCE_ORBITE: (f32, f32) = (1.5, 2048.0);

/// **L'orbite : un point CHOISI est le point fixe**, et l'œil tourne autour,
/// à distance.
///
/// Le pivot est toujours au CENTRE de l'image : l'œil est sur la droite qui
/// le traverse, en arrière de `distance`. L'orbite ne porte donc que ce
/// point et cette distance ; le cap et la pente restent ceux de la [`Vue`],
/// qu'elle contraint — tourner autour tourne le REGARD dans le même sens que
/// le vol, c'est l'œil qui suit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orbite {
    pub pivot: [f32; 3],
    /// Bornée par [`DISTANCE_ORBITE`].
    pub distance: f32,
}

impl Orbite {
    /// **L'orbite autour de `pivot`, depuis `vue`** : le regard ne change
    /// pas, l'œil GLISSE jusqu'à mettre le pivot au centre de l'image, à la
    /// distance qui les séparait — le double-clic de molette de SketchUp,
    /// qui recentre sans tourner. Une rotation vers le point aurait pu passer
    /// la verticale ; une translation garde une pente qui existait.
    ///
    /// `None` pour un pivot qui n'est pas un point : une caméra en `NaN`
    /// affiche du noir, sans erreur.
    pub fn autour(vue: &Vue, pivot: [f32; 3]) -> Option<(Orbite, Vue)> {
        if !pivot.iter().all(|c| c.is_finite()) {
            return None;
        }
        let d2: f32 = (0..3).map(|k| (pivot[k] - vue.position[k]).powi(2)).sum();
        let o = Orbite {
            pivot,
            distance: d2.sqrt().clamp(DISTANCE_ORBITE.0, DISTANCE_ORBITE.1),
        };
        Some((o, o.vue(vue.cap, vue.pente)))
    }

    /// **La vue que l'orbite donne** à ce cap et cette pente — bornée, comme
    /// toute pente : l'œil est derrière le pivot, à `distance`.
    pub fn vue(&self, cap: f32, pente: f32) -> Vue {
        let pente = pente.clamp(-PENTE_MAX, PENTE_MAX);
        let d = direction(cap, pente);
        Vue {
            position: std::array::from_fn(|k| self.pivot[k] - d[k] * self.distance),
            cap,
            pente,
        }
    }

    /// **Tourner autour** : le regard tourne comme en vol — glisser vers la
    /// droite le tourne vers la droite —, et l'œil suit, sur sa sphère.
    pub fn tourner(&self, vue: &mut Vue, d_cap: f32, d_pente: f32) {
        vue.tourner(d_cap, d_pente);
        *vue = self.vue(vue.cap, vue.pente);
    }

    /// **Approcher** de `crans` crans de molette — positif : plus près. Le
    /// pivot ne bouge pas, il reste au centre.
    pub fn approcher(&mut self, vue: &mut Vue, crans: f32) {
        if !crans.is_finite() {
            return;
        }
        self.distance = (self.distance * FACTEUR_ORBITE.powf(crans))
            .clamp(DISTANCE_ORBITE.0, DISTANCE_ORBITE.1);
        *vue = self.vue(vue.cap, vue.pente);
    }

    /// **Glisser** : le pivot et l'œil ensemble, dans le plan de l'écran, de
    /// `droite` et `haut` en blocs — le panoramique du vol, que le pivot
    /// accompagne. L'œil se RECALCULE depuis le pivot, comme après tout geste
    /// d'orbite : la vue est toujours exactement celle de l'orbite, au bit
    /// près, et une vue enregistrée peut l'exiger.
    pub fn glisser(&mut self, vue: &mut Vue, droite: f32, haut: f32) {
        let mut w = *vue;
        w.glisser(droite, haut);
        for k in 0..3 {
            self.pivot[k] += w.position[k] - vue.position[k];
        }
        *vue = self.vue(vue.cap, vue.pente);
    }

    /// **Ce que vaut un pixel au pivot**, en blocs, dans une image de
    /// `hauteur_px` au champ vertical `fov` : glissée d'autant, la main
    /// emmène exactement le point qu'on regarde.
    pub fn blocs_par_pixel(&self, fov: f32, hauteur_px: f32) -> f32 {
        2.0 * self.distance * (fov * 0.5).tan() / hauteur_px.max(1.0)
    }
}
