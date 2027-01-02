//! **Le chemin** — le [*Path*] d'Axiom : des NŒUDS posés au clic, une courbe
//! qui les relie, une épaisseur ; le tout écrit du bloc en main ou creusé, en
//! UNE opération.
//!
//! Pur et sans écran, en trois temps qui se testent chacun seul
//! (`tests/chemin.rs`) :
//!
//! 1. la courbe s'ÉCHANTILLONNE en une polyligne dense (`echantillonner`) —
//!    des segments droits, une Catmull-Rom qui passe par chaque nœud, une
//!    Bézier que les nœuds TIRENT, une chaînette pendue entre deux nœuds ou
//!    dressée en arche ;
//! 2. la polyligne devient des CASES (`cases`) : un trait d'un bloc, ou un
//!    tube de rayon donné — rond comme un tunnel, ou à plat comme une route ;
//! 3. le fil moteur range ces cases (`moteur::Trace::Chemin`), comme pour la
//!    forme et le texte : l'interface ne juge jamais une case.
//!
//! Un nœud est une CASE ; la courbe passe par son CENTRE.
//!
//! [*Path*]: https://axiomdocs.moulberry.com/tools/drawing/path.html

use tf_ops::ensemble::Ensemble;
use tf_world::coords::{BBox, BlockPos, Height};

/// Combien de nœuds un chemin porte au plus.
pub const NOEUDS_MAX: usize = 64;
/// Le rayon le plus large, en blocs : un tube de 33 de large.
pub const RAYON_MAX: u32 = 16;
/// Le mou le plus grand d'une chaînette, en % de la corde.
pub const MOU_MAX: u32 = 200;
/// La longueur la plus grande d'un chemin, en blocs — jugée sur la courbe
/// AVANT de l'échantillonner finement.
pub const LONGUEUR_MAX: f64 = 16_384.0;
/// Combien de blocs un chemin pose au plus — le plafond de la forme et du
/// texte.
pub const CASES_POSEES_MAX: u64 = 1 << 24;
/// L'écart le plus grand entre deux échantillons, en blocs. Moins d'un
/// bloc : deux échantillons qui se suivent tombent dans deux cases VOISINES,
/// donc un trait d'un bloc ne saute aucune case.
pub const PAS: f64 = 0.125;
/// Combien de points l'aperçu trace au plus : il se refait à chaque image.
pub const POINTS_APERCU_MAX: usize = 2048;
/// Une courbe qui demanderait plus d'échantillons dépasse de loin
/// [`LONGUEUR_MAX`] : c'est une garde, pas un réglage.
const ECHANTILLONS_MAX: usize = (LONGUEUR_MAX / PAS) as usize * 4;
/// Le chemin simplifié pour le tube s'écarte de la courbe de moins que ça,
/// en blocs — le dixième d'un demi-bloc, invisible sur la grille.
pub const TOLERANCE_TUBE: f64 = 0.05;

/// **Ce qui relie les nœuds.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Courbe {
    /// Des segments droits, de nœud en nœud : le *Bresenham* d'Axiom.
    Droite,
    /// Catmull-Rom CENTRIPÈTE : elle passe par chaque nœud, sans boucle ni
    /// pointe entre deux nœuds rapprochés — la courbe d'un chemin qu'on
    /// dessine à la main.
    #[default]
    CatmullRom,
    /// UNE courbe de Bézier dont les nœuds sont les points de contrôle :
    /// seuls le premier et le dernier sont atteints, les autres la TIRENT.
    Bezier,
    /// Un câble pendu entre deux nœuds qui se suivent — ou dressé en arche.
    Chainette,
}

impl Courbe {
    pub const TOUTES: [Courbe; 4] = [
        Courbe::Droite,
        Courbe::CatmullRom,
        Courbe::Bezier,
        Courbe::Chainette,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            Courbe::Droite => "droite",
            Courbe::CatmullRom => "Catmull-Rom",
            Courbe::Bezier => "Bézier",
            Courbe::Chainette => "chaînette",
        }
    }

    /// Ce que fait la courbe, en une phrase — l'infobulle de la fiche.
    pub fn aide(self) -> &'static str {
        match self {
            Courbe::Droite => "des segments droits, de nœud en nœud",
            Courbe::CatmullRom => "une courbe lisse qui passe par CHAQUE nœud",
            Courbe::Bezier => {
                "une courbe que les nœuds TIRENT : seuls le premier et le dernier sont atteints"
            }
            Courbe::Chainette => "un câble pendu entre deux nœuds — ou une arche, retournée",
        }
    }

    /// Le nom TAPÉ d'une courbe (`--chemin`), sans casse ni accent.
    pub fn depuis_nom(s: &str) -> Option<Courbe> {
        let s: String = s
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'à' | 'â' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'î' | 'ï' => 'i',
                'ô' | 'ö' => 'o',
                'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                c => c,
            })
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        match s.as_str() {
            "droite" | "droit" | "ligne" => Some(Courbe::Droite),
            "catmullrom" | "catmull" | "courbe" => Some(Courbe::CatmullRom),
            "bezier" => Some(Courbe::Bezier),
            "chainette" | "catenaire" | "cable" => Some(Courbe::Chainette),
            _ => None,
        }
    }

    /// La courbe passe-t-elle par CHAQUE nœud ? Une Bézier n'atteint que
    /// les deux bouts.
    pub fn passe_par_les_noeuds(self) -> bool {
        self != Courbe::Bezier
    }
}

/// **La coupe du trait**, quand il a un rayon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Section {
    /// Une boule promenée le long de la courbe : un tube, un tunnel.
    #[default]
    Ronde,
    /// Un disque HORIZONTAL d'un bloc d'épaisseur : une route, une rampe.
    APlat,
}

impl Section {
    pub const TOUTES: [Section; 2] = [Section::Ronde, Section::APlat];

    pub fn nom(self) -> &'static str {
        match self {
            Section::Ronde => "ronde",
            Section::APlat => "à plat",
        }
    }
}

/// **Le réglage du chemin** — ce que la fiche montre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReglageChemin {
    pub courbe: Courbe,
    /// Le mou d'une chaînette, en % de la corde : le câble mesure
    /// `corde × (1 + mou / 100)`. À 0, il est tendu — donc droit.
    pub mou: u32,
    /// La chaînette retournée : une ARCHE au lieu d'un câble pendu.
    pub arche: bool,
    /// Le rayon : 0, un trait d'un bloc ; au-delà, un tube de
    /// `2 × rayon + 1` de large.
    pub rayon: u32,
    pub section: Section,
    /// Le dernier nœud se relie au premier.
    pub boucle: bool,
    /// N'écrire que dans l'AIR (*Keep Existing*).
    pub garder: bool,
    /// Creuser au lieu de poser : ce que le chemin traverse devient de l'air.
    pub creuser: bool,
}

impl Default for ReglageChemin {
    fn default() -> Self {
        ReglageChemin {
            courbe: Courbe::default(),
            mou: 20,
            arche: false,
            rayon: 0,
            section: Section::default(),
            boucle: false,
            garder: false,
            creuser: false,
        }
    }
}

/// **La courbe échantillonnée** : des points à moins d'un pas l'un de
/// l'autre, en coordonnées monde — le centre d'une case est à `+0,5`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Echantillons {
    pub points: Vec<[f64; 3]>,
    /// Les indices des points qui SONT un nœud : ceux que la courbe atteint
    /// — tous pour une Catmull-Rom, les deux bouts pour une Bézier.
    pub atteints: Vec<usize>,
}

impl Echantillons {
    /// La longueur de la polyligne, en blocs.
    pub fn longueur(&self) -> f64 {
        self.points.windows(2).map(|w| distance(w[0], w[1])).sum()
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

fn melange(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// Le centre d'une case.
pub fn centre(c: BlockPos) -> [f64; 3] {
    [
        f64::from(c.x) + 0.5,
        f64::from(c.y) + 0.5,
        f64::from(c.z) + 0.5,
    ]
}

/// **Les nœuds tels que la courbe les suit** : deux nœuds de suite sur la
/// même case n'en font qu'un, et une boucle qui revient sur son premier
/// nœud n'en ajoute pas un second.
fn noeuds_utiles(noeuds: &[BlockPos], boucle: bool) -> Result<Vec<BlockPos>, String> {
    if noeuds.len() > NOEUDS_MAX {
        return Err(format!(
            "{} nœuds, au-delà de {NOEUDS_MAX} — un chemin plus long se pose en deux fois",
            noeuds.len()
        ));
    }
    let mut v: Vec<BlockPos> = Vec::with_capacity(noeuds.len());
    for &n in noeuds {
        if v.last() != Some(&n) {
            v.push(n);
        }
    }
    if boucle && v.len() > 2 && v.first() == v.last() {
        v.pop();
    }
    if v.len() < 2 {
        return Err("un chemin demande au moins deux nœuds".into());
    }
    Ok(v)
}

/// Un morceau de la courbe : une fonction de [0, 1], ses deux bouts EXACTS
/// — chacun est un nœud que la courbe atteint —, et combien d'intervalles
/// égaux couper d'office avant d'affiner : une courbe dont les deux bouts
/// coïncident (une Bézier bouclée) ne doit pas passer pour un point.
struct Morceau<'a> {
    f: Box<dyn Fn(f64) -> [f64; 3] + 'a>,
    debut: [f64; 3],
    fin: [f64; 3],
    coupes: usize,
}

/// Un câble de longueur `longueur` pendu entre deux points écartés de `d`
/// à l'horizontale et de `h` à la verticale : son paramètre `a` et son
/// décalage `m`, ou `None` s'il est tendu — la droite fait alors l'affaire.
///
/// La forme est `y(x) = 2a · sh(m + (x − d) / 2a) · sh(x / 2a)` : elle passe
/// par (0, 0) et (d, h), et s'écrit en produit de deux sinus hyperboliques
/// plutôt qu'en différence de deux cosinus — la différence perdait ses
/// chiffres sur un câble presque vertical.
fn chainette(d: f64, h: f64, longueur: f64) -> Option<(f64, f64)> {
    let corde = (d * d + h * h).sqrt();
    if d < 0.5 || longueur <= corde * (1.0 + 1e-6) {
        return None;
    }
    // La longueur projetée sur l'horizontale fixe `a` : sh(u) / u = k, u
    // croissante — une dichotomie suffit.
    let r = (longueur * longueur - h * h).sqrt();
    let k = r / d;
    let g = |u: f64| u.sinh() / u;
    let mut hi = 1.0f64;
    while g(hi) < k && hi < 512.0 {
        hi *= 2.0;
    }
    let mut lo = 0.0f64;
    for _ in 0..200 {
        let mi = 0.5 * (lo + hi);
        if mi > 0.0 && g(mi) < k {
            lo = mi;
        } else {
            hi = mi;
        }
    }
    let u = 0.5 * (lo + hi);
    if u <= 0.0 {
        return None;
    }
    let a = d / (2.0 * u);
    let m = (h / longueur).atanh();
    Some((a, m))
}

fn y_chainette(a: f64, m: f64, d: f64, x: f64) -> f64 {
    2.0 * a * (m + (x - d) / (2.0 * a)).sinh() * (x / (2.0 * a)).sinh()
}

/// Les coefficients binomiaux de degré `n`.
fn binomes(n: usize) -> Vec<f64> {
    let mut c = vec![1.0f64; n + 1];
    for i in 1..n {
        c[i] = c[i - 1] * (n - i + 1) as f64 / i as f64;
    }
    c
}

fn trop_long(longueur: f64) -> Result<(), String> {
    if longueur > LONGUEUR_MAX {
        return Err(format!(
            "chemin trop long : {longueur:.0} blocs, au-delà de {LONGUEUR_MAX:.0}"
        ));
    }
    Ok(())
}

/// **Les sommets d'une ligne DROITE** — le premier répété à la fin d'une
/// boucle —, sa longueur jugée AVANT qu'on en tire une seule case : un
/// segment d'un bout à l'autre du domaine en ferait quatre milliards.
fn sommets_droits(noeuds: &[BlockPos], r: &ReglageChemin) -> Result<Vec<BlockPos>, String> {
    let mut n = noeuds_utiles(noeuds, r.boucle)?;
    if r.boucle {
        n.push(n[0]);
    }
    trop_long(
        n.windows(2)
            .map(|w| distance(centre(w[0]), centre(w[1])))
            .sum(),
    )?;
    Ok(n)
}

/// **Les morceaux de la courbe**, nœuds compris.
fn morceaux<'a>(p: &'a [[f64; 3]], r: &ReglageChemin) -> Vec<Morceau<'a>> {
    let n = p.len();
    let segments = if r.boucle { n } else { n - 1 };
    let suivant = move |i: usize| p[(i + 1) % n];
    let mut v: Vec<Morceau<'a>> = Vec::new();
    match r.courbe {
        Courbe::Droite => {
            for (i, &a) in p.iter().enumerate().take(segments) {
                let b = suivant(i);
                v.push(Morceau {
                    f: Box::new(move |t| melange(a, b, t)),
                    debut: a,
                    fin: b,
                    coupes: 1,
                });
            }
        }
        Courbe::CatmullRom => {
            // Les bouts d'un chemin ouvert prennent un voisin FANTÔME, le
            // reflet du voisin réel : la courbe y part droit vers lui.
            let point = move |i: isize| -> [f64; 3] {
                if r.boucle {
                    p[i.rem_euclid(n as isize) as usize]
                } else if i < 0 {
                    melange(p[1], p[0], 2.0)
                } else if i as usize >= n {
                    melange(p[n - 2], p[n - 1], 2.0)
                } else {
                    p[i as usize]
                }
            };
            for i in 0..segments {
                let q = [
                    point(i as isize - 1),
                    point(i as isize),
                    point(i as isize + 1),
                    point(i as isize + 2),
                ];
                v.push(Morceau {
                    f: Box::new(move |s| catmull_rom(q, s)),
                    debut: q[1],
                    fin: q[2],
                    coupes: 16,
                });
            }
        }
        Courbe::Bezier => {
            let mut c: Vec<[f64; 3]> = p.to_vec();
            if r.boucle {
                c.push(p[0]);
            }
            let degre = c.len() - 1;
            let b = binomes(degre);
            let (debut, fin) = (c[0], c[degre]);
            let coupes = 4 * c.len();
            v.push(Morceau {
                f: Box::new(move |t| {
                    let mut q = [0.0f64; 3];
                    for (i, ci) in c.iter().enumerate() {
                        let w = b[i] * t.powi(i as i32) * (1.0 - t).powi((degre - i) as i32);
                        for k in 0..3 {
                            q[k] += w * ci[k];
                        }
                    }
                    q
                }),
                debut,
                fin,
                coupes,
            });
        }
        Courbe::Chainette => {
            let mou = 1.0 + f64::from(r.mou.min(MOU_MAX)) / 100.0;
            let arche = r.arche;
            for (i, &a) in p.iter().enumerate().take(segments) {
                let b = suivant(i);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let d = (dx * dx + dz * dz).sqrt();
                let h = b[1] - a[1];
                let longueur = (d * d + h * h).sqrt() * mou;
                // L'arche est le câble pendu entre les mêmes points, la
                // hauteur RETOURNÉE, puis retourné à son tour : une vraie
                // chaînette, de même longueur, qui monte au lieu de pendre.
                let profil = chainette(d, if arche { -h } else { h }, longueur);
                let f: Box<dyn Fn(f64) -> [f64; 3]> = match profil {
                    None => Box::new(move |t| melange(a, b, t)),
                    Some((ca, cm)) => Box::new(move |t| {
                        let y = y_chainette(ca, cm, d, t * d);
                        [
                            a[0] + dx * t,
                            a[1] + if arche { -y } else { y },
                            a[2] + dz * t,
                        ]
                    }),
                };
                v.push(Morceau {
                    f,
                    debut: a,
                    fin: b,
                    coupes: 16,
                });
            }
        }
    }
    v
}

/// Catmull-Rom centripète (α = ½) sur le segment `q[1]` → `q[2]`.
fn catmull_rom(q: [[f64; 3]; 4], s: f64) -> [f64; 3] {
    let pas = |a: [f64; 3], b: [f64; 3]| distance(a, b).sqrt().max(1e-9);
    let t0 = 0.0;
    let t1 = t0 + pas(q[0], q[1]);
    let t2 = t1 + pas(q[1], q[2]);
    let t3 = t2 + pas(q[2], q[3]);
    let t = t1 + (t2 - t1) * s;
    let l = |a: [f64; 3], b: [f64; 3], ta: f64, tb: f64| melange(a, b, (t - ta) / (tb - ta));
    let a1 = l(q[0], q[1], t0, t1);
    let a2 = l(q[1], q[2], t1, t2);
    let a3 = l(q[2], q[3], t2, t3);
    let b1 = l(a1, a2, t0, t2);
    let b2 = l(a2, a3, t1, t3);
    l(b1, b2, t1, t2)
}

/// Affine un intervalle jusqu'à ce que deux points voisins soient à moins
/// de `pas` l'un de l'autre.
#[allow(clippy::too_many_arguments)]
fn affiner(
    f: &dyn Fn(f64) -> [f64; 3],
    t0: f64,
    p0: [f64; 3],
    t1: f64,
    p1: [f64; 3],
    pas: f64,
    profondeur: u32,
    sortie: &mut Vec<[f64; 3]>,
) -> Result<(), String> {
    if profondeur == 0 || distance(p0, p1) <= pas {
        sortie.push(p1);
        if sortie.len() > ECHANTILLONS_MAX {
            return Err(format!(
                "chemin trop long : au-delà de {LONGUEUR_MAX:.0} blocs"
            ));
        }
        return Ok(());
    }
    let tm = 0.5 * (t0 + t1);
    let pm = f(tm);
    affiner(f, t0, p0, tm, pm, pas, profondeur - 1, sortie)?;
    affiner(f, tm, pm, t1, p1, pas, profondeur - 1, sortie)
}

/// Les échantillons au pas donné, après avoir jugé la longueur.
fn echantillonner_au_pas(
    noeuds: &[BlockPos],
    r: &ReglageChemin,
    pas: f64,
) -> Result<Echantillons, String> {
    let n = noeuds_utiles(noeuds, r.boucle)?;
    let p: Vec<[f64; 3]> = n.iter().map(|&c| centre(c)).collect();
    let ms = morceaux(&p, r);
    // La longueur, d'abord grossièrement : refuser AVANT d'affiner.
    let mut grossiere = 0.0;
    for m in &ms {
        let k = m.coupes.max(16);
        let mut prec = m.debut;
        for i in 1..=k {
            let q = if i == k {
                m.fin
            } else {
                (m.f)(i as f64 / k as f64)
            };
            grossiere += distance(prec, q);
            prec = q;
        }
    }
    trop_long(grossiere)?;
    let mut e = Echantillons {
        points: vec![p[0]],
        atteints: vec![0],
    };
    for m in &ms {
        let mut t_prec = 0.0;
        let mut p_prec = m.debut;
        for i in 1..=m.coupes {
            let t = i as f64 / m.coupes as f64;
            let q = if i == m.coupes { m.fin } else { (m.f)(t) };
            affiner(&*m.f, t_prec, p_prec, t, q, pas, 40, &mut e.points)?;
            t_prec = t;
            p_prec = q;
        }
        e.atteints.push(e.points.len() - 1);
    }
    Ok(e)
}

/// **La courbe, échantillonnée** à moins de [`PAS`] — ou ce qui l'empêche :
/// trop peu de nœuds, trop, ou une courbe trop longue.
pub fn echantillonner(noeuds: &[BlockPos], r: &ReglageChemin) -> Result<Echantillons, String> {
    echantillonner_au_pas(noeuds, r, PAS)
}

/// **Ce que l'aperçu trace** : la courbe en au plus
/// [`POINTS_APERCU_MAX`] points, nœuds compris. L'aperçu se refait à chaque
/// image : il prend un pas plus large, réglé sur la longueur, et ne paie
/// jamais l'échantillonnage du clic.
pub fn apercu(noeuds: &[BlockPos], r: &ReglageChemin) -> Result<Echantillons, String> {
    let grossier = echantillonner_au_pas(noeuds, r, 4.0)?;
    let pas = (grossier.longueur() * 4.0 / POINTS_APERCU_MAX as f64).max(0.25);
    Ok(decimer(
        echantillonner_au_pas(noeuds, r, pas)?,
        POINTS_APERCU_MAX,
    ))
}

/// **Garde au plus `max` points** : un sur `k`, les nœuds atteints et le
/// dernier — `k` choisi pour que les trois ensemble tiennent dans `max`.
///
/// Le pas de l'aperçu est réglé pour rester sous [`POINTS_APERCU_MAX`] :
/// c'est le FILET, pour les courbes dont les coupes d'office suffisent à
/// dépasser — et un filet qu'aucun aperçu ne sollicite se teste seul.
pub fn decimer(e: Echantillons, max: usize) -> Echantillons {
    if e.points.len() <= max {
        return e;
    }
    let place = max.saturating_sub(e.atteints.len() + 1).max(1);
    let k = e.points.len().div_ceil(place);
    let dernier = e.points.len() - 1;
    let mut atteints = e.atteints.iter().copied().peekable();
    let mut sortie = Echantillons::default();
    for (i, p) in e.points.into_iter().enumerate() {
        let atteint = atteints.peek() == Some(&i);
        if atteint {
            atteints.next();
            sortie.atteints.push(sortie.points.len());
        }
        if atteint || i % k == 0 || i == dernier {
            sortie.points.push(p);
        }
    }
    sortie
}

/// Une case de la grille, en entiers larges : la courbe peut déborder des
/// nœuds, et un `i32` n'y suffirait pas au bord du domaine.
type Case = [i64; 3];

fn case_de(p: [f64; 3]) -> Case {
    p.map(|v| v.floor() as i64)
}

fn voisines(a: Case, b: Case) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= 1)
}

/// **Le segment discret** de `a` à `b` : une case par pas de l'axe
/// dominant, chaque autre axe arrondi au plus proche — `n + 1` cases pour
/// un écart de `n` sur l'axe dominant, chacune VOISINE de la suivante.
pub fn segment_discret(a: [i64; 3], b: [i64; 3]) -> Vec<[i64; 3]> {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let n = d.iter().map(|v| v.abs()).max().unwrap_or(0);
    if n == 0 {
        return vec![a];
    }
    // ⌊num / den + ½⌋, exact en entiers.
    let arrondi = |num: i64| (2 * num + n).div_euclid(2 * n);
    (0..=n)
        .map(|i| std::array::from_fn(|k| a[k] + arrondi(d[k] * i)))
        .collect()
}

/// **Un trait d'un bloc** : une case par échantillon, celles d'un nœud
/// atteint GARDÉES, puis l'escalier aminci — une case dont les deux
/// voisines se touchent déjà n'ajoute rien au trait qu'un coude.
fn trait_fin(noeuds: &[BlockPos], r: &ReglageChemin) -> Result<Vec<Case>, String> {
    if r.courbe == Courbe::Droite {
        let n = sommets_droits(noeuds, r)?;
        let mut v: Vec<Case> = Vec::new();
        for w in n.windows(2) {
            let (a, b) = (w[0], w[1]);
            let s = segment_discret(
                [a.x.into(), a.y.into(), a.z.into()],
                [b.x.into(), b.y.into(), b.z.into()],
            );
            let debut = usize::from(!v.is_empty());
            v.extend_from_slice(&s[debut..]);
        }
        return Ok(v);
    }
    let e = echantillonner(noeuds, r)?;
    let mut atteints = e.atteints.iter().copied().peekable();
    let mut brut: Vec<(Case, bool)> = Vec::new();
    for (i, &p) in e.points.iter().enumerate() {
        let garde = atteints.peek() == Some(&i);
        if garde {
            atteints.next();
        }
        let c = case_de(p);
        match brut.last_mut() {
            Some((d, g)) if *d == c => *g |= garde,
            Some(&mut (d, _)) => {
                // Deux échantillons sont à moins de `PAS` (< 1) l'un de
                // l'autre — `affiner` le garantit, et ses quarante niveaux
                // couvrent mille fois la plus longue courbe permise : leurs
                // cases se TOUCHENT. Le recoudre ici serait du code qu'aucune
                // entrée n'atteint.
                debug_assert!(voisines(d, c), "{d:?} → {c:?}");
                brut.push((c, garde));
            }
            None => brut.push((c, garde)),
        }
    }
    let mut v: Vec<Case> = Vec::with_capacity(brut.len());
    for (i, &(c, garde)) in brut.iter().enumerate() {
        if let (Some(&prec), Some(&(suiv, _))) = (v.last(), brut.get(i + 1)) {
            if !garde && voisines(prec, suiv) {
                continue;
            }
        }
        v.push(c);
    }
    Ok(v)
}

/// **Simplifie une polyligne** (Ramer-Douglas-Peucker) : aucun point retiré
/// ne s'écarte de plus de `tolerance` du segment qui le remplace. Le tube
/// teste chaque case contre chaque segment : cent fois moins de segments,
/// cent fois moins de tests.
pub fn simplifier(points: &[[f64; 3]], tolerance: f64) -> Vec<[f64; 3]> {
    indices_simplifies(points, tolerance)
        .into_iter()
        .map(|i| points[i])
        .collect()
}

/// **Les indices que [`simplifier`] garde**, croissants, le premier et le
/// dernier compris : ce qui sait d'où vient chaque sommet gardé — sa place
/// le long de la courbe, la hauteur qui lui revient.
pub fn indices_simplifies(points: &[[f64; 3]], tolerance: f64) -> Vec<usize> {
    if points.len() <= 2 {
        return (0..points.len()).collect();
    }
    let mut garder = vec![false; points.len()];
    garder[0] = true;
    garder[points.len() - 1] = true;
    let mut pile = vec![(0usize, points.len() - 1)];
    while let Some((i, j)) = pile.pop() {
        let (mut pire, mut ecart) = (0usize, 0.0f64);
        for k in i + 1..j {
            let e = distance_au_segment(points[k], points[i], points[j]);
            if e > ecart {
                pire = k;
                ecart = e;
            }
        }
        if ecart > tolerance {
            garder[pire] = true;
            pile.push((i, pire));
            pile.push((pire, j));
        }
    }
    (0..points.len()).filter(|&i| garder[i]).collect()
}

fn distance_au_segment(c: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if l2 > 0.0 {
        ((ac[0] * ab[0] + ac[1] * ab[1] + ac[2] * ab[2]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(c, melange(a, b, t))
}

/// La tolérance d'un test de distance : un centre de case à distance
/// EXACTE du rayon est dedans, quel que soit l'arrondi.
const TOLERANCE: f64 = 1e-9;

fn moins(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scalaire(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// **La case de centre `c` est-elle dans la coupe promenée de `a` à `b` ?**
///
/// - **ronde** : à moins de `rayon` du segment — une capsule ;
/// - **à plat** : un RUBAN de `2 × rayon` de large, mesuré à
///   l'horizontale, couché le long du segment et arrondi à ses bouts. Son
///   épaisseur est celle d'un plan discret « naïf » (l'axe dominant de sa
///   normale, intervalle semi-ouvert) : EXACTEMENT un bloc par colonne sur
///   une pente douce — une route, pas une rampe empilée —, et d'un seul
///   tenant sur une pente raide. Un disque balayé aurait empilé trois blocs
///   par colonne sur une pente de ½. Un segment vertical n'a pas de
///   direction où coucher le ruban : c'est un puits de disques.
///
/// Entre deux nœuds, les quantités du ruban sont des ENTIERS (des centres
/// de case moins des centres de case) : le semi-ouvert y est exact, sans
/// tolérance.
pub fn dans_la_coupe(c: [f64; 3], a: [f64; 3], b: [f64; 3], rayon: f64, s: Section) -> bool {
    Coupe::new(a, b, rayon, s).prise(c).is_some()
}

/// **La coupe le long d'UN segment**, ce qui ne dépend que du segment
/// calculé une fois. Le tube la juge des dizaines de millions de fois, et
/// [`dans_la_coupe`] refaisait à chaque case deux racines et une division
/// qui ne changent pas d'une case à l'autre : laisser l'optimiseur les
/// sortir de la boucle était un PARI, et il était perdu — mesuré, la même
/// boucle allait trois fois plus vite quand les bouts du segment étaient
/// des constantes du programme.
#[derive(Debug, Clone, Copy)]
enum Coupe {
    Ronde(Capsule),
    APlat(Ruban),
    /// Un segment vertical à plat : un puits de disques.
    Puits(Puits),
}

impl Coupe {
    fn new(a: [f64; 3], b: [f64; 3], rayon: f64, s: Section) -> Coupe {
        let u = moins(b, a);
        let r2 = rayon * rayon + TOLERANCE;
        let l2 = scalaire(u, u);
        match s {
            Section::Ronde => Coupe::Ronde(Capsule { a, u, l2, r2 }),
            Section::APlat => {
                let h2 = u[0] * u[0] + u[2] * u[2];
                if h2 < 1e-12 {
                    return Coupe::Puits(Puits {
                        a,
                        u,
                        l2,
                        bas: a[1].min(b[1]),
                        haut: a[1].max(b[1]),
                        r2,
                    });
                }
                // La normale du ruban, multipliée par la longueur
                // horizontale : entière entre deux nœuds.
                let m = [u[0] * u[1], -h2, u[2] * u[1]];
                let epaisseur = m[0].abs().max(m[1].abs()).max(m[2].abs());
                Coupe::APlat(Ruban {
                    a,
                    u,
                    m,
                    demi_epaisseur: epaisseur * 0.5,
                    l2,
                    longueur: l2.sqrt(),
                    largeur: h2.sqrt(),
                    r2,
                })
            }
        }
    }

    /// Le paramètre de la PROJECTION de `c` sur le segment (0 au départ,
    /// 1 à l'arrivée, hors de 0..1 au-delà des bouts) si sa case est dans
    /// la coupe, rien sinon. Le tube s'en sert pour savoir à quel morceau
    /// la case appartient, sans le recalculer.
    #[inline]
    fn prise(&self, c: [f64; 3]) -> Option<f64> {
        match self {
            Coupe::Ronde(k) => k.prise(c),
            Coupe::APlat(k) => k.prise(c),
            Coupe::Puits(k) => k.prise(c),
        }
    }
}

/// À moins du rayon du segment.
#[derive(Debug, Clone, Copy)]
struct Capsule {
    a: [f64; 3],
    u: [f64; 3],
    l2: f64,
    r2: f64,
}

impl Capsule {
    #[inline]
    fn prise(&self, c: [f64; 3]) -> Option<f64> {
        let w = moins(c, self.a);
        let t = if self.l2 > 0.0 {
            scalaire(w, self.u) / self.l2
        } else {
            0.0
        };
        let tc = t.clamp(0.0, 1.0);
        let d = [
            w[0] - self.u[0] * tc,
            w[1] - self.u[1] * tc,
            w[2] - self.u[2] * tc,
        ];
        (scalaire(d, d) <= self.r2).then_some(t)
    }
}

/// Le ruban couché le long du segment — voir [`dans_la_coupe`].
#[derive(Debug, Clone, Copy)]
struct Ruban {
    a: [f64; 3],
    u: [f64; 3],
    m: [f64; 3],
    demi_epaisseur: f64,
    l2: f64,
    /// La longueur du segment.
    longueur: f64,
    /// Sa longueur à l'horizontale.
    largeur: f64,
    r2: f64,
}

impl Ruban {
    #[inline]
    fn prise(&self, c: [f64; 3]) -> Option<f64> {
        let w = moins(c, self.a);
        let e = scalaire(w, self.m);
        if !(e >= -self.demi_epaisseur && e < self.demi_epaisseur) {
            return None;
        }
        // Dans le plan du ruban : le long du segment (au-delà de ses bouts,
        // l'arrondi), puis en travers, à l'horizontale.
        let t = scalaire(w, self.u) / self.l2;
        let le_long = (t - t.clamp(0.0, 1.0)) * self.longueur;
        let en_travers = (self.u[0] * w[2] - self.u[2] * w[0]) / self.largeur;
        (le_long * le_long + en_travers * en_travers <= self.r2).then_some(t)
    }
}

/// Un puits : à un demi-bloc de la hauteur du segment, et à moins du rayon
/// de son axe.
#[derive(Debug, Clone, Copy)]
struct Puits {
    a: [f64; 3],
    u: [f64; 3],
    l2: f64,
    bas: f64,
    haut: f64,
    r2: f64,
}

impl Puits {
    #[inline]
    fn prise(&self, c: [f64; 3]) -> Option<f64> {
        let w = moins(c, self.a);
        let y = c[1].clamp(self.bas, self.haut);
        let dedans = (c[1] - y).abs() <= 0.5 && w[0] * w[0] + w[2] * w[2] <= self.r2;
        dedans.then(|| {
            if self.l2 > 0.0 {
                scalaire(w, self.u) / self.l2
            } else {
                0.0
            }
        })
    }
}

/// **La ligne que le tube suit** : les nœuds pour une droite, la courbe
/// échantillonnée puis simplifiée à [`TOLERANCE_TUBE`] pour les autres.
pub fn ligne_du_tube(noeuds: &[BlockPos], r: &ReglageChemin) -> Result<Vec<[f64; 3]>, String> {
    Ok(if r.courbe == Courbe::Droite {
        sommets_droits(noeuds, r)?.into_iter().map(centre).collect()
    } else {
        simplifier(&echantillonner(noeuds, r)?.points, TOLERANCE_TUBE)
    })
}

/// **Le tube** : chaque case dont le centre tombe dans la coupe d'un
/// segment de la courbe. Le segment ENTIER décide ; on ne balaie que des
/// boîtes serrées autour de morceaux d'au plus `rayon` blocs — un ruban
/// jugé morceau par morceau prendrait, au bord de chaque morceau, la
/// hauteur de ce bord.
///
/// Deux boîtes voisines se CHEVAUCHENT — chacune déborde du rayon de tous
/// côtés —, et une case du tube tombait dans trois d'entre elles : elle
/// s'insérait trois fois, une case à la fois. Elle n'appartient plus qu'au
/// morceau où tombe sa PROJECTION sur le segment (le même calcul dans
/// chaque boîte, donc un seul morceau la prend), et les cases prises d'une
/// rangée en X partent ENSEMBLE : `ajouter(y, z, x0, x1)`, bornes
/// incluses. Chaque case reste jugée par [`dans_la_coupe`], contre le
/// segment entier : le résultat est celui du balayage case par case, et un
/// test le croise case pour case.
fn tube(
    noeuds: &[BlockPos],
    r: &ReglageChemin,
    plafond: u64,
    mut ajouter: impl FnMut(i64, i64, i64, i64) -> Result<(), String>,
) -> Result<(), String> {
    let rayon = f64::from(r.rayon.min(RAYON_MAX)) + 0.5;
    let ligne = ligne_du_tube(noeuds, r)?;
    // Ce que le tube coûtera, au plus — refusé AVANT de balayer.
    let longueur: f64 = ligne.windows(2).map(|w| distance(w[0], w[1])).sum();
    let estime = match r.section {
        Section::Ronde => std::f64::consts::PI * rayon * rayon * (longueur + rayon),
        Section::APlat => 2.0 * rayon * (longueur + rayon),
    };
    if estime > plafond as f64 {
        return Err(format!(
            "chemin trop lourd : environ {estime:.0} blocs, au-delà de {plafond} — moins \
             large, ou plus court"
        ));
    }
    let morceau = rayon.max(2.0);
    for w in ligne.windows(2) {
        let (a, b) = (w[0], w[1]);
        let k = (distance(a, b) / morceau).ceil().max(1.0) as usize;
        let coupe = Coupe::new(a, b, rayon, r.section);
        for i in 0..k {
            let (p, q) = (
                melange(a, b, i as f64 / k as f64),
                melange(a, b, (i + 1) as f64 / k as f64),
            );
            let bas: [i64; 3] =
                std::array::from_fn(|j| (p[j].min(q[j]) - rayon).floor() as i64 - 1);
            let haut: [i64; 3] =
                std::array::from_fn(|j| (p[j].max(q[j]) + rayon).ceil() as i64 + 1);
            // Le morceau d'une case est celui où tombe sa projection, ce
            // qui dépasse des bouts rabattu sur le premier et le dernier —
            // avant le départ par la conversion, qui SATURE à zéro.
            let a_moi = |t: f64| ((t * k as f64).floor() as usize).min(k - 1) == i;
            // Une boucle par genre de coupe : il ne change pas d'une case à
            // l'autre, et le choisir à chaque case se paie même quand le
            // processeur le prédit (le piège `etage_bloc::<BORDE>`).
            match coupe {
                Coupe::Ronde(c) => {
                    ranger(bas, haut, |p| c.prise(p).is_some_and(a_moi), &mut ajouter)?
                }
                Coupe::APlat(c) => {
                    ranger(bas, haut, |p| c.prise(p).is_some_and(a_moi), &mut ajouter)?
                }
                Coupe::Puits(c) => {
                    ranger(bas, haut, |p| c.prise(p).is_some_and(a_moi), &mut ajouter)?
                }
            }
        }
    }
    Ok(())
}

/// Au-delà, un chemin ne s'habille pas au huitième près : chacune de ses
/// cases du bord se juge huit fois contre les segments qui l'approchent.
pub const CASES_EN_HUITIEMES_MAX: u64 = 2_000_000;

/// **Le chemin au HUITIÈME près** — ses cases, et pour celles du bord les
/// huitièmes dont le CENTRE est dans la coupe promenée : la même coupe que
/// les cases, jugée un demi-pas plus finement. Ce que « Poser en formes »
/// habille dans toutes les orientations. Un trait d'une case n'a pas de bord
/// à juger ; les segments se rangent par seaux de seize blocs, la place
/// qu'un segment peut atteindre comprise.
pub fn huitiemes(
    noeuds: &[BlockPos],
    r: &ReglageChemin,
    monde: Height,
) -> Result<(BBox, tf_ops::huitiemes::Huitiemes), String> {
    let (bornes, cases) = cases(noeuds, r, monde)?;
    if r.rayon == 0 {
        return Ok((bornes, tf_ops::huitiemes::Huitiemes::depuis_cases(cases)));
    }
    if cases.len() > CASES_EN_HUITIEMES_MAX {
        return Err(format!(
            "chemin trop lourd pour l'habiller en formes : au-delà de \
             {CASES_EN_HUITIEMES_MAX} blocs — le poser sans formes, ou plus court"
        ));
    }
    let rayon = f64::from(r.rayon.min(RAYON_MAX)) + 0.5;
    let ligne = ligne_du_tube(noeuds, r)?;
    let coupes: Vec<Coupe> = ligne
        .windows(2)
        .map(|w| Coupe::new(w[0], w[1], rayon, r.section))
        .collect();
    let seau = |v: f64| (v / 16.0).floor() as i64;
    let mut seaux: std::collections::HashMap<[i64; 3], Vec<usize>> =
        std::collections::HashMap::new();
    for (i, w) in ligne.windows(2).enumerate() {
        let bas: [i64; 3] = std::array::from_fn(|j| seau(w[0][j].min(w[1][j]) - rayon - 1.0));
        let haut: [i64; 3] = std::array::from_fn(|j| seau(w[0][j].max(w[1][j]) + rayon + 1.0));
        for x in bas[0]..=haut[0] {
            for y in bas[1]..=haut[1] {
                for z in bas[2]..=haut[2] {
                    seaux.entry([x, y, z]).or_default().push(i);
                }
            }
        }
    }
    let dedans = |p: [f64; 3]| {
        seaux
            .get(&p.map(seau))
            .is_some_and(|v| v.iter().any(|&i| coupes[i].prise(p).is_some()))
    };
    // Le bord se juge jusqu'à une case autour des cases, dans la hauteur du
    // monde : ce qui en sortirait n'est pas posé.
    let autour = BBox::new(
        BlockPos::new(
            bornes.min.x - 1,
            (bornes.min.y - 1).max(monde.min_y),
            bornes.min.z - 1,
        ),
        BlockPos::new(
            bornes.max.x + 1,
            (bornes.max.y + 1).min(monde.max_y),
            bornes.max.z + 1,
        ),
    );
    let h = crate::gestes::habiller_le_bord(cases, &autour, |c, (ox, oy, oz)| {
        dedans([
            f64::from(c.x) + 0.25 + 0.5 * f64::from(ox),
            f64::from(c.y) + 0.25 + 0.5 * f64::from(oy),
            f64::from(c.z) + 0.25 + 0.5 * f64::from(oz),
        ])
    });
    let bornes = h
        .bornes()
        .ok_or_else(|| "le chemin tombe hors de la hauteur du monde".to_string())?;
    Ok((bornes, h))
}

/// **Combien de cases le tube PASSE à l'ensemble, doublons compris** — ce
/// qu'il coûte en insertions. Sur un segment seul, chaque case n'y passe
/// qu'UNE fois : c'est ce que l'appartenance par projection achète, et un
/// résultat juste ne le dirait pas — l'ensemble absorbe les doublons.
pub fn insertions_du_tube(noeuds: &[BlockPos], r: &ReglageChemin) -> Result<u64, String> {
    let mut n = 0u64;
    tube(noeuds, r, u64::MAX, |_, _, x0, x1| {
        n += (x1 - x0 + 1) as u64;
        Ok(())
    })?;
    Ok(n)
}

/// Les cases PRISES d'une boîte, rangée par rangée en X : les cases d'un
/// tenant d'une rangée partent en UN appel, `ajouter(y, z, x0, x1)`.
#[inline]
fn ranger(
    bas: [i64; 3],
    haut: [i64; 3],
    prise: impl Fn([f64; 3]) -> bool,
    ajouter: &mut impl FnMut(i64, i64, i64, i64) -> Result<(), String>,
) -> Result<(), String> {
    for y in bas[1]..=haut[1] {
        for z in bas[2]..=haut[2] {
            let mut debut = None;
            for x in bas[0]..=haut[0] {
                let c = [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5];
                match (prise(c), debut) {
                    (true, None) => debut = Some(x),
                    (false, Some(x0)) => {
                        ajouter(y, z, x0, x - 1)?;
                        debut = None;
                    }
                    _ => {}
                }
            }
            if let Some(x0) = debut {
                ajouter(y, z, x0, haut[0])?;
            }
        }
    }
    Ok(())
}

/// **Les cases du chemin, et leurs bornes EXACTES** — ce que l'opération
/// reçoit (`Forme::Cases`) : elle ne paie que le chemin, jamais sa boîte.
///
/// Ce qui sort de la hauteur du monde n'est pas posé ; un chemin qui en
/// sort tout entier, qui sort du domaine des coordonnées ou qui dépasse
/// [`CASES_POSEES_MAX`] se refuse en le disant.
pub fn cases(
    noeuds: &[BlockPos],
    r: &ReglageChemin,
    monde: Height,
) -> Result<(BBox, Ensemble), String> {
    cases_plafonnees(noeuds, r, monde, CASES_POSEES_MAX)
}

/// [`cases`] sous un autre plafond que [`CASES_POSEES_MAX`]. Avec les
/// constantes d'aujourd'hui, le plus lourd des chemins permis — rayon 16 sur
/// 16 384 blocs — fait quatorze millions de cases et n'atteint pas le
/// plafond : sans ce paramètre, aucun test ne pourrait vérifier les deux
/// refus qui le gardent.
pub fn cases_plafonnees(
    noeuds: &[BlockPos],
    r: &ReglageChemin,
    monde: Height,
    plafond: u64,
) -> Result<(BBox, Ensemble), String> {
    let mut e = Ensemble::new();
    // Une RANGÉE en X à la fois : sa hauteur, sa profondeur, puis ses deux
    // bouts, inclus. Une rangée est d'un tenant : si une de ses cases sort
    // du domaine, un de ses bouts en sort.
    let mut ajouter = |y: i64, z: i64, x0: i64, x1: i64| -> Result<(), String> {
        let (Ok(x0), Ok(x1), Ok(y), Ok(z)) = (
            i32::try_from(x0),
            i32::try_from(x1),
            i32::try_from(y),
            i32::try_from(z),
        ) else {
            return Err("le chemin sort du domaine des coordonnées".into());
        };
        if y >= monde.min_y && y <= monde.max_y {
            e.inserer_rangee(y, z, x0, x1);
            if e.len() > plafond {
                return Err(format!(
                    "chemin trop lourd : au-delà de {plafond} blocs — moins large, ou plus \
                     court"
                ));
            }
        }
        Ok(())
    };
    if r.rayon == 0 {
        for c in trait_fin(noeuds, r)? {
            ajouter(c[1], c[2], c[0], c[0])?;
        }
    } else {
        tube(noeuds, r, plafond, &mut ajouter)?;
    }
    let bornes = e
        .bornes()
        .ok_or_else(|| "le chemin tombe hors de la hauteur du monde".to_string())?;
    Ok((bornes, e))
}
