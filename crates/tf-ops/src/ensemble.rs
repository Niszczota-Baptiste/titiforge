//! Un ENSEMBLE de cases : la sélection qui n'est pas une boîte.
//!
//! La baguette magique d'Axiom, son pinceau de sélection, un mur posé sur une
//! polyligne à la Revit, une dalle tracée sur un polygone : rien de ça n'est
//! une boîte, ni une sphère, ni rien qu'une formule décrive. Ce sont des cases,
//! une par une.
//!
//! ## Rangé par SECTIONS, parce que c'est là que le moteur gagne
//!
//! Une section porte 4 096 bits — 512 octets — dans l'ordre YZX du format. Sa
//! couverture se lit alors sans rien calculer : absente, elle est `Dehors` et
//! ne sera même pas décodée ; pleine, elle est `Dedans` et garde l'étage
//! palette ; entre les deux, l'étage bloc lit un bit par case. Le chemin
//! rapide des formes vaut donc pour une sélection QUELCONQUE, sans un étage de
//! plus dans le plan.
//!
//! Les deux autres rangements possibles perdaient chacun une moitié : une liste
//! de positions coûte douze octets par case au lieu d'un bit et une recherche
//! par case au lieu d'un mot ; un prédicat `Fn(x, y, z)` interdit la réponse
//! par section, donc renvoie toute opération à l'étage bloc — le piège que
//! `forme.rs` existe pour éviter.
//!
//! ## Une section vide n'est jamais rangée
//!
//! C'est l'invariant qui rend « absente = `Dehors` » vrai et l'égalité
//! structurelle juste : retirer la dernière case d'une section retire la
//! section. Sans lui, deux ensembles aux mêmes cases ne seraient pas égaux, et
//! une section vide répondrait `Partielle` — l'étage bloc, pour ne rien
//! écrire.

use std::collections::BTreeMap;

use tf_world::coords::{BBox, BlockPos, SectionPos};

use crate::forme::Couverture;

/// Mots de 64 bits par section : 4 096 / 64.
const MOTS: usize = 64;

/// Ce qu'une section coûte à l'ensemble, en octets.
///
/// Les 512 octets de bits sont EXACTS ; le reste — la clé, la boîte, la part
/// d'un nœud de `BTreeMap` — est une ESTIMATION, nommée comme telle. Le
/// chiffre sert de plafond, jamais de mesure.
pub const OCTETS_PAR_SECTION: usize = 512 + 64;

/// Ce qu'un ensemble peut tenir avant qu'on refuse de le faire grandir.
///
/// 64 Mio, soit 116 508 sections — plus de 470 millions de cases si elles
/// étaient pleines. Une sélection interactive n'en approche pas ; un clic de
/// baguette sur la mer, si, et c'est lui que le plafond arrête. En OCTETS et
/// pas en cases, comme la fenêtre de résidence : une case isolée coûte une
/// section entière.
pub const PLAFOND_OCTETS: usize = 64 << 20;

/// Les 4 096 cases d'une section, une par bit, à l'index YZX du format —
/// `i = y*256 + z*16 + x`, le bit `i % 64` du mot `i / 64`.
///
/// Une RANGÉE de seize x tient donc dans seize bits contigus d'un même mot :
/// c'est ce qui rend l'insertion d'une boîte, d'un mur ou d'une rangée de
/// pinceau proportionnelle aux rangées, pas aux cases.
#[derive(Clone, PartialEq, Eq)]
pub struct Bits(pub [u64; MOTS]);

impl Bits {
    pub const VIDE: Bits = Bits([0; MOTS]);
    pub const PLEINE: Bits = Bits([u64::MAX; MOTS]);

    /// La case d'index YZX `i` est-elle dedans ?
    #[inline]
    pub fn get(&self, i: usize) -> bool {
        (self.0[i >> 6] >> (i & 63)) & 1 == 1
    }

    pub fn compte(&self) -> u32 {
        self.0.iter().map(|w| w.count_ones()).sum()
    }

    pub fn est_vide(&self) -> bool {
        self.0.iter().all(|&w| w == 0)
    }

    pub fn est_pleine(&self) -> bool {
        self.0.iter().all(|&w| w == u64::MAX)
    }
}

impl std::fmt::Debug for Bits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bits({} / 4096)", self.compte())
    }
}

/// Le mot qui porte la rangée `(ly, lz)`.
#[inline]
fn mot_de(ly: usize, lz: usize) -> usize {
    ly * 4 + (lz >> 2)
}

/// Le masque des x `x0..=x1` de la rangée `lz`, posé à sa place dans son mot.
#[inline]
fn masque_rangee(lz: usize, x0: usize, x1: usize) -> u64 {
    debug_assert!(x0 <= x1 && x1 < 16, "rangée {x0}..={x1}");
    let n = x1 - x0 + 1;
    let seize = ((1u32 << n) - 1) << x0;
    (seize as u64) << ((lz & 3) * 16)
}

/// Un segment de contour, en coordonnées de COIN : le solide d'une case
/// `(x, y, z)` va de `(x, y, z)` à `(x + 1, y + 1, z + 1)`.
///
/// En `i64` : le coin d'après la case `i32::MAX` n'existe pas en `i32`, et le
/// profil de test fait paniquer un débordement plutôt que de l'enrouler.
pub type Arete = [[i64; 3]; 2];

/// Un ensemble de cases, rangé par sections. Voir le module.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Ensemble {
    sections: BTreeMap<SectionPos, Box<Bits>>,
    /// Le nombre de cases, tenu à chaque écriture — le recompter coûterait un
    /// parcours, et l'interface l'affiche à chaque image.
    cases: u64,
}

impl std::fmt::Debug for Ensemble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ensemble")
            .field("cases", &self.cases)
            .field("sections", &self.sections.len())
            .field("bornes", &self.bornes())
            .finish()
    }
}

impl FromIterator<BlockPos> for Ensemble {
    fn from_iter<I: IntoIterator<Item = BlockPos>>(it: I) -> Ensemble {
        let mut e = Ensemble::new();
        for p in it {
            e.inserer(p);
        }
        e
    }
}

impl Ensemble {
    pub fn new() -> Ensemble {
        Ensemble::default()
    }

    /// Toutes les cases d'une boîte.
    pub fn depuis_boite(b: &BBox) -> Ensemble {
        let mut e = Ensemble::new();
        e.inserer_boite(b);
        e
    }

    pub fn len(&self) -> u64 {
        self.cases
    }

    pub fn is_empty(&self) -> bool {
        self.cases == 0
    }

    pub fn nb_sections(&self) -> usize {
        self.sections.len()
    }

    /// Ce que l'ensemble tient en mémoire — voir [`OCTETS_PAR_SECTION`].
    pub fn octets(&self) -> usize {
        self.sections.len() * OCTETS_PAR_SECTION
    }

    /// Ce que coûterait l'ensemble de toutes les cases d'une boîte, SANS le
    /// construire : c'est la question qu'on pose avant de convertir une
    /// sélection « tout le monde », pas après.
    pub fn octets_d_une_boite(b: &BBox) -> u128 {
        let (a, z) = (b.min.section(), b.max.section());
        let n = |lo: i32, hi: i32| (hi as i64 - lo as i64 + 1) as u128;
        n(a.x, z.x) * n(a.y, z.y) * n(a.z, z.z) * OCTETS_PAR_SECTION as u128
    }

    #[inline]
    pub fn contient(&self, p: BlockPos) -> bool {
        self.sections
            .get(&p.section())
            .is_some_and(|b| b.get(p.local_index()))
    }

    /// Les bits d'une section, s'il y en a. C'est ce que l'étage bloc lit
    /// UNE fois par section partielle, au lieu de chercher la section à
    /// chacune de ses 4 096 cases.
    #[inline]
    pub fn bits(&self, s: SectionPos) -> Option<&Bits> {
        self.sections.get(&s).map(|b| &**b)
    }

    /// Ajoute une case. Rend vrai si elle n'y était pas.
    pub fn inserer(&mut self, p: BlockPos) -> bool {
        let i = p.local_index();
        let b = self
            .sections
            .entry(p.section())
            .or_insert_with(|| Box::new(Bits::VIDE));
        let m = 1u64 << (i & 63);
        let w = &mut b.0[i >> 6];
        if *w & m != 0 {
            return false;
        }
        *w |= m;
        self.cases += 1;
        true
    }

    /// Retire une case. Rend vrai si elle y était. La section qui se vide
    /// part avec elle — l'invariant du module.
    pub fn retirer(&mut self, p: BlockPos) -> bool {
        let s = p.section();
        let Some(b) = self.sections.get_mut(&s) else {
            return false;
        };
        let i = p.local_index();
        let m = 1u64 << (i & 63);
        let w = &mut b.0[i >> 6];
        if *w & m == 0 {
            return false;
        }
        *w &= !m;
        self.cases -= 1;
        if b.est_vide() {
            self.sections.remove(&s);
        }
        true
    }

    /// Une RANGÉE de x, `x0..=x1` bornes incluses, à `(y, z)` : l'unité de
    /// remplissage des pinceaux, des murs et des dalles. Rend le nombre de
    /// cases NEUVES.
    pub fn inserer_rangee(&mut self, y: i32, z: i32, x0: i32, x1: i32) -> u64 {
        if x0 > x1 {
            return 0;
        }
        let (sy, ly) = (y.div_euclid(16), y.rem_euclid(16) as usize);
        let (sz, lz) = (z.div_euclid(16), z.rem_euclid(16) as usize);
        let mot = mot_de(ly, lz);
        let mut neuves = 0u64;
        let mut x = x0;
        loop {
            let sx = x.div_euclid(16);
            // Le dernier x de cette section : `sx * 16 + 15` ne déborde pas,
            // `sx` valant au plus `i32::MAX / 16`.
            let fin = sx * 16 + 15;
            let lx0 = x.rem_euclid(16) as usize;
            let lx1 = if x1 < fin {
                x1.rem_euclid(16) as usize
            } else {
                15
            };
            let m = masque_rangee(lz, lx0, lx1);
            let b = self
                .sections
                .entry(SectionPos::new(sx, sy, sz))
                .or_insert_with(|| Box::new(Bits::VIDE));
            let w = &mut b.0[mot];
            neuves += (m & !*w).count_ones() as u64;
            *w |= m;
            if x1 <= fin {
                break;
            }
            // `fin < x1 <= i32::MAX`, donc `fin + 1` existe.
            x = fin + 1;
        }
        self.cases += neuves;
        neuves
    }

    /// Toutes les cases d'une boîte. Une section entièrement couverte est
    /// posée d'un coup, les autres rangée par rangée. Rend le nombre de cases
    /// NEUVES.
    pub fn inserer_boite(&mut self, b: &BBox) -> u64 {
        let mut neuves = 0u64;
        for s in b.sections() {
            let Some(c) = b.clip_to_section(s) else {
                continue;
            };
            let bits = self
                .sections
                .entry(s)
                .or_insert_with(|| Box::new(Bits::VIDE));
            if c.is_full() {
                neuves += 4096 - bits.compte() as u64;
                **bits = Bits::PLEINE;
                continue;
            }
            for ly in c.y0..=c.y1 {
                for lz in c.z0..=c.z1 {
                    let m = masque_rangee(lz, c.x0, c.x1);
                    let w = &mut bits.0[mot_de(ly, lz)];
                    neuves += (m & !*w).count_ones() as u64;
                    *w |= m;
                }
            }
        }
        self.cases += neuves;
        neuves
    }

    /// **Le même ensemble, décalé de `d`** — ce que devient une sélection en
    /// cases quand on déplace ce qu'elle contient.
    ///
    /// Un décalage multiple de seize sur les trois axes ne fait que renommer
    /// les sections : O(sections). Sinon chaque RANGÉE de x se repose décalée
    /// (`inserer_rangee`), donc le coût suit les rangées et pas les cases — un
    /// mur de cent mille cases en compte quelques milliers.
    pub fn decale(&self, d: [i32; 3]) -> Ensemble {
        if d.iter().all(|k| k.rem_euclid(16) == 0) {
            let s = [d[0] / 16, d[1] / 16, d[2] / 16];
            return Ensemble {
                sections: self
                    .sections
                    .iter()
                    .map(|(p, b)| {
                        (
                            SectionPos::new(p.x + s[0], p.y + s[1], p.z + s[2]),
                            b.clone(),
                        )
                    })
                    .collect(),
                cases: self.cases,
            };
        }
        let mut e = Ensemble::new();
        for (p, b) in &self.sections {
            let o = p.min_block();
            for ly in 0..16usize {
                for lz in 0..16usize {
                    let mut rangee = (b.0[mot_de(ly, lz)] >> ((lz & 3) * 16)) as u16;
                    // Les plages de bits posés de la rangée, l'une après l'autre.
                    while rangee != 0 {
                        let x0 = rangee.trailing_zeros() as i32;
                        let longueur = (rangee >> x0).trailing_ones() as i32;
                        e.inserer_rangee(
                            o.y + ly as i32 + d[1],
                            o.z + lz as i32 + d[2],
                            o.x + x0 + d[0],
                            o.x + x0 + longueur - 1 + d[0],
                        );
                        rangee &= !((((1u32 << longueur) - 1) << x0) as u16);
                    }
                }
            }
        }
        e
    }

    /// L'union : ce qui est dans l'un OU dans l'autre. C'est « ajouter à la
    /// sélection » — Maj + clic dans Axiom.
    pub fn unir(&mut self, o: &Ensemble) {
        for (s, b) in &o.sections {
            match self.sections.get_mut(s) {
                Some(a) => {
                    for k in 0..MOTS {
                        self.cases += (b.0[k] & !a.0[k]).count_ones() as u64;
                        a.0[k] |= b.0[k];
                    }
                }
                None => {
                    self.cases += b.compte() as u64;
                    self.sections.insert(*s, b.clone());
                }
            }
        }
    }

    /// La différence : ce qui est dans celui-ci et PAS dans l'autre. C'est
    /// « retirer de la sélection ».
    pub fn retrancher(&mut self, o: &Ensemble) {
        for (s, b) in &o.sections {
            let videe = match self.sections.get_mut(s) {
                Some(a) => {
                    for k in 0..MOTS {
                        self.cases -= (a.0[k] & b.0[k]).count_ones() as u64;
                        a.0[k] &= !b.0[k];
                    }
                    a.est_vide()
                }
                None => false,
            };
            if videe {
                self.sections.remove(s);
            }
        }
    }

    /// L'intersection : ce qui est dans les DEUX.
    pub fn intersecter(&mut self, o: &Ensemble) {
        let mut cases = 0u64;
        self.sections.retain(|s, a| match o.sections.get(s) {
            Some(b) => {
                for k in 0..MOTS {
                    a.0[k] &= b.0[k];
                }
                let n = a.compte() as u64;
                cases += n;
                n > 0
            }
            None => false,
        });
        self.cases = cases;
    }

    /// Ce que l'ensemble fait d'une section ENTIÈRE, sans rien calculer :
    /// absente, pleine, ou entre les deux.
    #[inline]
    pub fn couverture(&self, s: SectionPos) -> Couverture {
        match self.sections.get(&s) {
            None => Couverture::Dehors,
            Some(b) if b.est_pleine() => Couverture::Dedans,
            Some(_) => Couverture::Partielle,
        }
    }

    /// La même question pour une boîte QUELCONQUE, bornes incluses : on
    /// compte les cases de l'ensemble qui y tombent.
    ///
    /// Le cas qu'appelle `Forme::couverture` — la boîte est exactement une
    /// section — ne compte rien et lit la section. Les autres ne servent
    /// qu'aux formes composées, hors de toute boucle chaude.
    pub fn couverture_boite(&self, lo: [i32; 3], hi: [i32; 3]) -> Couverture {
        let s = SectionPos::new(
            lo[0].div_euclid(16),
            lo[1].div_euclid(16),
            lo[2].div_euclid(16),
        );
        let o = s.min_block();
        if [o.x, o.y, o.z] == lo && [o.x + 15, o.y + 15, o.z + 15] == hi {
            return self.couverture(s);
        }
        let b = BBox::new(
            BlockPos::new(lo[0], lo[1], lo[2]),
            BlockPos::new(hi[0], hi[1], hi[2]),
        );
        let mut n: u128 = 0;
        for (s, bits) in &self.sections {
            let Some(c) = b.clip_to_section(*s) else {
                continue;
            };
            for ly in c.y0..=c.y1 {
                for lz in c.z0..=c.z1 {
                    let m = masque_rangee(lz, c.x0, c.x1);
                    n += (bits.0[mot_de(ly, lz)] & m).count_ones() as u128;
                }
            }
        }
        if n == 0 {
            Couverture::Dehors
        } else if n == b.volume() {
            Couverture::Dedans
        } else {
            Couverture::Partielle
        }
    }

    /// La boîte EXACTE des cases, ou `None` pour l'ensemble vide.
    ///
    /// Calculée sur les bits et non sur les sections : la boîte des sections
    /// arrondirait à seize, et une opération ne paie que sa PORTÉE.
    pub fn bornes(&self) -> Option<BBox> {
        let mut acc: Option<BBox> = None;
        for (s, b) in &self.sections {
            let Some((lo, hi)) = bornes_locales(b) else {
                continue;
            };
            let o = s.min_block();
            let mn = BlockPos::new(o.x + lo[0], o.y + lo[1], o.z + lo[2]);
            let mx = BlockPos::new(o.x + hi[0], o.y + hi[1], o.z + hi[2]);
            match &mut acc {
                None => acc = Some(BBox::new(mn, mx)),
                Some(a) => {
                    a.extend(mn);
                    a.extend(mx);
                }
            }
        }
        acc
    }

    /// Les sections rangées et leurs bits, dans l'ordre des clés.
    pub fn sections(&self) -> impl Iterator<Item = (SectionPos, &Bits)> + '_ {
        self.sections.iter().map(|(s, b)| (*s, &**b))
    }

    /// Les cases, section par section, chacune dans l'ordre YZX.
    ///
    /// Un ordre FIXE, qui ne dépend que du contenu : deux ensembles égaux
    /// rendent la même suite.
    pub fn cases(&self) -> impl Iterator<Item = BlockPos> + '_ {
        self.sections.iter().flat_map(|(s, b)| {
            let o = s.min_block();
            (0..MOTS).flat_map(move |k| {
                let mut w = b.0[k];
                std::iter::from_fn(move || {
                    if w == 0 {
                        return None;
                    }
                    let i = k * 64 + w.trailing_zeros() as usize;
                    w &= w - 1;
                    Some(BlockPos::new(
                        o.x + (i & 15) as i32,
                        o.y + (i >> 8) as i32,
                        o.z + ((i >> 4) & 15) as i32,
                    ))
                })
            })
        })
    }

    /// **Le contour de l'ensemble**, en segments fusionnés — ce que la vue
    /// dessine à la place d'une boîte.
    ///
    /// Une arête de la grille est VUE quand les quatre cases qui l'entourent
    /// ne forment pas un plat : une seule ou trois occupées (un coin, saillant
    /// ou rentrant), ou deux en DIAGONALE. Deux occupées côte à côte posent
    /// l'arête au milieu d'une face plane — la dessiner quadrillerait chaque
    /// mur bloc par bloc et noierait la forme qu'on veut lire.
    ///
    /// Chaque arête n'est jugée qu'UNE fois, par la première case occupée de
    /// son voisinage dans un ordre fixe, sans table de déjà-vus : le contour
    /// d'une baguette de cent mille cases ne doit pas coûter un ensemble de
    /// hachage d'un million d'entrées.
    ///
    /// `plafond` borne le nombre d'arêtes UNITAIRES : au-delà on rend `None`
    /// et l'hôte se rabat sur la boîte. Un contour d'un million de segments
    /// ne se lit plus, et il se paierait à chaque image.
    pub fn aretes(&self, plafond: usize) -> Option<Vec<Arete>> {
        // (axe, coordonnée fixe b, coordonnée fixe c, départ le long de l'axe)
        let mut unites: Vec<(u8, i64, i64, i64)> = Vec::new();
        let mut sonde = Sonde::new(self);
        for p in self.cases() {
            let c = [p.x as i64, p.y as i64, p.z as i64];
            for (axe, (ib, ic)) in AUTRES.iter().copied().enumerate() {
                for db in 0..2i64 {
                    for dc in 0..2i64 {
                        // Le coin de l'arête dans le plan (b, c), et l'état
                        // des quatre cases qui l'entourent, rangées dans
                        // l'ordre (0,0) (1,0) (0,1) (1,1).
                        let (pb, pc) = (c[ib] + db, c[ic] + dc);
                        let mut occ = [false; 4];
                        for (q, o) in occ.iter_mut().enumerate() {
                            let mut v = c;
                            v[ib] = pb - 1 + (q & 1) as i64;
                            v[ic] = pc - 1 + (q >> 1) as i64;
                            *o = sonde.contient(v);
                        }
                        // La case courante est en (1 − db, 1 − dc). Elle ne
                        // juge l'arête que si aucune case occupée ne la
                        // précède dans l'ordre : c'est ce qui la fait juger
                        // une fois et une seule.
                        let moi = (1 - db as usize) + 2 * (1 - dc as usize);
                        if occ[..moi].iter().any(|&o| o) {
                            continue;
                        }
                        if !arete_vue(occ) {
                            continue;
                        }
                        unites.push((axe as u8, pb, pc, c[axe]));
                        if unites.len() > plafond {
                            return None;
                        }
                    }
                }
            }
        }
        unites.sort_unstable();
        let mut sortie = Vec::new();
        let mut i = 0;
        while i < unites.len() {
            let (axe, pb, pc, debut) = unites[i];
            let mut fin = debut;
            let mut j = i + 1;
            while j < unites.len() && unites[j] == (axe, pb, pc, fin + 1) {
                fin += 1;
                j += 1;
            }
            let (ib, ic) = AUTRES[axe as usize];
            let mut a = [0i64; 3];
            a[ib] = pb;
            a[ic] = pc;
            let mut b = a;
            a[axe as usize] = debut;
            b[axe as usize] = fin + 1;
            sortie.push([a, b]);
            i = j;
        }
        Some(sortie)
    }
}

/// Pour chaque axe, les deux autres — ceux qui fixent une arête parallèle à
/// lui.
const AUTRES: [(usize, usize); 3] = [(1, 2), (0, 2), (0, 1)];

/// Une arête est-elle vue, d'après les quatre cases qui l'entourent, rangées
/// (0,0) (1,0) (0,1) (1,1) ? Voir [`Ensemble::aretes`].
fn arete_vue(occ: [bool; 4]) -> bool {
    match occ.iter().filter(|&&o| o).count() {
        1 | 3 => true,
        // En diagonale : (0,0) et (1,1) ensemble, ou (1,0) et (0,1).
        2 => occ[0] == occ[3],
        _ => false,
    }
}

/// Les bornes LOCALES des bits posés d'une section, en `[x, y, z]`.
fn bornes_locales(b: &Bits) -> Option<([i32; 3], [i32; 3])> {
    // x : la réunion des seize bits de chaque rangée.
    let mut xs: u16 = 0;
    let (mut y0, mut y1) = (16i32, -1i32);
    let (mut z0, mut z1) = (16i32, -1i32);
    for (k, &w) in b.0.iter().enumerate() {
        if w == 0 {
            continue;
        }
        xs |= (w | w >> 16 | w >> 32 | w >> 48) as u16;
        let y = (k / 4) as i32;
        y0 = y0.min(y);
        y1 = y1.max(y);
        for j in 0..4 {
            if (w >> (16 * j)) & 0xFFFF != 0 {
                let z = ((k % 4) * 4 + j) as i32;
                z0 = z0.min(z);
                z1 = z1.max(z);
            }
        }
    }
    if xs == 0 {
        return None;
    }
    let x0 = xs.trailing_zeros() as i32;
    let x1 = 15 - xs.leading_zeros() as i32;
    Some(([x0, y0, z0], [x1, y1, z1]))
}

/// Une lecture d'appartenance qui garde la DERNIÈRE section trouvée : les
/// voisines d'une case sont presque toujours dans la même, et chercher la
/// section dans l'arbre à chaque question coûterait l'essentiel du contour.
struct Sonde<'a> {
    e: &'a Ensemble,
    cle: Option<SectionPos>,
    bits: Option<&'a Bits>,
}

impl<'a> Sonde<'a> {
    fn new(e: &'a Ensemble) -> Sonde<'a> {
        Sonde {
            e,
            cle: None,
            bits: None,
        }
    }

    fn contient(&mut self, v: [i64; 3]) -> bool {
        let (Ok(x), Ok(y), Ok(z)) = (
            i32::try_from(v[0]),
            i32::try_from(v[1]),
            i32::try_from(v[2]),
        ) else {
            // Hors de l'espace des cases : rien n'y est.
            return false;
        };
        let p = BlockPos::new(x, y, z);
        let s = p.section();
        if self.cle != Some(s) {
            self.cle = Some(s);
            self.bits = self.e.bits(s);
        }
        self.bits.is_some_and(|b| b.get(p.local_index()))
    }
}
