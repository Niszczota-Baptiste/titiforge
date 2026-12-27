//! Les FIGURES d'un tracé : le cercle, l'ellipse et le polygone régulier de
//! SketchUp, rendus en POINTS que les générateurs de [`crate::trace`]
//! comprennent.
//!
//! Une figure n'est pas un générateur de plus. Elle se décrit d'abord en
//! RANGÉES exactes — les cases dont le centre est dans la figure —, puis
//! devient le polygone RECTILIGNE dont la face ([`trace::dalle`] : intérieur
//! et contour) redonne exactement ces rangées, et dont le contour
//! ([`trace::mur`] d'une case d'épaisseur) est leur BORD : les cases de la
//! figure qui touchent le dehors, même par un coin — un anneau qu'on ne
//! traverse pas. Mur, dalle, toit, volume et éléments typés la reçoivent
//! donc comme un tracé cliqué, et le document des éléments la garde sans
//! rien apprendre de neuf.
//!
//! **Pourquoi pas les sommets de la figure, tout simplement.** Un segment
//! entre deux sommets arrondis qui passe pile par un coin de case se
//! départage « x d'abord » ([`trace::ligne_sol`]) : les deux flancs d'un
//! octogone ne sortaient pas pareils. Une arête horizontale ou verticale ne
//! passe jamais par un coin : la figure est exactement aussi symétrique que
//! ses rangées, et ses rangées le sont parce qu'elles se calculent en
//! ENTIERS — le polygone par les sinus en virgule fixe d'[`Angle`], qui
//! rendent au bit près le reflet d'un angle sur toute machine.
//!
//! **Une pointe n'est pas une faute.** Quand une rangée dépasse ses deux
//! voisines — le flanc d'une ellipse plate, la pointe d'un losange —, les
//! cases qui dépassent n'ont qu'une voisine dans l'anneau : le polygone y va
//! et en revient sur la même rangée. Une arête horizontale ne compte pas dans
//! le balayage de l'intérieur, donc l'aller-retour ne pose que ses cases.

use crate::axe::{Angle, UN};
use crate::trace::Refus;

/// Le plus grand rayon d'un cercle ou d'un polygone : cinq cents blocs, une
/// arène de mille. Le polygone rectiligne d'une figure a au plus QUATRE
/// sommets par rangée — deux sur chaque flanc —, et un élément typé en garde
/// 4 096 (`elements::POINTS_MAX`) : 1 001 rangées en font au plus 4 002.
pub const RAYON_MAX: u32 = 500;

/// Le plus grand côté de la boîte d'une ellipse : le diamètre du plus grand
/// cercle, pour la même raison.
pub const COTE_MAX: u32 = 2 * RAYON_MAX + 1;

/// Le moins de côtés d'un polygone régulier.
pub const COTES_MIN: u32 = 3;

/// Le plus de côtés : au-delà de soixante-quatre, un polygone de cette
/// taille ne se distingue plus du cercle — qui, lui, est exact.
pub const COTES_MAX: u32 = 64;

/// Une rangée relative : `(z, x0, x1)`, bornes incluses, en `i64` pour que
/// rien ne déborde avant la translation finale.
type Rangee = (i64, i64, i64);

/// **Le CERCLE de SketchUp** : son centre et son rayon, en blocs.
///
/// Les cases dont le centre est à moins de `rayon + ½` du centre de
/// `centre` — la règle de `//cyl` dans WorldEdit, et celle de l'outil Forme :
/// le diamètre fait `2 × rayon + 1`, et une case visée à `rayon` du centre
/// est SUR l'anneau. Sans le demi-bloc, chaque bout d'axe sortirait d'une
/// case seule, comme un téton. Un rayon nul est le centre seul.
pub fn cercle(centre: [i32; 2], rayon: u32) -> Result<Vec<[i32; 2]>, Refus> {
    verifier_largeur(2 * u64::from(rayon) + 1)?;
    Ok(placer(centre, &rangees_du_disque(rayon)))
}

/// **L'ELLIPSE inscrite dans la boîte de coins opposés `a` et `b`** : le
/// cercle d'un diamètre PAIR quand la boîte est carrée, une arène sinon.
///
/// La règle est celle du cylindre de l'outil Forme, en entiers : le centre
/// de chaque case ramené entre −1 et 1 sur chaque axe de la boîte, et la
/// somme des carrés au plus 1. Une boîte d'une case de large est un segment,
/// d'une case en tout un point — comme le rectangle.
pub fn ellipse(a: [i32; 2], b: [i32; 2]) -> Result<Vec<[i32; 2]>, Refus> {
    let cote = |k: usize| (i64::from(a[k]) - i64::from(b[k])).unsigned_abs() + 1;
    let (sx, sz) = (cote(0), cote(1));
    verifier_largeur(sx.max(sz))?;
    let coin = [a[0].min(b[0]), a[1].min(b[1])];
    Ok(placer(coin, &rangees_de_l_ellipse(sx, sz)))
}

/// **Le POLYGONE RÉGULIER de SketchUp** : `cotes` côtés, inscrit dans le
/// cercle de `rayon` autour du centre de `centre`.
///
/// `pas` place le PREMIER sommet, en pas de `90 / cotes` degrés depuis
/// l'est, dans le sens de `Transfo::Rot90` — l'est vers le sud. Les
/// orientations qui comptent tombent toutes sur un pas entier : un sommet
/// sur un axe (pas multiple de `cotes`), ou un côté face à un axe ;
/// [`pas_le_plus_proche`] y ramène la souris. Les cases sont celles dont le
/// centre est dans le polygone, bord compris — calculé en entiers sur des
/// sommets en virgule fixe, donc le reflet d'un sommet est exactement le
/// sommet reflété.
///
/// Le nombre de côtés est ramené entre [`COTES_MIN`] et [`COTES_MAX`].
pub fn polygone(
    centre: [i32; 2],
    rayon: u32,
    cotes: u32,
    pas: i64,
) -> Result<Vec<[i32; 2]>, Refus> {
    verifier_largeur(2 * u64::from(rayon) + 1)?;
    let cotes = cotes.clamp(COTES_MIN, COTES_MAX);
    Ok(placer(centre, &rangees_du_polygone(rayon, cotes, pas)))
}

/// **Le pas qui oriente un polygone vers `(dx, dz)`** : celui dont le
/// premier sommet est le plus proche de cette direction, parmi les
/// orientations SYMÉTRIQUES — un sommet sur un axe, ou un côté face à un
/// axe. Pour un nombre de côtés pair, ce sont les multiples de `180 /
/// cotes` degrés (les pas pairs) ; impair, ceux de `90 / cotes`, parce
/// qu'un côté face à l'est met alors un sommet à l'ouest.
///
/// Sans direction — la souris sur le centre —, un côté face au NORD : le
/// haut d'une vue en plan, et la tour carrée ou octogonale de tout le monde.
/// En entiers : la direction la plus proche est celle dont le produit
/// scalaire est le plus grand, et c'est tout.
pub fn pas_le_plus_proche(cotes: u32, dx: i64, dz: i64) -> i64 {
    let n = i64::from(cotes.clamp(COTES_MIN, COTES_MAX));
    if dx == 0 && dz == 0 {
        // Un côté face au nord (−Z, −90°) : ses deux sommets à −90° ± 180/N,
        // donc le premier à (2 − N) pas de 90/N degrés.
        return 2 - n;
    }
    let (dx, dz) = (i128::from(dx), i128::from(dz));
    let pair = n % 2 == 0;
    (0..4 * n)
        .filter(|k| !pair || k % 2 == 0)
        .max_by_key(|&k| {
            let r = sommet(k, n);
            // À égalité, le plus PETIT pas : `max_by_key` garde le dernier
            // maximum, d'où l'ordre décroissant en second.
            (dx * i128::from(r.cos) + dz * i128::from(r.sin), -k)
        })
        .expect("le pas 0 est toujours candidat")
}

fn verifier_largeur(largeur: u64) -> Result<(), Refus> {
    if largeur > u64::from(COTE_MAX) {
        return Err(Refus::FigureTropGrande {
            largeur,
            plafond: u64::from(COTE_MAX),
        });
    }
    Ok(())
}

/// La rotation du sommet `k` d'un polygone à `n` côtés, `k` en pas de
/// `90 / n` degrés, de 0 à `8 n` : les appelants l'ont déjà ramené à moins
/// de deux tours, et la rotation se réduit d'elle-même au premier.
fn sommet(k: i64, n: i64) -> crate::axe::Rotation {
    Angle::fraction(90 * k, n)
        .expect("un polygone a au moins trois côtés")
        .rotation()
}

/// Les rangées du disque de rayon `r + ½` autour de l'origine. `(r + ½)²`
/// vaut `r² + r + ¼`, qu'aucune somme de carrés entiers n'atteint : il n'y
/// a jamais d'égalité à départager.
fn rangees_du_disque(r: u32) -> Vec<Rangee> {
    let r = u64::from(r);
    let limite = r * r + r;
    (0..=2 * r)
        .map(|k| {
            let dz = k.abs_diff(r);
            let w = (limite - dz * dz).isqrt() as i64;
            (k as i64 - r as i64, -w, w)
        })
        .collect()
}

/// Les rangées de l'ellipse inscrite dans la boîte `sx × sz` de coin
/// l'origine. En `t = 2x + 1 − sx` et `u = 2z + 1 − sz` — le centre de la
/// case ramené en demi-blocs —, la règle `(t/sx)² + (u/sz)² ≤ 1` devient
/// `t²·sz² ≤ sx²·(sz² − u²)`, en entiers. `t` a la parité de `sx − 1` : le
/// plus grand `t` permis se trouve par une racine, puis un cran de moins
/// s'il tombe sur la mauvaise parité. Une rangée peut être vide — le haut
/// d'une ellipse de deux blocs de large et vingt de haut ne contient le
/// centre d'aucune case.
fn rangees_de_l_ellipse(sx: u64, sz: u64) -> Vec<Rangee> {
    let (sx2, sz2) = (sx * sx, sz * sz);
    let mut v = Vec::with_capacity(sz as usize);
    for k in 0..sz {
        let u = (2 * k + 1).abs_diff(sz);
        let mut m = (sx2 * (sz2 - u * u) / sz2).isqrt();
        if (m + sx).is_multiple_of(2) {
            let Some(m1) = m.checked_sub(1) else {
                continue;
            };
            m = m1;
        }
        // `sx − 1 − m` est pair : la rangée commence sur une case, et finit
        // sur son reflet dans la boîte.
        let x0 = (sx - 1 - m) / 2;
        v.push((k as i64, x0 as i64, (sx - 1 - x0) as i64));
    }
    v
}

/// Les rangées du polygone régulier autour de l'origine.
///
/// Les sommets sont en virgule fixe ([`UN`] par bloc). Une rangée `z` coupe
/// chaque arête qui la traverse en une abscisse RATIONNELLE ; ses cases vont
/// du plafond de la plus petite au plancher de la plus grande. Le plafond
/// du minimum est le minimum des plafonds — l'un et l'autre sont croissants
/// —, donc aucune fraction n'a à être comparée à une autre : on ne garde
/// que des entiers.
fn rangees_du_polygone(rayon: u32, cotes: u32, pas: i64) -> Vec<Rangee> {
    let n = i64::from(cotes);
    let r = i128::from(rayon);
    let un = i128::from(UN);
    let sommets: Vec<(i128, i128)> = (0..n)
        .map(|j| {
            let s = sommet(pas.rem_euclid(4 * n) + 4 * j, n);
            (r * i128::from(s.cos), r * i128::from(s.sin))
        })
        .collect();
    let plancher = |a: i128, b: i128| a.div_euclid(b);
    let plafond = |a: i128, b: i128| -(-a).div_euclid(b);
    let zmin = sommets.iter().map(|s| s.1).min().unwrap_or(0);
    let zmax = sommets.iter().map(|s| s.1).max().unwrap_or(0);
    let mut v = Vec::new();
    for dz in plafond(zmin, un)..=plancher(zmax, un) {
        let z = dz * un;
        let (mut x0, mut x1) = (i128::MAX, i128::MIN);
        for (i, &a) in sommets.iter().enumerate() {
            let b = sommets[(i + 1) % sommets.len()];
            if a.1 == b.1 {
                // Une arête horizontale ne coupe la rangée que si elle est
                // DESSUS : ses deux bouts en sont les bornes.
                if a.1 == z {
                    for x in [a.0, b.0] {
                        x0 = x0.min(plafond(x, un));
                        x1 = x1.max(plancher(x, un));
                    }
                }
                continue;
            }
            if z < a.1.min(b.1) || z > a.1.max(b.1) {
                continue;
            }
            // x = a.x + (z − a.z)·(b.x − a.x)/(b.z − a.z), en blocs : le
            // dénominateur porte aussi l'unité, et se rend positif.
            let mut num = a.0 * (b.1 - a.1) + (z - a.1) * (b.0 - a.0);
            let mut den = (b.1 - a.1) * un;
            if den < 0 {
                num = -num;
                den = -den;
            }
            x0 = x0.min(plafond(num, den));
            x1 = x1.max(plancher(num, den));
        }
        if x0 <= x1 {
            v.push((dz as i64, x0 as i64, x1 as i64));
        }
    }
    v
}

/// Les points de la figure, translatés de `origine`.
fn placer(origine: [i32; 2], rangees: &[Rangee]) -> Vec<[i32; 2]> {
    let serrer = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    polygone_des_rangees(rangees)
        .into_iter()
        .map(|[x, z]| {
            [
                serrer(i64::from(origine[0]) + x),
                serrer(i64::from(origine[1]) + z),
            ]
        })
        .collect()
}

/// **Le polygone rectiligne de rangées** — triées, contiguës, chacune
/// chevauchant la suivante, ce que tout convexe d'au moins un bloc donne.
///
/// Il monte le flanc droit, longe la rangée du haut, redescend le flanc
/// gauche et longe celle du bas. Entre deux rangées, la marche passe à
/// l'aplomb du bout de la plus COURTE des deux, et son arête horizontale
/// longe donc la plus LARGE : elle ne passe que par des cases de la figure,
/// et chacune touche le dehors — c'est ce qui fait du contour le bord
/// exact, ni plus ni moins. Les coins qui tombent sur le point d'avant
/// (deux rangées qui finissent au même endroit) partent au dédoublonnage.
fn polygone_des_rangees(rangees: &[Rangee]) -> Vec<[i64; 2]> {
    let (Some(&(z0, l0, r0)), Some(&(zn, ln, _))) = (rangees.first(), rangees.last()) else {
        return Vec::new();
    };
    let mut p = vec![[l0, z0], [r0, z0]];
    for w in rangees.windows(2) {
        let ((z, _, r), (z2, _, r2)) = (w[0], w[1]);
        let x = r.min(r2);
        p.extend([[x, z], [x, z2], [r2, z2]]);
    }
    p.push([ln, zn]);
    for w in rangees.windows(2).rev() {
        let ((z, l, _), (z2, l2, _)) = (w[0], w[1]);
        let x = l.max(l2);
        p.extend([[x, z2], [x, z], [l, z]]);
    }
    simplifier(p)
}

/// Retire les points répétés et ceux qui PROLONGENT une arête — trois
/// points alignés dans le même sens —, en tour fermé. Une pointe, qui
/// revient sur ses pas, reste : c'est l'aller-retour d'une case qui
/// dépasse.
fn simplifier(mut p: Vec<[i64; 2]>) -> Vec<[i64; 2]> {
    loop {
        p.dedup();
        while p.len() > 1 && p.first() == p.last() {
            p.pop();
        }
        let n = p.len();
        let garde: Vec<bool> = (0..n)
            .map(|i| {
                let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
                let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
                let aligne = u[0] * v[1] == u[1] * v[0];
                !(aligne && u[0] * v[0] + u[1] * v[1] > 0)
            })
            .collect();
        if garde.iter().all(|&g| g) {
            return p;
        }
        p = p
            .into_iter()
            .zip(garde)
            .filter_map(|(q, g)| g.then_some(q))
            .collect();
    }
}
