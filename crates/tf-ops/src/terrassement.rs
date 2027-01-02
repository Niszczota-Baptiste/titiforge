//! **Élever, aplanir, mettre en pente** — les outils de hauteur d'Axiom
//! (*Elevation*, *Flatten*, *Slope*), sur la carte de hauteurs du lissage.
//!
//! Même découpe que `//smooth` (`relief.rs`), pour la même raison : une
//! colonne bouge selon ce qui l'ENTOURE, ce qu'aucune vue de chunk ne voit.
//! Donc une passe de LECTURE (la surface de chaque colonne), un calcul PUR (la
//! hauteur VISÉE de chaque colonne), une écriture à portée `Colonne` qui ne
//! fait qu'appliquer. Ce qui change d'une opération à l'autre est le calcul
//! du milieu, et il se teste sans monter un monde.
//!
//! ## L'emprise et l'atténuation
//!
//! La FORME — le pinceau, un lasso, la sélection — ne dit que QUELLES colonnes
//! bougent : son emprise au sol ([`emprise`]). Chaque colonne bouge d'autant
//! plus qu'elle est loin du BORD de l'emprise : la distance euclidienne EXACTE
//! à la plus proche colonne du dehors ([`distances_au_bord`]), rapportée à la
//! plus grande. L'atténuation dit sur quelle part de cette distance le relief
//! s'adoucit — 0 % : tout bouge d'un bloc, une marche au bord ; 100 % : du
//! bord jusqu'au cœur —, le [`Profil`] dit comment.
//!
//! Une distance au bord plutôt qu'au centre du pinceau, parce qu'un trait
//! n'a pas UN centre : le long d'un trait, une distance au centre ferait une
//! file de bosses ; la distance au bord fait une crête. Et une sélection en
//! lasso s'adoucit selon sa forme, pas selon sa boîte.
//!
//! ## La peau
//!
//! Monter une colonne ne la remplit PAS de son bloc de surface : une fleur
//! deviendrait une tour de fleurs — c'est le défaut connu du lissage, qui ne
//! se recopie pas. La surface monte avec sa PEAU : le bloc du dessus (la
//! fleur, la neige, l'herbe), celui d'en dessous (le bloc d'herbe), et le
//! remplissage vient de la troisième case (la terre). Descendre fait l'inverse
//! : la peau se repose plus bas, l'air prend le reste. Les trois se LISENT
//! dans le monde, colonne par colonne — rien n'est deviné, et une dune de
//! sable reste en sable.
//!
//! ## Ce qu'une colonne doit être pour bouger
//!
//! Elle a un sol DANS la sélection. La lecture monte d'une case au-dessus :
//! une colonne dont le premier bloc plein est plus haut — sous un surplomb,
//! un arbre qui dépasse — n'est pas à nous, et on ne la creuse pas par en
//! dessous. Une colonne sans sol (du vide jusqu'en bas) ne se remplit pas :
//! on n'invente pas de terrain.

use tf_anvil::StateId;
use tf_world::coords::{BBox, BlockPos, ChunkPos};

use crate::colonnes::{Colonnes, Portee};
use crate::forme::{Couverture, Forme};
use crate::plan::{Etage, Operation, Rapport};
use crate::relief::{Carte, SANS_SOL};

/// Comment le poids d'une colonne passe de 0 (au bord) à 1 (au cœur).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profil {
    /// Une pente constante : un cône, une levée.
    Lineaire,
    /// Plat au pied ET au sommet (`3t² − 2t³`) : la colline.
    Doux,
    /// Raide au pied, plat au sommet (un quart de cercle) : le plateau, le dôme.
    Rond,
}

impl Profil {
    pub const TOUS: [Profil; 3] = [Profil::Lineaire, Profil::Doux, Profil::Rond];

    /// Le mot du catalogue — celui de `catalogue::PROFILS`, qui en DÉRIVE.
    pub const fn nom(self) -> &'static str {
        match self {
            Profil::Lineaire => "linéaire",
            Profil::Doux => "doux",
            Profil::Rond => "rond",
        }
    }

    pub fn depuis_nom(n: &str) -> Option<Profil> {
        Profil::TOUS.into_iter().find(|p| p.nom() == n)
    }

    /// Le poids à la fraction `t` du chemin, du bord (0) au cœur (1).
    /// Serrée : au-delà du cœur, tout le poids ; en deçà du bord, aucun.
    pub fn poids(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Profil::Lineaire => t,
            Profil::Doux => t * t * (3.0 - 2.0 * t),
            Profil::Rond => (t * (2.0 - t)).sqrt(),
        }
    }
}

/// Ce qu'on fait des colonnes que la cible ferait aller dans l'autre sens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sens {
    /// Monter ce qui est dessous, descendre ce qui dépasse.
    Niveler,
    /// Monter seulement : on comble, on ne coupe rien — le remblai.
    Remblayer,
    /// Descendre seulement : on coupe, on ne comble rien — le déblai.
    Araser,
}

impl Sens {
    pub const TOUS: [Sens; 3] = [Sens::Niveler, Sens::Remblayer, Sens::Araser];

    pub const fn nom(self) -> &'static str {
        match self {
            Sens::Niveler => "niveler",
            Sens::Remblayer => "remblayer",
            Sens::Araser => "araser",
        }
    }

    pub fn depuis_nom(n: &str) -> Option<Sens> {
        Sens::TOUS.into_iter().find(|s| s.nom() == n)
    }

    /// La hauteur `voulue` d'une colonne qui est à `h`, permise par le sens
    /// — en blocs pour le relief, en fractions de bloc pour le relief en
    /// formes : la même règle.
    pub fn permet<T: Ord>(self, h: T, voulue: T) -> T {
        match self {
            Sens::Niveler => voulue,
            Sens::Remblayer => voulue.max(h),
            Sens::Araser => voulue.min(h),
        }
    }
}

/// La forme d'une pente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormePente {
    /// Une RAMPE : la hauteur suit la projection de la colonne sur la droite
    /// du départ à l'arrivée, et reste celle du bout au-delà.
    Plan,
    /// Un CÔNE : la hauteur suit la distance au départ, jusqu'à celle de
    /// l'arrivée — un pic si le départ est plus haut, un cratère sinon.
    Cone,
}

impl FormePente {
    pub const TOUTES: [FormePente; 2] = [FormePente::Plan, FormePente::Cone];

    pub const fn nom(self) -> &'static str {
        match self {
            FormePente::Plan => "plan",
            FormePente::Cone => "cône",
        }
    }

    pub fn depuis_nom(n: &str) -> Option<FormePente> {
        FormePente::TOUTES.into_iter().find(|f| f.nom() == n)
    }
}

/// Où chaque colonne doit aller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cible {
    /// De tant de blocs : positif monte, négatif descend (*Elevation*).
    Decalage(i32),
    /// À cette hauteur — celle du dessus du bloc de surface (*Flatten*).
    Niveau(i32),
    /// Sur la pente qui joint deux points (*Slope*). Le constructeur refuse
    /// deux points sur la même colonne : la pente n'aurait pas de sens.
    Pente {
        depuis: [i32; 3],
        vers: [i32; 3],
        forme: FormePente,
    },
}

/// Un terrassement : la cible, et comment s'y rendre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Terrassement {
    pub cible: Cible,
    pub sens: Sens,
    /// La part de la distance au bord sur laquelle le relief s'adoucit, de 0
    /// à 100. Serrée à la lecture.
    pub attenuation: u32,
    pub profil: Profil,
}

impl Terrassement {
    /// La hauteur que la cible demande à la colonne `(x, z)` dont la surface
    /// est à `h`, avant l'atténuation.
    ///
    /// La rampe est EXACTE : la projection est une fraction d'entiers,
    /// serrée à `[0, 1]`, arrondie au plus proche (les moitiés s'éloignent de
    /// zéro). Le cône passe par une racine — un flottant correctement arrondi,
    /// donc le même sur toutes les machines.
    pub fn hauteur_visee(&self, x: i32, z: i32, h: i32) -> i64 {
        self.hauteur_visee_en(x, z, h as i64, 1)
    }

    /// [`hauteur_visee`](Self::hauteur_visee) dans une unité de `un` par
    /// bloc : `h` et le résultat en `un`-ièmes de bloc. À `un = 1`, c'est
    /// elle — une seule règle ; à `UN` (`lissage_formes`), la rampe garde
    /// sa fraction au lieu de s'arrondir au bloc, et le relief en formes
    /// l'habille de dalles et d'escaliers.
    pub fn hauteur_visee_en(&self, x: i32, z: i32, h: i64, un: i64) -> i64 {
        match self.cible {
            Cible::Decalage(d) => h + d as i64 * un,
            Cible::Niveau(y) => y as i64 * un,
            Cible::Pente {
                depuis,
                vers,
                forme,
            } => {
                let (a, b) = (depuis, vers);
                let (dx, dz) = (b[0] as i64 - a[0] as i64, b[2] as i64 - a[2] as i64);
                let dy = b[1] as i64 - a[1] as i64;
                let (px, pz) = (x as i64 - a[0] as i64, z as i64 - a[2] as i64);
                let den = dx * dx + dz * dz;
                if den == 0 {
                    // Refusé à la construction ; une valeur sûre si on passait.
                    return a[1] as i64;
                }
                a[1] as i64 * un
                    + match forme {
                        FormePente::Plan => {
                            let num = (px * dx + pz * dz).clamp(0, den);
                            arrondi(num as i128 * dy as i128 * un as i128, den as i128) as i64
                        }
                        FormePente::Cone => {
                            let r = ((px * px + pz * pz) as f64).sqrt();
                            let t = (r / (den as f64).sqrt()).min(1.0);
                            (t * (dy * un) as f64).round() as i64
                        }
                    }
            }
        }
    }

    /// **La carte VISÉE** : pour chaque colonne de l'emprise qui a un sol, la
    /// hauteur où elle doit aller — atténuation, profil et sens compris,
    /// serrée à `[y_bas − 1, y_haut]`. `y_bas − 1` veut dire « tout est parti
    /// dans la sélection » ; au-delà, l'écriture n'aurait de toute façon pas
    /// le droit d'aller. Les autres colonnes restent `SANS_SOL` : rien à y
    /// écrire.
    ///
    /// Pure : `lue` et `dedans` ont la même grille, celle de la sélection.
    pub fn visee(&self, lue: &Carte, dedans: &[bool], bornes: (i32, i32)) -> Carte {
        let hauteurs: Vec<Option<i64>> = lue
            .h
            .iter()
            .map(|&h| (h != SANS_SOL).then_some(h as i64))
            .collect();
        let mut out = Carte::vide(lue.x0, lue.z0, lue.largeur, lue.profondeur);
        let visees = self.visee_en(
            (lue.x0, lue.z0),
            (lue.largeur as usize, lue.profondeur as usize),
            &hauteurs,
            dedans,
            bornes,
            1,
        );
        for (o, v) in out.h.iter_mut().zip(visees) {
            if let Some(v) = v {
                *o = v as i32;
            }
        }
        out
    }

    /// **Le cœur de [`visee`](Self::visee)**, dans une unité de `un` par
    /// bloc : les hauteurs du dessus de chaque colonne (`None` : pas de sol),
    /// en `un`-ièmes de bloc, et ce qu'elles deviennent. À `un = 1` c'est la
    /// carte du relief, au bloc près ; à `UN`, le relief en formes, dont
    /// l'atténuation et la pente gardent leur fraction.
    pub fn visee_en(
        &self,
        (x0, z0): (i32, i32),
        (l, p): (usize, usize),
        hauteurs: &[Option<i64>],
        dedans: &[bool],
        (y_bas, y_haut): (i32, i32),
        un: i64,
    ) -> Vec<Option<i64>> {
        let mut out = vec![None; l * p];
        let d2 = distances_au_bord(dedans, l, p);
        let plus_loin = (d2.iter().copied().max().unwrap_or(0) as f64).sqrt();
        // La distance au BORD d'une colonne : celle de son centre au centre de
        // la plus proche colonne du dehors, moins la demi-case qui les sépare
        // du trait de la limite.
        let fondu = (plus_loin - 0.5).max(0.0) * self.attenuation.min(100) as f64 / 100.0;
        for i in 0..l * p {
            let Some(h) = hauteurs[i] else {
                continue;
            };
            if !dedans[i] {
                continue;
            }
            // Une colonne de l'emprise est à une case au moins du dehors, donc
            // le numérateur vaut un demi au moins. Sans atténuation, `fondu`
            // est nul : le quotient est +∞, et `poids` le serre à 1 — tout le
            // poids partout, une marche au bord.
            let t = ((d2[i] as f64).sqrt() - 0.5) / fondu;
            let w = self.profil.poids(t);
            let (x, z) = (x0 + (i % l) as i32, z0 + (i / l) as i32);
            let ecart = self.hauteur_visee_en(x, z, h, un) - h;
            let voulue = h + (ecart as f64 * w).round() as i64;
            let voulue = voulue.clamp((y_bas as i64 - 1) * un, y_haut as i64 * un);
            out[i] = Some(self.sens.permet(h, voulue));
        }
        out
    }
}

/// `n / d` arrondi au plus proche, les moitiés en s'éloignant de zéro — la
/// règle de `f64::round`, en entiers exacts. `d > 0`.
pub fn arrondi(n: i128, d: i128) -> i128 {
    let (q, r) = (n.div_euclid(d), n.rem_euclid(d));
    // n / d = q + r / d, avec 0 ≤ r < d.
    if 2 * r > d || (2 * r == d && q >= 0) {
        q + 1
    } else {
        q
    }
}

/// L'emprise d'une forme au sol, et ce qu'elle a coûté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emprise {
    /// `z * largeur + x` depuis le coin de la sélection.
    pub dedans: Vec<bool>,
    /// Les cases qu'il a fallu JUGER une par une (`Forme::contient`) : celles
    /// des sections `Partielle`, jusqu'à la première qui tombe dans la forme.
    /// Le chemin rapide se vérifie par ce compte — son résultat est le même
    /// que celui du chemin lent, c'est le but.
    pub cases_jugees: u64,
}

/// **Les colonnes que la forme touche** dans la sélection — son emprise au
/// sol.
///
/// Une colonne en est dès qu'UNE de ses cases entre la sélection est dans la
/// forme. Par SECTION d'abord, comme partout : une section `Dedans` marque
/// ses colonnes d'un coup, une section `Dehors` ne coûte rien, et seules les
/// `Partielle` se demandent case par case.
pub fn emprise(forme: &Forme, sel: &BBox) -> Emprise {
    let (sx, _, sz) = sel.size();
    let l = sx as usize;
    let mut dedans = vec![false; l * sz as usize];
    let mut cases_jugees = 0u64;
    let idx = |x: i32, z: i32| (z - sel.min.z) as usize * l + (x - sel.min.x) as usize;
    for s in sel.sections() {
        let o = s.min_block();
        let (x0, x1) = (o.x.max(sel.min.x), (o.x + 15).min(sel.max.x));
        let (y0, y1) = (o.y.max(sel.min.y), (o.y + 15).min(sel.max.y));
        let (z0, z1) = (o.z.max(sel.min.z), (o.z + 15).min(sel.max.z));
        match forme.couverture(s) {
            Couverture::Dehors => {}
            Couverture::Dedans => {
                for z in z0..=z1 {
                    dedans[idx(x0, z)..=idx(x1, z)].fill(true);
                }
            }
            Couverture::Partielle => {
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        if (y0..=y1).any(|y| {
                            cases_jugees += 1;
                            forme.contient(x, y, z)
                        }) {
                            dedans[idx(x, z)] = true;
                        }
                    }
                }
            }
        }
    }
    Emprise {
        dedans,
        cases_jugees,
    }
}

/// **Le carré de la distance de chaque colonne de l'emprise à la plus
/// proche colonne du DEHORS**, zéro dehors — hors de la grille compris : la
/// sélection s'arrête là, ce qui est au-delà ne bouge pas.
///
/// Exacte et en entiers : deux passes de l'enveloppe inférieure de
/// paraboles (Felzenszwalb et Huttenlocher), une par axe, sur une grille
/// bordée d'une rangée de dehors. Linéaire en nombre de colonnes : un trait
/// de pinceau comme une sélection de mille blocs de côté. Croisée à la
/// recherche exhaustive dans les tests.
pub fn distances_au_bord(dedans: &[bool], largeur: usize, profondeur: usize) -> Vec<u64> {
    assert_eq!(dedans.len(), largeur * profondeur);
    let (lb, pb) = (largeur + 2, profondeur + 2);
    // Passe 1, le long de x, sur chaque rangée de la grille BORDÉE : la
    // distance au plus proche dehors de la même rangée.
    // Chaque rangée a ses deux bouts dehors : l'enveloppe a toujours une
    // parabole.
    let mut g = vec![0i64; lb * pb];
    let mut f = vec![None; lb];
    for zb in 0..pb {
        for (xb, v) in f.iter_mut().enumerate() {
            let interieur = zb >= 1 && zb <= profondeur && xb >= 1 && xb <= largeur;
            let plein = interieur && dedans[(zb - 1) * largeur + (xb - 1)];
            *v = if plein { None } else { Some(0) };
        }
        enveloppe(&f, &mut g[zb * lb..(zb + 1) * lb]);
    }
    // Passe 2, le long de z, sur les résultats de la première.
    let mut f = vec![None; pb];
    let mut d = vec![0i64; pb];
    let mut out = vec![0u64; largeur * profondeur];
    for xb in 1..=largeur {
        for (zb, v) in f.iter_mut().enumerate() {
            *v = Some(g[zb * lb + xb]);
        }
        enveloppe(&f, &mut d);
        for zb in 1..=profondeur {
            out[(zb - 1) * largeur + (xb - 1)] = d[zb] as u64;
        }
    }
    out
}

/// `d[q] = min_p ((q − p)² + f[p])` sur les `p` où `f` est connu — en une
/// passe, par l'enveloppe inférieure des paraboles posées en chaque `p`.
/// Les frontières entre paraboles sont des FRACTIONS gardées exactes
/// (numérateur, dénominateur positif) : aucune comparaison de flottants.
/// Un `f` au moins doit être connu.
fn enveloppe(f: &[Option<i64>], d: &mut [i64]) {
    // Les paraboles de l'enveloppe, et la frontière GAUCHE de chacune —
    // `None` pour −∞.
    let mut v: Vec<usize> = Vec::with_capacity(f.len());
    let mut z: Vec<Option<(i128, i128)>> = Vec::with_capacity(f.len());
    for (q, fq) in f.iter().enumerate() {
        let Some(fq) = *fq else { continue };
        loop {
            let Some(&p) = v.last() else {
                v.push(q);
                z.push(None);
                break;
            };
            let fp = f[p].expect("seules les paraboles connues entrent");
            let (qi, pi) = (q as i128, p as i128);
            // Là où les paraboles de p et de q se croisent.
            let num = (fq as i128 + qi * qi) - (fp as i128 + pi * pi);
            let den = 2 * (qi - pi);
            let masquee = match z.last().copied().flatten() {
                // s ≤ frontière gauche de p : p ne gagne nulle part.
                Some((zn, zd)) => num * zd <= zn * den,
                None => false,
            };
            if masquee {
                v.pop();
                z.pop();
                continue;
            }
            v.push(q);
            z.push(Some((num, den)));
            break;
        }
    }
    let mut k = 0;
    for (q, dq) in d.iter_mut().enumerate() {
        let qi = q as i128;
        // On passe à la parabole suivante tant que sa frontière est avant q.
        while k + 1 < v.len() {
            let (zn, zd) = z[k + 1].expect("seule la première frontière est −∞");
            if zn < qi * zd {
                k += 1;
            } else {
                break;
            }
        }
        let p = v[k] as i64;
        let ecart = q as i64 - p;
        *dq = ecart * ecart + f[v[k]].expect("connue");
    }
}

/// La boîte que l'écriture visite : les colonnes qui CHANGENT, et de la plus
/// basse des deux hauteurs moins deux cases (la peau se lit deux cases sous
/// la surface) à la plus haute — sans descendre sous la sélection. `None` :
/// rien ne change, l'opération n'a rien à écrire.
///
/// `visee` vient de [`Terrassement::visee`] sur `lue` : une colonne sans sol
/// n'y a pas de cible, et rien n'y dépasse le haut de la sélection.
///
/// L'opération ne paie que sa PORTÉE : un trait de pinceau sur une
/// sélection de tout un monde ne décode que les chunks qu'il touche.
pub fn boite_d_ecriture(lue: &Carte, visee: &Carte, sel: &BBox) -> Option<BBox> {
    let mut b: Option<BBox> = None;
    let l = lue.largeur as usize;
    for (i, (&h, &t)) in lue.h.iter().zip(&visee.h).enumerate() {
        if t == SANS_SOL || h == t {
            continue;
        }
        let (x, z) = (lue.x0 + (i % l) as i32, lue.z0 + (i / l) as i32);
        let bas = (h.min(t) - 2).max(sel.min.y);
        let haut = h.max(t);
        for p in [BlockPos::new(x, bas, z), BlockPos::new(x, haut, z)] {
            match b.as_mut() {
                Some(b) => b.extend(p),
                None => b = Some(BBox::single(p)),
            }
        }
    }
    b
}

/// **Applique une carte visée**, colonne par colonne. La lecture a dit où
/// est la surface (`lue`), le calcul où elle doit aller (`visee`) ; ici on ne
/// décide plus rien.
pub struct Remodelage<'a> {
    pub lue: &'a Carte,
    pub visee: &'a Carte,
    /// Ce qui n'est pas du sol : les trois airs du jeu. Une peau se lit en
    /// sautant ce qui n'en est pas — `cave_air` sous la surface ne doit pas
    /// devenir le remplissage d'une colline.
    pub airs: [StateId; 3],
    /// Ce qu'on pose en descendant.
    pub vide: StateId,
    pub compter: bool,
}

impl Operation for Remodelage<'_> {
    fn appliquer(
        &self,
        _s: &mut tf_anvil::Section,
        _sel: &BBox,
        _p: tf_world::coords::SectionPos,
    ) -> Rapport {
        unreachable!("le terrassement travaille par colonne")
    }

    fn compte(&self) -> bool {
        self.compter
    }

    fn portee(&self) -> Portee {
        Portee::Colonne
    }

    /// `sel` est la boîte d'écriture ([`boite_d_ecriture`]) : elle couvre
    /// toutes les colonnes qui changent, et ne descend sous la sélection que
    /// là où une colonne ne lit et n'écrit rien de plus bas. Les colonnes de
    /// la carte hors de la boîte ne changent pas, celles du chunk hors de la
    /// carte n'y ont pas de hauteur ; et la vue rend `None` (lire) ou `false`
    /// (écrire) hors de ses sections.
    fn appliquer_colonnes(&self, c: &mut Colonnes, sel: &BBox, chunk: ChunkPos) -> Rapport {
        // On ne lit ni n'écrit sous la sélection : la vue couvre des sections
        // ENTIÈRES, et lire au-delà ferait dépendre la peau d'une colonne de
        // l'alignement de la sélection sur seize. Rien ne monte au-dessus :
        // la carte visée y est serrée.
        let y0 = sel.min.y;
        let (cx, cz) = (chunk.x * 16, chunk.z * 16);
        let mut ecrits = 0u64;
        let mut bornes: Option<BBox> = None;
        for lz in 0..16usize {
            for lx in 0..16usize {
                let (wx, wz) = (cx + lx as i32, cz + lz as i32);
                let (Some(h), Some(t)) = (self.lue.get(wx, wz), self.visee.get(wx, wz)) else {
                    continue;
                };
                let monte = match t.cmp(&h) {
                    std::cmp::Ordering::Equal => continue,
                    std::cmp::Ordering::Greater => true,
                    std::cmp::Ordering::Less => false,
                };
                let plein = |y: i32| -> Option<StateId> {
                    if y < y0 {
                        return None;
                    }
                    c.get(lx, y, lz).filter(|id| !self.airs.contains(id))
                };
                // La surface que la lecture a vue doit être là : sinon la
                // carte et le monde ne parlent plus de la même chose, et on
                // n'écrit rien plutôt que d'inventer.
                let Some(dessus) = plein(h) else {
                    continue;
                };
                // Une case d'air sous la surface (une grotte, un surplomb) ne
                // fait pas une peau : on prend la suivante, et la surface
                // elle-même seulement faute de tout.
                let (sous, bas) = (plein(h - 1), plein(h - 2));
                let dessous = sous.or(bas).unwrap_or(dessus);
                let remplissage = bas.or(sous).unwrap_or(dessus);
                let mut poser = |y: i32, id: StateId, c: &mut Colonnes| {
                    if y < y0 {
                        return;
                    }
                    if c.set(lx, y, lz, id) {
                        ecrits += 1;
                        let p = BlockPos::new(wx, y, wz);
                        match bornes.as_mut() {
                            Some(b) => b.extend(p),
                            None => bornes = Some(BBox::single(p)),
                        }
                    }
                };
                if monte {
                    // Monter : la peau va en haut, le remplissage dessous —
                    // la case sous l'ancienne surface comprise, qui n'est
                    // plus une peau.
                    for y in (h - 1)..=t {
                        let id = if y == t {
                            dessus
                        } else if y == t - 1 {
                            dessous
                        } else {
                            remplissage
                        };
                        poser(y, id, c);
                    }
                } else {
                    // Descendre : l'air au-dessus, la peau reposée plus bas.
                    for y in (t + 1)..=h {
                        poser(y, self.vide, c);
                    }
                    poser(t, dessus, c);
                    poser(t - 1, dessous, c);
                }
            }
        }
        Rapport {
            etage: if ecrits == 0 {
                Etage::Rien
            } else {
                Etage::Bloc
            },
            // La jonction ne le lit que si `compte()` l'a demandé.
            blocs: Some(ecrits),
            bornes,
        }
    }
}
