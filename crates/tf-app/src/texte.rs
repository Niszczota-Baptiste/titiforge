//! **Le texte en blocs** — le [*Text*] d'Axiom : un texte, une police, une
//! hauteur en blocs ; des lettres posées sur la face visée, ou gravées dans
//! la matière.
//!
//! Pur et sans écran, en trois temps qui se testent chacun seul
//! (`tests/texte.rs`) :
//!
//! 1. la police se RASTÉRISE en cases (`rasteriser`) — des positions
//!    entières, la couverture seuillée à la moitié ;
//! 2. le placement couche ces cases sur une face (`placer_texte`) : le haut
//!    des lettres suit la face — debout sur un mur, loin de soi sur un sol —
//!    et le texte se lit de gauche à droite depuis où l'on regarde ;
//! 3. le fil moteur en fait des cases du monde (`PlacementTexte::cases`),
//!    comme pour l'outil Forme : l'interface ne juge jamais une case.
//!
//! [*Text*]: https://axiomdocs.moulberry.com/tools/drawing/text.html

use std::sync::Arc;

use ab_glyph::{point, Font, FontRef, GlyphId, OutlinedGlyph, PxScale, ScaleFont};
use tf_ops::ensemble::Ensemble;
use tf_world::coords::{BBox, BlockPos, Height};

/// **Les polices du texte** : celles que la coque embarque déjà pour
/// elle-même — Pretendard couvre le latin ET le hangeul, Space Mono a la
/// chasse fixe. Lues telles quelles (OFL) : on rastérise leurs contours, on
/// ne les modifie pas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Police {
    #[default]
    Pretendard,
    PretendardDemiGras,
    SpaceMono,
}

impl Police {
    pub const TOUTES: [Police; 3] = [
        Police::Pretendard,
        Police::PretendardDemiGras,
        Police::SpaceMono,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            Police::Pretendard => "Pretendard",
            Police::PretendardDemiGras => "Pretendard demi-gras",
            Police::SpaceMono => "Space Mono",
        }
    }

    /// Le fichier de la police, tel qu'il est embarqué.
    pub fn octets(self) -> &'static [u8] {
        match self {
            Police::Pretendard => crate::habit::PRETENDARD_REGULIER,
            Police::PretendardDemiGras => crate::habit::PRETENDARD_DEMI_GRAS,
            Police::SpaceMono => crate::habit::SPACE_MONO,
        }
    }
}

/// Où tombe le curseur dans chaque ligne : à son début, en son milieu, à sa
/// fin. Mesuré sur l'AVANCE des caractères, comme tout traitement de texte
/// — une espace en tête de ligne décale la ligne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Alignement {
    #[default]
    Gauche,
    Centre,
    Droite,
}

impl Alignement {
    pub const TOUS: [Alignement; 3] = [Alignement::Gauche, Alignement::Centre, Alignement::Droite];

    pub fn nom(self) -> &'static str {
        match self {
            Alignement::Gauche => "à gauche",
            Alignement::Centre => "centré",
            Alignement::Droite => "à droite",
        }
    }

    /// Le décalage d'une ligne d'avance `largeur`, pour que le curseur
    /// tombe où l'alignement le dit. Centrée, une largeur impaire laisse la
    /// case du milieu sous le curseur.
    fn decalage(self, largeur: i32) -> i32 {
        match self {
            Alignement::Gauche => 0,
            Alignement::Centre => -largeur.div_euclid(2),
            Alignement::Droite => -largeur,
        }
    }
}

/// La plus grande hauteur de capitale, en blocs.
pub const HAUTEUR_MAX: u32 = 256;
/// La plus grande épaisseur, en blocs.
pub const PROFONDEUR_MAX: u32 = 64;
/// Le plus long texte, en caractères.
pub const CARACTERES_MAX: usize = 4096;
/// Le plafond d'un raster, en cases de sa BOÎTE : 2 048 × 2 048. La
/// couverture en demande un flottant par case, et un `vec!` refusé abandonne
/// le processus : on refuse avant, en le disant.
pub const CASES_MAX: u64 = 1 << 22;
/// Le plafond des cases POSÉES — raster × épaisseur —, celui de la plus
/// grande forme de l'outil Forme (256³) : le fil moteur les range une par
/// une.
pub const CASES_POSEES_MAX: u64 = 1 << 24;
/// Au-delà de ce nombre d'arêtes, l'aperçu ne trace que la boîte du texte :
/// il se refait à chaque image, et une page de lettres de deux cents blocs
/// en compte des centaines de milliers.
pub const ARETES_APERCU_MAX: usize = 8192;

/// **Ce que l'outil Texte règle.**
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReglageTexte {
    /// Le texte ; un saut de ligne commence une ligne.
    pub texte: String,
    pub police: Police,
    /// La hauteur des CAPITALES, en blocs : un « H » fait exactement
    /// `hauteur` blocs, posé sur la ligne de base. Les jambages (g, p)
    /// descendent dessous, les accents montent dessus.
    pub hauteur: u32,
    /// L'épaisseur des lettres, en blocs.
    pub profondeur: u32,
    pub alignement: Alignement,
    /// Des lettres CREUSES : seules les cases du bord de chaque lettre.
    pub contour: bool,
    /// N'écrit que dans l'AIR (*Keep Existing*).
    pub garder: bool,
    /// **En formes** : les lettres au DEMI-bloc — un raster deux fois plus
    /// fin, habillé de dalles, d'escaliers et de quarts de bloc de la famille
    /// du bloc en main, verticaux sur un mur. La hauteur reste celle d'une
    /// capitale, en blocs.
    pub en_formes: bool,
}

impl Default for ReglageTexte {
    fn default() -> ReglageTexte {
        ReglageTexte {
            texte: "Minefield".into(),
            police: Police::Pretendard,
            hauteur: 12,
            profondeur: 1,
            alignement: Alignement::Gauche,
            contour: false,
            garder: false,
            en_formes: false,
        }
    }
}

/// Ce qui décide du raster, et rien d'autre : la clé de son cache.
pub type CleRaster = (String, Police, u32, Alignement, bool, bool);

impl ReglageTexte {
    /// Ce qui DESSINE : le texte, la police, la hauteur, l'alignement et le
    /// contour. L'épaisseur et « garder » n'y sont pour rien — ils disent où
    /// et comment POSER, et changer l'un ne doit pas refaire le raster.
    pub fn cle_du_raster(&self) -> CleRaster {
        (
            self.texte.clone(),
            self.police,
            self.hauteur,
            self.alignement,
            self.contour,
            self.en_formes,
        )
    }

    /// Le raster de ce réglage — en DEMI-blocs s'il est en formes : une
    /// capitale de `hauteur` blocs y fait `2 · hauteur` cases.
    pub fn rasteriser(&self) -> Result<Raster, String> {
        let hauteur = if self.en_formes {
            self.hauteur.saturating_mul(2)
        } else {
            self.hauteur
        };
        let r = rasteriser(&self.texte, self.police, hauteur, self.alignement)?;
        Ok(if self.contour { r.contour() } else { r })
    }

    /// **Ce que le journal en dit** : la première ligne qui porte quelque
    /// chose, abrégée — « Écrire « Minefield » », pas un paragraphe.
    pub fn extrait(&self) -> String {
        const LONGUEUR: usize = 24;
        let mut lignes = self.texte.lines().map(str::trim).filter(|l| !l.is_empty());
        let premiere = lignes.next().unwrap_or_default();
        let mut s: String = premiere.chars().take(LONGUEUR).collect();
        if premiere.chars().count() > LONGUEUR || lignes.next().is_some() {
            s.push('…');
        }
        s
    }
}

/// **Un texte rastérisé** : ses cases pleines, dans le repère du TEXTE —
/// x vers la droite, y vers le BAS, la ligne de base de la DERNIÈRE ligne en
/// y = 0, le curseur en x = 0. La case (x, y) est le carré [x, x+1) ×
/// [y, y+1) : la rangée posée sur la ligne de base est donc y = −1.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Raster {
    /// Le coin haut-gauche de la boîte des cases pleines.
    pub min: [i32; 2],
    pub largeur: u32,
    pub hauteur: u32,
    /// Rangée par rangée, de haut en bas.
    pleines: Vec<bool>,
}

impl Raster {
    /// Un raster depuis ses cases — pour les tests, et pour `contour`.
    pub fn depuis_cases(cases: impl IntoIterator<Item = [i32; 2]>) -> Raster {
        let cases: Vec<[i32; 2]> = cases.into_iter().collect();
        let Some(&[x0, y0]) = cases.first() else {
            return Raster::default();
        };
        let (mut min, mut max) = ([x0, y0], [x0, y0]);
        for &[x, y] in &cases {
            min = [min[0].min(x), min[1].min(y)];
            max = [max[0].max(x), max[1].max(y)];
        }
        let largeur = (i64::from(max[0]) - i64::from(min[0]) + 1) as u32;
        let hauteur = (i64::from(max[1]) - i64::from(min[1]) + 1) as u32;
        let mut r = Raster {
            min,
            largeur,
            hauteur,
            pleines: vec![false; largeur as usize * hauteur as usize],
        };
        for [x, y] in cases {
            let i = r.indice(x, y).expect("dans sa propre boîte");
            r.pleines[i] = true;
        }
        r
    }

    fn indice(&self, x: i32, y: i32) -> Option<usize> {
        let dx = i64::from(x) - i64::from(self.min[0]);
        let dy = i64::from(y) - i64::from(self.min[1]);
        if dx < 0 || dy < 0 || dx >= i64::from(self.largeur) || dy >= i64::from(self.hauteur) {
            return None;
        }
        Some(dy as usize * self.largeur as usize + dx as usize)
    }

    /// La case (x, y) est-elle pleine ?
    pub fn contient(&self, x: i32, y: i32) -> bool {
        self.indice(x, y).is_some_and(|i| self.pleines[i])
    }

    /// Le nombre de cases pleines.
    pub fn compte(&self) -> usize {
        self.pleines.iter().filter(|p| **p).count()
    }

    pub fn est_vide(&self) -> bool {
        !self.pleines.iter().any(|p| *p)
    }

    /// Les cases pleines, rangée par rangée.
    pub fn cases(&self) -> impl Iterator<Item = [i32; 2]> + '_ {
        let l = self.largeur.max(1) as usize;
        self.pleines
            .iter()
            .enumerate()
            .filter(|(_, p)| **p)
            .map(move |(i, _)| [self.min[0] + (i % l) as i32, self.min[1] + (i / l) as i32])
    }

    /// **Le contour** : les cases pleines qui touchent une case vide par un
    /// CÔTÉ — des lettres creuses d'une case d'épaisseur. Par les côtés et
    /// non les coins : un trait en diagonale resterait sinon troué.
    pub fn contour(&self) -> Raster {
        Raster::depuis_cases(self.cases().filter(|&[x, y]| {
            !(self.contient(x - 1, y)
                && self.contient(x + 1, y)
                && self.contient(x, y - 1)
                && self.contient(x, y + 1))
        }))
    }

    /// **Les arêtes du BORD** — entre une case pleine et une vide —,
    /// fusionnées en segments, en coordonnées de COINS : (u, v) est le coin
    /// haut-gauche de la case (u, v). C'est ce que l'aperçu dessine, et leur
    /// nombre suit le DESSIN des lettres, pas leur surface.
    ///
    /// Deux unités voisines ne fusionnent que si c'est la MÊME case qui est
    /// pleine des deux côtés : deux lettres qui se touchent par un coin font
    /// deux traits qui se croisent, pas une ligne qui passe à travers.
    pub fn aretes(&self) -> Vec<([i32; 2], [i32; 2])> {
        let mut v = Vec::new();
        let [x0, y0] = self.min;
        let (l, h) = (self.largeur as i32, self.hauteur as i32);
        // Horizontales : au-dessus de chaque rangée, et sous la dernière.
        for y in y0..=y0 + h {
            let mut debut: Option<(i32, bool)> = None;
            for x in x0..=x0 + l {
                let bord = if x < x0 + l {
                    let (dessus, dessous) = (self.contient(x, y - 1), self.contient(x, y));
                    (dessus != dessous).then_some(dessous)
                } else {
                    None
                };
                match (debut, bord) {
                    (Some((_, a)), Some(b)) if a == b => {}
                    _ => {
                        if let Some((d, _)) = debut.take() {
                            v.push(([d, y], [x, y]));
                        }
                        debut = bord.map(|b| (x, b));
                    }
                }
            }
        }
        // Verticales : à gauche de chaque colonne, et à droite de la
        // dernière.
        for x in x0..=x0 + l {
            let mut debut: Option<(i32, bool)> = None;
            for y in y0..=y0 + h {
                let bord = if y < y0 + h {
                    let (gauche, droite) = (self.contient(x - 1, y), self.contient(x, y));
                    (gauche != droite).then_some(droite)
                } else {
                    None
                };
                match (debut, bord) {
                    (Some((_, a)), Some(b)) if a == b => {}
                    _ => {
                        if let Some((d, _)) = debut.take() {
                            v.push(([x, d], [x, y]));
                        }
                        debut = bord.map(|b| (y, b));
                    }
                }
            }
        }
        v
    }
}

/// **Rastérise un texte** à `hauteur` blocs de capitale.
///
/// Chaque caractère se pose à une position ENTIÈRE — un « e » est le même
/// partout où il tombe, ce qu'une position fractionnaire ne garantirait
/// pas en blocs — et chaque ligne sur une ligne de base entière, à une
/// avance de ligne entière. Une case est pleine quand la lettre en couvre
/// au moins la MOITIÉ.
///
/// Refuse, en le disant : un texte sans rien de visible ; un caractère que
/// la police n'a pas, en le nommant — il sortirait en rectangle vide, une
/// lettre fausse qui a l'air d'une vraie ; un texte au-delà de
/// `CARACTERES_MAX` ; un raster au-delà de `CASES_MAX`.
pub fn rasteriser(
    texte: &str,
    police: Police,
    hauteur: u32,
    alignement: Alignement,
) -> Result<Raster, String> {
    let n = texte.chars().count();
    if n > CARACTERES_MAX {
        return Err(format!(
            "texte trop long : {n} caractères, au-delà de {CARACTERES_MAX}"
        ));
    }
    let fonte = FontRef::try_from_slice(police.octets())
        .map_err(|_| format!("{} : police illisible", police.nom()))?;
    // Les bornes d'un contour sont déjà RETOURNÉES pour l'écran : `min.y`
    // porte le HAUT du glyphe (y_max en unités de police), `max.y` son pied.
    let cap = fonte
        .outline(fonte.glyph_id('H'))
        .map(|o| o.bounds.min.y - o.bounds.max.y)
        .filter(|c| *c > 0.0)
        .ok_or_else(|| format!("{} n'a pas de « H » pour se mesurer", police.nom()))?;
    let h = hauteur.clamp(1, HAUTEUR_MAX) as f32;
    // `PxScale` est la hauteur en pixels de `ascent − descent` : la capitale
    // en fait donc `h` quand l'échelle vaut h × (ascent − descent) / cap.
    let echelle = PxScale::from(h * fonte.height_unscaled() / cap);
    let mise = fonte.as_scaled(echelle);
    let interligne = (mise.height() + mise.line_gap()).round().max(1.0) as i32;

    let mut manquants: Vec<char> = Vec::new();
    for c in texte.chars() {
        if !c.is_control()
            && !c.is_whitespace()
            && fonte.glyph_id(c) == GlyphId(0)
            && !manquants.contains(&c)
        {
            manquants.push(c);
        }
    }
    if !manquants.is_empty() {
        let liste: String = manquants.iter().take(8).collect();
        return Err(format!(
            "{} n'a pas « {liste} » — essayer une autre police",
            police.nom()
        ));
    }

    // Les glyphes, posés ligne par ligne, la DERNIÈRE sur y = 0.
    let lignes: Vec<&str> = texte.split('\n').collect();
    let derniere = lignes.len() as i64 - 1;
    let mut glyphes: Vec<OutlinedGlyph> = Vec::new();
    for (i, ligne) in lignes.iter().enumerate() {
        let base = (i as i64 - derniere) * i64::from(interligne);
        let base = i32::try_from(base).map_err(|_| "trop de lignes".to_string())?;
        let mut avance = 0.0f32;
        let mut prec: Option<GlyphId> = None;
        let mut poses = Vec::new();
        for c in ligne.chars().filter(|c| !c.is_control()) {
            let id = fonte.glyph_id(c);
            // Mesuré : 0 pour nos trois polices — Pretendard porte son
            // crénage en GPOS, qu'`ab_glyph` ne lit pas, et Space Mono est à
            // chasse fixe. L'appel sert une police qui a une table `kern`.
            if let Some(p) = prec {
                avance += mise.kern(p, id);
            }
            poses.push((id, avance.round()));
            avance += mise.h_advance(id);
            prec = Some(id);
        }
        let decalage = alignement.decalage(avance.round() as i32) as f32;
        for (id, x) in poses {
            let g = id.with_scale_and_position(echelle, point(x + decalage, base as f32));
            if let Some(o) = fonte.outline_glyph(g) {
                glyphes.push(o);
            }
        }
    }
    let Some(premier) = glyphes.first() else {
        return Err("le texte n'a rien de visible".into());
    };
    let mut boite = premier.px_bounds();
    for g in &glyphes {
        let b = g.px_bounds();
        boite.min.x = boite.min.x.min(b.min.x);
        boite.min.y = boite.min.y.min(b.min.y);
        boite.max.x = boite.max.x.max(b.max.x);
        boite.max.y = boite.max.y.max(b.max.y);
    }
    let l = (boite.max.x - boite.min.x).max(0.0) as u64;
    let hh = (boite.max.y - boite.min.y).max(0.0) as u64;
    if l.saturating_mul(hh) > CASES_MAX {
        return Err(format!(
            "texte trop grand : {l} × {hh} cases, au-delà de {CASES_MAX} — moins de texte, \
             ou des lettres plus petites"
        ));
    }

    // La couverture, glyphe par glyphe — la plus forte gagne là où deux
    // lettres se chevauchent (un crénage serré).
    let mut couverture = vec![0.0f32; (l * hh) as usize];
    let (bx, by) = (boite.min.x as i64, boite.min.y as i64);
    for g in &glyphes {
        let b = g.px_bounds();
        let (gx, gy) = (b.min.x as i64 - bx, b.min.y as i64 - by);
        g.draw(|x, y, c| {
            let (px, py) = (gx + i64::from(x), gy + i64::from(y));
            if px >= 0 && py >= 0 && (px as u64) < l && (py as u64) < hh {
                let k = py as usize * l as usize + px as usize;
                couverture[k] = couverture[k].max(c);
            }
        });
    }
    let cases = couverture
        .iter()
        .enumerate()
        .filter(|(_, c)| **c >= 0.5)
        .map(|(k, _)| {
            [
                (bx + (k as u64 % l) as i64) as i32,
                (by + (k as u64 / l) as i64) as i32,
            ]
        });
    let r = Raster::depuis_cases(cases);
    if r.est_vide() {
        return Err("le texte n'a rien de visible à cette hauteur".into());
    }
    Ok(r)
}

/// **Un texte rastérisé, prêt à poser** : ses cases, et les arêtes de leur
/// bord pour l'aperçu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexteRasterise {
    /// Partagé : le geste l'emporte au fil moteur sans le recopier.
    pub raster: Arc<Raster>,
    pub aretes: Vec<([i32; 2], [i32; 2])>,
}

impl TexteRasterise {
    pub fn depuis(r: &ReglageTexte) -> Result<TexteRasterise, String> {
        let raster = r.rasteriser()?;
        let aretes = raster.aretes();
        Ok(TexteRasterise {
            raster: Arc::new(raster),
            aretes,
        })
    }
}

/// **Le dernier raster demandé**, gardé tant que ce qui dessine ne change
/// pas : l'aperçu le relit à chaque image, et rastériser une police coûte
/// des millisecondes — un champ de texte qui reçoit une frappe ne doit pas
/// en payer soixante par seconde.
#[derive(Debug, Clone, Default)]
pub struct Memo {
    cle: Option<CleRaster>,
    rendu: Option<Result<Arc<TexteRasterise>, String>>,
    /// Combien de fois le raster a été refait — c'est ce qu'un test compte.
    pub rasterisations: u64,
}

impl Memo {
    pub fn obtenir(&mut self, r: &ReglageTexte) -> Result<Arc<TexteRasterise>, String> {
        let cle = r.cle_du_raster();
        if self.cle.as_ref() != Some(&cle) || self.rendu.is_none() {
            self.rendu = Some(TexteRasterise::depuis(r).map(Arc::new));
            self.cle = Some(cle);
            self.rasterisations += 1;
        }
        self.rendu.clone().expect("posé juste au-dessus")
    }
}

/// **Où le texte se pose, et couché comment** : l'origine (la case du
/// curseur), les directions du texte dans le monde, et celle où il
/// s'épaissit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacementTexte {
    /// La case du curseur : celle où l'on poserait, ou celle qu'on vise
    /// quand on grave. La case (0, −1) du raster y tombe.
    pub origine: BlockPos,
    /// La droite du texte, dans le monde — un pas unitaire sur un axe.
    pub droite: [i32; 3],
    /// Le haut des lettres.
    pub haut: [i32; 3],
    /// Le sens de l'épaisseur : hors de la matière pour poser, dedans pour
    /// graver.
    pub epaisseur: [i32; 3],
    pub profondeur: u32,
    /// Le raster est en DEMI-blocs (« en formes ») : deux cases par bloc sur
    /// la droite et le haut, l'épaisseur en blocs entiers.
    pub demi: bool,
}

impl PlacementTexte {
    /// La case du monde où tombe la case (x, y) du raster, à la couche `k`
    /// de l'épaisseur. `None` hors du domaine des coordonnées.
    pub fn case(&self, x: i32, y: i32, k: i32) -> Option<BlockPos> {
        let h = -1i64 - i64::from(y);
        let o = [self.origine.x, self.origine.y, self.origine.z];
        let mut p = [0i32; 3];
        for a in 0..3 {
            let v = i64::from(o[a])
                + i64::from(x) * i64::from(self.droite[a])
                + h * i64::from(self.haut[a])
                + i64::from(k) * i64::from(self.epaisseur[a]);
            p[a] = i32::try_from(v).ok()?;
        }
        Some(BlockPos::new(p[0], p[1], p[2]))
    }

    /// **La boîte du texte posé**, sans construire une case : les coins
    /// opposés du raster, aux deux bouts de l'épaisseur.
    pub fn boite(&self, r: &Raster) -> Option<BBox> {
        if r.est_vide() {
            return None;
        }
        let (x0, y0) = (r.min[0], r.min[1]);
        let x1 = x0.checked_add(r.largeur as i32 - 1)?;
        let y1 = y0.checked_add(r.hauteur as i32 - 1)?;
        let bloc = |v: i32| if self.demi { v.div_euclid(2) } else { v };
        let (x0, y0, x1, y1) = (bloc(x0), bloc(y0), bloc(x1), bloc(y1));
        let k1 = self.profondeur.clamp(1, PROFONDEUR_MAX) as i32 - 1;
        let a = self.case(x0, y0, 0)?;
        let b = self.case(x1, y1, k1)?;
        Some(BBox::new(a, b))
    }

    /// **Le texte au HUITIÈME près** — un raster en demi-blocs (`demi`) :
    /// chaque case du raster est un quart de la face d'un bloc, sur toute son
    /// épaisseur. Ses huitièmes suivent la droite et le haut du texte dans le
    /// monde, dans le sens de chacun : sur un axe négatif, la moitié « de
    /// gauche » est l'autre. Ce que « Poser en formes » habille, dalles et
    /// escaliers verticaux compris.
    pub fn huitiemes(
        &self,
        r: &Raster,
        monde: Height,
    ) -> Result<(BBox, tf_ops::huitiemes::Huitiemes), String> {
        use tf_ops::huitiemes::{bit, Huitiemes};
        let k1 = self.profondeur.clamp(1, PROFONDEUR_MAX);
        let total = r.compte() as u64 * u64::from(k1);
        if total > CASES_POSEES_MAX {
            return Err(format!(
                "texte trop lourd : {total} demi-cases, au-delà de {CASES_POSEES_MAX} — moins \
                 épais, ou plus petit"
            ));
        }
        // Le huitième (0 ou 1) d'un axe du monde, pour une moitié de raster :
        // sur un axe positif la moitié 0 est le bas de l'axe, sur un négatif
        // le haut.
        let axe = |dir: [i32; 3]| dir.iter().position(|&c| c != 0).unwrap_or(0);
        let (ad, ah, ae) = (axe(self.droite), axe(self.haut), axe(self.epaisseur));
        let mut masques: std::collections::HashMap<BlockPos, u8> = std::collections::HashMap::new();
        for [x, y] in r.cases() {
            let (bx, by) = (x.div_euclid(2), y.div_euclid(2));
            // Le long de la droite : la moitié gauche est 0 ; le long du haut,
            // y descend : la moitié du HAUT de la case est y pair.
            let sd = x.rem_euclid(2) as u8;
            let sh = 1 - y.rem_euclid(2) as u8;
            let oriente = |s: u8, dir: [i32; 3], a: usize| if dir[a] > 0 { s } else { 1 - s };
            let od = oriente(sd, self.droite, ad);
            let oh = oriente(sh, self.haut, ah);
            let mut m = 0u8;
            for oe in 0..2u8 {
                let mut o = [0u8; 3];
                o[ad] = od;
                o[ah] = oh;
                o[ae] = oe;
                m |= bit(o[0], o[1], o[2]);
            }
            for k in 0..k1 as i32 {
                let Some(p) = self.case(bx, by, k) else {
                    return Err("le texte sort du domaine des coordonnées".into());
                };
                if p.y >= monde.min_y && p.y <= monde.max_y {
                    *masques.entry(p).or_insert(0) |= m;
                }
            }
        }
        let mut h = Huitiemes::new();
        for (p, m) in masques {
            h.poser(p, m);
        }
        let bornes = h
            .bornes()
            .ok_or_else(|| "le texte tombe hors de la hauteur du monde".to_string())?;
        Ok((bornes, h))
    }

    /// **Les cases du texte**, et leurs bornes EXACTES — ce que l'opération
    /// reçoit. Ce qui sort de la hauteur du monde n'y est pas : la grille
    /// ne s'étend pas plus haut que le jeu.
    pub fn cases(&self, r: &Raster, monde: Height) -> Result<(BBox, Ensemble), String> {
        let k1 = self.profondeur.clamp(1, PROFONDEUR_MAX);
        let total = r.compte() as u64 * u64::from(k1);
        if total > CASES_POSEES_MAX {
            return Err(format!(
                "texte trop lourd : {total} blocs, au-delà de {CASES_POSEES_MAX} — moins \
                 épais, ou plus petit"
            ));
        }
        let mut e = Ensemble::new();
        for [x, y] in r.cases() {
            for k in 0..k1 as i32 {
                let Some(p) = self.case(x, y, k) else {
                    return Err("le texte sort du domaine des coordonnées".into());
                };
                if p.y >= monde.min_y && p.y <= monde.max_y {
                    e.inserer(p);
                }
            }
        }
        let bornes = e
            .bornes()
            .ok_or_else(|| "le texte tombe hors de la hauteur du monde".to_string())?;
        Ok((bornes, e))
    }

    /// **Un COIN du repère du texte**, en coordonnées monde : le coin (u, v)
    /// du raster — haut-gauche de la case (u, v) — sur le plan d'épaisseur
    /// `kappa` (0 : la face où le texte commence ; `profondeur` : l'autre
    /// bout ; une fraction pour décoller un trait de la face).
    ///
    /// Une case du raster occupe le CUBE de sa case du monde : le long d'un
    /// axe négatif, son bord « gauche » est l'autre face du cube — d'où le
    /// demi-pas `(1 − s) / 2`.
    pub fn coin(&self, u: i32, v: i32, kappa: f32) -> [f32; 3] {
        let o = [self.origine.x, self.origine.y, self.origine.z];
        let pas = if self.demi { 0.5 } else { 1.0 };
        let mut p = [0f32; 3];
        for a in 0..3 {
            let mut c = f64::from(o[a]);
            for (dir, t) in [
                (self.droite[a], pas * f64::from(u)),
                (self.haut[a], -pas * f64::from(v)),
                (self.epaisseur[a], f64::from(kappa)),
            ] {
                if dir != 0 {
                    let s = f64::from(dir);
                    c += (1.0 - s) / 2.0 + s * t;
                }
            }
            p[a] = c as f32;
        }
        p
    }
}

/// **Où le texte se pose sous le curseur, et couché comment.**
///
/// - `case` est la case visée, `pose` sa voisine par la face touchée :
///   `pose − case` sort de la matière, c'est la normale de la face.
/// - Sur un MUR, le haut des lettres est le haut du monde : le texte se lit
///   debout, comme une pancarte.
/// - Sur un SOL ou un PLAFOND, c'est le haut de l'IMAGE (`haut_image`),
///   couché sur la face et ramené à un axe : le texte se lit à l'endroit
///   depuis où l'on regarde — loin de soi sur un sol, vers soi au plafond.
///   Vu à l'horizontale, le haut de l'image ne dit plus rien sur la face :
///   c'est alors le REGARD (`avant`) qui décide.
/// - La droite est `haut × normale` : de gauche à droite pour qui regarde
///   la face.
/// - Poser part de `pose` et s'épaissit hors de la matière ; graver part de
///   `case` et s'enfonce dedans.
///
/// `None` si les deux cases ne sont pas voisines par une face, ou si le
/// regard ne dit rien (vecteurs nuls ou non finis).
pub fn placer_texte(
    case: BlockPos,
    pose: BlockPos,
    avant: [f32; 3],
    haut_image: [f32; 3],
    graver: bool,
    profondeur: u32,
) -> Option<PlacementTexte> {
    let n = [
        i64::from(pose.x) - i64::from(case.x),
        i64::from(pose.y) - i64::from(case.y),
        i64::from(pose.z) - i64::from(case.z),
    ];
    if n.iter().map(|c| c.abs()).sum::<i64>() != 1 {
        return None;
    }
    let n = n.map(|c| c as i32);
    let haut = if n[1] == 0 {
        [0, 1, 0]
    } else {
        let (mut x, mut z) = (haut_image[0], haut_image[2]);
        if !(x.is_finite() && z.is_finite()) || x.abs().max(z.abs()) < 1e-3 {
            let s = n[1] as f32;
            (x, z) = (avant[0] * s, avant[2] * s);
        }
        if !(x.is_finite() && z.is_finite()) || x.abs().max(z.abs()) < 1e-6 {
            return None;
        }
        // À égalité, X : un départage TOTAL, sinon l'axe clignote quand on
        // regarde pile en diagonale.
        if x.abs() >= z.abs() {
            [x.signum() as i32, 0, 0]
        } else {
            [0, 0, z.signum() as i32]
        }
    };
    let droite = [
        haut[1] * n[2] - haut[2] * n[1],
        haut[2] * n[0] - haut[0] * n[2],
        haut[0] * n[1] - haut[1] * n[0],
    ];
    let (origine, epaisseur) = if graver {
        (case, n.map(|c| -c))
    } else {
        (pose, n)
    };
    Some(PlacementTexte {
        origine,
        droite,
        haut,
        epaisseur,
        profondeur: profondeur.clamp(1, PROFONDEUR_MAX),
        demi: false,
    })
}
