//! **La SYMÉTRIE** — le [*Setup Symmetry*](https://axiomdocs.moulberry.com/builder/buildertools/setupsymmetry.html)
//! d'Axiom : un CENTRE, des miroirs, une rotation, et chaque geste d'outil
//! se répète sur ses images.
//!
//! Le cœur n'a pas de mode, et la symétrie n'en est pas un : c'est une liste
//! d'IMAGES — les éléments du groupe qu'engendrent les réglages —, et une
//! opération symétrique n'est qu'une suite de PASSES, une par jeu de
//! paramètres distinct, rendues en UN rapport, donc journalisées en UNE
//! entrée. Peindre de la pierre en quatre exemplaires est UNE passe sur
//! l'union des cases ; poser un escalier en miroir en est deux, parce que
//! l'escalier réfléchi ne regarde pas du même côté.
//!
//! **Le centre est en DEMI-BLOCS.** `2x + 1` tombe au milieu du bloc `x`,
//! `2x` sur sa face ouest : c'est ce qui pose le centre sur une face, une
//! arête ou un coin, comme le nœud d'Axiom, sans un seul flottant. L'image
//! d'une case par une RÉFLEXION reste une case, quel que soit le centre. Le
//! QUART de tour, lui, échange l'est et le sud : il n'envoie le milieu d'un
//! bloc sur le milieu d'un bloc que si le centre tombe, vu d'en haut, au
//! milieu d'un bloc ou sur un coin — jamais au milieu d'une arête. Ce cas-là
//! est REFUSÉ, et nommé : arrondir déplacerait chaque image d'un demi-bloc,
//! donc d'un bloc entier une fois sur deux.
//!
//! **Les orientations suivent par la règle du pack** ([`Regle`], la même
//! que `//rotate`) : une image s'écrit `MX^m ∘ R^k`, donc son état se
//! réécrit par « tourner de k quarts, puis réfléchir est-ouest » — deux
//! transformations que les règles dérivées savent faire. Ce qu'elles ne
//! savent pas réécrire reste tel quel, et se DIT.
//!
//! **Pas de miroir haut-bas.** Les règles dérivées tournent autour de la
//! verticale et réfléchissent est-ouest ou nord-sud ; un escalier renversé
//! est un autre ÉTAT (`half=top`), qu'aucune d'elles ne sait atteindre.
//! Refléter les cases sans les états poserait des escaliers à l'envers sous
//! chaque marche : pas encore, plutôt que faux.

use tf_anvil::Interner;
use tf_blocks::Transfo;
use tf_world::coords::{BBox, BlockPos};
use tf_world::selection::Direction;
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

use crate::catalogue::{self, Descripteur, Params, Saisie, Travail, Valeur};
use crate::edition::{echouer, Erreur};
use crate::ensemble::Ensemble;
use crate::executer::{executer, CompteRendu, Options, Regle};
use crate::forme::Forme;

/// Jusqu'où un centre peut aller, en DEMI-blocs : la bordure du monde,
/// ±30 millions de blocs. Au-delà, l'image d'une case du monde sortirait des
/// `i32` — et un centre y est de toute façon une faute de frappe.
pub const CENTRE_MAX: i64 = 60_000_000;

/// Ce qu'une union de boîtes peut coûter quand elle doit devenir un ensemble
/// de cases : une boîte d'un geste d'outil pèse quelques octets, une
/// sélection entière des gigaoctets. Au-delà, la symétrie REFUSE plutôt que
/// de matérialiser — un geste d'outil n'a aucune raison d'en arriver là.
pub const OCTETS_UNION_MAX: u128 = 64 << 20;

/// **Une image** : `MX^miroir ∘ R^quarts` — d'abord les quarts de tour
/// (d'est vers le sud, comme `Transfo::Rot90`), puis le miroir est-ouest.
/// Les huit éléments du groupe du carré s'écrivent tous ainsi, et c'est ce
/// qui donne la réécriture de leurs états.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Image {
    pub miroir: bool,
    pub quarts: u8,
}

impl Image {
    pub const IDENTITE: Image = Image {
        miroir: false,
        quarts: 0,
    };
    pub const QUART: Image = Image {
        miroir: false,
        quarts: 1,
    };
    pub const DEMI: Image = Image {
        miroir: false,
        quarts: 2,
    };
    pub const MIROIR_X: Image = Image {
        miroir: true,
        quarts: 0,
    };
    /// `z → −z` : le miroir est-ouest APRÈS un demi-tour.
    pub const MIROIR_Z: Image = Image {
        miroir: true,
        quarts: 2,
    };

    /// `self ∘ autre` : d'abord `autre`, puis `self`. Une seule identité
    /// suffit à tout ramener à la forme `MX^m ∘ R^k` : `R ∘ MX = MX ∘ R⁻¹`.
    pub fn apres(self, autre: Image) -> Image {
        let k = if autre.miroir {
            (4 - self.quarts % 4) % 4
        } else {
            self.quarts % 4
        };
        Image {
            miroir: self.miroir != autre.miroir,
            quarts: (k + autre.quarts % 4) % 4,
        }
    }

    /// L'image d'un écart `(dx, dz)` au centre : les quarts de tour, puis le
    /// miroir. Croisée à `Transfo::position` — le sens d'une rotation
    /// s'ANCRE, il ne se recopie pas.
    pub fn ecart(self, dx: i64, dz: i64) -> (i64, i64) {
        let (mut x, mut z) = (dx, dz);
        for _ in 0..self.quarts % 4 {
            (x, z) = (-z, x);
        }
        if self.miroir {
            x = -x;
        }
        (x, z)
    }

    /// **Les transformations d'ÉTAT, dans l'ordre où les appliquer.** Une
    /// seule quand l'image EST l'une des cinq que les règles connaissent —
    /// la même règle que `//rotate` ou `//flip`, pas une composition qui
    /// pourrait manquer une étape là où la règle directe ne manque rien. Les
    /// deux miroirs DIAGONAUX seuls se composent : un quart de tour, puis le
    /// miroir est-ouest.
    pub fn transfos(self) -> impl Iterator<Item = Transfo> {
        let (a, b) = match (self.miroir, self.quarts % 4) {
            (false, 0) => (None, None),
            (false, 1) => (Some(Transfo::Rot90), None),
            (false, 2) => (Some(Transfo::Rot180), None),
            (false, _) => (Some(Transfo::Rot270), None),
            (true, 0) => (Some(Transfo::MiroirX), None),
            (true, 2) => (Some(Transfo::MiroirZ), None),
            (true, 1) => (Some(Transfo::Rot90), Some(Transfo::MiroirX)),
            (true, _) => (Some(Transfo::Rot270), Some(Transfo::MiroirX)),
        };
        a.into_iter().chain(b)
    }

    /// L'image d'une `Transfo` — les cinq s'écrivent toutes `MX^m ∘ R^k`.
    pub fn de(t: Transfo) -> Image {
        match t {
            Transfo::Rot90 => Image::QUART,
            Transfo::Rot180 => Image::DEMI,
            Transfo::Rot270 => Image {
                miroir: false,
                quarts: 3,
            },
            Transfo::MiroirX => Image::MIROIR_X,
            Transfo::MiroirZ => Image::MIROIR_Z,
        }
    }

    /// La `Transfo` qui EST cette image, s'il y en a une : l'identité et les
    /// deux miroirs diagonaux n'en ont pas.
    pub fn en_transfo(self) -> Option<Transfo> {
        match (self.miroir, self.quarts % 4) {
            (false, 1) => Some(Transfo::Rot90),
            (false, 2) => Some(Transfo::Rot180),
            (false, 3) => Some(Transfo::Rot270),
            (true, 0) => Some(Transfo::MiroirX),
            (true, 2) => Some(Transfo::MiroirZ),
            _ => None,
        }
    }

    /// L'inverse : un quart de tour se défait dans l'autre sens, et un
    /// miroir — `MX ∘ R^k` compris — est sa propre inverse.
    pub fn inverse(self) -> Image {
        if self.miroir {
            self
        } else {
            Image {
                miroir: false,
                quarts: (4 - self.quarts % 4) % 4,
            }
        }
    }

    /// **Ce que devient une transformation vue dans le miroir** : la
    /// conjuguée `self ∘ t ∘ self⁻¹`. Tourner d'un quart vers la droite,
    /// vu dans un miroir, c'est tourner d'un quart vers la GAUCHE ; et un
    /// miroir est-ouest, vu après un quart de tour, est un miroir nord-sud.
    pub fn conjuguer(self, t: Transfo) -> Transfo {
        let c = self.apres(Image::de(t)).apres(self.inverse());
        // Les rotations restent des rotations et les miroirs d'axe des
        // miroirs d'axe : ce sont les classes de conjugaison du carré.
        c.en_transfo()
            .expect("la conjuguée d'une transformation d'axe en est une")
    }

    /// Vraie si elle échange l'est et le sud — un nombre impair de quarts.
    pub fn echange(self) -> bool {
        self.quarts % 2 == 1
    }

    /// Son nom, pour un écran.
    pub fn nom(self) -> &'static str {
        match (self.miroir, self.quarts % 4) {
            (false, 0) => "l'original",
            (false, 1) => "quart de tour",
            (false, 2) => "demi-tour",
            (false, _) => "trois quarts de tour",
            (true, 0) => "miroir est-ouest",
            (true, 2) => "miroir nord-sud",
            (true, 1) => "miroir diagonal nord-ouest — sud-est",
            (true, _) => "miroir diagonal nord-est — sud-ouest",
        }
    }
}

/// **Une symétrie** : un centre en demi-blocs, et les images qu'engendrent
/// ses réglages — l'original toujours en tête.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symetrie {
    centre: [i64; 3],
    images: Vec<Image>,
}

impl Symetrie {
    /// Le groupe qu'engendrent un miroir est-ouest, un miroir nord-sud et
    /// une rotation d'ordre 1, 2 ou 4 autour de la verticale. Deux miroirs
    /// engendrent aussi le demi-tour, un miroir et le quart de tour les huit
    /// éléments du carré : le groupe se CALCULE, il ne s'énumère pas à la
    /// main.
    pub fn nouvelle(
        centre: [i64; 3],
        miroir_x: bool,
        miroir_z: bool,
        ordre: u8,
    ) -> Result<Symetrie, String> {
        if let Some(c) = centre.iter().find(|c| c.abs() > CENTRE_MAX) {
            return Err(format!(
                "le centre de symétrie est hors du monde ({} blocs)",
                c / 2
            ));
        }
        let mut generateurs = Vec::new();
        match ordre {
            1 => {}
            2 => generateurs.push(Image::DEMI),
            4 => generateurs.push(Image::QUART),
            _ => {
                return Err(format!(
                    "une rotation d'ordre {ordre} : la grille n'en connaît que trois — \
                     aucune (1), le demi-tour (2) et le quart de tour (4)"
                ))
            }
        }
        if miroir_x {
            generateurs.push(Image::MIROIR_X);
        }
        if miroir_z {
            generateurs.push(Image::MIROIR_Z);
        }
        let mut images = vec![Image::IDENTITE];
        let mut i = 0;
        while i < images.len() {
            for g in &generateurs {
                let n = g.apres(images[i]);
                if !images.contains(&n) {
                    images.push(n);
                }
            }
            i += 1;
        }
        images.sort();
        if images.iter().any(|im| im.echange()) && (centre[0] - centre[2]).rem_euclid(2) != 0 {
            return Err(
                "un quart de tour échange l'est et le sud : son centre doit tomber, vu \
                        d'en haut, au milieu d'un bloc ou sur un coin — pas au milieu d'une \
                        arête"
                    .into(),
            );
        }
        Ok(Symetrie { centre, images })
    }

    /// Le centre, en demi-blocs.
    pub fn centre(&self) -> [i64; 3] {
        self.centre
    }

    /// Les images, l'original en tête.
    pub fn images(&self) -> &[Image] {
        &self.images
    }

    /// Combien d'exemplaires d'un geste : l'original compris.
    pub fn nombre(&self) -> usize {
        self.images.len()
    }

    /// Vraie si elle ne répète rien.
    pub fn est_triviale(&self) -> bool {
        self.images.len() == 1
    }

    /// **L'image d'une case.** En demi-blocs, le milieu de la case `x` est
    /// `2x + 1` ; son image tombe sur un milieu — la parité est vérifiée à la
    /// construction —, donc la division est exacte.
    pub fn case(&self, im: Image, p: BlockPos) -> BlockPos {
        let (cx, cz) = (self.centre[0], self.centre[2]);
        let (dx, dz) = (2 * p.x as i64 + 1 - cx, 2 * p.z as i64 + 1 - cz);
        let (nx, nz) = im.ecart(dx, dz);
        let (bx, bz) = (cx + nx, cz + nz);
        debug_assert!(bx.rem_euclid(2) == 1 && bz.rem_euclid(2) == 1);
        BlockPos::new(((bx - 1) / 2) as i32, p.y, ((bz - 1) / 2) as i32)
    }

    /// L'image d'une boîte : celle de deux coins opposés. Une image envoie
    /// les axes sur les axes, donc une boîte sur une boîte.
    pub fn boite(&self, im: Image, b: &BBox) -> BBox {
        BBox::new(self.case(im, b.min), self.case(im, b.max))
    }

    /// **L'image d'un COIN** — un point de la grille, là où les arêtes d'un
    /// contour se rejoignent. Un coin a des coordonnées entières, et son
    /// image aussi : en demi-blocs il est PAIR, et la parité du centre,
    /// vérifiée à la construction, garde la parité. C'est ce qui dessine le
    /// contour réfléchi d'un geste sans repasser par ses cases.
    pub fn coin(&self, im: Image, p: [i64; 3]) -> [i64; 3] {
        let (cx, cz) = (self.centre[0], self.centre[2]);
        let (nx, nz) = im.ecart(2 * p[0] - cx, 2 * p[2] - cz);
        let (bx, bz) = (cx + nx, cz + nz);
        debug_assert!(bx.rem_euclid(2) == 0 && bz.rem_euclid(2) == 0);
        [bx.div_euclid(2), p[1], bz.div_euclid(2)]
    }

    /// L'image d'un ensemble de cases, case par case.
    pub fn ensemble(&self, im: Image, e: &Ensemble) -> Ensemble {
        if im == Image::IDENTITE {
            return e.clone();
        }
        let mut out = Ensemble::new();
        for p in e.cases() {
            out.inserer(self.case(im, p));
        }
        out
    }

    /// L'image d'une FORME. Une boîte reste une boîte, un ensemble se
    /// transporte case par case ; une FORMULE (sphère, cylindre…) n'est pas ce
    /// qu'un geste d'outil envoie, et se refuse plutôt que de se transporter à
    /// peu près.
    pub fn forme(&self, im: Image, f: &Forme) -> Option<Forme> {
        match f {
            Forme::Boite => Some(Forme::Boite),
            Forme::Cases(e) => Some(Forme::cases(self.ensemble(im, e))),
            Forme::Huitiemes(h) => {
                Some(Forme::Huitiemes(std::sync::Arc::new(self.huitiemes(im, h))))
            }
            _ => None,
        }
    }

    /// **L'image d'une forme au huitième près** : chaque case va où va la
    /// case, et ses huitièmes tournent avec elle — la partie LINÉAIRE de
    /// l'image, lue sur les deux pas unitaires, envoie le huitième du côté
    /// `(±½, ±½)` du centre sur celui de son image. La hauteur ne change pas :
    /// la symétrie n'a pas de miroir haut-bas.
    pub fn huitiemes(
        &self,
        im: Image,
        h: &crate::huitiemes::Huitiemes,
    ) -> crate::huitiemes::Huitiemes {
        use crate::huitiemes::{bit, Huitiemes};
        if im == Image::IDENTITE {
            return h.clone();
        }
        let (ax, az) = im.ecart(1, 0);
        let (bx, bz) = im.ecart(0, 1);
        let permuter = |m: u8| -> u8 {
            let mut r = 0u8;
            for y in 0..2u8 {
                for z in 0..2u8 {
                    for x in 0..2u8 {
                        if m & bit(x, y, z) == 0 {
                            continue;
                        }
                        let (sx, sz) = (2 * x as i64 - 1, 2 * z as i64 - 1);
                        let (nx, nz) = (ax * sx + bx * sz, az * sx + bz * sz);
                        r |= bit(((nx + 1) / 2) as u8, y, ((nz + 1) / 2) as u8);
                    }
                }
            }
            r
        };
        let mut out = Huitiemes::new();
        for p in h.cases().cases() {
            out.poser(self.case(im, p), permuter(h.masque(p)));
        }
        out
    }

    /// L'image d'un ÉTAT par la règle du pack, dans l'ordre de ses
    /// transformations. Un bloc sans propriétés n'a rien à réécrire ; `None`
    /// si la règle manque une étape.
    pub fn etat(im: Image, cle: &str, regle: Regle) -> Option<String> {
        if !cle.contains('|') {
            return Some(cle.to_string());
        }
        let mut c = cle.to_string();
        for t in im.transfos() {
            c = regle(&c, t)?;
        }
        Some(c)
    }

    /// **L'image des PARAMÈTRES d'une opération** : ses blocs par la règle,
    /// ses POINTS comme des cases, ses décalages et ses directions par la
    /// seule partie linéaire — un décalage n'a pas de centre —, une
    /// transformation par sa conjuguée. Le reste (une échelle, un genre, une
    /// graine) ne dépend pas de l'orientation.
    ///
    /// `p` est NORMALISÉ : les clés de blocs y sont celles que la règle
    /// connaît. Ce qui ne se réécrit pas reste tel quel et s'ajoute à
    /// `manques`.
    pub fn params(
        &self,
        im: Image,
        d: &Descripteur,
        p: &Params,
        regle: Option<Regle>,
        manques: &mut Manques,
    ) -> Params {
        if im == Image::IDENTITE {
            return p.clone();
        }
        let mut etat = |cle: &String| -> String {
            if !cle.contains('|') {
                return cle.clone();
            }
            let Some(r) = regle else {
                manques.sans_regle = true;
                return cle.clone();
            };
            Symetrie::etat(im, cle, r).unwrap_or_else(|| {
                if !manques.intacts.contains(cle) {
                    manques.intacts.push(cle.clone());
                }
                cle.clone()
            })
        };
        let mut out = Params::new();
        for (nom, v) in p.iter() {
            let saisie = d.param(nom).map(|decl| decl.saisie);
            let image = match (saisie, v) {
                (Some(Saisie::Bloc), Valeur::Texte(c)) => Valeur::Texte(etat(c)),
                (Some(Saisie::Melange | Saisie::Bandes), Valeur::Melange(m)) => {
                    Valeur::Melange(m.iter().map(|(w, c)| (*w, etat(c))).collect())
                }
                (Some(Saisie::Point), Valeur::Vecteur(v)) => {
                    let q = self.case(im, BlockPos::new(v[0], v[1], v[2]));
                    Valeur::Vecteur([q.x, q.y, q.z])
                }
                (Some(Saisie::Vecteur), Valeur::Vecteur(v)) => {
                    let (x, z) = im.ecart(v[0] as i64, v[2] as i64);
                    Valeur::Vecteur([x as i32, v[1], z as i32])
                }
                (Some(Saisie::Direction), Valeur::Direction(dir)) => {
                    Valeur::Direction(direction(im, *dir))
                }
                (Some(Saisie::Transformation), Valeur::Transformation(t)) => {
                    Valeur::Transformation(t.map(|t| im.conjuguer(t)))
                }
                // Les points d'un tracé sont des COLONNES : des cases, à la
                // hauteur près ; la direction d'un arc, un vecteur.
                (Some(Saisie::Directrice), Valeur::Directrice(t)) => Valeur::Directrice(t.image(
                    |[x, z]| {
                        let q = self.case(im, BlockPos::new(x, 0, z));
                        [q.x, q.z]
                    },
                    |dx, dz| im.ecart(dx, dz),
                )),
                _ => v.clone(),
            };
            out.poser(nom, image);
        }
        out
    }

    /// **Ce que la symétrie fait d'un geste** : une passe par jeu de
    /// paramètres distinct, sur l'union des images qui le partagent, dans
    /// l'ordre des images — l'original d'abord. Là où deux passes se
    /// recouvrent (sur un plan de symétrie), la dernière écrit en dernier.
    pub fn passes(
        &self,
        d: &Descripteur,
        params: &Params,
        sel: &BBox,
        forme: &Forme,
        regle: Option<Regle>,
    ) -> Result<Decoupe, String> {
        let base = catalogue::normaliser(d, params).map_err(|e| e.to_string())?;
        let mut manques = Manques::default();
        let mut passes: Vec<Passe> = Vec::new();
        for &im in &self.images {
            let p = self.params(im, d, &base, regle, &mut manques);
            let f = self.forme(im, forme).ok_or_else(|| {
                "la symétrie ne répète que des gestes d'outil — des cases ou une boîte, \
                 pas une formule"
                    .to_string()
            })?;
            let s = self.boite(im, sel);
            match passes.iter_mut().find(|x| x.params == p) {
                Some(x) => {
                    x.forme = unir(&x.forme, &x.sel, &f, &s)?;
                    x.sel = BBox::new(
                        BlockPos::new(
                            x.sel.min.x.min(s.min.x),
                            x.sel.min.y.min(s.min.y),
                            x.sel.min.z.min(s.min.z),
                        ),
                        BlockPos::new(
                            x.sel.max.x.max(s.max.x),
                            x.sel.max.y.max(s.max.y),
                            x.sel.max.z.max(s.max.z),
                        ),
                    );
                    x.images.push(im);
                }
                None => passes.push(Passe {
                    params: p,
                    sel: s,
                    forme: f,
                    images: vec![im],
                }),
            }
        }
        Ok(Decoupe { passes, manques })
    }
}

/// L'image d'une direction : la verticale ne bouge pas, une horizontale
/// suit la partie linéaire de l'image.
fn direction(im: Image, d: Direction) -> Direction {
    if d.axe() == 1 {
        return d;
    }
    let p = d.pas();
    let (x, z) = im.ecart(p[0] as i64, p[2] as i64);
    if x != 0 {
        Direction::depuis(0, x > 0)
    } else {
        Direction::depuis(2, z > 0)
    }
}

/// **L'union de deux formes**, chacune dans sa boîte. Deux ensembles
/// s'unissent ; une boîte devient l'ensemble de ses cases — borné : une
/// boîte de geste d'outil pèse quelques octets, et au-delà de
/// [`OCTETS_UNION_MAX`] c'est qu'on n'a pas affaire à un geste.
fn unir(a: &Forme, sa: &BBox, b: &Forme, sb: &BBox) -> Result<Forme, String> {
    if let (Forme::Boite, Forme::Boite) = (a, b) {
        if sa == sb {
            return Ok(Forme::Boite);
        }
    }
    // Deux formes au huitième près s'unissent au huitième près : une case
    // que les deux images touchent prend les huitièmes des deux.
    if let (Forme::Huitiemes(x), Forme::Huitiemes(y)) = (a, b) {
        let mut u = (**x).clone();
        u.unir(y);
        return Ok(Forme::Huitiemes(std::sync::Arc::new(u)));
    }
    let cases = |f: &Forme, s: &BBox| -> Result<Ensemble, String> {
        match f {
            Forme::Cases(e) => Ok((**e).clone()),
            Forme::Huitiemes(h) => Ok(h.cases().clone()),
            Forme::Boite => {
                if Ensemble::octets_d_une_boite(s) > OCTETS_UNION_MAX {
                    return Err(
                        "la symétrie unit des gestes d'outil, pas des sélections entières".into(),
                    );
                }
                Ok(Ensemble::depuis_boite(s))
            }
            _ => Err("la symétrie n'unit que des cases ou des boîtes".into()),
        }
    };
    let mut u = cases(a, sa)?;
    u.unir(&cases(b, sb)?);
    Ok(Forme::cases(u))
}

/// Ce que la règle n'a pas su réécrire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manques {
    /// Les clés d'état laissées TELLES QUELLES, une fois chacune.
    pub intacts: Vec<String>,
    /// Vrai si une orientation aurait dû suivre et qu'aucune règle n'était
    /// là : sans pack, TOUS les états sont intacts, et les nommer un par un
    /// noierait la seule information utile.
    pub sans_regle: bool,
}

/// Une PASSE : des paramètres, et les cases qu'ils écrivent — l'union des
/// images qui les partagent.
#[derive(Clone, Debug)]
pub struct Passe {
    pub params: Params,
    pub sel: BBox,
    pub forme: Forme,
    pub images: Vec<Image>,
}

/// Les passes d'un geste symétrique, et ce qui n'a pas suivi.
#[derive(Clone, Debug)]
pub struct Decoupe {
    pub passes: Vec<Passe>,
    pub manques: Manques,
}

/// **Exécute des passes en UN rapport** — à journaliser une fois : un Ctrl+Z
/// défait le geste ET ses images. Une passe qui échoue après la première
/// DÉFAIT celles d'avant (`echouer`) : ce qu'elles ont écrit resterait hors
/// de tout journal.
pub fn executer_passes<S: RegionSource, O: RegionStore>(
    passes: &[(Travail, BBox, Forme)],
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    interner: &mut Interner,
    base: &Options,
) -> Result<CompteRendu, Erreur> {
    let mut total = CompteRendu::default();
    for (travail, sel, forme) in passes {
        let opts = Options {
            compter: base.compter,
            seed: base.seed,
            avec_air: base.avec_air,
            forme: forme.clone(),
            regle: base.regle,
            noms: base.noms,
        };
        match executer(travail, staging, dim, folder, sel, interner, &opts) {
            Ok(cr) => total.absorber(cr),
            Err(e) => return Err(echouer(staging, &total.rapport, e)),
        }
    }
    Ok(total)
}
