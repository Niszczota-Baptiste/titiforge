//! Viser : quel bloc, et quelle FACE.
//!
//! Tout ce qui se fait à la souris en dépend — poser un coin, poser un bloc,
//! en casser un, pousser-tirer une face. Et tout s'y trompe de la même
//! façon : d'une case, ou d'un côté.

use tf_mesh::forme::Face;
use tf_render::viser::{ndc_du_pixel, rayon_ecran, viser, PAS_MAX};
use tf_render::Camera;

/// Un monde d'essai : un unique bloc solide.
fn bloc(c: [i32; 3]) -> impl Fn([i32; 3]) -> bool {
    move |p| p == c
}

/// Un plancher plein à y < 0 — le cas le plus courant de tous.
fn plancher(p: [i32; 3]) -> bool {
    p[1] < 0
}

fn vide(_: [i32; 3]) -> bool {
    false
}

// ── la case et la face ──────────────────────────────────────────────────────

/// **La face traversée est celle du côté d'où l'on vient.**
///
/// En avançant vers +X on entre par la face −X. L'inverser ferait poser les
/// blocs de l'autre côté du mur : ça se lit « l'outil vise à côté » et ça ne
/// désigne pas la cause. Les six directions, une par une, parce qu'une seule
/// prouverait seulement qu'un axe est juste.
#[test]
fn on_entre_par_la_face_opposee_au_sens_de_marche() {
    let cible = [5, 0, 0];
    let cas: [([f32; 3], [f32; 3], Face); 6] = [
        ([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], Face::MoinsX),
        ([10.5, 0.5, 0.5], [-1.0, 0.0, 0.0], Face::PlusX),
        ([5.5, -6.5, 0.5], [0.0, 1.0, 0.0], Face::MoinsY),
        ([5.5, 6.5, 0.5], [0.0, -1.0, 0.0], Face::PlusY),
        ([5.5, 0.5, -6.5], [0.0, 0.0, 1.0], Face::MoinsZ),
        ([5.5, 0.5, 6.5], [0.0, 0.0, -1.0], Face::PlusZ),
    ];
    for (o, d, attendue) in cas {
        let t = viser(o, d, 64.0, &bloc(cible)).expect("le rayon doit toucher");
        assert_eq!(t.case, cible, "depuis {o:?} vers {d:?}");
        assert_eq!(t.face, Some(attendue), "depuis {o:?} vers {d:?}");
    }
}

/// **Poser et effacer ne visent pas la même case.**
///
/// Piège payé dans `ExeWorldEdit` : un rayon touche une FACE, donc un plan
/// entre deux cases. `case` est celle qu'on casse, `avant` celle où l'on
/// pose — et `avant` est toujours la voisine par la face traversée. Laisser
/// l'appelant refaire le pas de son côté donne un outil qui pose un bloc DANS
/// le mur une fois sur deux.
#[test]
fn la_case_d_avant_est_la_voisine_par_la_face_touchee() {
    let t = viser([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 64.0, &bloc([5, 0, 0])).unwrap();
    assert_eq!(t.case, [5, 0, 0], "on casse celle-là");
    assert_eq!(t.avant, Some([4, 0, 0]), "on pose dans celle-là");

    // Et la relation tient : avant = case + le pas de la face traversée.
    let p = t.face.unwrap().pas();
    let c = t.case;
    assert_eq!(t.avant, Some([c[0] + p[0], c[1] + p[1], c[2] + p[2]]));
}

/// Un rayon qui part DANS un solide n'a ni face ni case d'avant. Inventer
/// l'une des deux ferait poser un bloc à un endroit arbitraire — et la caméra
/// dans un mur n'est pas un cas rare quand on vole.
#[test]
fn partir_dans_un_solide_ne_rend_ni_face_ni_case_d_avant() {
    let t = viser([5.5, 0.5, 0.5], [1.0, 0.0, 0.0], 64.0, &bloc([5, 0, 0])).unwrap();
    assert_eq!(t.case, [5, 0, 0]);
    assert_eq!(t.avant, None);
    assert_eq!(t.face, None);
    assert_eq!(t.distance, 0.0);
}

// ── les coordonnées négatives ───────────────────────────────────────────────

/// **Le bloc −0,5 est dans la case −1, pas la case 0.**
///
/// L'invariant du dépôt, ici aussi : une division qui tronque vers zéro fait
/// viser la case d'à côté, et seulement du côté négatif. Un défaut qui ne se
/// voit que dans un quart du monde est un défaut qu'on met longtemps à
/// reproduire.
#[test]
fn les_coordonnees_negatives_utilisent_la_division_plancher() {
    // Départ à x = −0,5, donc dans la case −1.
    let t = viser([-0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 64.0, &bloc([-1, 0, 0])).unwrap();
    assert_eq!(t.case, [-1, 0, 0], "on part DANS la case −1");
    assert_eq!(t.avant, None);

    // Et en marchant vers les négatifs.
    let t = viser([2.5, 0.5, 0.5], [-1.0, 0.0, 0.0], 64.0, &bloc([-3, 0, 0])).unwrap();
    assert_eq!(t.case, [-3, 0, 0]);
    assert_eq!(t.avant, Some([-2, 0, 0]));
    assert_eq!(t.face, Some(Face::PlusX));
}

// ── la distance et la portée ────────────────────────────────────────────────

/// La distance est celle du rayon, dans l'unité de la direction. Avec une
/// direction normalisée, elle est en blocs — et c'est ce dont un outil a
/// besoin pour dire « à 42 blocs ».
#[test]
fn la_distance_est_celle_du_rayon() {
    let t = viser([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 64.0, &bloc([5, 0, 0])).unwrap();
    // De x = 0,5 au plan x = 5 : 4,5.
    assert!((t.distance - 4.5).abs() < 1e-4, "distance {}", t.distance);
}

/// **La portée BORNE vraiment.** Un rayon qui va plus loin que la portée ne
/// touche rien : une sélection ne doit pas accrocher un bloc à trois cents
/// mètres parce qu'il se trouvait dans l'axe.
#[test]
fn au_dela_de_la_portee_on_ne_touche_rien() {
    let cible = [100, 0, 0];
    assert!(viser([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 10.0, &bloc(cible)).is_none());
    assert!(viser([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 200.0, &bloc(cible)).is_some());
}

/// Un monde vide ne rend rien, et la boucle s'arrête bien — c'est la portée
/// qui la termine, pas le garde-fou.
#[test]
fn un_monde_vide_ne_touche_rien() {
    assert!(viser([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], 500.0, &vide).is_none());
}

// ── les cas dégénérés ───────────────────────────────────────────────────────

/// **Une entrée dégénérée est refusée TOUT DE SUITE, pas au bout de seize
/// mille pas.**
///
/// Première écriture du test : je vérifiais seulement que le résultat est
/// `None`. Il l'est déjà SANS la garde — `INFINITY > portee` finit par
/// couper, ou le garde-fou. La mutation « retirer la garde » passait donc
/// tous les tests, et c'est le genre de vert qui ne prouve rien.
///
/// Ce que la garde achète n'est pas le résultat, c'est le COÛT : `arrete` est
/// une lecture du MONDE, qui décode des chunks. L'appeler des milliers de
/// fois par image sur un rayon qui ne vise rien est exactement le défaut
/// qu'on ne voit pas avant de profiler. Et avec une origine `NaN`, aucune
/// comparaison n'est vraie — la marche va jusqu'au garde-fou à chaque
/// image.
///
/// On compte donc les appels.
#[test]
fn une_entree_degeneree_ne_touche_pas_le_monde() {
    use std::cell::Cell;
    let cas: [([f32; 3], [f32; 3], f32); 6] = [
        ([0.5, 0.5, 0.5], [0.0, 0.0, 0.0], 64.0),
        ([0.5, 0.5, 0.5], [f32::NAN, 0.0, 1.0], 64.0),
        ([0.5, 0.5, 0.5], [f32::INFINITY, 0.0, 0.0], 64.0),
        ([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], 64.0),
        ([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], -1.0),
        ([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], f32::NAN),
    ];
    for (o, d, p) in cas {
        let appels = Cell::new(0u32);
        let t = viser(o, d, p, &|c| {
            appels.set(appels.get() + 1);
            plancher(c)
        });
        assert!(t.is_none(), "origine {o:?} direction {d:?} portée {p}");
        assert!(
            appels.get() <= 1,
            "origine {o:?} direction {d:?} portée {p} : {} lectures du monde \
             pour un rayon qui ne vise rien",
            appels.get()
        );
    }
}

/// Le même, sur le seul RÉSULTAT — ce qu'un appelant observe.
#[test]
fn une_direction_degeneree_ne_vise_rien() {
    for d in [
        [0.0, 0.0, 0.0],
        [f32::NAN, 0.0, 1.0],
        [f32::INFINITY, 0.0, 0.0],
    ] {
        assert!(
            viser([0.5, 0.5, 0.5], d, 64.0, &plancher).is_none(),
            "direction {d:?}"
        );
    }
    // Une origine non finie non plus, et une portée absurde non plus.
    assert!(viser([f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], 64.0, &plancher).is_none());
    assert!(viser([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], -1.0, &plancher).is_none());
    assert!(viser([0.5, 0.5, 0.5], [1.0, 0.0, 0.0], f32::NAN, &plancher).is_none());
}

/// **Un rayon parfaitement axial ne demande aucun cas particulier.**
///
/// Une composante exactement nulle laisse sa distance à `INFINITY` : cet axe
/// n'est jamais le minimum, donc on ne franchit jamais un de ses plans. C'est
/// exactement le comportement voulu, et c'est le cas le plus COURANT — un
/// utilisateur qui regarde droit devant lui.
#[test]
fn un_rayon_axial_marche_sans_dévier() {
    let t = viser([0.5, 7.5, 0.5], [0.0, -1.0, 0.0], 64.0, &plancher).unwrap();
    assert_eq!(t.case, [0, -1, 0], "le premier bloc du plancher");
    assert_eq!(t.avant, Some([0, 0, 0]));
    assert_eq!(t.face, Some(Face::PlusY), "on arrive par le DESSUS");
}

/// Le garde-fou existe et il est atteignable : une direction minuscule fait
/// des pas minuscules, et il vaut mieux rendre « rien » qu'une case tirée au
/// sort après seize mille pas — ou ne jamais rendre du tout.
#[test]
fn le_garde_fou_termine_une_marche_interminable() {
    // Des pas de 1/10 000 de bloc : la portée seule n'arrêterait la boucle
    // qu'après des millions d'itérations.
    let d = [1e-4f32, 0.0, 0.0];
    let t = viser([0.5, 0.5, 0.5], d, f32::MAX / 2.0, &bloc([9_999_999, 0, 0]));
    assert!(t.is_none(), "le garde-fou doit couper");
    // Et il reste généreux pour l'usage réel : une portée de joueur fait
    // quelques dizaines de blocs, soit au plus quelques centaines de pas.
    const _: () = assert!(PAS_MAX >= 1024);
}

/// Sur un plancher, une portée réaliste de joueur touche en quelques pas
/// quelle que soit l'inclinaison — le cas nominal, balayé.
#[test]
fn un_plancher_se_touche_sous_tous_les_angles() {
    for a in 0..32 {
        let t = (a as f32) / 32.0 * std::f32::consts::TAU;
        let d = [t.cos() * 0.6, -0.5, t.sin() * 0.6];
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let d = [d[0] / n, d[1] / n, d[2] / n];
        let t = viser([0.5, 5.5, 0.5], d, 64.0, &plancher)
            .unwrap_or_else(|| panic!("angle {a} : rien touché"));
        assert!(t.case[1] < 0, "on touche le plancher");
        assert_eq!(t.avant.map(|c| c[1]), Some(0), "et on pose juste au-dessus");
        assert_eq!(t.face, Some(Face::PlusY));
    }
}

// ── le rayon de l'écran ─────────────────────────────────────────────────────

fn cam(oeil: [f32; 3], cible: [f32; 3]) -> Camera {
    Camera {
        oeil,
        cible,
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 1000.0,
        ..Default::default()
    }
}

/// Le centre de l'écran vise exactement devant.
#[test]
fn le_centre_de_l_ecran_vise_droit_devant() {
    let c = cam([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let d = rayon_ecran(&c, [0.0, 0.0], 16.0 / 9.0);
    assert!(
        (0..3).all(|k| (d[k] - [1.0, 0.0, 0.0][k]).abs() < 1e-5),
        "{d:?}"
    );
}

/// **Les signes de l'écran se disent, ils ne se devinent pas.**
///
/// +1 en x vise à DROITE, +1 en y vise en HAUT. Un axe inversé donne un outil
/// qui vise symétriquement — parfaitement plausible, et faux. C'est à la
/// coque de convertir les pixels d'une souris, comptés depuis le haut ; ici
/// la convention est fixée et vérifiée.
#[test]
fn les_bords_de_l_ecran_visent_du_bon_cote() {
    // On regarde vers l'EST (+X). La droite de l'écran est alors le SUD (+Z),
    // par la règle du repère : +X = Est, +Z = Sud, +Y = Haut.
    let c = cam([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let droite = rayon_ecran(&c, [1.0, 0.0], 1.0);
    assert!(
        droite[2] > 0.1,
        "la droite de l'écran va au Sud : {droite:?}"
    );
    let gauche = rayon_ecran(&c, [-1.0, 0.0], 1.0);
    assert!(gauche[2] < -0.1, "et la gauche au Nord : {gauche:?}");

    let haut = rayon_ecran(&c, [0.0, 1.0], 1.0);
    assert!(haut[1] > 0.1, "le haut de l'écran monte : {haut:?}");
    let bas = rayon_ecran(&c, [0.0, -1.0], 1.0);
    assert!(bas[1] < -0.1, "et le bas descend : {bas:?}");
}

/// **L'aspect élargit le champ HORIZONTAL, pas le vertical.**
///
/// C'est la convention de la matrice de projection (`fov` est vertical) : s'en
/// écarter ici ferait viser à côté du curseur, de plus en plus loin du centre.
/// Le défaut se lit « ma souris est décalée » et on cherche dans la fenêtre.
#[test]
fn l_aspect_elargit_l_horizontale_et_laisse_la_verticale() {
    let c = cam([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let large = rayon_ecran(&c, [1.0, 0.0], 2.0);
    let carre = rayon_ecran(&c, [1.0, 0.0], 1.0);
    assert!(
        large[2] > carre[2],
        "un écran large vise plus loin sur les côtés : {large:?} vs {carre:?}"
    );
    let h2 = rayon_ecran(&c, [0.0, 1.0], 2.0);
    let h1 = rayon_ecran(&c, [0.0, 1.0], 1.0);
    assert!(
        (h2[1] - h1[1]).abs() < 1e-6,
        "la verticale ne doit PAS dépendre de l'aspect"
    );
}

/// La chaîne complète : une caméra, un curseur, un monde — et le bloc visé.
/// C'est la jonction, et c'est là que ça casse.
#[test]
fn la_chaine_camera_vers_bloc_tient_de_bout_en_bout() {
    // L'œil à 5 de haut, regardant vers le bas et l'Est.
    let c = cam([0.5, 5.0, 0.5], [10.5, 0.0, 0.5]);
    let d = rayon_ecran(&c, [0.0, 0.0], 16.0 / 9.0);
    let t = viser(c.oeil, d, 64.0, &plancher).expect("le centre doit toucher le sol");
    assert!(t.case[1] < 0, "sous le niveau zéro");
    assert_eq!(t.face, Some(Face::PlusY), "par le dessus");
    assert_eq!(t.avant.map(|p| p[1]), Some(0));
    // Et on va bien vers l'Est : la case touchée est devant, pas derrière.
    assert!(t.case[0] > 0, "vers l'Est : {:?}", t.case);
}

/// Où la PROJECTION de la caméra dessine un point monde, en coordonnées
/// normalisées — le calcul du shader, refait ici avec la matrice qu'il reçoit
/// (rangée par colonnes, comme la lit WGSL).
fn ou_dessine(c: &Camera, aspect: f32, p: [f32; 3]) -> [f32; 2] {
    let m = c.gpu(aspect).vue_projection;
    let p4 = [p[0], p[1], p[2], 1.0];
    let clip: Vec<f32> = (0..4)
        .map(|r| (0..4).map(|k| m[k][r] * p4[k]).sum())
        .collect();
    assert!(clip[3] > 0.0, "le point doit être DEVANT la caméra : {p:?}");
    [clip[0] / clip[3], clip[1] / clip[3]]
}

/// **Ce que le curseur désigne est ce qui est DESSINÉ sous lui.**
///
/// Le rayon (`rayon_ecran`) et la projection (`Camera::gpu`) sont deux
/// calculs indépendants de la même chose. Tant qu'on ne visait qu'au centre de
/// l'écran, seul leur AXE devait s'accorder, et il s'accorde par construction :
/// les deux regardent la cible. Sous le curseur, la moindre différence de
/// champ, d'aspect ou de signe fait viser À CÔTÉ, de plus en plus loin du
/// centre — le défaut qu'on croit être « la souris est décalée ».
///
/// On projette donc des points monde par la matrice que reçoit le shader, et
/// le rayon lancé vers l'endroit où ils tombent doit passer PAR eux, pour
/// trois formats d'écran et une caméra qui ne regarde pas dans un axe.
#[test]
fn le_rayon_du_curseur_passe_par_ce_que_la_projection_y_dessine() {
    let c = Camera {
        oeil: [3.5, 70.2, -12.25],
        cible: [40.0, 55.0, 18.0],
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Default::default()
    };
    let points = [
        [40.0, 55.0, 18.0],
        [30.0, 70.0, 30.0],
        [50.0, 40.0, 0.0],
        [20.0, 60.0, 25.0],
        [45.5, 58.25, 9.0],
    ];
    let mut au_bord = 0;
    for aspect in [16.0 / 9.0, 1.0, 0.6] {
        for p in points {
            let ndc = ou_dessine(&c, aspect, p);
            if ndc[0].abs() > 1.0 || ndc[1].abs() > 1.0 {
                continue; // hors de l'écran à ce format : pas de curseur là
            }
            if ndc[0].abs() > 0.3 || ndc[1].abs() > 0.3 {
                au_bord += 1;
            }
            let d = rayon_ecran(&c, ndc, aspect);
            let v = [p[0] - c.oeil[0], p[1] - c.oeil[1], p[2] - c.oeil[2]];
            let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let ecart = (0..3)
                .map(|k| (d[k] - v[k] / n).abs())
                .fold(0.0f32, f32::max);
            assert!(
                ecart < 1e-4,
                "aspect {aspect}, point {p:?} dessiné en {ndc:?} : le rayon {d:?} \
                 passe à côté (écart {ecart})"
            );
        }
    }
    assert!(
        au_bord >= 5,
        "l'essai doit viser LOIN du centre, là où un écart se voit : {au_bord}"
    );
}

/// **Les pixels d'une souris se comptent depuis le HAUT.** Le coin haut-gauche
/// est (−1, +1), le coin bas-droit (+1, −1), le milieu (0, 0) — quelle que
/// soit la taille, et une taille nulle ne divise pas par zéro.
#[test]
fn un_pixel_de_souris_se_retourne_une_fois() {
    let t = [1600, 900];
    assert_eq!(ndc_du_pixel([0.0, 0.0], t), [-1.0, 1.0]);
    assert_eq!(ndc_du_pixel([1600.0, 900.0], t), [1.0, -1.0]);
    assert_eq!(ndc_du_pixel([800.0, 450.0], t), [0.0, 0.0]);
    assert_eq!(ndc_du_pixel([400.0, 225.0], t), [-0.5, 0.5]);
    let z = ndc_du_pixel([3.0, 4.0], [0, 0]);
    assert!(z.iter().all(|v| v.is_finite()), "{z:?}");
}

/// **La chaîne du pixel au bloc**, en traversant : un bloc est projeté, on
/// en tire le PIXEL où l'écran le montre (la transformation de viewport de
/// wgpu, y vers le bas), et ce pixel doit désigner ce bloc-là — pas celui du
/// centre, qui est ailleurs.
#[test]
fn le_pixel_ou_un_bloc_est_dessine_designe_ce_bloc() {
    let (l, h) = (1400u32, 900u32);
    let aspect = l as f32 / h as f32;
    let c = cam([0.5, 10.5, 0.5], [20.5, 0.5, 6.5]);
    let cible = [26, 2, -3];
    let ndc = ou_dessine(
        &c,
        aspect,
        [
            cible[0] as f32 + 0.5,
            cible[1] as f32 + 0.5,
            cible[2] as f32 + 0.5,
        ],
    );
    let pixel = [
        (ndc[0] + 1.0) * 0.5 * l as f32,
        (1.0 - ndc[1]) * 0.5 * h as f32,
    ];
    let d = rayon_ecran(&c, ndc_du_pixel(pixel, [l, h]), aspect);
    let t = viser(c.oeil, d, 256.0, &bloc(cible)).expect("le pixel du bloc doit le toucher");
    assert_eq!(t.case, cible);
    let centre = rayon_ecran(
        &c,
        ndc_du_pixel([l as f32 / 2.0, h as f32 / 2.0], [l, h]),
        aspect,
    );
    assert!(
        viser(c.oeil, centre, 256.0, &bloc(cible)).is_none(),
        "le bloc n'est PAS au centre : l'essai doit pouvoir distinguer les deux"
    );
}

// ── les deux tables de directions ───────────────────────────────────────────

/// **`tf_mesh::forme::Face` et `tf_world::Direction` disent la même chose, et
/// on le MESURE.**
///
/// Les deux décrivent les six directions du repère Minecraft. Elles ne
/// peuvent pas partager un type : ni `tf-world` ni `tf-mesh` ne dépend de
/// l'autre, et les faire dépendre mettrait le mailleur sous l'éditeur ou
/// l'inverse. Ce dépôt a payé quatre fois le piège des deux tables qui
/// divergent — la rotation des variantes, les touches de `we-engine`, la
/// table de `tf-bench`, les deux miroirs. La parade n'est pas d'espérer
/// qu'elles restent d'accord.
///
/// Le croisement porte sur ce qu'elles VEULENT DIRE — le pas vers le voisin —
/// et pas sur leur rang, qui serait une coïncidence d'écriture.
/// `viser` rend une `Face`, `Selection::agrandir` prend une `Direction` : un
/// désaccord ferait tirer la paroi opposée à celle qu'on a visée.
#[test]
fn les_deux_tables_de_directions_disent_la_meme_chose() {
    use tf_mesh::forme::FACES;
    use tf_world::selection::DIRECTIONS;

    assert_eq!(FACES.len(), DIRECTIONS.len());
    for (f, d) in FACES.iter().zip(DIRECTIONS.iter()) {
        assert_eq!(f.pas(), d.pas(), "{f:?} et {d:?} ne pointent pas pareil");
        assert_eq!(f.axe(), d.axe(), "{f:?} et {d:?} : axes différents");
        assert_eq!(
            f.positif(),
            d.positif(),
            "{f:?} et {d:?} : signes différents"
        );
        assert_eq!(
            f.opposee().pas(),
            d.opposee().pas(),
            "{f:?} et {d:?} : opposées différentes"
        );
    }
    // Et les six sont bien distinctes des deux côtés — une table qui
    // dupliquerait une direction passerait la boucle ci-dessus.
    let pas: std::collections::BTreeSet<[i32; 3]> = DIRECTIONS.iter().map(|d| d.pas()).collect();
    assert_eq!(pas.len(), 6);
}

/// La chaîne que le croisement protège : ce que `viser` rend doit pouvoir
/// tirer la BONNE paroi d'une sélection.
#[test]
fn la_face_visee_dans_le_monde_tire_la_bonne_paroi() {
    use tf_mesh::forme::FACES;
    use tf_world::coords::BlockPos;
    use tf_world::selection::{Selection, DIRECTIONS};

    // Un bloc solide isolé, visé depuis six côtés.
    let cible = [5, 0, 0];
    let depuis: [([f32; 3], [f32; 3]); 6] = [
        ([0.5, 0.5, 0.5], [1.0, 0.0, 0.0]),
        ([10.5, 0.5, 0.5], [-1.0, 0.0, 0.0]),
        ([5.5, -6.5, 0.5], [0.0, 1.0, 0.0]),
        ([5.5, 6.5, 0.5], [0.0, -1.0, 0.0]),
        ([5.5, 0.5, -6.5], [0.0, 0.0, 1.0]),
        ([5.5, 0.5, 6.5], [0.0, 0.0, -1.0]),
    ];
    for (o, d) in depuis {
        let t = viser(o, d, 64.0, &bloc(cible)).expect("touche");
        let face = t.face.expect("une face");
        // Le rang de la face dans FACES désigne la direction de même rang.
        let rang = FACES.iter().position(|f| *f == face).unwrap();
        let dir = DIRECTIONS[rang];

        let mut s = Selection::nouvelle();
        s.poser_coin1(BlockPos::new(cible[0], cible[1], cible[2]));
        s.poser_coin2(BlockPos::new(cible[0], cible[1], cible[2]));
        let avant = s.boite().unwrap();
        s.agrandir(dir, 2);
        let apres = s.boite().unwrap();

        // La face qui a bougé doit être celle du côté d'où l'on vient.
        let pas = dir.pas();
        let k = dir.axe();
        let (a0, a1) = (
            [avant.min.x, avant.min.y, avant.min.z][k],
            [avant.max.x, avant.max.y, avant.max.z][k],
        );
        let (b0, b1) = (
            [apres.min.x, apres.min.y, apres.min.z][k],
            [apres.max.x, apres.max.y, apres.max.z][k],
        );
        if pas[k] > 0 {
            assert_eq!((b0, b1), (a0, a1 + 2), "depuis {o:?} vers {d:?}");
        } else {
            assert_eq!((b0, b1), (a0 - 2, a1), "depuis {o:?} vers {d:?}");
        }
        // Et la sélection s'est étendue VERS l'observateur, jamais au travers.
        let vers_nous = (o[k] - cible[k] as f32).signum() as i32;
        assert_eq!(pas[k].signum(), vers_nous, "depuis {o:?} : mauvais côté");
    }
}

/// **Le geste SketchUp complet, de bout en bout.**
///
/// Viser → accrocher à ce qui est bâti → attraper une face → la tirer. Quatre
/// morceaux dans trois crates, chacun testé de son côté ; c'est leur
/// RACCORD que personne d'autre ne peut vérifier, et c'est là que ça casse.
///
/// La scène : un mur existant, et un bâtiment neuf qu'on veut aligner dessus.
#[test]
fn viser_accrocher_attraper_tirer() {
    use tf_mesh::forme::FACES;
    use tf_world::coords::{BBox, BlockPos};
    use tf_world::inference::{accrocher, Ancre, TOLERANCE};
    use tf_world::selection::{Selection, DIRECTIONS};

    // Un mur bâti : de x = 0, y = 64..79, z = 0..31.
    let mur = BBox::new(BlockPos::new(0, 64, 0), BlockPos::new(0, 79, 31));
    let solide = move |c: [i32; 3]| mur.contains(BlockPos::new(c[0], c[1], c[2]));

    // 1. On vise le mur depuis l'Est, un peu au-dessus du milieu.
    let t =
        viser([40.0, 78.5, 10.5], [-1.0, 0.0, 0.0], 128.0, &solide).expect("le mur doit être visé");
    assert_eq!(t.case[0], 0, "on touche le mur");
    assert_eq!(t.face, Some(Face::PlusX), "par sa face Est");
    let pose = t.avant.expect("il y a une case devant");
    assert_eq!(pose, [1, 78, 10], "et on poserait juste devant");

    // 2. La position brute est à un bloc du HAUT du mur. On accroche : la
    //    hauteur doit sauter sur l'arête, comme dans SketchUp.
    //
    //    **L'axe de la face est VERROUILLÉ.** Sans ce verrou, la paroi est à
    //    un bloc — donc dans la tolérance — et l'accrochage aligne x dessus :
    //    le bloc neuf atterrit DANS le mur qu'on visait. L'accroche était
    //    juste, la pose aussi ; c'est leur composition qui ne l'était pas, et
    //    seule cette jonction pouvait le montrer.
    let brut = BlockPos::new(pose[0], pose[1], pose[2]);
    let face_dir = DIRECTIONS[FACES.iter().position(|f| *f == t.face.unwrap()).unwrap()];
    let a = accrocher(brut, &mur.references(), TOLERANCE, face_dir.verrou(brut));
    assert_eq!(a.position.y, 79, "aligné sur le haut du mur");
    assert_eq!(
        a.raisons[1].unwrap().genre,
        Ancre::Coin,
        "et c'est un coin qui l'a attrapé — de quoi le dire à l'écran"
    );
    assert_eq!(
        a.position.x, 1,
        "x est verrouillé par la pose : devant le mur"
    );

    // Et sans le verrou, on voit la faute que le verrou évite.
    let sans = accrocher(brut, &mur.references(), TOLERANCE, [None; 3]);
    assert_eq!(
        sans.position.x, 0,
        "l'inférence ramènerait le bloc DANS le mur"
    );

    // 3. On pose une sélection d'un bloc là, et on attrape sa face Est.
    let mut s = Selection::nouvelle();
    s.poser_coin1(a.position);
    s.poser_coin2(a.position);
    let (dir, _) = s
        .face_visee([40.0, 79.5, 10.5], [-1.0, 0.0, 0.0])
        .expect("la sélection doit être visée");

    // La direction rendue par la sélection et la face rendue par le monde
    // décrivent le même côté — c'est le croisement des deux tables, vu ici
    // en situation.
    assert_eq!(
        dir,
        DIRECTIONS[FACES.iter().position(|f| *f == Face::PlusX).unwrap()]
    );

    // 4. On tire de dix blocs vers l'Est.
    assert!(s.agrandir(dir, 10));
    let b = s.boite().unwrap();
    assert_eq!(b.min.x, 1, "la face Ouest n'a pas bougé");
    assert_eq!(b.max.x, 11, "la face Est a avancé de dix");
    assert_eq!((b.min.y, b.max.y), (79, 79), "la hauteur accrochée tient");
    // Et ce qu'un //set doit remplir est exactement le volume neuf.
    assert_eq!(b.volume(), 11);
}

// ── le plan de référence ─────────────────────────────────────────────────────

/// **Venu d'au-dessus, le plan est un SOL** : on touche le dessus de la case
/// juste sous lui, et l'on poserait SUR lui — la forme exacte d'une touche de
/// bloc, donc tout ce qui vise s'en sert tel quel.
#[test]
fn le_plan_se_touche_comme_le_dessus_d_un_sol() {
    use tf_render::viser::viser_plan;
    let t = viser_plan([0.5, 70.0, 0.5], [1.0, -1.0, 0.0], 64.0, 64).unwrap();
    assert_eq!(
        t.case,
        [6, 63, 0],
        "la case SOUS le plan, là où le rayon le coupe"
    );
    assert_eq!(t.avant, Some([6, 64, 0]), "on pose SUR le plan");
    assert_eq!(t.face, Some(Face::PlusY));
    assert!((t.distance - 6.0).abs() < 1e-4, "{}", t.distance);

    // Et d'en dessous : un plafond.
    let t = viser_plan([0.5, 60.0, 0.5], [0.0, 1.0, -1.0], 64.0, 64).unwrap();
    assert_eq!(t.case, [0, 64, -4]);
    assert_eq!(t.avant, Some([0, 63, -4]));
    assert_eq!(t.face, Some(Face::MoinsY));
}

/// Un rayon parallèle au plan, qui s'en éloigne, ou qui le coupe au-delà de la
/// portée ne vise rien — et une coordonnée négative tombe dans la case d'en
/// dessous, en division PLANCHER : −0,5 est dans la case −1.
#[test]
fn le_plan_ne_vise_que_ce_qu_il_coupe_devant_et_a_portee() {
    use tf_render::viser::viser_plan;
    assert!(
        viser_plan([0.0, 70.0, 0.0], [1.0, 0.0, 0.0], 64.0, 64).is_none(),
        "parallèle"
    );
    assert!(
        viser_plan([0.0, 70.0, 0.0], [0.0, 1.0, 0.0], 64.0, 64).is_none(),
        "s'en éloigne"
    );
    assert!(
        viser_plan([0.0, 70.0, 0.0], [1.0, -0.01, 0.0], 64.0, 64).is_none(),
        "trop loin"
    );
    let t = viser_plan([-0.5, 65.0, -0.5], [0.0, -1.0, 0.0], 64.0, 64).unwrap();
    assert_eq!(t.case, [-1, 63, -1]);
}

// ── une frontière quelconque ─────────────────────────────────────────────────

/// **Une frontière se touche comme le demi-monde PLEIN qu'elle borne** — sur
/// chaque axe, dans les deux sens : même case, même case d'avant, même face
/// et même distance que la marche case par case de `viser` dans un monde
/// plein au-delà du plan. Le plan de référence n'en est qu'un cas ; le pan
/// d'un mur, sur lequel on trace, en est un autre.
#[test]
fn une_frontiere_se_touche_comme_le_demi_monde_qu_elle_borne() {
    use tf_render::viser::viser_frontiere;
    let mut graine = 0x9E37_79B9_7F4A_7C15u64;
    let mut hasard = move || {
        graine ^= graine << 13;
        graine ^= graine >> 7;
        graine ^= graine << 17;
        (graine >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut essais = 0;
    for _ in 0..3000 {
        let axe = (hasard() * 3.0) as usize;
        let h = (hasard() * 200.0) as i32 - 100;
        // Vient-il du côté des coordonnées croissantes ?
        let devant = hasard() < 0.5;
        let mut o = [0.0f32; 3];
        let mut d = [0.0f32; 3];
        for k in 0..3 {
            o[k] = hasard() * 60.0 - 30.0;
            d[k] = hasard() * 2.0 - 1.0;
        }
        let ecart = 0.25 + hasard() * 20.0;
        o[axe] = if devant {
            h as f32 + ecart
        } else {
            h as f32 - ecart
        };
        d[axe] = (0.2 + hasard()) * if devant { -1.0 } else { 1.0 };
        // L'arrivée à un centième d'une arête : là, ce sont les arrondis des
        // flottants qui départagent les deux marches, pas la règle.
        let t = (h as f32 - o[axe]) / d[axe];
        let fragile = (0..3).any(|k| {
            let x = o[k] + d[k] * t;
            k != axe && (x - x.round()).abs() < 0.01
        });
        if fragile {
            continue;
        }
        essais += 1;
        let plein = move |p: [i32; 3]| if devant { p[axe] < h } else { p[axe] >= h };
        let attendu = viser(o, d, 1000.0, &plein).unwrap();
        let touche = viser_frontiere(o, d, 1000.0, axe, h).unwrap();
        let cas = format!("axe {axe}, h {h}, {o:?} vers {d:?}");
        assert_eq!(touche.case, attendu.case, "{cas}");
        assert_eq!(touche.avant, attendu.avant, "{cas}");
        assert_eq!(touche.face, attendu.face, "{cas}");
        assert!(
            (touche.distance - attendu.distance).abs() <= 1e-4 * attendu.distance.max(1.0),
            "{cas} : {} contre {}",
            touche.distance,
            attendu.distance
        );
    }
    assert!(essais > 2500, "{essais} essais seulement");
}

/// **Un mur se vise comme un sol** — et ce qu'un plan de sol refuse, un plan
/// de mur le refuse aussi : parallèle, derrière, trop loin, un axe qui
/// n'existe pas.
#[test]
fn un_mur_se_vise_comme_un_sol() {
    use tf_render::viser::viser_frontiere;
    let t = viser_frontiere([0.5, 64.5, 0.5], [1.0, 0.0, 0.25], 64.0, 0, 10).unwrap();
    assert_eq!(t.case, [10, 64, 2], "la case DERRIÈRE le pan");
    assert_eq!(t.avant, Some([9, 64, 2]), "on pose DEVANT lui");
    assert_eq!(t.face, Some(Face::MoinsX));
    assert!((t.distance - 9.5).abs() < 1e-4, "{}", t.distance);
    let t = viser_frontiere([0.5, 64.5, 30.5], [0.0, 0.5, -1.0], 64.0, 2, 20).unwrap();
    assert_eq!(t.case, [0, 69, 19]);
    assert_eq!(t.avant, Some([0, 69, 20]));
    assert_eq!(t.face, Some(Face::PlusZ));
    assert!(
        viser_frontiere([0.5, 64.5, 0.5], [0.0, 1.0, 1.0], 64.0, 0, 10).is_none(),
        "parallèle"
    );
    assert!(
        viser_frontiere([0.5, 64.5, 0.5], [-1.0, 0.0, 0.0], 64.0, 0, 10).is_none(),
        "derrière"
    );
    assert!(
        viser_frontiere([0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 9.0, 0, 10).is_none(),
        "trop loin"
    );
    assert!(
        viser_frontiere([0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 64.0, 3, 10).is_none(),
        "axe"
    );
    assert!(viser_frontiere([f32::NAN, 64.5, 0.5], [1.0, 0.0, 0.0], 64.0, 0, 10).is_none());
    assert!(viser_frontiere([0.5, f32::NAN, 0.5], [1.0, 0.0, 0.0], 64.0, 0, 10).is_none());
    assert!(viser_frontiere([0.5, 64.5, 0.5], [1.0, f32::INFINITY, 0.0], 64.0, 0, 10).is_none());
    // L'œil SUR le pan : rien n'est devant lui, qu'il le traverse ou le
    // longe.
    assert!(viser_frontiere([10.0, 64.5, 0.5], [1.0, 0.0, 0.0], 64.0, 0, 10).is_none());
    assert!(viser_frontiere([10.0, 64.5, 0.5], [0.0, 0.0, 1.0], 64.0, 0, 10).is_none());
    // À portée EXACTE, il se touche encore.
    assert!(viser_frontiere([0.5, 64.5, 0.5], [1.0, 0.0, 0.0], 9.5, 0, 10).is_some());
    // Un rayon RASANT, quatre ulps sous le pan, presque parallèle : il le
    // coupe sept blocs plus loin, là où le demi-monde plein l'arrête aussi.
    let (o, d) = ([9.999996, 64.5, 0.5], [5e-7, 0.0, 1.0]);
    let t = viser_frontiere(o, d, 64.0, 0, 10).expect("rasant, il coupe");
    let plein = tf_render::viser::viser(o, d, 64.0, &|c: [i32; 3]| c[0] >= 10).unwrap();
    assert_eq!(
        (t.case, t.avant, t.face),
        (plein.case, plein.avant, plein.face)
    );
    assert_eq!(t.case, [10, 64, 8]);
}
