//! Tests de la section packée.
//!
//! Le bit packing est l'endroit du moteur où une erreur ne plante pas : elle
//! écrit des blocs faux dans la save de quelqu'un. Chaque largeur de bits est
//! donc balayée, et pas seulement « quelques-unes ».

mod common;
use common::fixture::{bits_for as fixture_bits, li, pack, Rng};

use tf_anvil::{bits_for, local_index, Packing, Section, MARQUEES_PACKEES, MAX_PALETTE, VOL};

fn section_from(palette_len: usize, indices: &[u16]) -> Section {
    let mut s = Section {
        y: 0,
        palette: (0..palette_len as u32).collect(),
        bits: bits_for(palette_len),
        data: Box::new([]),
        packing: Packing::NoStraddle,
    };
    s.repack(indices);
    s
}

#[test]
fn bits_suit_la_regle_minecraft_avec_plancher_a_quatre() {
    // Plancher à 4 même pour deux entrées : c'est la règle du jeu, pas une
    // optimisation qu'on pourrait « améliorer ».
    for n in 1..=16 {
        assert_eq!(bits_for(n), 4, "palette de {n} → 4 bits");
    }
    assert_eq!(bits_for(17), 5);
    assert_eq!(bits_for(32), 5);
    assert_eq!(bits_for(33), 6);
    assert_eq!(bits_for(64), 6);
    assert_eq!(bits_for(65), 7);
    assert_eq!(bits_for(256), 8);
    assert_eq!(bits_for(257), 9);
    assert_eq!(bits_for(2048), 11);
    assert_eq!(bits_for(2049), 12);
    assert_eq!(bits_for(MAX_PALETTE), 12);
}

#[test]
fn bits_for_est_d_accord_avec_l_implementation_independante_du_producteur() {
    // Deux implémentations, écrites séparément. Si elles divergent, l'une des
    // deux est fausse — et sans cette comparaison on ne saurait pas laquelle
    // avant qu'un utilisateur ouvre sa save.
    for n in 1..=MAX_PALETTE {
        assert_eq!(bits_for(n) as usize, fixture_bits(n), "palette de {n}");
    }
}

#[test]
fn pack_puis_unpack_rend_les_memes_indices_a_toutes_les_largeurs() {
    let mut rng = Rng::new(12345);
    // Une taille de palette juste sous et juste au-dessus de chaque frontière
    // de bits : c'est là que les erreurs d'arrondi vivent.
    for &n in &[
        2usize, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255, 256, 257, 4095, 4096,
    ] {
        let indices: Vec<u16> = (0..VOL).map(|_| rng.below(n) as u16).collect();
        let s = section_from(n, &indices);
        assert_eq!(s.bits, bits_for(n), "palette de {n}");
        assert_eq!(
            &s.unpack()[..],
            &indices[..],
            "aller-retour sur une palette de {n}"
        );
    }
}

#[test]
fn le_packing_est_compatible_avec_celui_du_producteur_independant() {
    // Le vrai risque : que notre packing soit auto-cohérent mais différent de
    // celui de Minecraft. Le producteur du test implémente la spec de son
    // côté ; les deux suites de longs doivent coïncider à l'octet près.
    let mut rng = Rng::new(999);
    for &n in &[2usize, 16, 17, 64, 100, 256, 1000, 4096] {
        let indices: Vec<u16> = (0..VOL).map(|_| rng.below(n) as u16).collect();
        let s = section_from(n, &indices);
        let attendu = pack(&indices, fixture_bits(n));
        assert_eq!(&s.data[..], &attendu[..], "packing d'une palette de {n}");
    }
}

#[test]
fn l_index_local_est_en_ordre_yzx() {
    // i = y*256 + z*16 + x. Se tromper d'ordre fait tourner tout le build d'un
    // quart de tour, ce qui se voit — mais confondre y et z donne un build
    // couché, ce qui se voit BEAUCOUP moins sur du terrain.
    assert_eq!(local_index(0, 0, 0), 0);
    assert_eq!(local_index(1, 0, 0), 1);
    assert_eq!(local_index(0, 0, 1), 16);
    assert_eq!(local_index(0, 1, 0), 256);
    assert_eq!(local_index(15, 15, 15), 4095);
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                assert_eq!(local_index(x, y, z), li(x, y, z), "({x},{y},{z})");
            }
        }
    }
}

#[test]
fn get_lit_le_bloc_qu_on_a_ecrit() {
    let mut indices = vec![0u16; VOL];
    indices[local_index(3, 7, 11)] = 5;
    indices[local_index(15, 15, 15)] = 9;
    let s = section_from(10, &indices);
    assert_eq!(s.get(3, 7, 11), Some(5));
    assert_eq!(s.get(15, 15, 15), Some(9));
    assert_eq!(s.get(0, 0, 0), Some(0));
}

#[test]
fn une_section_homogene_n_a_pas_de_data() {
    let s = Section::uniform(3, 42);
    assert!(s.is_uniform());
    assert!(s.data.is_empty());
    assert_eq!(s.get(5, 5, 5), Some(42));
    assert_eq!(s.count_of(42), VOL);
    assert_eq!(s.count_of(1), 0);
    assert_eq!(&s.unpack()[..], &[0u16; VOL][..]);
}

#[test]
fn set_uniform_efface_les_indices() {
    let mut rng = Rng::new(7);
    let indices: Vec<u16> = (0..VOL).map(|_| rng.below(8) as u16).collect();
    let mut s = section_from(8, &indices);
    assert!(!s.data.is_empty());

    s.set_uniform(3);
    assert!(
        s.data.is_empty(),
        "l'étage section supprime le tableau d'indices"
    );
    assert_eq!(s.palette, vec![3]);
    assert_eq!(s.count_of(3), VOL);
}

// ── l'étage palette, et son piège ───────────────────────────────────────────

#[test]
fn replace_state_ne_touche_aucun_indice() {
    let mut rng = Rng::new(4242);
    let indices: Vec<u16> = (0..VOL).map(|_| rng.below(10) as u16).collect();
    let mut s = section_from(10, &indices);
    let avant = s.data.clone();
    let bits_avant = s.bits;

    assert_eq!(s.replace_state(3, 99), 1);

    assert_eq!(s.data, avant, "les indices ne doivent pas bouger");
    assert_eq!(s.bits, bits_avant, "la largeur de bits ne doit pas bouger");
    assert_eq!(s.palette[3], 99);
}

#[test]
fn replace_state_vers_un_etat_deja_present_cree_un_doublon_assume() {
    // Le cœur de la décision mesurée : on ne fusionne PAS. Fusionner
    // obligerait à remapper 4096 indices, et sur du vrai terrain ça se
    // déclenche sur quasiment toutes les sections.
    let mut indices = vec![0u16; VOL];
    indices[0] = 1; // une case de « terre »
    indices[1] = 2; // une case de « pierre »
    let mut s = section_from(3, &indices); // palette [0, 1, 2]
    let avant = s.data.clone();

    // pierre (id 2) → terre (id 1), alors que la terre est déjà là.
    assert_eq!(s.replace_state(2, 1), 1);

    assert_eq!(s.data, avant, "aucun indice touché malgré la collision");
    assert_eq!(s.palette, vec![0, 1, 1], "le doublon est assumé");
    // Et le comptage doit voir les DEUX entrées.
    assert_eq!(
        s.count_of(1),
        2,
        "count_of doit compter toutes les occurrences"
    );
}

#[test]
fn count_of_compte_toutes_les_occurrences_pas_la_premiere() {
    // La régression la plus dangereuse du dépôt : un `position()` au lieu d'un
    // filtre ferait rater la moitié d'un //replace suivant, en silence.
    let mut indices = vec![0u16; VOL];
    for (i, v) in indices.iter_mut().enumerate().take(300) {
        *v = (i % 3) as u16;
    }
    let mut s = section_from(3, &indices);
    s.replace_state(1, 7);
    s.replace_state(2, 7); // 7 figure maintenant DEUX fois dans la palette

    assert_eq!(s.palette, vec![0, 7, 7]);
    let attendu = indices.iter().filter(|&&v| v == 1 || v == 2).count();
    assert_eq!(s.count_of(7), attendu);
    assert!(attendu > 0);
}

#[test]
fn un_replace_en_chaine_reste_juste() {
    let mut rng = Rng::new(31337);
    let indices: Vec<u16> = (0..VOL).map(|_| rng.below(6) as u16).collect();
    let mut s = section_from(6, &indices);

    // Tout devient 0, un état à la fois.
    for from in 1..6u32 {
        s.replace_state(from, 0);
    }
    assert_eq!(
        s.count_of(0),
        VOL,
        "après la chaîne, toute la section vaut 0"
    );
    assert_eq!(s.palette, vec![0; 6]);
    assert!(!s.data.is_empty(), "les indices n'ont jamais été touchés");
}

#[test]
fn compact_palette_fusionne_et_retire_l_inutilise() {
    let mut indices = vec![0u16; VOL];
    indices[0] = 1;
    indices[1] = 2;
    // l'entrée 3 n'est référencée par AUCUN indice
    let mut s = section_from(4, &indices);
    s.replace_state(2, 1); // doublon

    let avant_len = s.palette.len();
    let retires = s.compact_palette();
    assert_eq!(avant_len, 4);
    assert_eq!(retires, 2, "un doublon fusionné + une entrée morte retirée");
    assert_eq!(s.palette, vec![0, 1]);

    // Et le contenu est inchangé.
    assert_eq!(s.count_of(1), 2);
    assert_eq!(s.count_of(0), VOL - 2);
}

#[test]
fn compact_palette_ne_reecrit_rien_si_la_palette_est_deja_compacte() {
    let mut rng = Rng::new(2024);
    let indices: Vec<u16> = (0..VOL).map(|_| rng.below(9) as u16).collect();
    let mut s = section_from(9, &indices);
    let avant = s.data.clone();
    assert_eq!(s.compact_palette(), 0);
    assert_eq!(
        s.data, avant,
        "une palette compacte ne doit pas être repackée"
    );
}

#[test]
fn compact_palette_peut_ramener_une_section_a_l_uniforme() {
    let mut rng = Rng::new(5);
    let indices: Vec<u16> = (0..VOL).map(|_| rng.below(5) as u16).collect();
    let mut s = section_from(5, &indices);
    for from in 1..5u32 {
        s.replace_state(from, 0);
    }
    s.compact_palette();
    assert!(
        s.is_uniform(),
        "tout vaut le même état : la section redevient homogène"
    );
    assert!(s.data.is_empty());
    assert_eq!(s.palette, vec![0]);
}

#[test]
fn map_blocks_compte_exactement_les_blocs_changes() {
    let mut rng = Rng::new(8080);
    let indices: Vec<u16> = (0..VOL).map(|_| rng.below(4) as u16).collect();
    let mut s = section_from(4, &indices);

    let attendu = indices.iter().filter(|&&v| v == 2).count();
    let changes = s.map_blocks(|id| if id == 2 { 42 } else { id });
    assert_eq!(changes, attendu);
    assert_eq!(s.count_of(42), attendu);
}

#[test]
fn map_blocks_sur_une_section_homogene() {
    let mut s = Section::uniform(0, 5);
    assert_eq!(s.map_blocks(|id| if id == 5 { 6 } else { id }), VOL);
    assert_eq!(s.count_of(6), VOL);
    assert_eq!(
        s.map_blocks(|id| id),
        0,
        "sans changement, zéro bloc compté"
    );
}

#[test]
fn l_empreinte_packee_reste_sous_un_octet_par_bloc() {
    // Le chiffre qui justifie toute la réécriture. Une palette réaliste de
    // terrain fait une dizaine d'entrées → 4 bits → 2048 octets pour 4096
    // blocs, soit un demi-octet par bloc.
    let mut rng = Rng::new(1);
    let indices: Vec<u16> = (0..VOL).map(|_| rng.below(12) as u16).collect();
    let s = section_from(12, &indices);
    let par_bloc = s.packed_bytes() as f64 / VOL as f64;
    assert!(par_bloc < 1.0, "{par_bloc:.2} o/bloc — on vise moins de 1");
}

// ── l'étage complément ─────────────────────────────────────────────────────

/// Les états case par case, à la façon la plus bête.
fn etats(s: &Section) -> Vec<u32> {
    let idx = s.unpack();
    idx.iter().map(|&i| s.palette[i as usize]).collect()
}

/// **Ce que `changer_dans` refuse, il le laisse INTACT** : une section
/// homogène, l'ancien packing à cheval, une largeur hors du format, une
/// palette qu'un doublon ferait changer de largeur — le jeu déduit la
/// largeur de la longueur de la palette, il lirait la section de travers.
#[test]
fn changer_dans_refuse_ce_qu_il_ne_sait_pas_faire_et_n_y_touche_pas() {
    let boite = [[1, 0, 0], [15, 15, 15]];
    let homogene = Section::uniform(0, 7);
    let mut a = homogene.clone();
    assert_eq!(a.changer_dans(&[true], 9, boite), None);
    assert_eq!(a, homogene);
    // Homogène par sa PALETTE, avec un tableau quand même — de la longueur du
    // format, rempli d'indices que la palette ne porte pas : le moteur la lit
    // homogène, et lui ajouter un doublon ferait lire ces indices-là.
    let mut bruitee = Section::uniform(0, 7);
    bruitee.bits = 4;
    bruitee.data = vec![0x0123_4567_89ab_cdefu64; 256].into();
    let mut a = bruitee.clone();
    assert_eq!(
        a.changer_dans(&[true], 9, boite),
        None,
        "homogène par sa palette"
    );
    assert_eq!(a, bruitee);

    let idx: Vec<u16> = (0..VOL).map(|i| (i % 3) as u16).collect();
    let mut a_cheval = section_from(3, &idx);
    a_cheval.packing = Packing::Straddle;
    a_cheval.repack(&idx);
    let mut a = a_cheval.clone();
    assert_eq!(a.changer_dans(&[true, true, true], 9, boite), None);
    assert_eq!(a, a_cheval);

    let pleine = section_from(16, &(0..VOL).map(|i| (i % 16) as u16).collect::<Vec<_>>());
    let mut change = vec![false; 16];
    change[5] = true;
    let mut a = pleine.clone();
    assert_eq!(
        a.changer_dans(&change, 99, boite),
        None,
        "17 entrées : cinq bits"
    );
    assert_eq!(a, pleine);

    let mut large = section_from(3, &idx);
    large.bits = 13;
    let mut a = large.clone();
    assert_eq!(a.changer_dans(&[true; 3], 9, boite), None, "treize bits");
    assert_eq!(a, large);

    // Un tableau d'un long trop court : le décodeur le refuse, une section
    // construite à la main peut le porter.
    let mut courte = section_from(3, &idx);
    courte.data = courte.data[..courte.data.len() - 1].into();
    let mut a = courte.clone();
    assert_eq!(a.changer_dans(&[true; 3], 9, boite), None, "tableau court");
    assert_eq!(a, courte);

    // Rien à changer n'est pas un refus, même sur une section refusée.
    let mut a = a_cheval.clone();
    assert_eq!(a.changer_dans(&[false; 3], 9, boite), Some(0));
    assert_eq!(a.changer_dans(&[true; 3], 1, boite).map(|_| ()), None);
    let mut deja = a_cheval.clone();
    deja.palette = vec![9, 9, 9];
    let mut a = deja.clone();
    assert_eq!(
        a.changer_dans(&[true; 3], 9, boite),
        Some(0),
        "déjà la cible"
    );
    assert_eq!(a, deja);
}

/// **Ce que `complement_possible` accepte, `changer_dans` le fait, et
/// juste** — à chaque largeur, aux deux bouts de chacune, et sur une section
/// dont la largeur ne suit pas sa palette. C'est le contrat dont le plan
/// dépend : son verdict lit la règle sans rien dépacker, et l'exécution ne
/// doit jamais refuser ce qu'il a promis.
#[test]
fn ce_que_complement_possible_accepte_changer_dans_le_fait() {
    let mut rng = Rng::new(4242);
    let mut longueurs: Vec<usize> = vec![2, 3];
    for b in 2..=12 {
        longueurs.extend([(1usize << b) - 1, 1 << b, (1 << b) + 1]);
    }
    longueurs.retain(|&n| n <= MAX_PALETTE);
    let boite = [[0, 0, 0], [15, 15, 7]];
    let mut acceptees = 0;
    for &n in &longueurs {
        let idx: Vec<u16> = (0..VOL).map(|_| rng.below(n) as u16).collect();
        let mut sections = vec![section_from(n, &idx)];
        let mut decalee = section_from(n, &idx);
        if decalee.bits < 12 {
            decalee.bits += 1;
            decalee.repack(&idx);
            decalee.bits += 1;
            decalee.data = vec![0u64; decalee.data.len()].into();
            sections.push(decalee);
        }
        for s in sections {
            for k in [1usize, 2] {
                let mut change = vec![false; n];
                change[..k.min(n)].iter_mut().for_each(|c| *c = true);
                let k = k.min(n);
                let possible = s.complement_possible(k);
                let mut a = s.clone();
                let rendu = a.changer_dans(&change, 1_000_000, boite);
                assert_eq!(rendu.is_some(), possible, "{n} entrées sur {} bits", s.bits);
                if possible {
                    acceptees += 1;
                    let mut attendu = etats(&s);
                    let mut compte = 0;
                    for (i, e) in attendu.iter_mut().enumerate() {
                        if (i >> 8) < 16 && ((i >> 4) & 15) < 8 && (*e as usize) < k {
                            *e = 1_000_000;
                            compte += 1;
                        }
                    }
                    assert_eq!(rendu, Some(compte), "{n} entrées");
                    assert_eq!(etats(&a), attendu, "{n} entrées");
                    assert_eq!(a.bits, bits_for(a.palette.len()), "{n} entrées");
                } else {
                    assert_eq!(a, s, "refusée, la section reste intacte");
                }
            }
        }
    }
    assert!(acceptees > 30, "{acceptees} cas acceptés");
}

/// **Le compte va jusqu'au dernier long, et pas au-delà** : à cinq, six ou
/// sept bits, 4 096 cases ne remplissent pas leur dernier long, et ses champs
/// vides valent zéro — l'entrée 0. Ici l'entrée 0 change partout : le compte
/// est exactement le nombre de cases couvertes qui la portent, croisé à une
/// lecture case par case, et chaque case finit où elle doit.
#[test]
fn changer_dans_compte_juste_jusqu_au_dernier_long() {
    let mut rng = Rng::new(31337);
    for n in [17usize, 33, 65, 5, 100] {
        let idx: Vec<u16> = (0..VOL)
            .map(|_| {
                if rng.below(3) == 0 {
                    rng.below(n) as u16
                } else {
                    0
                }
            })
            .collect();
        let s = section_from(n, &idx);
        let boite = [[0, 1, 0], [15, 15, 14]];
        let mut change = vec![false; n];
        change[0] = true;
        let cible = 1000;
        let mut attendu = etats(&s);
        let mut compte = 0u64;
        for y in 1..16 {
            for z in 0..15 {
                for x in 0..16 {
                    let i = li(x, y, z);
                    if idx[i] == 0 {
                        attendu[i] = cible;
                        compte += 1;
                    }
                }
            }
        }
        let mut a = s.clone();
        assert_eq!(
            a.changer_dans(&change, cible, boite),
            Some(compte),
            "{n} entrées"
        );
        assert_eq!(etats(&a), attendu, "{n} entrées");
        assert_eq!(a.bits, s.bits, "la largeur ne change pas");
        assert_eq!(a.bits, bits_for(a.palette.len()));
    }
}

/// **Un doublon seulement pour une entrée qui vit des DEUX côtés** : celle
/// qui ne vit que dans la boîte change dans la palette, sur place ; celle qui
/// ne vit que dehors ne bouge pas. Ni l'une ni l'autre n'allonge la palette —
/// une entrée de trop ne changerait aucun bloc, mais rapprocherait la palette
/// du seuil où sa largeur change.
#[test]
fn un_doublon_seulement_pour_une_entree_des_deux_cotes() {
    // La boîte : x de 4 à 15. L'entrée 1 ne vit qu'en x = 8, l'entrée 2
    // qu'en x = 0, l'entrée 3 en x = 2 ET en x = 12 ; le reste vaut 0.
    let idx: Vec<u16> = (0..VOL)
        .map(|i| match i % 16 {
            8 => 1,
            0 => 2,
            2 | 12 => 3,
            _ => 0,
        })
        .collect();
    let s = section_from(4, &idx);
    let boite = [[4, 0, 0], [15, 15, 15]];
    let mut a = s.clone();
    let rendu = a.changer_dans(&[false, true, true, false], 50, boite);
    assert_eq!(rendu, Some(256), "les 256 cases de l'entrée 1");
    assert_eq!(a.palette, vec![0, 50, 2, 3], "sur place, sans doublon");
    assert_eq!(a.data, s.data, "pas un indice de touché");
    // L'entrée 3, des deux côtés : un doublon, et seules ses cases du dehors
    // y sont repointées.
    let mut b = s.clone();
    let rendu = b.changer_dans(&[false, false, false, true], 50, boite);
    assert_eq!(rendu, Some(256), "les 256 cases de l'entrée 3 en x = 12");
    assert_eq!(b.palette, vec![0, 1, 2, 50, 3]);
    let apres = b.unpack();
    for (i, (&v, &w)) in idx.iter().zip(apres.iter()).enumerate() {
        let attendu = if i % 16 == 2 { 4 } else { v };
        assert_eq!(w, attendu, "case {i}");
    }
}

/// **Une palette pleine ne prend pas de doublon** : 4 096 entrées sur
/// 12 bits, le plafond du format. Un doublon aurait l'indice 4 096, qui ne
/// tient pas dans 12 bits — et `bits_for(4097)` vaut encore 12, puisqu'elle
/// plafonne : c'est sur la LONGUEUR que la règle doit porter. Refusée, la
/// section reste intacte ; une entrée de moins, le doublon tient.
#[test]
fn une_palette_pleine_ne_prend_pas_de_doublon() {
    // L'entrée 0 vit des deux côtés de la boîte (x de 1 à 15) ; chaque autre
    // entrée a au moins une case, pour que la palette soit vraiment pleine.
    let idx: Vec<u16> = (0..VOL)
        .map(|i| if i % 16 < 2 { 0 } else { i as u16 })
        .collect();
    let pleine = section_from(MAX_PALETTE, &idx);
    assert_eq!(pleine.bits, 12);
    let boite = [[1, 0, 0], [15, 15, 15]];
    let mut change = vec![false; MAX_PALETTE];
    change[0] = true;
    assert!(!pleine.complement_possible(1));
    let mut a = pleine.clone();
    assert_eq!(a.changer_dans(&change, 9_999_999, boite), None);
    assert_eq!(a, pleine);

    let presque = section_from(
        MAX_PALETTE - 1,
        &idx.iter().map(|&v| v.min(4094)).collect::<Vec<_>>(),
    );
    let mut change = vec![false; MAX_PALETTE - 1];
    change[0] = true;
    assert!(presque.complement_possible(1));
    let mut a = presque.clone();
    assert_eq!(
        a.changer_dans(&change, 9_999_999, boite),
        Some(256),
        "les cases de x = 1"
    );
    assert_eq!(a.palette.len(), MAX_PALETTE, "un doublon, et il tient");
    let apres = etats(&a);
    for (i, &e) in apres.iter().enumerate() {
        let attendu = match i % 16 {
            0 => 0,
            1 => 9_999_999,
            _ => u32::from(idx[i].min(4094)),
        };
        assert_eq!(e, attendu, "case {i}");
    }
}

// ── le comptage sur les mots packés ─────────────────────────────────────────

/// **Compter sur les mots packés rend le compte d'un dépack**, case par
/// case : à chaque largeur du format et à ses bouts — là où le dernier long
/// n'est qu'à moitié plein, et où un champ vide vaut l'entrée 0 —, de zéro à
/// huit entrées marquées (les mots jusqu'à `MARQUEES_PACKEES`, le dépack
/// au-delà), des marques au-delà de la palette, l'ancien packing à cheval,
/// une section homogène, et des indices que la palette ne porte pas — jamais
/// comptés.
#[test]
fn compter_sur_les_mots_rend_le_compte_d_un_depack() {
    let mut rng = Rng::new(2027);
    let compte_lent = |s: &Section, m: &[bool]| -> u64 {
        if s.is_uniform() {
            return if m.first().copied().unwrap_or(false) && !s.palette.is_empty() {
                VOL as u64
            } else {
                0
            };
        }
        let idx = s.unpack();
        idx.iter()
            .filter(|&&v| {
                (v as usize) < s.palette.len() && m.get(v as usize).copied().unwrap_or(false)
            })
            .count() as u64
    };
    let mut en_mots = 0;
    for n in [
        2usize, 5, 16, 17, 31, 33, 64, 65, 100, 257, 1000, 2049, 4096,
    ] {
        for a_cheval in [false, true] {
            let idx: Vec<u16> = (0..VOL).map(|_| rng.below(n) as u16).collect();
            let mut s = section_from(n, &idx);
            if a_cheval {
                s.packing = Packing::Straddle;
                s.repack(&idx);
            }
            for k in 0..=8usize {
                let mut m = vec![false; n + 2];
                for _ in 0..k {
                    m[rng.below(n + 2)] = true;
                }
                let marquees = m.iter().take(n).filter(|&&x| x).count();
                if !a_cheval && marquees > 0 && marquees <= MARQUEES_PACKEES {
                    en_mots += 1;
                }
                assert_eq!(
                    s.compter_marquees(&m),
                    compte_lent(&s, &m),
                    "{n} entrées, {k} marques"
                );
                assert_eq!(
                    s.compter_marquees(&m[..n / 2]),
                    compte_lent(&s, &m[..n / 2])
                );
            }
        }
    }
    assert!(en_mots > 30, "{en_mots} comptes sur les mots");
    // Un tableau d'indices trop COURT : le dépack rend l'entrée 0 pour ce
    // qui manque, et les mots packés n'ont rien à dire de ces cases — il
    // faut dépacker.
    for n in [5usize, 17, 100] {
        let idx: Vec<u16> = (0..VOL).map(|_| rng.below(n) as u16).collect();
        let mut s = section_from(n, &idx);
        let court = s.data.len() / 2;
        s.data = s.data[..court].to_vec().into();
        for m in [vec![true], vec![true, true], vec![false, true]] {
            assert_eq!(
                s.compter_marquees(&m),
                compte_lent(&s, &m),
                "{n} entrées, tronquée, {m:?}"
            );
        }
    }
    // Des indices que la palette ne porte pas : trois entrées sur quatre
    // bits, donc seize valeurs représentables.
    let mut idx: Vec<u16> = (0..VOL).map(|i| (i % 3) as u16).collect();
    for i in (0..VOL).step_by(7) {
        idx[i] = 3 + (i % 13) as u16;
    }
    let mut s = section_from(3, &idx);
    s.data = tf_anvil::pack(&idx, 4, Packing::NoStraddle).into();
    for m in [
        [true, false, false],
        [false, true, true],
        [true, true, true],
    ] {
        assert_eq!(s.compter_marquees(&m), compte_lent(&s, &m), "{m:?}");
    }
    // **Le drapeau de packing fait foi**, même quand la longueur du tableau
    // est celle du format 1.16+ : le dépack lit alors à cheval, les mots
    // packés n'ont rien à en dire. En mémoire, rien n'empêche cet accord
    // trompeur — cinq bits, 342 longs, l'ancien packing.
    let idx: Vec<u16> = (0..VOL).map(|_| rng.below(20) as u16).collect();
    let mut s = section_from(20, &idx);
    assert_eq!(s.bits, 5);
    s.packing = Packing::Straddle;
    for m in [vec![true], vec![false, true, true], vec![true; 20]] {
        assert_eq!(
            s.compter_marquees(&m),
            compte_lent(&s, &m),
            "à cheval, {m:?}"
        );
    }
    // Homogène — une entrée, ou plusieurs sans tableau d'indices : toutes
    // les cases valent alors l'entrée 0.
    let mut deux = Section::uniform(0, 9);
    deux.palette.push(10);
    assert_eq!(deux.compter_marquees(&[false, true]), 0);
    assert_eq!(deux.compter_marquees(&[true, false]), VOL as u64);
    let h = Section::uniform(0, 9);
    assert_eq!(h.compter_marquees(&[true]), VOL as u64);
    assert_eq!(h.compter_marquees(&[false, true]), 0);
    assert_eq!(h.count_of(9), VOL);
    assert_eq!(h.count_of(8), 0);
}

// ── plusieurs cases d'un coup ───────────────────────────────────────────────

/// **Lire des cases d'un coup rend ce que `get` rend case par case** — à
/// chaque largeur du format (les seize instanciées et le repli), dans les
/// deux packings, avec des indices que la palette ne porte pas, un tableau
/// d'indices trop court, une palette vide, et des cases hors de la section :
/// partout où `get` dit `None`, la lecture rend le défaut.
#[test]
fn les_etats_des_cases_sont_ceux_de_get() {
    let mut rng = Rng::new(4242);
    const DEFAUT: u32 = 0xDEAD;
    let mut cases: Vec<u16> = (0..VOL as u16).collect();
    for i in (1..cases.len()).rev() {
        cases.swap(i, rng.below(i + 1));
    }
    cases.extend([4096, 4097, 5000, 65535]);
    let verifier = |s: &Section, quoi: &str| {
        let mut out = vec![0u32; cases.len()];
        s.etats_des_cases(&cases, DEFAUT, &mut out);
        for (&n, &e) in cases.iter().zip(&out) {
            let n = usize::from(n);
            let attendu = if n < VOL {
                s.get(n & 15, n >> 8, (n >> 4) & 15).unwrap_or(DEFAUT)
            } else {
                DEFAUT
            };
            assert_eq!(e, attendu, "{quoi} : case {n}");
        }
    };
    for n in [2usize, 3, 5, 16, 17, 33, 100, 257, 1000, 2049, 4096] {
        for packing in [Packing::NoStraddle, Packing::Straddle] {
            // Des indices jusqu'au bout de la LARGEUR, donc hors de la
            // palette quand elle n'est pas pleine.
            let bits = bits_for(n);
            let haut = 1usize << bits;
            let idx: Vec<u16> = (0..VOL)
                .map(|_| rng.below(haut.min(n + 3)) as u16)
                .collect();
            let mut s = Section {
                y: 0,
                palette: (0..n as u32).map(|k| 1000 + k).collect(),
                bits,
                data: tf_anvil::pack(&idx, usize::from(bits), packing).into(),
                packing,
            };
            verifier(&s, &format!("{n} entrées, {packing:?}"));
            // Un tableau d'indices trop court : la fin se lit en défaut.
            let court = s.data.len() / 2;
            s.data = s.data[..court].to_vec().into();
            verifier(&s, &format!("{n} entrées, {packing:?}, tronquée"));
        }
    }
    // Les largeurs qu'aucune palette du format ne donne : instanciées
    // quand même, et le repli au-delà.
    for bits in [1u8, 2, 3, 13, 14, 15, 16, 17] {
        let b = usize::from(bits).min(16);
        let idx: Vec<u16> = (0..VOL).map(|_| rng.below(1 << b.min(12)) as u16).collect();
        let s = Section {
            y: 0,
            palette: (0..40u32).map(|k| 1000 + k).collect(),
            bits,
            data: tf_anvil::pack(&idx, b, Packing::NoStraddle).into(),
            packing: Packing::NoStraddle,
        };
        verifier(&s, &format!("{bits} bits"));
    }
    // Homogènes : avec une entrée, sans aucune.
    verifier(&Section::uniform(0, 77), "homogène");
    let mut vide = Section::uniform(0, 77);
    vide.palette.clear();
    verifier(&vide, "palette vide");
}
