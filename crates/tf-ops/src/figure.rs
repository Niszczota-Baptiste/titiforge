//! Les FIGURES d'un tracé : le cercle, l'ellipse, le polygone régulier et
//! l'arc de SketchUp, rendus en POINTS que les générateurs de
//! [`crate::trace`] comprennent.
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
//!
//! **L'arc est la seule figure OUVERTE.** Un mur courbe ne revient pas à son
//! départ : l'[`arc`] est un morceau de l'anneau du cercle, en polyligne
//! ouverte. Une surface — dalle, toit, face d'un volume — a besoin d'un tour
//! fermé : le [`secteur`] ferme l'arc par le centre.

use crate::axe::{Angle, UN};
use crate::trace::{self, Refus};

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

/// Le plus petit angle d'un arc, en degrés.
pub const ANGLE_MIN: u32 = 1;

/// Le plus grand : 360°, c'est le cercle, qui a son propre mode.
pub const ANGLE_MAX: u32 = 359;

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

/// **Les SOMMETS du polygone régulier** de [`polygone`], chacun sur la case
/// la plus proche — ce que SUIVRE parcourt (`suivre::Directrice`) : un tracé
/// suit des segments, et le contour en marches de la figure ferait de chaque
/// marche un coin. La moitié s'arrondit LOIN du centre : deux sommets
/// reflétés l'un de l'autre le restent au bloc près, et une tour à pans
/// garde ses symétries.
///
/// Même plafond que la figure, même ramenage du nombre de côtés.
pub fn sommets_du_polygone(
    centre: [i32; 2],
    rayon: u32,
    cotes: u32,
    pas: i64,
) -> Result<Vec<[i32; 2]>, Refus> {
    verifier_largeur(2 * u64::from(rayon) + 1)?;
    let n = i64::from(cotes.clamp(COTES_MIN, COTES_MAX));
    let un = i128::from(UN);
    let decaler = |c: i32, v: i128| {
        let v = v.signum() * ((2 * v.abs() + un) / (2 * un));
        (i64::from(c) + v as i64).clamp(i32::MIN.into(), i32::MAX.into()) as i32
    };
    Ok(sommets_fixes(rayon, n, pas)
        .map(|(x, z)| [decaler(centre[0], x), decaler(centre[1], z)])
        .collect())
}

/// Les sommets du polygone régulier autour de l'origine, en virgule fixe
/// ([`UN`] par bloc) — une seule règle pour ses cases et pour ses sommets.
fn sommets_fixes(rayon: u32, n: i64, pas: i64) -> impl Iterator<Item = (i128, i128)> {
    let r = i128::from(rayon);
    (0..n).map(move |j| {
        let s = sommet(pas.rem_euclid(4 * n) + 4 * j, n);
        (r * i128::from(s.cos), r * i128::from(s.sin))
    })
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

/// **L'ARC de SketchUp** : la part de l'anneau du cercle de `rayon` autour
/// de `centre` qu'embrassent `angle` degrés, centrés sur la direction
/// `huitieme` — en huitièmes de tour depuis l'est, dans le sens de
/// `Transfo::Rot90` : 0 l'est, 2 le sud, 4 l'ouest, 6 le nord, et 8 de
/// nouveau l'est.
///
/// L'anneau est celui que le mur d'un [`cercle`] fermé pose : les cases du
/// disque qui touchent le dehors, même par un coin. L'arc en garde celles
/// dont le centre est dans l'angle, ses deux bords compris, et les rend en
/// polyligne OUVERTE — son premier bout, chaque case où l'anneau tourne,
/// son dernier bout : un mur d'une case posé dessus couvre exactement ces
/// cases, chacune une fois. Le tour de l'anneau voit son angle croître à
/// chaque pas, donc l'angle en garde toujours un seul morceau.
///
/// **Pourquoi huit directions.** Ce sont les seules où l'arc est SYMÉTRIQUE :
/// le disque ne l'est que par ses axes et ses diagonales. Et le milieu de
/// l'arc y tombe toujours sur le centre d'une case de l'anneau — le bout d'un
/// axe, ou la dernière case de la diagonale —, donc un arc n'est jamais vide,
/// même d'un degré. Ses bords tournent par la trigonométrie FIGÉE
/// d'[`Angle`] : un bord et son reflet le sont au bit près.
///
/// L'angle est ramené entre [`ANGLE_MIN`] et [`ANGLE_MAX`].
pub fn arc(
    centre: [i32; 2],
    rayon: u32,
    huitieme: u32,
    angle: u32,
) -> Result<Vec<[i32; 2]>, Refus> {
    verifier_largeur(2 * u64::from(rayon) + 1)?;
    Ok(translater(
        centre,
        &sommets_du_chemin(&cases_de_l_arc(rayon, huitieme, angle)),
    ))
}

/// **Le SECTEUR** — la part de tarte : l'[`arc`] fermé par le centre, ce
/// qu'une surface trace en arc. Le demi-cercle donne le demi-disque, le
/// quart de tour en diagonale le quart de disque d'un coin arrondi, trois
/// quarts la tour qui embrasse un angle de murs.
///
/// **Tourné vers un axe**, ce sont les cases EXACTES du disque dans l'angle,
/// bords compris : `x ≥ |z| · cot(angle / 2)` vers l'est, pour tout angle —
/// chaque rangée d'un tenant, que [`polygone_des_rangees`] borde, puis
/// tournée.
///
/// **Tourné vers une diagonale**, aucune rangée ne tient à coup sûr d'un
/// tenant — au-delà de 270°, l'encoche coupe celles du dessus en deux —, et
/// border l'encoche marche par marche coûterait plus de sommets qu'un
/// élément n'en garde. C'est donc l'arc et ses deux RAYONS : des segments,
/// que la dalle trace « x d'abord » depuis le point d'où chacun part. Le
/// sens du tour est choisi pour que les deux se départagent vers
/// l'INTÉRIEUR ([`secteur_en_diagonale`]) : un rayon est alors le reflet de
/// l'autre au bloc près, et le quart, la moitié et les trois quarts du
/// disque sont exacts dans les quatre diagonales.
pub fn secteur(
    centre: [i32; 2],
    rayon: u32,
    huitieme: u32,
    angle: u32,
) -> Result<Vec<[i32; 2]>, Refus> {
    verifier_largeur(2 * u64::from(rayon) + 1)?;
    let points = if huitieme.is_multiple_of(2) {
        polygone_des_rangees(&rangees_du_secteur_est(rayon, angle))
            .into_iter()
            .map(|p| tourner(p, huitieme / 2))
            .collect()
    } else {
        secteur_en_diagonale(&cases_de_l_arc(rayon, huitieme, angle))
    };
    Ok(translater(centre, &points))
}

/// Le centre, puis l'arc d'une diagonale — dans le sens où ses deux rayons
/// se départagent vers l'INTÉRIEUR.
///
/// Un segment qui passe pile par un coin de case y fait d'abord son pas en
/// x, compté depuis le point d'où il PART ([`trace::ligne_sol`]). Depuis le
/// centre, ce pas tombe du côté du milieu de l'arc si le premier bout de
/// l'arc a ses deux coordonnées de signes opposés ; vers le centre, s'ils
/// sont de même signe. Les deux bouts sont le reflet l'un de l'autre par la
/// diagonale, qui garde le produit `x · z` : un seul sens convient aux deux
/// rayons à la fois, et le voici. Un bout SUR un axe n'a pas de coin à
/// départager — son rayon est droit —, et les deux sens y conviennent.
///
/// Un arc d'une seule case n'a qu'un rayon, et un segment seul ne se
/// départage que d'un côté. Cette case est sur la diagonale — l'arc est
/// symétrique par elle —, donc sa marche depuis le centre tourne à chaque
/// case : ses cases sont ses SOMMETS, et le côté qui referme le polygone la
/// retrace depuis la case. Les deux marches, qui se reflètent ; partie de la
/// case, la marche aurait été l'autre, et le côté qui referme, la première.
fn secteur_en_diagonale(arc: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let (premier, dernier) = (arc[0], arc[arc.len() - 1]);
    if premier == dernier {
        return trace::ligne_sol([0, 0], [premier[0] as i32, premier[1] as i32])
            .into_iter()
            .map(|[x, z]| [i64::from(x), i64::from(z)])
            .collect();
    }
    let mut p = vec![[0, 0]];
    if premier[0] * premier[1] > 0 {
        p.extend(arc.iter().rev());
    } else {
        p.extend(arc);
    }
    simplifier(p)
}

/// **La direction d'arc la plus proche de `(dx, dz)`**, en huitièmes de tour
/// ([`arc`]) ; sans direction — la souris sur le centre —, le NORD, le haut
/// d'une vue en plan.
///
/// Sans un sinus : la frontière entre un axe et sa diagonale est à 22,5°, et
/// `|dz| < tan(22,5°) · |dx|` s'écrit `(|dx| + |dz|)² < 2 dx²` — soit
/// `dz² + 2 |dx| |dz| < dx²` —, puisque `tan(22,5°) = √2 − 1`. Une racine de
/// deux n'est le rapport d'aucun couple d'entiers : aucune souris ne tombe
/// sur la frontière, il n'y a rien à départager.
pub fn huitieme_le_plus_proche(dx: i64, dz: i64) -> u32 {
    let (a, b) = (u128::from(dx.unsigned_abs()), u128::from(dz.unsigned_abs()));
    // `b (2a + b) < a²`. `a` et `b` valent au plus 2⁶³ : le produit tient
    // sous 3 · 2¹²⁶, dans 128 bits.
    let pres_de = |a: u128, b: u128| b * (2 * a + b) < a * a;
    match (dx.signum(), dz.signum()) {
        (0, 0) => 6,
        (1, _) if pres_de(a, b) => 0,
        (-1, _) if pres_de(a, b) => 4,
        (_, 1) if pres_de(b, a) => 2,
        (_, -1) if pres_de(b, a) => 6,
        (1, 1) => 1,
        (-1, 1) => 3,
        (-1, -1) => 5,
        _ => 7,
    }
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
    let un = i128::from(UN);
    let sommets: Vec<(i128, i128)> = sommets_fixes(rayon, i64::from(cotes), pas).collect();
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

/// Les rangées du secteur de `angle` degrés tourné vers l'EST : les cases du
/// disque dont la direction est à au plus `angle / 2` de l'est.
///
/// Une case `(x, z)` y est si et seulement si `x · sin ≥ |z| · cos`, `cos`
/// et `sin` ceux du demi-angle, en virgule fixe — le premier bord de l'arc
/// pour `z ≥ 0`, son reflet au bit près pour `z < 0` ; au-delà de 180°,
/// c'est encore la même inégalité, le cosinus devenu négatif. `sin` est
/// positif : la rangée commence au plafond de `|z| · cos / sin`. Une rangée
/// s'arrête là où le disque s'arrête, et ne fait que rétrécir en s'éloignant
/// de l'axe : elle touche toujours sa voisine.
fn rangees_du_secteur_est(r: u32, angle: u32) -> Vec<Rangee> {
    let demi = Angle::fraction(i64::from(angle.clamp(ANGLE_MIN, ANGLE_MAX)), 2)
        .expect("un dénominateur de deux")
        .rotation();
    let (c, s) = (demi.cos, demi.sin);
    rangees_du_disque(r)
        .into_iter()
        .filter_map(|(z, x0, x1)| {
            let debut = x0.max(-(-c * z.abs()).div_euclid(s));
            (debut <= x1).then_some((z, debut, x1))
        })
        .collect()
}

/// Les cases de l'[`arc`], dans l'ordre du tour de l'anneau.
///
/// Le tour du cercle (`polygone_des_rangees` du disque) va de case en case
/// par les faces, et la direction de chaque case est EN AVANCE sur celle
/// d'avant : le produit vectoriel de deux cases successives est positif, et
/// le tour ne fait qu'une fois le tour. L'arc commence donc à la première
/// case qui passe le premier bord, et s'arrête à la première qui sort de
/// l'angle.
fn cases_de_l_arc(r: u32, huitieme: u32, angle: u32) -> Vec<[i64; 2]> {
    let anneau = cases_du_tour(&polygone_des_rangees(&rangees_du_disque(r)));
    let angle = AngleDArc::nouveau(huitieme, angle);
    let u1 = angle.u1;
    let n = anneau.len();
    // La case qui passe le premier bord : la précédente est strictement
    // derrière lui, celle-ci dessus ou devant. Deux cases successives sont à
    // moins d'un demi-tour l'une de l'autre, donc il n'y en a qu'une.
    let debut = (0..n).find(|&i| {
        let (a, b) = (anneau[(i + n - 1) % n], anneau[i]);
        vectoriel(a, u1) > 0 && vectoriel(u1, b) >= 0
    });
    match debut {
        // Le centre seul, d'un rayon nul, n'a pas de direction.
        None => anneau,
        Some(d) => (0..n)
            .map(|k| anneau[(d + k) % n])
            .take_while(|&p| angle.contient(p))
            .collect(),
    }
}

/// **L'angle d'un arc** : ses deux bords, à `45 · huitième ∓ angle / 2`
/// degrés — en demi-degrés, tout reste entier —, et ce qui est DEDANS.
///
/// Une seule règle pour la figure de l'[`arc`] et pour la directrice qui
/// le SUIT (`suivre::Directrice::Arc`) : la bande d'un profil balayé le
/// long d'un arc se coupe aux deux rayons mêmes où le mur s'arrête.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AngleDArc {
    /// Le premier bord, en virgule fixe : là où l'arc commence.
    pub(crate) u1: [i64; 2],
    u2: [i64; 2],
    /// Plus d'un demi-tour.
    large: bool,
}

impl AngleDArc {
    /// L'angle est ramené entre [`ANGLE_MIN`] et [`ANGLE_MAX`].
    pub(crate) fn nouveau(huitieme: u32, angle: u32) -> AngleDArc {
        let angle = i64::from(angle.clamp(ANGLE_MIN, ANGLE_MAX));
        let bord = |d: i64| {
            let r = Angle::fraction(90 * i64::from(huitieme) + d, 2)
                .expect("un dénominateur de deux")
                .rotation();
            [r.cos, r.sin]
        };
        AngleDArc {
            u1: bord(-angle),
            u2: bord(angle),
            large: angle > 180,
        }
    }

    /// La direction `p` est-elle dans l'angle ? Devant le premier bord ET
    /// derrière le second ; plus d'un demi-tour, l'un OU l'autre — tout sauf
    /// l'intérieur strict de ce qui reste. À 180° pile, les deux bords sont
    /// opposés et les deux formes disent le même demi-plan fermé. En 128
    /// bits : une directrice demande la direction de cases bien plus loin
    /// que les cinq cents blocs d'une figure.
    pub(crate) fn contient(&self, p: [i64; 2]) -> bool {
        let x = |a: [i64; 2], b: [i64; 2]| {
            i128::from(a[0]) * i128::from(b[1]) - i128::from(a[1]) * i128::from(b[0])
        };
        let (apres_u1, avant_u2) = (x(self.u1, p) >= 0, x(p, self.u2) >= 0);
        if self.large {
            apres_u1 || avant_u2
        } else {
            apres_u1 && avant_u2
        }
    }
}

/// Le produit vectoriel de deux vecteurs du plan `(x, z)` : positif quand
/// `b` est EN AVANCE sur `a`, dans le sens de `Rot90` — l'est vers le sud.
/// Une case de cinq cents blocs fois un cosinus de 2³⁰ tient en 40 bits.
fn vectoriel(a: [i64; 2], b: [i64; 2]) -> i64 {
    a[0] * b[1] - a[1] * b[0]
}

/// Les cases d'un polygone rectiligne fermé, dans l'ordre de son tour :
/// chaque arête, de son sommet compris au suivant exclu. Un point seul est sa
/// case.
fn cases_du_tour(p: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let mut v = Vec::new();
    for (i, &a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        let pas = [(b[0] - a[0]).signum(), (b[1] - a[1]).signum()];
        let mut c = a;
        while c != b {
            v.push(c);
            c = [c[0] + pas[0], c[1] + pas[1]];
        }
    }
    if v.is_empty() {
        v.extend(p.first());
    }
    v
}

/// Les sommets d'un chemin de cases reliées par les faces : son premier
/// bout, chaque case où il tourne, son dernier bout.
fn sommets_du_chemin(c: &[[i64; 2]]) -> Vec<[i64; 2]> {
    let pas = |a: [i64; 2], b: [i64; 2]| [b[0] - a[0], b[1] - a[1]];
    let mut v: Vec<[i64; 2]> = c.first().copied().into_iter().collect();
    v.extend(
        c.windows(3)
            .filter(|w| pas(w[0], w[1]) != pas(w[1], w[2]))
            .map(|w| w[1]),
    );
    if c.len() > 1 {
        v.extend(c.last());
    }
    v
}

/// `p` tourné de `quarts` quarts de tour, dans le sens de `Rot90`.
fn tourner([x, z]: [i64; 2], quarts: u32) -> [i64; 2] {
    match quarts % 4 {
        0 => [x, z],
        1 => [-z, x],
        2 => [-x, -z],
        _ => [z, -x],
    }
}

/// Les points de la figure, translatés de `origine`.
fn placer(origine: [i32; 2], rangees: &[Rangee]) -> Vec<[i32; 2]> {
    translater(origine, &polygone_des_rangees(rangees))
}

/// Des points relatifs, translatés de `origine` et serrés dans les `i32`.
fn translater(origine: [i32; 2], points: &[[i64; 2]]) -> Vec<[i32; 2]> {
    let serrer = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    points
        .iter()
        .map(|&[x, z]| {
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
