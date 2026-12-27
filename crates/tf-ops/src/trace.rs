//! Les TRACÉS : ce qu'un geste dessine, rendu en cases.
//!
//! Le pinceau d'Axiom, le mur posé sur une polyligne et la dalle tracée sur un
//! polygone de Revit et de SketchUp, et le PRISME — une face tracée sur
//! n'importe quel plan, poussée le long de sa normale : le pousser-tirer de
//! SketchUp. Des générateurs PURS : des points en
//! entrée, un [`Ensemble`] en sortie, et rien ne lit le monde. C'est ce qui
//! les rend testables sans save, et rejouables depuis leurs seuls paramètres —
//! la condition d'un composant (`CLAUDE.md`, « Où va ce projet »).
//!
//! Ce qu'ils produisent part au moteur comme n'importe quelle forme
//! (`Forme::Cases`) : un mur n'est pas une opération de plus, c'est un
//! remplissage dans une forme. Une opération de plus aurait été un
//! remplissage de plus à tenir juste.
//!
//! ## Tout se remplit par RANGÉES
//!
//! Une sphère de pinceau de rayon 8 fait 2 553 cases mais 225 rangées : on
//! insère les rangées (`Ensemble::inserer_rangee`), seize bits d'un coup. Un
//! mur et une dalle vont plus loin et ne passent JAMAIS par la case : leur
//! emprise au sol est une liste de rangées dès le départ. Une dalle de mille
//! blocs de côté, c'est un million de cases mais mille rangées.
//!
//! ## Le coût se dit AVANT de construire
//!
//! Un tracé est d'abord un [`Trace`] — des rangées au sol et une hauteur —
//! qui sait combien d'octets coûtera son ensemble, EXACTEMENT, sans le
//! construire. Une dalle tracée de bout en bout d'un monde se refuse donc
//! avant d'avoir réservé quoi que ce soit, et c'est la même règle qu'au
//! chargement d'un `.mca` : on vérifie la place avant de réserver.

use tf_world::coords::{BBox, BlockPos};

use crate::ensemble::{Ensemble, OCTETS_PAR_SECTION, PLAFOND_OCTETS};

/// Pourquoi un tracé se refuse — AVANT la première réservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    /// L'axe du tracé est plus long que ce qu'on accepte de parcourir, en
    /// cases. Une faute de frappe dans une saisie chiffrée (`100000000` au
    /// lieu de `100`) ne doit ni figer la fenêtre ni l'abattre.
    TropLong { longueur: u64, plafond: u64 },
    /// L'ensemble construit passerait le plafond de mémoire.
    TropGros { octets: u64, plafond: u64 },
    /// Un TOIT dont la boîte passerait le plafond de colonnes : sa grille de
    /// rangs se réserve avant tout le reste (`toit.rs`).
    TropLarge { colonnes: u64, plafond: u64 },
    /// Une FIGURE — cercle, ellipse, polygone — plus large que ce qu'un
    /// élément typé sait garder de sommets (`figure.rs`).
    FigureTropGrande { largeur: u64, plafond: u64 },
}

impl std::fmt::Display for Refus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Refus::TropLong { longueur, plafond } => write!(
                f,
                "tracé trop long : {longueur} blocs de contour pour un plafond \
                 de {plafond} — vérifier les points saisis"
            ),
            Refus::TropGros { octets, plafond } => write!(
                f,
                "tracé trop grand : {:.0} Mo pour un plafond de {:.0} — une \
                 forme quelconque coûte un bit par case, rangé par sections. \
                 Pour un rectangle, une sélection en boîte ne coûte rien",
                octets as f64 / 1e6,
                plafond as f64 / 1e6
            ),
            Refus::TropLarge { colonnes, plafond } => write!(
                f,
                "toit trop large : {colonnes} colonnes dans sa boîte pour un plafond \
                 de {plafond} — un toit couvre un bâtiment ; pour un sol, une dalle"
            ),
            Refus::FigureTropGrande { largeur, plafond } => write!(
                f,
                "figure trop grande : {largeur} blocs de large pour un plafond de \
                 {plafond} — une arène de mille blocs, c'est déjà la plus grande"
            ),
        }
    }
}

impl std::error::Error for Refus {}

/// Le plus long contour qu'on accepte de parcourir, en cases d'axe : plus
/// d'un million. Une muraille de ville en fait quelques milliers.
pub const LONGUEUR_MAX: u64 = 1 << 20;

/// L'épaisseur au-delà de laquelle on serre. Un mur de soixante-quatre blocs
/// d'épaisseur n'est plus un mur, c'est un remplissage.
pub const EPAISSEUR_MAX: u32 = 64;

/// La pointe d'un pinceau — les trois d'Axiom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pointe {
    #[default]
    Sphere,
    Cube,
    Octaedre,
}

impl Pointe {
    pub const TOUTES: [Pointe; 3] = [Pointe::Sphere, Pointe::Cube, Pointe::Octaedre];

    pub const fn nom(self) -> &'static str {
        match self {
            Pointe::Sphere => "sphère",
            Pointe::Cube => "cube",
            Pointe::Octaedre => "octaèdre",
        }
    }

    /// La demi-largeur de la rangée `(dy, dz)` autour du centre, ou `None`
    /// si la rangée est hors de la pointe.
    ///
    /// Rayon EFFECTIF, comme les formes : `r + ½`, donc un pinceau de rayon 2
    /// fait cinq blocs de large. En entiers exacts — `dx² + dy² + dz² ≤
    /// (r + ½)²` vaut `≤ r² + r` puisque le membre de gauche est entier.
    fn demi_largeur(self, r: i64, dy: i64, dz: i64) -> Option<i64> {
        match self {
            Pointe::Cube => Some(r),
            Pointe::Octaedre => {
                let w = r - dy.abs() - dz.abs();
                (w >= 0).then_some(w)
            }
            Pointe::Sphere => {
                let reste = r * r + r - dy * dy - dz * dz;
                (reste >= 0).then(|| reste.isqrt())
            }
        }
    }

    /// La case `(dx, dy, dz)` est-elle dans la pointe ? La même règle que
    /// [`Self::demi_largeur`], dite case par case — c'est ce que les tests
    /// croisent.
    pub fn contient(self, r: u32, dx: i64, dy: i64, dz: i64) -> bool {
        let r = r.min(RAYON_MAX) as i64;
        if dy.abs() > r || dz.abs() > r {
            return false;
        }
        self.demi_largeur(r, dy, dz).is_some_and(|w| dx.abs() <= w)
    }
}

/// Au-delà de cet écart entre deux positions successives, on ne RELIE pas.
///
/// La souris n'envoie que quelques positions par seconde : sans liaison, un
/// trait rapide sort en taches séparées — c'est le piège « un pinceau qui
/// n'interpole pas est un tampon » d'`ExeWorldEdit`. Mais relier un saut
/// démesuré (le curseur passé du sol au ciel, d'un bord de l'écran à l'autre)
/// tracerait une barre à travers tout le build. Mesuré en blocs, sur l'axe le
/// plus long.
pub const SAUT_MAX: i32 = 48;

/// Rayon d'un pinceau au-delà duquel on serre : un rayon de 64 fait déjà un
/// million de cases par empreinte.
pub const RAYON_MAX: u32 = 64;

/// **Un trait de pinceau en cours** : les positions arrivent une à une, au
/// rythme de la souris, et l'ensemble grandit avec elles.
///
/// Incrémental parce que la coque montre le trait PENDANT qu'on le tire :
/// recalculer le trait entier à chaque image coûterait en O(trait) ce qui
/// coûte ici en O(dernier segment). Et [`pinceau`] n'est que ce même trait
/// rejoué d'un coup, donc les deux chemins ne peuvent pas diverger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trait {
    rayon: u32,
    pointe: Pointe,
    dernier: Option<BlockPos>,
    cases: Ensemble,
    plafond: usize,
    plein: bool,
}

impl Trait {
    pub fn new(rayon: u32, pointe: Pointe) -> Trait {
        Trait::avec_plafond(rayon, pointe, PLAFOND_OCTETS)
    }

    /// Un trait qui s'arrête plus tôt que le plafond commun — un hôte qui
    /// veut garder de la marge, ou un test qui veut voir l'arrêt sans
    /// remplir soixante-quatre mégaoctets.
    pub fn avec_plafond(rayon: u32, pointe: Pointe, plafond_octets: usize) -> Trait {
        Trait {
            rayon: rayon.min(RAYON_MAX),
            pointe,
            dernier: None,
            cases: Ensemble::new(),
            plafond: plafond_octets.min(PLAFOND_OCTETS),
            plein: false,
        }
    }

    /// Ajoute une position : son empreinte, et celles de la ligne qui la
    /// relie à la précédente si l'écart le permet. Rend le nombre de cases
    /// NEUVES.
    pub fn ajouter(&mut self, p: BlockPos) -> u64 {
        let avant = self.cases.len();
        match self.dernier {
            Some(a) if a == p => {}
            Some(a) if ecart(a, p) <= SAUT_MAX as i64 => {
                // La première case de la ligne est `a`, déjà posée.
                for c in ligne3(a, p).into_iter().skip(1) {
                    if !self.empreinte(c) {
                        break;
                    }
                }
            }
            _ => {
                self.empreinte(p);
            }
        }
        self.dernier = Some(p);
        self.cases.len() - avant
    }

    /// Pose une empreinte, sauf si elle risque de passer le plafond. Rend
    /// `false` quand le trait est plein.
    fn empreinte(&mut self, c: BlockPos) -> bool {
        if self.plein {
            return false;
        }
        // Une empreinte de côté `2r + 1` touche au plus `⌈(2r+1)/16⌉ + 1`
        // sections par axe. On refuse AVANT d'insérer : vérifier après,
        // c'est avoir déjà réservé.
        let cote = (2 * self.rayon as usize + 1).div_ceil(16) + 1;
        if self.cases.octets() + cote * cote * cote * OCTETS_PAR_SECTION > self.plafond {
            self.plein = true;
            return false;
        }
        let r = self.rayon as i64;
        for dy in -r..=r {
            for dz in -r..=r {
                let Some(w) = self.pointe.demi_largeur(r, dy, dz) else {
                    continue;
                };
                let (y, z) = (c.y as i64 + dy, c.z as i64 + dz);
                let (x0, x1) = (c.x as i64 - w, c.x as i64 + w);
                if let (Ok(y), Ok(z)) = (i32::try_from(y), i32::try_from(z)) {
                    self.cases.inserer_rangee(y, z, serrer(x0), serrer(x1));
                }
            }
        }
        true
    }

    pub fn cases(&self) -> &Ensemble {
        &self.cases
    }

    /// Le plafond a arrêté le trait : des positions n'ont rien ajouté.
    pub fn plein(&self) -> bool {
        self.plein
    }

    pub fn fin(self) -> Ensemble {
        self.cases
    }
}

/// **Le trait d'un pinceau**, d'un coup : l'union des empreintes de la
/// pointe, posées à chaque case de la ligne qui relie deux positions
/// successives.
///
/// Une empreinte par CASE de la ligne, et pas une par position reçue : le
/// résultat ne dépend que des positions, jamais de la vitesse de la souris.
pub fn pinceau(points: &[BlockPos], rayon: u32, pointe: Pointe) -> Ensemble {
    let mut t = Trait::new(rayon, pointe);
    for &p in points {
        t.ajouter(p);
    }
    t.fin()
}

fn serrer(v: i64) -> i32 {
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// L'écart de Tchebychev : la plus longue des trois distances par axe.
fn ecart(a: BlockPos, b: BlockPos) -> i64 {
    let d = |u: i32, v: i32| (u as i64 - v as i64).abs();
    d(a.x, b.x).max(d(a.y, b.y)).max(d(a.z, b.z))
}

/// Les cases d'une ligne 3D de `a` à `b`, extrémités comprises — Bresenham :
/// une case par pas sur l'axe le plus long, les deux autres suivent.
///
/// Pour des segments COURTS : elle rend toutes les cases, une allocation par
/// case. Le pinceau ne l'appelle qu'en deçà de [`SAUT_MAX`].
pub fn ligne3(a: BlockPos, b: BlockPos) -> Vec<BlockPos> {
    let (a3, b3) = (
        [a.x as i64, a.y as i64, a.z as i64],
        [b.x as i64, b.y as i64, b.z as i64],
    );
    let d = [b3[0] - a3[0], b3[1] - a3[1], b3[2] - a3[2]];
    let n = d.iter().map(|v| v.abs()).max().unwrap_or(0);
    if n == 0 {
        return vec![a];
    }
    (0..=n)
        .map(|t| {
            // Arrondi au plus proche, en entiers : `(2 d t + n) / 2n`, en
            // division plancher pour que les axes négatifs arrondissent comme
            // les positifs. En `i128` : `2 d t` dépasse `i64` d'un bout à
            // l'autre de l'espace des cases.
            let c = |k: usize| {
                let pas = (2 * d[k] as i128 * t as i128 + n as i128).div_euclid(2 * n as i128);
                (a3[k] as i128 + pas) as i32
            };
            BlockPos::new(c(0), c(1), c(2))
        })
        .collect()
}

/// Les cases d'un segment au SOL, `a` → `b` en `(x, z)`, extrémités comprises,
/// reliées par leurs FACES : chaque pas avance en x ou en z, jamais les deux.
///
/// Une ligne de Bresenham ordinaire passe en diagonale par les coins ; un mur
/// d'un bloc tracé ainsi en biais est ajouré — on voit à travers, l'eau et les
/// bêtes passent. Relié par les faces, il est étanche à toute épaisseur.
///
/// Chaque pas prend l'axe dont la prochaine frontière de case est la plus
/// proche le long du segment — la traversée exacte d'une grille par un
/// segment, en entiers. À égalité (le segment passe pile par un coin), x
/// d'abord, toujours : un tracé ne doit pas dépendre d'un arrondi.
pub fn ligne_sol(a: [i32; 2], b: [i32; 2]) -> Vec<[i32; 2]> {
    let (dx, dz) = (
        (b[0] as i64 - a[0] as i64).abs(),
        (b[1] as i64 - a[1] as i64).abs(),
    );
    let (sx, sz) = ((b[0] - a[0]).signum(), (b[1] - a[1]).signum());
    let mut sortie = Vec::with_capacity((dx + dz + 1).min(1 << 16) as usize);
    let (mut x, mut z) = (a[0], a[1]);
    sortie.push([x, z]);
    let (mut ix, mut iz) = (0i64, 0i64);
    while ix < dx || iz < dz {
        // La prochaine frontière en x est à (½ + ix) / dx du segment, en z à
        // (½ + iz) / dz : on compare les produits en croix — en `i128`, ils
        // dépassent `i64` sur un segment qui traverse le monde.
        let choix = (1 + 2 * ix as i128) * dz as i128 - (1 + 2 * iz as i128) * dx as i128;
        if choix <= 0 && ix < dx {
            ix += 1;
            x += sx;
        } else {
            iz += 1;
            z += sz;
        }
        sortie.push([x, z]);
    }
    sortie
}

/// Une rangée au sol : `(z, x0, x1)`, bornes incluses.
pub type Rangee = (i32, i32, i32);

/// Trie et fusionne des rangées : disjointes, et deux rangées d'une même `z`
/// jamais contiguës. C'est la forme canonique — deux tracés aux mêmes cases
/// ont les mêmes rangées.
fn fusionner(mut v: Vec<Rangee>) -> Vec<Rangee> {
    v.sort_unstable();
    let mut sortie: Vec<Rangee> = Vec::with_capacity(v.len());
    for (z, x0, x1) in v {
        match sortie.last_mut() {
            Some((zz, _, b)) if *zz == z && x0 as i64 <= *b as i64 + 1 => *b = (*b).max(x1),
            _ => sortie.push((z, x0, x1)),
        }
    }
    sortie
}

/// **Un tracé préparé** : des rangées au sol, extrudées sur une hauteur. Il
/// dit ce qu'il coûtera avant de rien construire.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trace {
    rangees: Vec<Rangee>,
    y0: i32,
    y1: i32,
}

impl Trace {
    /// Le tracé, ou son refus s'il passerait le plafond de mémoire.
    fn finir(rangees: Vec<Rangee>, y0: i32, y1: i32) -> Result<Trace, Refus> {
        if y1 < y0 || rangees.is_empty() {
            return Ok(Trace::default());
        }
        let t = Trace {
            rangees: fusionner(rangees),
            y0,
            y1,
        };
        let octets = t.octets();
        if octets > PLAFOND_OCTETS as u64 {
            return Err(Refus::TropGros {
                octets,
                plafond: PLAFOND_OCTETS as u64,
            });
        }
        Ok(t)
    }

    /// Les rangées au sol, canoniques.
    pub fn rangees(&self) -> &[Rangee] {
        &self.rangees
    }

    /// Première et dernière case en hauteur.
    pub fn hauteur(&self) -> (i32, i32) {
        (self.y0, self.y1)
    }

    pub fn est_vide(&self) -> bool {
        self.rangees.is_empty()
    }

    /// Le nombre exact de cases.
    pub fn cases(&self) -> u64 {
        if self.est_vide() {
            return 0;
        }
        let sol: u64 = self
            .rangees
            .iter()
            .map(|&(_, a, b)| (b as i64 - a as i64 + 1) as u64)
            .sum();
        sol * (self.y1 as i64 - self.y0 as i64 + 1) as u64
    }

    /// Ce que l'ensemble construit coûtera — EXACTEMENT ce que rendra son
    /// `octets()`, et sans le construire.
    ///
    /// Une section est rangée dès qu'une rangée touche sa COLONNE et que la
    /// hauteur touche son étage : on compte les colonnes, par fusion
    /// d'intervalles de sections, puis on multiplie par les étages. Jamais
    /// une colonne par colonne — une dalle de bout en bout d'un monde en
    /// aurait des milliards.
    pub fn octets(&self) -> u64 {
        if self.est_vide() {
            return 0;
        }
        let mut colonnes: u64 = 0;
        let mut i = 0;
        while i < self.rangees.len() {
            let sz = self.rangees[i].0 >> 4;
            let mut intervalles: Vec<(i32, i32)> = Vec::new();
            while i < self.rangees.len() && self.rangees[i].0 >> 4 == sz {
                let (_, a, b) = self.rangees[i];
                intervalles.push((a >> 4, b >> 4));
                i += 1;
            }
            intervalles.sort_unstable();
            let mut courant: Option<(i32, i32)> = None;
            for (a, b) in intervalles {
                courant = match courant {
                    Some((c0, c1)) if a <= c1 => Some((c0, c1.max(b))),
                    Some((c0, c1)) => {
                        colonnes += (c1 as i64 - c0 as i64 + 1) as u64;
                        Some((a, b))
                    }
                    None => Some((a, b)),
                };
            }
            if let Some((c0, c1)) = courant {
                colonnes += (c1 as i64 - c0 as i64 + 1) as u64;
            }
        }
        let etages = ((self.y1 >> 4) as i64 - (self.y0 >> 4) as i64 + 1) as u64;
        colonnes
            .saturating_mul(etages)
            .saturating_mul(OCTETS_PAR_SECTION as u64)
    }

    /// **La case est-elle dans le tracé ?** Sans rien construire : les
    /// rangées sont canoniques — triées, disjointes, jamais contiguës sur une
    /// même `z` —, donc la seule candidate est la dernière qui commence avant
    /// la case, et une dichotomie la trouve.
    pub fn contient(&self, p: BlockPos) -> bool {
        if p.y < self.y0 || p.y > self.y1 {
            return false;
        }
        let i = self
            .rangees
            .partition_point(|&(z, x0, _)| (z, x0) <= (p.z, p.x));
        i > 0 && {
            let (z, _, x1) = self.rangees[i - 1];
            z == p.z && p.x <= x1
        }
    }

    /// La boîte englobante des cases, ou `None` si le tracé est vide.
    pub fn bornes(&self) -> Option<BBox> {
        let (z0, z1) = (self.rangees.first()?.0, self.rangees.last()?.0);
        let x0 = self.rangees.iter().map(|r| r.1).min()?;
        let x1 = self.rangees.iter().map(|r| r.2).max()?;
        Some(BBox::new(
            BlockPos::new(x0, self.y0, z0),
            BlockPos::new(x1, self.y1, z1),
        ))
    }

    /// L'ensemble. Un `Trace` n'existe que s'il tient sous le plafond — le
    /// refus a eu lieu à sa préparation —, donc construire ne peut pas
    /// échouer.
    ///
    /// Chaque rangée extrudée est une BOÎTE d'une case d'épaisseur en z :
    /// `inserer_boite` la pose section par section, toutes les hauteurs d'un
    /// coup, au lieu d'une rangée par étage.
    pub fn construire(&self) -> Ensemble {
        let mut e = Ensemble::new();
        for &(z, x0, x1) in &self.rangees {
            e.inserer_boite(&BBox::new(
                BlockPos::new(x0, self.y0, z),
                BlockPos::new(x1, self.y1, z),
            ));
        }
        e
    }
}

/// Les décalages d'une épaisseur, de part et d'autre de l'axe.
///
/// Une épaisseur PAIRE n'a pas de milieu : elle s'étale d'un bloc de plus du
/// côté des coordonnées positives. C'est un choix, et il est écrit ici une
/// fois — Revit le règle par la « ligne de justification » du mur.
pub fn etalement(epaisseur: u32) -> (i32, i32) {
    let e = epaisseur.clamp(1, EPAISSEUR_MAX) as i32;
    (-(e - 1) / 2, e / 2)
}

/// Les segments d'un tracé, bout à bout, et le retour au premier point si
/// `ferme`. Un point seul est un segment de longueur nulle.
///
/// C'est aussi la numérotation des PANS d'un mur : une ouverture désigne le
/// sien par son rang ici (`elements.rs`) — une seule règle, donc un seul
/// sens pour « le pan n° 2 ».
pub fn segments(points: &[[i32; 2]], ferme: bool) -> Vec<([i32; 2], [i32; 2])> {
    let mut v: Vec<([i32; 2], [i32; 2])> = points.windows(2).map(|p| (p[0], p[1])).collect();
    match points {
        [] => {}
        [seul] => v.push((*seul, *seul)),
        [premier, .., dernier] => {
            if ferme && points.len() > 2 {
                v.push((*dernier, *premier));
            }
        }
    }
    v
}

/// Le nombre de cases d'axe d'un tracé, calculé AVANT de les parcourir.
fn longueur(segments: &[([i32; 2], [i32; 2])]) -> u64 {
    segments.iter().fold(0u64, |l, &(a, b)| {
        let d =
            (a[0] as i64 - b[0] as i64).unsigned_abs() + (a[1] as i64 - b[1] as i64).unsigned_abs();
        l.saturating_add(d + 1)
    })
}

fn verifier_longueur(segments: &[([i32; 2], [i32; 2])]) -> Result<(), Refus> {
    let l = longueur(segments);
    if l > LONGUEUR_MAX {
        return Err(Refus::TropLong {
            longueur: l,
            plafond: LONGUEUR_MAX,
        });
    }
    Ok(())
}

/// L'emprise au sol d'un segment épaissi : chaque case de son axe devient un
/// carré d'`épaisseur` de côté, et l'emprise est leur union.
///
/// Le carré déborde aussi aux EXTRÉMITÉS, d'une demi-épaisseur : c'est ce
/// qui fait que deux murs qui se rejoignent en coin se recouvrent au lieu de
/// laisser une encoche.
///
/// **Une rangée par `z`, jamais une par carré.** L'axe est MONOTONE et relié
/// par les faces : les cases dont le `z` tombe dans une fenêtre ont des `x`
/// CONTIGUS, donc l'union de leurs carrés sur une rangée est un seul
/// intervalle. Un segment rend `dz + épaisseur` rangées au lieu de
/// `longueur × épaisseur` — un mur de soixante-quatre d'épaisseur ne fait pas
/// soixante-quatre fois plus de travail.
fn emprise_segment(a: [i32; 2], b: [i32; 2], epaisseur: u32, sortie: &mut Vec<Rangee>) {
    let (lo, hi) = etalement(epaisseur);
    let (zmin, zmax) = (a[1].min(b[1]) as i64, a[1].max(b[1]) as i64);
    // Les x de l'axe, par z : toujours un intervalle, jamais vide — le tracé
    // relié par les faces passe par chaque z entre ses extrémités.
    let mut bornes = vec![(i64::MAX, i64::MIN); (zmax - zmin + 1) as usize];
    for [x, z] in ligne_sol(a, b) {
        let c = &mut bornes[(z as i64 - zmin) as usize];
        c.0 = c.0.min(x as i64);
        c.1 = c.1.max(x as i64);
    }
    let (lo, hi) = (lo as i64, hi as i64);
    for z in (zmin + lo)..=(zmax + hi) {
        // La rangée `z` reçoit les carrés des cases d'axe en `[z − hi, z − lo]`.
        let (c0, c1) = ((z - hi).max(zmin), (z - lo).min(zmax));
        let (mut x0, mut x1) = (i64::MAX, i64::MIN);
        for c in c0..=c1 {
            let (u, v) = bornes[(c - zmin) as usize];
            x0 = x0.min(u);
            x1 = x1.max(v);
        }
        sortie.push((serrer(z), serrer(x0 + lo), serrer(x1 + hi)));
    }
}

/// **Un MUR posé sur une polyligne**, à la Revit : des points cliqués au sol,
/// une épaisseur, une hauteur.
///
/// `base` est la PREMIÈRE case du mur, celle qui repose sur le niveau : un
/// niveau à `y = 64` sépare la case 63 de la 64, et le mur commence en 64.
/// `ferme` relie le dernier point au premier — une pièce plutôt qu'un muret.
/// Un seul point donne un poteau.
pub fn mur(
    points: &[[i32; 2]],
    ferme: bool,
    base: i32,
    hauteur: u32,
    epaisseur: u32,
) -> Result<Trace, Refus> {
    if hauteur == 0 || points.is_empty() {
        return Ok(Trace::default());
    }
    let segs = segments(points, ferme);
    verifier_longueur(&segs)?;
    let mut rangees = Vec::new();
    for &(a, b) in &segs {
        emprise_segment(a, b, epaisseur, &mut rangees);
    }
    let haut = (base as i64 + hauteur as i64 - 1).min(i32::MAX as i64) as i32;
    Trace::finir(rangees, base, haut)
}

/// **Des POTEAUX** : sous chaque colonne, le carré d'`épaisseur` de côté que
/// le mur y aurait, extrudé sur la hauteur — le cadre d'un mur, à ses angles
/// et à ses entraxes.
///
/// Un seul tracé pour tous : leurs rangées fusionnent, et le coût se dit
/// avant de construire, comme pour un mur. Un poteau par appel à [`mur`]
/// aurait fait autant d'ensembles que de poteaux — un million sur une
/// muraille à entraxe d'un bloc.
pub fn poteaux(
    colonnes: &[[i32; 2]],
    base: i32,
    hauteur: u32,
    epaisseur: u32,
) -> Result<Trace, Refus> {
    if hauteur == 0 || colonnes.is_empty() {
        return Ok(Trace::default());
    }
    let n = colonnes.len() as u64;
    if n > LONGUEUR_MAX {
        return Err(Refus::TropLong {
            longueur: n,
            plafond: LONGUEUR_MAX,
        });
    }
    let mut rangees = Vec::new();
    for &c in colonnes {
        emprise_segment(c, c, epaisseur, &mut rangees);
    }
    let haut = (base as i64 + hauteur as i64 - 1).min(i32::MAX as i64) as i32;
    Trace::finir(rangees, base, haut)
}

/// **Les colonnes des poteaux d'un cadre** : chaque point du tracé — ses
/// angles et ses extrémités —, puis, si `entraxe` n'est pas nul, tous les
/// `entraxe` blocs le long de chaque segment, comptés depuis son début.
///
/// La distance se compte en TCHEBYCHEV — le plus grand des deux écarts —, et
/// sur la première case qui l'atteint : un segment en biais relié par les
/// faces passe deux fois par chaque distance, et compter ses cases aurait
/// serré ses poteaux deux fois plus que sur un segment droit.
///
/// Triées et sans doublon : un poteau d'entraxe qui tombe sur un angle n'en
/// fait pas deux.
pub fn colonnes_de_poteaux(points: &[[i32; 2]], ferme: bool, entraxe: u32) -> Vec<[i32; 2]> {
    let mut v: Vec<[i32; 2]> = points.to_vec();
    if entraxe > 0 {
        let pas = entraxe as i64;
        for (a, b) in segments(points, ferme) {
            let mut prochain = pas;
            for c in ligne_sol(a, b) {
                let d = (c[0] as i64 - a[0] as i64)
                    .abs()
                    .max((c[1] as i64 - a[1] as i64).abs());
                if d >= prochain {
                    v.push(c);
                    prochain = (d / pas + 1) * pas;
                }
            }
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

/// Les rangées des cases dont le CENTRE est dans le polygone — balayage,
/// règle pair-impair, arithmétique entière.
///
/// Les sommets sont des centres de cases et chaque rangée passe par des
/// centres : un sommet tombe donc PILE sur une rangée, le cas dégénéré de
/// tout balayage. La règle demi-ouverte (une arête compte si la rangée est
/// dans `[z_bas, z_haut)`) le tranche sans compter un sommet deux fois.
///
/// Par table d'arêtes ACTIVES : une rangée ne regarde que les arêtes qui la
/// traversent, donc le balayage coûte le contour, pas `hauteur × sommets` —
/// un polygone en dents de scie de mille sommets n'est pas mille fois plus
/// lent.
fn interieur(points: &[[i32; 2]]) -> Vec<Rangee> {
    struct Arete {
        bas: i64,
        haut: i64,
        xa: i128,
        dx: i128,
        dz: i128,
    }
    let n = points.len();
    let mut v = Vec::new();
    if n < 3 {
        return v;
    }
    // Les arêtes non horizontales, orientées vers les z croissants.
    let mut aretes: Vec<Arete> = (0..n)
        .filter_map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            if a[1] == b[1] {
                return None;
            }
            let (a, b) = if a[1] < b[1] { (a, b) } else { (b, a) };
            Some(Arete {
                bas: a[1] as i64,
                haut: b[1] as i64,
                xa: a[0] as i128,
                dx: b[0] as i128 - a[0] as i128,
                dz: b[1] as i128 - a[1] as i128,
            })
        })
        .collect();
    if aretes.is_empty() {
        return v;
    }
    aretes.sort_by_key(|a| a.bas);
    let zmax = aretes.iter().map(|a| a.haut).max().unwrap_or(0);
    let mut actives: Vec<usize> = Vec::new();
    let mut suivante = 0;
    let mut xs: Vec<(i128, i128)> = Vec::new();
    for z in aretes[0].bas..zmax {
        while suivante < aretes.len() && aretes[suivante].bas <= z {
            actives.push(suivante);
            suivante += 1;
        }
        // Règle demi-ouverte : l'arête vaut pour `bas <= z < haut`.
        actives.retain(|&k| aretes[k].haut > z);
        // Les abscisses de croisement, en fractions exactes `num / den`,
        // `den > 0` — rangées par produit en croix.
        xs.clear();
        for &k in &actives {
            let a = &aretes[k];
            // x = xa + (z − bas) · dx / dz
            xs.push((a.xa * a.dz + (z - a.bas) as i128 * a.dx, a.dz));
        }
        xs.sort_by(|p, q| (p.0 * q.1).cmp(&(q.0 * p.1)));
        for paire in xs.chunks_exact(2) {
            // Les cases dont l'abscisse entière est dans [x_entrée, x_sortie] :
            // plafond de l'entrée, plancher de la sortie.
            let (e, s) = (paire[0], paire[1]);
            let x0 = -((-e.0).div_euclid(e.1));
            let x1 = s.0.div_euclid(s.1);
            if x0 <= x1 {
                v.push((serrer(z), serrer128(x0), serrer128(x1)));
            }
        }
    }
    v
}

fn serrer128(v: i128) -> i32 {
    v.clamp(i32::MIN as i128, i32::MAX as i128) as i32
}

/// **Une DALLE tracée sur un polygone**, à la Revit : un sol, un plancher,
/// un toit plat.
///
/// `haut` est la case du DESSUS, et l'épaisseur descend : un niveau à
/// `y = 64` porte sa dalle en 63, et l'on marche dessus en 64 — là où le mur
/// du même niveau commence. Le contour est compris (le même tracé relié par
/// les faces que le mur), donc une dalle et un mur tracés sur les mêmes
/// points se rejoignent sans fente.
pub fn dalle(points: &[[i32; 2]], haut: i32, epaisseur: u32) -> Result<Trace, Refus> {
    if epaisseur == 0 || points.is_empty() {
        return Ok(Trace::default());
    }
    let bas = (haut as i64 - epaisseur as i64 + 1).max(i32::MIN as i64) as i32;
    Trace::finir(face(points)?, bas, haut)
}

/// **Les rangées d'une FACE** : l'intérieur d'un polygone fermé et son
/// contour, relié par les faces — ce qu'une dalle couvre et ce qu'un prisme
/// pousse. Une seule règle pour les deux : une dalle et un volume tracés sur
/// les mêmes points couvrent les mêmes cases.
fn face(points: &[[i32; 2]]) -> Result<Vec<Rangee>, Refus> {
    let segs = segments(points, true);
    // Le contour borne aussi le balayage : la hauteur d'un polygone ne
    // dépasse pas la moitié de son tour.
    verifier_longueur(&segs)?;
    let mut v = interieur(points);
    for &(a, b) in &segs {
        v.extend(ligne_sol(a, b).into_iter().map(|[x, z]| (z, x, x)));
    }
    Ok(v)
}

// ── le prisme : une face poussée le long de sa normale ─────────────────────

/// **Le repère d'un plan perpendiculaire à `axe`** (0 = X, 1 = Y, 2 = Z) :
/// `(u, v)` dans le plan, `w` le long de l'axe.
///
/// UNE règle, que la coque — qui pose les points d'une face sur un mur, un
/// sol ou un plafond — et le générateur lisent tous deux : deux copies se
/// tromperaient d'axe sur un plan vertical, et le volume partirait dans le
/// mur d'à côté. Sur l'axe Y c'est le repère du sol, `u = x` et `v = z` —
/// celui des murs et des dalles. Sur un plan vertical, `v` est la HAUTEUR :
/// c'est elle que la hauteur du monde rogne.
pub const fn dans_le_plan(axe: usize, p: BlockPos) -> ([i32; 2], i32) {
    match axe {
        0 => ([p.z, p.y], p.x),
        1 => ([p.x, p.z], p.y),
        _ => ([p.x, p.y], p.z),
    }
}

/// L'inverse de [`dans_le_plan`] : la case `(u, v)` du plan, à la couche `w`.
pub const fn du_plan(axe: usize, uv: [i32; 2], w: i32) -> BlockPos {
    match axe {
        0 => BlockPos::new(w, uv[1], uv[0]),
        1 => BlockPos::new(uv[0], w, uv[1]),
        _ => BlockPos::new(uv[0], uv[1], w),
    }
}

/// **Un PRISME** : une face tracée dans un plan perpendiculaire à un axe,
/// poussée le long de cet axe sur une suite de couches — le pousser-tirer de
/// SketchUp, sur n'importe quelle face d'un monde : un sol qu'on tire en
/// bâtiment, un mur où l'on enfonce une fenêtre.
///
/// C'est un [`Trace`] COUCHÉ : ses rangées vivent dans le repère du plan
/// ([`dans_le_plan`]) et l'axe le remet dans le monde. Son coût se dit donc
/// de la même façon, sans rien construire : la grille de seize du plan est
/// celle du monde, ses axes seulement renommés.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Prisme {
    /// Le tracé dans le repère du plan : son `x` est `u`, son `z` est `v`,
    /// sa hauteur est `w`.
    plan: Trace,
    axe: usize,
}

impl Prisme {
    pub fn est_vide(&self) -> bool {
        self.plan.est_vide()
    }

    /// Le nombre exact de cases.
    pub fn cases(&self) -> u64 {
        self.plan.cases()
    }

    /// Ce que l'ensemble construit coûtera — EXACTEMENT, sans le construire.
    pub fn octets(&self) -> u64 {
        self.plan.octets()
    }

    /// La case est-elle dans le prisme ? Sans rien construire.
    pub fn contient(&self, p: BlockPos) -> bool {
        let ([u, v], w) = dans_le_plan(self.axe, p);
        self.plan.contient(BlockPos::new(u, w, v))
    }

    /// La boîte englobante des cases, ou `None` si le prisme est vide.
    pub fn bornes(&self) -> Option<BBox> {
        let b = self.plan.bornes()?;
        Some(BBox::new(
            du_plan(self.axe, [b.min.x, b.min.z], b.min.y),
            du_plan(self.axe, [b.max.x, b.max.z], b.max.y),
        ))
    }

    /// Les rangées de la face, dans SON plan : `(v, u0, u1)`, canoniques —
    /// triées, ni chevauchantes ni contiguës dans une rangée. C'est d'elles
    /// qu'un contour se tire sans toucher aux cases.
    pub fn rangees(&self) -> &[Rangee] {
        self.plan.rangees()
    }

    /// L'ensemble : chaque rangée du plan, poussée sur toutes ses couches,
    /// est une BOÎTE — posée d'un coup, comme celles d'un tracé debout.
    pub fn construire(&self) -> Ensemble {
        let (w0, w1) = self.plan.hauteur();
        let mut e = Ensemble::new();
        for &(v, u0, u1) in self.plan.rangees() {
            e.inserer_boite(&BBox::new(
                du_plan(self.axe, [u0, v], w0),
                du_plan(self.axe, [u1, v], w1),
            ));
        }
        e
    }
}

/// **Le prisme d'une face** : le polygone fermé `points` — contour compris,
/// comme une dalle — dans le plan perpendiculaire à `axe`, poussé de la
/// couche `w0` à la couche `w1`, dans un ordre ou dans l'autre.
///
/// `hauteurs` borne ce qui est posé en Y — la hauteur du monde. On ROGNE au
/// lieu de refuser : un volume tiré d'un toit vers le ciel s'arrête au
/// plafond et garde sa forme là où il tient ; rogné à rien, il est vide.
/// Le refus, lui, se dit avant de construire, comme pour tout tracé.
pub fn prisme(
    points: &[[i32; 2]],
    axe: usize,
    w0: i32,
    w1: i32,
    hauteurs: (i32, i32),
) -> Result<Prisme, Refus> {
    let (mut w0, mut w1) = (w0.min(w1), w0.max(w1));
    let mut rangees = face(points)?;
    if axe == 1 {
        w0 = w0.max(hauteurs.0);
        w1 = w1.min(hauteurs.1);
    } else {
        // Sur un plan vertical, la hauteur est `v` : une rangée par hauteur.
        rangees.retain(|&(v, _, _)| v >= hauteurs.0 && v <= hauteurs.1);
    }
    Ok(Prisme {
        plan: Trace::finir(rangees, w0, w1)?,
        axe,
    })
}
