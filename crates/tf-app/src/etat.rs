//! **L'état de la coque, et rien qui dessine.**
//!
//! Tout ce que l'interface montre et modifie vit ici, en types purs : le mode
//! de travail, la sélection, le pilotage de la caméra, les réglages du
//! quadrillage. `interface.rs` le LIT et le modifie ; il ne décide rien.
//!
//! La séparation n'est pas de la coquetterie. Elle permet de vérifier ce que
//! la coque FAIT sans ouvrir une fenêtre — un morceau d'interface qui n'existe
//! que derrière un serveur graphique ne se teste pas, et ce dépôt a déjà
//! tranché la question pour le rendu.

use std::sync::Arc;

use tf_ops::catalogue::{self, Descripteur, Params, Saisie, Valeur};
use tf_ops::ensemble::Arete;
use tf_ops::suivre::{Directrice, Montee};
use tf_ops::{Ensemble, Forme};
use tf_render::controles::{Mode, Orbite, Vue};
use tf_world::coords::{BBox, BlockPos, Height};

use crate::gamme::{self, Filtres, Gamme};
use crate::gestes::{
    self, Action, Barre, But, Clic, Combinaison, GesteRelief, ModeDeTrace, Niveaux, OutilSelection,
    Pinceau, Polyligne, Sculpture, Touche, TraitEnCours,
};
use crate::moteur::{ActionElement, Commande};
use tf_assets::couleur::Couleurs;
use tf_ops::elements::{self, Categorie, Choix, Gabarit, Implantation, TypeElement};
use tf_world::decoupe::Niveau;
use tf_world::inference::{accrocher, Accroche, Raison, TOLERANCE};
use tf_world::selection::{glissement, tranche, Direction, Selection};

/// Ce que le quadrillage montre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quadrillage {
    /// Rayon en CELLULES autour de la caméra. `None` = éteint.
    pub chunks: Option<u32>,
    pub mca: Option<u32>,
}

impl Default for Quadrillage {
    fn default() -> Self {
        // Les chunks allumés, les `.mca` éteints : le premier sert à chaque
        // geste de construction, le second à décider d'un export. Allumer les
        // deux d'office donnerait un écran illisible au premier lancement.
        Quadrillage {
            chunks: Some(2),
            mca: None,
        }
    }
}

/// **Le plan de référence** `y = hauteur` : ce que vise un rayon qui ne
/// touche aucun bloc.
///
/// Sans lui, dans un monde vide, on ne pourrait rien viser — ni coin de
/// sélection, ni pose. Un bloc réel gagne toujours : le plan n'est qu'un
/// REPLI, il ne vole jamais la visée de ce qu'on voit.
///
/// Allumé et hauteur sont séparés, comme une case à cocher et son champ :
/// éteindre puis rallumer rend la hauteur qu'on avait réglée, pas un défaut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanDeReference {
    pub actif: bool,
    /// Une frontière de cases, bornée par [`PLAN_Y`] : `y = 64` sépare la
    /// case 63 de la 64, et l'on pose SUR le plan dans la 64.
    pub y: i32,
}

impl Default for PlanDeReference {
    fn default() -> Self {
        // Éteint : un monde qui a du terrain a son vrai sol. La hauteur de
        // la mer, pour qu'un plan allumé à la main ne commence pas au fond.
        PlanDeReference {
            actif: false,
            y: 64,
        }
    }
}

impl PlanDeReference {
    /// La hauteur du plan s'il est allumé.
    pub fn hauteur(&self) -> Option<i32> {
        self.actif.then_some(hauteur_de_plan(self.y))
    }
}

/// **La vue EN PLAN** : une projection orthogonale vue de dessus, coupée
/// au-dessus du niveau — le plan d'un architecte, où un mur se lit par sa
/// coupe et une porte par le passage qu'elle y laisse.
///
/// Elle a son PROPRE cadrage, et `Etat::vue` n'en sait rien : en sortir rend
/// le vol exactement là où on l'avait laissé. Un plan qui déplacerait l'œil
/// du vol ferait payer chaque coup d'œil au plan d'un retour à la main.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VuePlan {
    /// Le point du monde au centre de l'écran, `(x, z)`, en blocs.
    pub centre: [f32; 2],
    /// La demi-hauteur de l'image en blocs : le ZOOM, borné par
    /// [`DEMI_PLAN`].
    pub demi: f32,
    /// Où pointe le HAUT de l'écran, mesuré comme le cap du vol : 0 vers
    /// l'est (+X), π/2 vers le sud (+Z). Le nord en haut : [`CAP_NORD`].
    pub cap: f32,
}

/// Le zoom de la vue en plan : de quatre blocs de demi-hauteur — une pièce
/// remplit l'écran — à deux mille — une ville entière.
pub const DEMI_PLAN: (f32, f32) = (4.0, 2048.0);

/// Le nord en haut, comme sur toute carte : −Z est le nord de Minecraft.
pub const CAP_NORD: f32 = -std::f32::consts::FRAC_PI_2;

/// **Où passe la coupe**, au-dessus du niveau. Un bloc et demi : une
/// fenêtre posée à un bloc du sol est traversée — elle se lit comme une baie
/// dans le mur, une porte comme un passage. C'est le 1,20 m de Revit, ramené
/// à des blocs.
pub const COUPE_AU_DESSUS_DU_NIVEAU: f32 = 1.5;

/// Un cran de molette zoome de 15 % : un FACTEUR, pour que le geste soit le
/// même de la pièce à la ville (piège du zoom à pas fixe, déjà payé).
const FACTEUR_ZOOM_PLAN: f32 = 0.85;

/// L'œil d'un plan SANS coupe : au-dessus de tout ce que le jeu laisse
/// construire.
const Y_HAUT_DU_PLAN: f32 = PLAN_Y.1 as f32 + 2.0;
/// Et jusqu'où le plan regarde : sous tout ce que le jeu laisse construire.
const Y_BAS_DU_PLAN: f32 = PLAN_Y.0 as f32 - 2.0;

impl VuePlan {
    /// Les deux axes de l'écran posés sur le sol, `(haut, droite)`, chacun
    /// en `(x, z)`. Le nord en haut met l'EST à droite — la carte, pas son
    /// miroir. C'est `Camera::base` qui décide de l'image ; un test croise
    /// les deux.
    pub fn axes(&self) -> ([f32; 2], [f32; 2]) {
        let (s, c) = self.cap.sin_cos();
        ([c, s], [-s, c])
    }

    /// Le point du sol sous un point de l'écran (`ndc` de −1 à +1, le bas et
    /// la gauche en négatif).
    pub fn au_sol(&self, ndc: [f32; 2], aspect: f32) -> [f32; 2] {
        let (h, d) = self.axes();
        let (u, v) = (ndc[0] * self.demi * aspect, ndc[1] * self.demi);
        [
            self.centre[0] + d[0] * u + h[0] * v,
            self.centre[1] + d[1] * u + h[1] * v,
        ]
    }

    /// **Zoomer VERS LE CURSEUR** : le point du sol sous la souris ne bouge
    /// pas. C'est ce que fait toute carte — un zoom vers le centre oblige à
    /// recentrer à la main après chaque cran.
    pub fn zoomer(&mut self, crans: f32, ndc: [f32; 2], aspect: f32) {
        let avant = self.au_sol(ndc, aspect);
        self.demi = (self.demi * FACTEUR_ZOOM_PLAN.powf(crans)).clamp(DEMI_PLAN.0, DEMI_PLAN.1);
        let apres = self.au_sol(ndc, aspect);
        self.centre[0] += avant[0] - apres[0];
        self.centre[1] += avant[1] - apres[1];
    }

    /// **Glisser le plan sous la main**, en PIXELS d'une image de
    /// `hauteur_px` : le sol suit la souris au pixel près, à tous les zooms.
    /// Un pas fixe serait trop lent de loin et ferait sauter la vue de près.
    pub fn glisser(&mut self, dx: f32, dy: f32, hauteur_px: f32) {
        let (h, d) = self.axes();
        let s = 2.0 * self.demi / hauteur_px.max(1.0);
        // La main va à droite : le sol la suit, donc le CENTRE part à
        // gauche. Elle descend (y d'écran croissant) : le centre monte.
        self.centre[0] += (-d[0] * dx + h[0] * dy) * s;
        self.centre[1] += (-d[1] * dx + h[1] * dy) * s;
    }
}

/// **L'ÉLÉVATION** (F6) : une projection orthogonale HORIZONTALE, face à un
/// point cardinal — la façade d'un architecte. Un plan de coupe VERTICAL ôte
/// tout ce qui est entre l'observateur et lui : posé dans l'air, l'image est
/// une élévation pure ; poussé dans le bâtiment (W), c'est une COUPE, et ce
/// qu'il tranche se remplit du même aplat hachuré que le plan. C'est la
/// marque d'élévation et la ligne de coupe de Revit réunies en une vue.
///
/// Comme le plan, elle a son PROPRE cadrage, et `Etat::vue` n'en sait rien :
/// en sortir rend le vol là où on l'avait laissé.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VueElevation {
    /// Le point du monde au centre de l'écran, en blocs. Sa coordonnée le
    /// long du regard dit où passe la COUPE ([`VueElevation::profondeur`]).
    pub centre: [f32; 3],
    /// La demi-hauteur de l'image en blocs : le ZOOM, borné par
    /// [`DEMI_PLAN`].
    pub demi: f32,
    /// Vers où l'on regarde : un point cardinal, jamais le haut ni le bas —
    /// d'où un champ privé, que [`VueElevation::nouvelle`] vérifie.
    regard: Direction,
}

/// Jusqu'où l'élévation voit, de part et d'autre de sa coupe, en blocs :
/// autant qu'elle montre de large au zoom le plus lointain. Devant la coupe,
/// ce sont les CONTOURS qui restent visibles — une sélection qui en dépasse
/// ne disparaît pas ; les blocs, eux, la coupe les ôte dans les shaders.
pub const PROFONDEUR_ELEVATION: f32 = 2048.0;

/// La molette enfoncée tourne une élévation par QUARTS de tour : un regard
/// entre deux points cardinaux ne serait plus une élévation. Il faut glisser
/// d'environ 140 pixels pour un quart.
pub const SEUIL_QUART_DE_TOUR: f32 = 0.5;

/// Le cap d'un point cardinal, mesuré comme celui du vol : 0 vers l'est
/// (+X), π/2 vers le sud (+Z).
pub fn cap_de(d: Direction) -> f32 {
    let p = d.pas();
    (p[2] as f32).atan2(p[0] as f32)
}

/// **Le point cardinal le plus proche d'un regard horizontal** `(x, z)`. Un
/// regard pile en diagonale tombe sur l'est-ouest — un choix, mais toujours
/// le même : `//flip`, Ctrl+J et l'élévation lisent tous cette règle-ci.
pub fn cardinal_de(regard: [f32; 2]) -> Direction {
    let [x, z] = regard;
    if x.abs() >= z.abs() {
        Direction::depuis(0, x >= 0.0)
    } else {
        Direction::depuis(2, z >= 0.0)
    }
}

/// « le nord », « l'est » : l'article qui va devant un point cardinal.
pub fn le_cardinal(d: Direction) -> String {
    let nom = d.nom();
    if nom.starts_with(['a', 'e', 'i', 'o', 'u']) {
        format!("l'{nom}")
    } else {
        format!("le {nom}")
    }
}

impl VueElevation {
    /// Une élévation qui regarde vers `regard` — `None` si ce n'est pas un
    /// point cardinal. Le zoom se borne à [`DEMI_PLAN`].
    pub fn nouvelle(centre: [f32; 3], demi: f32, regard: Direction) -> Option<VueElevation> {
        (regard.axe() != 1).then_some(VueElevation {
            centre,
            demi: demi.clamp(DEMI_PLAN.0, DEMI_PLAN.1),
            regard,
        })
    }

    /// Une élévation qui regarde vers le point cardinal le plus proche d'un
    /// regard horizontal `(x, z)` — toujours une élévation.
    pub fn vers(centre: [f32; 3], demi: f32, regard: [f32; 2]) -> VueElevation {
        VueElevation {
            centre,
            demi: demi.clamp(DEMI_PLAN.0, DEMI_PLAN.1),
            regard: cardinal_de(regard),
        }
    }

    /// Vers où l'on regarde.
    pub fn regard(&self) -> Direction {
        self.regard
    }

    /// **La façade qu'on voit** : celle qui regarde VERS nous. On regarde
    /// vers le sud, on voit la façade nord — c'est le nom que Revit donne à
    /// la vue.
    pub fn facade(&self) -> Direction {
        self.regard.opposee()
    }

    /// Le regard en vecteur unité.
    pub fn avant(&self) -> [f32; 3] {
        let p = self.regard.pas();
        [p[0] as f32, 0.0, p[2] as f32]
    }

    /// Les deux axes de l'écran dans le monde, `(haut, droite)` : le haut du
    /// monde, et le regard tourné d'un quart vers la droite — face au nord,
    /// l'est à droite. C'est `Camera::base` qui décide de l'image ; un test
    /// croise les deux.
    pub fn axes(&self) -> ([f32; 3], [f32; 3]) {
        let a = self.avant();
        ([0.0, 1.0, 0.0], [-a[2], 0.0, a[0]])
    }

    /// **Où passe la coupe**, sur l'axe du regard : au MILIEU d'une couche
    /// de blocs, jamais sur une face. Posée sur une face, elle hésiterait à
    /// chaque pixel entre la montrer et l'ôter ; au milieu, la couche
    /// tranchée se lit en poché, comme le mur coupé d'un plan.
    pub fn profondeur(&self) -> f32 {
        self.centre[self.regard.axe()].floor() + 0.5
    }

    /// Le point du plan de coupe sous un point de l'écran (`ndc` de −1 à +1,
    /// le bas et la gauche en négatif).
    pub fn au_mur(&self, ndc: [f32; 2], aspect: f32) -> [f32; 3] {
        let (h, d) = self.axes();
        let (u, v) = (ndc[0] * self.demi * aspect, ndc[1] * self.demi);
        let mut p = self.centre;
        for k in 0..3 {
            p[k] += d[k] * u + h[k] * v;
        }
        p
    }

    /// **Zoomer VERS LE CURSEUR** : le point sous la souris ne bouge pas.
    pub fn zoomer(&mut self, crans: f32, ndc: [f32; 2], aspect: f32) {
        let avant = self.au_mur(ndc, aspect);
        self.demi = (self.demi * FACTEUR_ZOOM_PLAN.powf(crans)).clamp(DEMI_PLAN.0, DEMI_PLAN.1);
        let apres = self.au_mur(ndc, aspect);
        for k in 0..3 {
            self.centre[k] += avant[k] - apres[k];
        }
    }

    /// **Glisser la façade sous la main**, en PIXELS d'une image de
    /// `hauteur_px` : elle suit la souris au pixel près, à tous les zooms.
    pub fn glisser(&mut self, dx: f32, dy: f32, hauteur_px: f32) {
        let (h, d) = self.axes();
        let s = 2.0 * self.demi / hauteur_px.max(1.0);
        // La main va à droite : la façade la suit, donc le CENTRE part à
        // gauche. Elle descend (y d'écran croissant) : le centre monte.
        for k in 0..3 {
            self.centre[k] += (-d[k] * dx + h[k] * dy) * s;
        }
    }

    /// **Un quart de tour** autour de la verticale du centre de l'écran, à
    /// droite (nord → est → sud → ouest) ou à gauche. La coupe passe alors
    /// par ce même centre, perpendiculaire à l'ancienne.
    pub fn tourner(&mut self, a_droite: bool) {
        let (_, d) = self.axes();
        let v = if a_droite { d } else { [-d[0], 0.0, -d[2]] };
        self.regard = cardinal_de([v[0], v[2]]);
    }
}

/// **Une ligne de niveau dans l'élévation** — le trait que Revit tire sur une
/// coupe à la hauteur de chaque niveau, avec sa TÊTE : le nom et la hauteur.
/// C'est ce qui dit, sur une façade, où est le premier étage sans aller le
/// chercher dans une fenêtre.
#[derive(Debug, Clone, PartialEq)]
pub struct LigneDeNiveau {
    /// Son rang dans `Niveaux::liste` : ce que la tête rend quand on la
    /// clique ou qu'on la glisse.
    pub niveau: usize,
    pub nom: String,
    /// Sa hauteur, une frontière de cases comme celle du plan : `y = 64`
    /// sépare la case 63 de la 64.
    pub y: i32,
    /// Où elle tombe à l'ÉCRAN, en coordonnées normalisées : −1 en bas de
    /// l'image, 1 en haut.
    pub ndc_y: f32,
    /// Elle porte le plan de référence allumé — c'est le niveau où l'on bâtit.
    pub porte_le_plan: bool,
}

/// **Une note à l'écran** — relevée avec la caméra à chaque image, comme
/// les lignes de niveau : l'interface la dessine sans savoir fabriquer une
/// caméra.
#[derive(Debug, Clone, PartialEq)]
pub struct RepereDeNote {
    /// Son rang dans `Notes::liste` : ce que l'étiquette rend quand on la
    /// clique, la glisse ou la retire.
    pub note: usize,
    /// Où tombe la POINTE de sa flèche, en coordonnées normalisées : −1 en
    /// bas et à gauche de l'image, 1 en haut et à droite.
    pub ndc: [f32; 2],
    /// L'étiquette, en points d'écran depuis la pointe (y vers le bas).
    pub decalage: [i32; 2],
    pub texte: String,
    /// La note choisie : la fiche la montre, prête à changer.
    pub choisie: bool,
    /// Quelque chose se tient entre l'œil et la pointe : la face annotée ne
    /// se voit pas d'ici. L'étiquette reste — elle dit où est la note —,
    /// pâlie, sa flèche en tirets : un trait plein désignerait une face
    /// qu'on ne voit pas.
    pub cachee: bool,
}

/// Ce que le CURSEUR désigne, tel que la dernière image l'a trouvé.
///
/// **Sous la souris, pas au centre de l'écran.** La souris est libre — la
/// caméra tourne à la molette enfoncée —, c'est donc elle qui montre. Un
/// réticule central obligeait à tourner toute la vue pour viser un bloc :
/// l'habitude du jeu, où la souris EST la caméra, transportée là où elle ne
/// l'est plus. C'est le premier retour de l'essai sous Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SousLeCurseur {
    /// La case qui arrête le rayon — celle qu'on casserait.
    pub case: Option<BlockPos>,
    /// Celle d'avant — celle où l'on poserait. Les deux, parce que poser et
    /// casser ne visent pas la même.
    pub pose: Option<BlockPos>,
    /// Ce que l'accrochage a fait de `pose`, et pourquoi.
    pub accroche: Option<Accroche>,
    /// Le rayon n'a touché AUCUN bloc : c'est le plan de référence qui l'a
    /// arrêté. `case` est alors la case sous le plan — de l'air, qu'on
    /// sélectionne comme le dessus d'un sol, mais qu'on ne casse ni ne
    /// nomme.
    pub sur_le_plan: bool,
    /// La colonne `(x, z)` où le rayon coupe le PLAN de référence, qu'il y
    /// ait un bloc devant ou non : c'est là que le mur et la dalle posent
    /// leurs points. Revit dessine sur le niveau, pas sur ce qui le cache.
    pub au_niveau: Option<[i32; 2]>,
    /// Le NŒUD de symétrie que la souris désigne, en demi-blocs : le milieu
    /// de la face visée, d'une de ses arêtes, ou un coin
    /// ([`gestes::noeud_de_symetrie`]).
    pub noeud: Option<[i64; 3]>,
    /// La case que vise le VOLUME dans le plan de sa face, et ce plan :
    /// celui qu'il a fixé à son premier point, visé même derrière ce qui le
    /// cache — un volume se trace SUR sa face comme un mur sur le niveau —,
    /// sinon celui de la face touchée, le dessus du plan de référence
    /// compris.
    pub pour_le_volume: Option<([i32; 2], crate::volume::PlanDeVolume)>,
}

/// **L'atelier : l'opération choisie et ses paramètres.**
///
/// Rien ici ne connaît egui. L'interface LIT le descripteur et engendre ses
/// champs ; elle ne sait pas quelles opérations existent, et c'est tout
/// l'intérêt — ajouter une opération au moteur ne demande pas une ligne de
/// renderer. `ExeWorldEdit` l'a prouvé dans l'autre sens : chaque formulaire
/// écrit à la main est un formulaire à réécrire.
#[derive(Debug, Clone)]
pub struct Atelier {
    /// L'identifiant de l'opération choisie. Toujours valide : il vient du
    /// catalogue et `choisir` refuse ce qu'il ne connaît pas.
    op: &'static str,
    /// Ses paramètres, tenus à jour par l'interface.
    pub params: Params,
    /// Ce qui filtre la palette. On tape « //walls » ou « mur ».
    pub recherche: String,
}

impl Default for Atelier {
    fn default() -> Self {
        // La première du catalogue, jamais une constante écrite à part.
        // **Une opération qui n'appartient pas à l'outil affiché** est un
        // piège déjà payé : `tool: 'select'` et `operation: 'set'` étaient
        // deux constantes indépendantes, et la liste a fini par afficher
        // « Copier » pendant que le bouton disait « Remplir ».
        let d = &catalogue::OPS[0];
        Atelier {
            op: d.id,
            params: d.defauts(),
            recherche: String::new(),
        }
    }
}

impl Atelier {
    pub fn descripteur(&self) -> &'static Descripteur {
        catalogue::descripteur(self.op).expect("l'identifiant vient du catalogue")
    }

    pub fn op(&self) -> &'static str {
        self.op
    }

    /// **Passe à une autre opération en gardant ce qui a été tapé** : les
    /// paramètres qu'elle déclare sous la même clé et du même genre. Le reste
    /// prend ses défauts. Rend faux si l'identifiant est inconnu.
    pub fn passer_a(&mut self, id: &str) -> bool {
        let Some(d) = catalogue::descripteur(id) else {
            return false;
        };
        let ancien = self.descripteur();
        let mut p = d.defauts();
        for decl in d.params {
            if let (Some(a), Some(v)) = (ancien.param(decl.nom), self.params.get(decl.nom)) {
                if a.saisie == decl.saisie {
                    p.poser(decl.nom, v.clone());
                }
            }
        }
        self.op = d.id;
        self.params = p;
        true
    }

    /// Change d'opération, et REPART de ses défauts.
    ///
    /// Garder les paramètres de la précédente paraissait aimable ; c'est
    /// faux : deux opérations qui partagent un nom de paramètre ne lui
    /// donnent pas forcément le même sens, et `normaliser` refuserait de
    /// toute façon ce qui ne lui appartient pas. Un formulaire qui garde une
    /// valeur d'une autre opération est un formulaire qui ment.
    pub fn choisir(&mut self, id: &str) -> bool {
        let Some(d) = catalogue::descripteur(id) else {
            return false;
        };
        self.op = d.id;
        self.params = d.defauts();
        true
    }

    /// La valeur d'un paramètre, telle que l'interface doit l'afficher.
    /// Jamais absente : le descripteur en donne le défaut, et ce qui n'en a
    /// pas reçoit une valeur VIDE — un champ sans valeur ne se dessine pas.
    pub fn valeur(&self, nom: &str) -> Valeur {
        if let Some(v) = self.params.get(nom) {
            return v.clone();
        }
        match self.descripteur().param(nom).map(|p| p.saisie) {
            Some(Saisie::Bloc) | Some(Saisie::Biome) => Valeur::Texte(String::new()),
            Some(Saisie::Melange | Saisie::Bandes) => Valeur::Melange(Vec::new()),
            Some(Saisie::Entier { min, .. }) => Valeur::Entier(min),
            Some(Saisie::Vecteur | Saisie::Point) => Valeur::Vecteur([0; 3]),
            Some(Saisie::Direction) => Valeur::Direction(Direction::PlusX),
            Some(Saisie::Transformation) => Valeur::Transformation(None),
            Some(Saisie::Choix(mots)) => Valeur::texte(mots.first().copied().unwrap_or("")),
            Some(Saisie::Directrice) => Valeur::Directrice(Default::default()),
            None => Valeur::Texte(String::new()),
        }
    }

    /// Ce que l'opération ferait à cette sélection — ou ce qui l'en empêche.
    ///
    /// **Rendu même quand tout va bien** : un panneau qui ne parle que pour
    /// refuser laisse croire qu'il ne sait rien dire.
    pub fn verdict(&self, sel: Option<&ResumeSelection>) -> Vec<Note> {
        let d = self.descripteur();
        let mut out = Vec::new();

        // Ce qui manque pour pouvoir lancer, nommé.
        match catalogue::normaliser(d, &self.params) {
            Ok(_) => {}
            Err(e) => out.push(Note::Bloquant(e.to_string())),
        }

        let Some(s) = sel else {
            out.push(Note::Bloquant("aucune sélection".into()));
            return out;
        };

        // **Ce qui matérialise toute la sélection doit l'ANNONCER avant de
        // commencer.** `vec![]` n'échoue pas gentiment : une allocation
        // refusée ABANDONNE le processus, et l'éditeur disparaîtrait avec le
        // travail en cours. La boîte et l'appétit sont ceux du DESCRIPTEUR :
        // la garde du moteur lit les mêmes.
        if let Some(m) = d.cout.materialise {
            let boite = tf_world::coords::BBox::new(s.min, s.max);
            match m.verifier(&boite) {
                Ok(cases) => out.push(Note::Attention(format!(
                    "matérialise {} cases — {}",
                    cases,
                    octets(cases * m.octets)
                ))),
                Err(e) => out.push(Note::Bloquant(e.to_string())),
            }
        }

        // **Une sélection en cases ne sert qu'aux opérations qui prennent une
        // forme.** Les autres — `//move`, `//stack` — travaillent sur la
        // BOÎTE : le taire ferait « déplacer » ces cases avec tout ce qui les
        // entoure.
        if let Some(n) = s.cases {
            if d.cout.forme {
                out.push(Note::Info(format!(
                    "forme libre : ne touche que les {n} cases sélectionnées"
                )));
            } else {
                out.push(Note::Attention(format!(
                    "travaille sur la BOÎTE englobante ({} blocs), pas sur les {n} cases",
                    s.volume
                )));
            }
        }

        if d.cout.colonne {
            out.push(Note::Info(
                "lit la COLONNE entière : ni étage section ni étage palette".into(),
            ));
        } else {
            out.push(Note::Info(s.verdict()));
        }
        out
    }
}

/// Ce que l'atelier a à dire, par gravité. Trois niveaux et pas un de plus :
/// ce qui empêche, ce qui coûte, ce qui informe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Bloquant(String),
    Attention(String),
    Info(String),
}

impl Note {
    pub fn texte(&self) -> &str {
        match self {
            Note::Bloquant(s) | Note::Attention(s) | Note::Info(s) => s,
        }
    }

    pub fn bloque(&self) -> bool {
        matches!(self, Note::Bloquant(_))
    }
}

/// Ce qu'un rayon laisse avant la pointe d'une note : elle est SUR une
/// frontière de cases, et la case annotée commence pile là. Un bloc posé
/// devant la face, lui, se traverse sur au moins un demi-bloc — le rayon
/// finit au milieu de la face —, bien plus que cette marge.
const MARGE_DE_POINTE: f32 = 0.01;

/// **Ce qu'un rayon de la vue rencontre** : une case pleine que la coupe
/// laisse voir — la règle du shader (`Coupe::laisse_voir`), pour toute
/// coupe. La visée, le lasso et l'occultation des notes la lisent : trois
/// copies finiraient par diverger.
fn rencontre<'a>(
    coupe: Option<tf_render::Coupe>,
    plein: &'a dyn Fn([i32; 3]) -> bool,
) -> impl Fn([i32; 3]) -> bool + 'a {
    move |q| coupe.is_none_or(|c| c.laisse_voir(q)) && plein(q)
}

/// **Jusqu'où porte un rayon de la vue** : en orthogonale, toute la
/// profondeur que l'image montre — le plan regarde de plus haut que ne porte
/// le vol. La visée et l'occultation des notes la lisent.
fn portee_de(camera: &tf_render::Camera, portee: f32) -> f32 {
    match camera.ortho {
        Some(_) => portee.max(camera.loin),
        None => portee,
    }
}

/// **Quelque chose se tient-il entre l'œil et la pointe ?** Le rayon du
/// pixel de la pointe — celui que la souris lancerait là, plan et élévation
/// compris (`Camera::rayon`) — s'arrête-t-il AVANT elle ? Entré par la face
/// annotée, il l'atteint pile à sa distance et ne s'arrête pas avant ; un
/// bloc posé devant la face, ou la case elle-même vue de l'autre côté,
/// l'arrête.
///
/// Au-delà de la portée de la visée — ou si la distance n'a pas de sens —,
/// on ne sait pas : on ne l'affirme pas cachée, et ce rayon-là ne coûte
/// rien. En deçà, il ne lit que les cases qui séparent l'œil de la pointe ;
/// une pointe plus proche que la marge laisse une portée nulle, et `viser`
/// ne vise rien.
pub fn pointe_cachee(
    camera: &tf_render::Camera,
    aspect: f32,
    ndc: [f32; 2],
    pointe: [f32; 3],
    portee: f32,
    visible: &dyn Fn([i32; 3]) -> bool,
) -> bool {
    let (o, d) = camera.rayon(ndc, aspect);
    let t: f32 = (0..3).map(|k| (pointe[k] - o[k]) * d[k]).sum();
    t <= portee && tf_render::viser::viser(o, d, t - MARGE_DE_POINTE, visible).is_some()
}

/// Des octets, dits comme un humain les lit.
pub fn octets(n: u64) -> String {
    const UNITES: [&str; 4] = ["o", "ko", "Mo", "Go"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < UNITES.len() {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} o")
    } else {
        format!("{v:.1} {}", UNITES[i])
    }
}

/// La courbe que l'aperçu du chemin trace, ou ce qui l'en empêche —
/// partagée entre le mémo et qui la lit.
pub type CourbeDuChemin = Arc<Result<crate::chemin::Echantillons, String>>;

/// **La courbe de l'aperçu du chemin, gardée** : ses nœuds (curseur
/// compris), son réglage, et ce qu'ils ont donné.
#[derive(Debug, Clone, Default)]
struct MemoChemin {
    dernier: Option<(Vec<BlockPos>, crate::chemin::ReglageChemin, CourbeDuChemin)>,
    echantillonnages: u64,
}

/// La courbe que l'aperçu d'un tracé en courbe trace, ou ce qui l'en
/// empêche — partagée entre le mémo et qui la lit.
pub type CourbeDeLApercu = Arc<Result<Vec<[i32; 2]>, String>>;

/// **La courbe de l'aperçu d'un tracé en courbe, gardée** : ses points
/// (souris comprise), fermée ou non, et ce qu'ils ont donné.
#[derive(Debug, Clone, Default)]
struct MemoCourbe {
    dernier: Option<(Vec<[i32; 2]>, bool, CourbeDeLApercu)>,
    calculs: u64,
}

/// **La BANDE qu'un tracé de Suivre ferait balayer**, lue sur les colonnes
/// de la sélection — une bande AU PLUS : le moteur ne compte que celles qui
/// portent quelque chose, et la sienne y est contenue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bande {
    /// Les écarts extrêmes au tracé, en blocs : positifs à DROITE du sens de
    /// marche, au-dehors d'un cercle, d'un arc ou d'une ellipse.
    De(i64, i64),
    /// Aucune colonne de la sélection n'est le long du tracé : le moteur
    /// refuserait (`suivre::HORS_DU_TRACE`). Un profil tout d'air, il
    /// l'accepterait sans rien écrire — la coque refuse quand même : un
    /// tracé qui ne longe pas la sélection est une erreur de tracé, pas un
    /// profil vide.
    HorsDuTrace,
    /// Plus de [`ECARTS_APERCU`] distances à calculer : l'aperçu ne mesure
    /// pas, le moteur comptera.
    TropGrande,
}

/// Le plus de distances qu'un aperçu de Suivre calcule — des colonnes de la
/// sélection fois les sources du tracé —, une milliseconde ou deux : il ne
/// se refait que si le tracé ou la sélection changent.
pub const ECARTS_APERCU: u64 = 1 << 16;

/// **La bande de l'aperçu de Suivre, gardée** : son tracé, sa sélection, et
/// ce qu'ils ont donné.
#[derive(Debug, Clone, Default)]
struct MemoBande {
    dernier: Option<(Directrice, BBox, Bande)>,
    mesures: u64,
}

/// **Ce que le clic gauche fait, en Conception.**
///
/// Le mode dit ce qu'on manipule ; l'outil dit avec quoi. Deux constantes
/// indépendantes finiraient par diverger — `ExeWorldEdit` a livré une liste
/// affichant « Copier » pendant que le bouton disait « Remplir » — donc
/// l'outil est porté par l'état, la barre le LIT, et le clic l'interroge.
///
/// Trois outils, et pas un de plus pour l'instant : c'est le minimum qui
/// rende l'inférence ATTEIGNABLE. Elle était écrite, testée, affichée — et
/// aucun geste ne s'en servait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Outil {
    /// Attraper une face de la sélection et la tirer.
    #[default]
    Tirer,
    /// Attraper une face de la sélection et la faire GLISSER : la sélection
    /// entière suit, et ce qu'elle contient avec elle — le déplacement à la
    /// souris d'Axiom, le Déplacer de SketchUp.
    Deplacer,
    /// **Pousser-tirer ce qui est BÂTI** : la face visée — un mur, un sol, un
    /// toit, de n'importe quel contour — avance ou recule de N couches, et
    /// chaque colonne prolonge l'état de SA case. L'*Extrude* d'Axiom, le
    /// pousser-tirer de SketchUp sur le monde au lieu de la sélection.
    Extruder,
    /// **Le pousser-tirer d'une face qu'on TRACE** : des points dans le plan
    /// de la face visée — un mur, un sol, un plafond, ou le plan de
    /// référence —, fermés en polygone, puis la face TIRÉE en volume du bloc
    /// en main ou POUSSÉE dans la matière, qu'elle creuse. Les lignes de
    /// SketchUp et leur pousser-tirer, sur n'importe quelle surface
    /// (`crate::volume`).
    Volume,
    /// **Le *Suivez-moi* de SketchUp** : le PROFIL qu'est la sélection — une
    /// tranche en travers du chemin — balayé le long d'un TRACÉ cliqué sur
    /// le niveau, polyligne ou figure (R). Une muraille et son chemin de
    /// ronde autour d'une ville, les gradins d'une arène, la corniche d'une
    /// tour (`tf_ops::suivre`).
    Suivre,
    /// Poser un bloc devant ce qu'on vise, à l'endroit que l'inférence
    /// désigne.
    Poser,
    /// Casser le bloc visé.
    Casser,
    /// Poser le COMPOSANT choisi, et tenir ses instances : les mettre à jour,
    /// les détacher.
    Composant,
    /// Coller le PRESSE-PAPIERS — un fichier importé, ou la sélection copiée.
    Coller,
    /// Le *Stamp* d'Axiom : poser d'un clic le presse-papiers, ou un plan
    /// tiré parmi plusieurs, CONTRE la face visée et centré sur elle, tourné
    /// et retourné au hasard — l'outil reste en main, on sème
    /// (`crate::tampon`).
    Tampon,
    /// Le pinceau d'Axiom : change la MATIÈRE de ce qui est bâti sous lui,
    /// jamais sa forme — l'air reste de l'air.
    Peindre,
    /// Le *Gradient Painter* d'Axiom : des blocs DANS L'ORDRE, du départ à
    /// l'arrivée, en plan ou en sphère — le pinceau peint ce qui est bâti
    /// du bloc que la POSITION désigne, net ou tramé.
    Degrade,
    /// Le *Noise Painter* d'Axiom : le pinceau peint ce qui est bâti de
    /// blocs tirés par un champ de BRUIT — perlin, veines, cellules,
    /// fissures, blanc —, chacun sa part des cases.
    Bruit,
    /// Le *Floodfill* d'Axiom, le `//fill` de WorldEdit : ce qui est RELIÉ
    /// au départ et lui ressemble prend le bloc en main — le vide d'une
    /// salle, l'eau d'un bassin jusqu'à son bord, un mur repeint sans ses
    /// voisins. Borné par sa PORTÉE ; une région qui en sort n'est pas
    /// fermée, et le pot le dit en montrant par où.
    PotDePeinture,
    /// Les pinceaux de sculpture d'Axiom : changent la FORME de ce qui est
    /// bâti — ajouter, creuser, lisser. Un trait est une opération.
    Sculpter,
    /// L'*Elevation* d'Axiom : monte, descend ou aplanit le TERRAIN sous le
    /// pinceau — chaque surface avec sa peau, d'autant moins qu'elle est
    /// près du bord du trait.
    Relief,
    /// Le *Slope* d'Axiom : deux points, et le terrain sous le pinceau posé
    /// sur la rampe qui les joint — ou sur le cône autour du départ.
    Pente,
    /// Le *Shape* d'Axiom : une sphère, un dôme, un cylindre, un cône, une
    /// pyramide, un cube ou un tore, posé d'un clic SUR la face visée — ou
    /// creusé dans la matière.
    Forme,
    /// Le *Text* d'Axiom : des lettres en blocs, posées sur la face visée —
    /// debout sur un mur, à l'endroit sur un sol — ou gravées dans la
    /// matière.
    Texte,
    /// Le *Path* d'Axiom : des NŒUDS posés au clic, une courbe qui les relie
    /// — droite, Catmull-Rom, Bézier, chaînette —, un rayon ; Entrée pose le
    /// chemin du bloc en main, ou le creuse.
    Chemin,
    /// Le mur de Revit : une polyligne cliquée sur le niveau, une hauteur, une
    /// épaisseur.
    Mur,
    /// La dalle de Revit : un polygone cliqué sur le niveau.
    Dalle,
    /// La porte et la fenêtre de Revit : percées dans le MUR typé visé, à
    /// l'endroit du curseur — elles le suivent quand son type change.
    Ouverture,
    /// Le toit de Revit : une emprise cliquée sur le niveau, comme une dalle,
    /// et des escaliers posés comme le jeu les poserait.
    Toit,
    /// Le mètre de SketchUp, la règle d'Axiom : deux cases, et ce qui les
    /// sépare — en blocs, bornes comprises, et de centre à centre.
    Metre,
    /// Les étiquettes de Revit, le texte à repère de SketchUp : une NOTE
    /// posée sur la face visée, sa flèche et son texte, que la vue garde à
    /// leur place (`crate::notes`).
    Note,
    /// Le *Setup Symmetry* d'Axiom : un NŒUD posé sur une face, une arête ou
    /// un coin, des miroirs, une rotation — et chaque geste d'outil se
    /// répète sur ses images, en UNE entrée de journal.
    Symetrie,
}

/// **Le nom d'un mode, tel que l'écran le dit** — le seul endroit qui le
/// décide : le commutateur, la barre d'état, l'aide des raccourcis le lisent.
/// Le MONDE s'édite comme dans Axiom, bloc par bloc et par masses ; le DESSIN
/// construit comme SketchUp et Revit.
pub const fn nom_du_mode(m: Mode) -> &'static str {
    match m {
        Mode::Edition => "Monde",
        Mode::Conception => "Dessin",
    }
}

/// Ce que le mode FAIT, en une phrase : la bulle du commutateur.
pub const fn aide_du_mode(m: Mode) -> &'static str {
    match m {
        Mode::Edition => {
            "Éditer le monde, à la manière d'Axiom : sélectionner (gauche et droit posent les \
             deux coins), peindre, sculpter, générer, coller — et les opérations de masse."
        }
        Mode::Conception => {
            "Dessiner et construire, à la manière de SketchUp et de Revit : pousser-tirer, \
             volumes, murs, dalles, toits, composants, cotes et notes."
        }
    }
}

impl Outil {
    /// Dans l'ordre du rail : les outils du MONDE, puis ceux du DESSIN —
    /// chaque groupe d'outils les rend dans cet ordre-là.
    pub const TOUS: [Outil; 27] = [
        Outil::Poser,
        Outil::Casser,
        Outil::Deplacer,
        Outil::Extruder,
        Outil::Peindre,
        Outil::Degrade,
        Outil::Bruit,
        Outil::PotDePeinture,
        Outil::Sculpter,
        Outil::Relief,
        Outil::Pente,
        Outil::Forme,
        Outil::Texte,
        Outil::Chemin,
        Outil::Coller,
        Outil::Tampon,
        Outil::Symetrie,
        Outil::Tirer,
        Outil::Volume,
        Outil::Suivre,
        Outil::Mur,
        Outil::Dalle,
        Outil::Ouverture,
        Outil::Toit,
        Outil::Composant,
        Outil::Metre,
        Outil::Note,
    ];

    /// **Le mode où vit l'outil** : le MONDE (`Mode::Edition`) qu'on édite
    /// comme dans Axiom — les blocs, les pinceaux, les peintres, le terrain,
    /// ce qu'on génère ou qu'on colle —, ou le DESSIN (`Mode::Conception`)
    /// où l'on construit comme dans SketchUp et Revit — pousser-tirer,
    /// volumes, murs, dalles, toits, composants, cotes. Un outil n'est que
    /// dans l'un : le prendre fait passer dans son mode
    /// ([`Etat::choisir_outil`]).
    pub const fn mode(self) -> Mode {
        match self {
            Outil::Poser
            | Outil::Casser
            | Outil::Deplacer
            | Outil::Extruder
            | Outil::Peindre
            | Outil::Degrade
            | Outil::Bruit
            | Outil::PotDePeinture
            | Outil::Sculpter
            | Outil::Relief
            | Outil::Pente
            | Outil::Forme
            | Outil::Texte
            | Outil::Chemin
            | Outil::Coller
            | Outil::Tampon
            | Outil::Symetrie => Mode::Edition,
            Outil::Tirer
            | Outil::Volume
            | Outil::Suivre
            | Outil::Mur
            | Outil::Dalle
            | Outil::Ouverture
            | Outil::Toit
            | Outil::Composant
            | Outil::Metre
            | Outil::Note => Mode::Conception,
        }
    }

    /// Un outil de TRACÉ : ses clics posent des points sur le niveau.
    pub const fn trace(self) -> bool {
        matches!(
            self,
            Outil::Mur | Outil::Dalle | Outil::Toit | Outil::Suivre
        )
    }

    /// **Ses gestes se RÉPÈTENT-ils en symétrie ?** Ceux qui écrivent dans le
    /// monde d'un geste d'outil. Pas la sélection, qui n'écrit rien ; ni un
    /// élément typé, dont le document ne sait pas tenir une image ; ni ce
    /// qu'on colle, qui porte déjà son orientation.
    pub const fn repete_en_symetrie(self) -> bool {
        matches!(
            self,
            Outil::Poser
                | Outil::Casser
                | Outil::Extruder
                | Outil::Volume
                | Outil::Suivre
                | Outil::Peindre
                | Outil::Degrade
                | Outil::Bruit
                | Outil::PotDePeinture
                | Outil::Sculpter
                | Outil::Relief
                | Outil::Pente
                | Outil::Forme
                | Outil::Texte
                | Outil::Chemin
        )
    }

    pub const fn nom(self) -> &'static str {
        match self {
            Outil::Tirer => "Tirer une face",
            Outil::Deplacer => "Déplacer",
            Outil::Extruder => "Extruder",
            Outil::Volume => "Volume",
            Outil::Suivre => "Suivre",
            Outil::Poser => "Poser",
            Outil::Casser => "Casser",
            Outil::Composant => "Composant",
            Outil::Coller => "Coller",
            Outil::Tampon => "Tampon",
            Outil::Peindre => "Peindre",
            Outil::Degrade => "Dégradé",
            Outil::Bruit => "Bruit",
            Outil::PotDePeinture => "Pot de peinture",
            Outil::Sculpter => "Sculpter",
            Outil::Relief => "Relief",
            Outil::Pente => "Pente",
            Outil::Forme => "Forme",
            Outil::Texte => "Texte",
            Outil::Chemin => "Chemin",
            Outil::Mur => "Mur",
            Outil::Dalle => "Dalle",
            Outil::Ouverture => "Porte ou fenêtre",
            Outil::Toit => "Toit",
            Outil::Metre => "Mètre",
            Outil::Note => "Note",
            Outil::Symetrie => "Symétrie",
        }
    }

    /// Ce que la barre annonce. **Le clic droit garde toujours le même sens
    /// dans un outil donné** — un bouton qui change de rôle selon l'outil est
    /// un bouton qu'on n'ose plus cliquer.
    pub const fn legende(self) -> &'static str {
        match self {
            Outil::Tirer => "gauche : tirer une FACE · droit : abandonner",
            Outil::Deplacer => {
                "gauche : attraper la sélection par une face et la faire glisser · droit : abandonner"
            }
            Outil::Extruder => {
                "gauche : attraper la face visée, glisser ou taper des couches · droit : une \
                 couche de plus (Ctrl : de moins)"
            }
            Outil::Volume => {
                "gauche : un point sur la face visée (le premier ferme), puis tirer ou pousser \
                 et cliquer · droit : retirer un point, ou rouvrir la face"
            }
            Outil::Suivre => {
                "gauche : un point du tracé (le premier ferme, le dernier finit) — la sélection \
                 le suit · droit : retirer un point"
            }
            Outil::Poser => "gauche : poser · droit : casser",
            Outil::Casser => "gauche : casser · droit : poser",
            Outil::Composant => {
                "gauche : poser le composant choisi · droit : le tourner d'un quart de tour"
            }
            Outil::Coller => {
                "gauche : coller le presse-papiers · droit : le tourner d'un quart de tour"
            }
            Outil::Tampon => {
                "gauche : poser ce que montre l'aperçu, contre la face visée · droit : un autre \
                 tirage · Ctrl + droit : le tirage d'avant"
            }
            Outil::Peindre => {
                "gauche : peindre ce qui est bâti du bloc en main · droit : l'effacer"
            }
            Outil::Degrade => {
                "gauche : le départ, puis peindre depuis l'arrivée · droit : oublier les deux \
                 points · Ctrl + gauche : déplacer le départ · Ctrl + droit : tenir l'arrivée"
            }
            Outil::Bruit => "gauche : peindre le bruit sur ce qui est bâti · droit : un autre motif",
            Outil::PotDePeinture => {
                "gauche : remplir le vide devant la face visée · droit : remplacer le bloc \
                 visé et ce qui lui est relié"
            }
            Outil::Sculpter => {
                "gauche : ajouter le bloc en main · droit : creuser · Ctrl + gauche : lisser"
            }
            Outil::Relief => {
                "gauche : élever le terrain · droit : l'abaisser · Ctrl + gauche : l'aplanir \
                 à la hauteur pressée"
            }
            Outil::Pente => {
                "gauche : le départ, puis la pente depuis l'arrivée · droit : oublier les deux \
                 points · Ctrl + gauche : déplacer le départ · Ctrl + droit : tenir l'arrivée"
            }
            Outil::Forme => {
                "gauche : poser la forme du bloc en main sur la face visée · droit : la creuser \
                 dans la matière"
            }
            Outil::Texte => {
                "gauche : écrire le texte du bloc en main sur la face visée · droit : le graver \
                 dans la matière"
            }
            Outil::Chemin => {
                "gauche : un nœud de plus · droit : retirer le dernier · Entrée : poser le \
                 chemin · Échap : l'abandonner"
            }
            Outil::Mur => {
                "gauche : un point (le premier ferme, le dernier finit) · droit : retirer un point \
                 · Ctrl + gauche : choisir l'élément visé"
            }
            Outil::Dalle => {
                "gauche : un sommet (le premier ou le dernier pose la dalle) · droit : retirer un \
                 sommet · Ctrl + gauche : choisir l'élément visé"
            }
            Outil::Ouverture => {
                "gauche : percer l'ouverture dans le mur visé · droit : la tourner vers l'autre \
                 côté · Ctrl + gauche : choisir l'élément visé"
            }
            Outil::Toit => {
                "gauche : un sommet (le premier ou le dernier pose le toit) · droit : retirer un \
                 sommet · Ctrl + gauche : choisir l'élément visé"
            }
            Outil::Metre => {
                "gauche : le premier point, puis le second (un troisième recommence) · droit : \
                 effacer la mesure"
            }
            Outil::Note => {
                "gauche : poser une note du texte de la fiche sur la face visée · droit : \
                 retirer les notes de la case visée"
            }
            Outil::Symetrie => {
                "gauche : poser le nœud au milieu de la face visée, d'une arête ou sur un coin \
                 · droit : le retirer · Ctrl+M : les miroirs · Ctrl+R : la rotation"
            }
        }
    }
}

/// **Les GROUPES d'outils** — les panneaux du ruban de Revit : ils rangent
/// la grille de la fenêtre Outils, groupe après groupe, et la bulle de
/// chaque outil nomme le sien.
///
/// Leur concaténation redonne [`Outil::TOUS`] dans l'ordre (un test
/// l'exige) : la grille est l'ordre de la table des outils.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupeOutils {
    /// Les gestes de SketchUp sur la sélection et le plan : tirer une face,
    /// tracer un volume, suivre un tracé.
    Faconner,
    /// Poser et casser — le clic droit de l'un fait l'autre.
    Blocs,
    /// Ce qui fait bouger ce qui est bâti, sans le redessiner : déplacer la
    /// sélection, extruder une face.
    Modifier,
    /// Les peintres — et le pot, qui peint ce qui est RELIÉ.
    Peinture,
    /// Ce qui change la FORME du terrain : sculpter, élever, mettre en
    /// pente.
    Terrain,
    /// Ce qui pose une forme calculée : forme, texte, chemin.
    Generer,
    /// Les outils de Revit, qui tracent sur le niveau.
    Construire,
    /// Ce qu'on pose depuis ailleurs : un composant, le presse-papiers.
    Placer,
    /// L'onglet *Annoter* de Revit : mesurer, et laisser un mot.
    Annoter,
    Symetrie,
}

impl GroupeOutils {
    /// Ceux du MONDE, puis ceux du DESSIN — l'ordre d'[`Outil::TOUS`].
    pub const TOUS: [GroupeOutils; 10] = [
        GroupeOutils::Blocs,
        GroupeOutils::Modifier,
        GroupeOutils::Peinture,
        GroupeOutils::Terrain,
        GroupeOutils::Generer,
        GroupeOutils::Placer,
        GroupeOutils::Symetrie,
        GroupeOutils::Faconner,
        GroupeOutils::Construire,
        GroupeOutils::Annoter,
    ];

    /// Le mode du groupe : celui de ses outils, qui n'en ont qu'un.
    pub fn mode(self) -> Mode {
        self.outils()[0].mode()
    }

    /// Les groupes d'un mode, dans l'ordre de la grille.
    pub fn du_mode(m: Mode) -> &'static [GroupeOutils] {
        match m {
            Mode::Edition => &GroupeOutils::TOUS[..7],
            Mode::Conception => &GroupeOutils::TOUS[7..],
        }
    }

    pub const fn outils(self) -> &'static [Outil] {
        match self {
            GroupeOutils::Faconner => &[Outil::Tirer, Outil::Volume, Outil::Suivre],
            GroupeOutils::Blocs => &[Outil::Poser, Outil::Casser],
            GroupeOutils::Modifier => &[Outil::Deplacer, Outil::Extruder],
            GroupeOutils::Peinture => &[
                Outil::Peindre,
                Outil::Degrade,
                Outil::Bruit,
                Outil::PotDePeinture,
            ],
            GroupeOutils::Terrain => &[Outil::Sculpter, Outil::Relief, Outil::Pente],
            GroupeOutils::Generer => &[Outil::Forme, Outil::Texte, Outil::Chemin],
            GroupeOutils::Construire => &[
                Outil::Mur,
                Outil::Dalle,
                Outil::Ouverture,
                Outil::Toit,
                Outil::Composant,
            ],
            GroupeOutils::Placer => &[Outil::Coller, Outil::Tampon],
            GroupeOutils::Annoter => &[Outil::Metre, Outil::Note],
            GroupeOutils::Symetrie => &[Outil::Symetrie],
        }
    }

    pub const fn nom(self) -> &'static str {
        match self {
            GroupeOutils::Faconner => "Façonner",
            GroupeOutils::Blocs => "Blocs",
            GroupeOutils::Modifier => "Modifier",
            GroupeOutils::Peinture => "Peinture",
            GroupeOutils::Terrain => "Terrain",
            GroupeOutils::Generer => "Générer",
            GroupeOutils::Construire => "Construire",
            GroupeOutils::Placer => "Placer",
            GroupeOutils::Annoter => "Annoter",
            GroupeOutils::Symetrie => "Symétrie",
        }
    }

    /// Le groupe d'un outil.
    pub fn de(o: Outil) -> GroupeOutils {
        GroupeOutils::TOUS
            .into_iter()
            .find(|g| g.outils().contains(&o))
            .expect("chaque outil a son groupe")
    }
}

// ── le dégradé ──────────────────────────────────────────────────────────────

/// La palette d'un premier dégradé, du plus sombre au plus clair : sans
/// elle, le premier trait de l'outil ne poserait rien.
pub const BLOCS_DU_DEGRADE: [&str; 4] = [
    "minecraft:deepslate",
    "minecraft:stone",
    "minecraft:diorite",
    "minecraft:calcite",
];

/// **Le peintre en dégradé** : les paramètres de l'opération « degrade » du
/// catalogue — la fiche les dessine depuis son descripteur, rien n'est
/// recopié ici — et ses deux points, posés au clic.
#[derive(Debug, Clone, PartialEq)]
pub struct ReglageDegrade {
    /// Blocs, forme, passage, bouts, cible : les DÉFAUTS du descripteur, et
    /// [`BLOCS_DU_DEGRADE`] pour les blocs. `depuis` et `vers` y sont
    /// aussi, mais ce sont les points ci-dessous qui partent.
    pub params: Params,
    /// Le départ : le premier bloc y est pur.
    pub depart: Option<BlockPos>,
    /// L'arrivée : le dernier bloc y est pur. Sans tenue, chaque trait la
    /// pose là où il commence ; elle reste ensuite pour « Appliquer à la
    /// sélection ».
    pub arrivee: Option<BlockPos>,
    /// Posée exprès (Ctrl + droit) : les traits ne la déplacent plus.
    pub tenue: bool,
}

impl Default for ReglageDegrade {
    fn default() -> Self {
        let mut params = catalogue::descripteur("degrade")
            .expect("le dégradé est au catalogue")
            .defauts();
        params.poser(
            "blocs",
            Valeur::Melange(
                BLOCS_DU_DEGRADE
                    .iter()
                    .map(|b| (1, b.to_string()))
                    .collect(),
            ),
        );
        ReglageDegrade {
            params,
            depart: None,
            arrivee: None,
            tenue: false,
        }
    }
}

impl ReglageDegrade {
    /// Les paramètres de l'opération entre ces deux points.
    pub fn params_entre(&self, depuis: BlockPos, vers: BlockPos) -> Params {
        let mut p = self.params.clone();
        p.poser("depuis", Valeur::Vecteur([depuis.x, depuis.y, depuis.z]));
        p.poser("vers", Valeur::Vecteur([vers.x, vers.y, vers.z]));
        p
    }

    /// **Le dégradé que ces deux points donneraient**, ou ce qui l'en
    /// empêche — par [`catalogue::degrade_de`], la lecture même de
    /// l'opération : l'aperçu ne peut pas tracer un autre dégradé que celui
    /// qui part, et la fiche refuse avec les mots du moteur. Les blocs sont
    /// internés dans une table qu'on jette : l'aperçu dessine des bandes, il
    /// ne les nomme pas.
    pub fn compiler(&self, depuis: BlockPos, vers: BlockPos) -> Result<tf_ops::Degrade, String> {
        catalogue::degrade_de(
            &self.params_entre(depuis, vers),
            &mut tf_anvil::Interner::new(),
        )
        .map_err(|e| e.to_string())
    }
}

/// Ce que l'aperçu du dégradé trace — relevé par [`Etat::apercu_degrade`].
#[derive(Debug, Clone, PartialEq)]
pub struct ApercuDegrade {
    pub depart: BlockPos,
    pub arrivee: BlockPos,
    /// L'arrivée est POSÉE — tenue, ou celle du trait en cours. Sinon elle
    /// suit le curseur, et le trait est plus pâle.
    pub posee: bool,
    /// Une sphère : l'arrivée donne le RAYON.
    pub sphere: bool,
    /// Où commence chaque bande, de 0 à 1 — vide quand le dégradé ne tient
    /// pas (deux fois la même case, un axe trop long, aucun bloc).
    pub debuts: Vec<f32>,
}

// ── le relief et la pente ───────────────────────────────────────────────────

/// **L'outil Relief** — l'*Elevation* d'Axiom : UNE fiche pour les deux
/// opérations du catalogue qu'il pilote, « elever » (gauche monte, droit
/// descend) et « aplanir » (Ctrl + gauche, à la hauteur pressée).
#[derive(Debug, Clone, PartialEq)]
pub struct ReglageRelief {
    /// Hauteur, atténuation, profil — ceux d'« elever » —, niveau et sens —
    /// ceux d'« aplanir ». Les DÉFAUTS des descripteurs, et l'atténuation
    /// d'« elever » quand les deux en ont une : elle fond un coup de
    /// pinceau en bosse plutôt qu'en marche.
    pub params: Params,
}

impl Default for ReglageRelief {
    fn default() -> Self {
        let mut params = catalogue::descripteur("aplanir")
            .expect("aplanir est au catalogue")
            .defauts();
        for (nom, v) in catalogue::descripteur("elever")
            .expect("elever est au catalogue")
            .defauts()
            .iter()
        {
            params.poser(nom, v.clone());
        }
        ReglageRelief { params }
    }
}

impl ReglageRelief {
    /// La hauteur d'un trait, LUE COMME LE MOTEUR LA LIRA (`entier_lu`).
    pub fn hauteur(&self) -> i32 {
        self.entier_lu("elever", "hauteur")
    }

    /// Le niveau d'« Aplanir la sélection », lu de même.
    pub fn niveau(&self) -> i32 {
        self.entier_lu("aplanir", "niveau")
    }

    /// Un entier de la fiche passé par le NORMALISEUR de `op` : serré sur
    /// ses bornes, son défaut s'il manque. Le champ respecte déjà les
    /// bornes, mais une valeur posée d'ailleurs ne doit ni déborder une
    /// addition de hauteurs (`GesteRelief::boite`) ni annoncer un geste que
    /// le moteur ramènerait à un autre. D'un autre genre, elle vaut 0 : rien
    /// ne bouge, et le geste le dit.
    fn entier_lu(&self, op: &str, nom: &str) -> i32 {
        let mut p = Params::new();
        if let Some(v) = self.params.get(nom) {
            p.poser(nom, v.clone());
        }
        let lu = catalogue::descripteur(op).and_then(|d| catalogue::normaliser(d, &p).ok());
        match lu.as_ref().and_then(|q| q.get(nom)) {
            // Dans les bornes du descripteur, qui tiennent dans un `i32` —
            // un test l'exige.
            Some(Valeur::Entier(n)) => *n as i32,
            _ => 0,
        }
    }

    /// Les paramètres de `op` — ceux que SON descripteur déclare, pris dans
    /// la fiche —, et `nom` réglé à `v`.
    fn params_de(&self, op: &str, nom: &str, v: i32) -> Params {
        let mut p = Params::new();
        for decl in catalogue::descripteur(op).map_or(&[][..], |d| d.params) {
            if let Some(x) = self.params.get(decl.nom) {
                p.poser(decl.nom, x.clone());
            }
        }
        p.poser(nom, Valeur::Entier(i64::from(v)));
        p
    }

    /// Les paramètres d'« elever » de `hauteur` blocs.
    pub fn params_elever(&self, hauteur: i32) -> Params {
        self.params_de("elever", "hauteur", hauteur)
    }

    /// Les paramètres d'« aplanir » au `niveau`.
    pub fn params_aplanir(&self, niveau: i32) -> Params {
        self.params_de("aplanir", "niveau", niveau)
    }
}

/// **L'outil Pente** — le *Slope* d'Axiom : les paramètres de l'opération
/// « pente » du catalogue, et ses deux points posés au clic, comme ceux du
/// dégradé.
#[derive(Debug, Clone, PartialEq)]
pub struct ReglagePente {
    /// Forme, sens, atténuation, profil : les DÉFAUTS du descripteur.
    /// `depuis` et `vers` y sont aussi, mais ce sont les points ci-dessous
    /// qui partent.
    pub params: Params,
    /// Le départ : la pente y donne au terrain la hauteur de cette case.
    pub depart: Option<BlockPos>,
    /// L'arrivée, de même. Sans tenue, chaque trait la pose là où il
    /// commence ; elle reste ensuite pour « Appliquer à la sélection ».
    pub arrivee: Option<BlockPos>,
    /// Posée exprès (Ctrl + droit) : les traits ne la déplacent plus.
    pub tenue: bool,
}

impl Default for ReglagePente {
    fn default() -> Self {
        ReglagePente {
            params: catalogue::descripteur("pente")
                .expect("la pente est au catalogue")
                .defauts(),
            depart: None,
            arrivee: None,
            tenue: false,
        }
    }
}

impl ReglagePente {
    /// Les paramètres de l'opération entre ces deux points.
    pub fn params_entre(&self, depuis: BlockPos, vers: BlockPos) -> Params {
        let mut p = self.params.clone();
        p.poser("depuis", Valeur::Vecteur([depuis.x, depuis.y, depuis.z]));
        p.poser("vers", Valeur::Vecteur([vers.x, vers.y, vers.z]));
        p
    }

    /// **La pente entre ces deux points peut-elle partir ?** Le refus est
    /// celui du MOTEUR, avec ses mots — `construire`, la lecture même de
    /// l'opération : la fiche ne peut pas refuser autre chose que lui.
    pub fn verifier(&self, depuis: BlockPos, vers: BlockPos) -> Result<(), String> {
        catalogue::construire(
            "pente",
            &self.params_entre(depuis, vers),
            &mut tf_anvil::Interner::new(),
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    /// Un cône autour du départ, plutôt qu'une rampe.
    pub fn cone(&self) -> bool {
        matches!(
            self.params.get("forme"),
            Some(Valeur::Texte(f))
                if tf_ops::FormePente::depuis_nom(f) == Some(tf_ops::FormePente::Cone)
        )
    }
}

/// Ce que l'aperçu de la pente trace — relevé par [`Etat::apercu_pente`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApercuPente {
    pub depart: BlockPos,
    pub arrivee: BlockPos,
    /// L'arrivée est POSÉE — tenue, ou celle du trait en cours. Sinon elle
    /// suit le curseur, et le trait est plus pâle.
    pub posee: bool,
    /// Un cône autour du départ : l'arrivée donne son rayon et sa hauteur.
    pub cone: bool,
}

/// **Les points qu'un champ de POSITION propose d'un clic** (`Saisie::Point`)
/// — relevés par [`Etat::points_proposes`] : l'interface les recopie, elle
/// ne les calcule pas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PointsProposes {
    /// La case visée. La visée se fige quand la souris passe sur une
    /// fenêtre : c'est celle qu'on désignait juste avant d'y venir.
    pub case_visee: Option<[i32; 3]>,
    /// Le centre de la sélection, AU BLOC PRÈS : une largeur paire tombe
    /// entre deux cases, et l'on prend celle de l'ouest (du bas, du nord) —
    /// la division plancher du dépôt.
    pub centre: Option<[i32; 3]>,
}

// ── le bruit ────────────────────────────────────────────────────────────────

/// La palette d'un premier bruit — une maçonnerie usée, du plus courant au
/// plus rare : sans elle, le premier trait ne poserait rien.
pub const BLOCS_DU_BRUIT: [(u32, &str); 4] = [
    (4, "minecraft:stone"),
    (3, "minecraft:andesite"),
    (2, "minecraft:cobblestone"),
    (1, "minecraft:mossy_cobblestone"),
];

/// **Le peintre à bruit** : les paramètres de l'opération « bruit » du
/// catalogue. La fiche les dessine depuis son descripteur ; rien n'est
/// recopié ici, pas même les bornes du numéro de motif.
#[derive(Debug, Clone, PartialEq)]
pub struct ReglageBruit {
    pub params: Params,
}

impl Default for ReglageBruit {
    fn default() -> Self {
        let mut params = catalogue::descripteur("bruit")
            .expect("le bruit est au catalogue")
            .defauts();
        params.poser(
            "blocs",
            Valeur::Melange(
                BLOCS_DU_BRUIT
                    .iter()
                    .map(|(n, b)| (*n, b.to_string()))
                    .collect(),
            ),
        );
        ReglageBruit { params }
    }
}

impl ReglageBruit {
    /// **Le bruit que ces paramètres donnent**, ou ce qui l'en empêche — par
    /// [`catalogue::bruit_de`], la lecture même de l'opération : l'aperçu ne
    /// peut pas montrer un autre bruit que celui qui part. Les blocs sont
    /// internés dans une table qu'on rend avec : l'aperçu les NOMME.
    pub fn compiler(&self) -> Result<(tf_ops::Bruit, tf_anvil::Interner), String> {
        let mut i = tf_anvil::Interner::new();
        let b = catalogue::bruit_de(&self.params, &mut i).map_err(|e| e.to_string())?;
        Ok((b, i))
    }

    /// Le numéro du motif.
    pub fn variante(&self) -> i64 {
        match self.params.get("variante") {
            Some(Valeur::Entier(n)) => *n,
            _ => 0,
        }
    }

    /// **Le motif suivant** — le clic droit : après le dernier, on revient
    /// au premier. La borne est celle du DESCRIPTEUR.
    pub fn motif_suivant(&mut self) -> i64 {
        let max = catalogue::descripteur("bruit")
            .and_then(|d| d.params.iter().find(|p| p.nom == "variante"))
            .and_then(|p| match p.saisie {
                catalogue::Saisie::Entier { max, .. } => Some(max),
                _ => None,
            })
            .unwrap_or(0);
        let v = if self.variante() >= max {
            0
        } else {
            self.variante() + 1
        };
        self.params.poser("variante", Valeur::Entier(v));
        v
    }
}

/// Le côté de l'aperçu du bruit, en points.
pub const COTE_APERCU_BRUIT: usize = 64;

/// **Ce que l'aperçu du bruit montre** : une tranche horizontale, vue d'en
/// haut et centrée sur la sélection — le bloc que l'opération poserait en
/// chaque point, tramage compris. Nord en haut, ouest à gauche : l'ordre de
/// la vue en plan.
#[derive(Debug, Clone, PartialEq)]
pub struct ApercuBruit {
    /// Le point en haut à gauche — le coin nord-ouest —, à la hauteur de la
    /// tranche.
    pub origine: BlockPos,
    /// Les blocs entre deux points voisins : un point par bloc tant que
    /// quatre motifs tiennent dans [`COTE_APERCU_BRUIT`] blocs, sinon assez
    /// pour qu'ils y tiennent — un motif de cent blocs dans soixante-quatre
    /// ne montrerait qu'une tache.
    pub pas: i32,
    /// Le rang du bloc en chaque point, ligne par ligne :
    /// `bandes[ligne * COTE_APERCU_BRUIT + colonne]` est en
    /// `(origine.x + colonne × pas, origine.y, origine.z + ligne × pas)`.
    pub bandes: Vec<u8>,
    /// Les blocs, dans l'ordre des bandes, chacun avec sa largeur — sa
    /// part des cases sur la somme.
    pub blocs: Vec<(u32, String)>,
}

/// Un bruit compilé, et ses bandes NOMMÉES — largeur et bloc, dans l'ordre.
pub type BruitCompile = (Arc<tf_ops::bruit::TirageBruit>, Vec<(u32, String)>);

/// **Le bruit compilé et l'aperçu, gardés** — sur deux étages, parce
/// qu'ils ne changent pas pour les mêmes raisons : la répartition se
/// MESURE quand les paramètres changent (32 768 cases), la tranche se
/// refait quand la sélection bouge (4 096). Déplacer la sélection ne doit
/// pas remesurer le champ.
/// **La rangée de l'assistant, résolue et gardée** tant que ni elle ni la
/// table des couleurs ne changent : la fiche la relit à chaque image, et la
/// résoudre trie toute la table pour chaque case libre.
#[derive(Debug, Clone, Default)]
struct MemoGamme {
    cle: Option<(Gamme, u64)>,
    resolue: Arc<Vec<gamme::Resolue>>,
    calculs: u64,
}

#[derive(Debug, Clone, Default)]
struct MemoBruit {
    compile: Option<(Params, Result<BruitCompile, String>)>,
    apercu: Option<((u64, BlockPos), Arc<ApercuBruit>)>,
    mesures: u64,
    tranches: u64,
}

/// Une case, comme on l'écrit à quelqu'un.
fn texte_de_case(c: BlockPos) -> String {
    format!("{}, {}, {}", c.x, c.y, c.z)
}

// ── les échanges ────────────────────────────────────────────────────────────

/// Un fichier d'échange trouvé sur la machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouve {
    pub chemin: std::path::PathBuf,
    pub nom: String,
    pub octets: u64,
}

/// **Une boîte de dialogue du système à ouvrir** — demandée par un bouton
/// « Parcourir… », ouverte par la coque, qui rend un chemin à
/// [`Etat::recevoir_chemin`].
///
/// L'état dit QUOI chercher et D'OÙ partir ; il ne sait pas quel système
/// répond. C'est ce qui le garde testable sans fenêtre, et ce qui fait qu'un
/// chemin choisi au dialogue suit EXACTEMENT le chemin d'un chemin tapé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parcourir {
    /// Le dossier d'un monde — celui qui contient `level.dat`.
    Monde { depuis: Option<std::path::PathBuf> },
    /// Un fichier d'échange à importer (`.litematic`, `.schem`, `.nbt`).
    Importer { depuis: Option<std::path::PathBuf> },
    /// Le dossier où exporter.
    DossierDExport { depuis: Option<std::path::PathBuf> },
}

/// **Ce que le panneau des échanges retient** — exporter la sélection,
/// importer un fichier.
#[derive(Debug, Clone, PartialEq)]
pub struct Echanges {
    pub format: tf_formats::Format,
    /// Le nom du fichier, sans extension — il deviendra un nom de FICHIER
    /// (`nom_de_fichier`).
    pub nom: String,
    /// Où exporter. Proposé selon le format — là où l'outil qui le lit le
    /// cherche — et modifiable.
    pub dossier: String,
    /// Un chemin tapé ou collé, pour importer.
    pub a_importer: String,
    /// Les fichiers d'échange trouvés, du plus récent au plus ancien.
    pub trouves: Vec<Trouve>,
    /// Coller écrase-t-il avec l'AIR de l'extrait ? Non par défaut, comme
    /// WorldEdit : on colle un bâtiment sur un terrain, pas un cube d'air.
    pub avec_air: bool,
    /// Le `DataVersion` du monde ouvert (`level.dat`) : ce qu'un export
    /// emporte, et ce à quoi un import se compare.
    pub version_monde: Option<i32>,
    /// L'installation du monde ouvert, et le monde lui-même : les dossiers
    /// d'échange par défaut en dépendent.
    pub installation: Option<std::path::PathBuf>,
    pub monde: Option<std::path::PathBuf>,
}

/// **La bibliothèque de plans**, telle que sa fenêtre la montre — le
/// *Blueprint Browser* d'Axiom (`crate::bibliotheque`).
#[derive(Debug, Clone, Default)]
pub struct Plans {
    /// Où elle vit ; `None` quand le système n'a pas de dossier pour
    /// l'application (ni LOCALAPPDATA, ni HOME). La COQUE la pose : l'état
    /// ne lit pas l'environnement.
    pub racine: Option<std::path::PathBuf>,
    /// Ce que la dernière lecture du dossier a trouvé.
    pub rayonnage: crate::bibliotheque::Rayonnage,
    /// Ce qu'on cherche.
    pub recherche: String,
    /// Le nom du plan à ranger, quand le rangement est ouvert (Ctrl+P).
    pub a_ranger: Option<String>,
    /// Ouvrir la section et donner la main au champ du nom — UNE fois :
    /// l'interface le consomme.
    pub montrer: bool,
}

impl Default for Echanges {
    fn default() -> Self {
        Echanges {
            // Litematica d'abord : pour bâtir en survie sur un serveur, c'est
            // lui qui montre le build à reproduire.
            format: tf_formats::Format::Litematic,
            nom: String::new(),
            dossier: String::new(),
            a_importer: String::new(),
            trouves: Vec::new(),
            avec_air: false,
            version_monde: None,
            installation: None,
            monde: None,
        }
    }
}

/// Minecraft 1.18.2 : le `DataVersion` qu'on suppose quand le monde ne dit
/// pas le sien — la version du serveur que ce projet sert d'abord.
pub const DV_PAR_DEFAUT: i32 = 2975;

/// **Où un format se range**, par défaut : là où l'outil qui le lit le
/// cherche. Litematica lit `schematics/` à la racine de l'installation,
/// WorldEdit en solo `config/worldedit/schematics/`, et un bloc de structure
/// charge `minecraft:<nom>` depuis `generated/minecraft/structures/` DU
/// MONDE.
pub fn dossier_par_defaut(
    format: tf_formats::Format,
    installation: Option<&std::path::Path>,
    monde: Option<&std::path::Path>,
) -> Option<std::path::PathBuf> {
    use tf_formats::Format;
    match format {
        Format::Litematic => installation.map(|i| i.join("schematics")),
        Format::SpongeV2 | Format::SpongeV3 => {
            installation.map(|i| i.join("config").join("worldedit").join("schematics"))
        }
        Format::Structure => {
            monde.map(|m| m.join("generated").join("minecraft").join("structures"))
        }
    }
}

/// **Un nom qui devient un nom de FICHIER**, sous Windows comme ailleurs.
///
/// On ne retire que ce qu'un système de fichiers refuse VRAIMENT : les
/// caractères interdits de Windows et les contrôles, les noms de périphériques
/// réservés (`CON`, `LPT1`…), un point ou une espace en fin de nom. Jamais
/// `\w` : « Vallée » deviendrait `Vall_e`, et deux builds coréens sortiraient
/// sous le même nom — le piège qu'`ExeWorldEdit` a payé.
///
/// Windows juge un nom de périphérique sur ce qui précède le PREMIER point,
/// espaces de fin retirées : `CON.txt` et `CON .txt` sont la console. Et les
/// ports vont de 0 à 9, plus `¹`, `²` et `³`.
pub fn nom_de_fichier(nom: &str) -> String {
    let propre: String = nom
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let propre = propre.trim().trim_end_matches(['.', ' ']).to_string();
    let base = propre
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let port = base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|n| {
            let mut c = n.chars();
            matches!(
                (c.next(), c.next()),
                (Some('0'..='9' | '¹' | '²' | '³'), None)
            )
        });
    let reserve = port
        || matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        );
    if propre.is_empty() {
        "export".into()
    } else if reserve {
        format!("_{propre}")
    } else {
        propre
    }
}

/// **Les fichiers d'échange de ces dossiers**, du plus récent au plus ancien —
/// reconnus à leur extension pour la LISTE seulement : c'est la lecture qui
/// décidera, par leurs octets, de ce qu'ils sont.
///
/// Les extensions viennent de `Format::extension` — une table de plus
/// divergerait au premier format ajouté —, plus le `.schematic` d'avant 1.13 :
/// la lecture le refuse en le NOMMANT, ce qui vaut mieux qu'un fichier que la
/// liste tairait.
pub fn fichiers_d_echange(dossiers: &[std::path::PathBuf]) -> Vec<Trouve> {
    let mut v: Vec<(std::time::SystemTime, Trouve)> = Vec::new();
    for d in dossiers {
        let Ok(lecture) = std::fs::read_dir(d) else {
            continue;
        };
        for e in lecture.flatten() {
            let chemin = e.path();
            let Some(ext) = chemin
                .extension()
                .map(|x| x.to_string_lossy().to_ascii_lowercase())
            else {
                continue;
            };
            if ext != "schematic"
                && !tf_formats::Format::TOUS
                    .iter()
                    .any(|f| f.extension() == ext)
            {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if !m.is_file() {
                continue;
            }
            v.push((
                m.modified().unwrap_or(std::time::UNIX_EPOCH),
                Trouve {
                    nom: e.file_name().to_string_lossy().into_owned(),
                    chemin,
                    octets: m.len(),
                },
            ));
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.nom.cmp(&b.1.nom)));
    v.into_iter().map(|(_, t)| t).take(40).collect()
}

/// Les hauteurs que le plan de référence peut prendre : les frontières de
/// cases du monde depuis 1.18, du fond (−64) au plafond (320).
pub const PLAN_Y: (i32, i32) = (-64, 320);

/// **La hauteur où se pose le plan** pour une hauteur demandée — celle d'un
/// niveau, celle d'une boîte —, bornée à [`PLAN_Y`]. Une seule règle pour
/// ACTIVER un niveau, RECONNAÎTRE celui qui porte le plan et CHOISIR celui
/// qui montre une boîte (`porter_le_plan_a`) : trois copies divergeraient
/// sur un niveau tapé hors du monde (`--niveaux "Fond:-100"`), qui pose le
/// plan au fond sans que rien ne l'y reconnaisse plus.
pub fn hauteur_de_plan(y: i32) -> i32 {
    y.clamp(PLAN_Y.0, PLAN_Y.1)
}

/// Jusqu'où, le long du regard, on cherche le plan pour centrer sa grille.
/// Au-delà, la grille se centre sous l'œil : un regard presque horizontal
/// couperait le plan à des milliers de blocs.
pub const PORTEE_DU_PLAN: f32 = 512.0;

/// Ce qu'un pixel de panoramique déplace l'œil du VOL, en blocs.
const PAN_DU_VOL: f32 = 0.05;

/// **Ce qu'on cadre en ouvrant un monde qui ne montre RIEN.**
///
/// Un monde vide n'a pas de bornes : le cadrage retombait sur un cube
/// arbitraire à l'origine, et la caméra fixait un point du vide sans rien
/// pour s'y repérer — le plan de référence pouvait être à cent blocs sous
/// elle. On cadre donc un carré du PLAN autour de là où l'on joue.
///
/// `None` quand il y a quelque chose à cadrer (`bornes`), ou pas de plan :
/// l'appelant garde alors son cadrage.
pub fn cadre_du_vide(
    bornes: Option<([f32; 3], [f32; 3])>,
    plan: Option<i32>,
    ou: Option<[i32; 3]>,
) -> Option<([f32; 3], [f32; 3])> {
    if bornes.is_some() {
        return None;
    }
    let h = plan? as f32;
    let [x, _, z] = ou.unwrap_or([0, 0, 0]);
    let (x, z) = (x as f32 + 0.5, z as f32 + 0.5);
    Some((
        [x - CADRE_DU_VIDE, h, z - CADRE_DU_VIDE],
        [
            x + CADRE_DU_VIDE,
            h + CADRE_DU_VIDE * 0.5,
            z + CADRE_DU_VIDE,
        ],
    ))
}

/// Le demi-côté, en blocs, du carré de plan cadré dans un monde vide : deux
/// chunks de part et d'autre, de quoi voir la grille sans la noyer.
pub const CADRE_DU_VIDE: f32 = 32.0;

/// La dimension que la scène montre. La coque ne dessine que la surface
/// aujourd'hui (`scene.rs`) ; une instance d'une autre dimension n'est donc
/// jamais « sous le curseur ».
pub const DIMENSION_VUE: tf_world::source::Dimension = tf_world::source::Dimension::Overworld;

/// Les orientations d'une pose, dans l'ordre où l'inspecteur les propose.
pub const ORIENTATIONS: [Option<tf_blocks::Transfo>; 6] = [
    None,
    Some(tf_blocks::Transfo::Rot90),
    Some(tf_blocks::Transfo::Rot180),
    Some(tf_blocks::Transfo::Rot270),
    Some(tf_blocks::Transfo::MiroirX),
    Some(tf_blocks::Transfo::MiroirZ),
];

/// **Ce que le prochain clic du tampon poserait** (`Etat::pose_du_tampon`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseDuTampon {
    /// Le plan tiré ; `None` pour le presse-papiers.
    pub plan: Option<std::path::PathBuf>,
    pub nom: String,
    /// Sa taille RANGÉE, avant l'orientation.
    pub taille: [u32; 3],
    pub transfo: Option<tf_blocks::Transfo>,
    /// La case de pose et la face visée : ce que le fil reçoit, qui y
    /// recalcule la boîte sur ce qu'il pose vraiment.
    pub pose: BlockPos,
    pub face: Direction,
    /// Où il irait : l'aperçu.
    pub boite: tf_world::coords::BBox,
}

impl PoseDuTampon {
    /// Ce que la fiche et la barre en disent.
    pub fn decrire(&self) -> String {
        let b = self.boite;
        format!(
            "« {} », {} — {} × {} × {}",
            self.nom,
            nom_orientation(self.transfo),
            b.max.x - b.min.x + 1,
            b.max.y - b.min.y + 1,
            b.max.z - b.min.z + 1
        )
    }
}

/// Ce qu'une orientation veut dire, en mots.
pub const fn nom_orientation(t: Option<tf_blocks::Transfo>) -> &'static str {
    use tf_blocks::Transfo::*;
    match t {
        None => "telle quelle",
        Some(Rot90) => "quart de tour",
        Some(Rot180) => "demi-tour",
        Some(Rot270) => "trois quarts de tour",
        Some(MiroirX) => "miroir est-ouest",
        Some(MiroirZ) => "miroir nord-sud",
    }
}

/// **La nomenclature** de sa fenêtre : la dernière demandée, et ce que le
/// fil en a rendu.
///
/// Une réponse se rattache à sa demande par son NUMÉRO : deux demandes
/// peuvent être en vol, et seule la dernière se montre — une plus ancienne
/// arrivée après décrirait une sélection qu'on a quittée.
#[derive(Debug, Clone, Default)]
pub struct NomenclatureEnCours {
    /// Le numéro de la dernière demande.
    pub numero: u64,
    /// Ce qu'elle recense : la sélection D'ALORS, pour dire qu'elle a changé.
    demandee: Option<crate::moteur::ARecenser>,
    /// Le dernier relevé reçu…
    pub releve: Option<Arc<crate::moteur::Releve>>,
    /// … et ce qu'il recense.
    de: Option<crate::moteur::ARecenser>,
    /// Le monde a été écrit depuis le relevé : une liste de la sélection
    /// décrit le monde d'avant.
    monde_change: bool,
    /// *Affichage › Nomenclature de la sélection* : sa fenêtre passe
    /// devant, rouverte si on l'avait fermée.
    pub montrer: bool,
}

/// **Les réglages de l'outil Extruder** : ce qui fait partie d'une face, et
/// jusqu'où elle se lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageExtrusion {
    /// « Même bloc » par défaut : un mur de pierre encadré de chêne avance
    /// sans son cadre ; « tout sauf l'air » pousse la façade entière.
    pub critere: tf_ops::Critere,
    /// Au-delà, la face se coupe — et le dit.
    pub limite: u64,
}

impl Default for ReglageExtrusion {
    fn default() -> Self {
        ReglageExtrusion {
            critere: tf_ops::Critere::MemeBloc,
            limite: tf_ops::extrusion::LIMITE_DEFAUT,
        }
    }
}

/// **La face que l'outil Extruder pousserait**, lue sur la scène.
#[derive(Debug, Clone)]
pub struct FaceVisee {
    /// Vers où elle regarde : le côté d'où on la vise.
    pub sortie: Direction,
    pub cases: Arc<Ensemble>,
    /// Son contour en arêtes fusionnées ; `None` quand il serait trop
    /// détaillé pour être dessiné — on montre alors sa boîte.
    pub contour: Option<Arc<Vec<Arete>>>,
    /// La limite l'a coupée : elle continue au-delà.
    pub tronquee: bool,
    /// La version de la scène qui l'a produite, et le réglage. **Elle se
    /// garde tant que les deux tiennent et que le curseur reste dessus** :
    /// relire cent mille cases à chaque image pour retrouver la même face
    /// coûterait des dizaines de millisecondes — et un monde qui a changé
    /// la fausserait sans rien dire, d'où la version.
    pub version: u64,
    pub reglage: ReglageExtrusion,
}

/// **Une extrusion en cours** : la face attrapée, et de combien la souris
/// l'emmène.
#[derive(Debug, Clone)]
pub struct ExtrusionEnCours {
    pub face: FaceVisee,
    /// Le point du monde où le geste a commencé, sur le plan de la face :
    /// l'origine de la mesure, comme pour un tirage.
    pub ancre: [f32; 3],
    /// Couches gagnées (positif) ou perdues (négatif).
    pub couches: i32,
}

/// Ce qu'une extrusion de `n` couches fera, en une phrase.
pub fn texte_extrusion(sortie: Direction, n: i32) -> String {
    match n {
        0 => format!("face {} en main", sortie.nom()),
        n if n > 0 => format!("avancer de {n} couche(s) vers {}", sortie.nom()),
        n => format!("reculer de {} couche(s)", -n),
    }
}

/// **Un pousser-tirer en cours.**
///
/// Le premier tiers de SketchUp, et c'est un GESTE, pas une structure de
/// données : la sélection existe déjà, le remplissage aussi. Ce qui manquait
/// est la poignée.
#[derive(Debug, Clone)]
pub struct Tirage {
    /// La face attrapée.
    pub face: Direction,
    /// Le point du monde où le geste a commencé — l'origine de la mesure.
    pub ancre: [f32; 3],
    /// La sélection AVANT le geste.
    ///
    /// **On repart d'elle à chaque image**, jamais de la sélection courante :
    /// cumuler les tirages ferait accélérer la face à mesure qu'on la tire,
    /// ce qui se lit « la poignée s'emballe ».
    pub depart: Selection,
    /// Ce qui est tiré, en blocs. Négatif = poussé.
    pub blocs: i32,
    /// À quoi le tirage s'est accroché, s'il l'a fait. C'est le trait
    /// pointillé de SketchUp : sans lui, la face saute et on ne sait pas si
    /// l'on a mal visé ou si l'outil a décidé.
    pub raison: Option<Raison>,
    /// **La sélection GLISSE au lieu de grandir** — l'outil Déplacer. La
    /// face attrapée ne sert plus qu'à donner l'axe et la poignée ; au
    /// lâcher, c'est le CONTENU qui part, forme comprise.
    pub deplace: bool,
}

impl Tirage {
    /// Le décalage, en blocs, que le geste fait subir à la sélection — nul
    /// pour un tirage, qui fait grandir une face au lieu de déplacer.
    pub fn decalage(&self) -> [i32; 3] {
        if !self.deplace {
            return [0; 3];
        }
        let p = self.face.pas();
        [p[0] * self.blocs, p[1] * self.blocs, p[2] * self.blocs]
    }
}

/// **Ce que le geste fait de la sélection de départ** : la faire grandir par
/// sa face (tirer), ou la faire glisser le long de l'axe de cette face
/// (déplacer). Rend `None` quand rien ne change — une face qui ne peut pas
/// aller plus loin.
fn appliquer_le_geste(
    depart: Selection,
    face: Direction,
    n: i32,
    deplace: bool,
) -> Option<Selection> {
    let mut s = depart;
    let bouge = if deplace {
        let p = face.pas();
        s.deplacer([p[0] * n, p[1] * n, p[2] * n])
    } else {
        s.agrandir(face, n)
    };
    bouge.then_some(s)
}

/// **Les réglages du lasso.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglageLasso {
    /// L'épaisseur prise sous la surface vue, en blocs. Un : la peau.
    pub profondeur: u32,
    /// Prendre aussi les blocs qui ne bouchent pas leur case — fleurs,
    /// herbes, torches. Faux par défaut : on entoure un terrain pour son
    /// SOL, et l'herbe haute qui le couvre le cacherait.
    pub non_solides: bool,
}

impl Default for ReglageLasso {
    fn default() -> Self {
        ReglageLasso {
            profondeur: 1,
            non_solides: false,
        }
    }
}

/// L'état complet de la coque.
#[derive(Debug, Clone)]
pub struct Etat {
    pub mode: Mode,
    pub vue: Vue,
    /// La vue EN PLAN quand elle est active (F5) ; `None` : le vol. Elle ne
    /// touche pas à `vue` — voir [`VuePlan`].
    pub en_plan: Option<VuePlan>,
    /// L'ÉLÉVATION quand elle est active (F6) — jamais en même temps que le
    /// plan : les deux bascules se relaient. Elle ne touche pas à `vue` non
    /// plus — voir [`VueElevation`].
    pub en_elevation: Option<VueElevation>,
    /// Ce que la molette enfoncée a glissé vers le prochain quart de tour
    /// d'élévation, en radians. Toute élévation qui change de regard le
    /// remet à zéro : un reste glissé vers l'ancien quart ne doit pas
    /// tourner la nouvelle.
    pub(crate) quart_de_tour: f32,
    /// **L'orbite**, quand on l'a choisie (F7, ou un double-clic de molette) :
    /// un point du monde devient le point fixe, et `vue` en est la
    /// CONSÉQUENCE — l'œil sur la droite qui le traverse, à sa distance.
    /// `None` : le vol, où le point fixe est l'œil. Elle ne vaut que dans la
    /// vue 3D ; le plan et l'élévation la laissent intacte, et on la
    /// retrouve en sortant.
    pub orbite: Option<Orbite>,
    /// Couper AUSSI la vue 3D au-dessus du niveau, comme le plan : regarder
    /// dans un bâtiment sans lui ôter son toit.
    pub coupe_3d: bool,
    /// **Les vues enregistrées du monde** — les *Saved Views* d'Axiom, en
    /// onglets au-dessus de la vue (`crate::vues`).
    pub vues: crate::vues::Vues,
    /// Le nom qu'on est en train de taper pour une vue, `(vue, texte)` :
    /// l'onglet devient un champ tant qu'il est là.
    pub renommage_vue: Option<(usize, String)>,
    /// Les vues ont changé depuis la dernière écriture : la coque les écrit
    /// dans la séance du monde, et remet le drapeau.
    pub vues_a_ecrire: bool,
    pub selection: Selection,
    pub quadrillage: Quadrillage,
    /// Tolérance d'accrochage, en blocs. Zéro l'éteint.
    pub tolerance: i32,
    /// Le VOLUME visé dans la sélection — sphère, cylindre, murs…
    ///
    /// Gardé ici et non dans les paramètres de l'opération : il vient des
    /// gestes, pas du descripteur, et il doit survivre au changement
    /// d'opération. Le mettre dans le formulaire le ferait réapparaître comme
    /// un champ de chaque opération, ce qu'il n'est pas.
    pub volume: tf_ops::Volume,
    /// Évide la FORME — `//hsphere`. Géométrique, pas topologique.
    pub creux: Option<f64>,
    /// Compter les blocs modifiés exactement.
    ///
    /// **× 31 à l'étage palette** : c'est le parcours qu'on vient d'éviter.
    /// Un choix, jamais un service rendu d'office — je l'avais câblé à `true`
    /// dans le bouton, ce qui est très exactement ce que ce dépôt s'interdit.
    pub compter: bool,
    /// La graine des tirages. Zéro en dur rendait tous les mélanges
    /// identiques d'un projet à l'autre, et elle n'était réglable nulle part.
    pub seed: u64,
    pub vise: SousLeCurseur,
    /// L'opération choisie et ses paramètres.
    pub atelier: Atelier,
    /// **L'outil en main** — quand il y en a un : en Dessin toujours, au
    /// Monde seulement si `main_au_monde` le dit ; sinon la main tient un
    /// outil de SÉLECTION. Ne se lit jamais seul : [`Etat::outil_en_main`].
    pub outil: Outil,
    /// **Au Monde, la main tient-elle un OUTIL** (un pinceau, un peintre, la
    /// forme…) plutôt qu'un outil de sélection, dont gauche et droit posent
    /// les deux coins ?
    pub main_au_monde: bool,
    /// Ce que chaque mode avait en main quand on l'a quitté : y revenir le
    /// rend. Au Monde, `None` est un outil de sélection.
    pub dernier_outil_dessin: Outil,
    pub dernier_outil_monde: Option<Outil>,
    /// Le pousser-tirer en cours, s'il y en a un.
    pub tirage: Option<Tirage>,
    /// Le bloc que le pousser-tirer pose. Celui de l'opération choisie quand
    /// elle en nomme un, sinon de la pierre — jamais rien, sinon le geste
    /// n'écrirait pas.
    pub bloc_tirage: String,
    /// Ce que l'interface veut envoyer au moteur, posé pendant le dessin et
    /// ramassé juste après.
    ///
    /// **L'interface ne parle pas au moteur elle-même.** Elle DÉCRIT ce
    /// qu'elle veut ; la boucle envoie. Sans cette séparation, dessiner un
    /// bouton demanderait de tenir un canal, et l'interface ne se testerait
    /// plus sans fil.
    pub demande: Option<crate::moteur::Commande>,
    /// Le moteur travaille-t-il ? C'est ce qui grise le bouton.
    pub occupe: bool,
    /// Le monde ouvert est-il éditable ? La fixture ne l'est pas, et il faut
    /// le DIRE plutôt que de griser sans raison.
    pub editable: bool,
    /// L'utilisateur confirme-t-il que Minecraft est fermé ?
    ///
    /// **Ce n'est pas un réglage de confort.** Hors Windows, le verrou
    /// `session.lock` est consultatif et une ouverture réussie ne prouve rien :
    /// `probe_lock` rend `{ locked, reliable }`, et réduire ça à un booléen
    /// serait affirmer qu'un monde est libre sans le savoir. C'est donc
    /// l'utilisateur qui tranche, et il doit le faire EXPRÈS.
    pub jeu_ferme: bool,
    /// Ce que l'interface a à dire, en une ligne. Vide = rien à signaler.
    pub message: String,
    /// L'écran d'ouverture d'un monde.
    pub accueil: crate::accueil::Accueil,
    /// Ce que les champs de bloc proposent. La coque le nourrit — le pack à
    /// l'ouverture, les états de la scène à mesure qu'ils arrivent.
    pub nuancier: crate::nuancier::Nuancier,
    /// Les règles du pack, celles que le fil moteur reçoit — la coque pose
    /// les mêmes. La fiche de « Lisser en formes » y lit la famille qu'elle
    /// posera, SANS attendre (`Regles::sans_attendre`).
    pub regles: crate::regles::Regles,
    /// L'état de la case visée, tel que la scène le tient : ce que la pipette
    /// prend, et la première proposition de chaque champ de bloc.
    pub bloc_vise: Option<String>,
    /// **La pipette ARMÉE par son bouton** : le prochain clic gauche sur la
    /// scène prend le bloc au lieu d'agir. Le bouton ne peut pas la déclencher
    /// lui-même — pour l'atteindre, la souris a quitté ce qu'elle désignait.
    pub pipette_armee: bool,
    /// Le plan de référence : ce que vise un rayon qui ne touche rien.
    pub plan: PlanDeReference,
    /// La surface du monde ouvert est-elle VIDE ? Alors les opérations y
    /// créent les chunks qui manquent — l'interface le dit.
    pub monde_vide: bool,
    /// Le nom du monde ouvert, tel que le JEU l'affiche — `level.dat`, sinon
    /// son dossier. `None` : la fixture, aucun monde derrière.
    pub nom_du_monde: Option<String>,
    /// Le thème de l'interface. Un choix d'affichage, qui ne change rien de
    /// ce que la coque décide.
    pub habit: crate::habit::Theme,
    /// Le document des composants, tel que le fil l'a PUBLIÉ. L'interface ne
    /// le lit jamais du disque.
    pub composants: crate::moteur::Composants,
    /// La définition que l'outil « Composant » pose.
    pub composant_choisi: Option<u64>,
    /// Le nom tapé pour créer un composant, ou renommer le choisi.
    pub nom_composant: String,
    /// L'orientation de la prochaine pose — d'un composant comme d'un
    /// collage. Un choix de l'utilisateur : elle survit au changement de
    /// monde.
    pub orientation: Option<tf_blocks::Transfo>,
    /// Le presse-papiers, tel que le fil l'a PUBLIÉ.
    pub presse: crate::moteur::PressePapiers,
    /// Le panneau des échanges.
    pub echanges: Echanges,
    /// La bibliothèque de plans.
    pub plans: Plans,
    /// Ce que gauche et droit font en Édition.
    pub outil_selection: OutilSelection,
    /// **La sélection en CASES**, quand aucune boîte ne la décrit — la
    /// baguette, le pinceau, une combinaison. `selection` porte alors ses
    /// BORNES : tout ce qui ne sait lire qu'une boîte (exporter, copier, le
    /// résumé des coins) continue de lire quelque chose de juste.
    pub cases: Option<Arc<Ensemble>>,
    /// Son contour, calculé UNE fois quand elle change — jamais par image.
    /// `None` alors que `cases` est posé : trop détaillé, la vue dessine la
    /// boîte englobante.
    pub contour_cases: Option<Arc<Vec<Arete>>>,
    /// Les réglages de la baguette.
    pub reglage_baguette: tf_ops::Reglage,
    /// Les réglages de l'outil Extruder.
    pub reglage_extrusion: ReglageExtrusion,
    /// La face que l'outil Extruder survole, relue quand la scène change.
    pub face_survolee: Option<FaceVisee>,
    /// L'extrusion en main, s'il y en a une.
    pub extrusion: Option<ExtrusionEnCours>,
    /// **La mesure du MÈTRE** : un point posé, et le second qui suit la
    /// souris jusqu'au clic qui le fige. Figée, elle reste à l'écran d'un
    /// outil à l'autre — on mesure, puis on construit à cette distance.
    pub metre: Option<gestes::Mesure>,
    /// Où le milieu de la mesure tombe à l'ÉCRAN (coordonnées normalisées),
    /// relevé à chaque image avec la caméra : l'interface y écrit la mesure
    /// sans savoir fabriquer une caméra. `None` derrière l'œil.
    pub repere_metre: Option<[f32; 2]>,
    /// **Les lignes de niveau de l'élévation**, du bas vers le haut, relevées
    /// avec la caméra comme le repère du mètre — l'interface les trace sans
    /// savoir fabriquer une caméra. Vide hors de l'élévation : en plan, un
    /// niveau est le plan lui-même ; en vol, Revit n'en trace pas non plus.
    pub lignes_de_niveau: Vec<LigneDeNiveau>,
    /// **Les notes du monde** — un texte et sa flèche sur une face
    /// (`crate::notes`). Hors de la save : un fichier par monde, à côté des
    /// séances, comme les vues.
    pub notes: crate::notes::Notes,
    /// Les notes ont changé depuis la dernière écriture : la coque les
    /// écrit, et remet le drapeau.
    pub notes_a_ecrire: bool,
    /// Le texte de la PROCHAINE note — ce que le clic gauche de l'outil pose.
    pub texte_de_note: String,
    /// La note choisie : la fiche montre son texte, prêt à changer.
    pub note_choisie: Option<usize>,
    /// Le texte de la note choisie tel qu'on le tape ; il ne part qu'en
    /// quittant le champ (`valider_saisie_de_note`).
    pub saisie_de_note: String,
    /// Les notes se dessinent dans la vue (*Affichage › Notes*).
    pub montrer_notes: bool,
    /// Les notes de CETTE image, relevées avec la caméra.
    pub reperes_de_notes: Vec<RepereDeNote>,
    /// Ce que le navigateur de projet cherche (`crate::navigateur`) : chaque
    /// mot, sans casse ni accent.
    pub recherche_du_projet: String,
    /// Demande de montrer le navigateur — *Affichage › Navigateur de projet* :
    /// sa fenêtre passe devant, rouverte si on l'avait fermée.
    pub montrer_projet: bool,
    /// La nomenclature : ce que la sélection ou le presse-papiers demande
    /// d'objets (`crate::moteur::Releve`).
    pub nomenclature: NomenclatureEnCours,
    /// Le rapport largeur / hauteur de la dernière image relevée
    /// (`relever_vise`). Un cadrage demandé HORS de l'image — un clic du
    /// navigateur — en a besoin pour que ce qu'il montre tienne en largeur.
    pub aspect_de_l_image: f32,
    /// Les réglages de l'outil Forme : genre, taille, creux, pivot.
    pub reglage_forme: gestes::ReglageForme,
    /// Les réglages du pot de peinture : étendue, ressemblance, bord, portée.
    pub reglage_remplissage: gestes::ReglageRemplissage,
    /// **Par où le dernier remplissage est SORTI** — la case marquée en
    /// rouge dans la vue. Un message nomme une case ; la vue la MONTRE, et
    /// c'est elle qu'on va boucher. Oubliée dès que le monde change, qu'un
    /// autre remplissage part, ou à Échap.
    pub fuite: Option<tf_ops::remplissage::Sortie>,
    /// Les réglages du tampon : sa source, ses plans et leurs poids, ce qu'il
    /// tire au hasard, le numéro du tirage.
    pub reglage_tampon: crate::tampon::ReglageTampon,
    /// **Ce que le fil a lu des plans du tampon** : la taille de chacun, ou
    /// pourquoi il ne se lit pas. L'aperçu en a besoin AVANT le clic.
    pub plans_lus: std::collections::HashMap<std::path::PathBuf, Result<[u32; 3], String>>,
    /// Ce que la fiche du tampon cherche dans la bibliothèque.
    pub recherche_du_tampon: String,
    /// Les réglages de l'outil Texte : le texte, sa police, sa hauteur.
    pub reglage_texte: crate::texte::ReglageTexte,
    /// Le raster de ce texte, refait seulement quand ce qui DESSINE change.
    /// Une cellule : l'aperçu le lit depuis un `&Etat`, à chaque image.
    memo_texte: std::cell::RefCell<crate::texte::Memo>,
    /// Les réglages de l'outil Chemin : la courbe, le rayon, la coupe.
    pub reglage_chemin: crate::chemin::ReglageChemin,
    /// Les nœuds du chemin en main, dans l'ordre des clics.
    pub noeuds_chemin: Vec<BlockPos>,
    /// Les nœuds du dernier chemin posé : « Reprendre » les remet en main.
    pub dernier_chemin: Vec<BlockPos>,
    /// La courbe de l'aperçu, refaite seulement quand ses nœuds — curseur
    /// compris — ou son réglage changent : l'aperçu la relit à chaque image.
    memo_chemin: std::cell::RefCell<MemoChemin>,
    /// La bande de l'aperçu de Suivre, remesurée seulement quand le tracé ou
    /// la sélection changent.
    memo_bande: std::cell::RefCell<MemoBande>,
    /// La courbe de l'aperçu d'un tracé en courbe, recalculée seulement
    /// quand ses points — souris comprise — changent.
    memo_courbe: std::cell::RefCell<MemoCourbe>,
    /// Le pinceau — celui de la sélection, celui qui peint et celui qui
    /// sculpte.
    pub pinceau: Pinceau,
    /// Les paramètres du LISSAGE au pinceau : ceux de l'opération « Lisser »,
    /// bornes comprises — la fiche les dessine depuis son descripteur.
    pub lissage: Params,
    /// Ctrl + gauche lisse-t-il EN FORMES — dalles, escaliers, quarts de
    /// bloc de la famille choisie ? Et les paramètres de « Lisser en
    /// formes » que le trait emporte alors.
    pub sculpture_en_formes: bool,
    pub lissage_formes: Params,
    /// Le pinceau de PEINTURE garde-t-il les formes — une dalle repeinte
    /// reste une dalle (`tf_ops::garde_forme`) ?
    pub peinture_en_formes: bool,
    /// L'outil Forme et le Chemin posent-ils EN FORMES — « Poser en
    /// formes », le dessus habillé de la famille du bloc en main ? Et les
    /// réglages de cette famille, communs aux deux : genres et lissage.
    pub forme_en_formes: bool,
    pub chemin_en_formes: bool,
    pub pose_formes: Params,
    /// Le peintre en DÉGRADÉ : les paramètres de l'opération « degrade »,
    /// et ses deux points.
    pub degrade: ReglageDegrade,
    /// Le peintre à BRUIT : les paramètres de l'opération « bruit ».
    pub bruit: ReglageBruit,
    /// L'outil RELIEF : les paramètres d'« elever » et d'« aplanir ».
    pub relief: ReglageRelief,
    /// L'outil PENTE : les paramètres de « pente », et ses deux points.
    pub pente: ReglagePente,
    /// L'ASSISTANT DE DÉGRADÉ (`gamme.rs`) : la rangée et ses filtres. Elle
    /// survit aux changements d'outil, comme la symétrie.
    pub gamme: Gamme,
    /// La case choisie dans la rangée de l'assistant.
    pub case_de_gamme: Option<usize>,
    /// Les Options de l'outil doivent amener l'assistant à l'écran à la
    /// prochaine image — sous la fiche du peintre, il est presque toujours
    /// sous le pli.
    pub montrer_gamme: bool,
    /// Ce que le champ de bloc de la case choisie porte — validé en le
    /// QUITTANT (`valider_saisie_de_gamme`) : « oak st » est une recherche
    /// en cours, pas un bloc à épingler.
    pub saisie_de_gamme: String,
    /// La couleur de chaque bloc du pack (`poser_couleurs`).
    pub(crate) couleurs: Arc<Couleurs>,
    /// **L'icône de chaque bloc du pack** — la barre de blocs, le sélecteur
    /// et les champs de bloc la montrent ; la couleur du bloc tant qu'elle
    /// se dessine.
    pub vignettes: crate::vignettes::Vignettes,
    /// Le numéro de la table posée : le mémo compare des NUMÉROS, jamais des
    /// adresses — une table neuve peut réoccuper celle d'une table jetée.
    version_couleurs: u64,
    memo_gamme: std::cell::RefCell<MemoGamme>,
    /// La SYMÉTRIE : son nœud, ses miroirs, sa rotation. Elle survit aux
    /// changements d'outil — c'est tout son intérêt.
    pub symetrie: gestes::ReglageSymetrie,
    /// Le bruit compilé et son aperçu : la fiche les relit à chaque image.
    memo_bruit: std::cell::RefCell<MemoBruit>,
    /// Le trait en cours, s'il y en a un.
    pub trait_en_cours: Option<TraitEnCours>,
    /// Le LASSO en cours de tracé, en pixels physiques.
    pub lasso: Option<crate::lasso::Lasso>,
    /// Ses réglages.
    pub reglage_lasso: ReglageLasso,
    /// La polyligne en cours du mur ou de la dalle. En rectangle, elle ne
    /// porte que le PREMIER coin : le second finit le tracé.
    pub polyligne: Polyligne,
    /// Le VOLUME en main : le plan de sa face et son pousser-tirer. Ses
    /// points sont ceux de [`Etat::polyligne`], en coordonnées du plan.
    pub volume_en_main: crate::volume::Volume,
    /// Comment le mur, la dalle, le toit et le volume se tracent : par
    /// points, par deux coins, ou par une figure (`ModeDeTrace`).
    pub mode_de_trace: ModeDeTrace,
    /// Les côtés du polygone régulier, ramenés par `tf_ops::figure` entre
    /// `COTES_MIN` et `COTES_MAX`.
    pub cotes_du_polygone: u32,
    /// **La montée d'un cercle ou d'un arc de Suivre** — sa fiche la règle :
    /// un escalier en colimaçon autour d'une tour, une rampe qui tourne.
    pub montee_de_suivre: gestes::MonteeDeSuivre,
    /// L'angle de l'arc, en degrés, ramené par `tf_ops::figure` entre
    /// `ANGLE_MIN` et `ANGLE_MAX`.
    pub angle_de_l_arc: u32,
    /// Le document des murs et dalles typés, tel que le fil l'a PUBLIÉ.
    pub elements: crate::moteur::Elements,
    /// Le type de mur en main, et celui de dalle — un par outil, comme le
    /// sélecteur de type de Revit garde le sien.
    pub type_mur: TypeEnMain,
    pub type_dalle: TypeEnMain,
    /// Le type d'ouverture en main — une porte, une fenêtre, un passage.
    pub type_ouverture: TypeEnMain,
    /// Le type de toit en main.
    pub type_toit: TypeEnMain,
    /// L'élément CHOISI — sa fenêtre « Élément » : la
    /// palette « Propriétés » de Revit pour une instance.
    pub element_choisi: Option<ElementChoisi>,
    /// Demande de montrer la fiche de l'élément choisi : sa fenêtre passe
    /// devant, rouverte si on l'avait fermée — servie à la première image
    /// (`interface::demandes_de_fenetres`).
    pub montrer_element: bool,
    /// Vers où regardent les pans du PROCHAIN toit — `None` : le long côté
    /// de l'emprise porte le faîtage (`Orientation::naturelle`). Propre au
    /// toit posé, pas à son type, comme le sens d'une ouverture.
    pub pose_toit: Option<elements::Orientation>,
    /// Comment la PROCHAINE ouverture se pose : tournée de l'autre côté du
    /// mur, charnière de l'autre côté. Propre à chaque ouverture posée, pas à
    /// son type — deux portes du même type se font face.
    pub pose_ouverture: PoseOuverture,
    /// Ce que le PACK dit des blocs : lesquels se relient à leurs voisins
    /// (une vitre, une grille), lesquels sont des portes. Jamais deviné sur
    /// un nom : `minefield:*` en a des centaines que rien n'annonce.
    pub familles: Familles,
    /// Les niveaux nommés : des hauteurs du PLAN de référence qu'on retrouve
    /// d'un clic. Le plan reste la seule hauteur en service.
    pub niveaux: Niveaux,
    /// La barre de blocs. Sa case active porte le bloc en main.
    pub barre: Barre,
    /// La longueur tapée pendant un tracé.
    pub saisie: gestes::Saisie,
    /// L'historique, tel que le fil l'a publié.
    pub historique: crate::moteur::Historique,
    /// Fermer la fenêtre, demandé par le menu. La coque le lit après chaque
    /// image ; aucune touche ne le pose (voir `Reaction`).
    pub quitter: bool,
    /// La coque sait-elle ouvrir les boîtes de dialogue du système ? Sinon,
    /// pas de bouton « Parcourir… » — un bouton qui ne fait rien est pire
    /// qu'un bouton absent.
    pub dialogues_natifs: bool,
    /// Le dialogue demandé, que la coque prend (`take`) et ouvre.
    pub parcourir: Option<Parcourir>,
    /// Un dossier à montrer dans l'explorateur du système — celui de la
    /// bibliothèque —, que la coque prend (`take`) et ouvre.
    pub ouvrir_dossier: Option<std::path::PathBuf>,
    // ── les fenêtres et les vues ────────────────────────────────────────────
    /// **La disposition des fenêtres**, une par mode (`disposition.rs`) :
    /// l'interface la montre et egui_dock la modifie quand on glisse un
    /// onglet ; la coque la garde dans son fichier.
    pub disposition: crate::disposition::Disposition,
    /// **Les vues ouvertes** — la principale et celles qu'on a ajoutées, dans
    /// la fenêtre de l'application ou dans une fenêtre du système. Jamais
    /// vide, la principale toujours en tête.
    pub vues_ouvertes: Vec<VueOuverte>,
    /// **La vue ACTIVE** : celle dont la caméra est celle de l'état — `vue`,
    /// `orbite`, `en_plan`, `en_elevation`, `coupe_3d`. Les autres gardent
    /// leur REGARD à part ; passer de l'une à l'autre les échange
    /// (`activer_vue`). Tous les gestes de caméra, la visée et les outils ne
    /// connaissent donc qu'une vue, et n'ont rien à apprendre.
    pub vue_active: u32,
    /// Où chaque vue RANGÉE dans la fenêtre de l'application s'est dessinée à
    /// la dernière image, en points : `[x, y, largeur, hauteur]`. C'est là que
    /// la coque la rend, et ce qui dit quelle vue est sous la souris.
    pub cadres_des_vues: Vec<(u32, [f32; 4])>,
    /// Les vues à ouvrir dans une fenêtre du SYSTÈME — la coque les prend
    /// (`take`) et crée leur fenêtre.
    pub a_detacher: Vec<u32>,
    /// **Les favoris et les palettes nommées** (`palettes.rs`).
    pub palettes: crate::palettes::Palettes,
    /// Elles ont changé depuis leur fichier : la coque l'écrit.
    pub palettes_a_ecrire: bool,
    /// La palette dont on renomme le nom, et ce qu'on tape.
    pub renommage_palette: Option<(usize, String)>,
    /// Ce qu'on cherche dans le catalogue des blocs.
    pub recherche_catalogue: String,
    /// Le rayon du catalogue — tous, Minecraft, Minefield ou une catégorie du
    /// codex du site.
    pub rayon_catalogue: crate::nuancier::Rayon,
    /// **Ce que le pack dit des propriétés de chaque bloc** — ce que la
    /// fenêtre « Bloc actif » propose de régler.
    pub proprietes: Arc<crate::palettes::Proprietes>,
}

/// **Ce qu'une vue montre** — sa caméra, et rien d'autre : le vol, l'orbite,
/// le plan ou l'élévation, la coupe 3D. Le plan de référence n'y est pas :
/// il est PARTAGÉ par toutes les vues — un seul plan de travail, vu de
/// plusieurs endroits, comme dans SketchUp. Une vue enregistrée
/// (`vues::Cadrage`), elle, retient aussi le plan : elle ramène à un
/// endroit où l'on travaillait.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regard {
    pub vol: Vue,
    pub orbite: Option<Orbite>,
    pub plan: Option<VuePlan>,
    pub elevation: Option<VueElevation>,
    pub coupe_3d: bool,
}

/// **Une vue ouverte** : un numéro qui ne change pas, un nom, et le regard
/// qu'elle garde quand elle n'est pas l'active.
#[derive(Debug, Clone, PartialEq)]
pub struct VueOuverte {
    pub id: u32,
    pub nom: String,
    /// Son regard quand elle n'est pas l'active — l'active, c'est l'état qui
    /// le tient, et celui-ci est alors celui d'avant qu'elle le devienne.
    pub regard: Regard,
    /// Dans une fenêtre du SYSTÈME (un autre écran) plutôt que parmi les
    /// fenêtres de l'application.
    pub detachee: bool,
}

/// Combien de vues à la fois : chacune se rend à chaque image.
pub const VUES_MAX: usize = 8;

/// Les arêtes au-delà desquelles le contour d'une sélection en cases se
/// rabat sur sa boîte. Soixante mille segments, c'est 1,9 Mo de sommets par
/// image — au-delà, un contour ne se lit plus de toute façon.
pub const ARETES_SELECTION: usize = 60_000;

/// Le premier `DataVersion` dont le monde descend à −64 (21w37a, la
/// première capture de 1.18). Avant, le monde va de 0 à 255.
pub const DV_HAUTEUR_MODERNE: i32 = 2834;

/// Ce que la fiche de « Lisser en formes » dit de sa famille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FamilleDeLissage {
    /// Les règles du pack se dérivent encore : le moteur les attendra.
    EnCours,
    /// Aucun pack : le moteur refusera — les formes ne se lisent que là.
    SansPack,
    /// La matière ne convient pas, et la phrase du moteur dit pourquoi.
    Refusee(String),
    /// Ce qu'elle posera.
    Trouvee(tf_ops::lissage_formes::Famille),
}

impl FamilleDeLissage {
    /// L'opération PARTIRAIT-elle ? Non si le moteur la refuserait : le refus
    /// se dit avant le clic.
    pub fn laisse_partir(&self) -> bool {
        matches!(
            self,
            FamilleDeLissage::EnCours | FamilleDeLissage::Trouvee(_)
        )
    }
}

/// **Un bloc à état, tapé SANS état dans un masque d'état exact.** Le jeu
/// écrit toujours `grass_block[snowy=false]` et les quatre propriétés d'un
/// escalier : « Remplacer grass_block » réussirait sans rien changer — ou
/// sans changer que les blocs que titiforge a posés nus, ce qui est pire
/// parce que ça a l'air de marcher. La fiche le dit, et propose l'opération
/// qui vise le NOM (`catalogue::MASQUES_EXACTS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConseilDEtat {
    /// Le paramètre fautif.
    pub param: &'static str,
    /// Le nom tapé, sous sa clé (`minecraft:grass_block`).
    pub nom: String,
    /// Combien d'états de ce nom la scène a rencontrés.
    pub etats: usize,
    /// Le monde porte AUSSI le nom nu : le masque visera ceux-là, et
    /// seulement eux.
    pub nu_aussi: bool,
    /// L'opération qui les vise tous.
    pub par_nom: &'static str,
}

impl ConseilDEtat {
    /// L'opération proposée, sous le nom que l'écran lui donne.
    pub fn label(&self) -> &'static str {
        catalogue::descripteur(self.par_nom).map_or(self.par_nom, |d| d.label)
    }

    pub fn texte(&self) -> String {
        let court = self.nom.strip_prefix("minecraft:").unwrap_or(&self.nom);
        let constat = if self.nu_aussi {
            format!(
                "« {court} » est aussi dans ce monde AVEC un état — {} variante(s) vue(s) : \
                 ce champ vise l'état exact sans propriété, et les laissera",
                self.etats
            )
        } else {
            format!(
                "« {court} » n'est dans ce monde qu'avec un état — {} variante(s) vue(s) : \
                 ce champ vise un état EXACT et n'en trouvera aucun",
                self.etats
            )
        };
        format!(
            "{constat}. « {} » les vise toutes, et garde l'état quand le bloc \
             d'arrivée le connaît.",
            self.label()
        )
    }
}

/// Ce qu'une touche a produit, pour la coque.
///
/// **Aucune touche ne QUITTE.** Échap sans rien à abandonner fermait la
/// fenêtre : deux Échap de trop pour lâcher un geste, et l'application
/// disparaissait sous les doigts. Quitter passe par le menu Fichier, la croix
/// ou Alt+F4 — des gestes qu'on ne fait pas par réflexe. Et pas Ctrl+Q : sur un
/// AZERTY, Q est la touche de vol à GAUCHE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// Rien : la touche n'est pas un raccourci — elle peut servir au vol.
    Rien,
    /// La touche a été prise.
    Prise,
}

/// La face que `viser` rend, dite dans le vocabulaire de la sélection.
///
/// **Par le SENS, jamais par le rang.** Les deux tables vivent dans des crates
/// qui ne peuvent pas se voir (`tf-mesh` pour le mailleur, `tf-world` pour
/// l'éditeur) et ce dépôt a déjà payé QUATRE fois le piège des tables qui
/// divergent. Un `FACES.iter().position(...)` marcherait aujourd'hui et
/// deviendrait faux le jour où l'une des deux listes est réordonnée — sans
/// erreur, en tirant la paroi OPPOSÉE à celle qu'on a visée. L'axe et le signe
/// sont ce que les deux veulent dire ; le rang n'est qu'une coïncidence
/// d'écriture.
pub fn direction(f: tf_mesh::forme::Face) -> tf_world::selection::Direction {
    tf_world::selection::Direction::depuis(f.axe(), f.positif())
}

// ── les types de murs et de dalles ──────────────────────────────────────────

/// **Le type en main d'un outil de tracé** — ce que la fiche montre et
/// modifie, à la manière du sélecteur de type de Revit.
///
/// `id` désigne un type du DOCUMENT ; `None` : pas encore dedans — un modèle
/// qu'aucun tracé n'a posé, ou un type tout juste demandé. Le premier tracé
/// le crée, et la publication qui suit lui donne son numéro
/// ([`Etat::suivre_elements`], par la règle même du moteur :
/// `Document::type_identique`).
///
/// `nom` et `gabarit` sont les CHAMPS. Quand ils diffèrent du type du
/// document, des modifications ATTENDENT : on les applique d'un bouton (et
/// tous les murs du type suivent), on les jette d'un autre. Jamais à chaque
/// frappe — une modification redessine des murs et laisse une entrée de
/// journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeEnMain {
    pub id: Option<u64>,
    pub nom: String,
    pub gabarit: Gabarit,
    /// Le type du document tel qu'on l'a vu en dernier. C'est ce qui sépare
    /// « le document a changé sous nous » — un Ctrl+Z, une mise à jour qui
    /// arrive : les champs le suivent — de « l'utilisateur a modifié les
    /// champs » : ils restent.
    vu: Option<(String, Gabarit)>,
    /// Le bloc du cadre ou de la bordure quand on le décoche : le recocher le
    /// rend, au lieu d'un bloc par défaut.
    cadre_memo: String,
}

/// Où en est le type en main, comparé au document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtatDuType {
    /// Pas dans le document : le premier tracé le créera.
    Neuf,
    /// Les champs sont ceux du document.
    AJour,
    /// Seul le nom diffère : l'appliquer ne redessine rien.
    Renomme,
    /// Le gabarit diffère : l'appliquer redessine ses `elements` éléments.
    Modifie { elements: usize },
    /// Un champ ne se lit pas — ce qu'il faut en dire.
    Invalide(String),
}

/// Le bloc qu'un cadre recoché prend quand on n'en a jamais tapé : les
/// rondins d'un colombage.
const CADRE_PAR_DEFAUT: &str = "minecraft:oak_log";

impl TypeEnMain {
    /// Le `i`-ième modèle de la catégorie — le premier si `i` déborde.
    pub fn modele(c: Categorie, i: usize) -> TypeEnMain {
        let mut m = elements::modeles(c);
        let (nom, gabarit) = if i < m.len() {
            m.swap_remove(i)
        } else {
            m.swap_remove(0)
        };
        TypeEnMain::avec(None, nom.to_string(), gabarit)
    }

    /// Un type du document, champs à jour.
    pub fn du_document(t: &TypeElement) -> TypeEnMain {
        let mut m = TypeEnMain::avec(Some(t.id), t.nom.clone(), t.gabarit.clone());
        m.vu = Some((t.nom.clone(), t.gabarit.clone()));
        m
    }

    fn avec(id: Option<u64>, nom: String, gabarit: Gabarit) -> TypeEnMain {
        let cadre_memo = match &gabarit {
            Gabarit::Mur(g) => g.cadre.clone(),
            Gabarit::Dalle(g) => g.bordure.clone(),
            Gabarit::Ouverture(g) => g
                .remplissage
                .clone()
                .or_else(|| Some(PORTE_PAR_DEFAUT.into())),
            Gabarit::Toit(g) => g.pignons.clone().or_else(|| Some(PIGNON_PAR_DEFAUT.into())),
        }
        .unwrap_or_else(|| CADRE_PAR_DEFAUT.into());
        TypeEnMain {
            id,
            nom,
            gabarit,
            vu: None,
            cadre_memo,
        }
    }

    pub fn categorie(&self) -> Categorie {
        self.gabarit.categorie()
    }

    /// Sans numéro, le type cherche son IDENTIQUE dans le document — même
    /// nom, même gabarit : la règle même du moteur (`type_identique`), donc
    /// celle par laquelle un premier tracé crée ou reprend son type. Un
    /// gabarit égal est de la même catégorie : il n'y a rien d'autre à
    /// vérifier.
    fn retrouver(&mut self, doc: &elements::Document) {
        if self.id.is_some() {
            return;
        }
        let Ok(g) = self.gabarit.normaliser() else {
            return;
        };
        if let Some(d) = doc.type_identique(&self.nom, &g) {
            self.id = Some(d.id);
        }
    }

    /// Le monde change : les numéros de l'ancien document ne désignent plus
    /// rien. Les champs restent.
    fn oublier_le_document(&mut self) {
        self.id = None;
        self.vu = None;
    }

    /// Les champs disent-ils ce type-là ? Comparés sous forme CANONIQUE :
    /// « oak_planks » tapé vaut le « minecraft:oak_planks » du document. Un
    /// nom vide garde le nom — c'est la règle de la mise à jour.
    fn dit(&self, nom: &str, gabarit: &Gabarit) -> bool {
        let n = self.nom.trim();
        (n.is_empty() || n == nom) && self.gabarit.normaliser().as_ref() == Ok(gabarit)
    }

    /// **Le cadre — ou la bordure — coché ou non.** Décoché, son bloc est
    /// gardé de côté ; recoché, il revient. Pour une ouverture, c'est son
    /// BLOC : décochée, elle devient un passage. Pour un toit, ses PIGNONS.
    pub fn basculer_cadre(&mut self, avec: bool) {
        let cadre = match &mut self.gabarit {
            Gabarit::Mur(g) => &mut g.cadre,
            Gabarit::Dalle(g) => &mut g.bordure,
            Gabarit::Ouverture(g) => &mut g.remplissage,
            Gabarit::Toit(g) => &mut g.pignons,
        };
        match (avec, cadre.take()) {
            (true, Some(b)) => *cadre = Some(b),
            (true, None) => *cadre = Some(self.cadre_memo.clone()),
            (false, Some(b)) => self.cadre_memo = b,
            (false, None) => {}
        }
    }

    /// La hauteur qu'un mur de ce type montera — celle des CHAMPS, celle que
    /// la vue montre pendant qu'on trace.
    pub fn hauteur(&self) -> Option<u32> {
        match &self.gabarit {
            Gabarit::Mur(g) => Some(g.hauteur),
            Gabarit::Dalle(_) | Gabarit::Ouverture(_) | Gabarit::Toit(_) => None,
        }
    }
}

/// Le bloc qu'une ouverture rebouchée prend quand on n'en a jamais tapé.
const PORTE_PAR_DEFAUT: &str = "minecraft:oak_door";

/// « du mur n° 2 », « de la dalle n° 4 », « de l'ouverture n° 6 » : `de`
/// devant ce que `nommer_element` rend, contracté comme le français le veut.
fn de_l_element(nom: &str) -> String {
    match nom.strip_prefix("le ") {
        Some(reste) => format!("du {reste}"),
        None => format!("de {nom}"),
    }
}

/// **La hauteur qu'un élément de la catégorie `c` prend sur un plan à `y`**
/// — une frontière de cases : le mur commence SUR le plan, le toit y pose
/// ses premières marches (sur le haut des murs, son débord descend en
/// dessous), la dalle pend juste dessous — on y marche à la hauteur du
/// niveau. Une seule règle, pour le tracé et pour « Sur le niveau » de la
/// fiche d'un élément. `None` pour une ouverture : son mur la porte.
pub fn hauteur_sur_le_plan(c: Categorie, y: i32) -> Option<i32> {
    match c {
        Categorie::Mur | Categorie::Toit => Some(y),
        Categorie::Dalle => Some(y.saturating_sub(1)),
        Categorie::Ouverture => None,
    }
}

/// **L'élément CHOISI** — la palette « Propriétés » de Revit pour UNE
/// instance : son type, dans sa catégorie, et son implantation. Les champs
/// ne partent qu'à « Appliquer » ; ils suivent le document quand il change
/// sous eux, sauf si des modifications attendaient — la règle du type en
/// main.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementChoisi {
    /// Les CHAMPS : le type et l'implantation qu'« Appliquer » enverra.
    pub type_id: u64,
    pub implantation: Implantation,
    /// L'élément tel que le document le portait en dernier : son numéro, sa
    /// dimension, et ce que les champs comparent.
    vu: elements::Element,
}

/// Où en est l'élément choisi, comparé au document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtatDeLElement {
    /// Les champs sont ceux du document.
    AJour,
    /// Un champ diffère, et le moteur l'accepterait : « Appliquer » l'envoie.
    Modifie,
    /// Un champ diffère, et le moteur le REFUSERAIT — ce qu'il faut en dire.
    /// Rien ne part.
    Refus(String),
}

impl ElementChoisi {
    /// Un élément du document, champs à jour.
    pub fn du_document(e: &elements::Element) -> ElementChoisi {
        ElementChoisi {
            type_id: e.type_id,
            implantation: e.implantation.clone(),
            vu: e.clone(),
        }
    }

    pub fn id(&self) -> u64 {
        self.vu.id
    }

    /// L'élément tel que le document le porte.
    pub fn vu(&self) -> &elements::Element {
        &self.vu
    }

    pub fn categorie(&self) -> Categorie {
        self.vu.implantation.categorie()
    }

    /// Des modifications attendent-elles ?
    pub fn modifie(&self) -> bool {
        self.type_id != self.vu.type_id || self.implantation != self.vu.implantation
    }

    /// L'élément tel que les CHAMPS le disent : son numéro, sa dimension et
    /// ses bornes de monde restent celles du document.
    pub fn candidat(&self) -> elements::Element {
        elements::Element {
            type_id: self.type_id,
            implantation: self.implantation.clone(),
            ..self.vu.clone()
        }
    }

    /// Les champs reprennent les valeurs du document.
    pub fn retablir(&mut self) {
        self.type_id = self.vu.type_id;
        self.implantation = self.vu.implantation.clone();
    }

    /// De combien les champs DÉPLACENT le tracé, en (x, z), depuis le
    /// document. `None` pour une ouverture : son mur la porte.
    pub fn decalage(&self) -> Option<[i32; 2]> {
        let (a, b) = (
            self.vu.implantation.points().first()?,
            self.implantation.points().first()?,
        );
        let d = |k: usize| (b[k] as i64 - a[k] as i64).clamp(i32::MIN as i64, i32::MAX as i64);
        Some([d(0) as i32, d(1) as i32])
    }

    /// **Déplace tout le tracé de `d`**, compté depuis le document — pas
    /// depuis les champs : deux réglages successifs ne s'additionnent pas.
    /// Un point qui sortirait des coordonnées refuse le tout : un tracé
    /// déplacé à moitié ne serait plus le même tracé. Une ouverture ne se
    /// déplace pas : son mur la porte. Le refus rend ce qu'il faut en dire —
    /// la fiche l'affiche, la capture le rend tel quel.
    pub fn decaler(&mut self, d: [i32; 2]) -> Result<(), String> {
        let c = self.categorie();
        let p = match &mut self.implantation {
            Implantation::Mur { points, .. }
            | Implantation::Dalle { points, .. }
            | Implantation::Toit { points, .. } => points,
            Implantation::Ouverture { .. } => {
                return Err(
                    "une ouverture ne se déplace pas : son mur la porte — sa case la \
                            fait glisser le long du pan"
                        .into(),
                )
            }
        };
        let decales: Option<Vec<[i32; 2]>> = self
            .vu
            .implantation
            .points()
            .iter()
            .map(|q| Some([q[0].checked_add(d[0])?, q[1].checked_add(d[1])?]))
            .collect();
        *p = decales.ok_or_else(|| {
            format!(
                "{} ne va pas si loin : le tracé sortirait des coordonnées du monde",
                crate::moteur::designation(c)
            )
        })?;
        Ok(())
    }

    /// La hauteur des champs : la BASE d'un mur ou d'un toit, le DESSUS d'une
    /// dalle. `None` pour une ouverture : son mur la porte.
    pub fn hauteur(&self) -> Option<i32> {
        match &self.implantation {
            Implantation::Mur { base, .. } | Implantation::Toit { base, .. } => Some(*base),
            Implantation::Dalle { haut, .. } => Some(*haut),
            Implantation::Ouverture { .. } => None,
        }
    }

    pub fn regler_hauteur(&mut self, y: i32) {
        match &mut self.implantation {
            Implantation::Mur { base, .. } | Implantation::Toit { base, .. } => *base = y,
            Implantation::Dalle { haut, .. } => *haut = y,
            Implantation::Ouverture { .. } => {}
        }
    }

    /// Le document a changé : l'élément y est encore, peut-être autre. Des
    /// champs qui attendaient restent tels quels — même rejoints par le
    /// document, ils sont déjà ce qu'il porte.
    fn suivre(&mut self, e: &elements::Element) {
        if !self.modifie() {
            self.type_id = e.type_id;
            self.implantation = e.implantation.clone();
        }
        self.vu = e.clone();
    }
}

/// Le bloc des pignons recochés quand on n'en a jamais tapé.
const PIGNON_PAR_DEFAUT: &str = "minecraft:oak_planks";

/// **Comment la prochaine ouverture se pose** — ce que le clic droit et la
/// fiche règlent, et que l'ouverture posée garde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PoseOuverture {
    /// Tournée vers l'autre côté du mur.
    pub retourne: bool,
    /// Charnière de l'autre côté.
    pub miroir: bool,
}

/// **Ce que le pack dit des blocs**, relevé une fois à l'ouverture du pack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Familles {
    /// Les blocs qui se RELIENT à leurs voisins : leur état porte `north`,
    /// `south`, `east` et `west`, et chacune connaît la valeur `true` — une
    /// vitre, une grille, une clôture. Un mur de pierre se relie aussi, mais
    /// en `low` / `tall` : écrire `true` lui donnerait un état qui n'existe
    /// pas, donc il n'en est pas.
    pub relies: std::collections::BTreeSet<String>,
    /// Les PORTES : leur état porte `half` et `hinge`.
    pub portes: std::collections::BTreeSet<String>,
    /// Les ESCALIERS d'un toit : leur état porte `facing`, `half`, et un
    /// `shape` qui connaît les CINQ formes du jeu. Un escalier Minefield qui
    /// n'en déclare qu'une partie (`outer` seul) recevrait un état qui
    /// n'existe pas : il n'en est pas.
    pub escaliers: std::collections::BTreeSet<String>,
}

/// Les formes qu'un escalier de toit doit connaître.
const FORMES_D_ESCALIER: [&str; 5] = [
    "straight",
    "inner_left",
    "inner_right",
    "outer_left",
    "outer_right",
];

/// Les connexions d'un bloc qui se relie.
const CONNEXIONS: [&str; 4] = ["north", "south", "east", "west"];

impl Familles {
    /// **Les familles d'un pack**, depuis ce que chaque blockstate déclare.
    pub fn depuis<'a, I>(blocs: I) -> Familles
    where
        I: IntoIterator<
            Item = (
                &'a str,
                std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
            ),
        >,
    {
        let mut f = Familles::default();
        for (nom, v) in blocs {
            if CONNEXIONS
                .iter()
                .all(|c| v.get(*c).is_some_and(|vals| vals.contains("true")))
            {
                f.relies.insert(nom.to_string());
            }
            if v.contains_key("half") && v.contains_key("hinge") {
                f.portes.insert(nom.to_string());
            }
            if v.contains_key("facing")
                && v.contains_key("half")
                && v.get("shape")
                    .is_some_and(|s| FORMES_D_ESCALIER.iter().all(|f| s.contains(*f)))
            {
                f.escaliers.insert(nom.to_string());
            }
        }
        f
    }

    /// `None` : le pack n'a rien dit des connexions (aucun pack, ou aucun
    /// bloc qui se relie dedans).
    pub fn peut_se_relier(&self, cle: &str) -> Option<bool> {
        (!self.relies.is_empty()).then(|| self.se_relie(cle))
    }

    /// Le nom d'un bloc TAPÉ, sans ses propriétés, sous la forme du pack :
    /// « Glass_Pane » est `minecraft:glass_pane`. La règle est celle du moteur
    /// (`cle_de_bloc`) — une seconde règle ici dirait « ne se relie pas » d'une
    /// vitre que le moteur, lui, écrirait.
    fn nom(cle: &str) -> String {
        let c = tf_ops::catalogue::cle_de_bloc(cle).unwrap_or_else(|_| cle.to_string());
        c.split('|').next().unwrap_or(&c).to_string()
    }

    pub fn se_relie(&self, cle: &str) -> bool {
        self.relies.contains(&Familles::nom(cle))
    }

    /// `None` : le pack n'a rien dit (aucun pack, ou aucune porte dedans) —
    /// on ne sait pas, et on ne prétend pas savoir.
    pub fn est_une_porte(&self, cle: &str) -> Option<bool> {
        (!self.portes.is_empty()).then(|| self.portes.contains(&Familles::nom(cle)))
    }

    /// `None` : le pack n'a rien dit (aucun pack, ou aucun escalier dedans).
    pub fn est_un_escalier(&self, cle: &str) -> Option<bool> {
        (!self.escaliers.is_empty()).then(|| self.escaliers.contains(&Familles::nom(cle)))
    }
}

/// **Le tracé de Suivre de ces points**, qui MONTE quand le plan n'avait pas
/// la même hauteur à chaque clic : les hauteurs comptées depuis le premier
/// point, où le profil est posé. Plat si elles sont égales, ou si les points
/// n'ont pas tous la leur.
fn trace_par_points(points: Vec<[i32; 2]>, hauteurs: Option<Vec<i32>>, fermee: bool) -> Directrice {
    let base = Directrice::Polyligne { points, fermee };
    match hauteurs {
        Some(h) if h.iter().any(|&y| y != h[0]) => Directrice::Montante {
            base: Box::new(base),
            montee: Montee::Points(h.iter().map(|&y| y - h[0]).collect()),
        },
        _ => base,
    }
}

impl Etat {
    /// L'état d'ouverture, cadré sur ce qu'on vient de charger.
    pub fn cadre(min: [f32; 3], max: [f32; 3], aspect: f32) -> Etat {
        let vue = Vue::cadrer(min, max, aspect);
        Etat {
            mode: Mode::Edition,
            vue,
            en_plan: None,
            en_elevation: None,
            quart_de_tour: 0.0,
            orbite: None,
            coupe_3d: false,
            vues: crate::vues::Vues::principale(crate::vues::Cadrage {
                vol: vue,
                orbite: None,
                plan: None,
                elevation: None,
                reference: PlanDeReference::default(),
                coupe_3d: false,
            }),
            renommage_vue: None,
            vues_a_ecrire: false,
            selection: Selection::nouvelle(),
            quadrillage: Quadrillage::default(),
            tolerance: TOLERANCE,
            volume: tf_ops::Volume::Aucun,
            creux: None,
            compter: true,
            seed: 0,
            vise: SousLeCurseur::default(),
            atelier: Atelier::default(),
            outil: Outil::default(),
            main_au_monde: false,
            dernier_outil_dessin: Outil::default(),
            dernier_outil_monde: None,
            tirage: None,
            bloc_tirage: "minecraft:stone".into(),
            demande: None,
            occupe: false,
            editable: false,
            jeu_ferme: false,
            message: String::new(),
            accueil: crate::accueil::Accueil::default(),
            nuancier: crate::nuancier::Nuancier::default(),
            regles: crate::regles::Regles::absentes(),
            bloc_vise: None,
            pipette_armee: false,
            plan: PlanDeReference::default(),
            monde_vide: false,
            nom_du_monde: None,
            habit: crate::habit::Theme::default(),
            vignettes: crate::vignettes::Vignettes::default(),
            composants: crate::moteur::Composants::default(),
            composant_choisi: None,
            nom_composant: String::new(),
            orientation: None,
            presse: crate::moteur::PressePapiers::default(),
            echanges: Echanges::default(),
            plans: Plans::default(),
            outil_selection: OutilSelection::default(),
            cases: None,
            contour_cases: None,
            reglage_baguette: tf_ops::Reglage::default(),
            reglage_extrusion: ReglageExtrusion::default(),
            face_survolee: None,
            extrusion: None,
            metre: None,
            repere_metre: None,
            lignes_de_niveau: Vec::new(),
            notes: crate::notes::Notes::default(),
            notes_a_ecrire: false,
            texte_de_note: String::new(),
            note_choisie: None,
            saisie_de_note: String::new(),
            montrer_notes: true,
            reperes_de_notes: Vec::new(),
            recherche_du_projet: String::new(),
            montrer_projet: false,
            nomenclature: NomenclatureEnCours::default(),
            aspect_de_l_image: 16.0 / 9.0,
            reglage_forme: gestes::ReglageForme::default(),
            reglage_remplissage: gestes::ReglageRemplissage::default(),
            fuite: None,
            reglage_tampon: crate::tampon::ReglageTampon::default(),
            plans_lus: std::collections::HashMap::new(),
            recherche_du_tampon: String::new(),
            reglage_texte: crate::texte::ReglageTexte::default(),
            memo_texte: Default::default(),
            reglage_chemin: crate::chemin::ReglageChemin::default(),
            noeuds_chemin: Vec::new(),
            dernier_chemin: Vec::new(),
            memo_chemin: Default::default(),
            memo_courbe: Default::default(),
            memo_bande: Default::default(),
            pinceau: Pinceau::default(),
            sculpture_en_formes: false,
            peinture_en_formes: false,
            forme_en_formes: false,
            chemin_en_formes: false,
            pose_formes: catalogue::descripteur("poser-formes")
                .map(|d| d.defauts())
                .unwrap_or_default(),
            lissage_formes: catalogue::descripteur(Sculpture::LisserFormes.op())
                .map(|d| d.defauts())
                .unwrap_or_default(),
            lissage: catalogue::descripteur(Sculpture::Lisser.op())
                .expect("le lissage est au catalogue")
                .defauts(),
            degrade: ReglageDegrade::default(),
            bruit: ReglageBruit::default(),
            relief: ReglageRelief::default(),
            pente: ReglagePente::default(),
            // Les deux bouts du dégradé de départ, et ce qu'il y a entre.
            gamme: Gamme::repartie(
                &[
                    BLOCS_DU_DEGRADE[0],
                    BLOCS_DU_DEGRADE[BLOCS_DU_DEGRADE.len() - 1],
                ]
                .map(String::from),
                gamme::CASES_PAR_DEFAUT,
                Filtres::default(),
            ),
            case_de_gamme: None,
            saisie_de_gamme: String::new(),
            montrer_gamme: false,
            couleurs: Arc::default(),
            version_couleurs: 0,
            memo_gamme: Default::default(),
            symetrie: gestes::ReglageSymetrie::default(),
            memo_bruit: Default::default(),
            trait_en_cours: None,
            lasso: None,
            reglage_lasso: ReglageLasso::default(),
            polyligne: Polyligne::default(),
            volume_en_main: Default::default(),
            mode_de_trace: ModeDeTrace::default(),
            cotes_du_polygone: gestes::COTES_PAR_DEFAUT,
            montee_de_suivre: gestes::MonteeDeSuivre::default(),
            angle_de_l_arc: gestes::ANGLE_PAR_DEFAUT,
            elements: crate::moteur::Elements::default(),
            type_mur: TypeEnMain::modele(Categorie::Mur, 0),
            type_dalle: TypeEnMain::modele(Categorie::Dalle, 0),
            type_ouverture: TypeEnMain::modele(Categorie::Ouverture, 0),
            type_toit: TypeEnMain::modele(Categorie::Toit, 0),
            element_choisi: None,
            montrer_element: false,
            pose_toit: None,
            pose_ouverture: PoseOuverture::default(),
            familles: Familles::default(),
            niveaux: Niveaux::default(),
            barre: Barre::default(),
            saisie: gestes::Saisie::default(),
            historique: crate::moteur::Historique::default(),
            quitter: false,
            dialogues_natifs: false,
            parcourir: None,
            ouvrir_dossier: None,
            disposition: crate::disposition::Disposition::par_defaut(),
            vues_ouvertes: vec![VueOuverte {
                id: crate::disposition::VUE_PRINCIPALE,
                nom: crate::disposition::Fenetre::Vue(crate::disposition::VUE_PRINCIPALE)
                    .nom()
                    .into(),
                regard: Regard {
                    vol: vue,
                    orbite: None,
                    plan: None,
                    elevation: None,
                    coupe_3d: false,
                },
                detachee: false,
            }],
            vue_active: crate::disposition::VUE_PRINCIPALE,
            cadres_des_vues: Vec::new(),
            a_detacher: Vec::new(),
            palettes: crate::palettes::Palettes::default(),
            palettes_a_ecrire: false,
            renommage_palette: None,
            recherche_catalogue: String::new(),
            rayon_catalogue: crate::nuancier::Rayon::Tout,
            proprietes: Arc::default(),
        }
    }

    /// **Un autre monde vient de s'ouvrir** : la caméra se recadre sur lui, et
    /// tout ce qui désignait des cases de l'ancien s'efface — sélection,
    /// tirage, visée. Le reste reste : le mode, l'outil, l'opération et
    /// ses paramètres sont des choix de l'utilisateur, pas des propriétés du
    /// monde.
    ///
    /// « Minecraft est fermé » se redemande : c'était vrai d'une AUTRE save.
    pub fn recadrer(&mut self, min: [f32; 3], max: [f32; 3], aspect: f32) {
        self.cadrer(min, max, aspect);
        // Le plan et l'élévation regardaient les coordonnées de l'ANCIEN
        // monde.
        self.en_plan = None;
        self.en_elevation = None;
        // Les autres vues ouvertes aussi : elles repartent de ce que la vue
        // active montre du nouveau.
        let r = self.regard();
        for v in &mut self.vues_ouvertes {
            v.regard = r;
        }
        // Ses vues aussi : celles du nouveau arrivent de SA séance
        // (`reprendre_vues`), ou c'est la principale seule.
        self.vues = crate::vues::Vues::principale(self.cadrage());
        self.renommage_vue = None;
        self.vues_a_ecrire = false;
        // Ses notes aussi : celles du nouveau arrivent de leur fichier
        // (`reprendre_notes`).
        self.notes = crate::notes::Notes::default();
        self.notes_a_ecrire = false;
        self.note_choisie = None;
        self.saisie_de_note.clear();
        self.reperes_de_notes.clear();
        // Sa nomenclature aussi. Une réponse encore en vol pour l'ancien
        // monde ne trouve plus de demande ; le NUMÉRO, lui, se garde : une
        // demande neuve en prendra un qu'aucune demande de l'ancien monde n'a
        // porté — reparti de zéro, il retomberait sur celui qui est en vol.
        self.nomenclature = NomenclatureEnCours {
            numero: self.nomenclature.numero,
            ..NomenclatureEnCours::default()
        };
        self.selection = Selection::nouvelle();
        self.tirage = None;
        self.extrusion = None;
        self.face_survolee = None;
        self.metre = None;
        self.vise = SousLeCurseur::default();
        self.bloc_vise = None;
        self.demande = None;
        self.jeu_ferme = false;
        self.message.clear();
        // Les identifiants de composants sont ceux d'un DOCUMENT : ceux de
        // l'ancien monde désigneraient, dans le nouveau, autre chose ou rien.
        self.composants = crate::moteur::Composants::default();
        self.composant_choisi = None;
        // Même chose pour les types : le type en main garde ses champs — un
        // choix de l'utilisateur — mais plus de numéro. Le premier tracé le
        // crée dans le nouveau monde, ou y retrouve son identique.
        self.elements = crate::moteur::Elements::default();
        for c in Categorie::TOUTES {
            self.type_en_main_mut(c).oublier_le_document();
        }
        // L'élément choisi désignerait, dans le nouveau monde, autre chose
        // ou rien.
        self.element_choisi = None;
        self.montrer_element = false;
        // Le presse-papiers vivait dans le moteur de l'ANCIEN monde : ses
        // états sont ceux de son interner, et il est parti avec lui.
        self.presse = crate::moteur::PressePapiers::default();
        // Le plan et le vide étaient ceux de l'ancien monde : c'est
        // `regler_pour_le_monde` qui dit ceux du nouveau. Un plan resté
        // allumé d'un monde vide viserait le ciel d'un monde de terrain.
        self.plan = PlanDeReference::default();
        self.monde_vide = false;
        // Des cases et des tracés de l'ancien monde désigneraient, dans le
        // nouveau, des blocs qu'on n'a jamais regardés.
        self.cases = None;
        self.contour_cases = None;
        self.trait_en_cours = None;
        self.polyligne = Polyligne::default();
        self.noeuds_chemin.clear();
        self.dernier_chemin.clear();
        self.saisie = gestes::Saisie::default();
        self.historique = crate::moteur::Historique::default();
    }

    /// **Un monde vient de s'ouvrir** : les dossiers d'échange par défaut
    /// sont ceux de SON installation et de lui-même, et le nom proposé est le
    /// sien.
    pub fn situer_echanges(
        &mut self,
        installation: Option<std::path::PathBuf>,
        monde: Option<std::path::PathBuf>,
        version_monde: Option<i32>,
        nom: Option<&str>,
    ) {
        // Le nom que le JEU donne au monde, sinon celui de son dossier — un
        // « Nouveau monde (3) » se reconnaît mieux que son dossier.
        self.nom_du_monde = nom.map(str::to_string).or_else(|| {
            monde
                .as_deref()
                .and_then(|m| m.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        });
        let e = &mut self.echanges;
        e.installation = installation;
        e.monde = monde;
        e.version_monde = version_monde;
        if let Some(n) = nom {
            e.nom = nom_de_fichier(n);
        }
        self.choisir_format(self.echanges.format);
        self.chercher_fichiers();
    }

    /// Change le format de l'export — et le dossier, qui en dépend.
    pub fn choisir_format(&mut self, f: tf_formats::Format) {
        let e = &mut self.echanges;
        e.format = f;
        e.dossier = dossier_par_defaut(f, e.installation.as_deref(), e.monde.as_deref())
            .map(|d| d.display().to_string())
            .unwrap_or_default();
    }

    /// Relit les fichiers d'échange des dossiers par défaut — et du dossier
    /// d'export tapé, sinon ce qu'on vient d'y exporter n'apparaîtrait pas
    /// dans la liste d'à côté.
    pub fn chercher_fichiers(&mut self) {
        let e = &self.echanges;
        let tape = Some(e.dossier.trim())
            .filter(|d| !d.is_empty())
            .map(std::path::PathBuf::from);
        let mut dossiers = Vec::new();
        for d in tf_formats::Format::TOUS
            .iter()
            .filter_map(|&f| dossier_par_defaut(f, e.installation.as_deref(), e.monde.as_deref()))
            .chain(tape)
        {
            if !dossiers.contains(&d) {
                dossiers.push(d);
            }
        }
        self.echanges.trouves = fichiers_d_echange(&dossiers);
    }

    /// Le fichier où l'export ira — avant qu'un nom pris ne le numérote.
    pub fn chemin_d_export(&self) -> Option<std::path::PathBuf> {
        let e = &self.echanges;
        let dossier = e.dossier.trim();
        if dossier.is_empty() {
            return None;
        }
        Some(std::path::Path::new(dossier).join(format!(
            "{}.{}",
            nom_de_fichier(&e.nom),
            e.format.extension()
        )))
    }

    /// **Exporte la sélection.** `date_ms` est passée, pas lue : l'état ne
    /// touche pas à l'horloge, et un test compare ce qu'il construit.
    pub fn demande_exporter(&self, date_ms: i64) -> Option<crate::moteur::Commande> {
        let sel = self.selection.boite()?;
        let chemin = self.chemin_d_export()?;
        let e = &self.echanges;
        Some(crate::moteur::Commande::Exporter {
            sel,
            forme: self.forme_de_la_selection(&sel, true),
            format: e.format,
            chemin,
            meta: tf_formats::Meta {
                data_version: e.version_monde.unwrap_or(DV_PAR_DEFAUT),
                nom: e.nom.trim().to_string(),
                auteur: "titiforge".into(),
                description: String::new(),
                date_ms,
            },
        })
    }

    /// Importe un fichier dans le presse-papiers.
    /// **« Parcourir… » sur l'accueil** : partir des saves de la première
    /// installation qui en a — c'est là que sont les mondes qu'on cherche.
    pub fn parcourir_monde(&mut self) {
        let depuis = self
            .accueil
            .installations
            .iter()
            .find(|i| !i.saves.is_empty())
            .map(|i| i.racine.join("saves"));
        self.parcourir = Some(Parcourir::Monde { depuis });
    }

    /// **« Parcourir… » pour importer** : partir du dossier d'échange proposé
    /// — là où l'outil qui écrit ce format range ses fichiers.
    pub fn parcourir_import(&mut self) {
        self.parcourir = Some(Parcourir::Importer {
            depuis: self.dossier_d_echange(),
        });
    }

    /// **« Parcourir… » pour le dossier d'export**, depuis celui qui est
    /// proposé.
    pub fn parcourir_export(&mut self) {
        self.parcourir = Some(Parcourir::DossierDExport {
            depuis: self.dossier_d_echange(),
        });
    }

    fn dossier_d_echange(&self) -> Option<std::path::PathBuf> {
        let d = self.echanges.dossier.trim();
        (!d.is_empty()).then(|| std::path::PathBuf::from(d))
    }

    /// **Le chemin que le dialogue a rendu**, envoyé là où un chemin TAPÉ
    /// irait : l'accueil le vérifie comme un chemin collé, un import part
    /// comme un import tapé, un dossier d'export remplace le champ.
    pub fn recevoir_chemin(&mut self, q: &Parcourir, chemin: std::path::PathBuf) {
        match q {
            Parcourir::Monde { .. } => self.accueil.choisir(chemin),
            Parcourir::Importer { .. } => {
                self.echanges.a_importer = chemin.display().to_string();
                self.demande = Some(self.demande_importer(&chemin));
            }
            Parcourir::DossierDExport { .. } => {
                self.echanges.dossier = chemin.display().to_string();
            }
        }
    }

    /// **Le conseil d'état exact** de l'opération choisie, s'il y a lieu :
    /// un bloc tapé nu dans un paramètre qui devient un masque exact, alors
    /// que le monde ne porte ce nom qu'avec un état.
    pub fn conseil_d_etat(&self) -> Option<ConseilDEtat> {
        let d = self.atelier.descripteur();
        d.params.iter().find_map(|decl| {
            let m = catalogue::masque_exact(d.id, decl.nom)?;
            let Some(Valeur::Texte(t)) = self.atelier.params.get(decl.nom) else {
                return None;
            };
            let cle = catalogue::cle_de_bloc(t).ok()?;
            let etats = self.nuancier.etats_sous_le_nom(&cle)?;
            Some(ConseilDEtat {
                param: decl.nom,
                nu_aussi: self.nuancier.porte(&cle),
                nom: cle,
                etats,
                par_nom: m.par_nom,
            })
        })
    }

    /// **La famille que « Lisser en formes » posera**, lue dans les règles du
    /// pack par la règle du MOTEUR (`lissage_formes::famille`) : la fiche et
    /// l'exécution ne peuvent pas se contredire. `None` si l'opération choisie
    /// n'est pas celle-là.
    pub fn famille_de_lissage(&self) -> Option<FamilleDeLissage> {
        let d = self.atelier.descripteur();
        let en_formes = d.params.iter().any(|p| p.nom == catalogue::EN_FORMES.nom)
            && matches!(
                self.atelier.params.get(catalogue::EN_FORMES.nom),
                Some(Valeur::Texte(t)) if t == "oui"
            );
        if d.id != "lisser-formes" && !en_formes {
            return None;
        }
        Some(self.famille_depuis(&self.atelier.params))
    }

    /// **La famille que le pinceau de sculpture posera** en lissant en
    /// formes — les paramètres de sa fiche, par la même règle.
    pub fn famille_du_pinceau(&self) -> FamilleDeLissage {
        self.famille_depuis(&self.lissage_formes)
    }

    /// Les paramètres de « Poser en formes » pour l'outil Forme et le Chemin :
    /// les réglages de la fiche, la matière étant le bloc EN MAIN.
    pub fn params_de_pose(&self, garder: bool) -> Params {
        let mut p = self.pose_formes.clone();
        p.poser(
            catalogue::MATIERE_DE_FAMILLE.nom,
            Valeur::Texte(self.bloc_tirage.clone()),
        );
        p.poser("garder", Valeur::texte(if garder { "oui" } else { "non" }));
        p
    }

    /// **La famille que l'outil Forme ou le Chemin posera** en formes.
    pub fn famille_de_pose(&self) -> FamilleDeLissage {
        self.famille_depuis(&self.params_de_pose(false))
    }

    /// La famille que des paramètres de « Lisser en formes » désignent, lue
    /// dans les règles du pack SANS attendre.
    pub fn famille_depuis(&self, params: &Params) -> FamilleDeLissage {
        let table = match self.regles.sans_attendre() {
            None => return FamilleDeLissage::EnCours,
            Some(None) => return FamilleDeLissage::SansPack,
            Some(Some(t)) => t,
        };
        let texte = |nom: &str| match params.get(nom) {
            Some(Valeur::Texte(t)) => t.clone(),
            _ => String::new(),
        };
        let oui = |nom: &str| texte(nom) == "oui";
        let matiere = match catalogue::cle_de_bloc(&texte("matiere")) {
            Ok(m) => m,
            Err(e) => return FamilleDeLissage::Refusee(e),
        };
        let demande = tf_ops::lissage_formes::Demande {
            matiere,
            escaliers: oui("escaliers"),
            escaliers_verticaux: oui("escaliers_verticaux"),
            dalles: oui("dalles"),
            dalles_verticales: oui("dalles_verticales"),
            quarts: oui("quarts"),
            rayon: 1,
            passes: 1,
        };
        match tf_ops::lissage_formes::famille(table, &demande) {
            Ok(f) => FamilleDeLissage::Trouvee(f),
            Err(e) => FamilleDeLissage::Refusee(e),
        }
    }

    /// **Suit le conseil** : passe à l'opération qui vise tous les états du
    /// nom, avec ce qui a été tapé.
    pub fn suivre_conseil_d_etat(&mut self) -> bool {
        let Some(c) = self.conseil_d_etat() else {
            return false;
        };
        if !self.atelier.passer_a(c.par_nom) {
            return false;
        }
        self.message = format!(
            "« {} » : les mêmes blocs, dans tous leurs états — chacun garde le sien",
            c.label()
        );
        true
    }

    pub fn demande_importer(&self, chemin: &std::path::Path) -> crate::moteur::Commande {
        crate::moteur::Commande::Importer {
            chemin: chemin.to_path_buf(),
        }
    }

    // ── la bibliothèque de plans ────────────────────────────────────────────

    /// Relit le dossier de la bibliothèque — à la demande, au lancement, et
    /// après chaque réponse qui a pu y écrire.
    pub fn relire_plans(&mut self) {
        self.plans.rayonnage = match &self.plans.racine {
            Some(r) => crate::bibliotheque::parcourir(r),
            None => crate::bibliotheque::Rayonnage::default(),
        };
    }

    /// **Ctrl+P** — le *Create Blueprint* d'Axiom : le rangement s'ouvre sur
    /// le presse-papiers, sous le nom du fichier d'où il vient. Rien ne part
    /// encore : c'est Entrée, sur un nom, qui range.
    pub fn preparer_rangement(&mut self) {
        if self.presse.taille.is_none() {
            self.message = "presse-papiers vide : copier une sélection (Ctrl+C) ou importer \
                            un fichier, puis Ctrl+P"
                .into();
            return;
        }
        if self.plans.racine.is_none() {
            self.message = "aucun dossier pour la bibliothèque (ni LOCALAPPDATA, ni HOME)".into();
            return;
        }
        self.plans.a_ranger = Some(crate::bibliotheque::nom_propose(&self.presse.source));
        self.montrer_la_bibliotheque();
        self.message =
            "nommer le plan, puis Entrée — « tours/donjon » le range dans le dossier « tours »"
                .into();
    }

    /// **Range le presse-papiers sous le nom tapé.** Un nom qui ne se range
    /// pas garde le rangement ouvert et dit pourquoi. `date_ms` est passée,
    /// pas lue : l'état ne touche pas à l'horloge.
    pub fn demande_ranger(&mut self, date_ms: i64) -> Option<crate::moteur::Commande> {
        let nom = self.plans.a_ranger.clone()?;
        let racine = self.plans.racine.clone()?;
        if self.presse.taille.is_none() {
            self.message = "presse-papiers vide : rien à ranger".into();
            return None;
        }
        let chemin = match crate::bibliotheque::chemin_pour(&racine, &nom) {
            Ok(c) => c,
            Err(e) => {
                self.message = e;
                return None;
            }
        };
        self.plans.a_ranger = None;
        let titre = chemin
            .file_stem()
            .map(|t| t.to_string_lossy().into_owned())
            .unwrap_or_default();
        Some(crate::moteur::Commande::RangerPlan {
            chemin,
            meta: tf_formats::Meta {
                // Les octets d'un presse-papiers venu d'un fichier ont la
                // forme de SA version, pas de celle du monde.
                data_version: self
                    .presse
                    .data_version
                    .or(self.echanges.version_monde)
                    .unwrap_or(DV_PAR_DEFAUT),
                nom: titre,
                auteur: "titiforge".into(),
                description: String::new(),
                date_ms,
            },
        })
    }

    /// Le plan choisi part au presse-papiers — et l'outil Coller vient en
    /// main quand le fil l'a publié, comme après un import.
    pub fn demande_plan(&self, plan: &crate::bibliotheque::Plan) -> crate::moteur::Commande {
        self.demande_importer(&plan.chemin)
    }

    /// La sélection devient le presse-papiers — sa FORME comprise : une
    /// baguette ou un lasso copient ce qu'ils ont pris, et le reste de la
    /// boîte vaut de l'air dans l'extrait, comme dans WorldEdit.
    pub fn demande_copier(&self) -> Option<crate::moteur::Commande> {
        let sel = self.selection.boite()?;
        Some(crate::moteur::Commande::Copier {
            sel,
            forme: self.forme_de_la_selection(&sel, true),
        })
    }

    /// **Couper** : copier, puis vider — UNE entrée de journal, donc un
    /// seul Ctrl+Z rend les blocs, et le presse-papiers garde l'extrait.
    pub fn demande_couper(&mut self) -> Option<crate::moteur::Commande> {
        let Some(sel) = self.selection.boite() else {
            self.message = "rien à couper : aucune sélection".into();
            return None;
        };
        Some(crate::moteur::Commande::Couper {
            sel,
            forme: self.forme_de_la_selection(&sel, true),
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// **Un geste de placement doit attendre** : une poignée en main
    /// (déplacer, pousser-tirer, extruder) tient la sélection, et la tourner
    /// sous elle ferait lâcher un geste à un endroit que personne n'a choisi.
    fn geste_en_main(&mut self, quoi: &str) -> bool {
        let tenu = if self.tirage.is_some() {
            Some("un tirage")
        } else if self.extrusion.is_some() {
            Some("une extrusion")
        } else {
            None
        };
        if let Some(t) = tenu {
            self.message = format!("{quoi} : {t} est en main — le finir ou l'abandonner (Échap)");
        }
        tenu.is_some()
    }

    /// L'axe HORIZONTAL vers lequel on regarde, `(x, z)` — le cap du vol, le
    /// haut de l'image en plan, le regard d'une élévation (mesuré pareil : 0
    /// vers l'est, π/2 vers le sud).
    pub fn regard_horizontal(&self) -> [f32; 2] {
        let cap = match (self.en_elevation, self.en_plan) {
            (Some(e), _) => cap_de(e.regard()),
            (None, Some(p)) => p.cap,
            (None, None) => self.vue.cap,
        };
        let (s, c) = cap.sin_cos();
        [c, s]
    }

    /// **L'axe que les gestes de placement lisent** — ce que `//flip` et
    /// Ctrl+J appellent « devant soi » : le point cardinal vers lequel on
    /// regarde en vol, le haut de l'image en plan, et la DROITE de l'image
    /// en élévation. Le regard d'une élévation TRAVERSE l'écran : une copie
    /// posée derrière l'original serait cachée par lui, et un miroir avant-
    /// arrière ne changerait rien à ce qu'on voit.
    pub fn axe_des_gestes(&self) -> Direction {
        match self.en_elevation {
            Some(e) => {
                let (_, d) = e.axes();
                cardinal_de([d[0], d[2]])
            }
            None => cardinal_de(self.regard_horizontal()),
        }
    }

    /// **Le miroir de `//flip`** : le long de l'axe des gestes. Face à l'est
    /// ou à l'ouest, l'est et l'ouest s'échangent ; face au nord ou au sud,
    /// le nord et le sud.
    pub fn miroir_vu(&self) -> tf_blocks::Transfo {
        match self.axe_des_gestes().axe() {
            0 => tf_blocks::Transfo::MiroirX,
            _ => tf_blocks::Transfo::MiroirZ,
        }
    }

    /// **Tourne ou retourne la sélection SUR PLACE** — autour du centre de
    /// sa boîte, en une entrée de journal.
    ///
    /// La sélection SUIT tout de suite, sans attendre le fil, comme après un
    /// déplacement : un second Ctrl+R tourne ce que le premier vient de
    /// poser, et le fil traite les commandes dans l'ordre. Une forme libre
    /// suit case par case (`pivot::cases_apres`) — c'est la formule même
    /// des blocs, donc le contour tombe sur ce qui a tourné.
    pub fn demande_pivoter(&mut self, t: tf_blocks::Transfo) -> Option<crate::moteur::Commande> {
        let quoi = if t.est_miroir() {
            "retourner"
        } else {
            "tourner"
        };
        if self.geste_en_main(quoi) {
            return None;
        }
        let Some(sel) = self.selection.boite() else {
            self.message = format!("rien à {quoi} : aucune sélection");
            return None;
        };
        let Some(arrivee) = tf_ops::pivot::boite_apres(&sel, t) else {
            self.message = format!("{quoi} : l'arrivée sortirait des coordonnées du monde");
            return None;
        };
        // La forme se lit AVANT de tourner les cases : c'est celle du départ
        // qui tourne.
        let forme = self.forme_de_la_selection(&sel, true);
        match self.cases.clone() {
            Some(e) => {
                let n = tf_ops::pivot::cases_apres(&e, &sel, t)?;
                self.poser_cases(Some(n));
            }
            None => {
                self.selection.poser_coin1(arrivee.min);
                self.selection.poser_coin2(arrivee.max);
            }
        }
        Some(crate::moteur::Commande::Pivoter {
            transfo: t,
            sel,
            forme,
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// **Le décalage d'une duplication** : la taille de la sélection, le
    /// long de l'axe horizontal vers lequel on regarde — la copie se pose
    /// JUSTE à côté, sans chevaucher l'original.
    pub fn pas_de_duplication(&self, sel: &BBox) -> [i32; 3] {
        let d = self.axe_des_gestes();
        let (sx, _, sz) = sel.size();
        // Une sélection ne dépasse jamais `i32` de côté qu'au bord du monde,
        // où la duplication se refuse de toute façon : borné plutôt que
        // converti à l'aveugle.
        let cote = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
        let n = cote(if d.axe() == 0 { sx } else { sz });
        let n = if d.positif() { n } else { -n };
        if d.axe() == 0 {
            [n, 0, 0]
        } else {
            [0, 0, n]
        }
    }

    /// **Duplique la sélection à côté d'elle**, vers où l'on regarde — et la
    /// sélection SUIT la copie : Ctrl+J répété aligne une rangée, comme le
    /// « ×5 » d'un déplacement-copie de SketchUp, une touche à la fois.
    pub fn demande_dupliquer(&mut self) -> Option<crate::moteur::Commande> {
        if self.geste_en_main("dupliquer") {
            return None;
        }
        let Some(sel) = self.selection.boite() else {
            self.message = "rien à dupliquer : aucune sélection".into();
            return None;
        };
        let d = self.pas_de_duplication(&sel);
        let decalee = |p: BlockPos| {
            Some(BlockPos::new(
                p.x.checked_add(d[0])?,
                p.y,
                p.z.checked_add(d[2])?,
            ))
        };
        let (Some(min), Some(max)) = (decalee(sel.min), decalee(sel.max)) else {
            self.message = "dupliquer : la copie sortirait des coordonnées du monde".into();
            return None;
        };
        let forme = self.forme_de_la_selection(&sel, true);
        match self.cases.clone() {
            Some(e) => self.poser_cases(Some(e.decale(d))),
            None => {
                self.selection.poser_coin1(min);
                self.selection.poser_coin2(max);
            }
        }
        Some(crate::moteur::Commande::Dupliquer {
            decalage: d,
            sel,
            forme,
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// Ce qu'on a EN MAIN se tourne avant d'être posé : le presse-papiers de
    /// l'outil Coller, l'instance de l'outil Composant. Ailleurs, Ctrl+R et
    /// Ctrl+M tournent la sélection.
    pub fn pose_en_main(&self) -> bool {
        matches!(
            self.outil_en_main(),
            Some(Outil::Coller | Outil::Composant | Outil::Tampon)
        )
    }

    /// **Ctrl+M sur ce qu'on a en main** : la pose se retourne le long du
    /// regard, et un second Ctrl+M la remet telle quelle. Un miroir ne se
    /// compose pas avec un quart de tour dans les orientations proposées —
    /// la diagonale qu'il donnerait n'en est pas une —, donc il les remplace.
    pub fn retourner_la_pose(&mut self) {
        let m = self.miroir_vu();
        self.orientation = if self.orientation == Some(m) {
            None
        } else {
            Some(m)
        };
        self.dire_l_orientation_de_la_pose();
    }

    /// Ce que Ctrl+R et Ctrl+M disent de la pose — et, le tampon en main qui
    /// tire la sienne, que ce choix attendra qu'il ne tire plus : sinon la
    /// touche semblerait ne rien faire.
    fn dire_l_orientation_de_la_pose(&mut self) {
        self.message = format!(
            "orientation de la pose : {}",
            nom_orientation(self.orientation)
        );
        if self.outil == Outil::Tampon && self.reglage_tampon.orientations().is_some() {
            self.message.push_str(
                " — gardée pour plus tard : le tampon tire la sienne tant que « tourner » ou \
                 « retourner au hasard » est coché",
            );
        }
    }

    /// **Colle le presse-papiers** — son coin de plus petites coordonnées sur
    /// la case de pose, dans l'orientation choisie.
    pub fn coller_ici(&mut self) -> Option<crate::moteur::Commande> {
        if self.presse.taille.is_none() {
            self.message = "le presse-papiers est vide — importer un fichier, ou copier la \
                            sélection"
                .into();
            return None;
        }
        let coin = self.point_de_pose()?;
        Some(crate::moteur::Commande::Coller {
            coin,
            transfo: self.orientation,
            avec_air: self.echanges.avec_air,
        })
    }

    /// **Le fil a publié le presse-papiers.** Un presse-papiers NEUF met
    /// l'outil « Coller » en main : on vient d'importer pour coller.
    pub fn suivre_presse(&mut self, p: crate::moteur::PressePapiers) {
        if p.version == self.presse.version {
            return;
        }
        if p.taille.is_some() {
            if self.tient(Outil::Tampon) {
                // Le tampon garde la main : ce qu'on vient de copier ou
                // d'importer, c'est pour le semer.
                self.reglage_tampon.source = crate::tampon::Source::Presse;
            } else {
                self.choisir_outil(Outil::Coller);
            }
        }
        self.presse = p;
    }

    /// Le fichier importé est-il d'un Minecraft plus RÉCENT que le monde ?
    /// Ses blocs peuvent n'y pas exister — le jeu les remplacerait par de
    /// l'air au chargement.
    pub fn presse_plus_recente(&self) -> Option<(i32, i32)> {
        match (self.presse.data_version, self.echanges.version_monde) {
            (Some(f), Some(m)) if f > m => Some((f, m)),
            _ => None,
        }
    }

    /// **Où la pose irait**, si l'on cliquait maintenant : la boîte du
    /// presse-papiers — ou du composant choisi — posée sur la case visée,
    /// dans l'orientation choisie. C'est l'aperçu.
    pub fn contour_d_arrivee(&self) -> Option<tf_world::coords::BBox> {
        let taille = match self.outil {
            // Le tampon se pose CONTRE la face, centré : sa boîte est la
            // sienne, celle que le clic enverra.
            Outil::Tampon => return self.pose_du_tampon().ok().map(|p| p.boite),
            Outil::Coller => self.presse.taille?,
            Outil::Composant => {
                self.composants
                    .projet
                    .definition(self.composant_choisi?)?
                    .contenu
                    .taille
            }
            _ => return None,
        };
        let [sx, sy, sz] = match self.orientation {
            Some(tf_blocks::Transfo::Rot90 | tf_blocks::Transfo::Rot270) => {
                [taille[2], taille[1], taille[0]]
            }
            _ => taille,
        };
        let c = self.point_de_pose()?;
        Some(tf_world::coords::BBox::new(
            c,
            BlockPos::new(
                c.x + sx as i32 - 1,
                c.y + sy as i32 - 1,
                c.z + sz as i32 - 1,
            ),
        ))
    }

    // ── le tampon ───────────────────────────────────────────────────────────

    /// La face contre laquelle le tampon pose : celle qu'on vise, ou le
    /// DESSUS du plan de référence quand aucun bloc n'arrête le rayon.
    fn face_du_tampon(&self) -> Direction {
        self.sortie_visee().unwrap_or(Direction::PlusY)
    }

    /// **Ce que le prochain clic du tampon poserait**, ou la phrase qui dit
    /// pourquoi rien. L'aperçu, la fiche et le clic lisent TOUS celle-ci :
    /// ce que la vue montre est ce que le clic envoie.
    pub fn pose_du_tampon(&self) -> Result<PoseDuTampon, String> {
        let r = &self.reglage_tampon;
        let Some(tirage) = crate::tampon::tirer(self.seed, r, self.orientation) else {
            return Err(
                "aucun plan dans le tampon — en prendre dans la bibliothèque, dans \
                        la fiche du tampon"
                    .into(),
            );
        };
        let (plan, nom, taille) = match tirage.plan {
            None => match self.presse.taille {
                Some(t) => (None, self.presse.source.clone(), t),
                None => {
                    return Err(
                        "le presse-papiers est vide — copier la sélection, importer un \
                                fichier, ou prendre des plans de la bibliothèque"
                            .into(),
                    )
                }
            },
            Some(i) => {
                let p = &r.plans[i];
                match self.plans_lus.get(&p.chemin) {
                    Some(Ok(t)) => (Some(p.chemin.clone()), p.nom.clone(), *t),
                    Some(Err(e)) => return Err(e.clone()),
                    None => return Err(format!("« {} » : en cours de lecture", p.nom)),
                }
            }
        };
        let Some(pose) = self.point_de_pose() else {
            return Err("rien sous le curseur".into());
        };
        let face = self.face_du_tampon();
        let orientee = crate::tampon::taille_orientee(taille, tirage.transfo);
        let Some(boite) = crate::tampon::boite(pose, face, orientee) else {
            return Err(format!("« {nom} » ne tient pas ici"));
        };
        Ok(PoseDuTampon {
            plan,
            nom,
            taille,
            transfo: tirage.transfo,
            pose,
            face,
            boite,
        })
    }

    /// **Le clic gauche du tampon** : pose ce que l'aperçu montre, et passe au
    /// tirage SUIVANT — l'outil reste en main, et l'aperçu montre déjà ce qui
    /// viendra.
    pub fn tamponner_ici(&mut self) -> Option<Commande> {
        match self.pose_du_tampon() {
            Ok(p) => {
                self.reglage_tampon.tirage = self.reglage_tampon.tirage.wrapping_add(1);
                Some(Commande::Tamponner {
                    plan: p.plan,
                    pose: p.pose,
                    face: p.face,
                    transfo: p.transfo,
                    avec_air: self.reglage_tampon.avec_air,
                })
            }
            Err(m) => {
                self.message = m;
                None
            }
        }
    }

    /// **Le clic droit du tampon** : un autre tirage, sans rien poser — ou,
    /// avec Ctrl, celui d'avant. Ce n'est qu'un numéro : revenir en arrière
    /// redonne exactement ce qu'on avait vu.
    pub fn autre_tirage(&mut self, en_arriere: bool) {
        let r = &mut self.reglage_tampon;
        r.tirage = if en_arriere {
            r.tirage.wrapping_sub(1)
        } else {
            r.tirage.wrapping_add(1)
        };
        self.message = match self.pose_du_tampon() {
            Ok(p) => format!("tampon : {}", p.decrire()),
            Err(m) => m,
        };
    }

    /// **Prend un plan de la bibliothèque dans le tampon**, qui passe aux
    /// plans : on vient d'en prendre un pour le semer. Le fil le lit — son
    /// aperçu a besoin de sa taille.
    pub fn ajouter_au_tampon(&mut self, plan: &crate::bibliotheque::Plan) {
        match self
            .reglage_tampon
            .ajouter(plan.chemin.clone(), plan.nom().to_string())
        {
            Ok(()) => {
                self.reglage_tampon.source = crate::tampon::Source::Plans;
                self.message = format!("« {} » dans le tampon", plan.nom());
                self.demande = Some(self.demande_plans_du_tampon());
            }
            Err(m) => self.message = format!("« {} » : {m}", plan.nom()),
        }
    }

    /// Retire le plan de ce rang du tampon.
    pub fn retirer_du_tampon(&mut self, i: usize) {
        if i < self.reglage_tampon.plans.len() {
            let p = self.reglage_tampon.plans.remove(i);
            self.message = format!("« {} » retiré du tampon", p.nom);
            self.demande = Some(self.demande_plans_du_tampon());
        }
    }

    /// La liste ENTIÈRE des plans du tampon, pour le fil : il oublie ce qui
    /// n'y est plus.
    fn demande_plans_du_tampon(&self) -> Commande {
        Commande::ChargerPlans {
            chemins: self
                .reglage_tampon
                .plans
                .iter()
                .map(|p| p.chemin.clone())
                .collect(),
        }
    }

    // ── la nomenclature ─────────────────────────────────────────────────────

    /// **Demande la nomenclature de la sélection**, sous sa forme — celle
    /// d'une baguette ou d'un lasso comprise. Sans sélection, le message le
    /// dit et rien ne part.
    pub fn demande_nomenclature_de_la_selection(&mut self) -> Option<crate::moteur::Commande> {
        let Some(sel) = self.selection.boite() else {
            self.message = "rien à recenser : aucune sélection".into();
            return None;
        };
        let forme = self.forme_de_la_selection(&sel, true);
        Some(self.demander_releve(crate::moteur::ARecenser::Selection { sel, forme }))
    }

    /// **Demande la nomenclature du presse-papiers** — un plan remis en main
    /// compris.
    pub fn demande_nomenclature_du_presse_papiers(&mut self) -> Option<crate::moteur::Commande> {
        if self.presse.taille.is_none() {
            self.message =
                "rien à recenser : le presse-papiers est vide — Ctrl+C copie la sélection".into();
            return None;
        }
        Some(self.demander_releve(crate::moteur::ARecenser::PressePapiers))
    }

    fn demander_releve(&mut self, quoi: crate::moteur::ARecenser) -> crate::moteur::Commande {
        let n = &mut self.nomenclature;
        n.numero += 1;
        n.demandee = Some(quoi.clone());
        crate::moteur::Commande::Recenser {
            numero: n.numero,
            quoi,
        }
    }

    /// **Le fil a rendu une nomenclature** — ou ce qui l'a empêchée. Seule la
    /// DERNIÈRE demandée compte, et une seule fois : servie, sa demande ne dit
    /// plus ce qu'une seconde réponse recenserait. Un relevé raté le DIT, et
    /// laisse à l'écran celui d'avant, avec ce qu'il recensait.
    pub fn recevoir_nomenclature(
        &mut self,
        numero: u64,
        releve: Result<crate::moteur::Releve, String>,
    ) {
        let n = &mut self.nomenclature;
        if numero != n.numero {
            return;
        }
        let Some(quoi) = n.demandee.take() else {
            return;
        };
        match releve {
            Ok(r) => {
                self.message = r.texte();
                n.de = Some(quoi);
                n.releve = Some(Arc::new(r));
                n.monde_change = false;
                // La liste qui arrive allonge la section, souvent sous le
                // pli : on l'y ramène — c'est ce qu'on attendait.
                n.montrer = true;
            }
            Err(raison) => self.message = raison,
        }
    }

    /// **Un relevé est-il en cours ?** — demandé, et le fil au travail. Un
    /// relevé d'un build entier lit chaque région : la section le dit pendant
    /// ce temps, plutôt que de laisser l'ancienne liste passer pour la neuve.
    /// Le fil au travail, parce qu'une commande qui PANIQUE revient en échec
    /// anonyme : sa demande n'aurait jamais de réponse.
    pub fn nomenclature_en_cours(&self) -> bool {
        self.occupe && self.nomenclature.demandee.is_some()
    }

    /// **Ce qu'une réponse du fil fait de la nomenclature** : une écriture la
    /// rend PÉRIMÉE — elle décrit le monde d'avant.
    pub fn suivre_nomenclature(&mut self, r: &crate::moteur::Reponse) {
        use crate::moteur::Reponse;
        if matches!(
            r,
            Reponse::Fait { .. } | Reponse::Defait { .. } | Reponse::Refait { .. }
        ) {
            self.nomenclature.monde_change = true;
        }
    }

    /// **Pourquoi la nomenclature affichée ne dit plus ce qu'elle recense**
    /// — `None` tant qu'elle le dit. Une liste périmée reste à l'écran,
    /// marquée : la jeter ferait perdre ce qu'on était en train de lire.
    pub fn nomenclature_perimee(&self) -> Option<&'static str> {
        use crate::moteur::ARecenser;
        let n = &self.nomenclature;
        let releve = n.releve.as_ref()?;
        match n.de.as_ref()? {
            ARecenser::Selection { sel, forme } => {
                let pareille = self
                    .selection
                    .boite()
                    .is_some_and(|b| b == *sel && self.forme_de_la_selection(&b, true) == *forme);
                if !pareille {
                    Some("la sélection a changé depuis")
                } else if n.monde_change {
                    Some("le monde a changé depuis")
                } else {
                    None
                }
            }
            ARecenser::PressePapiers => (releve.presse != Some(self.presse.version))
                .then_some("le presse-papiers a changé depuis"),
        }
    }

    /// **Le fil a lu les plans du tampon.** Leurs tailles servent à l'aperçu ;
    /// un plan qui ne se lit pas le DIT.
    pub fn recevoir_plans(&mut self, plans: Vec<crate::moteur::PlanLu>) {
        let mauvais: Vec<String> = plans
            .iter()
            .filter_map(|(_, t)| t.as_ref().err().cloned())
            .collect();
        if !mauvais.is_empty() {
            self.message = mauvais.join(" · ");
        }
        self.plans_lus = plans.into_iter().collect();
    }

    /// **Le fil a publié le document des composants.** Une définition choisie
    /// qui n'y est plus est oubliée : on ne pose pas un fantôme. Rien n'est
    /// recopié quand la version n'a pas bougé.
    pub fn suivre_composants(&mut self, c: crate::moteur::Composants) {
        if c.version == self.composants.version {
            return;
        }
        if let Some(d) = self.composant_choisi {
            if c.projet.definition(d).is_none() {
                self.composant_choisi = None;
            }
        }
        self.composants = c;
    }

    /// L'instance sous le curseur — la plus récente si plusieurs s'y
    /// chevauchent, selon la règle du document lui-même.
    pub fn instance_visee(&self) -> Option<&tf_ops::composant::Instance> {
        let c = self.vise.case?;
        self.composants.projet.instance_en(&DIMENSION_VUE, c)
    }

    /// La sélection devient un composant.
    pub fn demande_creer_composant(&self) -> Option<crate::moteur::Commande> {
        let sel = self.selection.boite()?;
        let nom = self.nom_composant.trim();
        Some(crate::moteur::Commande::Composant(
            crate::moteur::ActionComposant::Creer {
                sel,
                nom: if nom.is_empty() { "composant" } else { nom }.into(),
            },
        ))
    }

    /// **Pose le composant choisi** là où l'inférence le désigne — son coin de
    /// plus petites coordonnées sur la case de pose, dans l'orientation
    /// choisie.
    pub fn poser_un_composant(&mut self) -> Option<crate::moteur::Commande> {
        let Some(definition) = self.composant_choisi else {
            self.message = "aucun composant choisi — les Options de l'outil les listent".into();
            return None;
        };
        let coin = self.point_de_pose()?;
        Some(crate::moteur::Commande::Composant(
            crate::moteur::ActionComposant::Poser {
                definition,
                coin,
                transfo: self.orientation,
            },
        ))
    }

    /// Le clic droit de l'outil « Composant » : un quart de tour de plus. Un
    /// miroir choisi dans l'inspecteur repart de « tel quel ».
    pub fn tourner_le_composant(&mut self) {
        use tf_blocks::Transfo::*;
        self.orientation = match self.orientation {
            None => Some(Rot90),
            Some(Rot90) => Some(Rot180),
            Some(Rot180) => Some(Rot270),
            _ => None,
        };
        self.dire_l_orientation_de_la_pose();
    }

    /// La définition de l'instance visée prend ce que CETTE instance porte.
    pub fn demande_mettre_a_jour(&self) -> Option<crate::moteur::Commande> {
        let i = self.instance_visee()?;
        Some(crate::moteur::Commande::Composant(
            crate::moteur::ActionComposant::MettreAJour { instance: i.id },
        ))
    }

    /// L'instance visée ne suit plus sa définition.
    pub fn demande_detacher(&self) -> Option<crate::moteur::Commande> {
        let i = self.instance_visee()?;
        Some(crate::moteur::Commande::Composant(
            crate::moteur::ActionComposant::Detacher { instance: i.id },
        ))
    }

    /// Le composant choisi prend le nom tapé.
    pub fn demande_renommer(&self) -> Option<crate::moteur::Commande> {
        let definition = self.composant_choisi?;
        let nom = self.nom_composant.trim();
        if nom.is_empty() {
            return None;
        }
        Some(crate::moteur::Commande::Composant(
            crate::moteur::ActionComposant::Renommer {
                definition,
                nom: nom.into(),
            },
        ))
    }

    /// **Nomme la case visée** : l'état que la scène y tient. La coque le
    /// demande à chaque image, après `relever_vise` — l'état ne lit pas le
    /// monde lui-même. Rien n'est alloué tant que la visée ne change pas de
    /// bloc.
    pub fn nommer_vise<'a>(&mut self, etat_en: impl FnOnce(BlockPos) -> &'a str) {
        match self.vise.case {
            None => self.bloc_vise = None,
            // Le plan n'est pas un bloc : le nommer « air » ferait prendre de
            // l'air à la pipette, et « Poser » poserait du vide.
            Some(_) if self.vise.sur_le_plan => self.bloc_vise = None,
            Some(c) => {
                let nom = etat_en(c);
                if self.bloc_vise.as_deref() != Some(nom) {
                    self.bloc_vise = Some(nom.to_string());
                }
            }
        }
    }

    /// **La pipette** : le bloc visé devient le bloc EN MAIN — celui que
    /// posent « Poser » et le pousser-tirer. C'est le « choisir le bloc » de
    /// Minecraft : on regarde un bloc, on le prend, sous l'état EXACT que le
    /// jeu a écrit. Rend `false` quand rien n'est visé.
    pub fn pipette(&mut self) -> bool {
        let Some(cle) = self.bloc_vise.clone() else {
            self.message = "pipette : rien sous le curseur".into();
            return false;
        };
        self.bloc_tirage = catalogue::bloc_affiche(&cle);
        self.nuancier.utiliser(&cle);
        self.message = format!("en main : {}", self.bloc_tirage);
        true
    }

    /// **Ce que le monde ouvert change à la visée.** Un monde VIDE allume le
    /// plan de référence, à la hauteur du point d'apparition — là où le joueur
    /// arrive, donc là où il construira ; un monde qui a du terrain l'éteint,
    /// son sol est le vrai. `niveau` est ce que `level.dat` dit du monde.
    ///
    /// La hauteur suit le point d'apparition dans les DEUX cas : un plan
    /// allumé à la main part du sol de là où l'on arrive, pas d'un défaut.
    pub fn regler_pour_le_monde(&mut self, niveau: Option<&tf_world::niveau::Niveau>) {
        self.monde_vide = niveau.and_then(|n| n.monde_vide()).is_some();
        self.plan = PlanDeReference {
            actif: self.monde_vide,
            y: niveau
                .and_then(|n| n.apparition)
                .map_or(PlanDeReference::default().y, |a| a[1])
                .clamp(PLAN_Y.0, PLAN_Y.1),
        };
    }

    /// **La hauteur de la coupe** : un bloc et demi au-dessus du niveau, s'il
    /// y en a un. Sans niveau, rien ne dit où couper — et un plan coupé au
    /// hasard cacherait la moitié de ce qu'on cherche.
    pub fn hauteur_de_coupe(&self) -> Option<f32> {
        self.plan
            .hauteur()
            .map(|h| h as f32 + COUPE_AU_DESSUS_DU_NIVEAU)
    }

    /// **La caméra de l'image** : le vol, ou le plan ou l'élévation s'il y en
    /// a une d'active.
    ///
    /// `modele` porte le champ de vision et les plans du VOL. Le plan n'en
    /// garde rien : sa projection est orthogonale, et ses plans se déduisent
    /// du monde. La fenêtre, la capture et la visée passent toutes par ici —
    /// une image construite ailleurs viserait à côté de ce qu'elle montre.
    pub fn camera(&self, modele: &tf_render::Camera) -> tf_render::Camera {
        self.camera_du_regard(&self.regard(), modele)
    }

    /// **La caméra d'un regard** — celle de la vue active, ou d'une autre
    /// vue ouverte : la même fonction, donc la même image. Le plan de
    /// référence, lui, est celui de l'état : toutes les vues coupent au même
    /// niveau.
    pub fn camera_du_regard(&self, r: &Regard, modele: &tf_render::Camera) -> tf_render::Camera {
        if let Some(e) = r.elevation {
            let k = e.regard().axe();
            let mut oeil = e.centre;
            oeil[k] = e.profondeur();
            let a = e.avant();
            return tf_render::Camera {
                oeil,
                cible: [oeil[0] + a[0], oeil[1], oeil[2] + a[2]],
                haut: [0.0, 1.0, 0.0],
                ortho: Some(e.demi),
                // **L'œil À la coupe**, comme en plan : un rayon parti de lui
                // ne touche que ce que l'image montre. Le plan proche DERRIÈRE
                // lui : un contour qui dépasse de la coupe reste visible.
                proche: -PROFONDEUR_ELEVATION,
                loin: PROFONDEUR_ELEVATION,
                coupe: Some(tf_render::Coupe::verticale(oeil, a)),
                ..*modele
            };
        }
        let coupe = self.hauteur_de_coupe();
        let Some(p) = r.plan else {
            return tf_render::Camera {
                coupe: coupe
                    .filter(|_| r.coupe_3d)
                    .map(tf_render::Coupe::horizontale),
                ..r.vol.camera(modele)
            };
        };
        let (h, _) = p.axes();
        // **L'œil À la coupe** : un rayon parti de lui ne peut toucher que ce
        // que l'image montre. Sans coupe, au-dessus de tout le monde.
        let y = coupe.unwrap_or(Y_HAUT_DU_PLAN);
        tf_render::Camera {
            oeil: [p.centre[0], y, p.centre[1]],
            cible: [p.centre[0], y - 1.0, p.centre[1]],
            // Le regard est vertical : c'est le HAUT qui oriente l'image, le
            // haut du monde y dégénérerait (voir `Camera::haut`).
            haut: [h[0], 0.0, h[1]],
            ortho: Some(p.demi),
            // Le plan proche AU-DESSUS de l'œil — une projection orthogonale
            // le permet : un contour de sélection plus haut que la coupe
            // reste visible. La coupe des BLOCS, ce sont les shaders qui la
            // font.
            proche: y - Y_HAUT_DU_PLAN,
            loin: y - Y_BAS_DU_PLAN,
            coupe: coupe.map(tf_render::Coupe::horizontale),
            ..*modele
        }
    }

    /// **Entre dans la vue en plan, ou en sort** (F5, la touche de
    /// perspective du jeu).
    ///
    /// On y entre centré sur ce qu'on regardait — là où le regard coupe le
    /// niveau, sinon sous l'œil —, à un zoom qui montre à peu près ce que le
    /// vol montrait à cette distance, et le NORD EN HAUT : c'est un plan.
    pub fn basculer_plan(&mut self) {
        if self.en_plan.take().is_some() {
            self.message = "vue 3D".into();
            return;
        }
        // De l'élévation au plan : le même endroit vu d'en haut — la ligne
        // de coupe au milieu de l'image, le regard vers son haut. Revit passe
        // ainsi de la coupe au plan qui la porte.
        if let Some(e) = self.en_elevation.take() {
            let mut c = e.centre;
            c[e.regard().axe()] = e.profondeur();
            self.en_plan = Some(VuePlan {
                centre: [c[0], c[2]],
                demi: e.demi,
                cap: cap_de(e.regard()),
            });
            self.annoncer_plan();
            return;
        }
        let cam = self.vue.camera(&tf_render::Camera::default());
        let (o, d) = cam.rayon([0.0, 0.0], 1.0);
        let vise = self
            .plan
            .hauteur()
            .and_then(|h| tf_render::viser::viser_plan(o, d, PORTEE_DU_PLAN, h));
        let (centre, demi) = match vise {
            Some(t) => (
                [t.case[0] as f32 + 0.5, t.case[2] as f32 + 0.5],
                t.distance * (cam.fov * 0.5).tan(),
            ),
            // **Sans niveau, ce que la souris DÉSIGNE**, comme l'élévation :
            // centré sous l'œil, le plan d'un bâtiment qu'on regarde de loin
            // était une image VIDE — le bâtiment devant, pas dessous. La
            // capture d'une seconde vue en plan l'a montré.
            None => match self.vise.case.filter(|_| !self.vise.sur_le_plan) {
                Some(c) => {
                    let p = [c.x as f32 + 0.5, c.y as f32 + 0.5, c.z as f32 + 0.5];
                    let d = (0..3).map(|k| (p[k] - o[k]).powi(2)).sum::<f32>().sqrt();
                    ([p[0], p[2]], d * (cam.fov * 0.5).tan())
                }
                None => ([o[0], o[2]], 32.0),
            },
        };
        self.en_plan = Some(VuePlan {
            centre,
            demi: demi.clamp(DEMI_PLAN.0, DEMI_PLAN.1),
            cap: CAP_NORD,
        });
        self.annoncer_plan();
    }

    fn annoncer_plan(&mut self) {
        self.message = match self.hauteur_de_coupe() {
            Some(c) => format!("vue en plan — coupée à y = {c} (F5 : retour au vol)"),
            None => "vue en plan — vue de dessus, sans coupe : aucun niveau ne dit où couper \
                     (F5 : retour au vol)"
                .into(),
        };
    }

    /// **Entre dans l'élévation, ou en sort** (F6).
    ///
    /// Depuis le vol : face au point cardinal le plus proche du regard, la
    /// coupe À L'ŒIL — tout ce qu'on regardait est derrière elle, c'est une
    /// élévation pure ; Z (W en QWERTY) la pousse dans le bâtiment. Cadrée
    /// sur ce que la souris DÉSIGNE — la coque vise sous la souris, pas au
    /// centre de l'écran —, à un zoom qui montre à peu près ce que le vol
    /// montrait à cette distance : un mur touché au centre de l'image, un
    /// sol ou un toit touché par le DESSUS au quart bas, pour montrer ce qui
    /// est bâti dessus. Sans bloc sous la souris, là où le regard coupe le
    /// niveau, posé au quart bas lui aussi ; sans niveau, trente-deux blocs
    /// devant.
    ///
    /// Sans ce premier recours, F6 devant un bâtiment, sans niveau actif,
    /// cadrait trente-deux blocs devant l'œil, en l'air : une image VIDE,
    /// alors que le bâtiment était sous la souris.
    ///
    /// Depuis le plan : une COUPE par le centre du plan, le regard vers le
    /// haut de l'image — la ligne de coupe que Revit trace sur un plan.
    pub fn basculer_elevation(&mut self) {
        if self.en_elevation.take().is_some() {
            self.message = "vue 3D".into();
            return;
        }
        self.quart_de_tour = 0.0;
        let niveau = self.plan.hauteur();
        let e = match self.en_plan.take() {
            Some(p) => {
                let (h, _) = p.axes();
                let y = self.plan.y as f32;
                VueElevation::vers([p.centre[0], y + 0.5 * p.demi, p.centre[1]], p.demi, h)
            }
            None => {
                let cam = self.vue.camera(&tf_render::Camera::default());
                let (o, d) = cam.rayon([0.0, 0.0], 1.0);
                // Le point qui cadre, et s'il porte ce qui est bâti dessus.
                let (point, au_sol) = match self.vise.case.filter(|_| !self.vise.sur_le_plan) {
                    Some(c) => {
                        let dessus = self.vise.pose == Some(BlockPos::new(c.x, c.y + 1, c.z));
                        let y = if dessus {
                            c.y as f32 + 1.0
                        } else {
                            c.y as f32 + 0.5
                        };
                        ([c.x as f32 + 0.5, y, c.z as f32 + 0.5], dessus)
                    }
                    None => {
                        let vise = niveau
                            .and_then(|h| tf_render::viser::viser_plan(o, d, PORTEE_DU_PLAN, h));
                        let t = vise.map_or(32.0, |t| t.distance);
                        (
                            [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t],
                            vise.is_some(),
                        )
                    }
                };
                let distance = (0..3)
                    .map(|k| (point[k] - o[k]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                // `vers` borne le zoom — et c'est le zoom BORNÉ qui place le
                // niveau : de tout près, l'image ne descend pas sous huit
                // blocs de haut.
                let demi = distance * (cam.fov * 0.5).tan();
                let mut e = VueElevation::vers(point, demi, self.regard_horizontal());
                if au_sol {
                    // Le sol au quart bas de l'image : ce qui est bâti dessus
                    // remplit le reste.
                    e.centre[1] += 0.5 * e.demi;
                }
                // La coupe à l'œil.
                let k = e.regard().axe();
                e.centre[k] = o[k];
                e
            }
        };
        self.en_elevation = Some(e);
        self.annoncer_elevation();
    }

    fn annoncer_elevation(&mut self) {
        let Some(e) = self.en_elevation else { return };
        let f = e.facade();
        self.message = format!(
            "élévation {} — la façade {}, vue depuis {} ; coupe en {} = {} (Z/W et S la \
             poussent, F6 : retour au vol)",
            f.nom(),
            f.nom(),
            le_cardinal(f),
            ["x", "y", "z"][e.regard().axe()],
            e.profondeur(),
        );
    }

    /// **La molette ROULÉE** : avancer en vol, zoomer vers le curseur en
    /// plan et en élévation. `pas` est la longueur d'un cran de vol, en
    /// blocs.
    pub fn molette(&mut self, crans: f32, pas: f32, ndc: Option<[f32; 2]>, aspect: f32) {
        if let Some(e) = &mut self.en_elevation {
            e.zoomer(crans, ndc.unwrap_or([0.0, 0.0]), aspect);
            return;
        }
        match (&mut self.en_plan, &mut self.orbite) {
            (Some(p), _) => p.zoomer(crans, ndc.unwrap_or([0.0, 0.0]), aspect),
            // En orbite, rouler APPROCHE du pivot : il reste au centre.
            (None, Some(o)) => o.approcher(&mut self.vue, crans),
            (None, None) => self.vue.deplacer(crans * pas, 0.0, 0.0),
        }
    }

    /// **La molette ENFONCÉE qui glisse** : le regard pivote en vol ; en plan,
    /// seul le CAP tourne — un plan penché ne serait plus un plan ; en
    /// élévation, par QUARTS de tour, la pente n'y voulant rien dire non
    /// plus. Angles en radians, déjà mis à l'échelle de la souris.
    pub fn tourner_vue(&mut self, cap: f32, pente: f32) {
        if let Some(e) = &mut self.en_elevation {
            if !cap.is_finite() {
                return;
            }
            self.quart_de_tour += cap;
            let n = (self.quart_de_tour / SEUIL_QUART_DE_TOUR).trunc();
            if n != 0.0 {
                self.quart_de_tour -= n * SEUIL_QUART_DE_TOUR;
                // Quatre quarts font un tour : au-delà, rien de plus à voir.
                for _ in 0..(n.abs() as u32 % 4) {
                    e.tourner(n > 0.0);
                }
                self.annoncer_elevation();
            }
            return;
        }
        match (&mut self.en_plan, &self.orbite) {
            (Some(p), _) => p.cap += cap,
            (None, Some(o)) => o.tourner(&mut self.vue, cap, pente),
            (None, None) => self.vue.tourner(cap, pente),
        }
    }

    /// **Le panoramique** (molette enfoncée + Maj), en PIXELS d'une image de
    /// `hauteur_px`. En plan, le sol suit la main au pixel près ; en
    /// élévation, la façade.
    pub fn glisser_vue(&mut self, dx: f32, dy: f32, hauteur_px: f32) {
        if let Some(e) = &mut self.en_elevation {
            e.glisser(dx, dy, hauteur_px);
            return;
        }
        match (&mut self.en_plan, &mut self.orbite) {
            (Some(p), _) => p.glisser(dx, dy, hauteur_px),
            // En orbite, au pixel près : le point qu'on regarde suit la main.
            (None, Some(o)) => {
                let u = o.blocs_par_pixel(tf_render::Camera::default().fov, hauteur_px);
                o.glisser(&mut self.vue, -dx * u, dy * u);
            }
            (None, None) => self.vue.glisser(-dx * PAN_DU_VOL, dy * PAN_DU_VOL),
        }
    }

    /// **Pousse la coupe de l'élévation** de `blocs` dans ce qu'elle regarde
    /// — négatif, la ramène vers soi. Ctrl + molette : une couche par cran.
    /// Sans élévation, rien.
    pub fn pousser_coupe(&mut self, blocs: f32) {
        if let Some(e) = &mut self.en_elevation {
            if blocs.is_finite() {
                let k = e.regard().axe();
                e.centre[k] += e.avant()[k] * blocs;
            }
        }
    }

    /// **Monte ou descend la COUCHE** d'un bloc — Page ↑, Page ↓, comme la
    /// couche de Litematica : le plan de référence, et la coupe qu'il porte
    /// un bloc et demi au-dessus. Le plan s'allume s'il dormait, et dans la
    /// vue 3D la coupe aussi : changer de couche, c'est vouloir voir
    /// l'intérieur à cette hauteur. En plan, l'image passe d'une couche à
    /// l'autre ; en élévation, sa ligne de niveau monte ou descend. Un niveau
    /// qui porte la nouvelle hauteur redevient l'actif, comme si on l'avait
    /// choisi.
    pub fn changer_couche(&mut self, de: i32) {
        let y = hauteur_de_plan(self.plan.y.saturating_add(de));
        let borne = y == self.plan.y && self.plan.actif;
        self.plan = PlanDeReference { actif: true, y };
        if self.en_plan.is_none() && self.en_elevation.is_none() {
            self.coupe_3d = true;
        }
        let niveau = match self.niveau_du_plan() {
            Some(i) => {
                self.niveaux.actif = i;
                format!(" — {}", self.niveaux.liste[i].nom)
            }
            None => String::new(),
        };
        self.message = if borne {
            format!("couche y = {y}{niveau} : c'est la borne du monde")
        } else {
            format!(
                "couche y = {y}{niveau} — coupée à y = {} (Page ↑ / Page ↓ : monter, \
                 descendre ; F8 : sans coupe)",
                y as f32 + COUPE_AU_DESSUS_DU_NIVEAU
            )
        };
    }

    /// **Coupe la vue 3D au-dessus de la couche, ou la découvre** — F8. La
    /// coupe suit le plan de référence : s'il dormait, il s'allume là où on
    /// l'avait laissé. Le plan et l'élévation ont leur propre coupe : la
    /// bascule y est refusée en le disant, comme la case du menu y est
    /// grisée.
    pub fn basculer_coupe_3d(&mut self) {
        if self.en_plan.is_some() || self.en_elevation.is_some() {
            self.message = "la coupe de la vue 3D se règle dans la vue 3D — F5 ou F6 pour y \
                            revenir"
                .into();
            return;
        }
        self.coupe_3d = !self.coupe_3d;
        if !self.coupe_3d {
            self.message = "vue 3D sans coupe (F8 : la couper au-dessus de la couche)".into();
            return;
        }
        self.plan.actif = true;
        self.message = format!(
            "vue 3D coupée à y = {}, au-dessus de la couche y = {} (Page ↑ / Page ↓ : la \
             monter, la descendre)",
            self.plan.y as f32 + COUPE_AU_DESSUS_DU_NIVEAU,
            self.plan.y
        );
    }

    /// **Le vol au clavier** : avancer, aller de côté, monter. En plan, les
    /// mêmes touches font glisser le plan dans le sens de l'ÉCRAN, à une
    /// vitesse qui suit le zoom — et monter n'y veut rien dire. En élévation,
    /// côté et hauteur glissent la façade, et AVANCER pousse la coupe dans
    /// ce qu'on regarde — quatre fois moins vite, pour pouvoir s'arrêter sur
    /// la couche qu'on cherche.
    pub fn voler(&mut self, avant: f32, droite: f32, haut: f32) {
        if let Some(e) = &mut self.en_elevation {
            let (h, d) = e.axes();
            let a = e.avant();
            let v = e.demi / 32.0;
            for k in 0..3 {
                e.centre[k] += (d[k] * droite + h[k] * haut + a[k] * avant * 0.25) * v;
            }
            return;
        }
        match &mut self.en_plan {
            Some(p) => {
                let (h, d) = p.axes();
                let v = p.demi / 32.0;
                p.centre[0] += (h[0] * avant + d[0] * droite) * v;
                p.centre[1] += (h[1] * avant + d[1] * droite) * v;
            }
            // **En orbite, le clavier ne vole pas** : c'est la souris seule qui
            // tourne, glisse et approche — c'est ce qu'on a choisi.
            None if self.orbite.is_some() => {
                self.message = "en orbite, le clavier ne vole pas — la souris seule ; F7 : \
                                vol libre"
                    .into();
            }
            None => self.vue.deplacer(avant, droite, haut),
        }
    }

    // ── l'orbite ────────────────────────────────────────────────────────────

    /// **Bascule entre le vol et l'orbite** — F7, ou le bouton du rail.
    ///
    /// Vers l'orbite : autour du point que la souris DÉSIGNE
    /// ([`Etat::orbiter_autour_du_vise`]). Vers le vol : l'œil reste où
    /// l'orbite l'a mené, le regard aussi — le clavier vole de nouveau,
    /// depuis là. Le plan et l'élévation ont leur propre caméra : la bascule
    /// y est refusée en le disant, plutôt que de changer une caméra qu'on ne
    /// voit pas.
    pub fn basculer_orbite(&mut self) {
        if self.en_plan.is_some() || self.en_elevation.is_some() {
            self.message = "l'orbite tourne dans la vue 3D — F5 ou F6 pour y revenir".into();
            return;
        }
        if self.orbite.take().is_some() {
            self.message = "vol libre — ZQSD, Espace et Maj volent de nouveau (F7 : orbite)".into();
            return;
        }
        self.orbiter_autour_du_vise();
    }

    /// **Le point que la souris désigne**, pour y poser un pivot : le centre
    /// du bloc visé, ou le point du plan de référence où le rayon s'arrête —
    /// sa case est alors celle SOUS le plan.
    pub fn point_vise(&self) -> Option<[f32; 3]> {
        let c = self.vise.case?;
        let y = if self.vise.sur_le_plan {
            c.y as f32 + 1.0
        } else {
            c.y as f32 + 0.5
        };
        Some([c.x as f32 + 0.5, y, c.z as f32 + 0.5])
    }

    /// **Tourner autour du point visé** — le double-clic de molette, et F7
    /// depuis le vol : l'œil recentre ce point SANS tourner
    /// (`Orbite::autour`). Déjà en orbite, le pivot change. Rien sous la
    /// souris, rien ne change : une orbite autour du vide n'aurait pas de
    /// point fixe qu'on puisse voir. Hors de la vue 3D, rien non plus. Rend
    /// vrai si un pivot a été pris.
    pub fn orbiter_autour_du_vise(&mut self) -> bool {
        if self.en_plan.is_some() || self.en_elevation.is_some() {
            return false;
        }
        let (Some(p), Some(c)) = (self.point_vise(), self.vise.case) else {
            self.message = "rien sous la souris pour tourner autour — viser un bloc, ou le \
                            plan de référence"
                .into();
            return false;
        };
        let Some((o, v)) = Orbite::autour(&self.vue, p) else {
            unreachable!("le centre d'une case est un point")
        };
        self.orbite = Some(o);
        self.vue = v;
        let ou = if self.vise.sur_le_plan {
            format!("du plan en {} {} (y = {})", c.x, c.z, c.y + 1)
        } else {
            format!("du bloc {} {} {}", c.x, c.y, c.z)
        };
        self.message = format!(
            "orbite autour {ou} — molette enfoncée : tourner autour · +Maj : glisser · rouler \
             : approcher · double-clic de molette : un autre point · F7 : vol libre"
        );
        true
    }

    /// **Cadre une boîte** dans la vue 3D, comme à l'ouverture d'un monde.
    /// En orbite, son centre devient le pivot : on tourne autour de ce
    /// qu'on vient de cadrer.
    pub fn cadrer(&mut self, min: [f32; 3], max: [f32; 3], aspect: f32) {
        let centre = std::array::from_fn(|k| (min[k] + max[k]) * 0.5);
        self.regarder(Vue::cadrer(min, max, aspect), centre);
    }

    /// **Pose une vue qui regarde `cible`** — un cadrage. En vol, c'est la
    /// vue ; en orbite, `cible` devient le pivot, à la distance où la vue la
    /// voit : la caméra garde le pilotage qu'on avait choisi.
    pub(crate) fn regarder(&mut self, vue: Vue, cible: [f32; 3]) {
        self.vue = vue;
        if let Some(o) = &mut self.orbite {
            if let Some((n, v)) = Orbite::autour(&vue, cible) {
                *o = n;
                self.vue = v;
            }
        }
    }

    /// **Où quadriller le plan de référence** : sa hauteur, et la colonne
    /// autour de laquelle le dessiner — là où le REGARD le coupe, sinon sous
    /// l'œil.
    ///
    /// Sous l'œil seulement, une caméra haute qui regarde au loin verrait sa
    /// grille à cent blocs derrière ce qu'elle regarde : le repère serait
    /// dessiné, et nulle part où il sert.
    pub fn plan_a_dessiner(&self, camera: &tf_render::Camera) -> Option<(i32, [i32; 2])> {
        let h = self.plan.hauteur()?;
        let (o, regard) = camera.rayon([0.0, 0.0], 1.0);
        let centre = match tf_render::viser::viser_plan(o, regard, PORTEE_DU_PLAN, h) {
            Some(t) => [t.case[0], t.case[2]],
            None => [o[0].floor() as i32, o[2].floor() as i32],
        };
        Some((h, centre))
    }

    /// **Arme (ou désarme) la pipette** : c'est le bouton de l'inspecteur. Le
    /// clic qui suit sur la scène passe par [`Etat::clic_de_pipette`].
    pub fn armer_pipette(&mut self, armee: bool) {
        self.pipette_armee = armee;
        self.message = if armee {
            "pipette : cliquer le bloc à prendre (Échap pour renoncer)".into()
        } else {
            "pipette rangée".into()
        };
    }

    /// **Un clic gauche sur la scène est-il pour la pipette ?** Oui si Alt est
    /// tenu, ou si son bouton l'a armée — et alors il la prend, et la range.
    ///
    /// Rend faux quand le clic est pour l'outil. Une pipette armée qui ne
    /// trouve rien sous le curseur reste armée : un clic dans le ciel ne
    /// doit ni prendre de l'air, ni poser un coin à la place.
    pub fn clic_de_pipette(&mut self, alt: bool) -> bool {
        if !alt && !self.pipette_armee {
            return false;
        }
        if self.pipette() {
            self.pipette_armee = false;
        }
        true
    }

    /// Relève ce que le curseur désigne, et ce que l'accrochage en fait.
    ///
    /// `curseur` est la souris en coordonnées normalisées
    /// ([`tf_render::viser::ndc_du_pixel`]), ou `None` quand elle n'est pas
    /// SUR la scène — sur l'inspecteur, sur l'accueil, hors de la fenêtre.
    ///
    /// **Hors de la scène, la visée se FIGE, elle ne s'efface pas.** On
    /// quitte la scène pour aller lire l'inspecteur, ou taper un nom dans le
    /// sélecteur de blocs — qui propose justement le bloc visé en tête. Effacer
    /// la visée à ce moment effaçait ce qu'on venait lire. Rien n'agit pour
    /// autant sur la case figée : un clic sur l'interface est pris par
    /// l'interface, et la coque ne le transmet pas.
    ///
    /// `solide` est la couture vers le monde — la même que `viser`. La coque
    /// ne lit pas les chunks elle-même : elle demande.
    ///
    /// **L'axe de la face est VERROUILLÉ pour l'accrochage.** Sans ça, la
    /// paroi visée est à un bloc — donc dans la tolérance — et l'inférence
    /// ramène la pose DANS le mur qu'on vise.
    ///
    /// **Le mètre suit la visée de CETTE image**, et son repère à l'écran se
    /// relève ici avec la caméra — curseur sur la scène ou non : on peut
    /// voler, la souris sur l'inspecteur, et l'étiquette doit suivre.
    pub fn relever_vise(
        &mut self,
        camera: &tf_render::Camera,
        aspect: f32,
        curseur: Option<[f32; 2]>,
        portee: f32,
        solide: &dyn Fn([i32; 3]) -> bool,
    ) {
        self.aspect_de_l_image = aspect;
        self.viser(camera, aspect, curseur, portee, solide);
        self.suivre_metre();
        self.repere_metre = self.metre.and_then(|m| camera.projeter(m.milieu(), aspect));
        self.relever_lignes_de_niveau(camera, aspect);
        self.relever_notes(camera, aspect, portee, solide);
    }

    /// **Les notes de CETTE image** : celles dont la pointe tombe dans
    /// l'image et que la coupe n'a pas ôtée — la même règle que les shaders
    /// (`Coupe::ote`) : une note sur une face qu'on ne voit pas désignerait
    /// ce qui n'est pas à l'écran. Une pointe hors de l'image n'est pas collée
    /// au bord, pour la même raison.
    ///
    /// Chacune dit aussi si quelque chose la CACHE ([`pointe_cachee`]), avec
    /// ce que la visée voit : la coupe ôte ce qu'elle ôte, et un bloc qu'elle
    /// a retiré ne cache rien.
    fn relever_notes(
        &mut self,
        camera: &tf_render::Camera,
        aspect: f32,
        portee: f32,
        solide: &dyn Fn([i32; 3]) -> bool,
    ) {
        self.reperes_de_notes.clear();
        if !self.montrer_notes {
            return;
        }
        let visible = rencontre(camera.coupe, solide);
        let portee = portee_de(camera, portee);
        for (i, n) in self.notes.liste().iter().enumerate() {
            let p = n.pointe();
            if camera.coupe.is_some_and(|c| c.ote(p)) {
                continue;
            }
            let Some(ndc) = camera.projeter(p, aspect) else {
                continue;
            };
            if ndc[0].abs() > 1.0 || ndc[1].abs() > 1.0 {
                continue;
            }
            self.reperes_de_notes.push(RepereDeNote {
                note: i,
                ndc,
                decalage: n.decalage,
                texte: n.texte.clone(),
                choisie: self.note_choisie == Some(i),
                cachee: pointe_cachee(camera, aspect, ndc, p, portee, &visible),
            });
        }
    }

    /// Les lignes de niveau de CETTE image : celles qui tombent dans l'image,
    /// à la hauteur où la caméra les projette. Un trait hors de l'image n'est
    /// pas collé au bord : il désignerait une hauteur qu'on ne voit pas.
    fn relever_lignes_de_niveau(&mut self, camera: &tf_render::Camera, aspect: f32) {
        self.lignes_de_niveau.clear();
        let Some(e) = self.en_elevation else { return };
        for (i, n) in self.niveaux.liste.iter().enumerate() {
            // Un point du plan de coupe à la hauteur du niveau : l'image est
            // orthogonale et son haut est celui du monde, la ligne est donc
            // horizontale — n'importe quel point de la hauteur la donne.
            let mut q = e.centre;
            q[1] = n.y as f32;
            let Some(ndc) = camera.projeter(q, aspect) else {
                continue;
            };
            if !(-1.0..=1.0).contains(&ndc[1]) {
                continue;
            }
            self.lignes_de_niveau.push(LigneDeNiveau {
                niveau: i,
                nom: n.nom.clone(),
                y: n.y,
                ndc_y: ndc[1],
                porte_le_plan: self.plan.actif && self.plan.y == n.y,
            });
        }
        self.lignes_de_niveau
            .sort_by(|a, b| a.y.cmp(&b.y).then(a.niveau.cmp(&b.niveau)));
    }

    fn viser(
        &mut self,
        camera: &tf_render::Camera,
        aspect: f32,
        curseur: Option<[f32; 2]>,
        portee: f32,
        solide: &dyn Fn([i32; 3]) -> bool,
    ) {
        let Some(ndc) = curseur else { return };
        // **L'origine ET la direction** : en plan, les rayons sont parallèles
        // et partent de points différents — un rayon parti de l'œil viserait
        // le centre de l'image quel que soit le curseur.
        let (o, d) = camera.rayon(ndc, aspect);
        let portee = portee_de(camera, portee);
        // **Ce que la coupe a ôté ne se vise pas.** Un bloc entièrement
        // de son côté n'est pas à l'écran : le toucher ferait casser, poser
        // ou sélectionner ce qu'on ne voit pas. La règle est celle du
        // shader (`Coupe::laisse_voir`), pour toute coupe.
        let visible = rencontre(camera.coupe, solide);
        // Le niveau d'abord, et quoi qu'il y ait devant : un tracé se pose
        // SUR le plan, même derrière un mur qui le cache à moitié. Plan
        // éteint, rien : un tracé posé sur une hauteur qu'on ne voit pas
        // tomberait là où personne ne l'attend.
        let au_niveau = self
            .plan
            .hauteur()
            .and_then(|h| tf_render::viser::viser_plan(o, d, portee, h))
            .map(|t| [t.case[0], t.case[2]]);
        // Un bloc réel d'abord ; le plan de référence seulement si le rayon
        // n'en a touché aucun.
        let bloc = tf_render::viser::viser(o, d, portee, &visible);
        let sur_le_plan = bloc.is_none();
        let touche = bloc.or_else(|| {
            self.plan
                .hauteur()
                .and_then(|h| tf_render::viser::viser_plan(o, d, portee, h))
        });
        let pour_le_volume = match self.volume_en_main.plan {
            Some(p) => p.viser(o, d, portee).map(|uv| (uv, p)),
            None => touche.and_then(|t| {
                let case = BlockPos::new(t.case[0], t.case[1], t.case[2]);
                let p = crate::volume::PlanDeVolume::de_la_face(case, direction(t.face?));
                Some((p.dans_le_plan(case), p))
            }),
        };
        let Some(t) = touche else {
            self.vise = SousLeCurseur {
                au_niveau,
                pour_le_volume,
                ..SousLeCurseur::default()
            };
            return;
        };
        let case = BlockPos::new(t.case[0], t.case[1], t.case[2]);
        let pose = t.avant.map(|p| BlockPos::new(p[0], p[1], p[2]));
        // Le point TOUCHÉ : la direction est normalisée, la distance est
        // donc en blocs.
        let point = [
            o[0] + d[0] * t.distance,
            o[1] + d[1] * t.distance,
            o[2] + d[2] * t.distance,
        ];
        let noeud = Some(gestes::noeud_de_symetrie(
            t.case,
            t.face.map(|f| (f.axe(), f.positif())),
            point,
        ));
        let accroche = match (pose, t.face) {
            (Some(p), Some(f)) if self.tolerance > 0 => {
                let dir = direction(f);
                // Les références viennent de la sélection : c'est ce qui est
                // déjà BÂTI par l'utilisateur, et c'est là-dessus qu'il veut
                // s'aligner. Un monde entier de références serait à la fois
                // trop cher et trop bruyant.
                let refs = self
                    .selection
                    .boite()
                    .map(|b| b.references())
                    .unwrap_or_default();
                Some(accrocher(p, &refs, self.tolerance, dir.verrou(p)))
            }
            _ => None,
        };
        self.vise = SousLeCurseur {
            case: Some(case),
            pose,
            accroche,
            sur_le_plan,
            au_niveau,
            noeud,
            pour_le_volume,
        };
    }

    /// **Le geste de sélection : poser un coin sur ce qu'on vise.**
    ///
    /// La convention est celle de WorldEdit, et elle est délibérée : gauche
    /// pose le coin 1, droit le coin 2, tous deux sur la case VISÉE — pas sur
    /// celle d'avant. On sélectionne le bloc qu'on regarde, on ne sélectionne
    /// pas l'air devant lui.
    ///
    /// **L'accrochage ne s'applique PAS ici.** Il sert à poser un bloc au nu
    /// d'un mur ; un coin de sélection qu'une inférence déplacerait
    /// sélectionnerait autre chose que ce qu'on a visé, et l'utilisateur ne
    /// pourrait plus attraper le bord d'une paroi — qui est justement ce
    /// qu'il vise le plus souvent.
    ///
    /// Rend faux quand le curseur ne désigne rien : un clic dans le ciel ne
    /// doit pas déplacer une sélection existante.
    pub fn poser_coin(&mut self, premier: bool) -> bool {
        let Some(c) = self.vise.case else {
            return false;
        };
        // Un coin pose une BOÎTE : la sélection en cases, s'il y en avait
        // une, s'en va — garder ses cases sous une boîte qui a bougé ferait
        // opérer sur ce qu'on ne voit plus.
        self.cases = None;
        self.contour_cases = None;
        if premier {
            self.selection.poser_coin1(c);
        } else {
            self.selection.poser_coin2(c);
        }
        self.message = format!(
            "coin {} : {}, {}, {}",
            if premier { 1 } else { 2 },
            c.x,
            c.y,
            c.z
        );
        true
    }

    /// Le point qu'un clic poserait : l'accroché s'il y en a un, sinon le brut.
    pub fn point_de_pose(&self) -> Option<BlockPos> {
        match &self.vise.accroche {
            Some(a) => Some(a.position),
            None => self.vise.pose,
        }
    }

    /// **Attrape une face de la sélection.** Le début du pousser-tirer.
    ///
    /// Le rayon part du CURSEUR, comme tout le reste : on tire la face qu'on
    /// MONTRE. Et c'est le même rayon que celui de [`Etat::tirer`], ce qui
    /// n'était pas le cas quand on attrapait au centre de l'écran : l'ancre
    /// se prenait au centre, le glissement se lisait sous la souris, et la
    /// face SAUTAIT de tout l'écart entre les deux au premier mouvement.
    ///
    /// Rend faux quand le rayon ne touche aucune face — un clic à côté ne doit
    /// pas démarrer un geste fantôme qui déplacera la sélection au premier
    /// mouvement de souris.
    pub fn attraper(&mut self, camera: &tf_render::Camera, aspect: f32, curseur: [f32; 2]) -> bool {
        // Déplacer emporte la sélection telle qu'elle est, forme comprise :
        // c'est sa BOÎTE qu'on attrape, et son contenu qui part.
        let deplace = self.outil == Outil::Deplacer;
        // Le pousser-tirer tire la face d'une BOÎTE. Tirer la boîte englobante
        // d'une sélection en cases écrirait une dalle là où la forme n'a rien.
        if self.cases.is_some() && !deplace {
            self.message = "le pousser-tirer tire une BOÎTE — la sélection est une forme libre \
                            (Ctrl+D pour repartir d'une boîte)"
                .into();
            return false;
        }
        let (o, d) = camera.rayon(curseur, aspect);
        let Some((face, t)) = self.selection.face_visee(o, d) else {
            return false;
        };
        let ancre = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
        self.tirage = Some(Tirage {
            face,
            ancre,
            depart: self.selection,
            blocs: 0,
            raison: None,
            deplace,
        });
        self.message = if deplace {
            format!(
                "sélection attrapée par sa face {} — glisser le long de l'axe, ou taper une \
                 distance puis Entrée",
                face.nom()
            )
        } else {
            format!("face {} attrapée", face.nom())
        };
        true
    }

    /// Met le geste à jour depuis la position de la souris, en NDC.
    ///
    /// Rend faux quand le rayon est trop parallèle à l'axe : là, un pixel
    /// vaudrait des dizaines de blocs. On ne bouge pas plutôt que de bouger
    /// n'importe comment — et la sélection garde la dernière valeur VALIDE,
    /// pas zéro : la face ne doit pas revenir à sa place parce qu'on a regardé
    /// dans l'axe une image.
    ///
    /// **Ce refus est aujourd'hui indistinguable d'un tirage de zéro**, parce
    /// que `Selection::agrandir` rend faux sur un non-changement et nous fait
    /// sortir au même endroit. Mesuré par mutation : remplacer le refus par un
    /// `unwrap_or(0)` ne fait rougir aucun test. Il reste, et c'est
    /// délibéré — sans lui, le geste dépendrait de ce que `agrandir` décide
    /// d'un zéro, qui n'est pas une promesse faite ici.
    pub fn tirer(&mut self, camera: &tf_render::Camera, aspect: f32, ndc: [f32; 2]) -> bool {
        let Some(t) = &self.tirage else { return false };
        let (o, d) = camera.rayon(ndc, aspect);
        let Some(n) = glissement(t.ancre, t.face, o, d) else {
            return false;
        };
        let (face, depart, deplace) = (t.face, t.depart, t.deplace);
        let (n, raison) = self.accrocher_le_tirage(depart, face, n);
        let Some(s) = appliquer_le_geste(depart, face, n, deplace) else {
            return false;
        };
        self.selection = s;
        if let Some(t) = &mut self.tirage {
            t.blocs = n;
            t.raison = raison;
        }
        self.message = if deplace {
            let vers = if n >= 0 { face } else { face.opposee() };
            format!("déplacé de {} bloc(s) vers {}", n.abs(), vers.nom())
        } else {
            format!(
                "{} {} de {} bloc(s)",
                if n >= 0 { "tiré" } else { "poussé" },
                face.nom(),
                n.abs()
            )
        };
        true
    }

    /// **Accroche la face tirée à ce qui est déjà bâti.**
    ///
    /// C'est le mot qui manquait au geste : sans lui, on tire au jugé et on
    /// recommence trois fois pour faire un cube. L'inférence est la même que
    /// pour la pose — axe par axe — et seul l'axe de la FACE est relu : une
    /// face ne se déplace que le long de sa normale.
    ///
    /// **Une référence à la position de DÉPART de la face est écartée.** Elle
    /// est toujours dans la tolérance au premier bloc tiré, et la face
    /// reviendrait donc se coller à son point de départ : on ne pourrait plus
    /// jamais faire un petit déplacement. Ce n'est pas un alignement, c'est un
    /// non-mouvement — l'accroche est juste, le geste est juste, c'est leur
    /// COMPOSITION qui ne l'est pas, exactement comme pour l'axe de pose.
    fn accrocher_le_tirage(
        &self,
        depart: Selection,
        face: Direction,
        n: i32,
    ) -> (i32, Option<Raison>) {
        if self.tolerance <= 0 || n == 0 {
            return (n, None);
        }
        let Some(b) = depart.boite() else {
            return (n, None);
        };
        let k = face.axe();
        let coins = [[b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z]];
        // Là où la face EST au départ, et là où le geste l'emmène.
        let depart_k = if face.positif() {
            coins[1][k]
        } else {
            coins[0][k]
        };
        let vise_k = depart_k + if face.positif() { n } else { -n };

        let refs: Vec<_> = b
            .references()
            .into_iter()
            .filter(|r| [r.point.x, r.point.y, r.point.z][k] != depart_k)
            .collect();
        if refs.is_empty() {
            return (n, None);
        }
        let mut p = [coins[0][0], coins[0][1], coins[0][2]];
        p[k] = vise_k;
        let brut = BlockPos::new(p[0], p[1], p[2]);
        // **Aucun verrou, et c'est mesuré.** J'avais verrouillé les deux
        // autres axes « parce qu'une face ne bouge que le long de sa
        // normale » — vrai, et sans effet : on ne relit que l'axe `k`, et
        // `accrocher` choisit sa référence axe par axe. La mutation qui
        // retirait ces verrous n'a fait rougir aucun test, et elle avait
        // raison. Du code défensif qui ne peut pas se tromper est du code qui
        // ne dit rien.
        let acc = accrocher(brut, &refs, self.tolerance, [None; 3]);
        let obtenu = [acc.position.x, acc.position.y, acc.position.z][k];
        let delta = obtenu - depart_k;
        let neuf = if face.positif() { delta } else { -delta };
        (neuf, acc.raisons[k])
    }

    /// Lâche le geste, et rend l'opération à envoyer.
    ///
    /// **Elle ne porte que la TRANCHE**, jamais la sélection entière : tirer
    /// une face de trois blocs sur un bâtiment de cent mille ne doit pas
    /// réécrire le bâtiment. Tirer POSE le bloc choisi, pousser pose de l'air
    /// — c'est le modèle mental de SketchUp, où la même poignée ajoute et
    /// retire de la matière.
    pub fn lacher(&mut self) -> Option<crate::moteur::Commande> {
        let t = self.tirage.take()?;
        if t.deplace {
            return self.lacher_le_deplacement(&t);
        }
        let (avant, apres) = (t.depart.boite()?, self.selection.boite()?);
        let zone = tranche(avant, apres, t.face)?;
        let mut params = Params::new();
        params.poser(
            "bloc",
            Valeur::Texte(if t.blocs >= 0 {
                self.bloc_tirage.clone()
            } else {
                "minecraft:air".into()
            }),
        );
        Some(crate::moteur::Commande::Appliquer {
            op: "poser",
            params,
            sel: zone,
            // **La tranche n'est pas un volume.** Une sphère appliquée à ce
            // qu'un tirage ajoute n'aurait aucun sens : on tire une face,
            // donc on remplit une dalle.
            forme: tf_ops::Forme::Boite,
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// **Lâche un DÉPLACEMENT** : `//move` du contenu de la sélection de
    /// départ, sa forme comprise — un lasso déplace ce qu'il a entouré, pas
    /// sa boîte. La sélection suit ce qu'elle contient : ses cases glissent
    /// du même décalage, sans attendre le fil.
    fn lacher_le_deplacement(&mut self, t: &Tirage) -> Option<crate::moteur::Commande> {
        let d = t.decalage();
        let depart = t.depart.boite()?;
        if d == [0; 3] {
            self.selection = t.depart;
            self.message = "rien à déplacer : la sélection n'a pas bougé".into();
            return None;
        }
        // La forme se lit AVANT de décaler les cases : c'est celle du départ
        // qui part.
        let forme = self.forme_de_la_selection(&depart, true);
        let mut params = Params::new();
        params.poser("decalage", Valeur::Vecteur(d));
        params.poser("remplir", Valeur::Texte("minecraft:air".into()));
        if let Some(e) = self.cases.clone() {
            self.poser_cases(Some(e.decale(d)));
        }
        Some(crate::moteur::Commande::Appliquer {
            op: "deplacer",
            params,
            sel: depart,
            forme,
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// Le décalage de la sélection pendant un déplacement — la vue fait
    /// glisser le contour des cases d'autant, avant que le fil ait écrit
    /// quoi que ce soit.
    pub fn decalage_en_cours(&self) -> [i32; 3] {
        self.tirage.as_ref().map(Tirage::decalage).unwrap_or([0; 3])
    }

    /// **Le bouton relâché pendant un tirage.** Un tirage qui n'a pas encore
    /// bougé RESTE en main : c'est le clic-déplacer-clic de SketchUp, qui
    /// laisse les deux mains libres — on déplace la souris, on tape « 5 »,
    /// Entrée. Un tirage qui a bougé part au relâchement, comme avant.
    pub fn relacher_tirage(&mut self) -> Option<crate::moteur::Commande> {
        let t = self.tirage.as_ref()?;
        if t.blocs == 0 && self.saisie.vide() {
            self.message = format!(
                "face {} en main — déplacer puis cliquer, ou taper une distance puis Entrée",
                t.face.nom()
            );
            return None;
        }
        if !self.saisie.vide() {
            // Des chiffres tapés pendant qu'on tenait le bouton : c'est eux
            // qui décident, pas l'endroit où la souris est allée entre-temps.
            return None;
        }
        self.lacher()
    }

    /// **Le clic gauche de l'outil Tirer** : finit le tirage en main s'il y
    /// en a un, sinon attrape une face.
    pub fn cliquer_tirer(
        &mut self,
        camera: &tf_render::Camera,
        aspect: f32,
        curseur: [f32; 2],
    ) -> Option<crate::moteur::Commande> {
        if self.tirage.is_some() {
            if !self.saisie.vide() {
                return self.finir_tirage_tape();
            }
            return self.lacher();
        }
        self.attraper(camera, aspect, curseur);
        None
    }

    /// **La distance TAPÉE pendant un tirage** : la face va à exactement tant
    /// de blocs, du côté où on l'emmène — poussée si on la pousse. Le geste
    /// à la souris ne sert plus qu'à montrer le sens.
    pub fn finir_tirage_tape(&mut self) -> Option<crate::moteur::Commande> {
        let t = self.tirage.as_ref()?;
        let Some(n) = self.saisie.valeur() else {
            self.message = "une distance se compte en blocs, à partir de 1".into();
            self.saisie = gestes::Saisie::default();
            return None;
        };
        self.saisie = gestes::Saisie::default();
        let n = i32::try_from(n).unwrap_or(i32::MAX);
        let blocs = if t.blocs < 0 { -n } else { n };
        let (face, depart, deplace) = (t.face, t.depart, t.deplace);
        let Some(s) = appliquer_le_geste(depart, face, blocs, deplace) else {
            self.message = format!("la face {} ne peut pas aller plus loin", face.nom());
            return None;
        };
        self.selection = s;
        if let Some(t) = &mut self.tirage {
            t.blocs = blocs;
            t.raison = None;
        }
        self.lacher()
    }

    /// Abandonne le geste et remet la sélection d'avant. Échap, ou un clic
    /// droit pendant le tirage : SketchUp fait les deux, et un geste qu'on ne
    /// peut pas annuler est un geste qu'on n'ose pas commencer.
    pub fn abandonner(&mut self) -> bool {
        if self.pipette_armee {
            self.armer_pipette(false);
            return true;
        }
        if self.plans.a_ranger.take().is_some() {
            self.message = "rangement abandonné".into();
            return true;
        }
        if self.trait_en_cours.take().is_some() {
            self.message = "trait abandonné".into();
            return true;
        }
        if self.lasso.take().is_some() {
            self.message = "lasso abandonné".into();
            return true;
        }
        if self.extrusion.take().is_some() {
            self.saisie = gestes::Saisie::default();
            self.message = "extrusion abandonnée".into();
            return true;
        }
        // Le tirage AVANT le tracé : une distance tapée pendant un tirage
        // est dans la même saisie, et Échap doit lâcher la poignée — pas
        // annoncer « tracé abandonné » en la laissant en main.
        if let Some(t) = self.tirage.take() {
            self.selection = t.depart;
            self.saisie = gestes::Saisie::default();
            self.message = if t.deplace {
                "déplacement abandonné".into()
            } else {
                "tirage abandonné".into()
            };
            return true;
        }
        if !self.noeuds_chemin.is_empty() {
            self.noeuds_chemin.clear();
            self.message = "chemin abandonné".into();
            return true;
        }
        // Les points du dégradé ne se voient qu'avec son outil : les oublier
        // depuis un autre effacerait ce qu'on ne regarde pas.
        if self.tient(Outil::Degrade)
            && (self.degrade.depart.is_some() || self.degrade.arrivee.is_some())
        {
            self.oublier_degrade();
            return true;
        }
        // Ceux de la pente, de même.
        if self.tient(Outil::Pente) && (self.pente.depart.is_some() || self.pente.arrivee.is_some())
        {
            self.oublier_pente();
            return true;
        }
        if self.fuite.take().is_some() {
            self.message = "marque de fuite effacée".into();
            return true;
        }
        if !self.volume_en_main.vide() {
            self.volume_en_main.lacher();
            self.polyligne = Polyligne::default();
            self.saisie = gestes::Saisie::default();
            self.message = "volume abandonné".into();
            return true;
        }
        if !self.polyligne.points.is_empty() || !self.saisie.vide() {
            self.polyligne = Polyligne::default();
            self.saisie = gestes::Saisie::default();
            self.message = "tracé abandonné".into();
            return true;
        }
        // L'élément choisi se lâche, comme une sélection de Revit — après
        // le tracé : Échap pendant un tracé abandonne le tracé, pas le
        // choix qu'on regarde à côté.
        if self.oublier_element_choisi() {
            return true;
        }
        // Une mesure, même figée : c'est le seul moyen de l'ôter depuis un
        // autre outil que le mètre.
        if self.metre.take().is_some() {
            self.message = "mesure effacée".into();
            return true;
        }
        false
    }

    // ── l'extrusion ─────────────────────────────────────────────────────────

    /// **Vers où regarde la face visée** : de la case touchée vers celle d'où
    /// vient le rayon. `None` sur le plan de référence — il n'y a là aucune
    /// face à pousser.
    pub fn sortie_visee(&self) -> Option<Direction> {
        if self.vise.sur_le_plan {
            return None;
        }
        let (c, p) = (self.vise.case?, self.vise.pose?);
        let d = [p.x - c.x, p.y - c.y, p.z - c.z];
        let mut r = None;
        for (a, v) in d.into_iter().enumerate() {
            match v {
                0 => {}
                1 | -1 if r.is_none() => r = Some(Direction::depuis(a, v > 0)),
                _ => return None,
            }
        }
        r
    }

    /// **Relève la face sous le curseur**, pour l'outil Extruder.
    ///
    /// `lire` calcule une face depuis la scène (`Monde::face`) ; `version`
    /// est celle de la scène. La face se GARDE tant que la scène n'a pas
    /// changé, que le réglage tient et que le curseur reste dessus — et la
    /// face en main ne suit pas la souris : c'est elle qu'on pousse.
    pub fn relever_face(
        &mut self,
        version: u64,
        lire: impl FnOnce(BlockPos, Direction, ReglageExtrusion) -> tf_ops::extrusion::Face,
    ) {
        if !self.tient(Outil::Extruder) {
            self.face_survolee = None;
            return;
        }
        if self.extrusion.is_some() {
            return;
        }
        // `sortie_visee` refuse déjà le plan de référence : sur lui, il n'y a
        // aucune face à pousser.
        let (Some(case), Some(sortie)) = (self.vise.case, self.sortie_visee()) else {
            self.face_survolee = None;
            return;
        };
        let reglage = self.reglage_extrusion;
        if self.face_survolee.as_ref().is_some_and(|f| {
            f.version == version
                && f.reglage == reglage
                && f.sortie == sortie
                && f.cases.contient(case)
        }) {
            return;
        }
        let f = lire(case, sortie, reglage);
        if f.cases.is_empty() {
            self.face_survolee = None;
            return;
        }
        let contour = f.cases.aretes(ARETES_SELECTION).map(Arc::new);
        self.face_survolee = Some(FaceVisee {
            sortie,
            cases: Arc::new(f.cases),
            contour,
            tronquee: f.tronquee,
            version,
            reglage,
        });
    }

    /// **Le clic gauche de l'outil Extruder** : lâche l'extrusion en main
    /// s'il y en a une, sinon attrape la face survolée.
    pub fn cliquer_extruder(
        &mut self,
        camera: &tf_render::Camera,
        aspect: f32,
        curseur: [f32; 2],
    ) -> Option<Commande> {
        if self.extrusion.is_some() {
            if !self.saisie.vide() {
                return self.finir_extrusion_tapee();
            }
            return self.lacher_extrusion();
        }
        self.attraper_la_face(camera, aspect, curseur);
        None
    }

    /// **Attrape la face survolée.** L'ancre est le point où le rayon du
    /// curseur coupe le PLAN de la face — le même rayon que celui du
    /// glissement, sinon la face sauterait au premier mouvement (le piège
    /// déjà payé par le tirage).
    pub fn attraper_la_face(
        &mut self,
        camera: &tf_render::Camera,
        aspect: f32,
        curseur: [f32; 2],
    ) -> bool {
        let Some(f) = self.face_survolee.clone() else {
            self.message = "aucune face sous le curseur — viser un mur, un sol, un toit".into();
            return false;
        };
        let Some(b) = f.cases.bornes() else {
            return false;
        };
        let (o, d) = camera.rayon(curseur, aspect);
        let a = f.sortie.axe();
        let lo = [b.min.x, b.min.y, b.min.z];
        let hi = [b.max.x, b.max.y, b.max.z];
        // Toutes les cases d'une face partagent leur coordonnée sur l'axe :
        // son plan est le côté de la case qui regarde vers la sortie.
        let plan = lo[a] as f32 + if f.sortie.positif() { 1.0 } else { 0.0 };
        let centre = [
            (lo[0] + hi[0] + 1) as f32 / 2.0,
            (lo[1] + hi[1] + 1) as f32 / 2.0,
            (lo[2] + hi[2] + 1) as f32 / 2.0,
        ];
        let t = (plan - o[a]) / d[a];
        let ancre = if t.is_finite() && t > 0.0 {
            [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t]
        } else {
            let mut c = centre;
            c[a] = plan;
            c
        };
        self.message = format!(
            "face {} attrapée — {} case(s){} · glisser, ou taper un nombre de couches puis Entrée",
            f.sortie.nom(),
            f.cases.len(),
            if f.tronquee {
                " (coupée à la limite)"
            } else {
                ""
            }
        );
        self.extrusion = Some(ExtrusionEnCours {
            face: f,
            ancre,
            couches: 0,
        });
        true
    }

    /// Met l'extrusion à jour depuis la souris, en NDC. Rend faux quand le
    /// rayon est trop parallèle à l'axe : on ne bouge pas plutôt que de
    /// bouger n'importe comment, et la dernière valeur VALIDE reste.
    pub fn tirer_extrusion(
        &mut self,
        camera: &tf_render::Camera,
        aspect: f32,
        ndc: [f32; 2],
    ) -> bool {
        let Some(x) = &self.extrusion else {
            return false;
        };
        let (o, d) = camera.rayon(ndc, aspect);
        let Some(n) = glissement(x.ancre, x.face.sortie, o, d) else {
            return false;
        };
        let m = tf_ops::extrusion::COUCHES_MAX;
        let n = n.clamp(-m, m);
        let sortie = x.face.sortie;
        if let Some(x) = &mut self.extrusion {
            x.couches = n;
        }
        self.message = texte_extrusion(sortie, n);
        true
    }

    /// **Le bouton relâché pendant une extrusion** — la règle du tirage : une
    /// face qui n'a pas bougé RESTE en main (le clic-déplacer-clic de
    /// SketchUp), des chiffres tapés décident à la place de la souris.
    pub fn relacher_extrusion(&mut self) -> Option<Commande> {
        let x = self.extrusion.as_ref()?;
        if x.couches == 0 && self.saisie.vide() {
            self.message = format!(
                "face {} en main — déplacer puis cliquer, ou taper un nombre de couches puis Entrée",
                x.face.sortie.nom()
            );
            return None;
        }
        if !self.saisie.vide() {
            return None;
        }
        self.lacher_extrusion()
    }

    /// **Le nombre de couches TAPÉ** : exactement tant, du côté où l'on
    /// emmène la face — reculée si on la recule.
    pub fn finir_extrusion_tapee(&mut self) -> Option<Commande> {
        let x = self.extrusion.as_ref()?;
        let Some(n) = self.saisie.valeur() else {
            self.message = "des couches se comptent à partir de 1".into();
            self.saisie = gestes::Saisie::default();
            return None;
        };
        self.saisie = gestes::Saisie::default();
        let n = i32::try_from(n)
            .unwrap_or(i32::MAX)
            .min(tf_ops::extrusion::COUCHES_MAX);
        let couches = if x.couches < 0 { -n } else { n };
        if let Some(x) = &mut self.extrusion {
            x.couches = couches;
        }
        self.lacher_extrusion()
    }

    /// Lâche l'extrusion, et rend l'opération à envoyer.
    pub fn lacher_extrusion(&mut self) -> Option<Commande> {
        let x = self.extrusion.take()?;
        self.saisie = gestes::Saisie::default();
        if x.couches == 0 {
            self.message = "rien à extruder : la face n'a pas bougé".into();
            return None;
        }
        self.demande_extrusion(&x.face, x.couches)
    }

    /// **Le clic droit de l'outil Extruder** : abandonne l'extrusion en
    /// main ; sinon fait avancer la face survolée d'UNE couche — Ctrl : la
    /// fait reculer d'une. Le geste rapide d'Axiom, pour les retouches.
    pub fn clic_droit_extruder(&mut self, ctrl: bool) -> Option<Commande> {
        if self.extrusion.is_some() {
            self.abandonner();
            return None;
        }
        let Some(f) = self.face_survolee.clone() else {
            self.message = "aucune face sous le curseur — viser un mur, un sol, un toit".into();
            return None;
        };
        self.demande_extrusion(&f, if ctrl { -1 } else { 1 })
    }

    /// **La commande qui fait avancer (ou reculer) une face** : l'opération
    /// « extruder » du catalogue, la face pour FORME — c'est elle, et pas sa
    /// boîte, qui avance.
    pub fn demande_extrusion(&mut self, face: &FaceVisee, couches: i32) -> Option<Commande> {
        let sel = face.cases.bornes()?;
        let mut params = Params::new();
        params.poser("direction", Valeur::Direction(face.sortie));
        params.poser("couches", Valeur::Entier(couches as i64));
        // Le monde va changer sous elle : la relire au retour.
        self.face_survolee = None;
        self.message = texte_extrusion(face.sortie, couches);
        self.symetriser(Some(Commande::Appliquer {
            op: "extruder",
            params,
            sel,
            forme: Forme::Cases(face.cases.clone()),
            compter: self.compter,
            seed: self.seed,
        }))
    }

    /// **Change de mode.** Un tirage en cours se lâche — la poignée suivrait
    /// sinon la souris en Édition, où les clics posent des coins. Un tracé,
    /// lui, attend : il n'écrit rien tant qu'il n'est pas fini, et on le
    /// retrouve en revenant.
    pub fn choisir_mode(&mut self, m: Mode) {
        if self.mode == m {
            return;
        }
        // Ce que la souris ou le clavier TENAIENT ne passe pas d'un mode à
        // l'autre : un tirage rend la sélection de départ, une face tirée se
        // rouvre — ses points attendent, comme ceux d'un tracé.
        self.lacher_les_gestes();
        // **Chaque mode retrouve ce qu'il avait en main**, et RIEN ne se
        // lâche d'autre : revenir au Dessin rend le mur qu'on traçait, ses
        // points compris ; revenir au Monde rend le pinceau, les nœuds du
        // chemin — ou l'outil de sélection.
        match self.mode {
            Mode::Conception => self.dernier_outil_dessin = self.outil,
            Mode::Edition => self.dernier_outil_monde = self.main_au_monde.then_some(self.outil),
        }
        self.mode = m;
        match m {
            Mode::Conception => {
                self.outil = self.dernier_outil_dessin;
                self.allumer_le_plan_pour(self.outil);
            }
            Mode::Edition => match self.dernier_outil_monde {
                Some(o) => {
                    self.outil = o;
                    self.main_au_monde = true;
                }
                None => self.main_au_monde = false,
            },
        }
    }

    /// **La palette de l'écran** : celle du thème, dans le mode — l'accent
    /// du mode compris. Ce que l'interface lit, jamais `habit.palette()`
    /// seul, qui donnerait au Dessin l'accent du Monde.
    pub fn palette(&self) -> crate::habit::Palette {
        self.habit.palette_du_mode(self.mode)
    }

    /// **Montrer le navigateur de projet** : il range ce que le DESSIN
    /// construit — niveaux, types et leurs éléments, composants, notes —,
    /// donc on y passe. La demande tient jusqu'à ce que sa section soit à
    /// l'écran (`interface::amener_jusqu_ici`).
    pub fn montrer_le_projet(&mut self) {
        self.choisir_mode(Mode::Conception);
        self.montrer_projet = true;
    }

    /// **Montrer la bibliothèque de plans**, celle d'Axiom : au MONDE.
    pub fn montrer_la_bibliotheque(&mut self) {
        self.choisir_mode(Mode::Edition);
        self.plans.montrer = true;
    }

    /// **L'outil qui tient la souris**, s'il y en a un : en Dessin, l'outil
    /// choisi ; au Monde, l'outil choisi si la main en tient un, sinon
    /// `None` — c'est alors un outil de SÉLECTION (`outil_selection`) qui
    /// décide des clics. La seule question qu'on pose pour savoir quel
    /// geste fait un clic, quel aperçu se montre, quelle fiche s'ouvre.
    pub fn outil_en_main(&self) -> Option<Outil> {
        match self.mode {
            Mode::Conception => Some(self.outil),
            Mode::Edition => self.main_au_monde.then_some(self.outil),
        }
    }

    /// La main tient-elle cet outil ?
    pub fn tient(&self, o: Outil) -> bool {
        self.outil_en_main() == Some(o)
    }

    /// La commande qu'un « Appliquer » enverrait, ou rien si la sélection
    /// manque.
    ///
    /// **Ici et pas dans le dessin de l'interface** : une commande construite
    /// au milieu d'un bouton est une commande qu'aucun test ne voit passer, et
    /// c'est là que les réglages se perdent — la forme, la graine et le
    /// comptage y étaient câblés en dur.
    pub fn demande_operation(&self) -> Option<crate::moteur::Commande> {
        let sel = self.selection.boite()?;
        let d = self.atelier.descripteur();
        Some(crate::moteur::Commande::Appliquer {
            op: self.atelier.op(),
            params: self.atelier.params.clone(),
            sel,
            // Une opération qui n'accepte pas de forme n'en reçoit pas : le
            // catalogue le DIT (`cout.forme`), et lui en passer une quand
            // même ferait `//move` déplacer une sphère de son contenu.
            forme: self.forme_de_la_selection(&sel, d.cout.forme),
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// **Pose un bloc là où l'inférence le désigne.**
    ///
    /// C'est le geste qui rend l'accrochage ATTEIGNABLE : il était écrit,
    /// testé, affiché dans le panneau — et aucun outil ne s'en servait.
    /// « Déclaré, branché, testé — et inatteignable », dans sa forme la plus
    /// discrète : la pièce marche, personne ne l'appelle.
    ///
    /// La case est celle d'AVANT — on pose devant le mur, pas dedans — et
    /// l'accrochage l'a déjà corrigée axe par axe, l'axe de la face resté
    /// verrouillé.
    pub fn poser_un_bloc(&mut self) -> Option<crate::moteur::Commande> {
        let p = self.point_de_pose()?;
        let c = self.commande_une_case(p, self.bloc_tirage.clone());
        self.symetriser(c)
    }

    /// Casse le bloc VISÉ — celui qui a arrêté le rayon, pas celui d'avant.
    ///
    /// Poser et casser ne visent pas la même case : un rayon touche une FACE,
    /// donc un plan ENTRE deux cases. C'est le piège d'`ExeWorldEdit` que
    /// `viser` existe pour fermer, et il se refermerait ici si l'un des deux
    /// gestes prenait la case de l'autre.
    pub fn casser_un_bloc(&mut self) -> Option<crate::moteur::Commande> {
        // Sous le plan de référence, il n'y a que de l'air : envoyer une
        // opération pour l'écrire ferait un aller-retour au moteur pour rien.
        if self.vise.sur_le_plan {
            self.message = "rien à casser : c'est le plan de référence".into();
            return None;
        }
        let case = self.vise.case?;
        let c = self.commande_une_case(case, "minecraft:air".to_string());
        self.symetriser(c)
    }

    /// Une opération sur UNE case. Elle ne paie que sa portée — c'est
    /// l'invariant n° 8, à sa plus petite échelle.
    fn commande_une_case(&self, p: BlockPos, bloc: String) -> Option<crate::moteur::Commande> {
        let mut params = Params::new();
        params.poser("bloc", Valeur::Texte(bloc));
        Some(crate::moteur::Commande::Appliquer {
            op: "poser",
            params,
            sel: tf_world::coords::BBox::single(p),
            forme: tf_ops::Forme::Boite,
            // Un bloc : le compte ne coûte rien et il RENSEIGNE — zéro dit
            // « c'était déjà ça », ce qui n'est pas une panne.
            compter: true,
            seed: self.seed,
        })
    }

    // ── la sélection en cases ───────────────────────────────────────────────

    /// **La forme qu'une opération reçoit** : les CASES si la sélection en
    /// est, sinon le volume choisi — et la seule boîte pour une opération qui
    /// ne prend pas de forme (`cout.forme`) : lui en passer une ferait
    /// `//move` déplacer une sphère de son contenu.
    pub fn forme_de_la_selection(&self, sel: &BBox, accepte: bool) -> Forme {
        if !accepte {
            return Forme::Boite;
        }
        match &self.cases {
            Some(e) => Forme::Cases(e.clone()),
            None => self.volume.forme(sel, self.creux),
        }
    }

    /// **La sélection devient ces cases.** Vide, il n'y a plus de sélection.
    ///
    /// Une forme qui remplit EXACTEMENT sa boîte redevient une boîte : elle
    /// en a tous les gestes (le pousser-tirer, les coins), et rien ne la
    /// distinguerait à l'écran d'une boîte qui ne se laisse pas tirer.
    pub fn poser_cases(&mut self, e: Option<Ensemble>) {
        self.tirage = None;
        let Some((e, b)) = e.and_then(|e| e.bornes().map(|b| (e, b))) else {
            self.cases = None;
            self.contour_cases = None;
            self.selection.vider();
            return;
        };
        if u128::from(e.len()) == b.volume() {
            self.cases = None;
            self.contour_cases = None;
        } else {
            self.contour_cases = e.aretes(ARETES_SELECTION).map(Arc::new);
            self.cases = Some(Arc::new(e));
        }
        self.selection.poser_coin1(b.min);
        self.selection.poser_coin2(b.max);
    }

    /// **Combine des cases neuves à la sélection**, selon la règle de tous
    /// les logiciels de dessin.
    ///
    /// Une sélection en BOÎTE se combine aussi — on l'agrandit d'une
    /// baguette, on y creuse au pinceau — tant qu'elle tient dans le plafond
    /// commun. Au-delà, on refuse en le disant : matérialiser une région
    /// entière pour lui ajouter trois blocs figerait la fenêtre.
    ///
    /// Rend faux sur ce refus, que le message explique : l'appelant ne doit
    /// pas l'écraser par un compte qui laisserait croire que ça a marché.
    pub fn combiner(&mut self, neuf: Ensemble, c: Combinaison) -> bool {
        let avant = match (&self.cases, self.selection.boite()) {
            (Some(e), _) => Some(Ensemble::clone(e)),
            (None, Some(b)) if c != Combinaison::Remplacer => match gestes::boite_en_cases(&b) {
                Some(e) => Some(e),
                None => {
                    self.message = "la sélection en boîte est trop grande pour se combiner à \
                                    des cases — la réduire, ou repartir d'un clic sans Ctrl"
                        .into();
                    return false;
                }
            },
            _ => None,
        };
        self.poser_cases(c.appliquer(avant.as_ref(), neuf));
        true
    }

    /// **Le fil a rendu une sélection** — la baguette.
    pub fn recevoir_selection(&mut self, cases: Ensemble, c: Combinaison, texte: &str) {
        if !self.combiner(cases, c) {
            return;
        }
        let total = self.compte_de_la_selection();
        self.message = format!("baguette ({}) : {texte} · {total}", c.nom());
    }

    /// Ce que la sélection compte, en une phrase.
    fn compte_de_la_selection(&self) -> String {
        match (&self.cases, self.selection.boite()) {
            (Some(e), _) => format!("{} case(s) sélectionnée(s)", e.len()),
            (None, Some(b)) => format!("{} case(s) sélectionnée(s), en boîte", b.volume()),
            (None, None) => "plus rien de sélectionné".into(),
        }
    }

    // ── le lasso ────────────────────────────────────────────────────────────

    /// **Le lasso commence** au clic, là où est la souris (pixels physiques).
    pub fn commencer_lasso(&mut self, p: [f32; 2], c: Combinaison) {
        self.lasso = Some(crate::lasso::Lasso::new(p, c));
        self.message = format!("lasso ({}) : entourer, bouton tenu, puis relâcher", c.nom());
    }

    /// La souris bouge pendant le lasso.
    pub fn prolonger_lasso(&mut self, p: [f32; 2]) {
        if let Some(l) = &mut self.lasso {
            l.ajouter(p);
        }
    }

    /// **Le lasso se referme** au relâchement : ce qu'il entoure ET qu'on
    /// VOIT devient la sélection, combiné selon le bouton du départ.
    ///
    /// `plein` dit si une case peut être prise — la coque le tire de la
    /// scène (`Monde::plein`). La COUPE s'y ajoute ici, comme pour la visée :
    /// en plan, on entoure ce que l'image montre, pas le plafond qu'elle a
    /// retiré.
    pub fn finir_lasso(
        &mut self,
        camera: &tf_render::Camera,
        taille: [u32; 2],
        plein: &dyn Fn([i32; 3]) -> bool,
        emprise: Option<crate::lasso::Emprise>,
    ) -> bool {
        let Some(l) = self.lasso.take() else {
            return false;
        };
        let coupe = camera.coupe;
        let visible = rencontre(coupe, plein);
        // De l'autre côté de la coupe, rien n'est visible : l'emprise s'y
        // arrête, et une colonne vue en plan ne traverse plus ce qui est
        // tranché.
        let emprise = emprise.map(|(min, max)| match coupe {
            Some(c) => c.resserrer(min, max),
            None => (min, max),
        });
        let r = crate::lasso::relever(
            &l.points,
            camera,
            taille,
            self.reglage_lasso.profondeur,
            &visible,
            emprise,
        );
        if r.cases.is_empty() {
            self.message = if crate::lasso::aire(&l.points) < 1.0 {
                "lasso trop petit : entourer ce qu'on veut prendre, bouton tenu".into()
            } else {
                "rien de plein sous le lasso".into()
            };
            return false;
        }
        let pris = r.cases.len();
        if !self.combiner(r.cases, l.combinaison) {
            return false;
        }
        let cout = if r.par_colonnes {
            format!("{} colonne(s)", r.rayons)
        } else {
            format!("{} rayon(s), semés tous les {:.0} px", r.rayons, r.pas)
        };
        self.message = format!(
            "lasso ({}) : {pris} case(s) vue(s) · {} · {cout}{}",
            l.combinaison.nom(),
            self.compte_de_la_selection(),
            if r.tronque {
                " — TRONQUÉ : le contour couvrait trop, la sélection est partielle"
            } else {
                ""
            }
        );
        true
    }

    /// La hauteur du monde ouvert, d'après son `DataVersion` — 1.18.2 quand
    /// il ne le dit pas, la version que ce projet sert d'abord.
    pub fn hauteur_du_monde(&self) -> Height {
        match self.echanges.version_monde {
            Some(v) if v < DV_HAUTEUR_MODERNE => Height::ANCIENNE,
            _ => Height::MODERNE,
        }
    }

    /// **Le clic de baguette**, sur le bloc visé. Le plan de référence n'est
    /// pas un bloc : la baguette prend ce qui est BÂTI.
    pub fn demande_baguette(&mut self, c: Combinaison) -> Option<Commande> {
        let Some(depart) = self.vise.case.filter(|_| !self.vise.sur_le_plan) else {
            self.message = "baguette : aucun bloc sous le curseur".into();
            return None;
        };
        Some(Commande::Baguette {
            depart,
            reglage: self.reglage_baguette,
            hauteur: self.hauteur_du_monde(),
            combinaison: c,
        })
    }

    /// La combinaison d'un trait de SÉLECTION : gauche ajoute à une sélection
    /// déjà peinte et remplace une boîte — une boîte n'a pas été peinte, et
    /// la compléter au pinceau surprendrait —, Ctrl force l'ajout, droit
    /// retire.
    pub fn combinaison_du_pinceau(&self, ctrl: bool, droit: bool) -> Combinaison {
        if droit {
            Combinaison::Retirer
        } else if ctrl || self.cases.is_some() {
            Combinaison::Ajouter
        } else {
            Combinaison::Remplacer
        }
    }

    // ── les traits de pinceau ───────────────────────────────────────────────

    /// **Commence un trait** sur la case visée. Rend faux quand rien n'est
    /// visé — un clic dans le ciel ne commence pas un trait fantôme.
    ///
    /// Peindre ne commence pas sur le plan de référence : il n'y a rien de
    /// bâti à repeindre, et le trait n'écrirait rien.
    pub fn commencer_trait(&mut self, but: But, droit: bool) -> bool {
        if self.trait_en_cours.is_some() {
            return false;
        }
        let Some(c) = self.case_du_trait(&but) else {
            if self.vise.case.is_some() && self.vise.sur_le_plan {
                match &but {
                    But::Peinture { .. } => {
                        self.message =
                            "le pinceau peint ce qui est bâti — rien sous le curseur".into();
                    }
                    But::Degrade { .. } => {
                        self.message =
                            "le dégradé peint ce qui est bâti — rien sous le curseur".into();
                    }
                    But::Bruit { .. } => {
                        self.message =
                            "le bruit peint ce qui est bâti — rien sous le curseur".into();
                    }
                    But::Sculpture {
                        geste:
                            g @ (Sculpture::Creuser | Sculpture::Lisser | Sculpture::LisserFormes),
                        ..
                    } => {
                        self.message = format!("rien à {} : c'est le plan de référence", g.nom());
                    }
                    But::Relief(GesteRelief::Pente { .. }) => {
                        self.message =
                            "la pente travaille le terrain — rien sous le curseur".into();
                    }
                    But::Relief(_) => {
                        self.message =
                            "le relief travaille le terrain — rien sous le curseur".into();
                    }
                    But::Selection(_) | But::Sculpture { .. } => {}
                }
            }
            return false;
        };
        let mut t = TraitEnCours::new(self.pinceau, but, droit);
        t.trait_.ajouter(c);
        t.rafraichir_apercu();
        self.trait_en_cours = Some(t);
        true
    }

    /// **Prolonge le trait** jusqu'à la case visée — appelé à chaque image,
    /// après `relever_vise`. Le trait RELIE les positions : la souris n'en
    /// envoie qu'une poignée par seconde, et un pinceau qui n'interpole pas
    /// est un tampon.
    pub fn prolonger_trait(&mut self) {
        let Some(c) = self
            .trait_en_cours
            .as_ref()
            .and_then(|t| self.case_du_trait(&t.but))
        else {
            return;
        };
        let Some(t) = &mut self.trait_en_cours else {
            return;
        };
        let plein = t.trait_.plein();
        t.trait_.ajouter(c);
        t.rafraichir_apercu();
        if t.trait_.plein() && !plein {
            self.message =
                "trait plein : le plafond de mémoire est atteint — lâcher, puis repartir".into();
        }
    }

    /// **Lâche le trait** du bouton `droit` (ou gauche) : une sélection se
    /// combine sur place, une peinture part au moteur — UNE opération pour
    /// tout le trait, donc un seul Ctrl+Z pour le défaire.
    pub fn finir_trait(&mut self, droit: bool) -> Option<Commande> {
        if !self
            .trait_en_cours
            .as_ref()
            .is_some_and(|t| t.droit == droit)
        {
            return None;
        }
        let t = self.trait_en_cours.take()?;
        let cases = t.trait_.fin();
        let c = match t.but {
            But::Selection(c) => {
                let n = cases.len();
                if self.combiner(cases, c) {
                    self.message = format!("pinceau ({}) : {n} case(s)", c.nom());
                }
                None
            }
            But::Peinture { bloc } => {
                let sel = cases.bornes()?;
                let mut params = Params::new();
                params.poser("bloc", Valeur::Texte(bloc));
                if self.peinture_en_formes {
                    params.poser(catalogue::GARDER_LES_FORMES.nom, Valeur::texte("oui"));
                }
                Some(Commande::Appliquer {
                    op: "peindre",
                    params,
                    sel,
                    forme: Forme::cases(cases),
                    compter: self.compter,
                    seed: self.seed,
                })
            }
            But::Sculpture { geste, bloc } => {
                let sel = cases.bornes()?;
                let params = match geste {
                    Sculpture::Ajouter => {
                        let mut p = Params::new();
                        p.poser("bloc", Valeur::Texte(bloc));
                        p
                    }
                    Sculpture::Creuser => {
                        let mut p = Params::new();
                        p.poser("bloc", Valeur::texte("minecraft:air"));
                        p
                    }
                    Sculpture::Lisser => self.lissage.clone(),
                    Sculpture::LisserFormes => self.lissage_formes.clone(),
                };
                Some(Commande::Sculpter {
                    geste,
                    params,
                    sel,
                    forme: Forme::cases(cases),
                    compter: self.compter,
                    seed: self.seed,
                })
            }
            But::Degrade { depuis, vers } => {
                let sel = cases.bornes()?;
                Some(Commande::Appliquer {
                    op: "degrade",
                    params: self.degrade.params_entre(depuis, vers),
                    sel,
                    forme: Forme::cases(cases),
                    compter: self.compter,
                    seed: self.seed,
                })
            }
            But::Bruit { params } => {
                let sel = cases.bornes()?;
                Some(Commande::Appliquer {
                    op: "bruit",
                    params,
                    sel,
                    forme: Forme::cases(cases),
                    compter: self.compter,
                    seed: self.seed,
                })
            }
            // Le relief LIT plus haut et plus bas que ses cases : la boîte
            // est celle que ses hauteurs demandent, la forme reste le trait.
            But::Relief(geste) => {
                let sel = geste.boite(cases.bornes()?, self.hauteur_du_monde());
                Some(Commande::Geste {
                    libelle: geste.libelle().into(),
                    op: geste.op(),
                    params: self.params_du_relief(geste),
                    trace: crate::moteur::Trace::Donnee {
                        sel,
                        forme: Forme::cases(cases),
                    },
                    compter: self.compter,
                    seed: self.seed,
                })
            }
        };
        // Une sélection a déjà rendu `None` : seuls les traits qui ÉCRIVENT
        // se répètent.
        self.symetriser(c)
    }

    /// **La case qu'un trait suit**, s'il en suit une. Celle qu'on casserait
    /// — sauf pour AJOUTER, qui suit celle où l'on POSERAIT : la matière
    /// avance devant la surface visée, et dans un monde vide elle naît sur le
    /// plan de référence. Sans l'accrochage : un pinceau qui sauterait vers
    /// un alignement ne suivrait plus la main.
    ///
    /// Ce qui travaille ce qui est BÂTI — peindre, creuser, lisser — ne suit
    /// rien sur le plan : il n'y a rien sous lui. Sélectionner, si : c'est un
    /// sol de travail.
    fn case_du_trait(&self, but: &But) -> Option<BlockPos> {
        match but {
            But::Selection(_) => self.vise.case,
            But::Sculpture {
                geste: Sculpture::Ajouter,
                ..
            } => self.vise.pose,
            But::Peinture { .. }
            | But::Degrade { .. }
            | But::Bruit { .. }
            | But::Relief(_)
            | But::Sculpture { .. } => self.vise.case.filter(|_| !self.vise.sur_le_plan),
        }
    }

    /// **Commence un trait de SCULPTURE** : droit creuse, Ctrl + gauche
    /// lisse, gauche ajoute le bloc en main. Ctrl et non Maj : Maj fait
    /// descendre le vol, et lisser en tombant ne sert à personne.
    pub fn commencer_sculpture(&mut self, ctrl: bool, droit: bool) -> bool {
        let geste = if droit {
            Sculpture::Creuser
        } else if ctrl && self.sculpture_en_formes {
            Sculpture::LisserFormes
        } else if ctrl {
            Sculpture::Lisser
        } else {
            Sculpture::Ajouter
        };
        let bloc = self.bloc_tirage.clone();
        self.commencer_trait(But::Sculpture { geste, bloc }, droit)
    }

    // ── le relief ───────────────────────────────────────────────────────────

    /// **Commence un trait de RELIEF** : gauche ÉLÈVE le terrain de la
    /// hauteur de la fiche, droit l'ABAISSE d'autant, Ctrl + gauche
    /// l'APLANIT à la hauteur de la case pressée — figée à la pression, et
    /// gardée dans la fiche pour « Aplanir la sélection ». Ctrl et non Maj :
    /// Maj fait descendre le vol.
    ///
    /// Une hauteur nulle ne commence rien : un trait qui ne bouge rien se
    /// lit « l'outil ne marche pas ».
    pub fn commencer_relief(&mut self, ctrl: bool, droit: bool) -> bool {
        let geste = if ctrl && !droit {
            // La hauteur PRESSÉE. Sur le plan de référence, `commencer_trait`
            // refuse — et dit pourquoi ; dans le ciel, il n'y a rien à dire.
            let Some(c) = self.vise.case else {
                return false;
            };
            GesteRelief::Aplanir(c.y)
        } else {
            let h = self.relief.hauteur();
            if h == 0 {
                self.message =
                    "relief : une hauteur de 0 ne bouge rien — la régler dans la fiche".into();
                return false;
            }
            GesteRelief::Elever(if droit { -h } else { h })
        };
        if !self.commencer_trait(But::Relief(geste), droit) {
            return false;
        }
        if let GesteRelief::Aplanir(y) = geste {
            self.relief
                .params
                .poser("niveau", Valeur::Entier(i64::from(y)));
            self.message = format!("aplanir à y = {y}");
        }
        true
    }

    /// Les paramètres d'un geste de relief : la fiche de SON outil, et ses
    /// hauteurs à lui.
    fn params_du_relief(&self, geste: GesteRelief) -> Params {
        match geste {
            GesteRelief::Elever(d) => self.relief.params_elever(d),
            GesteRelief::Aplanir(y) => self.relief.params_aplanir(y),
            GesteRelief::Pente { depuis, vers } => self.pente.params_entre(depuis, vers),
        }
    }

    /// **« Élever, abaisser, aplanir la sélection »** : le geste du relief
    /// sur TOUTE la sélection, sa forme comprise, sans pinceau. C'est la
    /// sélection qui borne ce qui se lit : une surface au-dessus d'elle ne
    /// bouge pas, et rien ne monte plus haut qu'elle. `Elever` prend la
    /// hauteur qu'on lui passe — la fiche, ou son opposée.
    pub fn demande_relief(&mut self, geste: GesteRelief) -> Option<Commande> {
        if geste == GesteRelief::Elever(0) {
            self.message =
                "relief : une hauteur de 0 ne bouge rien — la régler dans la fiche".into();
            return None;
        }
        let Some(sel) = self.selection.boite() else {
            self.message = format!("{} : aucune sélection", geste.libelle_selection());
            return None;
        };
        // Le catalogue dit si l'opération prend une forme : c'est lui qu'on
        // lit, pas une constante recopiée ici.
        let accepte = catalogue::descripteur(geste.op()).is_some_and(|d| d.cout.forme);
        Some(Commande::Geste {
            libelle: geste.libelle_selection().into(),
            op: geste.op(),
            params: self.params_du_relief(geste),
            trace: crate::moteur::Trace::Donnee {
                sel,
                forme: self.forme_de_la_selection(&sel, accepte),
            },
            compter: self.compter,
            seed: self.seed,
        })
    }

    // ── la pente ────────────────────────────────────────────────────────────

    /// **Un clic de l'outil Pente** — les gestes du dégradé, sur le
    /// terrain : gauche pose le DÉPART s'il manque ; sinon il pose
    /// l'ARRIVÉE là où il presse — sauf si elle est tenue — et commence un
    /// trait qui met en pente ce qu'il touche. Ctrl + gauche (re)pose le
    /// départ, Ctrl + droit pose l'arrivée et la TIENT, droit seul oublie
    /// les deux.
    ///
    /// Les points sont des cases de SURFACE : la pente donne au terrain la
    /// hauteur de chacune, là où elle est.
    ///
    /// Rend vrai quand un trait a commencé.
    pub fn cliquer_pente(&mut self, ctrl: bool, droit: bool) -> bool {
        if !ctrl && droit {
            self.oublier_pente();
            return false;
        }
        if ctrl {
            let Some(c) = self.vise.case else {
                self.message = "pente : rien sous le curseur".into();
                return false;
            };
            if droit {
                self.pente.arrivee = Some(c);
                self.pente.tenue = true;
                self.message = format!(
                    "arrivée tenue en {} — les traits ne la déplacent plus (droit : l'oublier)",
                    texte_de_case(c)
                );
            } else {
                self.pente.depart = Some(c);
                self.message = format!("départ en {}", texte_de_case(c));
            }
            return false;
        }
        let Some(depuis) = self.pente.depart else {
            let Some(c) = self.vise.case else {
                self.message = "pente : rien sous le curseur".into();
                return false;
            };
            self.pente.depart = Some(c);
            self.message = format!(
                "départ en {} — gauche : mettre en pente, l'arrivée se pose là où le trait \
                 commence",
                texte_de_case(c)
            );
            return false;
        };
        // L'arrivée est là où le trait commence : sur le terrain, comme le
        // trait lui-même.
        let vers = if self.pente.tenue {
            self.pente.arrivee
        } else {
            self.vise.case.filter(|_| !self.vise.sur_le_plan)
        };
        let Some(vers) = vers else {
            self.message = "la pente travaille le terrain — rien sous le curseur".into();
            return false;
        };
        // Ce que le moteur refuserait se refuse ICI, avec ses mots : un trait
        // qui part pour rien n'est pas un trait.
        if let Err(m) = self.pente.verifier(depuis, vers) {
            self.message = m;
            return false;
        }
        // Tenue, `vers` EST l'arrivée : la reposer ne la déplace pas.
        self.pente.arrivee = Some(vers);
        self.commencer_trait(But::Relief(GesteRelief::Pente { depuis, vers }), false)
    }

    /// Oublie les deux points de la pente — et la tenue de l'arrivée.
    pub fn oublier_pente(&mut self) {
        let avait = self.pente.depart.is_some() || self.pente.arrivee.is_some();
        self.pente.depart = None;
        self.pente.arrivee = None;
        self.pente.tenue = false;
        if avait {
            self.message = "points de la pente oubliés".into();
        }
    }

    /// **« Appliquer à la sélection »** : la pente réglée sur TOUTE la
    /// sélection, sa forme comprise, sans pinceau. Il faut les deux points.
    pub fn demande_pente(&mut self) -> Option<Commande> {
        let (Some(depuis), Some(vers)) = (self.pente.depart, self.pente.arrivee) else {
            self.message =
                "pente : poser le départ (gauche) et l'arrivée (Ctrl + droit) d'abord".into();
            return None;
        };
        if let Err(m) = self.pente.verifier(depuis, vers) {
            self.message = m;
            return None;
        }
        self.demande_relief(GesteRelief::Pente { depuis, vers })
    }

    /// **Ce que l'aperçu de la pente trace** : du départ à l'arrivée — au
    /// curseur tant qu'aucun trait ne l'a posée et qu'elle n'est pas tenue.
    /// `None` hors de l'outil ou sans départ.
    pub fn apercu_pente(&self) -> Option<ApercuPente> {
        if !self.tient(Outil::Pente) {
            return None;
        }
        let (depart, arrivee, posee) = match self.trait_en_cours.as_ref().map(|t| &t.but) {
            Some(But::Relief(GesteRelief::Pente { depuis, vers })) => (*depuis, *vers, true),
            _ => {
                let depart = self.pente.depart?;
                match (self.pente.tenue, self.pente.arrivee) {
                    (true, Some(a)) => (depart, a, true),
                    _ => (depart, self.vise.case.unwrap_or(depart), false),
                }
            }
        };
        Some(ApercuPente {
            depart,
            arrivee,
            posee,
            cone: self.pente.cone(),
        })
    }

    // ── les champs de position, et les opérations autour d'un axe ─────────

    /// Ce que les boutons d'un champ de position y mettraient.
    pub fn points_proposes(&self) -> PointsProposes {
        let milieu = |a: i32, b: i32| (i64::from(a) + i64::from(b)).div_euclid(2) as i32;
        PointsProposes {
            case_visee: self.vise.case.map(|c| [c.x, c.y, c.z]),
            centre: self.selection.boite().map(|b| {
                [
                    milieu(b.min.x, b.max.x),
                    milieu(b.min.y, b.max.y),
                    milieu(b.min.z, b.max.z),
                ]
            }),
        }
    }

    /// **L'opération autour d'un axe que l'atelier appliquerait** — réseau,
    /// révolution ou torsion —, et la sélection qu'elle prendrait : ce que
    /// la vue en montre. Lue par le CATALOGUE, comme le moteur la lira — un
    /// sens tapé de travers ou un nombre hors des bornes compris : l'aperçu
    /// ne peut pas montrer une autre opération que celle qui partirait.
    ///
    /// Le tri se fait sur le NOM, avant de construire : la vue redemande
    /// l'aperçu à chaque image, et construire un bruit mesure sa répartition
    /// sur trente-deux mille points.
    pub fn apercu_axe(&self) -> Option<(catalogue::Composee, BBox)> {
        if !matches!(self.atelier.op(), "reseau" | "revolution" | "torsion") {
            return None;
        }
        let sel = self.selection.boite()?;
        let t = catalogue::construire(
            self.atelier.op(),
            &self.atelier.params,
            &mut tf_anvil::Interner::new(),
        );
        match t {
            Ok(catalogue::Travail::Composee(c)) => Some((c, sel)),
            _ => None,
        }
    }

    // ── le dégradé ──────────────────────────────────────────────────────────

    /// **Un clic de l'outil Dégradé.** Gauche pose le DÉPART s'il manque ;
    /// sinon il pose l'ARRIVÉE là où il presse — sauf si elle est tenue — et
    /// commence un trait : c'est le geste d'Axiom, où l'on peint en partant
    /// de l'arrivée. Ctrl + gauche (re)pose le départ, Ctrl + droit pose
    /// l'arrivée et la TIENT — les traits ne la déplacent plus —, droit seul
    /// oublie les deux. Ctrl et non Maj : Maj fait descendre le vol.
    ///
    /// Rend vrai quand un trait a commencé.
    pub fn cliquer_degrade(&mut self, ctrl: bool, droit: bool) -> bool {
        if !ctrl && droit {
            self.oublier_degrade();
            return false;
        }
        if ctrl {
            let Some(c) = self.vise.case else {
                self.message = "dégradé : rien sous le curseur".into();
                return false;
            };
            if droit {
                self.degrade.arrivee = Some(c);
                self.degrade.tenue = true;
                self.message = format!(
                    "arrivée tenue en {} — les traits ne la déplacent plus (droit : l'oublier)",
                    texte_de_case(c)
                );
            } else {
                self.degrade.depart = Some(c);
                self.message = format!("départ en {}", texte_de_case(c));
            }
            return false;
        }
        let Some(depuis) = self.degrade.depart else {
            let Some(c) = self.vise.case else {
                self.message = "dégradé : rien sous le curseur".into();
                return false;
            };
            self.degrade.depart = Some(c);
            self.message = format!(
                "départ en {} — gauche : peindre, l'arrivée se pose là où le trait commence",
                texte_de_case(c)
            );
            return false;
        };
        // L'arrivée est là où le trait commence : sur ce qui est BÂTI, comme
        // le trait lui-même.
        let vers = if self.degrade.tenue {
            self.degrade.arrivee
        } else {
            self.vise.case.filter(|_| !self.vise.sur_le_plan)
        };
        let Some(vers) = vers else {
            if self.vise.case.is_some() {
                self.message = "le dégradé peint ce qui est bâti — rien sous le curseur".into();
            }
            return false;
        };
        // Ce que le moteur refuserait se refuse ICI, avec ses mots : un trait
        // qui part pour rien n'est pas un trait.
        if !self.degrade_pret(depuis, vers) {
            return false;
        }
        if !self.degrade.tenue {
            self.degrade.arrivee = Some(vers);
        }
        self.commencer_trait(But::Degrade { depuis, vers }, false)
    }

    /// Le dégradé entre ces deux points peut-il partir ? Sinon, le message
    /// dit pourquoi — avec les mots du moteur, ou « aucun bloc » : un
    /// dégradé vide est VALIDE pour le moteur (il ne touche à rien), mais un
    /// trait qui ne fait rien se lit « l'outil ne marche pas ».
    fn degrade_pret(&mut self, depuis: BlockPos, vers: BlockPos) -> bool {
        match self.degrade.compiler(depuis, vers) {
            Ok(d) if d.bandes().is_empty() => {
                self.message = "dégradé : aucun bloc — en ajouter dans la fiche".into();
                false
            }
            Ok(_) => true,
            Err(e) => {
                self.message = e;
                false
            }
        }
    }

    /// Oublie les deux points du dégradé — et la tenue de l'arrivée.
    pub fn oublier_degrade(&mut self) {
        let avait = self.degrade.depart.is_some() || self.degrade.arrivee.is_some();
        self.degrade.depart = None;
        self.degrade.arrivee = None;
        self.degrade.tenue = false;
        if avait {
            self.message = "points du dégradé oubliés".into();
        }
    }

    /// **« Appliquer à la sélection »** : le dégradé réglé sur TOUTE la
    /// sélection, sa forme comprise, sans pinceau — un mur entier d'un coup.
    /// Il faut les deux points.
    pub fn demande_degrade(&mut self) -> Option<Commande> {
        let (Some(depuis), Some(vers)) = (self.degrade.depart, self.degrade.arrivee) else {
            self.message =
                "dégradé : poser le départ (gauche) et l'arrivée (Ctrl + droit) d'abord".into();
            return None;
        };
        let Some(sel) = self.selection.boite() else {
            self.message = "dégradé : aucune sélection".into();
            return None;
        };
        if !self.degrade_pret(depuis, vers) {
            return None;
        }
        // Le catalogue dit si l'opération prend une forme : c'est lui qu'on
        // lit, pas une constante recopiée ici.
        let accepte = catalogue::descripteur("degrade").is_some_and(|d| d.cout.forme);
        Some(Commande::Appliquer {
            op: "degrade",
            params: self.degrade.params_entre(depuis, vers),
            sel,
            forme: self.forme_de_la_selection(&sel, accepte),
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// **Ce que l'aperçu du dégradé trace** : du départ à l'arrivée — au
    /// curseur tant qu'aucun trait ne l'a posée et qu'elle n'est pas tenue —,
    /// et où commence chaque bande. `None` hors de l'outil ou sans départ.
    pub fn apercu_degrade(&self) -> Option<ApercuDegrade> {
        if !self.tient(Outil::Degrade) {
            return None;
        }
        let (depart, arrivee, posee) = match self.trait_en_cours.as_ref().map(|t| &t.but) {
            Some(But::Degrade { depuis, vers }) => (*depuis, *vers, true),
            _ => {
                let depart = self.degrade.depart?;
                match (self.degrade.tenue, self.degrade.arrivee) {
                    (true, Some(a)) => (depart, a, true),
                    _ => match self.vise.case {
                        Some(c) => (depart, c, false),
                        None => (depart, depart, false),
                    },
                }
            }
        };
        let projete = if depart == arrivee {
            None
        } else {
            self.degrade.compiler(depart, arrivee).ok()
        };
        Some(ApercuDegrade {
            depart,
            arrivee,
            posee,
            sphere: projete
                .as_ref()
                .is_some_and(|d| d.forme() == tf_ops::FormeDegrade::Sphere),
            debuts: projete
                .filter(|d| !d.bandes().is_empty())
                .map(|d| d.compiler().debuts_de_bande())
                .unwrap_or_default(),
        })
    }

    // ── le bruit ────────────────────────────────────────────────────────────

    /// **Un clic de l'outil Bruit.** Gauche commence un trait qui peint le
    /// bruit réglé sur ce qui est bâti ; droit tire le motif SUIVANT — même
    /// champ, mêmes parts, un autre dessin — sans toucher à la graine du
    /// projet. Pendant un trait, le droit ne fait rien : le trait peint le
    /// motif qu'il avait à la pression.
    ///
    /// Rend vrai quand un trait a commencé.
    pub fn cliquer_bruit(&mut self, droit: bool) -> bool {
        if droit {
            if self.trait_en_cours.is_none() {
                let v = self.bruit.motif_suivant();
                self.message = format!("bruit : motif n° {v} — gauche pour le peindre");
            }
            return false;
        }
        if !self.bruit_pret() {
            return false;
        }
        let params = self.bruit.params.clone();
        self.commencer_trait(But::Bruit { params }, false)
    }

    /// Le bruit réglé peut-il partir ? Sinon, le message dit pourquoi — avec
    /// les mots du moteur, ou « aucun bloc » : un bruit vide est VALIDE pour
    /// le moteur (il ne touche à rien), mais un trait qui ne fait rien se lit
    /// « l'outil ne marche pas ».
    fn bruit_pret(&mut self) -> bool {
        let pret = match &self.bruit_compile() {
            Ok((t, _)) if t.bandes() == 0 => {
                Err("bruit : aucun bloc — en ajouter dans la fiche".into())
            }
            Ok(_) => Ok(()),
            Err(e) => Err(e.clone()),
        };
        match pret {
            Ok(()) => true,
            Err(m) => {
                self.message = m;
                false
            }
        }
    }

    /// **« Appliquer à la sélection »** : le bruit réglé sur TOUTE la
    /// sélection, sa forme comprise, sans pinceau.
    pub fn demande_bruit(&mut self) -> Option<Commande> {
        let Some(sel) = self.selection.boite() else {
            self.message = "bruit : aucune sélection".into();
            return None;
        };
        if !self.bruit_pret() {
            return None;
        }
        // Le catalogue dit si l'opération prend une forme : c'est lui qu'on
        // lit, pas une constante recopiée ici.
        let accepte = catalogue::descripteur("bruit").is_some_and(|d| d.cout.forme);
        Some(Commande::Appliquer {
            op: "bruit",
            params: self.bruit.params.clone(),
            sel,
            forme: self.forme_de_la_selection(&sel, accepte),
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// **Le bruit réglé, compilé** — et ses bandes nommées, dans l'ordre.
    /// Gardé tant que les paramètres ne changent pas : la compilation MESURE
    /// la répartition du champ.
    pub fn bruit_compile(&self) -> Result<BruitCompile, String> {
        let mut m = self.memo_bruit.borrow_mut();
        if let Some((p, r)) = &m.compile {
            if *p == self.bruit.params {
                return r.clone();
            }
        }
        let r = self.bruit.compiler().map(|(b, i)| {
            let noms = b
                .bandes()
                .iter()
                .map(|(l, id)| (*l, i.resolve(*id).unwrap_or("?").to_string()))
                .collect();
            (Arc::new(b.compiler()), noms)
        });
        m.mesures += 1;
        m.compile = Some((self.bruit.params.clone(), r.clone()));
        // Un autre bruit : la tranche gardée ne le montre plus.
        m.apercu = None;
        r
    }

    /// **La tranche que l'aperçu du bruit montre** — centrée sur la
    /// sélection, ou sur l'origine du monde sans elle ; `Err` dit pourquoi
    /// le bruit ne tient pas. Gardée tant que ni le bruit, ni la graine, ni
    /// le centre ne changent.
    pub fn apercu_bruit(&self) -> Result<Arc<ApercuBruit>, String> {
        let (t, blocs) = self.bruit_compile()?;
        let centre = self.selection.boite().map_or(BlockPos::new(0, 64, 0), |b| {
            BlockPos::new(
                b.min.x + (b.max.x - b.min.x) / 2,
                b.min.y + (b.max.y - b.min.y) / 2,
                b.min.z + (b.max.z - b.min.z) / 2,
            )
        });
        let cle = (self.seed, centre);
        let mut m = self.memo_bruit.borrow_mut();
        if let Some((c, a)) = &m.apercu {
            if *c == cle {
                return Ok(a.clone());
            }
        }
        let n = COTE_APERCU_BRUIT as i32;
        let echelle = match self.bruit.params.get("echelle") {
            Some(Valeur::Entier(e)) => *e as i32,
            _ => 1,
        };
        // Quatre motifs dans la tranche, et au moins un point par bloc.
        let pas = ((4 * echelle.max(1) + n - 1) / n).max(1);
        let origine = BlockPos::new(centre.x - n / 2 * pas, centre.y, centre.z - n / 2 * pas);
        let mut bandes = Vec::with_capacity(COTE_APERCU_BRUIT * COTE_APERCU_BRUIT);
        for ligne in 0..n {
            for colonne in 0..n {
                let (x, z) = (origine.x + colonne * pas, origine.z + ligne * pas);
                let b = t.indice(x, origine.y, z, self.seed).unwrap_or(0);
                bandes.push(u8::try_from(b).unwrap_or(u8::MAX));
            }
        }
        let a = Arc::new(ApercuBruit {
            origine,
            pas,
            bandes,
            blocs,
        });
        m.tranches += 1;
        m.apercu = Some((cle, a.clone()));
        Ok(a)
    }

    /// Combien de fois la répartition du bruit a été MESURÉE, et combien de
    /// tranches d'aperçu ont été calculées — ce qui doit rester rare se
    /// compte.
    pub fn calculs_du_bruit(&self) -> (u64, u64) {
        let m = self.memo_bruit.borrow();
        (m.mesures, m.tranches)
    }

    // ── l'assistant de dégradé ──────────────────────────────────────────────

    /// **Pose la couleur des blocs du pack** — à l'ouverture, et à chaque
    /// pack relu. La rangée se résoudra à nouveau.
    pub fn poser_couleurs(&mut self, c: Arc<Couleurs>) {
        self.couleurs = c;
        self.version_couleurs += 1;
    }

    pub fn couleurs(&self) -> &Couleurs {
        &self.couleurs
    }

    /// **Ce que la rangée de l'assistant donne**, case par case — gardé tant
    /// que ni la rangée ni la table ne changent (`calculs_de_gamme`).
    pub fn gamme_resolue(&self) -> Arc<Vec<gamme::Resolue>> {
        let mut m = self.memo_gamme.borrow_mut();
        let a_jour = m
            .cle
            .as_ref()
            .is_some_and(|(g, v)| *v == self.version_couleurs && *g == self.gamme);
        if !a_jour {
            m.resolue = Arc::new(gamme::resoudre(&self.gamme, &self.couleurs));
            m.cle = Some((self.gamme.clone(), self.version_couleurs));
            m.calculs += 1;
        }
        m.resolue.clone()
    }

    /// Combien de fois la rangée a été résolue.
    pub fn calculs_de_gamme(&self) -> u64 {
        self.memo_gamme.borrow().calculs
    }

    /// **Épingle un bloc TAPÉ sur la case `i`**, lu par `cle_de_bloc` — la
    /// lecture de toute opération : ce qui ne se lit pas est refusé et DIT.
    /// Un bloc dont le pack ne connaît pas la couleur s'épingle quand même,
    /// et le message dit qu'il ne guidera pas le dégradé.
    pub fn epingler_case(&mut self, i: usize, texte: &str) -> bool {
        let cle = match catalogue::cle_de_bloc(texte) {
            Ok(c) => c,
            Err(m) => {
                self.message = m;
                return false;
            }
        };
        let connu = gamme::couleur_de(&self.couleurs, &cle).is_some();
        let nom = gestes::nom_court(&cle);
        if !self.gamme.epingler(i, cle) {
            return false;
        }
        self.message = if connu {
            format!("{nom} épinglé, case {}", i + 1)
        } else {
            format!("{nom} : le pack ne dit pas sa couleur — épinglé, il ne guide pas le dégradé")
        };
        true
    }

    /// Rend la case `i` libre : elle reprend le bloc le plus proche.
    pub fn liberer_case(&mut self, i: usize) -> bool {
        let fait = self.gamme.liberer(i);
        if fait && self.case_de_gamme == Some(i) {
            self.saisie_de_gamme.clear();
        }
        fait
    }

    /// **Choisit la case `i`** ; son champ reprend son bloc épinglé, ou
    /// rien pour une case libre.
    pub fn choisir_case_de_gamme(&mut self, i: usize) {
        let Some(c) = self.gamme.cases.get(i) else {
            return;
        };
        self.saisie_de_gamme = match c {
            gamme::Case::Epinglee(b) => b.clone(),
            gamme::Case::Libre { .. } => String::new(),
        };
        self.case_de_gamme = Some(i);
    }

    /// **Le champ de la case choisie a été quitté** : ce qu'il porte
    /// s'épingle, s'il a changé. Refusé, le champ reprend le bloc d'avant —
    /// le message dit pourquoi —, sinon il réessaierait à chaque image.
    pub fn valider_saisie_de_gamme(&mut self) {
        let Some(i) = self.case_de_gamme else {
            return;
        };
        let avant = match self.gamme.cases.get(i) {
            Some(gamme::Case::Epinglee(b)) => Some(b.clone()),
            Some(gamme::Case::Libre { .. }) => None,
            None => return,
        };
        let tape = self.saisie_de_gamme.trim().to_string();
        if tape.is_empty() || avant.as_deref() == Some(tape.as_str()) {
            return;
        }
        // Le même bloc écrit autrement (« stone » pour « minecraft:stone ») :
        // rien à épingler, le champ prend l'écriture canonique.
        if let (Ok(c), Some(a)) = (catalogue::cle_de_bloc(&tape), &avant) {
            if c == *a {
                self.saisie_de_gamme = c;
                return;
            }
        }
        if self.epingler_case(i, &tape) {
            if let Some(gamme::Case::Epinglee(b)) = self.gamme.cases.get(i) {
                self.saisie_de_gamme = b.clone();
            }
        } else {
            self.saisie_de_gamme = avant.unwrap_or_default();
        }
    }

    /// **Met en main le bloc de la case `i`** — pour peindre avec.
    pub fn prendre_case_en_main(&mut self, i: usize) -> bool {
        let Some(b) = self.gamme_resolue().get(i).and_then(|r| r.bloc.clone()) else {
            return false;
        };
        self.message = format!("en main : {}", gestes::nom_court(&b));
        self.bloc_tirage = b;
        true
    }

    /// **Le bloc suivant (ou précédent) d'une case libre**, parmi ceux que
    /// les filtres laissent passer — en bouclant.
    pub fn tourner_case(&mut self, i: usize, pas: i64) -> bool {
        let n = self.gamme_resolue().get(i).map_or(0, |r| r.candidats);
        self.gamme.tourner(i, pas, n)
    }

    /// **Épingle ce qu'une case libre montre** : il ne bougera plus quand les
    /// épinglées changeront.
    pub fn epingler_le_choix(&mut self, i: usize) -> bool {
        let r = self.gamme_resolue();
        let Some(b) = r
            .get(i)
            .filter(|r| !r.epinglee)
            .and_then(|r| r.bloc.clone())
        else {
            return false;
        };
        self.gamme.epingler(i, b)
    }

    /// Épingle le bloc EN MAIN sur la case `i`.
    pub fn epingler_en_main(&mut self, i: usize) -> bool {
        let b = self.bloc_tirage.clone();
        self.epingler_case(i, &b)
    }

    /// Change le nombre de cases, les épinglées gardant leur place relative.
    pub fn redimensionner_gamme(&mut self, n: usize) {
        self.gamme.redimensionner(n);
        if self
            .case_de_gamme
            .is_some_and(|c| c >= self.gamme.cases.len())
        {
            self.case_de_gamme = None;
        }
    }

    /// **Part des blocs d'un peintre** : ils s'épinglent dans l'ordre,
    /// répartis sur la rangée, qui garde son nombre de cases — ou le monte au
    /// nombre de blocs. Rien à prendre : rien ne change.
    fn gamme_depuis(&mut self, blocs: Valeur, quoi: &str) -> bool {
        let Valeur::Melange(v) = blocs else {
            return false;
        };
        if v.is_empty() {
            self.message = format!("{quoi} n'a aucun bloc à reprendre");
            return false;
        }
        let blocs: Vec<String> = v.into_iter().map(|(_, b)| b).collect();
        let n = self.gamme.cases.len();
        self.gamme = Gamme::repartie(&blocs, n, self.gamme.filtres);
        self.case_de_gamme = None;
        self.message = format!(
            "{} bloc(s) de {quoi} épinglés sur {} cases",
            blocs.len().min(gamme::CASES_MAX),
            self.gamme.cases.len()
        );
        true
    }

    /// La rangée part des blocs du peintre en dégradé.
    pub fn gamme_depuis_degrade(&mut self) -> bool {
        let v = self.degrade.params.get("blocs").cloned();
        v.is_some_and(|v| self.gamme_depuis(v, "dégradé"))
    }

    /// La rangée part des blocs du peintre à bruit.
    pub fn gamme_depuis_bruit(&mut self) -> bool {
        let v = self.bruit.params.get("blocs").cloned();
        v.is_some_and(|v| self.gamme_depuis(v, "bruit"))
    }

    /// Les bandes de la rangée, ou ce qui l'empêche — dit dans le message.
    fn bandes_de_gamme(&mut self) -> Option<Vec<(u32, String)>> {
        let b = gamme::bandes(&self.gamme_resolue());
        if b.is_empty() {
            self.message =
                "la rangée est vide : épinglez au moins un bloc dont le pack connaît la couleur"
                    .into();
            return None;
        }
        Some(b)
    }

    fn dire_les_bandes(&mut self, quoi: &str, b: &[(u32, String)]) {
        let (premier, dernier) = (&b[0].1, &b[b.len() - 1].1);
        self.message = format!(
            "{quoi} : {} bloc(s), de {} à {}",
            b.len(),
            gestes::nom_court(premier),
            gestes::nom_court(dernier)
        );
    }

    /// **La rangée devient les blocs du peintre en dégradé** : une bande par
    /// suite de cases au même bloc, aussi large que la suite.
    pub fn gamme_vers_degrade(&mut self) -> bool {
        let Some(b) = self.bandes_de_gamme() else {
            return false;
        };
        self.dire_les_bandes("dégradé", &b);
        self.degrade.params.poser("blocs", Valeur::Melange(b));
        true
    }

    /// **La rangée devient les blocs du peintre à bruit**, chacun une part
    /// de la largeur de sa suite.
    pub fn gamme_vers_bruit(&mut self) -> bool {
        let Some(b) = self.bandes_de_gamme() else {
            return false;
        };
        self.dire_les_bandes("bruit", &b);
        self.bruit.params.poser("blocs", Valeur::Melange(b));
        true
    }

    /// **La rangée dans la barre de blocs**, touches 1 et suivantes — neuf
    /// au plus, répartis du premier au dernier s'il y en a plus. Le premier
    /// passe EN MAIN : la case active retient le bloc en main à chaque image,
    /// et sans ça elle reprendrait l'ancien.
    pub fn gamme_vers_barre(&mut self) -> bool {
        let Some(b) = self.bandes_de_gamme() else {
            return false;
        };
        let pris = gamme::pour_la_barre(&b, self.barre.cases.len());
        for (case, bloc) in self.barre.cases.iter_mut().zip(&pris) {
            *case = bloc.clone();
        }
        self.choisir_case(0);
        self.message = if pris.len() < b.len() {
            format!(
                "barre : {} des {} blocs, répartis du premier au dernier",
                pris.len(),
                b.len()
            )
        } else {
            format!("barre : {} bloc(s), touches 1 à {}", pris.len(), pris.len())
        };
        true
    }

    // ── la forme posée au clic ──────────────────────────────────────────────

    /// **Où la forme se poserait sous le curseur, et couchée comment** — pour
    /// poser, ou pour creuser (`creuser`). `None` si rien n'est visé.
    pub fn placement_de_forme(&self, creuser: bool) -> Option<(BBox, [i32; 3])> {
        gestes::placer_forme(
            &self.reglage_forme,
            self.vise.case?,
            self.vise.pose?,
            creuser,
        )
    }

    /// **Pose la forme réglée du bloc en main — ou la creuse** (`creuser`).
    ///
    /// L'opération reçoit les CASES de la forme (`Forme::Cases`) et ses
    /// bornes exactes : elle ne paie que la forme, jamais sa boîte. Poser
    /// remplit — ou n'écrit que dans l'air si « garder ce qui est bâti » ;
    /// creuser peint de l'air ce qui est bâti, comme le pinceau qui creuse.
    /// Le journal dit le geste : « Poser une sphère », « Creuser un cône ».
    pub fn poser_forme(&mut self, creuser: bool) -> Option<Commande> {
        // Creuser sous le plan de référence ne creuserait que de l'air : un
        // aller-retour au moteur pour rien, et un « 0 bloc » qui ne dirait
        // pas pourquoi.
        if creuser && self.vise.sur_le_plan {
            self.message = "rien à creuser : c'est le plan de référence".into();
            return None;
        }
        let Some((boite, haut)) = self.placement_de_forme(creuser) else {
            self.message = "rien sous le curseur : viser une face pour y poser la forme".into();
            return None;
        };
        let r = self.reglage_forme;
        let (op, bloc) = if creuser {
            ("peindre", "minecraft:air".to_string())
        } else if r.garder {
            ("ajouter", self.bloc_tirage.clone())
        } else {
            ("poser", self.bloc_tirage.clone())
        };
        let mut params = Params::new();
        params.poser("bloc", Valeur::Texte(bloc));
        let en_formes = self.forme_en_formes && !creuser;
        let (op, params) = if en_formes {
            ("poser-formes", self.params_de_pose(r.garder))
        } else {
            (op, params)
        };
        let verbe = if creuser { "Creuser" } else { "Poser" };
        let suffixe = if en_formes { " en formes" } else { "" };
        self.symetriser(Some(Commande::Geste {
            libelle: format!("{verbe} {}{suffixe}", r.genre.avec_article()),
            op,
            params,
            // Les cases se jugent dans le FIL : seize millions pour une
            // sphère de 256, que l'interface ne doit pas attendre.
            trace: crate::moteur::Trace::Forme {
                reglage: r,
                boite,
                haut,
                huitiemes: en_formes,
            },
            compter: self.compter,
            seed: self.seed,
        }))
    }

    // ── le pot de peinture ─────────────────────────────────────────────────

    /// **D'où partirait le pot, et vers où regarde la face** : la case DEVANT
    /// la face visée pour remplir le vide, le bloc visé lui-même pour le
    /// remplacer. Sur le plan de référence, il n'y a que du vide à remplir,
    /// posé sur le plan — dont la face regarde vers le haut.
    pub fn depart_du_pot(&self, remplacer: bool) -> Option<(BlockPos, Direction)> {
        if remplacer && self.vise.sur_le_plan {
            return None;
        }
        let depart = if remplacer {
            self.vise.case
        } else {
            self.vise.pose
        }?;
        Some((depart, self.sortie_visee().unwrap_or(Direction::PlusY)))
    }

    /// **La portée sous le curseur** — la boîte que remplir le vide visé
    /// lirait, pour que la vue la montre avant le clic. `None` hors de
    /// l'outil.
    pub fn portee_du_pot(&self) -> Option<BBox> {
        if !self.tient(Outil::PotDePeinture) {
            return None;
        }
        let (depart, _) = self.depart_du_pot(false)?;
        self.reglage_remplissage
            .boite(depart, self.hauteur_du_monde())
    }

    /// **Le clic du pot de peinture** : ce qui est relié au départ et lui
    /// ressemble prend le bloc en main, dans la portée. `remplacer` part du
    /// bloc visé (le clic droit), sinon de la case devant la face (le
    /// gauche). La face visée donne le plan d'« à plat ».
    pub fn remplir_ici(&mut self, remplacer: bool) -> Option<Commande> {
        let Some((depart, face)) = self.depart_du_pot(remplacer) else {
            self.message = if remplacer && self.vise.sur_le_plan {
                "rien à remplacer : c'est le plan de référence".into()
            } else {
                "rien sous le curseur : viser une face pour y remplir".into()
            };
            return None;
        };
        let r = self.reglage_remplissage;
        let Some(boite) = r.boite(depart, self.hauteur_du_monde()) else {
            self.message = format!(
                "rien à remplir : ({}, {}, {}) est hors du monde",
                depart.x, depart.y, depart.z
            );
            return None;
        };
        // La marque d'avant désignait le passage d'un AUTRE remplissage.
        self.fuite = None;
        self.symetriser(Some(Commande::Geste {
            libelle: format!("Pot de peinture · {}", r.etendue.nom()),
            op: "remplissage",
            params: r.params(&self.bloc_tirage, depart, face),
            trace: crate::moteur::Trace::Donnee {
                sel: boite,
                forme: Forme::Boite,
            },
            compter: self.compter,
            seed: self.seed,
        }))
    }

    /// **Ce qu'une réponse du fil fait de la marque de fuite** : une fuite
    /// la pose, une écriture l'efface — le passage est peut-être bouché, et
    /// une marque qui survivrait désignerait un trou qui n'existe plus.
    pub fn suivre_fuite(&mut self, r: &crate::moteur::Reponse) {
        use crate::moteur::Reponse;
        match r {
            Reponse::Fuite { case, sortie, .. } => {
                self.fuite = Some(tf_ops::remplissage::Sortie {
                    case: *case,
                    direction: *sortie,
                });
            }
            Reponse::Fait { .. } | Reponse::Defait { .. } | Reponse::Refait { .. } => {
                self.fuite = None;
            }
            _ => {}
        }
    }

    /// Change la forme. Tailles liées, la nouvelle prend ses PROPORTIONS :
    /// un dôme est deux fois moins haut que large, une sphère non.
    pub fn choisir_genre_de_forme(&mut self, g: gestes::GenreDeForme) {
        let r = &mut self.reglage_forme;
        r.genre = g;
        if r.liees {
            r.taille = gestes::taille_liee(g, r.taille[0]);
        }
    }

    // ── le texte en blocs ───────────────────────────────────────────────────

    /// **Le texte réglé, rastérisé** — ses cases et les arêtes de leur bord,
    /// ou ce qui l'empêche (« Space Mono n'a pas « 한 » »). Refait seulement
    /// quand le texte, la police, la hauteur, l'alignement ou le contour
    /// changent : l'aperçu le relit à chaque image.
    pub fn raster_texte(&self) -> Result<Arc<crate::texte::TexteRasterise>, String> {
        self.memo_texte.borrow_mut().obtenir(&self.reglage_texte)
    }

    /// Combien de fois le raster du texte a été refait — ce qui doit rester
    /// rare se compte.
    pub fn rasterisations_du_texte(&self) -> u64 {
        self.memo_texte.borrow().rasterisations
    }

    /// **Où le texte s'écrirait sous le curseur** — pour poser, ou pour
    /// graver (`graver`). Le haut des lettres d'un sol ou d'un plafond se
    /// lit dans l'IMAGE : celle de la caméra que la fenêtre dessine, plan
    /// compris (`Etat::camera`). `None` si rien n'est visé.
    pub fn placement_de_texte(&self, graver: bool) -> Option<crate::texte::PlacementTexte> {
        let (avant, _, haut) = self.camera(&tf_render::Camera::default()).base();
        let mut p = crate::texte::placer_texte(
            self.vise.case?,
            self.vise.pose?,
            avant,
            haut,
            graver,
            self.reglage_texte.profondeur,
        )?;
        // Le raster en main est en demi-blocs dès qu'il est en formes : son
        // aperçu, pose ou gravure, se lit au demi-bloc.
        p.demi = self.reglage_texte.en_formes;
        Some(p)
    }

    /// **Écrit le texte réglé du bloc en main — ou le grave** (`graver`).
    ///
    /// Comme la forme : l'opération reçoit les CASES des lettres
    /// (`Forme::Cases`) et leurs bornes exactes, jugées dans le fil. Écrire
    /// remplit — ou n'écrit que dans l'air si « garder ce qui est bâti » ;
    /// graver peint de l'air ce qui est bâti. Le journal dit le geste et le
    /// texte : « Écrire « Minefield » ».
    pub fn poser_texte(&mut self, graver: bool) -> Option<Commande> {
        if graver && self.vise.sur_le_plan {
            self.message = "rien à graver : c'est le plan de référence".into();
            return None;
        }
        // Graver en formes n'existe pas — il faudrait retailler la matière
        // visée, pas poser celle qu'on tient : la gravure reste au bloc, son
        // raster à lui.
        let en_formes = self.reglage_texte.en_formes && !graver;
        let t = if graver && self.reglage_texte.en_formes {
            crate::texte::TexteRasterise::depuis(&crate::texte::ReglageTexte {
                en_formes: false,
                ..self.reglage_texte.clone()
            })
            .map(Arc::new)
        } else {
            self.raster_texte()
        };
        let t = match t {
            Ok(t) => t,
            Err(m) => {
                self.message = format!("texte : {m}");
                return None;
            }
        };
        let Some(mut placement) = self.placement_de_texte(graver) else {
            self.message = "rien sous le curseur : viser une face pour y écrire".into();
            return None;
        };
        placement.demi = en_formes;
        let r = &self.reglage_texte;
        let (op, params) = if en_formes {
            ("poser-formes", self.params_de_pose(r.garder))
        } else {
            let (op, bloc) = if graver {
                ("peindre", "minecraft:air".to_string())
            } else if r.garder {
                ("ajouter", self.bloc_tirage.clone())
            } else {
                ("poser", self.bloc_tirage.clone())
            };
            let mut params = Params::new();
            params.poser("bloc", Valeur::Texte(bloc));
            (op, params)
        };
        let verbe = if graver { "Graver" } else { "Écrire" };
        let c = Some(Commande::Geste {
            libelle: format!("{verbe} « {} »", r.extrait()),
            op,
            params,
            trace: crate::moteur::Trace::Texte {
                raster: t.raster.clone(),
                placement,
                monde: self.hauteur_du_monde(),
            },
            compter: self.compter,
            seed: self.seed,
        });
        self.symetriser(c)
    }

    // ── le chemin ───────────────────────────────────────────────────────────

    /// La case qu'un clic du chemin ajouterait : celle où l'on POSERAIT —
    /// devant la face visée, ou sur le plan de référence ; pour creuser,
    /// la case VISÉE, et jamais le plan : le chemin passe dans la matière.
    pub fn case_de_noeud(&self) -> Option<BlockPos> {
        if self.reglage_chemin.creuser {
            if self.vise.sur_le_plan {
                None
            } else {
                self.vise.case
            }
        } else {
            self.vise.pose
        }
    }

    /// **Le clic du CHEMIN** : un nœud de plus, à la case que
    /// [`Etat::case_de_noeud`] désigne. Le même nœud deux fois de suite ne
    /// compte pas, et le chemin s'arrête à [`crate::chemin::NOEUDS_MAX`].
    pub fn cliquer_chemin(&mut self) {
        let Some(c) = self.case_de_noeud() else {
            self.message = if self.reglage_chemin.creuser {
                "rien à creuser sous le curseur : viser un bloc".into()
            } else {
                "rien sous le curseur : viser une face, ou le plan de référence".into()
            };
            return;
        };
        if self.noeuds_chemin.last() == Some(&c) {
            self.message = "ce nœud est déjà le dernier".into();
            return;
        }
        if self.noeuds_chemin.len() >= crate::chemin::NOEUDS_MAX {
            self.message = format!(
                "{} nœuds au plus — Entrée pose le chemin",
                crate::chemin::NOEUDS_MAX
            );
            return;
        }
        self.noeuds_chemin.push(c);
        let n = self.noeuds_chemin.len();
        self.message = if n == 1 {
            format!(
                "chemin : premier nœud en {}, {}, {} — cliquer le suivant",
                c.x, c.y, c.z
            )
        } else {
            format!("{n} nœuds — Entrée pose le chemin, clic droit retire le dernier")
        };
    }

    /// Le clic droit du chemin : le dernier nœud s'en va.
    pub fn retirer_noeud(&mut self) -> bool {
        if self.noeuds_chemin.pop().is_none() {
            return false;
        }
        self.message = format!("{} nœud(s)", self.noeuds_chemin.len());
        true
    }

    /// **Pose le chemin en main** — du bloc en main, ou creusé si le réglage
    /// le dit. Comme la forme et le texte : l'opération reçoit les CASES du
    /// chemin (`Forme::Cases`), jugées dans le fil (`Trace::Chemin`). Les
    /// nœuds passent dans `dernier_chemin` : si le fil refuse le chemin, ou
    /// s'il faut le corriger, « Reprendre » les rend.
    pub fn poser_chemin(&mut self) -> Option<Commande> {
        if self.noeuds_chemin.len() < 2 {
            self.message = "un chemin demande au moins deux nœuds".into();
            return None;
        }
        let r = self.reglage_chemin;
        let (op, bloc) = if r.creuser {
            ("peindre", "minecraft:air".to_string())
        } else if r.garder {
            ("ajouter", self.bloc_tirage.clone())
        } else {
            ("poser", self.bloc_tirage.clone())
        };
        let mut params = Params::new();
        params.poser("bloc", Valeur::Texte(bloc));
        let en_formes = self.chemin_en_formes && !r.creuser;
        let (op, params) = if en_formes {
            ("poser-formes", self.params_de_pose(r.garder))
        } else {
            (op, params)
        };
        let noeuds = std::mem::take(&mut self.noeuds_chemin);
        self.dernier_chemin = noeuds.clone();
        let verbe = if r.creuser { "Creuser" } else { "Poser" };
        let suffixe = if en_formes { " en formes" } else { "" };
        let c = Some(Commande::Geste {
            libelle: format!(
                "{verbe} un chemin{suffixe} ({}, {} nœuds)",
                r.courbe.nom(),
                noeuds.len()
            ),
            op,
            params,
            // Une coupe RONDE s'habille au huitième près — dessus, flancs,
            // dessous ; une route À PLAT garde l'habit de son seul dessus :
            // au huitième, son dessous creuserait des demi-vides dans le
            // terrain qu'elle épouse.
            trace: crate::moteur::Trace::Chemin {
                noeuds,
                reglage: r,
                monde: self.hauteur_du_monde(),
                huitiemes: en_formes && r.section == crate::chemin::Section::Ronde,
            },
            compter: self.compter,
            seed: self.seed,
        });
        self.symetriser(c)
    }

    /// **Reprend le dernier chemin posé** : ses nœuds reviennent en main.
    /// On corrige, Ctrl+Z défait l'ancien, Entrée pose le nouveau.
    pub fn reprendre_chemin(&mut self) {
        if self.dernier_chemin.is_empty() {
            self.message = "aucun chemin posé à reprendre".into();
            return;
        }
        self.noeuds_chemin = self.dernier_chemin.clone();
        self.message = format!("{} nœud(s) repris", self.noeuds_chemin.len());
    }

    /// Les nœuds que l'aperçu montre : ceux posés, puis la case que le
    /// prochain clic ajouterait — le chemin suit la souris avant le clic.
    pub fn noeuds_de_l_apercu(&self) -> Vec<BlockPos> {
        let mut v = self.noeuds_chemin.clone();
        if self.tient(Outil::Chemin) && v.len() < crate::chemin::NOEUDS_MAX {
            if let Some(c) = self.case_de_noeud() {
                if v.last() != Some(&c) {
                    v.push(c);
                }
            }
        }
        v
    }

    /// **La courbe que l'aperçu trace** — ou ce qui l'empêche (« chemin trop
    /// long »). Mémoïsée sur ses nœuds et son réglage : elle se relit à
    /// chaque image, et ne se refait que si la souris change de case ou si
    /// la fiche change.
    pub fn courbe_du_chemin(&self) -> CourbeDuChemin {
        let noeuds = self.noeuds_de_l_apercu();
        let mut m = self.memo_chemin.borrow_mut();
        if let Some((n, r, c)) = &m.dernier {
            if *n == noeuds && *r == self.reglage_chemin {
                return c.clone();
            }
        }
        let c = Arc::new(crate::chemin::apercu(&noeuds, &self.reglage_chemin));
        m.echantillonnages += 1;
        m.dernier = Some((noeuds, self.reglage_chemin, c.clone()));
        c
    }

    /// Combien de fois la courbe de l'aperçu a été refaite — ce qui doit
    /// rester rare se compte.
    pub fn echantillonnages_du_chemin(&self) -> u64 {
        self.memo_chemin.borrow().echantillonnages
    }

    // ── le mètre ────────────────────────────────────────────────────────────

    /// **Le clic du MÈTRE** : le premier pose un point, le second fige
    /// l'autre, un troisième recommence depuis la case visée. Il mesure ce
    /// qu'on VISE — un bloc, ou la case sous le plan de référence dans un
    /// monde vide ; dans le ciel, il ne fait rien, et le dit.
    pub fn cliquer_metre(&mut self) {
        let Some(c) = self.vise.case else {
            self.message = "rien sous le curseur à mesurer".into();
            return;
        };
        match self.metre {
            Some(m) if !m.fige => {
                let m = gestes::Mesure {
                    b: c,
                    fige: true,
                    ..m
                };
                self.message = format!("mesure : {}", m.texte());
                self.metre = Some(m);
            }
            _ => {
                self.metre = Some(gestes::Mesure::depuis(c));
                self.message = format!(
                    "mètre : premier point en {}, {}, {} — cliquer le second",
                    c.x, c.y, c.z
                );
            }
        }
    }

    /// Le clic droit du mètre : la mesure s'efface.
    pub fn effacer_metre(&mut self) {
        if self.metre.take().is_some() {
            self.message = "mesure effacée".into();
        }
    }

    /// Le second point suit la case visée tant qu'il n'est pas figé.
    fn suivre_metre(&mut self) {
        if let (Some(m), Some(c)) = (self.metre.as_mut(), self.vise.case) {
            if !m.fige {
                m.b = c;
            }
        }
    }

    // ── les notes ───────────────────────────────────────────────────────────

    /// **Pose une note** sur la face visée, du texte de la fiche — le clic
    /// gauche de l'outil Note. Son étiquette se tient en haut à droite de la
    /// pointe ; on la glisse ensuite où l'on veut. Elle se choisit aussitôt :
    /// la fiche montre ce qu'on vient de poser.
    pub fn poser_note(&mut self) {
        let face = self
            .vise
            .case
            .zip(self.vise.pose)
            .and_then(|(c, p)| Some((c, crate::notes::face_entre(c, p)?)));
        let Some((case, face)) = face else {
            self.message = "rien sous le curseur où poser une note".into();
            return;
        };
        let pose = self.notes.ajouter(
            case,
            face,
            crate::notes::DECALAGE_PAR_DEFAUT,
            &self.texte_de_note,
        );
        match pose {
            Ok(i) => {
                self.notes_a_ecrire = true;
                self.choisir_note(i);
                self.message = format!(
                    "note posée sur la face {} de {}, {}, {} : « {} »",
                    face.nom(),
                    case.x,
                    case.y,
                    case.z,
                    self.notes.liste()[i].texte
                );
            }
            Err(e) => self.message = format!("note : {e}"),
        }
    }

    /// Le clic droit de l'outil Note : les notes de la case visée s'en vont,
    /// quelle que soit leur face.
    pub fn retirer_notes_visees(&mut self) {
        let Some(case) = self.vise.case else {
            self.message = "rien sous le curseur".into();
            return;
        };
        match self.notes.retirer_de(case) {
            0 => self.message = "aucune note sur cette case".into(),
            n => {
                // Les rangs ont glissé : un choix gardé désignerait une autre
                // note.
                self.note_choisie = None;
                self.notes_a_ecrire = true;
                self.message = if n == 1 {
                    "note retirée".into()
                } else {
                    format!("{n} notes retirées")
                };
            }
        }
    }

    /// **Choisit la note `i`** : l'outil Note passe en main, et la fiche
    /// montre son texte, prêt à changer — ce que fait un clic sur son
    /// étiquette, comme une étiquette de Revit qu'on sélectionne.
    pub fn choisir_note(&mut self, i: usize) {
        let Some(texte) = self.notes.liste().get(i).map(|n| n.texte.clone()) else {
            return;
        };
        if !self.tient(Outil::Note) {
            self.agir(gestes::Action::Outil(Outil::Note));
        }
        self.note_choisie = Some(i);
        self.saisie_de_note = texte;
    }

    /// **Le texte de la note choisie**, quand on quitte son champ. Refusé, il
    /// reprend l'ancien, et le message dit pourquoi ; inchangé, rien ne
    /// s'écrit.
    pub fn valider_saisie_de_note(&mut self) {
        let Some(i) = self.note_choisie else { return };
        let Some(ancien) = self.notes.liste().get(i).map(|n| n.texte.clone()) else {
            self.note_choisie = None;
            return;
        };
        if self.saisie_de_note.trim() == ancien {
            return;
        }
        match self.notes.modifier(i, &self.saisie_de_note) {
            Ok(()) => {
                self.saisie_de_note = self.notes.liste()[i].texte.clone();
                self.notes_a_ecrire = true;
                self.message = format!("note : « {} »", self.saisie_de_note);
            }
            Err(e) => {
                self.saisie_de_note = ancien;
                self.message = format!("note : {e}");
            }
        }
    }

    /// Retire la note `i` — le menu de son étiquette, ou la fiche.
    pub fn retirer_note(&mut self, i: usize) {
        let Some(n) = self.notes.retirer(i) else {
            return;
        };
        self.notes_a_ecrire = true;
        self.note_choisie = match self.note_choisie {
            Some(j) if j == i => None,
            Some(j) if j > i => Some(j - 1),
            autre => autre,
        };
        self.message = format!("note retirée : « {} »", n.texte);
    }

    /// **Glisse l'étiquette de la note `i`** : `decalage` est l'écart, en
    /// points d'écran, entre sa pointe et là où la souris l'amène — borné.
    pub fn glisser_note(&mut self, i: usize, decalage: [f32; 2]) {
        if self
            .notes
            .deplacer(i, crate::notes::borner_decalage(decalage))
        {
            self.notes_a_ecrire = true;
        }
    }

    /// **Les notes du monde qu'on vient d'ouvrir**, relues de leur fichier.
    /// Un fichier illisible a été mis de côté, un fichier inaccessible est
    /// laissé tel quel — et on le DIT, à la suite de ce que l'ouverture
    /// vient de dire.
    pub fn reprendre_notes(&mut self, lu: crate::notes::Lecture) {
        use crate::fichier_de_monde::Lecture;
        let note = match lu {
            Lecture::Lues(n) => {
                self.notes = n;
                None
            }
            Lecture::Absent => {
                self.notes = crate::notes::Notes::default();
                None
            }
            Lecture::Illisible(de_cote) => Some(format!(
                "les notes de ce monde ne se relisent pas : mises de côté dans {}",
                de_cote.display()
            )),
            Lecture::Inaccessible(err) => Some(format!(
                "les notes de ce monde ne s'ouvrent pas ({err}) : le fichier reste tel \
                 quel, et rien ne s'écrira par-dessus"
            )),
        };
        if let Some(note) = note {
            self.notes = crate::notes::Notes::default();
            self.message = if self.message.is_empty() {
                note
            } else {
                format!("{} · {note}", self.message)
            };
        }
        self.note_choisie = None;
        self.saisie_de_note.clear();
        self.notes_a_ecrire = false;
    }

    /// **Les notes à écrire, si elles ont changé** depuis la dernière fois —
    /// la coque l'appelle à chaque image, et n'écrit que si `Some`.
    pub fn notes_a_garder(&mut self) -> Option<String> {
        std::mem::take(&mut self.notes_a_ecrire).then(|| crate::notes::encoder(&self.notes))
    }

    // ── la symétrie ─────────────────────────────────────────────────────────

    /// L'outil Symétrie en main, en Conception : Ctrl+R et Ctrl+M règlent
    /// ALORS la symétrie — comme ils tournent la pose avec Coller en main.
    pub fn symetrie_en_main(&self) -> bool {
        self.tient(Outil::Symetrie)
    }

    /// **Change le réglage de la symétrie — s'il TIENT.** Un réglage qui ne
    /// tient pas (le quart de tour autour du milieu d'une arête) n'est pas
    /// pris : le geste suivant le refuserait, et le refus arriverait trop
    /// tard pour dire quel réglage l'a causé. Rend vrai s'il a été pris.
    pub fn regler_symetrie(&mut self, r: gestes::ReglageSymetrie) -> bool {
        match r.verifier() {
            Ok(()) => {
                self.symetrie = r;
                true
            }
            Err(e) => {
                self.message = format!("symétrie : {e}");
                false
            }
        }
    }

    /// **Ctrl+R, l'outil en main** : la rotation suivante. Le quart de tour
    /// se saute là où il ne retomberait pas sur la grille — et le message le
    /// dit, sinon la touche aurait l'air de sauter une étape au hasard.
    pub fn tourner_la_symetrie(&mut self) {
        let mut r = self.symetrie;
        let saute = r.rotation_suivante();
        if self.regler_symetrie(r) {
            self.message = if saute {
                format!(
                    "symétrie : {} — pas de quart de tour autour du milieu d'une arête",
                    r.resume()
                )
            } else {
                format!("symétrie : {}", r.resume())
            };
        }
    }

    /// **Ctrl+M, l'outil en main** : les miroirs suivants.
    pub fn retourner_la_symetrie(&mut self) {
        let mut r = self.symetrie;
        r.miroirs_suivants();
        if self.regler_symetrie(r) {
            self.message = format!("symétrie : {}", r.resume());
        }
    }

    /// **Le clic gauche de la Symétrie** : le nœud se pose là où la souris le
    /// désigne — le milieu de la face visée, celui d'une de ses arêtes, ou
    /// un coin — et la symétrie s'allume. Si le réglage ne tient pas avec ce
    /// nœud, rien ne change, et le message dit pourquoi.
    pub fn cliquer_symetrie(&mut self) {
        let Some(n) = self.vise.noeud else {
            self.message = "rien sous le curseur : viser une face pour y poser le nœud".into();
            return;
        };
        let r = gestes::ReglageSymetrie {
            centre: Some(n),
            active: true,
            ..self.symetrie
        };
        if self.regler_symetrie(r) {
            self.message = format!(
                "nœud de symétrie en {} · {}",
                gestes::nom_du_noeud(n),
                r.resume()
            );
        }
    }

    /// Le clic droit, ou « Retirer le nœud » : plus de symétrie. Le réglage
    /// des miroirs reste, pour le prochain nœud.
    pub fn retirer_noeud_symetrie(&mut self) {
        if self.symetrie.centre.take().is_some() {
            self.message = "nœud de symétrie retiré".into();
        }
    }

    /// **Enveloppe un geste dans la symétrie**, s'il y en a une : la même
    /// commande, répétée par le fil sur chaque image, en UNE entrée de
    /// journal. Un réglage qui ne tient pas — `regler_symetrie` y veille,
    /// mais le nœud peut venir d'ailleurs — REFUSE le geste plutôt que de le
    /// poser seul : un geste posé sans ses images serait asymétrique en
    /// silence, et c'est le seul défaut qu'on ne verrait pas tout de suite.
    pub(crate) fn symetriser(&mut self, c: Option<Commande>) -> Option<Commande> {
        let c = c?;
        match self.symetrie.symetrie() {
            None => Some(c),
            Some(Ok(symetrie)) => Some(Commande::Symetrique {
                commande: Box::new(c),
                symetrie,
            }),
            Some(Err(e)) => {
                self.message = format!("symétrie : {e}");
                None
            }
        }
    }

    // ── les tracés : mur et dalle ───────────────────────────────────────────

    /// **Prendre un outil**, et passer dans SON mode : un pinceau fait passer
    /// au Monde, un mur au Dessin. C'est ce que font le rail, les raccourcis
    /// et les menus — jamais `self.outil = …`, qui laisserait l'outil d'un
    /// mode en main dans l'autre. L'outil qu'il REMPLACE dans ce mode lâche
    /// ce qu'il avait en cours ; celui de l'autre mode garde le sien.
    pub fn choisir_outil(&mut self, o: Outil) {
        self.choisir_mode(o.mode());
        match self.outil_en_main() {
            Some(avant) if avant != o => self.lacher_l_outil(avant),
            Some(_) => {}
            // Un outil de sélection n'a pas de points en attente, mais un
            // geste en cours, si : il ne passe pas à l'outil qu'on prend.
            None => self.lacher_les_gestes(),
        }
        self.outil = o;
        if o.mode() == Mode::Edition {
            self.main_au_monde = true;
        }
        self.allumer_le_plan_pour(o);
    }

    /// Un outil de TRACÉ allume le plan de référence : c'est sur lui qu'on
    /// clique, et le voir quadrillé dit où le mur ira. Le volume aussi : le
    /// plan est le SOL de SketchUp, où l'on trace quand il n'y a encore rien
    /// à viser — un bloc gagne toujours.
    fn allumer_le_plan_pour(&mut self, o: Outil) {
        if o.trace() || o == Outil::Volume {
            self.plan.actif = true;
        }
    }

    /// **Prendre un outil de SÉLECTION**, au Monde : l'outil que la main
    /// tenait se lâche, avec ce qu'il avait en cours.
    pub fn choisir_selection(&mut self, o: OutilSelection) {
        self.choisir_mode(Mode::Edition);
        match self.outil_en_main() {
            Some(avant) => self.lacher_l_outil(avant),
            None => self.lacher_les_gestes(),
        }
        self.main_au_monde = false;
        self.outil_selection = o;
        self.lasso = None;
    }

    /// **Ce qu'un outil lâché avait EN COURS** : les gestes que la main
    /// tenait, et ses points en attente — qu'aucun aperçu ne montrerait plus
    /// et qu'Entrée ne poserait plus. Seulement les SIENS : l'outil de
    /// l'autre mode garde les siens, qui l'attendent.
    fn lacher_l_outil(&mut self, o: Outil) {
        self.lacher_les_gestes();
        if o.trace() || o == Outil::Volume {
            self.polyligne = Polyligne::default();
            // Ses points viennent de partir avec la polyligne.
            self.volume_en_main.lacher();
        }
        if o == Outil::Chemin {
            // « Reprendre » rend le dernier chemin POSÉ, pas celui-là.
            self.noeuds_chemin.clear();
        }
    }

    /// **Les gestes que la souris ou le clavier TENAIENT** : ce qui est
    /// tapé, un trait, un tirage (la sélection de départ revient), une
    /// extrusion, une face de volume tirée (elle se rouvre). Aucun ne
    /// survit à un changement d'outil ni de mode : il suivrait la souris
    /// pour un outil qu'on ne tient plus.
    fn lacher_les_gestes(&mut self) {
        self.saisie = gestes::Saisie::default();
        self.trait_en_cours = None;
        if let Some(t) = self.tirage.take() {
            self.selection = t.depart;
        }
        self.extrusion = None;
        self.face_survolee = None;
        self.volume_en_main.poussee = None;
        // Une mesure FIGÉE reste — on mesure, puis on construit à cette
        // distance ; celle qui suivait la souris n'a plus de souris.
        if self.metre.is_some_and(|m| !m.fige) {
            self.metre = None;
        }
    }

    /// Le point qu'un clic de tracé poserait : la colonne visée SUR le plan,
    /// couchée sur un axe si elle en est assez proche.
    ///
    /// **Le second point d'une figure ne se couche pas.** Coucher la
    /// diagonale d'un rectangle l'aplatirait — un rectangle de 10 × 3 visé de
    /// loin tomberait dans les 22,5° et sortirait en segment —, et le rayon
    /// d'un cercle n'a pas d'axe.
    pub fn point_de_trace(&self) -> Option<[i32; 2]> {
        let v = self.vise_du_trace()?;
        Some(match self.mode_de_trace {
            ModeDeTrace::Polyligne => self.polyligne.suivant(v),
            _ => v,
        })
    }

    /// **Ce que font les boutons**, pour la barre d'état : la légende de
    /// l'outil — sauf pour un tracé en figure, dont les deux clics ne sont
    /// pas les « sommets » d'une polyligne : la barre dit ceux de la figure.
    pub fn legende(&self) -> std::borrow::Cow<'static, str> {
        let en_main = self.outil_en_main();
        let legende = match en_main {
            None => self.outil_selection.legende(),
            Some(o) => o.legende(),
        };
        let figure = self.mode_de_trace.deux_clics();
        match (en_main, figure) {
            (Some(Outil::Volume), Some(clics)) => format!(
                "gauche : {clics} sur la face visée, puis tirer ou pousser et cliquer · droit : \
                 rouvrir la face, puis retirer le premier point"
            )
            .into(),
            (Some(Outil::Suivre), Some(clics)) => format!(
                "gauche : {clics} — la sélection le suit · droit : retirer le premier point"
            )
            .into(),
            (Some(o), Some(clics)) if o.trace() => format!(
                "gauche : {clics} · droit : retirer le premier point · Ctrl + gauche : choisir \
                 l'élément visé"
            )
            .into(),
            _ => legende.into(),
        }
    }

    /// **La figure que le prochain clic poserait**, depuis le premier point
    /// — ou pourquoi elle serait refusée. `None` en polyligne, avant le
    /// premier point, ou sans case visée.
    pub fn figure_en_cours(&self) -> Option<Result<Vec<[i32; 2]>, tf_ops::trace::Refus>> {
        let a = self.premier_point_de_figure()?;
        gestes::figure(
            self.mode_de_trace,
            a,
            self.point_de_trace()?,
            self.reglage_de_figure(),
        )
    }

    /// **Le tracé que SUIVRE enverrait**, depuis ce qui est posé et la
    /// souris : la figure de premier point posé, ou la polyligne prolongée
    /// jusqu'à la case visée, ouverte. Ce que le moteur refuserait se dit
    /// avec ses mots. `None` avec un autre outil, ou tant qu'il n'y a pas
    /// deux points.
    pub fn directrice_en_cours(&self) -> Option<Result<Directrice, String>> {
        if self.outil != Outil::Suivre {
            return None;
        }
        let souris = self.point_de_trace();
        if !self.mode_de_trace.par_points() {
            let (a, b) = (self.premier_point_de_figure()?, souris?);
            let d = gestes::directrice(self.mode_de_trace, a, b, self.reglage_de_figure())?;
            return Some(d.and_then(|d| gestes::enrouler(d, self.montee_de_suivre, a, b)));
        }
        let mut points = self.polyligne.points.clone();
        let mut hauteurs = self.polyligne.hauteurs().map(<[i32]>::to_vec);
        if let Some(q) = souris.filter(|q| points.last() != Some(q)) {
            points.push(q);
            if let Some(h) = &mut hauteurs {
                h.push(self.plan.y);
            }
        }
        if points.len() < 2 {
            return None;
        }
        Some(
            self.lisser(points, hauteurs, false)
                .map(|(p, h)| trace_par_points(p, h, false))
                .and_then(Directrice::normaliser),
        )
    }

    /// **Les points d'un tracé par points, tels qu'ils partent** : tels
    /// quels en polyligne ; en COURBE, la courbe qui passe par eux
    /// (`gestes::courbe`), leurs hauteurs suivant. Le seul endroit où la
    /// courbe se calcule pour partir — le mur, la dalle, le toit, le volume
    /// et Suivre le lisent tous.
    fn lisser(
        &self,
        points: Vec<[i32; 2]>,
        hauteurs: Option<Vec<i32>>,
        fermee: bool,
    ) -> Result<gestes::PointsDeTrace, String> {
        if self.mode_de_trace == ModeDeTrace::Courbe {
            gestes::courbe(&points, hauteurs.as_deref(), fermee)
        } else {
            Ok((points, hauteurs))
        }
    }

    /// **Les points du tracé en cours, tels qu'ils partent** (`lisser`) : en
    /// courbe, `fermee` la boucle sur son premier point.
    pub fn points_du_trace(&self, fermee: bool) -> Result<Vec<[i32; 2]>, String> {
        self.lisser(self.polyligne.points.clone(), None, fermee)
            .map(|(p, _)| p)
    }

    /// **La courbe que le prochain clic poserait** : les points posés, puis la
    /// souris comme un point de plus — fermée pour une surface (dalle, toit,
    /// volume), qui l'est toujours ; ouverte pour un mur. Gardée tant que ni
    /// ses points ni la souris ne changent de case : l'aperçu la relit à
    /// chaque image. `None` hors du mode courbe, ou avant deux points.
    pub fn courbe_en_cours(&self) -> Option<CourbeDeLApercu> {
        if self.mode_de_trace != ModeDeTrace::Courbe {
            return None;
        }
        let mut points = self.polyligne.points.clone();
        if let Some(q) = self.point_de_trace().filter(|q| points.last() != Some(q)) {
            points.push(q);
        }
        if points.len() < 2 {
            return None;
        }
        let fermee = !matches!(self.outil, Outil::Mur | Outil::Suivre);
        let mut m = self.memo_courbe.borrow_mut();
        if let Some((p, f, c)) = &m.dernier {
            if *p == points && *f == fermee {
                return Some(c.clone());
            }
        }
        let c = Arc::new(gestes::courbe(&points, None, fermee).map(|(p, _)| p));
        m.calculs += 1;
        m.dernier = Some((points, fermee, c.clone()));
        Some(c)
    }

    /// Combien de fois la courbe de l'aperçu a été recalculée — ce qui doit
    /// rester rare se compte.
    pub fn calculs_de_la_courbe(&self) -> u64 {
        self.memo_courbe.borrow().calculs
    }

    /// **La hauteur d'où part le tracé de Suivre en cours**, en y : celle du
    /// plan au premier clic d'une polyligne qui monte ; sinon le plan. La
    /// vue y pose la hauteur 0 du tracé.
    pub fn hauteur_de_depart_du_trace(&self) -> i32 {
        match (self.mode_de_trace, self.polyligne.hauteurs()) {
            (m, Some([y, ..])) if m.par_points() => *y,
            _ => self.plan.y,
        }
    }

    /// **La bande que `d` ferait balayer à la sélection** — `None` sans
    /// sélection. Mesurée par la règle du moteur (`Champ::ecart`,
    /// `suivre::etendue`) sur chaque colonne de la boîte, et gardée.
    pub fn bande_de(&self, d: &Directrice) -> Option<Bande> {
        let sel = self.selection.boite()?;
        let mut m = self.memo_bande.borrow_mut();
        if let Some((dd, s, b)) = &m.dernier {
            if dd == d && *s == sel {
                return Some(*b);
            }
        }
        let champ = d.champ();
        let (sx, _, sz) = sel.size();
        let colonnes = u64::from(sx) * u64::from(sz);
        let b = if colonnes.saturating_mul(champ.sources() as u64) > ECARTS_APERCU {
            Bande::TropGrande
        } else {
            let (x0, z0) = (i64::from(sel.min.x), i64::from(sel.min.z));
            let ecarts = (0..i64::from(sz)).flat_map(|dz| {
                let champ = &champ;
                (0..i64::from(sx)).filter_map(move |dx| champ.ecart(x0 + dx, z0 + dz))
            });
            match tf_ops::suivre::etendue(ecarts) {
                Some((lo, hi)) => Bande::De(lo, hi),
                None => Bande::HorsDuTrace,
            }
        };
        m.mesures += 1;
        m.dernier = Some((d.clone(), sel, b));
        Some(b)
    }

    /// Combien de fois la bande de l'aperçu a été mesurée — ce qui doit
    /// rester rare se compte.
    pub fn mesures_de_bande(&self) -> u64 {
        self.memo_bande.borrow().mesures
    }

    /// **Ce que la figure règle sans un clic** : les côtés du polygone,
    /// l'angle de l'arc, et si l'outil trace une LIGNE — le mur et Suivre,
    /// qui suivent un arc au lieu de prendre sa part de tarte.
    pub fn reglage_de_figure(&self) -> gestes::ReglageFigure {
        gestes::ReglageFigure {
            cotes: self.cotes_du_polygone,
            angle: self.angle_de_l_arc,
            ligne: matches!(self.outil, Outil::Mur | Outil::Suivre),
            sommets: self.outil == Outil::Suivre,
        }
    }

    /// **La figure en cours se ferme-t-elle ?** Toutes, sauf l'arc d'un
    /// mur : le mur part OUVERT, et l'aperçu ne trace pas de corde.
    pub fn figure_fermee(&self) -> bool {
        self.mode_de_trace.fermee(self.reglage_de_figure().ligne)
    }

    /// Le premier point d'une figure en cours : le SEUL point posé — le
    /// second la finit. `None` sans point, ou avec plusieurs : une
    /// polyligne, ou la face d'un volume déjà fermée, que le pousser-tirer
    /// tient.
    fn premier_point_de_figure(&self) -> Option<[i32; 2]> {
        match *self.polyligne.points.as_slice() {
            [a] => Some(a),
            _ => None,
        }
    }

    /// **Passe au mode de tracé suivant** (R) : polyligne, courbe,
    /// rectangle, ellipse, cercle, polygone, arc.
    pub fn basculer_trace(&mut self) -> bool {
        self.choisir_mode_de_trace(self.mode_de_trace.suivant())
    }

    /// **Prend le mode de tracé `m`.** Refusé au milieu d'une polyligne de
    /// plus d'un point : une figure n'a qu'un premier point, et jeter les
    /// autres en silence serait perdre ce qu'on vient de cliquer. Un point
    /// seul reste, et devient le coin ou le centre de la figure.
    pub fn choisir_mode_de_trace(&mut self, m: ModeDeTrace) -> bool {
        if self.mode_de_trace.par_points() && !m.par_points() && self.polyligne.points.len() > 1 {
            self.message = "finir ou abandonner la polyligne avant de tracer une figure — une \
                            figure n'a qu'un premier point"
                .into();
            return false;
        }
        self.mode_de_trace = m;
        self.saisie = gestes::Saisie::default();
        self.message = match m {
            ModeDeTrace::Polyligne => "tracé par points".into(),
            ModeDeTrace::Courbe => "tracé en courbe : un point par clic, la courbe passe par \
                                    chacun — le premier la ferme, le dernier ou Entrée la finit"
                .into(),
            ModeDeTrace::Rectangle => {
                "tracé en rectangle : deux coins opposés, ou « 5,3 » puis Entrée".into()
            }
            ModeDeTrace::Ellipse => "tracé en ellipse : deux coins de sa boîte — un carré donne \
                                     un cercle —, ou « 21,15 » puis Entrée"
                .into(),
            ModeDeTrace::Cercle => "tracé en cercle : le centre, puis un point de l'anneau — ou \
                                    un rayon tapé, puis Entrée"
                .into(),
            ModeDeTrace::Polygone => format!(
                "tracé en polygone à {} côtés : le centre, puis un sommet — ou un rayon tapé, \
                 puis Entrée",
                self.cotes_du_polygone
            ),
            ModeDeTrace::Arc => format!(
                "tracé en {} de {}° : le centre, puis le milieu de l'arc — ou un rayon tapé, puis \
                 Entrée",
                self.nom_de_l_arc(),
                self.angle_de_l_arc
            ),
        };
        true
    }

    /// Ce que l'arc trace avec l'outil en main : l'arc d'un mur, le secteur
    /// d'une surface.
    fn nom_de_l_arc(&self) -> &'static str {
        if self.reglage_de_figure().ligne {
            "arc"
        } else {
            "secteur"
        }
    }

    /// **Un clic de tracé.** Rend la commande quand le clic FINIT le tracé —
    /// sur le premier point (fermé) ou sur le dernier (ouvert).
    pub fn cliquer_trace(&mut self) -> Option<Commande> {
        let Some(p) = self.point_de_trace() else {
            self.message = if self.plan.actif {
                "le plan de référence n'est pas sous le curseur".into()
            } else {
                "un tracé se pose sur le plan de référence : l'allumer (rail, en bas)".into()
            };
            return None;
        };
        self.poser_point(p)
    }

    fn poser_point(&mut self, p: [i32; 2]) -> Option<Commande> {
        if let Some(&a) = self.polyligne.points.first() {
            let reglage = self.reglage_de_figure();
            if self.outil == Outil::Suivre {
                if let Some(d) = gestes::directrice(self.mode_de_trace, a, p, reglage) {
                    let d = d.and_then(|d| gestes::enrouler(d, self.montee_de_suivre, a, p));
                    return self.finir_directrice(d);
                }
            } else if let Some(f) = gestes::figure(self.mode_de_trace, a, p, reglage) {
                return self.finir_figure(a, f);
            }
        } else if !self.mode_de_trace.par_points() {
            self.polyligne.points.push(p);
            self.polyligne.hauteurs.push(self.plan.y);
            let [u, v] = self.noms_du_trace();
            let suite = match self.mode_de_trace {
                ModeDeTrace::Rectangle => {
                    "le coin opposé pose le rectangle, ou « 5,3 » puis Entrée".to_string()
                }
                ModeDeTrace::Ellipse => {
                    "le coin opposé pose l'ellipse inscrite, ou « 21,15 » puis Entrée".into()
                }
                ModeDeTrace::Cercle => {
                    "un point de l'anneau pose le cercle, ou un rayon puis Entrée".into()
                }
                ModeDeTrace::Arc => format!(
                    "le milieu de l'arc pose le {} de {}°, ou un rayon puis Entrée",
                    self.nom_de_l_arc(),
                    self.angle_de_l_arc
                ),
                _ => format!(
                    "un sommet pose le polygone à {} côtés, ou un rayon puis Entrée",
                    self.cotes_du_polygone
                ),
            };
            let nom = if self.mode_de_trace.depuis_le_centre() {
                "centre"
            } else {
                "coin 1"
            };
            self.message = format!("{nom} : {u} {}, {v} {} — {suite}", p[0], p[1]);
            return None;
        }
        match self.polyligne.cliquer(p, self.plan.y) {
            Clic::Ajoute => {
                let [u, v] = self.noms_du_trace();
                self.message = format!(
                    "point {} : {u} {}, {v} {} — Entrée pour finir, un chiffre pour une longueur",
                    self.polyligne.points.len(),
                    p[0],
                    p[1]
                );
                None
            }
            // Une face de volume est toujours FERMÉE, comme une dalle : le
            // premier point et le dernier la ferment tous les deux.
            Clic::Ferme | Clic::Finit if self.outil == Outil::Volume => {
                self.fermer_volume(None);
                None
            }
            Clic::Ferme => self.finir_trace(true),
            Clic::Finit => self.finir_trace(false),
        }
    }

    /// **La figure de premier point `a` part.** Refusée — par sa taille, par
    /// le générateur, par le moteur —, elle RESTE sur son premier point : le
    /// clic suivant en repose une autre, comme une polyligne refusée garde
    /// ses points.
    fn finir_figure(
        &mut self,
        a: [i32; 2],
        figure: Result<Vec<[i32; 2]>, tf_ops::trace::Refus>,
    ) -> Option<Commande> {
        let points = match figure {
            Ok(p) => p,
            Err(e) => {
                self.message = e.to_string();
                return None;
            }
        };
        // L'arc d'un mur part OUVERT, comme une polyligne finie sur son
        // dernier point : le refermer ajouterait sa corde.
        let ferme = points.len() > 2 && self.figure_fermee();
        self.polyligne.points = points;
        // La figure d'un volume ne part pas au moteur : elle FERME la face.
        if self.outil == Outil::Volume {
            if !self.fermer_volume(Some(a)) {
                self.polyligne.points = vec![a];
            }
            return None;
        }
        let c = self.finir_trace(ferme);
        if c.is_none() {
            self.polyligne.points = vec![a];
        }
        c
    }

    /// **Le tracé de SUIVRE part, et la sélection le suit** — le profil
    /// qu'elle est, sous sa forme, balayé le long de la directrice. Ce qui
    /// se refuse ici garde le tracé, comme une figure refusée garde son
    /// premier point : sans sélection, ou une directrice que le moteur
    /// refuserait, dite avec ses mots (`Directrice::normaliser`). Répété en
    /// symétrie : la directrice se reflète avec la forme.
    fn finir_directrice(&mut self, d: Result<Directrice, String>) -> Option<Commande> {
        let d = match d {
            Ok(d) => d,
            Err(m) => {
                self.message = m;
                return None;
            }
        };
        let Some(sel) = self.selection.boite() else {
            self.message = "sélectionner d'abord le PROFIL (Édition) : une tranche en travers \
                            du tracé, qui sera balayée le long de lui"
                .into();
            return None;
        };
        if self.bande_de(&d) == Some(Bande::HorsDuTrace) {
            self.message = tf_ops::suivre::HORS_DU_TRACE.into();
            return None;
        }
        let mut params = Params::new();
        params.poser("trace", Valeur::Directrice(d));
        let c = Commande::Appliquer {
            op: "suivre",
            params,
            sel,
            forme: self.forme_de_la_selection(&sel, true),
            compter: self.compter,
            seed: self.seed,
        };
        self.polyligne = Polyligne::default();
        self.saisie = gestes::Saisie::default();
        self.symetriser(Some(c))
    }

    /// **La longueur tapée** : le point suivant, à tant de blocs du dernier,
    /// dans la direction que montre la souris. En rectangle : ses deux
    /// dimensions, depuis le premier coin.
    pub fn appliquer_longueur(&mut self) -> Option<Commande> {
        match self.mode_de_trace.grandeur() {
            gestes::Grandeur::Dimensions => return self.appliquer_dimensions(),
            gestes::Grandeur::Rayon => return self.appliquer_rayon(),
            gestes::Grandeur::Longueur => {}
        }
        let Some(l) = self.saisie.valeur() else {
            if self.saisie.dimensions().is_some() {
                self.message =
                    "deux dimensions, c'est un rectangle (R) — un segment n'a qu'une longueur"
                        .into();
                self.saisie = gestes::Saisie::default();
                return None;
            }
            self.message = "une longueur se compte en blocs, à partir de 1".into();
            self.saisie = gestes::Saisie::default();
            return None;
        };
        let &dernier = self.polyligne.points.last()?;
        let Some(vers) = self.vise_du_trace() else {
            self.message = "montrer la DIRECTION avec la souris, sur le plan".into();
            return None;
        };
        let Some(p) = gestes::a_distance(dernier, vers, l) else {
            self.message = "la souris est sur le dernier point : aucune direction".into();
            return None;
        };
        self.saisie = gestes::Saisie::default();
        // Un segment d'un bloc est le dernier point lui-même : le reposer
        // FINIRAIT le tracé, ce qu'une longueur tapée ne veut pas dire.
        if p == dernier {
            self.message = "un segment d'un bloc est le point lui-même — rien d'ajouté".into();
            return None;
        }
        self.poser_point(p)
    }

    /// **Les dimensions tapées d'un rectangle** : « 5,3 » pose une pièce de 5
    /// sur 3 depuis le premier coin, du côté que montre la souris — « 5 » un
    /// carré. Sans souris sur le plan, vers l'est et le sud : un rectangle
    /// tapé n'a pas BESOIN de direction pour exister. Une ellipse tapée est
    /// celle de cette boîte.
    fn appliquer_dimensions(&mut self) -> Option<Commande> {
        let Some((lx, lz)) = self.saisie.dimensions() else {
            self.message = "des dimensions se comptent en blocs, à partir de 1 : « 5,3 »".into();
            self.saisie = gestes::Saisie::default();
            return None;
        };
        let a = self.premier_point_de_figure()?;
        let vers = self.vise_du_trace().unwrap_or(a);
        let b = gestes::coin_tape(a, vers, lx, lz)?;
        self.saisie = gestes::Saisie::default();
        if self.outil == Outil::Suivre {
            let d = gestes::directrice(self.mode_de_trace, a, b, self.reglage_de_figure())?;
            return self.finir_directrice(d);
        }
        let f = gestes::figure(self.mode_de_trace, a, b, self.reglage_de_figure())?;
        self.finir_figure(a, f)
    }

    /// **Le rayon tapé d'un cercle, d'un polygone ou d'un arc**, depuis le
    /// centre — le polygone et l'arc tournés vers la souris ; sans elle, un
    /// côté du polygone face au nord, l'arc au nord.
    fn appliquer_rayon(&mut self) -> Option<Commande> {
        let Some(r) = self.saisie.valeur() else {
            self.message = "un rayon se compte en blocs, à partir de 1 — un seul nombre".into();
            self.saisie = gestes::Saisie::default();
            return None;
        };
        let a = self.premier_point_de_figure()?;
        let vers = self.vise_du_trace().unwrap_or(a);
        self.saisie = gestes::Saisie::default();
        let reglage = self.reglage_de_figure();
        if self.outil == Outil::Suivre {
            let d = gestes::directrice_de_rayon(self.mode_de_trace, a, vers, r, reglage)?;
            let d = d.and_then(|d| gestes::enrouler(d, self.montee_de_suivre, a, vers));
            return self.finir_directrice(d);
        }
        let f = gestes::figure_de_rayon(self.mode_de_trace, a, vers, r, reglage)?;
        self.finir_figure(a, f)
    }

    /// La case que vise un TRACÉ : la colonne sur le niveau pour le mur, la
    /// dalle et le toit ; la case dans le plan de sa face pour le volume.
    fn vise_du_trace(&self) -> Option<[i32; 2]> {
        if self.outil == Outil::Volume {
            self.vise.pour_le_volume.map(|(uv, _)| uv)
        } else {
            self.vise.au_niveau
        }
    }

    /// Les noms des deux coordonnées d'un point de tracé : `x` et `z` sur le
    /// niveau, celles du plan de sa face pour un volume — « z 4, y 70 » sur
    /// un mur qui regarde l'est.
    pub fn noms_du_trace(&self) -> [&'static str; 2] {
        match (self.outil, self.volume_en_main.plan) {
            (Outil::Volume, Some(p)) => p.noms(),
            _ => ["x", "z"],
        }
    }

    // ── le volume ───────────────────────────────────────────────────────────

    /// **Le clic gauche du Volume.** En traçant : un point sur la face — le
    /// premier fixe son plan, celui qui retombe sur le premier (ou sur le
    /// dernier) la FERME. La face fermée : le clic pose le volume tiré, ou
    /// creuse le volume poussé.
    pub fn cliquer_volume(&mut self) -> Option<Commande> {
        if self.volume_en_main.poussee.is_some() {
            return self.finir_volume();
        }
        let Some(p) = self.point_de_trace() else {
            self.message = if self.volume_en_main.plan.is_some() {
                "le plan de la face n'est pas sous le curseur".into()
            } else {
                "rien sous le curseur : viser une face, ou le plan de référence".into()
            };
            return None;
        };
        if self.volume_en_main.plan.is_none() {
            self.volume_en_main.plan = self.vise.pour_le_volume.map(|(_, plan)| plan);
        }
        self.poser_point(p)
    }

    /// **La face se ferme** : ses points deviennent un polygone de son plan,
    /// et le pousser-tirer commence, à zéro couche. Son coût se juge ICI,
    /// par la règle du générateur : une face qu'il refuserait ne se ferme
    /// pas, le tracé reste en main et le message dit pourquoi — rend faux.
    /// `premier_point` : celui d'une figure, où la face rouverte reviendra.
    fn fermer_volume(&mut self, premier_point: Option<[i32; 2]>) -> bool {
        let Some(plan) = self.volume_en_main.plan else {
            return false;
        };
        // UNE couche, n'importe laquelle — 0 est dans tout monde : les
        // rangées d'une face n'en dépendent pas, sauf la hauteur du monde,
        // qui ôte d'un mur ce qui en sort.
        let h = self.hauteur_du_monde();
        let points = match self.points_du_trace(true) {
            Ok(p) => p,
            Err(e) => {
                self.message = e;
                return false;
            }
        };
        let face = match tf_ops::trace::prisme(&points, plan.axe(), 0, 0, (h.min_y, h.max_y)) {
            Ok(f) => f,
            Err(e) => {
                self.message = e.to_string();
                return false;
            }
        };
        if face.est_vide() {
            self.message = "la face est hors du monde : rien à tirer ni à pousser".into();
            return false;
        }
        self.saisie = gestes::Saisie::default();
        self.message = format!(
            "face fermée — {} case(s) · tirer pour un volume, pousser pour creuser, ou taper \
             des couches puis Entrée{}",
            face.cases(),
            self.rappel_de_la_derniere()
        );
        self.volume_en_main.poussee = Some(crate::volume::Poussee {
            ancre: None,
            couches: 0,
            contour: Arc::new(crate::volume::contour(face.rangees())),
            cases: face.cases(),
            premier_point,
        });
        true
    }

    /// **La souris tire ou pousse la face fermée**, en NDC : le glissement
    /// le long de sa normale (`glissement`). Le premier mouvement pose
    /// l'ancre là où le rayon coupe le plan, et ne bouge rien. Rend faux
    /// quand rien ne bouge — rayon parallèle à la normale, plan derrière
    /// l'œil : la dernière valeur VALIDE reste.
    pub fn tirer_volume(&mut self, camera: &tf_render::Camera, aspect: f32, ndc: [f32; 2]) -> bool {
        let (Some(plan), Some(x)) = (
            self.volume_en_main.plan,
            self.volume_en_main.poussee.as_mut(),
        ) else {
            return false;
        };
        let (o, d) = camera.rayon(ndc, aspect);
        let Some(ancre) = x.ancre else {
            x.ancre = plan.couper(o, d);
            return false;
        };
        let Some(n) = glissement(ancre, plan.face, o, d) else {
            return false;
        };
        let m = crate::volume::COUCHES_MAX;
        x.couches = n.clamp(-m, m);
        self.message = self.texte_du_volume().unwrap_or_default();
        true
    }

    /// **Le bouton relâché pendant le pousser-tirer** — la règle du tirage :
    /// une face qui n'a pas bougé RESTE en main (le clic-déplacer-clic de
    /// SketchUp) ; tirée bouton enfoncé, elle part au relâchement, sauf si
    /// des chiffres tapés décident à la place de la souris.
    pub fn relacher_volume(&mut self) -> Option<Commande> {
        let x = self.volume_en_main.poussee.as_ref()?;
        if x.couches == 0 || !self.saisie.vide() {
            return None;
        }
        self.poser_volume()
    }

    /// **Entrée avec le Volume** : des chiffres tapés d'abord — un côté de
    /// la face, ou les couches du pousser-tirer —, sinon ce que ferait le
    /// clic : fermer la face, ou poser le volume.
    fn finir_volume(&mut self) -> Option<Commande> {
        if self.volume_en_main.poussee.is_some() {
            if self.saisie.vide() {
                return self.poser_volume();
            }
            return self.finir_volume_tape();
        }
        if !self.saisie.vide() {
            return self.appliquer_longueur();
        }
        if self.polyligne.points.is_empty() {
            self.message = "rien à fermer : poser des points sur une face".into();
            return None;
        }
        // Une figure n'a que son premier point : Entrée fait ce que ferait
        // le clic, vers la souris.
        if !self.mode_de_trace.par_points() {
            return self.cliquer_volume();
        }
        self.fermer_volume(None);
        None
    }

    /// **Des couches tapées pendant le pousser-tirer** : leur SENS suit la
    /// souris — tirée, la face est tirée de N ; poussée, poussée de N —,
    /// comme pour l'extrusion.
    fn finir_volume_tape(&mut self) -> Option<Commande> {
        let x = self.volume_en_main.poussee.as_mut()?;
        let Some(n) = self.saisie.valeur() else {
            self.message = "des couches se comptent à partir de 1".into();
            self.saisie = gestes::Saisie::default();
            return None;
        };
        let n = i32::try_from(n)
            .unwrap_or(i32::MAX)
            .min(crate::volume::COUCHES_MAX);
        x.couches = if x.couches < 0 { -n } else { n };
        self.saisie = gestes::Saisie::default();
        self.poser_volume()
    }

    /// **Le volume part** : le prisme de la face sur ses couches — posé du
    /// bloc en main s'il est tiré, creusé s'il est poussé —, en UNE
    /// opération, dont les cases se rangent dans le fil. Le refus se juge
    /// AVANT d'envoyer, par la règle du fil (`prisme`) : refusé, le volume
    /// reste en main et le message dit pourquoi.
    pub fn poser_volume(&mut self) -> Option<Commande> {
        let (Some(plan), Some(x)) = (
            self.volume_en_main.plan,
            self.volume_en_main.poussee.as_ref(),
        ) else {
            return None;
        };
        let refaite = x.couches == 0;
        let Some((n, couches)) = self
            .couches_du_volume()
            .and_then(|n| Some((n, plan.couches(n)?)))
        else {
            self.message = "rien à poser : la face n'a pas bougé — tirer ou pousser, ou taper \
                            des couches puis Entrée"
                .into();
            return None;
        };
        let monde = self.hauteur_du_monde();
        let points = match self.points_du_trace(true) {
            Ok(p) => p,
            Err(e) => {
                self.message = e;
                return None;
            }
        };
        match tf_ops::trace::prisme(
            &points,
            plan.axe(),
            couches.0,
            couches.1,
            (monde.min_y, monde.max_y),
        ) {
            Err(e) => {
                self.message = e.to_string();
                return None;
            }
            Ok(p) if p.est_vide() => {
                self.message = "le volume sort du monde : rien à poser".into();
                return None;
            }
            Ok(_) => {}
        }
        let creuser = n < 0;
        let (op, bloc) = if creuser {
            ("peindre", "minecraft:air".to_string())
        } else if self.volume_en_main.garder {
            ("ajouter", self.bloc_tirage.clone())
        } else {
            ("poser", self.bloc_tirage.clone())
        };
        let mut params = Params::new();
        params.poser("bloc", Valeur::Texte(bloc));
        let libelle = if creuser {
            "Creuser un volume"
        } else {
            "Poser un volume"
        };
        self.message = format!(
            "{libelle} : {} couche(s){}",
            n.unsigned_abs(),
            if refaite {
                " — la dernière distance"
            } else {
                ""
            }
        );
        // La saisie est déjà vide : les couches tapées la vident avant de
        // venir ici, et le relâchement comme le clic n'y viennent que sans.
        self.volume_en_main.lacher();
        self.polyligne = Polyligne::default();
        let c = self.symetriser(Some(Commande::Geste {
            libelle: libelle.into(),
            op,
            params,
            trace: crate::moteur::Trace::Prisme {
                points,
                axe: plan.axe(),
                couches,
                monde,
            },
            compter: self.compter,
            seed: self.seed,
        }));
        // Seule une distance qui PART devient la dernière.
        if c.is_some() {
            self.volume_en_main.derniere = Some(n);
        }
        c
    }

    /// **Les couches que le pousser-tirer enverrait maintenant** : celles du
    /// geste ou de la saisie, sinon — la face n'a pas bougé — la dernière
    /// distance envoyée, le double-clic de SketchUp. `None` sans face fermée,
    /// ou quand il n'y a rien à refaire : le bouton « Poser » s'éteint.
    pub fn couches_du_volume(&self) -> Option<i32> {
        match self.volume_en_main.poussee.as_ref()?.couches {
            0 => self.volume_en_main.derniere,
            n => Some(n),
        }
    }

    /// **Le bouton qui pose le volume** : son texte, et s'il agit. Une face
    /// qui n'a pas bougé le propose pour REFAIRE la dernière distance ; sans
    /// elle, il attend le geste — ou des couches tapées.
    pub fn bouton_de_pose(&self) -> (&'static str, bool) {
        let immobile = self
            .volume_en_main
            .poussee
            .as_ref()
            .is_some_and(|x| x.couches == 0);
        match (immobile, self.couches_du_volume()) {
            (true, Some(_)) => ("Refaire la dernière distance", true),
            (_, envoi) => ("Poser", envoi.is_some()),
        }
    }

    /// Ce qu'un clic sans bouger refera, en mots, à la suite d'un message —
    /// vide quand il n'y a pas encore de dernière distance.
    fn rappel_de_la_derniere(&self) -> String {
        match self.volume_en_main.derniere {
            None => String::new(),
            Some(d) => format!(
                " · un clic sans bouger, ou Entrée : la dernière distance, {} de {} couche(s)",
                if d > 0 { "tirée" } else { "poussée" },
                d.unsigned_abs()
            ),
        }
    }

    /// Ce que le pousser-tirer en main vaut, en mots — `None` sans face
    /// fermée.
    pub fn texte_du_volume(&self) -> Option<String> {
        let plan = self.volume_en_main.plan?;
        let x = self.volume_en_main.poussee.as_ref()?;
        let n = x.couches;
        let total = x.cases.saturating_mul(n.unsigned_abs() as u64);
        Some(match n {
            0 => format!(
                "face fermée, {} case(s) — tirer vers {} pour un volume, pousser pour creuser{}",
                x.cases,
                plan.face.avec_article(),
                self.rappel_de_la_derniere()
            ),
            n if n > 0 => format!(
                "tirée de {n} couche(s) vers {} : {total} case(s) à poser",
                plan.face.avec_article()
            ),
            n => format!(
                "poussée de {} couche(s) vers {} : {total} case(s) à creuser",
                n.unsigned_abs(),
                plan.face.opposee().avec_article()
            ),
        })
    }

    // ── les types de murs et de dalles ───────────────────────────────────────

    /// La catégorie que l'outil trace — `None` hors du mur et de la dalle.
    pub fn categorie_de_l_outil(&self) -> Option<Categorie> {
        match self.outil {
            Outil::Mur => Some(Categorie::Mur),
            Outil::Dalle => Some(Categorie::Dalle),
            Outil::Ouverture => Some(Categorie::Ouverture),
            Outil::Toit => Some(Categorie::Toit),
            _ => None,
        }
    }

    /// L'outil qui pose une catégorie — l'inverse du précédent.
    pub fn outil_de(c: Categorie) -> Outil {
        match c {
            Categorie::Mur => Outil::Mur,
            Categorie::Dalle => Outil::Dalle,
            Categorie::Ouverture => Outil::Ouverture,
            Categorie::Toit => Outil::Toit,
        }
    }

    pub fn type_en_main(&self, c: Categorie) -> &TypeEnMain {
        match c {
            Categorie::Mur => &self.type_mur,
            Categorie::Dalle => &self.type_dalle,
            Categorie::Ouverture => &self.type_ouverture,
            Categorie::Toit => &self.type_toit,
        }
    }

    pub fn type_en_main_mut(&mut self, c: Categorie) -> &mut TypeEnMain {
        match c {
            Categorie::Mur => &mut self.type_mur,
            Categorie::Dalle => &mut self.type_dalle,
            Categorie::Ouverture => &mut self.type_ouverture,
            Categorie::Toit => &mut self.type_toit,
        }
    }

    /// **Le fil a publié le document des éléments.** Le type en main le
    /// suit : il y trouve son numéro s'il n'en avait pas (le premier tracé
    /// vient de le créer), le perd si son type a disparu (un Ctrl+Z a défait
    /// sa création — les champs restent, le prochain tracé le recrée), et
    /// prend les valeurs du document quand elles ont changé sous lui, sauf si
    /// des modifications à lui attendaient.
    pub fn suivre_elements(&mut self, el: crate::moteur::Elements) {
        if el.version == self.elements.version {
            return;
        }
        self.elements = el;
        let doc = Arc::clone(&self.elements.doc);
        for t in [
            &mut self.type_mur,
            &mut self.type_dalle,
            &mut self.type_ouverture,
            &mut self.type_toit,
        ] {
            t.retrouver(&doc);
            let Some(id) = t.id else { continue };
            let Some(d) = doc.type_(id) else {
                t.oublier_le_document();
                continue;
            };
            let neuf = (d.nom.clone(), d.gabarit.clone());
            if t.vu.as_ref() == Some(&neuf) {
                continue;
            }
            let attendait = t.vu.as_ref().is_some_and(|(n, g)| !t.dit(n, g));
            if !attendait || t.dit(&neuf.0, &neuf.1) {
                t.nom = neuf.0.clone();
                t.gabarit = neuf.1.clone();
            }
            t.vu = Some(neuf);
        }
        // L'élément choisi suit par la même règle ; disparu — retiré, ou sa
        // pose défaite par un Ctrl+Z —, il se lâche, et ça se DIT à la suite
        // du compte rendu de l'action, qui vient d'arriver.
        if let Some(ch) = &mut self.element_choisi {
            match doc.element(ch.id()) {
                Some(e) => ch.suivre(e),
                None => {
                    let id = ch.id();
                    self.element_choisi = None;
                    let dit = format!("l'élément n° {id} n'est plus là — plus d'élément choisi");
                    if self.message.is_empty() {
                        self.message = dit;
                    } else {
                        self.message = format!("{} · {dit}", self.message);
                    }
                }
            }
        }
    }

    /// Où en est le type en main de `c`, comparé au document.
    pub fn etat_du_type(&self, c: Categorie) -> EtatDuType {
        let t = self.type_en_main(c);
        let g = match t.gabarit.normaliser() {
            Ok(g) => g,
            Err(e) => return EtatDuType::Invalide(e),
        };
        let Some(d) = t.id.and_then(|id| self.elements.doc.type_(id)) else {
            return EtatDuType::Neuf;
        };
        if g != d.gabarit {
            EtatDuType::Modifie {
                elements: self.elements.doc.elements_de(d.id).count(),
            }
        } else if t.dit(&d.nom, &d.gabarit) {
            EtatDuType::AJour
        } else {
            EtatDuType::Renomme
        }
    }

    /// Un type du document devient le type en main de sa catégorie.
    pub fn choisir_type(&mut self, id: u64) {
        let Some(t) = self.elements.doc.type_(id) else {
            return;
        };
        let m = TypeEnMain::du_document(t);
        let c = m.categorie();
        *self.type_en_main_mut(c) = m;
    }

    /// Un modèle devient le type en main. Si le monde a déjà son identique —
    /// un premier tracé l'y a créé —, c'est lui : la fiche montre ses
    /// éléments, et le tracé suivant le désigne.
    pub fn choisir_modele(&mut self, c: Categorie, i: usize) {
        let mut t = TypeEnMain::modele(c, i);
        t.retrouver(&self.elements.doc);
        if let Some(d) = t.id.and_then(|id| self.elements.doc.type_(id)) {
            t = TypeEnMain::du_document(d);
        }
        *self.type_en_main_mut(c) = t;
    }

    /// Les champs reprennent les valeurs du document.
    pub fn annuler_modifications(&mut self, c: Categorie) {
        if let Some(id) = self.type_en_main(c).id {
            self.choisir_type(id);
        }
    }

    /// **Applique les modifications du type en main** — tous ses éléments
    /// suivent, dans toutes les dimensions, en une entrée de journal.
    pub fn demande_mettre_a_jour_type(&self, c: Categorie) -> Option<Commande> {
        let t = self.type_en_main(c);
        let id = t.id?;
        match self.etat_du_type(c) {
            EtatDuType::Renomme | EtatDuType::Modifie { .. } => {
                Some(Commande::Element(ActionElement::ModifierType {
                    id,
                    nom: t.nom.clone(),
                    gabarit: t.gabarit.clone(),
                }))
            }
            _ => None,
        }
    }

    /// **Un type de plus, depuis les champs** — « Dupliquer ». Le type en main
    /// devient le neuf, sans numéro jusqu'à ce que le document le publie :
    /// son nom est celui que le moteur lui donnera, donc la publication le
    /// retrouve.
    pub fn dupliquer_type(&mut self, c: Categorie) {
        let gabarit = match self.type_en_main(c).gabarit.normaliser() {
            Ok(g) => g,
            Err(e) => {
                self.message = format!("dupliquer : {e}");
                return;
            }
        };
        let nom = self.elements.doc.nom_libre(&self.type_en_main(c).nom);
        let t = self.type_en_main_mut(c);
        *t = TypeEnMain::avec(None, nom.clone(), gabarit.clone());
        self.demande = Some(Commande::Element(ActionElement::CreerType { nom, gabarit }));
    }

    /// Supprime le type en main — seulement si plus rien ne l'emploie.
    pub fn demande_supprimer_type(&self, c: Categorie) -> Option<Commande> {
        let id = self.type_en_main(c).id?;
        if self.elements.doc.elements_de(id).next().is_some() {
            return None;
        }
        Some(Commande::Element(ActionElement::SupprimerType { id }))
    }

    /// **L'élément sous le curseur** — le dernier posé qui couvre la case
    /// visée, par la règle du document. Jamais sur le plan : de l'air n'est
    /// pas un mur.
    pub fn element_vise(&self) -> Option<&elements::Element> {
        if self.vise.sur_le_plan {
            return None;
        }
        let c = self.vise.case?;
        self.elements.doc.element_en(&DIMENSION_VUE, c)
    }

    /// **Le type du mur visé devient le type en main** — la pipette de Revit
    /// (« sélectionner les occurrences »), dans l'autre sens. L'outil suit la
    /// catégorie : viser une dalle depuis le mur prend l'outil Dalle.
    pub fn prendre_type_vise(&mut self) {
        let Some(e) = self.element_vise() else {
            return;
        };
        let (id, c) = (e.type_id, e.implantation.categorie());
        self.prendre_type(id, c);
    }

    /// Le type `id`, de la catégorie `c`, devient le type en main, et l'outil
    /// qui le trace passe en main.
    fn prendre_type(&mut self, id: u64, c: Categorie) {
        self.choisir_type(id);
        self.choisir_outil(Etat::outil_de(c));
        self.message = format!("en main : le type « {} »", self.type_en_main(c).nom);
    }

    /// Retire l'élément visé.
    pub fn demande_retirer_vise(&self) -> Option<Commande> {
        let id = self.element_vise()?.id;
        Some(Commande::Element(ActionElement::Supprimer { id }))
    }

    // ── l'élément choisi ────────────────────────────────────────────────────

    /// « le mur n° 3 « Colombage » » : ce que la fiche et les messages disent
    /// d'un élément.
    pub fn nommer_element(&self, e: &elements::Element) -> String {
        let nom = self
            .elements
            .doc
            .type_(e.type_id)
            .map_or("?", |t| t.nom.as_str());
        format!(
            "{} n° {} « {nom} »",
            crate::moteur::designation(e.implantation.categorie()),
            e.id
        )
    }

    /// Choisit l'élément n° `id`, sans rien dire — ce que le clic et le
    /// navigateur partagent. Seulement dans la dimension qu'on regarde : on
    /// ne modifie pas ce qu'on ne voit pas. Déjà choisi, il garde ses champs :
    /// le rechoisir ne jette pas ce qu'on y a tapé.
    pub(crate) fn prendre_element(&mut self, id: u64) -> Result<(), String> {
        let e = match self.elements.doc.element(id) {
            Some(e) if e.dim == DIMENSION_VUE => e,
            Some(_) => return Err(format!("l'élément n° {id} est dans une autre dimension")),
            None => return Err(format!("l'élément n° {id} n'est plus dans ce monde")),
        };
        self.montrer_element = true;
        if self.element_choisi.as_ref().map(ElementChoisi::id) != Some(id) {
            self.element_choisi = Some(ElementChoisi::du_document(e));
        }
        Ok(())
    }

    /// **Choisit l'élément n° `id`** : sa fenêtre « Élément » passe
    /// devant. Des modifications qui attendaient sur l'élément d'avant
    /// sont oubliées — et ça se dit. Rend `false`, en le disant, s'il n'est
    /// pas là.
    pub fn choisir_element(&mut self, id: u64) -> bool {
        let oublie = self
            .element_choisi
            .as_ref()
            .filter(|ch| ch.id() != id && ch.modifie())
            .map(|ch| self.nommer_element(ch.vu()));
        if let Err(m) = self.prendre_element(id) {
            self.message = m;
            return false;
        }
        let vu = self.element_choisi.as_ref().map(|ch| ch.vu().clone());
        let nom = vu.map(|e| self.nommer_element(&e)).unwrap_or_default();
        self.message = match oublie {
            Some(o) => format!(
                "choisi : {nom} — les modifications non appliquées {} sont oubliées",
                de_l_element(&o)
            ),
            None => format!("choisi : {nom} — ses propriétés sont dans la fenêtre Élément"),
        };
        true
    }

    /// **Ctrl + gauche** avec un outil d'élément : l'élément sous le curseur
    /// devient le choisi. Sur rien, le choix se lâche — le clic dans le vide
    /// de Revit.
    pub fn choisir_element_vise(&mut self) {
        match self.element_vise().map(|e| e.id) {
            Some(id) => {
                self.choisir_element(id);
            }
            None => {
                if !self.oublier_element_choisi() {
                    self.message = "aucun élément typé sous le curseur — Ctrl + gauche sur un \
                                    mur, une dalle, une ouverture ou un toit"
                        .into();
                }
            }
        }
    }

    /// Lâche l'élément choisi, en disant ce qui se perd. Rend `false` s'il
    /// n'y en avait pas.
    pub fn oublier_element_choisi(&mut self) -> bool {
        let Some(ch) = self.element_choisi.take() else {
            return false;
        };
        self.message = if ch.modifie() {
            format!(
                "plus d'élément choisi — les modifications non appliquées {} sont oubliées",
                de_l_element(&self.nommer_element(ch.vu()))
            )
        } else {
            "plus d'élément choisi".into()
        };
        true
    }

    /// Les champs de l'élément choisi reprennent les valeurs du document.
    pub fn retablir_element(&mut self) {
        if let Some(ch) = &mut self.element_choisi {
            ch.retablir();
        }
    }

    /// **Où en est l'élément choisi** : à jour, modifié — ou modifié d'une
    /// façon que le moteur refuserait, ce qui se dit AVANT d'envoyer, par ses
    /// règles à lui (`verifier_modification`, puis l'emprise) : la fiche et
    /// le bouton ne peuvent pas contredire le moteur. `None` : rien de
    /// choisi.
    pub fn etat_de_l_element(&self) -> Option<EtatDeLElement> {
        let ch = self.element_choisi.as_ref()?;
        if !ch.modifie() {
            return Some(EtatDeLElement::AJour);
        }
        Some(match self.refus_de_l_element(ch) {
            Some(m) => EtatDeLElement::Refus(m),
            None => EtatDeLElement::Modifie,
        })
    }

    /// Le refus du MOTEUR, dit par ses règles (`verifier_modification`),
    /// puis l'emprise : un élément qui sortirait du monde n'aurait rien à
    /// dessiner. Le rendu entier, que le moteur fait aussi, coûterait une
    /// dalle de cent mille cases à chaque image : l'emprise en est la borne
    /// bon marché.
    fn refus_de_l_element(&self, ch: &ElementChoisi) -> Option<String> {
        let doc = &self.elements.doc;
        let neuf = match doc.verifier_modification(ch.id(), ch.type_id, &ch.implantation) {
            Ok(neuf) => neuf,
            Err(e) => return Some(e.to_string()),
        };
        if doc.emprise(&neuf).is_none() {
            return Some(format!(
                "{} sortirait des bornes du monde : rien à y dessiner",
                crate::moteur::designation(ch.categorie())
            ));
        }
        None
    }

    /// **« Appliquer »** : l'élément choisi prend ses champs — une entrée de
    /// journal, ses ouvertures avec lui. Rien si rien n'attend, ou si le
    /// moteur refuserait.
    pub fn demande_modifier_element(&self) -> Option<Commande> {
        let ch = self.element_choisi.as_ref()?;
        match self.etat_de_l_element()? {
            EtatDeLElement::Modifie => Some(Commande::Element(ActionElement::Modifier {
                id: ch.id(),
                type_id: ch.type_id,
                implantation: ch.implantation.clone(),
            })),
            EtatDeLElement::AJour | EtatDeLElement::Refus(_) => None,
        }
    }

    /// Retire l'élément choisi — un mur emporte ses ouvertures.
    pub fn demande_retirer_element(&self) -> Option<Commande> {
        let id = self.element_choisi.as_ref()?.id();
        Some(Commande::Element(ActionElement::Supprimer { id }))
    }

    /// Le type de l'élément choisi — tel que le DOCUMENT le porte — devient
    /// le type en main, et son outil passe en main.
    pub fn prendre_type_de_l_element(&mut self) {
        let Some((id, c)) = self
            .element_choisi
            .as_ref()
            .map(|ch| (ch.vu().type_id, ch.categorie()))
        else {
            return;
        };
        self.prendre_type(id, c);
    }

    /// **Où « Sur le niveau » poserait l'élément choisi** — par la règle du
    /// tracé —, et comment dire ce niveau : son nom si le plan en porte un.
    /// `None` pour une ouverture, ou rien de choisi. Le plan est déjà dans
    /// ses bornes — tout ce qui l'écrit les applique : une seconde borne ici
    /// serait morte, et la mutation l'a montré.
    pub fn niveau_pour_l_element(&self) -> Option<(i32, String)> {
        let c = self.element_choisi.as_ref()?.categorie();
        let y = self.plan.y;
        let h = hauteur_sur_le_plan(c, y)?;
        let n = self.niveaux.courant();
        let nom = if n.y == y {
            format!("« {} »", n.nom)
        } else {
            format!("le plan (y = {y})")
        };
        Some((h, nom))
    }

    /// **« Sur le niveau »** : les champs de l'élément choisi le posent sur
    /// le plan, comme s'il venait d'y être tracé.
    pub fn poser_l_element_sur_le_niveau(&mut self) {
        let Some((h, _)) = self.niveau_pour_l_element() else {
            return;
        };
        if let Some(ch) = &mut self.element_choisi {
            ch.regler_hauteur(h);
        }
    }

    /// **Déplace les champs de l'élément choisi de `d`**, compté depuis le
    /// document. Un pas qui sortirait des coordonnées du monde ne bouge
    /// rien, et le dit.
    pub fn decaler_element(&mut self, d: [i32; 2]) {
        let Some(ch) = &mut self.element_choisi else {
            return;
        };
        if let Err(m) = ch.decaler(d) {
            self.message = m;
        }
    }

    /// Où l'ouverture choisie peut glisser le long de son pan, avec le type
    /// des CHAMPS — sa largeur compte. `None` hors d'une ouverture, ou si
    /// elle n'y tient nulle part.
    pub fn debuts_de_l_ouverture_choisie(&self) -> Option<(u32, u32)> {
        let ch = self.element_choisi.as_ref()?;
        let doc = &self.elements.doc;
        let Some(Gabarit::Ouverture(g)) = doc.type_(ch.type_id).map(|t| &t.gabarit) else {
            return None;
        };
        doc.debuts_de(g, &ch.implantation)
    }

    /// La boîte de l'élément choisi telle que les CHAMPS la feraient — ce que
    /// la vue dessine en attente. `None` : rien de choisi, rien de modifié,
    /// ou rien à dessiner — un type d'une autre catégorie compris : le
    /// moteur ne lui donne pas d'emprise.
    pub fn emprise_en_attente(&self) -> Option<tf_world::coords::BBox> {
        let ch = self.element_choisi.as_ref().filter(|ch| ch.modifie())?;
        self.elements.doc.emprise(&ch.candidat())
    }

    // ── les ouvertures ──────────────────────────────────────────────────────

    /// **Où l'ouverture en main tomberait sous le curseur** : le MUR typé
    /// visé — une porte déjà posée devant lui ne le cache pas —, le pan qui
    /// passe sous le curseur et la position qui y centre l'ouverture, serrée
    /// entre les jambages. Rend l'implantation et la boîte percée, ou ce qui
    /// empêche : c'est ce que la vue dessine et ce que le clic enverra, donc
    /// les deux ne peuvent pas se contredire.
    pub fn ouverture_visee(&self) -> Result<(Implantation, tf_world::coords::BBox), String> {
        let c = match (self.vise.case, self.vise.sur_le_plan) {
            (Some(c), false) => c,
            _ => return Err("viser un mur typé".into()),
        };
        let doc = &self.elements.doc;
        let hote = doc
            .mur_en(&DIMENSION_VUE, c)
            .ok_or("ici, pas de mur typé — une ouverture se perce dans un mur tracé")?;
        let Some(Gabarit::Mur(m)) = doc.type_(hote.type_id).map(|t| &t.gabarit) else {
            return Err("le type de ce mur manque au document".into());
        };
        let t = self.type_en_main(Categorie::Ouverture);
        let g = match t.gabarit.normaliser() {
            Ok(Gabarit::Ouverture(g)) => g,
            Ok(_) => return Err("le type en main n'est pas une ouverture".into()),
            Err(e) => return Err(format!("type « {} » : {e}", t.nom.trim())),
        };
        let (segment, debut) =
            elements::placer_ouverture(m, hote, &g, [c.x, c.z]).ok_or_else(|| {
                format!(
                "pas la place ici : il faut un pan DROIT d'au moins {} case(s) — {} de jambage à \
                 chaque bout",
                g.largeur + 2 * elements::jambage(m.epaisseur),
                elements::jambage(m.epaisseur)
            )
            })?;
        let implantation = Implantation::Ouverture {
            hote: hote.id,
            segment,
            debut,
            retourne: self.pose_ouverture.retourne,
            miroir: self.pose_ouverture.miroir,
        };
        let boite = doc
            .verifier_ouverture(&DIMENSION_VUE, &g, &implantation)
            .map_err(|e| e.to_string())?;
        Ok((implantation, boite))
    }

    /// **Le clic gauche de l'outil Ouverture** : l'ouverture en main, percée
    /// là où la vue la montre. Refusée, elle le dit et rien ne part.
    pub fn demande_ouverture(&mut self) -> Option<Commande> {
        if let Some(m) = self.avertissement_ouverture() {
            self.message = m;
            return None;
        }
        let (implantation, _) = match self.ouverture_visee() {
            Ok(x) => x,
            Err(m) => {
                self.message = m;
                return None;
            }
        };
        let (choix, _) = match self.choix_de_trace(Categorie::Ouverture) {
            Ok(x) => x,
            Err(m) => {
                self.message = m;
                return None;
            }
        };
        let monde = self.hauteur_du_monde();
        Some(Commande::Element(ActionElement::Tracer {
            choix,
            implantation,
            monde,
        }))
    }

    /// **Le clic droit de l'outil Ouverture** : la prochaine se tourne vers
    /// l'autre côté du mur.
    pub fn retourner_ouverture(&mut self) {
        self.pose_ouverture.retourne = !self.pose_ouverture.retourne;
        self.message = if self.pose_ouverture.retourne {
            "l'ouverture se tourne vers l'autre côté du mur".into()
        } else {
            "l'ouverture se tourne de son côté habituel".into()
        };
    }

    /// **Le bloc de l'ouverture en main vient de changer** : relier ou non
    /// ses connexions, c'est le PACK qui le dit — une vitre, oui ; un bloc
    /// de verre, non. Une porte n'a rien à en faire, et le normaliseur le
    /// sait déjà (`relier` n'y survit pas) : pas de seconde règle ici.
    pub fn bloc_d_ouverture_change(&mut self) {
        let relie = match &self.type_ouverture.gabarit {
            Gabarit::Ouverture(g) => g
                .remplissage
                .as_deref()
                .is_some_and(|b| self.familles.se_relie(b)),
            _ => return,
        };
        if let Gabarit::Ouverture(g) = &mut self.type_ouverture.gabarit {
            g.relier = relie;
        }
    }

    /// **Ce que le pack interdit à l'ouverture en main** — une porte dont le
    /// bloc n'en est pas une, une vitre reliée dont le bloc ne se relie pas.
    /// Les deux écriraient des propriétés que le bloc n'a pas : un état qui
    /// n'existe pas, que le jeu lit à moitié et que la vue ne sait pas
    /// dessiner. La fiche le dit, et le clic le refuse.
    pub fn avertissement_ouverture(&self) -> Option<String> {
        let Ok(Gabarit::Ouverture(g)) = self.type_ouverture.gabarit.normaliser() else {
            return None;
        };
        let b = g.remplissage.as_deref()?;
        let nom = tf_ops::catalogue::bloc_affiche(b);
        if g.genre == elements::GenreOuverture::Porte
            && self.familles.est_une_porte(b) == Some(false)
        {
            return Some(format!(
                "« {nom} » n'est pas une porte d'après le pack — en prendre une, ou passer en \
                 « Fenêtre » pour boucher l'ouverture avec ce bloc"
            ));
        }
        if g.relier && self.familles.peut_se_relier(b) == Some(false) {
            return Some(format!(
                "« {nom} » ne se relie pas à ses voisins d'après le pack — décocher « relier »"
            ));
        }
        None
    }

    /// **Ce que le pack interdit au toit en main** : des escaliers qui n'en
    /// sont pas. Leurs marches recevraient `facing`, `half` et `shape` — un
    /// état qui n'existe pas. La fiche le dit, et le tracé le refuse.
    pub fn avertissement_toit(&self) -> Option<String> {
        let Ok(Gabarit::Toit(g)) = self.type_toit.gabarit.normaliser() else {
            return None;
        };
        // En formes, la couverture ne sert pas : l'habit prend la famille.
        if g.formes.is_none() && self.familles.est_un_escalier(&g.couverture) == Some(false) {
            let nom = tf_ops::catalogue::bloc_affiche(&g.couverture);
            return Some(format!(
                "« {nom} » n'est pas un escalier à cinq formes d'après le pack — en prendre \
                 un (un escalier qui ne connaît pas inner_left, outer_right… prendrait un \
                 état qui n'existe pas)"
            ));
        }
        None
    }

    /// **Fige la famille du toit en formes** d'après le pack, quand ce qui
    /// est figé n'est pas la famille de sa matière — la fiche le fait à
    /// chaque image, le tracé avant de partir. Sans règles, rien ne change :
    /// le gabarit reste refusé, et la fiche dit qu'il attend le pack. Ce qui
    /// est figé ne se refige pas quand le pack change : un type se rend tel
    /// qu'il a été réglé.
    pub fn figer_famille_du_toit(&mut self) {
        let Gabarit::Toit(g) = &mut self.type_toit.gabarit else {
            return;
        };
        let Some(h) = &mut g.formes else {
            return;
        };
        let Ok(m) = catalogue::cle_de_bloc(&h.matiere) else {
            return;
        };
        if h.famille.est_celle_de(&m) {
            return;
        }
        if let Some(Some(table)) = self.regles.sans_attendre() {
            h.famille = tf_ops::lissage_formes::FamilleFigee::depuis(table, &m);
        }
    }

    /// **La famille du toit en formes**, comme la fiche du lissage la montre
    /// — `None` : un toit d'escaliers.
    pub fn famille_du_toit(&self) -> Option<FamilleDeLissage> {
        let Gabarit::Toit(g) = &self.type_toit.gabarit else {
            return None;
        };
        let h = g.formes.as_ref()?;
        if h.famille.blocs.is_empty() {
            match self.regles.sans_attendre() {
                None => return Some(FamilleDeLissage::EnCours),
                Some(None) => return Some(FamilleDeLissage::SansPack),
                Some(Some(_)) => {}
            }
        }
        Some(match h.famille() {
            Ok(f) => FamilleDeLissage::Trouvee(f),
            Err(e) => FamilleDeLissage::Refusee(e),
        })
    }

    /// **La matière proposée quand un toit passe en formes** : le bloc plein
    /// dont la famille porte les escaliers de sa couverture (des escaliers de
    /// sapin : les planches de sapin), sinon le bloc en main, sinon la pierre.
    pub fn matiere_pour_le_toit(&self) -> String {
        use tf_ops::lissage_formes::{famille_toutes, Demande, FamilleFigee};
        let Some(Some(table)) = self.regles.sans_attendre() else {
            return "minecraft:stone".into();
        };
        let a_une_famille =
            |m: &str| famille_toutes(&FamilleFigee::depuis(table, m), &Demande::toute(m)).ok();
        let couverture = match &self.type_toit.gabarit {
            Gabarit::Toit(g) => g.couverture.split('|').next().unwrap_or("").to_string(),
            _ => String::new(),
        };
        if let Some(tige) = couverture.strip_suffix("_stairs") {
            for m in [
                tige.to_string(),
                format!("{tige}_planks"),
                format!("{tige}_block"),
                format!("{tige}s"),
            ] {
                if a_une_famille(&m).is_some_and(|f| f.blocs.iter().any(|(_, b)| *b == couverture))
                {
                    return m;
                }
            }
        }
        match catalogue::cle_de_bloc(&self.bloc_tirage) {
            Ok(m) if a_une_famille(&m).is_some() => m,
            _ => "minecraft:stone".into(),
        }
    }

    /// **Vers où regarderont les pans du toit tracé sur `points`** : le
    /// choix de la fiche, sinon le long côté de l'emprise porte le faîtage.
    pub fn orientation_du_toit(&self, points: &[[i32; 2]]) -> elements::Orientation {
        self.pose_toit
            .unwrap_or_else(|| elements::Orientation::naturelle(points))
    }

    /// Le type avec lequel le prochain tracé partira, et son gabarit — ou
    /// pourquoi aucun.
    fn choix_de_trace(&mut self, c: Categorie) -> Result<(Choix, Gabarit), String> {
        if let Some(e) = &self.elements.erreur {
            return Err(format!("{e} — rien n'y sera écrit"));
        }
        if c == Categorie::Toit {
            self.figer_famille_du_toit();
        }
        let t = self.type_en_main(c);
        let gabarit = t
            .gabarit
            .normaliser()
            .map_err(|e| format!("type « {} » : {e}", t.nom.trim()))?;
        let doc = Arc::clone(&self.elements.doc);
        if let Some(d) = t.id.and_then(|id| doc.type_(id)) {
            // Un nom en attente ne change pas un bloc ; un gabarit, si.
            if gabarit != d.gabarit {
                return Err(format!(
                    "le type « {} » a des modifications en attente — « Mettre à jour » les \
                     applique à ses {} élément(s), « Annuler » les jette, « Dupliquer » en \
                     fait un type neuf",
                    d.nom,
                    doc.elements_de(d.id).count()
                ));
            }
            return Ok((Choix::Existant(d.id), gabarit));
        }
        if let Some(d) = doc.type_identique(&t.nom, &gabarit) {
            return Ok((Choix::Existant(d.id), gabarit));
        }
        // Neuf : il prend le nom que le moteur lui donnera — c'est par lui
        // que la publication le retrouvera.
        let nom = doc.nom_libre(&t.nom);
        self.type_en_main_mut(c).nom = nom.clone();
        Ok((
            Choix::Nouveau {
                nom,
                gabarit: gabarit.clone(),
            },
            gabarit,
        ))
    }

    /// **Le tracé part** : un mur ou une dalle du type en main.
    ///
    /// Tout ce qui se refuse sans le monde se refuse ICI, avant d'envoyer —
    /// un tracé démesuré, hors du monde, un type en attente de mise à jour :
    /// refusé, le tracé RESTE, et l'on corrige le dernier point au lieu de
    /// tout recliquer. Le coût se dit sans rien construire (`bornes`).
    pub fn finir_trace(&mut self, ferme: bool) -> Option<Commande> {
        if self.polyligne.points.is_empty() {
            return None;
        }
        if self.outil == Outil::Suivre {
            let d = self
                .lisser(
                    self.polyligne.points.clone(),
                    self.polyligne.hauteurs().map(<[i32]>::to_vec),
                    ferme,
                )
                .map(|(p, h)| trace_par_points(p, h, ferme))
                .and_then(Directrice::normaliser);
            return self.finir_directrice(d);
        }
        let c = self.categorie_de_l_outil()?;
        let monde = self.hauteur_du_monde();
        let y = self.plan.y;
        // Une ouverture ne se trace pas : elle se perce d'un clic.
        let h = hauteur_sur_le_plan(c, y)?;
        // Une surface est toujours fermée : sa courbe aussi, lisse jusque
        // sur son premier point. Un mur, lui, part comme on l'a fini.
        let points = match self.points_du_trace(ferme || c != Categorie::Mur) {
            Ok(p) => p,
            Err(e) => {
                self.message = e;
                return None;
            }
        };
        let implantation = match c {
            Categorie::Mur => Implantation::Mur {
                points,
                ferme,
                base: h,
            },
            Categorie::Dalle => Implantation::Dalle { points, haut: h },
            Categorie::Toit => {
                if let Some(m) = self.avertissement_toit() {
                    self.message = m;
                    return None;
                }
                let orientation = self.orientation_du_toit(&points);
                Implantation::Toit {
                    points,
                    base: h,
                    orientation,
                }
            }
            // Une ouverture ne se trace pas : elle se perce d'un clic.
            Categorie::Ouverture => return None,
        };
        let (choix, gabarit) = match self.choix_de_trace(c) {
            Ok(x) => x,
            Err(m) => {
                self.message = m;
                return None;
            }
        };
        let essai = elements::Element {
            id: 0,
            type_id: 0,
            dim: DIMENSION_VUE,
            monde,
            implantation: implantation.clone(),
        };
        let t = TypeElement {
            id: 0,
            nom: String::new(),
            gabarit,
        };
        match elements::bornes(&t, &essai) {
            Err(e) => {
                self.message = e.to_string();
                return None;
            }
            Ok(None) => {
                self.message = match c {
                    Categorie::Mur | Categorie::Toit => {
                        format!("le plan est au plafond du monde (y = {y})")
                    }
                    _ => format!("le plan est au fond du monde (y = {y})"),
                };
                return None;
            }
            Ok(Some(_)) => {}
        }
        self.polyligne = Polyligne::default();
        self.saisie = gestes::Saisie::default();
        Some(Commande::Element(ActionElement::Tracer {
            choix,
            implantation,
            monde,
        }))
    }

    /// Le clic droit d'un tracé : le dernier point s'en va.
    pub fn retirer_point(&mut self) -> bool {
        if self.tient(Outil::Chemin) {
            return self.retirer_noeud();
        }
        // Des points qui attendent l'autre mode ne se retirent pas à
        // l'aveugle.
        if !self
            .outil_en_main()
            .is_some_and(|o| o.trace() || o == Outil::Volume)
        {
            return false;
        }
        // Une face de volume fermée se ROUVRE d'abord : ses points restent,
        // et le suivant en retirera un. Celle d'une figure revient à son
        // premier point — ses sommets ne sont pas ce qu'on a cliqué.
        if let Some(x) = self.volume_en_main.poussee.take() {
            self.saisie = gestes::Saisie::default();
            self.message = match x.premier_point {
                Some(a) => {
                    self.polyligne.points = vec![a];
                    "face rouverte : un autre second point refait la figure".into()
                }
                None => "face rouverte : un point de plus, ou en retirer encore".into(),
            };
            return true;
        }
        if self.polyligne.retirer().is_none() {
            return false;
        }
        // Le plan d'un volume tient à ses points : parti le dernier, la
        // prochaine face visée en donnera un autre.
        if self.polyligne.points.is_empty() {
            self.volume_en_main.plan = None;
        }
        self.message = format!("{} point(s)", self.polyligne.points.len());
        true
    }

    // ── les niveaux ─────────────────────────────────────────────────────────

    /// **Va au niveau `i`** : le plan de référence prend sa hauteur, et
    /// s'allume. Le plan reste la SEULE hauteur en service — un niveau en est
    /// un repère nommé, pas une seconde valeur qui divergerait.
    pub fn activer_niveau(&mut self, i: usize) {
        let Some(n) = self.niveaux.liste.get(i) else {
            return;
        };
        let y = hauteur_de_plan(n.y);
        self.message = format!("{} : y = {y}", n.nom);
        self.niveaux.actif = i;
        self.plan = PlanDeReference { actif: true, y };
    }

    /// **Change la hauteur du niveau `i`.** S'il porte le plan, le plan le
    /// suit : un niveau et le plan qui divergeraient en silence diraient deux
    /// hauteurs pour la même chose.
    pub fn regler_niveau(&mut self, i: usize, y: i32) {
        let portait = self.niveau_du_plan() == Some(i);
        let Some(n) = self.niveaux.liste.get_mut(i) else {
            return;
        };
        n.y = y.clamp(PLAN_Y.0, PLAN_Y.1);
        if portait {
            self.plan.y = n.y;
        }
    }

    /// Le niveau dont la hauteur est celle du plan, s'il y en a un — bornée
    /// comme quand on l'active : un niveau tapé sous le fond du monde porte
    /// le plan au fond, et s'y reconnaît. Le plan, lui, est toujours dans
    /// ses bornes : tout ce qui l'écrit les applique, jusqu'au décodeur des
    /// vues enregistrées.
    pub fn niveau_du_plan(&self) -> Option<usize> {
        self.niveaux
            .liste
            .iter()
            .position(|n| hauteur_de_plan(n.y) == self.plan.y)
    }

    /// **La hauteur sous un pixel de l'élévation** : la frontière de cases la
    /// plus proche, lue sur le plan de coupe par `VueElevation::au_mur` — la
    /// même règle que la caméra dessinée. `None` hors de l'élévation, où une
    /// hauteur d'écran ne désigne rien, et pour un pixel qui n'en est pas un.
    ///
    /// Pas bornée : c'est ce que le pixel MONTRE. La borne vit dans
    /// `regler_niveau`, par où passe toute hauteur de niveau — une seconde
    /// borne ici serait morte, donc invérifiable.
    pub fn hauteur_au_pixel(&self, ndc_y: f32, aspect: f32) -> Option<i32> {
        let e = self.en_elevation?;
        let y = e.au_mur([0.0, ndc_y], aspect)[1];
        y.is_finite().then(|| y.round() as i32)
    }

    /// **Glisse le niveau `i` jusqu'à la hauteur sous le pixel** — sa tête,
    /// tirée dans l'élévation, comme on tire un niveau dans une coupe de
    /// Revit. Le plan suit s'il le portait (`regler_niveau`).
    pub fn glisser_niveau(&mut self, i: usize, ndc_y: f32, aspect: f32) {
        let Some(y) = self.hauteur_au_pixel(ndc_y, aspect) else {
            return;
        };
        if i >= self.niveaux.liste.len() {
            return;
        }
        self.regler_niveau(i, y);
        let n = &self.niveaux.liste[i];
        self.message = format!("{} : y = {}", n.nom, n.y);
    }

    // ── les vues ouvertes ───────────────────────────────────────────────────

    /// **Ce que la vue active montre** — son regard.
    pub fn regard(&self) -> Regard {
        Regard {
            vol: self.vue,
            orbite: self.orbite,
            plan: self.en_plan,
            elevation: self.en_elevation,
            coupe_3d: self.coupe_3d,
        }
    }

    /// Prend un regard. Un reste glissé vers le prochain quart de tour
    /// d'élévation appartenait à l'AUTRE vue : il ne tourne pas celle-ci.
    fn prendre_regard(&mut self, r: Regard) {
        self.vue = r.vol;
        self.orbite = r.orbite;
        self.en_plan = r.plan;
        self.en_elevation = r.elevation;
        self.coupe_3d = r.coupe_3d;
        self.quart_de_tour = 0.0;
    }

    /// **Rend active la vue `id`** — celle qui passe sous la souris : la vue
    /// qu'on quitte retient son regard, celle qu'on prend rend le sien à
    /// l'état. Rend si quelque chose a changé ; une vue qui n'existe pas
    /// n'y change rien.
    ///
    /// La COQUE décide quand : jamais un bouton enfoncé — un geste commencé
    /// dans une vue se finit dans la même, même si la souris déborde.
    pub fn activer_vue(&mut self, id: u32) -> bool {
        if id == self.vue_active {
            return false;
        }
        let Some(j) = self.vues_ouvertes.iter().position(|v| v.id == id) else {
            return false;
        };
        let r = self.regard();
        let active = self.vue_active;
        if let Some(a) = self.vues_ouvertes.iter_mut().find(|v| v.id == active) {
            a.regard = r;
        }
        let neuf = self.vues_ouvertes[j].regard;
        self.prendre_regard(neuf);
        self.vue_active = id;
        true
    }

    /// **Peut-on passer à une autre vue ?** Pas pendant un geste qui suit la
    /// souris par la caméra de SA vue — un tirage, une extrusion, une face
    /// de volume qu'on pousse, un lasso, un trait : le rayon de l'autre vue
    /// viserait ailleurs. Un tracé par points, lui, peut passer d'une vue à
    /// l'autre : ses points sont dans le monde.
    pub fn peut_changer_de_vue(&self) -> bool {
        self.tirage.is_none()
            && self.extrusion.is_none()
            && self.volume_en_main.poussee.is_none()
            && self.lasso.is_none()
            && self.trait_en_cours.is_none()
    }

    /// Le regard de la vue `id` — celui de l'état si c'est l'active.
    pub fn regard_de(&self, id: u32) -> Option<Regard> {
        if id == self.vue_active {
            return Some(self.regard());
        }
        self.vues_ouvertes
            .iter()
            .find(|v| v.id == id)
            .map(|v| v.regard)
    }

    /// **La caméra de la vue `id`**, par la même fonction que l'active.
    pub fn camera_de(&self, id: u32, modele: &tf_render::Camera) -> Option<tf_render::Camera> {
        let r = self.regard_de(id)?;
        Some(self.camera_du_regard(&r, modele))
    }

    /// Le nom de la vue `id`.
    pub fn nom_de_vue(&self, id: u32) -> String {
        self.vues_ouvertes
            .iter()
            .find(|v| v.id == id)
            .map_or_else(|| format!("vue n° {id}"), |v| v.nom.clone())
    }

    /// Les vues RANGÉES parmi les fenêtres de l'application — celles qui ne
    /// sont pas dans une fenêtre du système.
    pub fn vues_rangees(&self) -> Vec<u32> {
        self.vues_ouvertes
            .iter()
            .filter(|v| !v.detachee)
            .map(|v| v.id)
            .collect()
    }

    /// Les vues dans une fenêtre du SYSTÈME.
    pub fn vues_detachees(&self) -> Vec<u32> {
        self.vues_ouvertes
            .iter()
            .filter(|v| v.detachee)
            .map(|v| v.id)
            .collect()
    }

    /// **Une vue de plus**, qui part de ce que l'active montre — « Vue 2 »,
    /// « Vue 3 »… par le premier numéro libre. Dans une fenêtre du système
    /// si `detachee` : la coque l'y ouvre (`a_detacher`). Rend son numéro,
    /// ou `None` au plafond — et le message le dit.
    pub fn ouvrir_une_vue(&mut self, detachee: bool) -> Option<u32> {
        if self.vues_ouvertes.len() >= VUES_MAX {
            self.message = format!("{VUES_MAX} vues au plus — chacune se rend à chaque image");
            return None;
        }
        let id = (1..)
            .find(|i| self.vues_ouvertes.iter().all(|v| v.id != *i))
            .unwrap_or(1);
        let nom = (2..)
            .map(|k| format!("Vue {k}"))
            .find(|n| self.vues_ouvertes.iter().all(|v| &v.nom != n))
            .unwrap_or_default();
        self.vues_ouvertes.push(VueOuverte {
            id,
            nom: nom.clone(),
            regard: self.regard(),
            detachee,
        });
        if detachee {
            self.a_detacher.push(id);
            self.message =
                format!("« {nom} » s'ouvre dans sa fenêtre — glissez-la sur un autre écran");
        } else {
            self.message = format!("« {nom} » ouverte à côté de la vue principale");
        }
        Some(id)
    }

    /// **Ferme une vue** — jamais la principale. L'active qui se ferme rend la
    /// main à la principale, à son regard.
    pub fn fermer_vue(&mut self, id: u32) {
        if id == crate::disposition::VUE_PRINCIPALE {
            return;
        }
        if id == self.vue_active {
            self.activer_vue(crate::disposition::VUE_PRINCIPALE);
        }
        self.vues_ouvertes.retain(|v| v.id != id);
        self.cadres_des_vues.retain(|(v, _)| *v != id);
        self.a_detacher.retain(|v| *v != id);
    }

    /// **Envoie une vue dans une fenêtre du système** — ou l'en rapatrie
    /// parmi les fenêtres de l'application. La principale reste où elle est.
    pub fn detacher_vue(&mut self, id: u32, detachee: bool) {
        if id == crate::disposition::VUE_PRINCIPALE {
            return;
        }
        let Some(v) = self.vues_ouvertes.iter_mut().find(|v| v.id == id) else {
            return;
        };
        if v.detachee == detachee {
            return;
        }
        v.detachee = detachee;
        if detachee {
            self.a_detacher.push(id);
        } else {
            self.a_detacher.retain(|x| *x != id);
            self.cadres_des_vues.retain(|(x, _)| *x != id);
        }
    }

    /// Renomme une vue, par les règles des noms de vue : non vide, une ligne,
    /// pas trop long, distinct des autres à la casse près.
    pub fn renommer_vue_ouverte(&mut self, id: u32, nom: &str) -> Result<(), String> {
        let n = nom.trim();
        if n.is_empty() {
            return Err("une vue a besoin d'un nom".into());
        }
        if n.chars().count() > crate::disposition::NOM_DE_VUE_MAX || n.chars().any(char::is_control)
        {
            return Err(format!(
                "un nom de vue tient sur une ligne, {} caractères au plus",
                crate::disposition::NOM_DE_VUE_MAX
            ));
        }
        let bas = n.to_lowercase();
        if self
            .vues_ouvertes
            .iter()
            .any(|v| v.id != id && v.nom.to_lowercase() == bas)
        {
            return Err(format!("une vue s'appelle déjà « {n} »"));
        }
        let Some(v) = self.vues_ouvertes.iter_mut().find(|v| v.id == id) else {
            return Err("pas de telle vue".into());
        };
        v.nom = n.to_string();
        Ok(())
    }

    /// **La vue sous ce point**, en points de la fenêtre de l'application —
    /// d'après où elles se sont dessinées à la dernière image.
    pub fn vue_sous(&self, x: f32, y: f32) -> Option<u32> {
        self.cadres_des_vues
            .iter()
            .find(|(_, [cx, cy, l, h])| x >= *cx && x < cx + l && y >= *cy && y < cy + h)
            .map(|(id, _)| *id)
    }

    /// Le cadre de la vue active dans la fenêtre de l'application, en points
    /// — `None` si elle est dans une fenêtre du système, ou si aucune image
    /// ne l'a encore placée.
    pub fn cadre_de_l_active(&self) -> Option<[f32; 4]> {
        self.cadres_des_vues
            .iter()
            .find(|(id, _)| *id == self.vue_active)
            .map(|(_, c)| *c)
    }

    /// **Les noms des vues, pour le fichier de disposition** — qui ne connaît
    /// que leurs numéros. Les vues d'une fenêtre du système n'y vont pas :
    /// elles ne survivent pas à la fermeture, leur fenêtre non plus.
    pub fn noms_des_vues(&self) -> Vec<(u32, String)> {
        self.vues_ouvertes
            .iter()
            .filter(|v| !v.detachee)
            .map(|v| (v.id, v.nom.clone()))
            .collect()
    }

    /// **Reprend une disposition gardée** et les vues qu'elle range : elles
    /// rouvrent toutes sur ce que la principale montre — leur regard était
    /// celui d'un monde que le fichier ne connaît pas.
    pub fn reprendre_disposition(
        &mut self,
        d: crate::disposition::Disposition,
        noms: Vec<(u32, String)>,
    ) {
        let r = self.regard();
        self.activer_vue(crate::disposition::VUE_PRINCIPALE);
        self.vues_ouvertes
            .retain(|v| v.id == crate::disposition::VUE_PRINCIPALE);
        for (id, nom) in noms {
            if id == crate::disposition::VUE_PRINCIPALE {
                if let Some(v) = self.vues_ouvertes.first_mut() {
                    v.nom = nom;
                }
            } else if self.vues_ouvertes.len() < VUES_MAX {
                self.vues_ouvertes.push(VueOuverte {
                    id,
                    nom,
                    regard: r,
                    detachee: false,
                });
            }
        }
        self.disposition = d;
        let ids = self.vues_rangees();
        self.disposition.accorder_vues(&ids);
    }

    // ── les favoris et les palettes ─────────────────────────────────────────

    /// **Pose ou retire l'étoile d'un bloc** — le message dit ce qui s'est
    /// passé, y compris au plafond.
    pub fn basculer_favori(&mut self, cle: &str) {
        let avant = self.palettes.est_favori(cle);
        let apres = self.palettes.basculer_favori(cle);
        self.message = match (avant, apres) {
            (false, true) => format!("★ {cle} parmi les favoris"),
            (true, false) => format!("{cle} n'est plus un favori"),
            _ => format!(
                "{} favoris au plus — retirez-en un d'abord",
                crate::palettes::FAVORIS_MAX
            ),
        };
        self.palettes_a_ecrire |= avant != apres;
    }

    /// **Vide une palette dans la barre**, depuis sa première case : ses
    /// neuf premiers blocs y prennent place, la case active devient le
    /// premier.
    pub fn palette_dans_la_barre(&mut self, i: usize) {
        let Some(p) = self.palettes.nommees().get(i) else {
            return;
        };
        if p.blocs.is_empty() {
            self.message = format!(
                "« {} » est vide — clic droit sur un bloc pour l'y mettre",
                p.nom
            );
            return;
        }
        let n = p.blocs.len().min(self.barre.cases.len());
        for (case, b) in self.barre.cases.iter_mut().zip(&p.blocs) {
            *case = b.clone();
        }
        let nom = p.nom.clone();
        self.choisir_case(0);
        self.message = format!("« {nom} » dans la barre : {n} case(s)");
    }

    /// Met un bloc dans la case `i` de la barre, et l'y prend en main.
    pub fn mettre_dans_la_barre(&mut self, i: usize, cle: &str) {
        if i < self.barre.cases.len() {
            self.barre.cases[i] = cle.to_string();
            self.choisir_case(i);
        }
    }

    /// **Prend un bloc en main** — un clic dans la palette, le catalogue,
    /// les favoris : il va dans la case active de la barre, comme s'il avait
    /// été tapé.
    pub fn prendre_en_main(&mut self, cle: &str) {
        self.bloc_tirage = cle.to_string();
        self.nuancier.utiliser(cle);
        self.message = format!("en main : {cle}");
    }

    /// Une propriété du bloc en main change de valeur — la fenêtre « Bloc
    /// actif ». `None` la retire : c'est alors le jeu qui choisit.
    pub fn regler_propriete_en_main(&mut self, k: &str, v: Option<&str>) {
        // Sur la clé CANONIQUE : le champ peut porter la syntaxe du jeu.
        let cle =
            catalogue::cle_de_bloc(&self.bloc_tirage).unwrap_or_else(|_| self.bloc_tirage.clone());
        self.bloc_tirage = crate::palettes::avec_propriete(&cle, k, v);
    }

    // ── les vues enregistrées ───────────────────────────────────────────────

    /// **Ce que l'image montre en ce moment** — ce qu'une vue retient.
    pub fn cadrage(&self) -> crate::vues::Cadrage {
        crate::vues::Cadrage {
            vol: self.vue,
            orbite: self.orbite,
            plan: self.en_plan,
            elevation: self.en_elevation,
            reference: self.plan,
            coupe_3d: self.coupe_3d,
        }
    }

    /// Prend un cadrage. Le niveau actif suit le plan de référence quand un
    /// niveau porte sa hauteur : la fenêtre des niveaux le montre comme si on
    /// l'avait choisi.
    fn prendre_cadrage(&mut self, c: crate::vues::Cadrage) {
        self.vue = c.vol;
        self.orbite = c.orbite;
        self.en_plan = c.plan;
        self.en_elevation = c.elevation;
        self.quart_de_tour = 0.0;
        self.plan = c.reference;
        self.coupe_3d = c.coupe_3d;
        if let Some(i) = self.niveau_du_plan() {
            self.niveaux.actif = i;
        }
    }

    /// **Va à la vue `i`** — son onglet, ou Ctrl+1 … 9. Celle qu'on quitte
    /// retient où l'on était ; une vue ÉPINGLÉE qu'on reprend alors qu'on y
    /// est ramène à son épingle.
    pub fn aller_a_la_vue(&mut self, i: usize) {
        let Some(nom) = self.vues.liste().get(i).map(|v| v.nom.clone()) else {
            self.message = format!(
                "pas de vue n° {} — Ctrl+T en enregistre une là où l'on est",
                i + 1
            );
            return;
        };
        let deja = i == self.vues.active();
        match self.vues.aller(i, self.cadrage()) {
            Some(c) => {
                self.prendre_cadrage(c);
                self.message = if deja {
                    format!("vue « {nom} » : retour à l'épingle")
                } else {
                    format!("vue « {nom} »")
                };
                self.vues_a_ecrire = true;
            }
            None => self.message = format!("vue « {nom} » : on y est"),
        }
    }

    /// **Une vue de plus, là où l'on est** — Ctrl+T, ou le « + » des onglets.
    pub fn nouvelle_vue(&mut self) {
        match self.vues.ajouter(self.cadrage()) {
            Ok(i) => {
                let nom = &self.vues.liste()[i].nom;
                self.message = if i < 9 {
                    format!("vue « {nom} » enregistrée — Ctrl+{} pour y revenir", i + 1)
                } else {
                    format!("vue « {nom} » enregistrée")
                };
                self.vues_a_ecrire = true;
            }
            Err(m) => self.message = m,
        }
    }

    /// **Épingle la vue `i`, ou la désépingle** : l'active s'épingle là où
    /// l'on est.
    pub fn epingler_vue(&mut self, i: usize) {
        let Some(epinglee) = self.vues.epingler(i, self.cadrage()) else {
            return;
        };
        let nom = &self.vues.liste()[i].nom;
        self.message = if epinglee {
            format!("vue « {nom} » épinglée : elle ramènera toujours au même endroit")
        } else {
            format!("vue « {nom} » désépinglée : elle retient de nouveau où on la quitte")
        };
        self.vues_a_ecrire = true;
    }

    /// Commence à renommer la vue `i` : son onglet devient un champ.
    pub fn commencer_renommage(&mut self, i: usize) {
        if let Some(v) = self.vues.liste().get(i) {
            self.renommage_vue = Some((i, v.nom.clone()));
        }
    }

    /// **Valide le nom tapé.** Refusé, la vue garde le sien et le message dit
    /// pourquoi — un champ qui resterait ouvert sur une faute retiendrait
    /// l'onglet.
    pub fn finir_renommage(&mut self) {
        let Some((i, nom)) = self.renommage_vue.take() else {
            return;
        };
        match self.vues.renommer(i, &nom) {
            Ok(()) => {
                self.message = format!("vue renommée « {} »", self.vues.liste()[i].nom);
                self.vues_a_ecrire = true;
            }
            Err(m) => self.message = m,
        }
    }

    /// **Retire la vue `i`** ; retirer l'active passe à sa voisine, comme un
    /// onglet qu'on ferme.
    pub fn retirer_vue(&mut self, i: usize) {
        let Some(nom) = self.vues.liste().get(i).map(|v| v.nom.clone()) else {
            return;
        };
        match self.vues.retirer(i) {
            Ok(aller) => {
                if let Some(c) = aller {
                    self.prendre_cadrage(c);
                }
                self.message = format!("vue « {nom} » retirée");
                self.renommage_vue = None;
                self.vues_a_ecrire = true;
            }
            Err(m) => self.message = m,
        }
    }

    /// Déplace la vue `i` à la place `vers` de la rangée d'onglets.
    pub fn deplacer_vue(&mut self, i: usize, vers: usize) {
        if self.vues.deplacer(i, vers) {
            self.renommage_vue = None;
            self.vues_a_ecrire = true;
        }
    }

    /// **Les vues du monde qu'on vient d'ouvrir**, relues de leur fichier —
    /// et l'image prend celle qui était active : on rouvre là où l'on était.
    /// Sans fichier, la principale seule, là où l'ouverture a cadré ; un
    /// fichier illisible a été mis de côté, un fichier inaccessible est
    /// laissé tel quel, et on le DIT.
    pub fn reprendre_vues(&mut self, lu: crate::vues::Lecture) {
        use crate::vues::Lecture;
        let note = match lu {
            Lecture::Lues(v) => {
                let c = v.liste()[v.active()].cadrage;
                self.vues = v;
                self.prendre_cadrage(c);
                None
            }
            Lecture::Absent => {
                self.vues = crate::vues::Vues::principale(self.cadrage());
                None
            }
            Lecture::Illisible(de_cote) => Some(format!(
                "les vues de ce monde ne se relisent pas : mises de côté dans {}, \
                 et le monde s'ouvre sur sa vue principale",
                de_cote.display()
            )),
            Lecture::Inaccessible(err) => Some(format!(
                "les vues de ce monde ne s'ouvrent pas ({err}) : le fichier reste \
                 tel quel, rien ne s'écrira par-dessus, et le monde s'ouvre sur sa \
                 vue principale"
            )),
        };
        if let Some(note) = note {
            self.vues = crate::vues::Vues::principale(self.cadrage());
            // AJOUTÉE à ce que l'ouverture vient de dire — la reprise d'un
            // travail en cours compte autant.
            self.message = if self.message.is_empty() {
                note
            } else {
                format!("{} · {note}", self.message)
            };
        }
        self.renommage_vue = None;
        self.vues_a_ecrire = false;
    }

    /// **Les vues à écrire, si elles ont changé** depuis la dernière fois — la
    /// coque l'appelle à chaque image, et n'écrit que si `Some`.
    pub fn vues_a_garder(&mut self) -> Option<String> {
        std::mem::take(&mut self.vues_a_ecrire).then(|| crate::vues::encoder(&self.vues))
    }

    /// **Le texte à écrire en quittant le monde** : la vue active retient
    /// d'abord où l'on est, pour qu'on y rouvre.
    pub fn vues_en_partant(&mut self) -> String {
        self.vues.retenir(self.cadrage());
        self.vues_a_ecrire = false;
        crate::vues::encoder(&self.vues)
    }

    // ── la barre de blocs ───────────────────────────────────────────────────

    /// Met en main la case `i` de la barre.
    pub fn choisir_case(&mut self, i: usize) {
        let Some(b) = self.barre.cases.get(i) else {
            return;
        };
        self.barre.active = i;
        self.bloc_tirage = b.clone();
        self.message = format!("en main : {}", self.bloc_tirage);
    }

    /// **La case active retient le bloc en main**, d'où qu'il vienne — la
    /// pipette, un champ tapé, une proposition. Appelé à chaque image : une
    /// comparaison de chaînes, une copie seulement quand il a changé.
    pub fn retenir_en_main(&mut self) {
        let a = self.barre.active.min(self.barre.cases.len() - 1);
        if self.barre.cases[a] != self.bloc_tirage {
            self.barre.cases[a] = self.bloc_tirage.clone();
        }
    }

    // ── l'historique ────────────────────────────────────────────────────────

    /// **Le fil a publié l'historique.** Rien n'est recopié quand sa version
    /// n'a pas bougé.
    pub fn suivre_historique(&mut self, h: crate::moteur::Historique) {
        if h.version != self.historique.version {
            self.historique = h;
        }
    }

    /// Remonter l'historique jusqu'à juste après l'entrée `apres` — avant la
    /// première quand `None`.
    pub fn demande_remonter(&self, apres: Option<u64>) -> Commande {
        Commande::Remonter { apres }
    }

    // ── le clavier ──────────────────────────────────────────────────────────

    /// **Une touche.** Pendant un tracé, les chiffres sont une LONGUEUR et
    /// Retour arrière les efface ; ailleurs, la table des raccourcis décide.
    ///
    /// **Pendant un pousser-tirer aussi** : la face attrapée, « 5 » puis
    /// Entrée la tire d'exactement cinq blocs — la boîte de mesures de
    /// SketchUp, sur le geste qui en a le plus besoin.
    pub fn touche(&mut self, t: Touche, ctrl: bool, repete: bool) -> Reaction {
        let trace = self
            .outil_en_main()
            .is_some_and(|o| o.trace() || o == Outil::Volume)
            && !self.polyligne.points.is_empty();
        if (trace || self.tirage.is_some() || self.extrusion.is_some()) && !ctrl {
            match t {
                Touche::Chiffre(c) => {
                    if !self.saisie.chiffre(c) {
                        self.message = format!("longueur plafonnée à {} blocs", gestes::SAISIE_MAX);
                    }
                    return Reaction::Prise;
                }
                Touche::Virgule => {
                    // Le pousser-tirer d'une face n'a qu'une longueur, un
                    // cercle qu'un rayon.
                    let grandeur = (trace && self.volume_en_main.poussee.is_none())
                        .then_some(self.mode_de_trace.grandeur());
                    if grandeur == Some(gestes::Grandeur::Rayon) {
                        self.message = "un seul nombre ici : le rayon".into();
                    } else if grandeur != Some(gestes::Grandeur::Dimensions) {
                        self.message = "une seule longueur ici — deux, c'est un rectangle".into();
                    } else if !self.saisie.separer() {
                        self.message = "« 5,3 » : la première dimension, puis la virgule".into();
                    }
                    return Reaction::Prise;
                }
                Touche::Retour if !self.saisie.vide() => {
                    self.saisie.effacer();
                    return Reaction::Prise;
                }
                _ => {}
            }
        }
        match gestes::action(t, ctrl) {
            // Une touche tenue ne rejoue que ce qui se répète ; le reste est
            // PRIS quand même, sinon la répétition retomberait sur le vol.
            Some(a) if repete && !a.se_repete() => Reaction::Prise,
            Some(a) => self.agir(a),
            None => Reaction::Rien,
        }
    }

    /// **Une action** — du clavier ou du menu, le même chemin : un menu qui
    /// referait l'action à sa façon finirait par ne pas faire la même chose.
    pub fn agir(&mut self, a: Action) -> Reaction {
        match a {
            Action::Remplir => self.demande = self.demande_remplir(self.bloc_tirage.clone()),
            Action::Vider => self.demande = self.demande_remplir("minecraft:air".into()),
            Action::Copier => {
                self.demande = self.demande_copier();
                if self.demande.is_none() {
                    self.message = "rien à copier : aucune sélection".into();
                }
            }
            Action::Couper => self.demande = self.demande_couper(),
            Action::Tourner => {
                if self.symetrie_en_main() {
                    self.tourner_la_symetrie();
                } else if self.pose_en_main() {
                    self.tourner_le_composant();
                } else {
                    self.demande = self.demande_pivoter(tf_blocks::Transfo::Rot90);
                }
            }
            Action::Retourner => {
                if self.symetrie_en_main() {
                    self.retourner_la_symetrie();
                } else if self.pose_en_main() {
                    self.retourner_la_pose();
                } else {
                    self.demande = self.demande_pivoter(self.miroir_vu());
                }
            }
            Action::Dupliquer => self.demande = self.demande_dupliquer(),
            Action::RangerPlan => self.preparer_rangement(),
            Action::ToutDeselectionner => {
                self.poser_cases(None);
                self.message = "sélection vidée".into();
            }
            Action::Annuler => self.demande = Some(Commande::Annuler),
            Action::Refaire => self.demande = Some(Commande::Refaire),
            Action::Abandonner => {
                if !self.abandonner() {
                    self.message = "rien à abandonner — pour fermer : Fichier › Quitter, \
                                    ou Alt+F4"
                        .into();
                }
            }
            Action::Finir => {
                self.demande = if self.tirage.is_some() {
                    self.finir_tirage_tape()
                } else if self.extrusion.is_some() {
                    self.finir_extrusion_tapee()
                } else if self.tient(Outil::Volume) {
                    self.finir_volume()
                } else if self.tient(Outil::Chemin) {
                    // L'outil lâché, les nœuds en main ne se montrent pas :
                    // Entrée ne pose pas un chemin qu'on ne voit pas.
                    self.poser_chemin()
                } else if !self.outil_en_main().is_some_and(Outil::trace) {
                    // De même pour les points d'un tracé qui attendent
                    // l'autre mode.
                    None
                } else if !self.saisie.vide() {
                    self.appliquer_longueur()
                } else if !self.mode_de_trace.par_points() && !self.polyligne.points.is_empty() {
                    // Une figure n'a que son premier point : Entrée fait ce
                    // que ferait le clic, vers la souris.
                    self.cliquer_trace()
                } else {
                    self.finir_trace(false)
                };
            }
            Action::RetirerPoint => {
                if !self.retirer_point() {
                    return Reaction::Rien;
                }
            }
            Action::Case(i) => self.choisir_case(i),
            Action::VueEnPlan => self.basculer_plan(),
            Action::VueEnElevation => self.basculer_elevation(),
            Action::NouvelleVue => self.nouvelle_vue(),
            Action::Vue(i) => self.aller_a_la_vue(i),
            Action::Outil(o) => {
                self.choisir_outil(o);
                self.message = format!("{} — {}", o.nom(), o.legende());
            }
            Action::Selection(o) => {
                self.choisir_selection(o);
                self.message = format!("{} — {}", o.nom(), o.legende());
            }
            Action::BasculerTrace => {
                self.basculer_trace();
            }
            Action::Orbite => self.basculer_orbite(),
            Action::MonterCouche => self.changer_couche(1),
            Action::DescendreCouche => self.changer_couche(-1),
            Action::CouperLaVue => self.basculer_coupe_3d(),
        }
        Reaction::Prise
    }

    /// **Remplit la sélection** d'un bloc — le Ctrl+F d'Axiom, et Suppr avec
    /// de l'air. La forme est celle de la sélection : des cases restent des
    /// cases.
    pub fn demande_remplir(&mut self, bloc: String) -> Option<Commande> {
        let Some(sel) = self.selection.boite() else {
            self.message = "aucune sélection".into();
            return None;
        };
        let mut params = Params::new();
        params.poser("bloc", Valeur::Texte(bloc));
        Some(Commande::Appliquer {
            op: "poser",
            params,
            sel,
            forme: self.forme_de_la_selection(&sel, true),
            compter: self.compter,
            seed: self.seed,
        })
    }

    /// Ce que le panneau de sélection affiche.
    ///
    /// **Le compte de sections se MESURE, il ne se déduit pas.** « Alignée sur
    /// les chunks » est vrai et ne prouve rien : une sélection alignée en x et
    /// z dont la hauteur tombe au milieu d'une tranche de seize ne couvre
    /// aucune section entière, et paie l'étage bloc.
    pub fn resume_selection(&self) -> Option<ResumeSelection> {
        let b = self.selection.boite()?;
        let (sx, sy, sz) = b.size();
        // Une sélection en cases se COMPTE sur ses propres sections : une
        // section pleine de l'ensemble est exactement ce que l'étage palette
        // demande, quelle que soit la boîte qui l'englobe.
        let (entieres, total, cases) = match &self.cases {
            Some(e) => (
                e.sections().filter(|(_, bits)| bits.est_pleine()).count(),
                e.nb_sections(),
                Some(e.len()),
            ),
            None => {
                let (a, t) = b.sections_entieres();
                (a, t, None)
            }
        };
        Some(ResumeSelection {
            taille: (sx, sy, sz),
            volume: b.volume(),
            min: b.min,
            max: b.max,
            sections: (entieres, total),
            alignee_chunk: b.est_alignee(Niveau::Chunk),
            cases,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeSelection {
    pub taille: (u32, u32, u32),
    /// Le volume de la BOÎTE, toujours — ce qu'une opération sans forme
    /// touchera. Pour une forme libre, ce qu'elle touche est `cases` : deux
    /// nombres différents, donc deux champs, sinon l'un finit affiché pour
    /// l'autre.
    pub volume: u128,
    pub min: BlockPos,
    pub max: BlockPos,
    pub sections: (usize, usize),
    pub alignee_chunk: bool,
    /// Le nombre de cases d'une sélection en cases ; `None` pour une boîte.
    pub cases: Option<u64>,
}

impl ResumeSelection {
    /// Ce que coûtera l'opération, en une phrase — et jamais une promesse que
    /// le compte ne soutient pas.
    pub fn verdict(&self) -> String {
        let (e, t) = self.sections;
        if t == 0 {
            return "aucune section touchée".into();
        }
        if e == t {
            format!("{e} / {t} sections entières — étage palette atteignable")
        } else {
            format!("{e} / {t} sections entières — le reste passera par l'étage BLOC")
        }
    }
}
