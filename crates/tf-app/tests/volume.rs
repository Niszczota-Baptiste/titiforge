//! **L'outil Volume : une face TRACÉE sur n'importe quelle surface, puis
//! poussée ou tirée** — le pousser-tirer de SketchUp.
//!
//! D'abord le module pur, croisé à ce qu'il doit VOULOIR DIRE : tirer d'une
//! couche, c'est la case voisine ; le contour, c'est le bord de l'union des
//! cases, recalculé case par case. Puis le geste tel que l'état le décide —
//! la visée sur le plan fixé, la fermeture, le pousser-tirer à la souris ou
//! au clavier, les refus — et ce que le fil rangera de la commande.

use std::collections::{BTreeMap, BTreeSet};

use tf_app::etat::{Etat, Outil, Reaction};
use tf_app::gestes::{Action, ModeDeTrace, Touche};
use tf_app::moteur::{Commande, Trace};
use tf_app::scene::geste_en_cours;
use tf_app::volume::{contour, PlanDeVolume, Segment, COUCHES_MAX};
use tf_ops::catalogue::Valeur;
use tf_ops::trace::{du_plan, prisme};
use tf_ops::Forme;
use tf_render::controles::Mode;
use tf_render::Camera;
use tf_world::coords::{BBox, BlockPos, Height};
use tf_world::selection::{Direction, DIRECTIONS};

const CENTRE: [f32; 2] = [0.0, 0.0];

fn p(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos::new(x, y, z)
}

fn boite(a: BlockPos, b: BlockPos) -> BBox {
    BBox::new(a, b)
}

/// Le dessus d'un sol dont les cases sont en y = 9.
const SOL: PlanDeVolume = PlanDeVolume {
    face: Direction::PlusY,
    frontiere: 10,
};

/// La face est d'un mur dont les cases sont en x = 10.
const MUR_EST: PlanDeVolume = PlanDeVolume {
    face: Direction::PlusX,
    frontiere: 11,
};

/// Un rectangle de 6 × 4 cases, par ses quatre coins.
const RECT: [[i32; 2]; 4] = [[0, 0], [5, 0], [5, 3], [0, 3]];

/// Un tirage rejouable : xorshift64, graine fixée par l'appelant.
struct Hasard(u64);

impl Hasard {
    fn suivant(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn entre(&mut self, a: i32, b: i32) -> i32 {
        a + (self.suivant() % (b - a + 1) as u64) as i32
    }

    fn flottant(&mut self, a: f32, b: f32) -> f32 {
        a + (self.suivant() >> 40) as f32 / (1u64 << 24) as f32 * (b - a)
    }
}

// ── le plan d'une face ──────────────────────────────────────────────────────

/// **Tirer d'une couche, c'est la case VOISINE ; pousser d'une couche, la
/// case qui porte la face** — sur les six faces, des deux côtés de zéro. La
/// frontière est entre les deux.
#[test]
fn tirer_d_une_couche_est_la_voisine_et_pousser_la_case_elle_meme() {
    for c in [p(5, -3, 12), p(-1, 0, -1), p(0, 70, 0)] {
        for d in DIRECTIONS {
            let plan = PlanDeVolume::de_la_face(c, d);
            assert_eq!((plan.face, plan.axe()), (d, d.axe()));
            let a = d.axe();
            let ici = [c.x, c.y, c.z][a];
            let voisine = ici + d.pas()[a];
            assert_eq!(plan.couches(1), Some((voisine, voisine)), "{d:?} {c:?}");
            assert_eq!(plan.couches(-1), Some((ici, ici)), "{d:?} {c:?}");
            assert_eq!(plan.couches(0), None, "zéro couche n'a aucune case");
            assert_eq!(plan.frontiere, ici.max(voisine), "{d:?} {c:?}");
        }
    }
}

/// **N couches, ce sont N cases d'un seul tenant, collées à la frontière** —
/// du côté où la face regarde pour tirer, de l'autre pour pousser.
#[test]
fn n_couches_sont_n_cases_collees_a_la_frontiere() {
    for d in DIRECTIONS {
        let plan = PlanDeVolume {
            face: d,
            frontiere: 7,
        };
        for n in [-40, -3, -1, 1, 2, 17] {
            let (a, b) = plan.couches(n).unwrap();
            assert_eq!(b - a + 1, n.abs(), "{d:?} {n}");
            // Le côté des coordonnées croissantes est celui où la face
            // regarde si elle est positive.
            if (n > 0) == d.positif() {
                assert_eq!(a, 7, "{d:?} {n} : depuis la frontière, en montant");
            } else {
                assert_eq!(b, 6, "{d:?} {n} : jusqu'à la frontière, en descendant");
            }
        }
    }
}

/// Aux bords des entiers, les couches se SERRENT au lieu de déborder — le
/// profil de test vérifie les débordements.
#[test]
fn aux_bords_des_entiers_les_couches_se_serrent() {
    let haut = PlanDeVolume {
        face: Direction::PlusX,
        frontiere: i32::MAX,
    };
    assert_eq!(haut.couches(COUCHES_MAX), Some((i32::MAX, i32::MAX)));
    // Poussée de 2³¹ couches : 2³¹ cases exactement, de −1 à `MAX − 1`.
    assert_eq!(haut.couches(i32::MIN), Some((-1, i32::MAX - 1)));
    let bas = PlanDeVolume {
        face: Direction::MoinsX,
        frontiere: i32::MIN,
    };
    assert_eq!(bas.couches(COUCHES_MAX), Some((i32::MIN, i32::MIN)));
    assert_eq!(
        PlanDeVolume::de_la_face(p(i32::MAX, 0, 0), Direction::PlusX).frontiere,
        i32::MAX
    );
}

/// **Le repère du dessin est celui du générateur** : le centre d'une case du
/// plan, à la couche `w`, tombe dans la case que `du_plan` désigne — sur les
/// trois axes. Une seconde convention enverrait l'aperçu dans le mur d'à
/// côté.
#[test]
fn le_repere_du_dessin_est_celui_du_generateur() {
    let plancher = |c: [f32; 3]| {
        p(
            c[0].floor() as i32,
            c[1].floor() as i32,
            c[2].floor() as i32,
        )
    };
    for d in DIRECTIONS {
        let plan = PlanDeVolume {
            face: d,
            frontiere: 3,
        };
        for (uv, w) in [([2, -5], 9), ([-7, 11], -2), ([0, 0], 0)] {
            let c = plan.coin(uv[0] as f32 + 0.5, uv[1] as f32 + 0.5, w as f32 + 0.5);
            assert_eq!(plancher(c), du_plan(plan.axe(), uv, w), "{d:?} {uv:?}");
            assert_eq!(plan.dans_le_plan(plancher(c)), uv, "{d:?} {uv:?}");
        }
    }
}

/// Les noms des coordonnées sont ceux des axes que le repère prend : sur un
/// mur qui regarde l'est, « z » puis « y ».
#[test]
fn les_noms_suivent_le_repere() {
    let q = p(1, 2, 3);
    for d in DIRECTIONS {
        let plan = PlanDeVolume {
            face: d,
            frontiere: 0,
        };
        for (nom, valeur) in plan.noms().into_iter().zip(plan.dans_le_plan(q)) {
            let attendu = match nom {
                "x" => 1,
                "y" => 2,
                "z" => 3,
                _ => panic!("{nom}"),
            };
            assert_eq!(valeur, attendu, "{d:?} : {nom}");
        }
    }
    assert_eq!(MUR_EST.noms(), ["z", "y"]);
}

/// **La visée et l'ancre se croisent** : la case que vise un rayon est celle
/// où il COUPE le plan, de quelque côté qu'il vienne. Un rayon qui s'en
/// éloigne, ou qui lui est parallèle, ne coupe rien.
#[test]
fn la_visee_est_la_case_ou_le_rayon_coupe_le_plan() {
    let mut h = Hasard(0x9e37_79b9_7f4a_7c15);
    for face in DIRECTIONS {
        let plan = PlanDeVolume { face, frontiere: 5 };
        let a = plan.axe();
        for _ in 0..300 {
            let mut o = [0.0; 3].map(|_: f32| h.flottant(-30.0, 30.0));
            let mut d = [0.0; 3].map(|_: f32| h.flottant(-1.0, 1.0));
            let cote = if h.suivant() & 1 == 0 { 1.0 } else { -1.0 };
            o[a] = 5.0 + cote * h.flottant(0.5, 20.0);
            d[a] = -cote * h.flottant(0.05, 1.0);
            let x = plan.couper(o, d).expect("vers le plan, devant l'œil");
            assert!((x[a] - 5.0).abs() < 1e-3, "{x:?} est SUR le plan");
            let sous = p(
                x[0].floor() as i32,
                x[1].floor() as i32,
                x[2].floor() as i32,
            );
            assert_eq!(
                plan.viser(o, d, 1000.0),
                Some(plan.dans_le_plan(sous)),
                "{face:?} {o:?} {d:?}"
            );
            let dos = d.map(|c| -c);
            assert_eq!(plan.couper(o, dos), None, "le plan est derrière");
            assert_eq!(plan.viser(o, dos, 1000.0), None);
        }
        for hauteur in [4.0, 5.0, 6.0] {
            let mut o = [1.5, 2.5, 3.5];
            o[a] = hauteur;
            let mut d = [1.0, 1.0, 1.0];
            d[a] = 0.0;
            assert_eq!(plan.couper(o, d), None, "parallèle, à {hauteur}");
            assert_eq!(plan.viser(o, d, 1000.0), None);
        }
        // L'œil SUR le plan : rien n'est devant lui, d'un côté ni de l'autre.
        for sens in [1.0, -1.0] {
            let mut o = [1.5, 2.5, 3.5];
            o[a] = 5.0;
            let mut d = [0.3, 0.3, 0.3];
            d[a] = sens;
            assert_eq!(plan.couper(o, d), None, "{face:?} {sens}");
            assert_eq!(plan.viser(o, d, 1000.0), None);
        }
    }
}

// ── le contour d'une face ───────────────────────────────────────────────────

/// Les arêtes unité du bord d'un ensemble de cases du plan — entre une case
/// de la face et une qui n'en est pas —, recalculées case par case : la règle
/// LENTE, sans rien de commun avec le balayage des rangées.
fn bord_lent(cases: &BTreeSet<(i64, i64)>) -> BTreeSet<Segment> {
    let mut bord = BTreeSet::new();
    for &(u, v) in cases {
        if !cases.contains(&(u - 1, v)) {
            bord.insert(([u, v], [u, v + 1]));
        }
        if !cases.contains(&(u + 1, v)) {
            bord.insert(([u + 1, v], [u + 1, v + 1]));
        }
        if !cases.contains(&(u, v - 1)) {
            bord.insert(([u, v], [u + 1, v]));
        }
        if !cases.contains(&(u, v + 1)) {
            bord.insert(([u, v + 1], [u + 1, v + 1]));
        }
    }
    bord
}

/// Les rangées canoniques `(v, u0, u1)` d'un ensemble de cases : par `v`,
/// des intervalles de `u` d'un seul tenant — la forme que rend
/// `Prisme::rangees`.
fn rangees_de(cases: &BTreeSet<(i64, i64)>) -> Vec<(i32, i32, i32)> {
    let mut par_v: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for &(u, v) in cases {
        par_v.entry(v).or_default().push(u);
    }
    let mut sortie = Vec::new();
    for (v, mut us) in par_v {
        us.sort_unstable();
        let mut i = 0;
        while i < us.len() {
            let debut = us[i];
            while i + 1 < us.len() && us[i + 1] == us[i] + 1 {
                i += 1;
            }
            sortie.push((v as i32, debut as i32, us[i] as i32));
            i += 1;
        }
    }
    sortie
}

/// Le contour, vérifié : ses segments découpés en arêtes unité rendent le
/// bord lent, chaque arête UNE fois ; et aucun ne prolonge un autre sur sa
/// droite — un côté droit est un seul segment.
fn verifier_contour(cases: &BTreeSet<(i64, i64)>) {
    let segments = contour(&rangees_de(cases));
    let mut unites = BTreeSet::new();
    let mut total = 0;
    let mut droites: BTreeMap<(bool, i64), Vec<(i64, i64)>> = BTreeMap::new();
    for &([u0, v0], [u1, v1]) in &segments {
        if u0 == u1 {
            assert!(v0 < v1, "{segments:?}");
            for v in v0..v1 {
                unites.insert(([u0, v], [u0, v + 1]));
                total += 1;
            }
            droites.entry((false, u0)).or_default().push((v0, v1));
        } else {
            assert!(v0 == v1 && u0 < u1, "axial et orienté : {segments:?}");
            for u in u0..u1 {
                unites.insert(([u, v0], [u + 1, v0]));
                total += 1;
            }
            droites.entry((true, v0)).or_default().push((u0, u1));
        }
    }
    assert_eq!(unites, bord_lent(cases), "{cases:?}");
    assert_eq!(
        total,
        unites.len(),
        "une arête comptée deux fois : {segments:?}"
    );
    for (droite, mut iv) in droites {
        iv.sort_unstable();
        for w in iv.windows(2) {
            assert!(
                w[0].1 < w[1].0,
                "{droite:?} : {w:?} se touchent sans se fondre"
            );
        }
    }
}

/// **Le contour est le bord de l'union des cases** — sur des ensembles
/// quelconques (trous, morceaux séparés, cases qui ne se touchent que par un
/// coin) et sur des faces TRACÉES par la règle du générateur, dont les
/// rangées sont celles que le Volume contourne.
#[test]
fn le_contour_est_le_bord_de_l_union_des_cases() {
    let mut h = Hasard(0x2545_f491_4f6c_dd1d);
    for _ in 0..400 {
        let (l, ht) = (h.entre(1, 12), h.entre(1, 12));
        let densite = h.entre(1, 9) as u64;
        let mut cases = BTreeSet::new();
        for u in 0..l {
            for v in 0..ht {
                if h.suivant() % 10 < densite {
                    cases.insert((u as i64 - 5, v as i64 - 7));
                }
            }
        }
        verifier_contour(&cases);
    }
    for _ in 0..300 {
        let n = h.entre(1, 7);
        let points: Vec<[i32; 2]> = (0..n)
            .map(|_| [h.entre(-20, 20), h.entre(-20, 20)])
            .collect();
        let face = prisme(&points, 1, 0, 0, (-64, 319)).unwrap();
        let mut cases = BTreeSet::new();
        for &(v, u0, u1) in face.rangees() {
            for u in u0..=u1 {
                cases.insert((u as i64, v as i64));
            }
        }
        assert_eq!(
            rangees_de(&cases),
            face.rangees(),
            "{points:?} : canoniques"
        );
        verifier_contour(&cases);
    }
}

/// **Un côté droit est UN segment**, quelle que soit sa longueur : le contour
/// d'un rectangle d'un million de cases en a quatre.
#[test]
fn un_cote_droit_est_un_seul_segment() {
    let rangees: Vec<(i32, i32, i32)> = (0..1000).map(|v| (v, -500, 499)).collect();
    let segments: BTreeSet<Segment> = contour(&rangees).into_iter().collect();
    let attendu: BTreeSet<Segment> = [
        ([-500, 0], [-500, 1000]),
        ([500, 0], [500, 1000]),
        ([-500, 0], [500, 0]),
        ([-500, 1000], [500, 1000]),
    ]
    .into_iter()
    .collect();
    assert_eq!(segments, attendu);
    assert!(contour(&[]).is_empty());
}

/// Au bout des entiers, le coin après la dernière case existe quand même :
/// les segments sont en `i64`.
#[test]
fn le_contour_tient_au_bout_des_entiers() {
    let m = i32::MAX as i64;
    let segments: BTreeSet<Segment> = contour(&[(i32::MAX, i32::MAX - 1, i32::MAX)])
        .into_iter()
        .collect();
    let attendu: BTreeSet<Segment> = [
        ([m - 1, m], [m - 1, m + 1]),
        ([m + 1, m], [m + 1, m + 1]),
        ([m - 1, m], [m + 1, m]),
        ([m - 1, m + 1], [m + 1, m + 1]),
    ]
    .into_iter()
    .collect();
    assert_eq!(segments, attendu);
}

// ── le geste ────────────────────────────────────────────────────────────────

fn volume() -> Etat {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.mode = Mode::Conception;
    e.choisir_outil(Outil::Volume);
    e
}

/// La souris sur la case `uv` du plan — ce que la visée poserait.
fn montrer(e: &mut Etat, uv: [i32; 2], plan: PlanDeVolume) {
    e.vise.pour_le_volume = Some((uv, plan));
}

/// Un clic du Volume sur la case `uv` du plan.
fn cliquer(e: &mut Etat, uv: [i32; 2], plan: PlanDeVolume) -> Option<Commande> {
    montrer(e, uv, plan);
    e.cliquer_volume()
}

/// Une face FERMÉE : ses points cliqués, puis le premier encore.
fn fermee(plan: PlanDeVolume, points: &[[i32; 2]]) -> Etat {
    let mut e = volume();
    for &q in points {
        assert!(cliquer(&mut e, q, plan).is_none());
    }
    assert!(cliquer(&mut e, points[0], plan).is_none());
    assert!(e.volume_en_main.poussee.is_some(), "{}", e.message);
    e
}

fn vers(oeil: [f32; 3], cible: [f32; 3]) -> Camera {
    Camera {
        oeil,
        cible,
        fov: 1.0,
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    }
}

/// Une vue d'en haut dont le centre tombe sur le sol, en (2,5 ; 1,5) : le
/// premier mouvement y pose l'ancre.
fn sur_le_sol() -> Camera {
    vers([2.5, 30.0, -20.0], [2.5, 10.0, 1.5])
}

/// Une vue de côté, à l'horizontale, dont le centre passe par la verticale
/// de l'ancre à la hauteur `y`.
fn de_cote(y: f32) -> Camera {
    vers([42.5, y, 1.5], [2.5, y, 1.5])
}

fn couches(e: &Etat) -> i32 {
    e.volume_en_main
        .poussee
        .as_ref()
        .expect("face fermée")
        .couches
}

/// Ce qu'un volume envoie : son opération, son bloc, et la boîte et le
/// nombre des cases que le FIL rangera (`Trace::cases`).
fn ce_qui_part(c: &Commande) -> (&'static str, String, BBox, u64) {
    let Commande::Geste {
        op, params, trace, ..
    } = c
    else {
        panic!("pas un geste : {c:?}")
    };
    assert!(matches!(trace, Trace::Prisme { .. }), "{trace:?}");
    let bloc = match params.get("bloc") {
        Some(Valeur::Texte(b)) => b.clone(),
        v => panic!("{v:?}"),
    };
    let (bornes, forme) = trace.cases().unwrap();
    let Forme::Cases(cases) = forme else {
        panic!("les cases du prisme, pas sa boîte");
    };
    (op, bloc, bornes, cases.len())
}

/// Le nom sous lequel le journal rangera la commande, et ce qu'elle emporte
/// de l'état : le compte demandé et la graine.
fn nom_compte_graine(c: &Commande) -> (&str, bool, u64) {
    let Commande::Geste {
        libelle,
        compter,
        seed,
        ..
    } = c
    else {
        panic!("pas un geste : {c:?}")
    };
    (libelle.as_str(), *compter, *seed)
}

/// **Le premier point fixe le plan, le premier encore ferme la face** — et
/// la face fermée attend, à zéro couche, ses cases déjà comptées par la règle
/// du générateur.
#[test]
fn le_premier_point_fixe_le_plan_et_le_reprendre_ferme_la_face() {
    let mut e = volume();
    for (i, q) in RECT.into_iter().enumerate() {
        // Après le premier point, la souris peut montrer une autre face :
        // le plan reste celui du premier.
        let montre = if i == 0 { SOL } else { MUR_EST };
        assert!(cliquer(&mut e, q, montre).is_none());
        assert!(e.volume_en_main.poussee.is_none());
    }
    assert_eq!(e.volume_en_main.plan, Some(SOL));
    assert_eq!(e.polyligne.points, RECT.to_vec());
    assert!(e.message.contains("point 4 : x 0, z 3"), "{}", e.message);
    // Une longueur commencée au clavier ne survit pas à la fermeture.
    e.touche(Touche::Chiffre(7), false, false);
    assert!(
        cliquer(&mut e, [0, 0], SOL).is_none(),
        "fermer ne pose rien"
    );
    assert!(e.saisie.vide());
    let x = e.volume_en_main.poussee.as_ref().unwrap();
    assert_eq!((x.couches, x.cases, x.ancre), (0, 24, None));
    assert!(e.message.contains("24 case"), "{}", e.message);
    assert_eq!(
        e.texte_du_volume().unwrap(),
        "face fermée, 24 case(s) — tirer vers le haut pour un volume, pousser pour creuser"
    );

    // Le DERNIER point la ferme aussi : une face est toujours fermée.
    let mut e = volume();
    for q in [[0, 0], [5, 0], [5, 3], [5, 3]] {
        cliquer(&mut e, q, SOL);
    }
    let x = e
        .volume_en_main
        .poussee
        .as_ref()
        .expect("fermée sur le dernier");
    let triangle = prisme(&[[0, 0], [5, 0], [5, 3]], 1, 0, 0, (-64, 319)).unwrap();
    assert_eq!(x.cases, triangle.cases());
}

/// **Tirée à la souris, la face monte de ce que montre la souris** — le
/// premier mouvement pose l'ancre SUR le plan, le suivant mesure le
/// glissement le long de la normale ; tirée bouton enfoncé, elle part au
/// relâchement, posée du bloc en main, au-dessus du sol.
#[test]
fn tirer_le_sol_pose_un_volume_au_dessus() {
    let mut e = fermee(SOL, &RECT);
    assert!(
        !e.tirer_volume(&sur_le_sol(), 1.0, CENTRE),
        "le premier mouvement ne bouge rien"
    );
    let ancre = e
        .volume_en_main
        .poussee
        .as_ref()
        .unwrap()
        .ancre
        .expect("l'ancre");
    for (a, b) in ancre.into_iter().zip([2.5, 10.0, 1.5]) {
        assert!(
            (a - b).abs() < 1e-3,
            "{ancre:?} : sur le plan, sous la souris"
        );
    }
    assert!(e.tirer_volume(&de_cote(13.2), 1.0, CENTRE));
    assert_eq!(couches(&e), 3);
    assert_eq!(
        e.message,
        "tirée de 3 couche(s) vers le haut : 72 case(s) à poser"
    );

    e.compter = true;
    e.seed = 77;
    let c = e
        .relacher_volume()
        .expect("tirée bouton enfoncé, elle part");
    let (op, bloc, bornes, n) = ce_qui_part(&c);
    assert_eq!((op, bloc.as_str()), ("poser", "minecraft:stone"));
    assert_eq!(bornes, boite(p(0, 10, 0), p(5, 12, 3)));
    assert_eq!(n, 72);
    assert_eq!(nom_compte_graine(&c), ("Poser un volume", true, 77));
    assert_eq!(e.message, "Poser un volume : 3 couche(s)");
    assert!(e.volume_en_main.vide() && e.polyligne.points.is_empty() && e.saisie.vide());
}

/// **Poussée, elle creuse** : sous le sol, de ce que montre la souris, en
/// commençant par la case qui porte la face — et l'écran dit vers où.
#[test]
fn pousser_le_sol_creuse_dessous() {
    let mut e = fermee(SOL, &RECT);
    e.tirer_volume(&sur_le_sol(), 1.0, CENTRE);
    assert!(e.tirer_volume(&de_cote(7.8), 1.0, CENTRE));
    assert_eq!(couches(&e), -2);
    assert_eq!(
        e.message,
        "poussée de 2 couche(s) vers le bas : 48 case(s) à creuser"
    );
    let c = e.relacher_volume().unwrap();
    let (op, bloc, bornes, n) = ce_qui_part(&c);
    assert_eq!((op, bloc.as_str()), ("peindre", "minecraft:air"));
    assert_eq!(bornes, boite(p(0, 8, 0), p(5, 9, 3)));
    assert_eq!(n, 48);
    assert_eq!(nom_compte_graine(&c).0, "Creuser un volume");
    assert_eq!(e.message, "Creuser un volume : 2 couche(s)");
}

/// **Une face fermée qui n'a pas bougé reste en main** — le
/// clic-déplacer-clic de SketchUp — et un clic ne pose rien tant qu'elle n'a
/// pas bougé : il le dit.
#[test]
fn une_face_immobile_reste_en_main() {
    let mut e = fermee(SOL, &RECT);
    // Le relâchement du clic qui vient de la fermer ne dit rien de plus.
    let avant = e.message.clone();
    assert!(e.relacher_volume().is_none());
    assert_eq!(e.message, avant);
    assert!(e.volume_en_main.poussee.is_some());
    assert!(e.cliquer_volume().is_none());
    assert!(e.message.contains("rien à poser"), "{}", e.message);
    assert!(e.volume_en_main.poussee.is_some(), "toujours en main");
    // Un rayon parallèle à la normale ne bouge rien, et ne casse rien.
    e.tirer_volume(&sur_le_sol(), 1.0, CENTRE);
    let a_plomb = vers([2.5, 40.0, 1.5001], [2.5, 0.0, 1.5]);
    assert!(!e.tirer_volume(&a_plomb, 1.0, CENTRE));
    assert_eq!(couches(&e), 0);
}

/// **Une face qui n'a pas bougé refait la DERNIÈRE distance** — le
/// double-clic de SketchUp : un clic, ou Entrée, envoie EXACTEMENT ce
/// qu'enverrait la même distance, le long de la normale de SA face ; tirée
/// elle tire, poussée elle creuse. Le relâchement du clic qui ferme la face
/// ne la refait jamais ; un refus ne devient pas la dernière, une distance
/// tapée la remplace, et elle survit au volume lâché.
#[test]
fn une_face_immobile_refait_la_derniere_distance() {
    // La même face, la même distance, envoyées par le geste lui-même.
    let reference = |plan: PlanDeVolume, face: &[[i32; 2]], n: i32| {
        let mut e = fermee(plan, face);
        e.volume_en_main.poussee.as_mut().unwrap().couches = n;
        e.poser_volume().expect("la référence part")
    };
    // Rien encore à refaire : la face fermée ne propose rien.
    let mut e = fermee(SOL, &RECT);
    assert_eq!(e.couches_du_volume(), None);
    assert_eq!(e.bouton_de_pose(), ("Poser", false), "rien à poser");
    assert!(!e.message.contains("dernière"), "{}", e.message);
    e.tirer_volume(&sur_le_sol(), 1.0, CENTRE);
    e.tirer_volume(&de_cote(13.2), 1.0, CENTRE);
    assert_eq!(e.couches_du_volume(), Some(3), "le geste d'abord");
    assert_eq!(e.bouton_de_pose(), ("Poser", true));
    assert!(e.relacher_volume().is_some());
    assert_eq!(e.volume_en_main.derniere, Some(3));
    assert!(
        e.volume_en_main.vide(),
        "lâché, il ne garde que ses réglages"
    );

    // Sur un mur, un clic sans bouger : trois couches vers l'est.
    let face = [[0, 0], [3, 0], [3, 2], [0, 2]];
    for &q in &face {
        assert!(cliquer(&mut e, q, MUR_EST).is_none());
    }
    assert!(cliquer(&mut e, face[0], MUR_EST).is_none(), "fermée");
    assert!(
        e.message
            .ends_with("la dernière distance, tirée de 3 couche(s)"),
        "{}",
        e.message
    );
    assert!(
        e.relacher_volume().is_none(),
        "le relâchement du clic qui la ferme ne refait rien"
    );
    assert_eq!(e.couches_du_volume(), Some(3));
    assert_eq!(e.bouton_de_pose(), ("Refaire la dernière distance", true));
    assert_eq!(couches(&e), 0, "la face, elle, n'a pas bougé");
    assert!(
        e.texte_du_volume()
            .unwrap()
            .ends_with("la dernière distance, tirée de 3 couche(s)"),
        "{:?}",
        e.texte_du_volume()
    );
    let c = e.cliquer_volume().expect("un clic sans bouger la refait");
    assert_eq!(ce_qui_part(&c), ce_qui_part(&reference(MUR_EST, &face, 3)));
    assert_eq!(
        e.message,
        "Poser un volume : 3 couche(s) — la dernière distance"
    );

    // Creusée de deux, elle creuse de deux — par Entrée, cette fois.
    let mut e = fermee(SOL, &RECT);
    e.tirer_volume(&sur_le_sol(), 1.0, CENTRE);
    e.tirer_volume(&de_cote(7.8), 1.0, CENTRE);
    assert!(e.relacher_volume().is_some());
    assert_eq!(e.volume_en_main.derniere, Some(-2));
    let ailleurs = [[20, 20], [24, 20], [24, 22], [20, 22]];
    for &q in &ailleurs {
        cliquer(&mut e, q, SOL);
    }
    cliquer(&mut e, ailleurs[0], SOL);
    assert!(
        e.message.ends_with("poussée de 2 couche(s)"),
        "{}",
        e.message
    );
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().expect("Entrée la refait aussi");
    assert_eq!(ce_qui_part(&c), ce_qui_part(&reference(SOL, &ailleurs, -2)));
    assert_eq!(ce_qui_part(&c).0, "peindre");

    // Une distance TAPÉE la remplace…
    let mut e = fermee(SOL, &RECT);
    e.volume_en_main.derniere = Some(-2);
    e.touche(Touche::Chiffre(5), false, false);
    e.touche(Touche::Entree, false, false);
    let c = e.demande.take().expect("cinq couches");
    assert_eq!(ce_qui_part(&c), ce_qui_part(&reference(SOL, &RECT, 5)));
    assert_eq!(e.volume_en_main.derniere, Some(5));

    // … un refus, non : le volume reste en main, la dernière aussi.
    let toit = PlanDeVolume {
        face: Direction::PlusY,
        frontiere: volume().hauteur_du_monde().max_y + 1,
    };
    let mut e = fermee(toit, &RECT);
    e.volume_en_main.derniere = Some(2);
    assert!(e.cliquer_volume().is_none());
    assert!(e.message.contains("sort du monde"), "{}", e.message);
    assert!(e.volume_en_main.poussee.is_some());
    assert_eq!(e.volume_en_main.derniere, Some(2));

    // Un réglage de symétrie qui refuse le geste — le quart de tour autour
    // du milieu d'une arête, que `--symetrie` peut poser — ne fait rien
    // partir : la distance ne devient pas la dernière.
    let mut e = fermee(SOL, &RECT);
    e.volume_en_main.derniere = Some(2);
    e.symetrie = tf_app::gestes::ReglageSymetrie {
        centre: Some([0, 20, 1]),
        active: true,
        miroir_x: false,
        miroir_z: false,
        ordre: 4,
    };
    assert!(
        matches!(e.symetrie.symetrie(), Some(Err(_))),
        "un réglage refusé"
    );
    e.volume_en_main.poussee.as_mut().unwrap().couches = 3;
    assert!(e.poser_volume().is_none());
    assert!(e.message.starts_with("symétrie : "), "{}", e.message);
    assert_eq!(e.volume_en_main.derniere, Some(2));

    // Elle survit à l'Édition, à Échap et au changement d'outil, comme le
    // réglage.
    let mut e = fermee(SOL, &RECT);
    e.volume_en_main.derniere = Some(4);
    e.choisir_mode(Mode::Edition);
    e.choisir_mode(Mode::Conception);
    assert_eq!(e.volume_en_main.derniere, Some(4));
    assert!(e.abandonner());
    e.choisir_outil(Outil::Mur);
    e.choisir_outil(Outil::Volume);
    assert_eq!(e.volume_en_main.derniere, Some(4));
}

/// **Les chiffres décident à la place de la souris** et gardent son SENS :
/// sans geste, « 4 » puis Entrée tire de quatre ; poussée de deux, « 5 »
/// pousse de cinq — et le relâchement attend Entrée, ou le clic.
#[test]
fn les_chiffres_tapes_gardent_le_sens_de_la_souris() {
    let mut e = fermee(SOL, &RECT);
    assert_eq!(e.touche(Touche::Chiffre(4), false, false), Reaction::Prise);
    assert!(
        !e.saisie.vide(),
        "un chiffre est une saisie, pas un raccourci"
    );
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().expect("Entrée pose au nombre tapé");
    assert_eq!(ce_qui_part(&c).2, boite(p(0, 10, 0), p(5, 13, 3)));

    let mut e = fermee(SOL, &RECT);
    e.tirer_volume(&sur_le_sol(), 1.0, CENTRE);
    e.tirer_volume(&de_cote(7.8), 1.0, CENTRE);
    e.touche(Touche::Chiffre(5), false, false);
    assert!(e.relacher_volume().is_none(), "la saisie attend Entrée");
    let c = e
        .cliquer_volume()
        .expect("un clic finit aussi, au nombre TAPÉ");
    assert_eq!(ce_qui_part(&c).2, boite(p(0, 5, 0), p(5, 9, 3)));

    // Zéro couche n'est pas un nombre de couches : la saisie part, la face
    // reste.
    let mut e = fermee(SOL, &RECT);
    e.touche(Touche::Chiffre(0), false, false);
    e.touche(Touche::Entree, false, false);
    assert!(e.demande.is_none());
    assert_eq!(e.message, "des couches se comptent à partir de 1");
    assert!(e.saisie.vide() && e.volume_en_main.poussee.is_some());
}

/// Une souris emmenée très loin s'arrête au plafond des couches, et un nombre
/// démesuré aussi : ce que l'écran annonce est ce qui partira.
#[test]
fn un_geste_demesure_s_arrete_au_plafond() {
    let face = [[0, 0], [3, 0], [3, 2], [0, 2]];
    let mut e = fermee(MUR_EST, &face);
    e.tirer_volume(&vers([20.0, 1.5, -30.0], [11.0, 1.5, 1.5]), 1.0, CENTRE);
    let loin = vers([5000.0, 1.5, -30.0], [5000.0, 1.5, 1.5]);
    assert!(e.tirer_volume(&loin, 1.0, CENTRE));
    assert_eq!(couches(&e), COUCHES_MAX);
    assert!(
        e.message.contains(&format!("{COUCHES_MAX} couche")),
        "{}",
        e.message
    );
    let fin = 11 + COUCHES_MAX - 1;
    let c = e.relacher_volume().unwrap();
    assert_eq!(ce_qui_part(&c).2, boite(p(11, 0, 0), p(fin, 2, 3)));

    let mut e = fermee(MUR_EST, &face);
    for _ in 0..6 {
        e.touche(Touche::Chiffre(9), false, false);
    }
    e.touche(Touche::Entree, false, false);
    let c = e.demande.take().unwrap();
    assert_eq!(ce_qui_part(&c).2, boite(p(11, 0, 0), p(fin, 2, 3)));
}

/// **Sur un mur, le même geste** : la face se trace en (z, y) et les messages
/// nomment les coordonnées du MUR ; tirée, elle sort vers l'est ; poussée,
/// elle entre dans le mur, en commençant par sa propre case.
#[test]
fn sur_un_mur_la_face_se_trace_en_z_et_y() {
    let mut e = volume();
    assert!(cliquer(&mut e, [0, 60], MUR_EST).is_none());
    assert!(e.message.contains("z 0, y 60"), "{}", e.message);
    assert_eq!(e.noms_du_trace(), ["z", "y"]);
    for q in [[3, 60], [3, 65], [0, 65], [0, 60]] {
        cliquer(&mut e, q, MUR_EST);
    }
    e.volume_en_main.poussee.as_mut().unwrap().couches = 2;
    assert_eq!(
        e.texte_du_volume().unwrap(),
        "tirée de 2 couche(s) vers l'est : 48 case(s) à poser"
    );
    let (_, _, bornes, n) = ce_qui_part(&e.poser_volume().unwrap());
    assert_eq!((bornes, n), (boite(p(11, 60, 0), p(12, 65, 3)), 48));

    let mut e = fermee(MUR_EST, &[[0, 60], [3, 60], [3, 65], [0, 65]]);
    e.volume_en_main.poussee.as_mut().unwrap().couches = -3;
    assert!(e.texte_du_volume().unwrap().contains("vers l'ouest"));
    let (op, _, bornes, _) = ce_qui_part(&e.poser_volume().unwrap());
    assert_eq!((op, bornes), ("peindre", boite(p(8, 60, 0), p(10, 65, 3))));
}

/// **Ce qui sort du monde n'est pas posé, et la fiche le compte déjà** : un
/// mur tracé à cheval sur le plafond ne compte que ce qui est dessous ; une
/// face tout entière au-dessus ne se ferme pas ; un sol tiré au-delà du
/// plafond reste en main — poussé, il creuse.
#[test]
fn ce_qui_sort_du_monde_n_est_pas_pose() {
    let h = volume().hauteur_du_monde();
    let (bas, haut) = (h.max_y - 4, h.max_y + 5);
    let mut e = fermee(MUR_EST, &[[0, bas], [3, bas], [3, haut], [0, haut]]);
    assert_eq!(e.volume_en_main.poussee.as_ref().unwrap().cases, 4 * 5);
    e.volume_en_main.poussee.as_mut().unwrap().couches = 2;
    let (_, _, bornes, n) = ce_qui_part(&e.poser_volume().unwrap());
    assert_eq!((bornes, n), (boite(p(11, bas, 0), p(12, h.max_y, 3)), 40));

    let mut e = volume();
    let dehors = [[0, haut], [3, haut], [3, haut + 2], [0, haut + 2]];
    for q in dehors {
        cliquer(&mut e, q, MUR_EST);
    }
    cliquer(&mut e, dehors[0], MUR_EST);
    assert!(e.volume_en_main.poussee.is_none(), "{}", e.message);
    assert!(e.message.contains("hors du monde"), "{}", e.message);
    assert_eq!(
        e.polyligne.points.len(),
        4,
        "refusée, la face garde ses points"
    );

    let toit = PlanDeVolume {
        face: Direction::PlusY,
        frontiere: h.max_y + 1,
    };
    let mut e = fermee(toit, &RECT);
    e.touche(Touche::Chiffre(2), false, false);
    e.touche(Touche::Entree, false, false);
    assert!(e.demande.is_none());
    assert!(e.message.contains("sort du monde"), "{}", e.message);
    assert!(
        e.volume_en_main.poussee.is_some(),
        "refusé, il reste en main"
    );
    assert!(
        e.saisie.vide(),
        "les couches refusées ne restent pas tapées"
    );
    e.volume_en_main.poussee.as_mut().unwrap().couches = -2;
    let (_, _, bornes, _) = ce_qui_part(&e.poser_volume().expect("poussé, il creuse"));
    assert_eq!(bornes, boite(p(0, h.max_y - 1, 0), p(5, h.max_y, 3)));
}

/// **Le refus se dit AVANT d'envoyer, par la règle du générateur** — phrase
/// comprise : un contour démesuré ne se ferme pas, un volume qui passerait le
/// plafond de mémoire ne part pas, et l'un comme l'autre restent en main.
#[test]
fn le_refus_est_celui_du_generateur() {
    let h = volume().hauteur_du_monde();
    let monde = (h.min_y, h.max_y);
    let geant = [[0, 0], [299_999, 0], [299_999, 299_999], [0, 299_999]];
    let attendu = prisme(&geant, 1, 0, 0, monde).expect_err("trop long");
    let mut e = volume();
    e.volume_en_main.plan = Some(SOL);
    e.polyligne.points = geant.to_vec();
    e.agir(Action::Finir);
    assert_eq!(e.message, attendu.to_string());
    assert!(e.volume_en_main.poussee.is_none());
    assert_eq!(e.polyligne.points.len(), 4);

    // Un mur de 2 048 blocs sur toute la hauteur : une couche passe, mille
    // non.
    let mur = [[0, h.min_y], [2047, h.min_y], [2047, h.max_y], [0, h.max_y]];
    let mut e = volume();
    e.volume_en_main.plan = Some(MUR_EST);
    e.polyligne.points = mur.to_vec();
    e.agir(Action::Finir);
    assert!(e.volume_en_main.poussee.is_some(), "{}", e.message);
    let (w0, w1) = MUR_EST.couches(COUCHES_MAX).unwrap();
    let attendu = prisme(&mur, 0, w0, w1, monde).expect_err("trop gros");
    e.volume_en_main.poussee.as_mut().unwrap().couches = COUCHES_MAX;
    assert!(e.poser_volume().is_none());
    assert_eq!(e.message, attendu.to_string());
    assert!(
        e.volume_en_main.poussee.is_some(),
        "refusé, il reste en main"
    );
}

/// **Le droit rouvre, puis retire** : une face fermée se rouvre en gardant
/// ses points ; chaque clic droit suivant en retire un, et le dernier parti
/// rend le plan — la face suivante en prendra un autre.
#[test]
fn le_droit_rouvre_la_face_puis_retire_ses_points() {
    let mut e = fermee(SOL, &RECT);
    e.touche(Touche::Chiffre(3), false, false);
    assert!(e.retirer_point());
    assert!(e.volume_en_main.poussee.is_none() && e.saisie.vide());
    assert_eq!(e.polyligne.points.len(), 4);
    assert!(e.message.contains("rouverte"), "{}", e.message);
    for n in (0..4).rev() {
        assert!(e.retirer_point());
        assert_eq!(e.polyligne.points.len(), n);
        assert_eq!(e.volume_en_main.plan.is_some(), n > 0, "{n} point(s)");
    }
    assert!(!e.retirer_point(), "plus rien à retirer");
}

/// **Un clic sans rien dessous le DIT** — sans face à viser, puis sans le
/// plan fixé sous la souris — et ne pose rien ; Entrée sans point non plus.
#[test]
fn rien_sous_le_curseur_le_dit() {
    let mut e = volume();
    assert!(e.cliquer_volume().is_none());
    assert_eq!(
        e.message,
        "rien sous le curseur : viser une face, ou le plan de référence"
    );
    assert!(e.volume_en_main.vide() && e.polyligne.points.is_empty());
    e.agir(Action::Finir);
    assert_eq!(e.message, "rien à fermer : poser des points sur une face");
    assert!(e.demande.is_none() && e.volume_en_main.poussee.is_none());

    cliquer(&mut e, [0, 0], SOL);
    e.vise.pour_le_volume = None;
    assert!(e.cliquer_volume().is_none());
    assert_eq!(e.message, "le plan de la face n'est pas sous le curseur");
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    assert_eq!(e.volume_en_main.plan, Some(SOL));
}

/// Échap abandonne la face, commencée ou fermée ; le réglage reste.
#[test]
fn echap_abandonne_le_volume_et_garde_le_reglage() {
    let mut e = fermee(SOL, &RECT);
    e.volume_en_main.garder = true;
    e.touche(Touche::Chiffre(3), false, false);
    assert!(e.abandonner());
    assert!(e.volume_en_main.vide() && e.polyligne.points.is_empty() && e.saisie.vide());
    assert!(e.volume_en_main.garder);
    assert_eq!(e.message, "volume abandonné");

    let mut e = volume();
    cliquer(&mut e, [0, 0], SOL);
    assert!(e.abandonner());
    assert!(e.volume_en_main.vide() && e.polyligne.points.is_empty());
    assert_eq!(e.volume_en_main.plan, None);
    assert_eq!(e.message, "volume abandonné");
}

/// Passer en Édition ROUVRE la face tirée — elle suivrait une souris qu'on
/// ne regarde plus — et garde ses points, comme un tracé ; revenu en
/// Conception, le premier point la referme.
#[test]
fn passer_en_edition_rouvre_la_face() {
    let mut e = fermee(SOL, &RECT);
    e.touche(Touche::Chiffre(3), false, false);
    e.choisir_mode(Mode::Edition);
    assert!(e.volume_en_main.poussee.is_none() && e.saisie.vide());
    assert_eq!(
        (e.polyligne.points.len(), e.volume_en_main.plan),
        (4, Some(SOL))
    );
    // En Édition, Entrée ne referme pas une face qu'on ne voit plus.
    e.agir(Action::Finir);
    assert!(e.volume_en_main.poussee.is_none() && e.demande.is_none());
    e.choisir_mode(Mode::Conception);
    assert!(cliquer(&mut e, [0, 0], SOL).is_none());
    assert!(e.volume_en_main.poussee.is_some(), "{}", e.message);
}

/// Changer d'outil lâche la face — commencée ou fermée —, le réglage reste ;
/// et le Volume allume le plan de référence, où l'on trace quand il n'y a
/// encore rien à viser.
#[test]
fn changer_d_outil_lache_la_face_et_garde_le_reglage() {
    let mut e = Etat::cadre([0.0; 3], [64.0; 3], 1.0);
    e.plan.actif = false;
    e.mode = Mode::Conception;
    e.choisir_outil(Outil::Volume);
    assert!(e.plan.actif);

    let mut e = fermee(SOL, &RECT);
    e.volume_en_main.garder = true;
    e.choisir_outil(Outil::Mur);
    assert!(e.volume_en_main.vide() && e.polyligne.points.is_empty());
    assert!(e.volume_en_main.garder);
}

/// **En rectangle, deux coins ferment la face** — ou « 5,3 » puis Entrée
/// après le premier ; une fois la face fermée, la virgule n'a plus de sens.
#[test]
fn en_rectangle_deux_coins_ferment_la_face() {
    let mut e = volume();
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Rectangle));
    cliquer(&mut e, [0, 0], SOL);
    assert!(e.message.contains("coin 1 : x 0, z 0"), "{}", e.message);
    cliquer(&mut e, [5, 3], SOL);
    assert_eq!(e.volume_en_main.poussee.as_ref().expect("fermée").cases, 24);
    assert_eq!(
        e.polyligne.points.len(),
        4,
        "la face, ce sont ses quatre coins"
    );

    // Refusé — tout entier au-dessus du monde —, il garde son premier coin.
    let haut = e.hauteur_du_monde().max_y + 5;
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Rectangle);
    cliquer(&mut e, [0, haut], MUR_EST);
    cliquer(&mut e, [3, haut + 2], MUR_EST);
    assert!(e.message.contains("hors du monde"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, haut]]);
    assert!(e.volume_en_main.poussee.is_none());

    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Rectangle);
    cliquer(&mut e, [0, 0], SOL);
    montrer(&mut e, [9, 9], SOL);
    for t in [
        Touche::Chiffre(5),
        Touche::Virgule,
        Touche::Chiffre(3),
        Touche::Entree,
    ] {
        assert_eq!(e.touche(t, false, false), Reaction::Prise);
    }
    assert_eq!(e.volume_en_main.poussee.as_ref().expect("fermée").cases, 15);
    e.touche(Touche::Chiffre(2), false, false);
    e.touche(Touche::Virgule, false, false);
    assert!(e.message.contains("une seule longueur"), "{}", e.message);
}

/// **Une figure ferme la face au second point** — un cercle sur le sol, un
/// polygone sur un mur — et la face compte les cases du générateur ;
/// rouverte, elle revient à son PREMIER point, pas à ses sommets : on n'a
/// cliqué que deux fois.
#[test]
fn une_figure_ferme_la_face_et_rouverte_revient_a_son_premier_point() {
    use tf_ops::figure;
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, [0, 0], SOL);
    assert!(e.message.contains("centre : x 0, z 0"), "{}", e.message);
    cliquer(&mut e, [7, 0], SOL);
    let disque = figure::cercle([0, 0], 7).unwrap();
    assert_eq!(e.polyligne.points, disque);
    let x = e.volume_en_main.poussee.clone().expect("fermée");
    assert_eq!(x.premier_point, Some([0, 0]));
    assert_eq!(
        e.figure_en_cours(),
        None,
        "la face fermée n'est plus une figure en cours"
    );
    let cases = (-7i32..=7)
        .flat_map(|a| (-7i32..=7).map(move |b| a * a + b * b))
        .filter(|&d| d <= 7 * 7 + 7)
        .count() as u64;
    assert_eq!(x.cases, cases, "le disque de WorldEdit, d² ≤ r² + r");

    assert!(e.retirer_point());
    assert!(e.volume_en_main.poussee.is_none());
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    assert!(e.message.contains("refait la figure"), "{}", e.message);
    // Un autre second point refait la figure ; Entrée vaut le clic.
    montrer(&mut e, [0, 3], SOL);
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    assert_eq!(e.polyligne.points, figure::cercle([0, 0], 3).unwrap());
    assert!(e.volume_en_main.poussee.is_some(), "{}", e.message);

    // Sur un mur, le polygone se trace dans SON plan : en z et en y.
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Polygone);
    e.cotes_du_polygone = 5;
    cliquer(&mut e, [4, 70], MUR_EST);
    cliquer(&mut e, [4, 79], MUR_EST);
    let attendu = figure::polygone([4, 70], 9, 5, figure::pas_le_plus_proche(5, 0, 9)).unwrap();
    assert_eq!(e.polyligne.points, attendu);
    let x = e.volume_en_main.poussee.as_mut().expect("fermée");
    x.couches = 2;
    let (op, _, b, n) = ce_qui_part(&e.poser_volume().unwrap());
    assert_eq!(op, "poser");
    assert_eq!(
        (b.min.x, b.max.x),
        (11, 12),
        "tiré vers l'est, depuis x = 11"
    );
    let face = tf_ops::trace::dalle(&attendu, 0, 1).unwrap().cases();
    assert_eq!(n, 2 * face, "deux couches de la face");
}

/// **En arc, la face d'un volume est le SECTEUR** : une face est une
/// surface, toujours fermée — la part de tarte, et c'est elle que le
/// pousser-tirer étire. Un quart de tour en diagonale : le quart de disque
/// d'un coin arrondi.
#[test]
fn en_arc_la_face_d_un_volume_est_le_secteur() {
    use tf_ops::figure;
    let mut e = volume();
    e.angle_de_l_arc = 90;
    e.choisir_mode_de_trace(ModeDeTrace::Arc);
    assert!(e.message.contains("secteur de 90°"), "{}", e.message);
    assert!(e.figure_fermee());
    cliquer(&mut e, [0, 0], SOL);
    cliquer(&mut e, [6, 6], SOL);
    assert_eq!(
        e.polyligne.points,
        figure::secteur([0, 0], 8, 1, 90).unwrap()
    );
    let quart = (0i32..=8)
        .flat_map(|a| (0i32..=8).map(move |b| a * a + b * b))
        .filter(|&d| d <= 8 * 8 + 8)
        .count() as u64;
    let x = e.volume_en_main.poussee.as_mut().expect("fermée");
    assert_eq!(x.cases, quart, "le quart du disque de WorldEdit");
    x.couches = 3;
    let (op, _, _, n) = ce_qui_part(&e.poser_volume().unwrap());
    assert_eq!(op, "poser");
    assert_eq!(n, 3 * quart, "trois couches du quart de disque");
}

/// **Une face de figure refusée reste ouverte sur son premier point** —
/// trop grande, ou hors du monde.
#[test]
fn une_face_de_figure_refusee_garde_son_premier_point() {
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, [0, 0], SOL);
    cliquer(&mut e, [0, 900], SOL);
    assert!(e.message.contains("trop grande"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    assert!(e.volume_en_main.poussee.is_none());

    let haut = e.hauteur_du_monde().max_y + 20;
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Ellipse);
    cliquer(&mut e, [0, haut], MUR_EST);
    cliquer(&mut e, [9, haut + 6], MUR_EST);
    assert!(e.message.contains("hors du monde"), "{}", e.message);
    assert_eq!(e.polyligne.points, vec![[0, haut]]);
    assert!(e.volume_en_main.poussee.is_none());
}

/// « Garder ce qui est bâti » : tiré, le volume ne remplit que l'AIR ;
/// poussé, il creuse quand même — creuser n'a rien à garder. Et c'est le
/// bloc EN MAIN qui part.
#[test]
fn garder_ne_remplit_que_l_air_et_le_bloc_est_celui_en_main() {
    let mut e = fermee(SOL, &RECT);
    e.volume_en_main.garder = true;
    e.bloc_tirage = "minecraft:oak_planks".into();
    e.volume_en_main.poussee.as_mut().unwrap().couches = 2;
    let (op, bloc, _, _) = ce_qui_part(&e.poser_volume().unwrap());
    assert_eq!((op, bloc.as_str()), ("ajouter", "minecraft:oak_planks"));

    let mut e = fermee(SOL, &RECT);
    e.volume_en_main.garder = true;
    e.volume_en_main.poussee.as_mut().unwrap().couches = -2;
    assert_eq!(ce_qui_part(&e.poser_volume().unwrap()).0, "peindre");
}

// ── la visée ────────────────────────────────────────────────────────────────

/// Un sol de 16 × 16 en y = 9, et un pilier qui monte devant.
fn sol_et_pilier(c: [i32; 3]) -> bool {
    let sol = c[1] == 9 && (0..16).contains(&c[0]) && (0..16).contains(&c[2]);
    let pilier = c[0] == 8 && c[2] == 3 && (10..20).contains(&c[1]);
    sol || pilier
}

/// **Avant le premier point, le volume prend la face sous la souris ; après,
/// il vise SON plan, même derrière ce qui le cache** — un volume se trace
/// sur sa face comme un mur sur son niveau.
#[test]
fn le_plan_fixe_se_vise_derriere_ce_qui_le_cache() {
    let mut e = volume();
    e.relever_vise(
        &vers([4.5, 30.0, -10.0], [4.5, 10.0, 4.5]),
        1.0,
        Some(CENTRE),
        64.0,
        &sol_et_pilier,
    );
    assert_eq!(
        e.vise.pour_le_volume,
        Some(([4, 4], SOL)),
        "le dessus du sol"
    );

    // Le pilier devant : avant tout point, c'est SA face.
    let derriere = vers([8.5, 25.0, -10.0], [8.5, 15.0, 3.0]);
    e.relever_vise(&derriere, 1.0, Some(CENTRE), 64.0, &sol_et_pilier);
    assert_eq!(e.vise.case, Some(p(8, 15, 3)));
    let nord = PlanDeVolume {
        face: Direction::MoinsZ,
        frontiere: 3,
    };
    assert_eq!(e.vise.pour_le_volume, Some(([8, 15], nord)));

    // Le plan du sol fixé, la même souris vise le sol DERRIÈRE le pilier.
    e.relever_vise(
        &vers([4.5, 30.0, -10.0], [4.5, 10.0, 4.5]),
        1.0,
        Some(CENTRE),
        64.0,
        &sol_et_pilier,
    );
    assert!(e.cliquer_volume().is_none());
    assert_eq!(e.volume_en_main.plan, Some(SOL));
    e.relever_vise(&derriere, 1.0, Some(CENTRE), 64.0, &sol_et_pilier);
    assert_eq!(
        e.vise.case,
        Some(p(8, 15, 3)),
        "le pilier reste ce qu'on voit"
    );
    assert_eq!(e.vise.pour_le_volume, Some(([8, 9], SOL)));
}

/// Dans le vide, le volume se trace sur le plan de référence : sa face du
/// haut.
#[test]
fn dans_le_vide_le_volume_se_trace_sur_le_plan_de_reference() {
    let mut e = volume();
    e.plan.y = 64;
    let cam = vers([0.5, 80.0, -10.0], [0.5, 64.0, 2.5]);
    e.relever_vise(&cam, 1.0, Some(CENTRE), 64.0, &|_| false);
    let attendu = PlanDeVolume {
        face: Direction::PlusY,
        frontiere: 64,
    };
    assert_eq!(e.vise.pour_le_volume, Some(([0, 2], attendu)));
}

// ── l'aperçu et le fil ──────────────────────────────────────────────────────

/// **L'aperçu borde ce que le volume occupera** : à la face et à l'arrivée,
/// le contour de l'union des cases — pas le polygone cliqué —, une arête à
/// chaque coin, et ses bornes sont celles des cases que le fil rangera (la
/// face à un cheveu près, d'où le trait ne se bat pas avec elle).
#[test]
fn l_apercu_borde_les_cases_que_le_fil_rangera() {
    let triangle = [[0, 0], [6, 0], [6, 4]];
    for n in [3, -2] {
        let mut e = fermee(SOL, &triangle);
        e.volume_en_main.poussee.as_mut().unwrap().couches = n;
        let x = e.volume_en_main.poussee.clone().unwrap();
        let l = geste_en_cours(&e);
        let mut coins: Vec<[i64; 2]> = x.contour.iter().flat_map(|&(a, b)| [a, b]).collect();
        coins.sort_unstable();
        coins.dedup();
        assert_eq!(
            l.sommets.len(),
            2 * (2 * x.contour.len() + coins.len()),
            "{n}"
        );
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for s in &l.sommets {
            for k in 0..3 {
                lo[k] = lo[k].min(s.position[k]);
                hi[k] = hi[k].max(s.position[k]);
            }
        }
        let (_, _, b, _) = ce_qui_part(&e.poser_volume().unwrap());
        assert_eq!([lo[0], lo[2]], [b.min.x as f32, b.min.z as f32], "{n}");
        assert_eq!(
            [hi[0], hi[2]],
            [b.max.x as f32 + 1.0, b.max.z as f32 + 1.0],
            "{n}"
        );
        let (y0, y1) = (b.min.y as f32, b.max.y as f32 + 1.0);
        if n > 0 {
            assert!(
                (lo[1] - y0).abs() < 0.05 && hi[1] == y1,
                "{n} : {lo:?} {hi:?}"
            );
        } else {
            assert!(
                lo[1] == y0 && (hi[1] - y1).abs() < 0.05,
                "{n} : {lo:?} {hi:?}"
            );
        }
    }
}

/// En traçant, tout se dessine SUR la face : les points, l'élastique, la
/// case visée.
#[test]
fn en_tracant_tout_se_dessine_sur_la_face() {
    let mut e = volume();
    cliquer(&mut e, [0, 0], MUR_EST);
    cliquer(&mut e, [5, 0], MUR_EST);
    montrer(&mut e, [5, 3], MUR_EST);
    let l = geste_en_cours(&e);
    assert!(!l.sommets.is_empty());
    for s in &l.sommets {
        assert!((s.position[0] - 11.03).abs() < 1e-3, "{:?}", s.position);
    }
}

/// Les segments d'un aperçu : leurs deux bouts et leur couleur.
fn segments(l: &tf_render::Lignes) -> Vec<([f32; 3], [f32; 3], u32)> {
    l.sommets
        .chunks(2)
        .map(|s| {
            assert_eq!(s[0].couleur, s[1].couleur, "un segment a UNE couleur");
            (s[0].position, s[1].position, s[0].couleur)
        })
        .collect()
}

/// Un segment comme un ensemble les compare : bouts au bit près, dans un
/// ordre fixe — le sens du tracé ne dit rien.
type Trait = ([u32; 3], [u32; 3], u32);

fn trait_de(a: [f32; 3], b: [f32; 3], c: u32) -> Trait {
    let (a, b) = (a.map(f32::to_bits), b.map(f32::to_bits));
    (a.min(b), a.max(b), c)
}

/// Les traits d'un aperçu, triés : comparables à ce qu'on attend, quel que
/// soit l'ordre où il les pose.
fn traits(l: &tf_render::Lignes) -> Vec<Trait> {
    let mut v: Vec<Trait> = segments(l)
        .into_iter()
        .map(|(a, b, c)| trait_de(a, b, c))
        .collect();
    v.sort_unstable();
    v
}

fn tries(mut v: Vec<Trait>) -> Vec<Trait> {
    v.sort_unstable();
    v
}

/// Le plan d'un trait d'aperçu : un cheveu DEVANT la face, du côté où elle
/// regarde — par la même arithmétique que l'aperçu, donc au bit près.
fn devant(plan: PlanDeVolume) -> f32 {
    plan.frontiere as f32 + if plan.face.positif() { 0.03 } else { -0.03 }
}

/// Le centre de la case `q` de la face, un cheveu devant elle.
fn centre(plan: PlanDeVolume, q: [i32; 2]) -> [f32; 3] {
    plan.coin(q[0] as f32 + 0.5, q[1] as f32 + 0.5, devant(plan))
}

/// Le carré de la case `q` sur la face : quatre côtés.
fn carre(plan: PlanDeVolume, q: [i32; 2], c: u32) -> Vec<Trait> {
    let (u, v, w) = (q[0] as f32, q[1] as f32, devant(plan));
    let k = [
        plan.coin(u, v, w),
        plan.coin(u + 1.0, v, w),
        plan.coin(u + 1.0, v + 1.0, w),
        plan.coin(u, v + 1.0, w),
    ];
    (0..4).map(|i| trait_de(k[i], k[(i + 1) % 4], c)).collect()
}

const AMBRE: u32 = 0xff40_c4ff;
const ELASTIQUE: u32 = 0xaa8c_dcff;

/// **L'aperçu dit ce que le geste FERA** : la face en blanc — appuyé tant
/// qu'elle n'a pas bougé —, l'arrivée et les arêtes qui l'y relient en ambre
/// pour un volume tiré, en rouge pour un volume creusé ; une arête par coin,
/// droite, de la face à l'arrivée.
#[test]
fn la_couleur_de_l_apercu_dit_ce_que_le_geste_fera() {
    assert_eq!(AMBRE, tf_render::rgba(255, 196, 64, 255));
    let blanc = |a| tf_render::rgba(255, 255, 255, a);
    let rouge = tf_render::rgba(255, 120, 120, 255);
    let y0 = devant(SOL);
    let a_la = |y: f32, q: [f32; 3]| (q[1] - y).abs() < 1e-3;
    for (n, face, arrivee) in [
        (0, blanc(200), None),
        (3, blanc(90), Some((AMBRE, 13.0))),
        (-2, blanc(90), Some((rouge, 8.0))),
    ] {
        let mut e = fermee(SOL, &RECT);
        e.volume_en_main.poussee.as_mut().unwrap().couches = n;
        let x = e.volume_en_main.poussee.clone().unwrap();
        let (mut a_la_face, mut a_l_arrivee, mut aretes) = (0, 0, 0);
        for (a, b, c) in segments(&geste_en_cours(&e)) {
            if a_la(y0, a) && a_la(y0, b) {
                assert_eq!(c, face, "{n}");
                a_la_face += 1;
                continue;
            }
            let (couleur, y) = arrivee.expect("à zéro couche, rien que la face");
            assert_eq!(c, couleur, "{n}");
            if a_la(y, a) && a_la(y, b) {
                a_l_arrivee += 1;
            } else {
                assert!(a_la(y0, a) && a_la(y, b), "{n} : de la face à l'arrivée");
                assert_eq!([a[0], a[2]], [b[0], b[2]], "{n} : le long de la normale");
                aretes += 1;
            }
        }
        assert_eq!(a_la_face, x.contour.len(), "{n}");
        if arrivee.is_some() {
            assert_eq!(a_l_arrivee, x.contour.len(), "{n}");
            assert_eq!(aretes, 4, "{n} : un rectangle a quatre coins");
        }
    }
}

/// **En traçant, l'aperçu montre le tracé** : les côtés posés en ambre, de
/// centre de case à centre de case ; l'élastique vers la souris et la
/// fermeture vers le premier point, plus pâles ; la case visée, un carré sur
/// la face. Rien de plus : pas d'élastique quand la souris est sur le dernier
/// point, pas de fermeture avant trois points.
#[test]
fn en_tracant_l_apercu_montre_le_trace() {
    let c = |q| centre(SOL, q);
    let mut e = volume();
    for q in [[0, 0], [5, 0], [5, 3]] {
        cliquer(&mut e, q, SOL);
    }
    montrer(&mut e, [0, 3], SOL);
    let mut attendu = vec![
        trait_de(c([0, 0]), c([5, 0]), AMBRE),
        trait_de(c([5, 0]), c([5, 3]), AMBRE),
        trait_de(c([5, 3]), c([0, 3]), ELASTIQUE),
        trait_de(c([5, 3]), c([0, 0]), ELASTIQUE),
    ];
    attendu.extend(carre(SOL, [0, 3], AMBRE));
    assert_eq!(traits(&geste_en_cours(&e)), tries(attendu));

    // La souris sur le dernier point : pas d'élastique de longueur nulle.
    montrer(&mut e, [5, 3], SOL);
    let mut attendu = vec![
        trait_de(c([0, 0]), c([5, 0]), AMBRE),
        trait_de(c([5, 0]), c([5, 3]), AMBRE),
        trait_de(c([5, 3]), c([0, 0]), ELASTIQUE),
    ];
    attendu.extend(carre(SOL, [5, 3], AMBRE));
    assert_eq!(traits(&geste_en_cours(&e)), tries(attendu));

    // Deux points : pas encore de fermeture.
    let mut e = volume();
    for q in [[0, 0], [5, 0]] {
        cliquer(&mut e, q, SOL);
    }
    montrer(&mut e, [5, 3], SOL);
    let mut attendu = vec![
        trait_de(c([0, 0]), c([5, 0]), AMBRE),
        trait_de(c([5, 0]), c([5, 3]), ELASTIQUE),
    ];
    attendu.extend(carre(SOL, [5, 3], AMBRE));
    assert_eq!(traits(&geste_en_cours(&e)), tries(attendu));
}

/// En rectangle, l'élastique EST le rectangle : quatre côtés, un seul s'il
/// est aplati, aucun tant que la souris est sur le premier coin.
#[test]
fn en_rectangle_l_elastique_est_le_rectangle() {
    let c = |q| centre(SOL, q);
    let mut e = volume();
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Rectangle));
    cliquer(&mut e, [0, 0], SOL);
    let cotes = |coins: &[[i32; 2]]| -> Vec<Trait> {
        let n = coins.len();
        (0..n)
            .map(|i| trait_de(c(coins[i]), c(coins[(i + 1) % n]), ELASTIQUE))
            .collect()
    };
    for (souris, attendu) in [
        ([0, 0], vec![]),
        ([5, 0], vec![trait_de(c([0, 0]), c([5, 0]), ELASTIQUE)]),
        ([5, 3], cotes(&[[0, 0], [5, 0], [5, 3], [0, 3]])),
    ] {
        montrer(&mut e, souris, SOL);
        let mut attendu = attendu;
        attendu.extend(carre(SOL, souris, AMBRE));
        assert_eq!(traits(&geste_en_cours(&e)), tries(attendu), "{souris:?}");
    }
}

/// **En figure, l'élastique EST la figure**, fermée : un cercle, un polygone
/// et un secteur y ajoutent leur rayon, du centre à la souris ; une ellipse
/// sa BOÎTE, pâle — c'est elle que les deux coins désignent. Trop grande,
/// la figure ne se dessine pas, et le rayon seul dit jusqu'où l'on est
/// allé.
#[test]
fn en_figure_l_elastique_est_la_figure() {
    use tf_ops::figure;
    let c = |q| centre(SOL, q);
    let tour = |coins: &[[i32; 2]], couleur: u32| -> Vec<Trait> {
        let n = coins.len();
        (0..n)
            .map(|i| trait_de(c(coins[i]), c(coins[(i + 1) % n]), couleur))
            .collect()
    };
    let pale = tf_render::rgba(255, 220, 140, 80);
    let cas = [
        (
            ModeDeTrace::Cercle,
            [4, 3],
            figure::cercle([0, 0], 5).unwrap(),
            vec![trait_de(c([0, 0]), c([4, 3]), ELASTIQUE)],
        ),
        (
            ModeDeTrace::Polygone,
            [0, -6],
            figure::polygone([0, 0], 6, 8, figure::pas_le_plus_proche(8, 0, -6)).unwrap(),
            vec![trait_de(c([0, 0]), c([0, -6]), ELASTIQUE)],
        ),
        (
            ModeDeTrace::Ellipse,
            [9, 5],
            figure::ellipse([0, 0], [9, 5]).unwrap(),
            tour(&[[0, 0], [9, 0], [9, 5], [0, 5]], pale),
        ),
        (
            ModeDeTrace::Arc,
            [-5, -5],
            figure::secteur([0, 0], 7, 5, 180).unwrap(),
            vec![trait_de(c([0, 0]), c([-5, -5]), ELASTIQUE)],
        ),
    ];
    // Aplatie, l'ellipse est un segment, tracé UNE fois, et sans boîte — la
    // figure est sa boîte ; sur le premier coin, rien que la case visée.
    for (souris, attendu) in [
        ([9, 0], vec![trait_de(c([0, 0]), c([9, 0]), ELASTIQUE)]),
        ([0, 0], Vec::new()),
    ] {
        let mut e = volume();
        e.choisir_mode_de_trace(ModeDeTrace::Ellipse);
        cliquer(&mut e, [0, 0], SOL);
        montrer(&mut e, souris, SOL);
        let mut attendu = attendu;
        attendu.extend(carre(SOL, souris, AMBRE));
        assert_eq!(traits(&geste_en_cours(&e)), tries(attendu), "{souris:?}");
    }
    for (m, souris, f, extra) in cas {
        let mut e = volume();
        e.choisir_mode_de_trace(m);
        cliquer(&mut e, [0, 0], SOL);
        montrer(&mut e, souris, SOL);
        let mut attendu = tour(&f, ELASTIQUE);
        attendu.extend(extra);
        attendu.extend(carre(SOL, souris, AMBRE));
        assert_eq!(traits(&geste_en_cours(&e)), tries(attendu), "{m:?}");
    }
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, [0, 0], SOL);
    montrer(&mut e, [700, 0], SOL);
    let mut attendu = vec![trait_de(c([0, 0]), c([700, 0]), ELASTIQUE)];
    attendu.extend(carre(SOL, [700, 0], AMBRE));
    assert_eq!(traits(&geste_en_cours(&e)), tries(attendu));
}

/// **R pendant le pousser-tirer d'une face de figure** prépare déjà la
/// figure suivante : la face reste en main, et rouverte elle revient à son
/// premier point, qui sert la nouvelle. Une face de POLYLIGNE rouverte rend
/// tous ses points — R y est refusé, comme au milieu d'une polyligne.
#[test]
fn r_pendant_le_pousser_tirer_prepare_la_figure_suivante() {
    use tf_ops::figure;
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Cercle);
    cliquer(&mut e, [0, 0], SOL);
    cliquer(&mut e, [7, 0], SOL);
    assert!(e.volume_en_main.poussee.is_some());
    assert!(
        e.choisir_mode_de_trace(ModeDeTrace::Polygone),
        "{}",
        e.message
    );
    assert!(e.volume_en_main.poussee.is_some(), "la face reste en main");
    assert!(e.retirer_point());
    assert_eq!(e.polyligne.points, vec![[0, 0]]);
    cliquer(&mut e, [0, 6], SOL);
    let n = e.cotes_du_polygone;
    let attendu = figure::polygone([0, 0], 6, n, figure::pas_le_plus_proche(n, 0, 6)).unwrap();
    assert_eq!(e.polyligne.points, attendu);
    assert!(e.volume_en_main.poussee.is_some(), "{}", e.message);

    let mut e = fermee(SOL, &[[0, 0], [5, 0], [5, 5]]);
    assert!(!e.choisir_mode_de_trace(ModeDeTrace::Cercle));
    assert_eq!(e.mode_de_trace, ModeDeTrace::Polyligne);
    assert!(e.retirer_point());
    assert_eq!(e.polyligne.points.len(), 3, "rouverte, ses trois points");
}

/// **Avant le premier point, la face sous la souris s'annonce** : le carré
/// de sa case — sur la face qui regarde le NORD aussi, un cheveu devant
/// elle, donc du côté des z décroissants.
#[test]
fn avant_le_premier_point_la_case_visee_s_annonce() {
    let nord = PlanDeVolume {
        face: Direction::MoinsZ,
        frontiere: 4,
    };
    for plan in [MUR_EST, nord] {
        let mut e = volume();
        montrer(&mut e, [2, 7], plan);
        let l = geste_en_cours(&e);
        assert_eq!(traits(&l), tries(carre(plan, [2, 7], AMBRE)), "{plan:?}");
        let w = devant(plan);
        assert!(
            l.sommets.iter().all(|s| s.position[plan.axe()] == w),
            "{plan:?}"
        );
    }
    assert!(
        devant(PlanDeVolume {
            face: Direction::MoinsZ,
            frontiere: 4
        }) < 4.0
    );
}

/// Le fil range le prisme par la même règle — et refuse avec ses mots ce qui
/// n'aurait pas dû partir.
#[test]
fn le_fil_range_le_prisme_par_la_meme_regle() {
    let monde = Height {
        min_y: -64,
        max_y: 319,
    };
    let t = Trace::Prisme {
        points: RECT.to_vec(),
        axe: 0,
        couches: (11, 12),
        monde,
    };
    let (bornes, forme) = t.cases().unwrap();
    assert_eq!(bornes, boite(p(11, 0, 0), p(12, 3, 5)));
    let Forme::Cases(cases) = forme else {
        panic!("des cases");
    };
    assert_eq!(cases.len(), 48);
    let attendu = prisme(&RECT, 0, 11, 12, (-64, 319)).unwrap();
    for q in cases.cases() {
        assert!(attendu.contient(q), "{q:?}");
    }

    let hors = Trace::Prisme {
        points: RECT.to_vec(),
        axe: 1,
        couches: (400, 401),
        monde,
    };
    assert_eq!(
        hors.cases().err().as_deref(),
        Some("le volume ne contient aucun bloc")
    );
    let geant = Trace::Prisme {
        points: vec![[0, 0], [299_999, 0], [299_999, 299_999], [0, 299_999]],
        axe: 1,
        couches: (0, 0),
        monde,
    };
    let refus = prisme(
        &[[0, 0], [299_999, 0], [299_999, 299_999], [0, 299_999]],
        1,
        0,
        0,
        (-64, 319),
    )
    .err()
    .unwrap();
    assert_eq!(geant.cases().err(), Some(refus.to_string()));
}

/// **Une face tracée en courbe se ferme sur sa courbe** : celle de
/// `gestes::courbe`, toujours fermée — une face l'est toujours —, que le
/// prisme compte et que le pousser-tirer envoie. Les points cliqués
/// restent ceux du tracé : rouvrir la face les rend, pas les sommets de la
/// courbe, qu'on n'a pas cliqués.
#[test]
fn une_face_en_courbe_se_ferme_sur_sa_courbe() {
    let noeuds = [[0, 0], [14, 2], [16, 12], [2, 14]];
    let f = tf_app::gestes::courbe(&noeuds, None, true).unwrap().0;
    let monde = (-64, 319);
    let attendu = prisme(&f, SOL.axe(), 0, 0, monde).unwrap().cases();
    let mut e = volume();
    assert!(e.choisir_mode_de_trace(ModeDeTrace::Courbe));
    for q in noeuds {
        assert!(cliquer(&mut e, q, SOL).is_none(), "{}", e.message);
    }
    assert!(cliquer(&mut e, noeuds[0], SOL).is_none());
    let x = e.volume_en_main.poussee.as_ref().expect("fermée");
    assert_eq!(x.cases, attendu, "les cases de la courbe fermée");
    assert_eq!(e.polyligne.points, noeuds.to_vec());
    e.touche(Touche::Chiffre(3), false, false);
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let c = e.demande.take().unwrap_or_else(|| panic!("{}", e.message));
    let Commande::Geste {
        trace: Trace::Prisme { points, .. },
        ..
    } = c
    else {
        panic!("pas un prisme : {c:?}");
    };
    assert_eq!(points, f, "le prisme de la courbe");

    // Rouverte, la face rend ses points cliqués.
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Courbe);
    for q in noeuds {
        cliquer(&mut e, q, SOL);
    }
    cliquer(&mut e, noeuds[0], SOL);
    assert!(e.retirer_point());
    assert!(e.volume_en_main.poussee.is_none());
    assert_eq!(e.polyligne.points, noeuds.to_vec());
}

/// **Entrée ferme une face en courbe sur ses points**, la souris ailleurs :
/// une face par points se ferme comme elle se ferme au clic, sans prendre
/// la souris. L'aperçu de la face montre sa courbe, fermée.
#[test]
fn entree_ferme_une_face_en_courbe() {
    let noeuds = [[0, 0], [14, 2], [16, 12], [2, 14]];
    let f = tf_app::gestes::courbe(&noeuds, None, true).unwrap().0;
    let mut e = volume();
    e.choisir_mode_de_trace(ModeDeTrace::Courbe);
    for q in noeuds {
        cliquer(&mut e, q, SOL);
    }
    montrer(&mut e, [30, 30], SOL);
    let v = segments(&geste_en_cours(&e));
    let au = |q: [i32; 2]| {
        SOL.coin(
            q[0] as f32 + 0.5,
            q[1] as f32 + 0.5,
            SOL.frontiere as f32 + 0.03,
        )
    };
    let present = |a: [f32; 3], b: [f32; 3]| {
        v.iter().any(|&(p, q, _)| {
            let proche = |u: [f32; 3], w: [f32; 3]| (0..3).all(|k| (u[k] - w[k]).abs() < 0.02);
            (proche(p, a) && proche(q, b)) || (proche(p, b) && proche(q, a))
        })
    };
    let g = tf_app::gestes::courbe(
        &[noeuds[0], noeuds[1], noeuds[2], noeuds[3], [30, 30]],
        None,
        true,
    )
    .unwrap()
    .0;
    assert!(
        present(au(g[g.len() - 1]), au(g[0])),
        "fermée, souris comprise"
    );
    // Chaque point cliqué marqué d'une croix : ce sont eux que la courbe ne
    // quittera pas, et qu'on retire au clic droit.
    let w = SOL.frontiere as f32 + 0.03;
    for q in noeuds {
        let (u, v) = (q[0] as f32 + 0.25, q[1] as f32 + 0.25);
        assert!(
            present(SOL.coin(u, v, w), SOL.coin(u + 0.5, v + 0.5, w)),
            "croix en {q:?}"
        );
        assert!(
            present(SOL.coin(u + 0.5, v, w), SOL.coin(u, v + 0.5, w)),
            "croix en {q:?}"
        );
    }
    assert_eq!(e.touche(Touche::Entree, false, false), Reaction::Prise);
    let x = e
        .volume_en_main
        .poussee
        .as_ref()
        .expect("fermée par Entrée");
    assert_eq!(
        x.cases,
        prisme(&f, SOL.axe(), 0, 0, (-64, 319)).unwrap().cases()
    );
}

/// **Une face de volume qu'on pousse garde SA vue** — même règle que le
/// tirage : elle suit la souris par la caméra qui l'a fermée.
#[test]
fn une_face_poussee_garde_sa_vue() {
    let e = fermee(SOL, &RECT);
    assert!(e.volume_en_main.poussee.is_some());
    assert!(!e.peut_changer_de_vue());
}
