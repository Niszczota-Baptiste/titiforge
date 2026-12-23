//! Les TRACÉS — pinceau, mur, dalle.
//!
//! Chaque générateur se croise à une référence LENTE écrite autrement : la
//! définition d'une pointe case par case, l'union des carrés d'un mur carré
//! par carré, l'intérieur d'un polygone point par point. Ce que les
//! générateurs ont d'astucieux (des rangées au lieu de cases, une rangée par
//! `z` au lieu d'une par carré, une table d'arêtes actives) n'apparaît que
//! d'un côté.

use std::collections::BTreeSet;

use tf_ops::ensemble::Ensemble;
use tf_ops::trace::{
    colonnes_de_poteaux, dalle, etalement, ligne3, ligne_sol, mur, pinceau, poteaux, Pointe, Refus,
    Trace, Trait, EPAISSEUR_MAX, LONGUEUR_MAX, SAUT_MAX,
};
use tf_world::coords::{BBox, BlockPos};

struct Graine(u64);

impl Graine {
    fn suivant(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn entre(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.suivant() % (hi - lo + 1) as u64) as i32
    }
}

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn cases(e: &Ensemble) -> BTreeSet<(i32, i32, i32)> {
    e.cases().map(|c| (c.x, c.y, c.z)).collect()
}

/// La définition d'une pointe, case par case — sans demi-largeur ni racine.
fn dans_la_pointe(pointe: Pointe, r: i64, d: [i64; 3]) -> bool {
    let [x, y, z] = d;
    match pointe {
        Pointe::Cube => x.abs() <= r && y.abs() <= r && z.abs() <= r,
        Pointe::Octaedre => x.abs() + y.abs() + z.abs() <= r,
        // (r + ½)² = r² + r + ¼, et le membre de gauche est entier.
        Pointe::Sphere => 4 * (x * x + y * y + z * z) <= 4 * r * r + 4 * r + 1,
    }
}

// ─── Le pinceau ──────────────────────────────────────────────────────────

#[test]
fn chaque_pointe_suit_sa_definition_case_par_case() {
    let centre = p(-7, 30, 13);
    for pointe in Pointe::TOUTES {
        for r in 0..=7u32 {
            let e = pinceau(&[centre], r, pointe);
            let ri = r as i64;
            let mut attendu = BTreeSet::new();
            for dy in -ri..=ri {
                for dz in -ri..=ri {
                    for dx in -ri..=ri {
                        if dans_la_pointe(pointe, ri, [dx, dy, dz]) {
                            attendu.insert((
                                centre.x + dx as i32,
                                centre.y + dy as i32,
                                centre.z + dz as i32,
                            ));
                        }
                        assert_eq!(
                            pointe.contient(r, dx, dy, dz),
                            dans_la_pointe(pointe, ri, [dx, dy, dz]),
                            "{} r={r} ({dx},{dy},{dz})",
                            pointe.nom()
                        );
                    }
                }
            }
            assert_eq!(cases(&e), attendu, "{} de rayon {r}", pointe.nom());
            assert_eq!(e.len(), attendu.len() as u64);
        }
    }
}

#[test]
fn les_chiffres_de_la_documentation_sont_ceux_du_code() {
    // « Une sphère de pinceau de rayon 8 fait 2 553 cases mais 225 rangées. »
    let e = pinceau(&[p(0, 0, 0)], 8, Pointe::Sphere);
    assert_eq!(e.len(), 2553);
    let rangees: BTreeSet<(i32, i32)> = e.cases().map(|c| (c.y, c.z)).collect();
    assert_eq!(rangees.len(), 225);
    // Rayon effectif r + ½ : un pinceau de rayon 2 fait cinq blocs de large.
    let b = pinceau(&[p(0, 0, 0)], 2, Pointe::Sphere).bornes().unwrap();
    assert_eq!(b.size(), (5, 5, 5));
}

#[test]
fn une_ligne_3d_va_d_un_bout_a_l_autre_case_par_case() {
    let mut g = Graine(0x005e_ed11);
    for _ in 0..300 {
        let a = p(g.entre(-40, 40), g.entre(-40, 40), g.entre(-40, 40));
        let b = p(g.entre(-40, 40), g.entre(-40, 40), g.entre(-40, 40));
        let l = ligne3(a, b);
        assert_eq!(l.first(), Some(&a));
        assert_eq!(l.last(), Some(&b));
        let n = (b.x - a.x)
            .abs()
            .max((b.y - a.y).abs())
            .max((b.z - a.z).abs());
        assert_eq!(l.len(), n as usize + 1, "une case par pas sur l'axe long");
        for w in l.windows(2) {
            let d = [w[1].x - w[0].x, w[1].y - w[0].y, w[1].z - w[0].z];
            assert!(
                d.iter().all(|v| v.abs() <= 1),
                "un saut dans la ligne : {d:?}"
            );
        }
        // Chaque case est à un demi-bloc au plus de la VRAIE droite, sur
        // chaque axe : |c − (a + d·t/n)| ≤ ½, soit |2n(c − a) − 2·d·t| ≤ n.
        let d = [(b.x - a.x) as i64, (b.y - a.y) as i64, (b.z - a.z) as i64];
        let (a3, n) = ([a.x as i64, a.y as i64, a.z as i64], n as i64);
        for (t, c) in l.iter().enumerate() {
            let c3 = [c.x as i64, c.y as i64, c.z as i64];
            for k in 0..3 {
                let ecart = (2 * n * (c3[k] - a3[k]) - 2 * d[k] * t as i64).abs();
                assert!(
                    ecart <= n.max(1),
                    "{a:?} → {b:?}, pas {t} : la case {c:?} s'écarte"
                );
            }
        }
    }
    // Au bout de l'espace des cases, rien ne déborde.
    let l = ligne3(p(i32::MIN, 0, i32::MIN), p(i32::MIN + 3, 1, i32::MIN + 2));
    assert_eq!(l.last(), Some(&p(i32::MIN + 3, 1, i32::MIN + 2)));
}

#[test]
fn un_trait_relie_ses_positions_et_pas_les_sauts() {
    // Rayon 0 : le trait est exactement la ligne.
    let (a, b) = (p(0, 0, 0), p(10, 3, -4));
    assert_eq!(
        cases(&pinceau(&[a, b], 0, Pointe::Sphere)),
        ligne3(a, b).iter().map(|c| (c.x, c.y, c.z)).collect()
    );
    // Juste au seuil, on relie ; juste au-delà, deux taches.
    let s = SAUT_MAX;
    assert_eq!(
        pinceau(&[p(0, 0, 0), p(s, 0, 0)], 0, Pointe::Cube).len(),
        s as u64 + 1
    );
    assert_eq!(
        pinceau(&[p(0, 0, 0), p(s + 1, 0, 0)], 0, Pointe::Cube).len(),
        2
    );
    // Le saut se mesure sur l'axe le PLUS LONG, pas en somme.
    assert_eq!(
        pinceau(&[p(0, 0, 0), p(s, s, s)], 0, Pointe::Cube).len(),
        s as u64 + 1
    );
}

#[test]
fn un_trait_ne_depend_que_de_ses_positions() {
    let mut g = Graine(0xb055e);
    let points: Vec<BlockPos> = (0..40)
        .map(|_| p(g.entre(-30, 30), g.entre(-10, 10), g.entre(-30, 30)))
        .collect();
    let mut t = Trait::new(3, Pointe::Sphere);
    let mut neuves = 0;
    for &q in &points {
        neuves += t.ajouter(q);
        // Répéter une position ne change rien.
        assert_eq!(t.ajouter(q), 0);
    }
    assert_eq!(neuves, t.cases().len(), "chaque case comptée une fois");
    let d_un_coup = pinceau(&points, 3, Pointe::Sphere);
    assert_eq!(t.cases(), &d_un_coup);
    // Le trait est l'union des empreintes posées sur ses lignes : chaque
    // case de chaque ligne reliée porte son empreinte entière.
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ecart = (b.x - a.x)
            .abs()
            .max((b.y - a.y).abs())
            .max((b.z - a.z).abs());
        if ecart > SAUT_MAX {
            continue;
        }
        for c in ligne3(a, b) {
            assert!(d_un_coup.contient(c), "le centre {c:?} manque");
            assert!(d_un_coup.contient(p(c.x + 3, c.y, c.z)));
        }
    }
}

#[test]
fn un_trait_plein_s_arrete_et_le_dit() {
    // Huit sections de plafond : une empreinte de rayon 2 en réserve huit
    // au pire, donc une seule passe.
    let plafond = 8 * tf_ops::ensemble::OCTETS_PAR_SECTION;
    let mut t = Trait::avec_plafond(2, Pointe::Cube, plafond);
    assert!(t.ajouter(p(0, 0, 0)) > 0);
    assert!(!t.plein());
    // Loin, hors de portée de liaison : il faudrait de nouvelles sections.
    assert_eq!(t.ajouter(p(1000, 0, 0)), 0);
    assert!(t.plein(), "le trait doit DIRE qu'il s'est arrêté");
    assert_eq!(t.ajouter(p(2000, 0, 0)), 0, "plein, il le reste");
    assert!(t.cases().octets() <= plafond);
}

#[test]
fn un_trait_ne_depasse_jamais_son_plafond() {
    // Le plafond se vérifie AVANT d'insérer, sur le pire cas d'une empreinte.
    // Un plafond qui n'est pas un multiple de ce pire cas laisse de la place
    // à une empreinte plus petite que lui : c'est là qu'une vérification trop
    // lâche (une section au lieu du pire cas) passerait par-dessus.
    let s = tf_ops::ensemble::OCTETS_PAR_SECTION;
    for rayon in [0u32, 2, 7, 8, 20] {
        for sections in [1usize, 8, 9, 10, 27, 28, 64, 65, 100] {
            let plafond = sections * s;
            let mut t = Trait::avec_plafond(rayon, Pointe::Cube, plafond);
            for k in 0..200 {
                // Loin les unes des autres : aucune liaison, et chaque
                // empreinte demande des sections neuves.
                t.ajouter(p(k * 1000, (k % 7) * 5, -(k % 3) * 9));
                assert!(
                    t.cases().octets() <= plafond,
                    "rayon {rayon}, plafond {sections} sections : {} octets à la position {k}",
                    t.cases().octets()
                );
            }
            assert!(
                t.plein(),
                "rayon {rayon}, {sections} sections : jamais plein"
            );
            if sections >= 64 {
                assert!(
                    !t.cases().is_empty(),
                    "un plafond large accepte la première"
                );
            }
        }
    }
}

// ─── La ligne au sol ─────────────────────────────────────────────────────

/// Le segment de centre à centre coupe-t-il le carré FERMÉ de la case ? En
/// entiers, coordonnées doublées : centres en `2a`, carré `[2x − 1, 2x + 1]`.
fn segment_touche(a: [i32; 2], b: [i32; 2], c: [i32; 2]) -> bool {
    // L'intervalle de t ∈ [0, 1] où l'axe k est dans le carré, en fractions
    // `(num, den)`, `den > 0`.
    let mut lo = (0i64, 1i64);
    let mut hi = (1i64, 1i64);
    for k in 0..2 {
        let (p0, d) = (2 * a[k] as i64, 2 * (b[k] as i64 - a[k] as i64));
        let (m0, m1) = (2 * c[k] as i64 - 1, 2 * c[k] as i64 + 1);
        if d == 0 {
            if p0 < m0 || p0 > m1 {
                return false;
            }
            continue;
        }
        // p0 + t·d ∈ [m0, m1]
        let (t0, t1) = if d > 0 {
            ((m0 - p0, d), (m1 - p0, d))
        } else {
            ((p0 - m1, -d), (p0 - m0, -d))
        };
        let plus_grand = |u: (i64, i64), v: (i64, i64)| u.0 * v.1 > v.0 * u.1;
        if plus_grand(t0, lo) {
            lo = t0;
        }
        if plus_grand(hi, t1) {
            hi = t1;
        }
    }
    lo.0 * hi.1 <= hi.0 * lo.1
}

#[test]
fn une_ligne_au_sol_est_reliee_par_les_faces_et_exacte() {
    let mut g = Graine(0x501);
    for _ in 0..400 {
        let a = [g.entre(-40, 40), g.entre(-40, 40)];
        let b = [g.entre(-40, 40), g.entre(-40, 40)];
        let l = ligne_sol(a, b);
        assert_eq!(l.first(), Some(&a));
        assert_eq!(l.last(), Some(&b));
        assert_eq!(
            l.len() as i32,
            (b[0] - a[0]).abs() + (b[1] - a[1]).abs() + 1,
            "un pas par axe, jamais les deux"
        );
        for w in l.windows(2) {
            let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            assert_eq!(dx.abs() + dz.abs(), 1, "relié par une FACE");
            // Monotone : toujours vers b.
            assert!(dx == 0 || dx.signum() == (b[0] - a[0]).signum());
            assert!(dz == 0 || dz.signum() == (b[1] - a[1]).signum());
        }
        for &c in &l {
            assert!(
                segment_touche(a, b, c),
                "{c:?} n'est pas traversée par {a:?} → {b:?}"
            );
        }
    }
}

#[test]
fn a_egalite_la_ligne_au_sol_prend_x_d_abord() {
    // Le segment passe pile par les coins : x, puis z, à chaque fois.
    assert_eq!(
        ligne_sol([0, 0], [2, 2]),
        vec![[0, 0], [1, 0], [1, 1], [2, 1], [2, 2]]
    );
    assert_eq!(
        ligne_sol([0, 0], [-2, -2]),
        vec![[0, 0], [-1, 0], [-1, -1], [-2, -1], [-2, -2]]
    );
}

// ─── Le mur ──────────────────────────────────────────────────────────────

/// L'emprise d'un mur, carré par carré : la référence que la rangée par `z`
/// doit égaler.
fn emprise_lente(points: &[[i32; 2]], ferme: bool, epaisseur: u32) -> BTreeSet<(i32, i32)> {
    let (lo, hi) = etalement(epaisseur);
    let mut segs: Vec<([i32; 2], [i32; 2])> = points.windows(2).map(|w| (w[0], w[1])).collect();
    if points.len() == 1 {
        segs.push((points[0], points[0]));
    }
    if ferme && points.len() > 2 {
        segs.push((points[points.len() - 1], points[0]));
    }
    let mut s = BTreeSet::new();
    for (a, b) in segs {
        for [x, z] in ligne_sol(a, b) {
            for dz in lo..=hi {
                for dx in lo..=hi {
                    s.insert((x + dx, z + dz));
                }
            }
        }
    }
    s
}

fn sol(t: &Trace) -> BTreeSet<(i32, i32)> {
    let mut s = BTreeSet::new();
    for &(z, x0, x1) in t.rangees() {
        for x in x0..=x1 {
            s.insert((x, z));
        }
    }
    s
}

#[test]
fn un_mur_droit_compte_ses_cases() {
    let t = mur(&[[0, 0], [9, 0]], false, 64, 5, 1).unwrap();
    assert_eq!(t.cases(), 50);
    assert_eq!(
        t.bornes(),
        Some(BBox::new(BlockPos::new(0, 64, 0), BlockPos::new(9, 68, 0)))
    );
    let e = t.construire();
    assert_eq!(e.len(), 50);
    assert!(e.contient(p(0, 64, 0)) && e.contient(p(9, 68, 0)));
    assert!(!e.contient(p(0, 63, 0)), "le mur commence SUR le niveau");
    assert!(!e.contient(p(0, 69, 0)));
}

#[test]
fn une_epaisseur_s_etale_et_deborde_aux_bouts() {
    // Paire : un bloc de plus du côté positif.
    assert_eq!(etalement(1), (0, 0));
    assert_eq!(etalement(2), (0, 1));
    assert_eq!(etalement(3), (-1, 1));
    assert_eq!(etalement(4), (-1, 2));
    assert_eq!(etalement(0), (0, 0), "une épaisseur nulle vaut un bloc");
    assert_eq!(etalement(10_000), etalement(EPAISSEUR_MAX), "serrée");
    let t = mur(&[[0, 0], [9, 0]], false, 0, 1, 3).unwrap();
    assert_eq!(
        t.bornes(),
        Some(BBox::new(BlockPos::new(-1, 0, -1), BlockPos::new(10, 0, 1)))
    );
    assert_eq!(t.cases(), 12 * 3);
}

#[test]
fn une_piece_fermee_a_quatre_cotes_et_un_muret_trois() {
    let coins = [[0, 0], [9, 0], [9, 6], [0, 6]];
    let piece = mur(&coins, true, 0, 1, 1).unwrap();
    assert_eq!(piece.cases(), 2 * (10 + 7) - 4);
    let muret = mur(&coins, false, 0, 1, 1).unwrap();
    assert_eq!(
        muret.cases(),
        piece.cases() - 5,
        "le côté de fermeture en moins"
    );
    // Un seul point : un poteau.
    let poteau = mur(&[[5, 5]], true, 10, 4, 3).unwrap();
    assert_eq!(poteau.cases(), 3 * 3 * 4);
    // Rien à poser.
    assert!(mur(&coins, true, 0, 0, 1).unwrap().est_vide());
    assert!(mur(&[], true, 0, 5, 1).unwrap().est_vide());
}

#[test]
fn l_emprise_d_un_mur_est_l_union_de_ses_carres() {
    let mut g = Graine(0x3a2);
    for essai in 0..250 {
        let n = g.entre(1, 6) as usize;
        let points: Vec<[i32; 2]> = (0..n)
            .map(|_| [g.entre(-40, 40), g.entre(-40, 40)])
            .collect();
        let ferme = essai % 2 == 0;
        let e = g.entre(1, 7) as u32;
        let t = mur(&points, ferme, -3, 2, e).unwrap();
        assert_eq!(
            sol(&t),
            emprise_lente(&points, ferme, e),
            "{points:?} fermé={ferme} épaisseur={e}"
        );
        // Les rangées sont canoniques : triées, disjointes, non contiguës.
        for w in t.rangees().windows(2) {
            let ((z0, _, b0), (z1, a1, _)) = (w[0], w[1]);
            assert!(z0 < z1 || (z0 == z1 && a1 as i64 > b0 as i64 + 1), "{w:?}");
        }
    }
}

#[test]
fn un_mur_en_biais_est_etanche_et_ses_coins_sans_encoche() {
    // Relié par les faces : pas une case de l'emprise n'est voisine d'une
    // autre par un coin SEULEMENT.
    let t = mur(&[[0, 0], [17, 11]], false, 0, 1, 1).unwrap();
    let s = sol(&t);
    for &(x, z) in &s {
        for (dx, dz) in [(1, 1), (1, -1)] {
            if s.contains(&(x + dx, z + dz)) {
                assert!(
                    s.contains(&(x + dx, z)) || s.contains(&(x, z + dz)),
                    "jour entre ({x},{z}) et ({},{})",
                    x + dx,
                    z + dz
                );
            }
        }
    }
    // Deux murs épais en équerre : le coin extérieur est plein.
    let t = mur(&[[0, 0], [10, 0], [10, 10]], false, 0, 1, 3).unwrap();
    assert!(sol(&t).contains(&(11, -1)), "encoche au coin extérieur");
}

#[test]
fn un_trace_dit_son_cout_avant_d_etre_construit() {
    let mut g = Graine(0xc007);
    for essai in 0..120 {
        let n = g.entre(1, 6) as usize;
        let points: Vec<[i32; 2]> = (0..n)
            .map(|_| [g.entre(-70, 70), g.entre(-70, 70)])
            .collect();
        let t = if essai % 2 == 0 {
            mur(
                &points,
                true,
                g.entre(-80, 80),
                g.entre(1, 40) as u32,
                g.entre(1, 5) as u32,
            )
        } else {
            dalle(&points, g.entre(-80, 80), g.entre(1, 40) as u32)
        }
        .unwrap();
        let e = t.construire();
        assert_eq!(t.cases(), e.len(), "{points:?}");
        assert_eq!(t.octets(), e.octets() as u64, "{points:?}");
        assert_eq!(t.bornes(), e.bornes());
    }
}

#[test]
fn un_trace_demesure_se_refuse_avant_de_reserver() {
    // Une faute de frappe dans une saisie : cent millions au lieu de cent.
    match mur(&[[0, 0], [100_000_000, 0]], false, 0, 1, 1) {
        Err(Refus::TropLong { longueur, plafond }) => {
            assert_eq!(plafond, LONGUEUR_MAX);
            assert_eq!(longueur, 100_000_001);
        }
        r => panic!("attendu TropLong, obtenu {r:?}"),
    }
    // Le plafond, au bloc près : pile dessus passe, un de plus se refuse.
    let pile = mur(&[[0, 0], [LONGUEUR_MAX as i32 - 1, 0]], false, 0, 1, 1).unwrap();
    assert_eq!(pile.cases(), LONGUEUR_MAX);
    assert!(matches!(
        mur(&[[0, 0], [LONGUEUR_MAX as i32, 0]], false, 0, 1, 1),
        Err(Refus::TropLong { longueur, .. }) if longueur == LONGUEUR_MAX + 1
    ));
    // Au bout de l'espace des cases, la longueur se compte sans déborder.
    assert!(matches!(
        dalle(
            &[
                [i32::MIN, i32::MIN],
                [i32::MAX, i32::MIN],
                [i32::MAX, i32::MAX]
            ],
            0,
            1
        ),
        Err(Refus::TropLong { .. })
    ));
    // Une dalle de 6 000 de côté : 140 625 sections, plus que le plafond.
    let c = 5999;
    match dalle(&[[0, 0], [c, 0], [c, c], [0, c]], 0, 1) {
        Err(Refus::TropGros { octets, plafond }) => {
            assert!(octets > plafond);
            assert_eq!(
                octets,
                375 * 375 * tf_ops::ensemble::OCTETS_PAR_SECTION as u64
            );
        }
        r => panic!("attendu TropGros, obtenu {r:?}"),
    }
    // Le message dit quoi faire.
    let texte = Refus::TropGros {
        octets: 81_000_000,
        plafond: 67_108_864,
    }
    .to_string();
    assert!(texte.contains("boîte"), "{texte}");
}

// ─── La dalle ────────────────────────────────────────────────────────────

/// Le centre de la case est-il STRICTEMENT dans le polygone ? Les centres
/// posés sur une arête sont écartés : la dalle les prend par son contour.
fn dedans_strict(poly: &[[i32; 2]], x: i64, z: i64) -> bool {
    let n = poly.len();
    // Sur une arête ?
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (ax, az, bx, bz) = (a[0] as i64, a[1] as i64, b[0] as i64, b[1] as i64);
        let croix = (bx - ax) * (z - az) - (bz - az) * (x - ax);
        if croix == 0 && x >= ax.min(bx) && x <= ax.max(bx) && z >= az.min(bz) && z <= az.max(bz) {
            return false;
        }
    }
    // Rayon vers +x, pair-impair.
    let mut dedans = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (ax, az, bx, bz) = (a[0] as i64, a[1] as i64, b[0] as i64, b[1] as i64);
        if (az > z) != (bz > z) {
            // Abscisse du croisement > x ?  ax + (z−az)(bx−ax)/(bz−az) > x
            let (num, den) = ((z - az) * (bx - ax) + (ax - x) * (bz - az), bz - az);
            if (num > 0) == (den > 0) && num != 0 {
                dedans = !dedans;
            }
        }
    }
    dedans
}

#[test]
fn un_rectangle_de_dalle_compte_ses_cases_et_descend() {
    let t = dalle(&[[0, 0], [9, 0], [9, 6], [0, 6]], 63, 2).unwrap();
    assert_eq!(t.cases(), 70 * 2);
    assert_eq!(
        t.bornes(),
        Some(BBox::new(BlockPos::new(0, 62, 0), BlockPos::new(9, 63, 6)))
    );
    assert_eq!(
        t.hauteur(),
        (62, 63),
        "le dessus est `haut`, l'épaisseur descend"
    );
}

#[test]
fn une_dalle_est_l_interieur_du_polygone_plus_son_contour() {
    let mut g = Graine(0xda11e);
    for _ in 0..300 {
        let n = g.entre(3, 8) as usize;
        let poly: Vec<[i32; 2]> = (0..n)
            .map(|_| [g.entre(-30, 30), g.entre(-30, 30)])
            .collect();
        let t = dalle(&poly, 0, 1).unwrap();
        let mut attendu: BTreeSet<(i32, i32)> = BTreeSet::new();
        for z in -31..=31 {
            for x in -31..=31 {
                if dedans_strict(&poly, x as i64, z as i64) {
                    attendu.insert((x, z));
                }
            }
        }
        for i in 0..n {
            for [x, z] in ligne_sol(poly[i], poly[(i + 1) % n]) {
                attendu.insert((x, z));
            }
        }
        assert_eq!(sol(&t), attendu, "{poly:?}");
    }
}

#[test]
fn un_mur_pose_sur_sa_dalle_sans_fente() {
    let coins = [[0, 0], [12, 3], [8, 14], [-2, 9]];
    let niveau = 64;
    let d = dalle(&coins, niveau - 1, 1).unwrap().construire();
    let m = mur(&coins, true, niveau, 3, 1).unwrap().construire();
    for c in m.cases().filter(|c| c.y == niveau) {
        assert!(
            d.contient(p(c.x, niveau - 1, c.z)),
            "le mur en {c:?} ne repose sur rien"
        );
    }
    assert!(d.cases().all(|c| c.y == niveau - 1));
}

// ── les poteaux ─────────────────────────────────────────────────────────────

/// Les colonnes d'un rectangle à entraxe 4, écrites à la main : les angles,
/// puis un poteau tous les quatre blocs depuis le début de chaque côté — et
/// pas au-delà de son extrémité, qui en porte déjà un.
#[test]
fn les_colonnes_d_un_rectangle_a_la_main() {
    let pts = [[0, 0], [8, 0], [8, 6], [0, 6]];
    assert_eq!(
        colonnes_de_poteaux(&pts, true, 4),
        vec![
            [0, 0],
            [0, 2],
            [0, 6],
            [4, 0],
            [4, 6],
            [8, 0],
            [8, 4],
            [8, 6]
        ]
    );
    // Ouvert : le côté de fermeture ne porte rien.
    assert_eq!(
        colonnes_de_poteaux(&pts, false, 4),
        vec![[0, 0], [0, 6], [4, 0], [4, 6], [8, 0], [8, 4], [8, 6]]
    );
    // Entraxe nul : les angles et les extrémités, rien d'autre.
    assert_eq!(
        colonnes_de_poteaux(&pts, true, 0),
        vec![[0, 0], [0, 6], [8, 0], [8, 6]]
    );
    assert_eq!(colonnes_de_poteaux(&[[3, -2]], true, 4), vec![[3, -2]]);
}

/// **Sur une diagonale, un poteau tombe sur la LIGNE, à un multiple EXACT de
/// l'entraxe** — en distance de Tchebychev depuis le début du côté. La ligne
/// reliée par les faces avance d'au plus un par pas, donc chaque multiple est
/// atteint ; la référence le dit ainsi (« la première case à exactement k ×
/// entraxe »), le générateur autrement (« la première au-delà du prochain
/// seuil »). Elles ne s'accordent que si la ligne ne saute jamais.
#[test]
fn sur_une_diagonale_les_poteaux_tombent_aux_multiples_de_l_entraxe() {
    let mut g = Graine(0x9e37_79b9_7f4a_7c15);
    for _ in 0..300 {
        let a = [g.entre(-30, 30), g.entre(-30, 30)];
        let b = [g.entre(-30, 30), g.entre(-30, 30)];
        let e = g.entre(1, 7);
        let d = |c: [i32; 2]| (c[0] - a[0]).abs().max((c[1] - a[1]).abs());
        let ligne = ligne_sol(a, b);
        let mut attendu: BTreeSet<[i32; 2]> = [a, b].into_iter().collect();
        for k in 1..=(d(b) / e) {
            let c = ligne
                .iter()
                .find(|&&c| d(c) == k * e)
                .expect("multiple sauté");
            attendu.insert(*c);
        }
        let obtenu: BTreeSet<[i32; 2]> = colonnes_de_poteaux(&[a, b], false, e as u32)
            .into_iter()
            .collect();
        assert_eq!(obtenu, attendu, "{a:?} → {b:?}, entraxe {e}");
    }
}

/// **Les poteaux sont DANS le mur** — un poteau est le carré du mur sous une
/// case de son axe —, sur des polylignes tirées au hasard, ouvertes et
/// fermées, à toutes les épaisseurs. Un poteau qui dépasserait du mur
/// mordrait sur ce qu'il y a à côté, et le cadre d'un type de mur ne
/// paverait plus le mur.
#[test]
fn les_poteaux_sont_dans_le_mur() {
    let mut g = Graine(0x5eed_cafe);
    for _ in 0..150 {
        let n = g.entre(1, 5) as usize;
        let pts: Vec<[i32; 2]> = (0..n)
            .map(|_| [g.entre(-20, 20), g.entre(-20, 20)])
            .collect();
        let ferme = g.entre(0, 1) == 1;
        let ep = g.entre(1, 5) as u32;
        let entraxe = g.entre(0, 6) as u32;
        let m = mur(&pts, ferme, 0, 3, ep).unwrap().construire();
        let cols = colonnes_de_poteaux(&pts, ferme, entraxe);
        let mut hors = poteaux(&cols, 0, 3, ep).unwrap().construire();
        hors.retrancher(&m);
        assert!(hors.is_empty(), "{pts:?} fermé {ferme}, e{ep}, x{entraxe}");
    }
}

/// Un poteau est le CARRÉ de l'épaisseur sur toute la hauteur — étalé comme
/// le mur, une case de plus vers + quand l'épaisseur est paire.
#[test]
fn un_poteau_est_un_carre_sur_toute_la_hauteur() {
    let (lo, hi) = etalement(2);
    let e = poteaux(&[[0, 0], [10, 0]], 5, 3, 2).unwrap().construire();
    assert_eq!(e.len(), 2 * (2 * 2) * 3);
    for x0 in [0, 10] {
        for x in x0 + lo..=x0 + hi {
            for z in lo..=hi {
                for y in 5..=7 {
                    assert!(e.contient(BlockPos::new(x, y, z)), "({x}, {y}, {z})");
                }
            }
        }
    }
    assert!(poteaux(&[], 0, 3, 1).unwrap().construire().is_empty());
    assert!(poteaux(&[[0, 0]], 0, 0, 1).unwrap().construire().is_empty());
    let trop = vec![[0, 0]; LONGUEUR_MAX as usize + 1];
    assert!(matches!(
        poteaux(&trop, 0, 1, 1),
        Err(Refus::TropLong { .. })
    ));
}

/// **`contient` dit exactement ce que `construire` pose** — sans construire.
/// Croisé case par case sur la boîte élargie d'un bloc : une rangée oubliée
/// par la dichotomie ferait dire « pas de mur ici » sous le curseur.
#[test]
fn contient_dit_exactement_ce_que_construire_pose() {
    let mut g = Graine(0x0c0f_fee5);
    for _ in 0..120 {
        let n = g.entre(1, 6) as usize;
        let pts: Vec<[i32; 2]> = (0..n)
            .map(|_| [g.entre(-15, 15), g.entre(-15, 15)])
            .collect();
        let t = if g.entre(0, 1) == 0 {
            mur(&pts, g.entre(0, 1) == 1, -3, 3, g.entre(1, 4) as u32).unwrap()
        } else {
            dalle(&pts, 2, 2).unwrap()
        };
        let e = t.construire();
        let b = t.bornes().unwrap();
        for x in b.min.x - 1..=b.max.x + 1 {
            for y in b.min.y - 1..=b.max.y + 1 {
                for z in b.min.z - 1..=b.max.z + 1 {
                    let q = p(x, y, z);
                    assert_eq!(t.contient(q), e.contient(q), "{pts:?} en {q:?}");
                }
            }
        }
    }
    assert!(!Trace::default().contient(p(0, 0, 0)), "un tracé vide");
}
