//! Ce que chaque étage coûte, sur une RÉGION PLEINE.
//!
//! Le but n'est pas de mesurer une opération : c'est de vérifier que la
//! répartition **se déclenche**. Le prototype a fait l'erreur exactement une
//! fois — il annonçait un chemin rapide, et la mesure a répondu « 0 sections
//! rapides sur 9 216 ». Un bench qui ne compte pas les étages ne dit rien.

use criterion::{black_box, criterion_group, criterion_main, BatchSize, Criterion, Throughput};

use tf_anvil::chunk::{decode_section, scan};
use tf_anvil::codec::inflate;
use tf_anvil::region::read;
use tf_anvil::{Interner, Section, StateId};
use tf_bench::{region, Terrain};
use tf_ops::plan::{Etage, Plan};
use tf_ops::{
    Bruit, Champ, Degrade, Ensemble, Forme, FormeDegrade, GenreBruit, Masque, Motif, Passage,
};
use tf_world::coords::{BBox, BlockPos, SectionPos};

fn sections_de(src: &[u8]) -> (Vec<Section>, Interner) {
    let r = read(src, 0, 0).unwrap();
    let mut interner = Interner::new();
    let mut out = Vec::new();
    for c in r.iter() {
        let inflated = inflate(&c.payload, c.compression).unwrap();
        let s = scan(&inflated).unwrap();
        for sc in &s.sections {
            if let Some(sec) = decode_section(&inflated, &s, sc, &mut interner).unwrap() {
                out.push(sec);
            }
        }
    }
    (out, interner)
}

/// Une sélection qui couvre tout, et une qui rogne d'un bloc.
fn partout() -> BBox {
    BBox::new(
        BlockPos {
            x: i32::MIN / 2,
            y: i32::MIN / 2,
            z: i32::MIN / 2,
        },
        BlockPos {
            x: i32::MAX / 2,
            y: i32::MAX / 2,
            z: i32::MAX / 2,
        },
    )
}

fn joue(plan: &Plan, secs: &mut [Section], sel: &BBox) -> usize {
    let mut n = 0;
    for (i, s) in secs.iter_mut().enumerate() {
        let pos = SectionPos {
            x: (i % 32) as i32,
            y: (i / 32 % 24) as i32 - 4,
            z: (i / 768) as i32,
        };
        if plan.appliquer(s, sel, pos).etage != Etage::Rien {
            n += 1;
        }
    }
    n
}

fn compte_etages(plan: &Plan, secs: &[Section], sel: &BBox) -> [usize; 5] {
    let mut c = [0usize; 5];
    for (i, s) in secs.iter().enumerate() {
        let pos = SectionPos {
            x: (i % 32) as i32,
            y: (i / 32 % 24) as i32 - 4,
            z: (i / 768) as i32,
        };
        let k = match plan.etage(s, sel, pos) {
            Etage::Rien => 0,
            Etage::Section => 1,
            Etage::Palette => 2,
            Etage::Bloc => 3,
            Etage::Complement => 4,
        };
        c[k] += 1;
    }
    c
}

fn bench(c: &mut Criterion) {
    let t = Terrain::region_pleine();
    let src = region(&t);
    let (sections, interner) = sections_de(&src);
    let pierre: StateId = interner.get("minecraft:stone").expect("la fixture en a");
    let terre: StateId = interner.get("minecraft:dirt").expect("et de la terre");

    let sel = partout();
    // Une sélection décalée d'un bloc : aucune section n'est entièrement
    // couverte, tout descend à l'étage bloc.
    let borde = BBox::new(
        BlockPos { x: 1, y: 1, z: 1 },
        BlockPos {
            x: 511,
            y: 318,
            z: 511,
        },
    );

    let remplacer = Plan::nouveau(Masque::Etat(pierre), Motif::Bloc(terre));
    let poser = Plan::nouveau(Masque::Tout, Motif::Bloc(terre));
    let melanger =
        Plan::nouveau(Masque::Tout, Motif::melange(vec![(3, pierre), (1, terre)])).avec_seed(7);
    let absent = Plan::nouveau(Masque::Etat(StateId::MAX), Motif::Bloc(terre));

    // On ANNONCE la répartition avant de mesurer : un chiffre sans le compte
    // des étages ne prouve pas que le chemin rapide s'est déclenché.
    for (nom, p, s) in [
        ("remplacer (palette)", &remplacer, &sel),
        ("poser (section)", &poser, &sel),
        ("mélanger (bloc)", &melanger, &sel),
        ("remplacer, sélection bordée", &remplacer, &borde),
        ("cible absente", &absent, &sel),
    ] {
        let [rien, section, palette, bloc, complement] = compte_etages(p, &sections, s);
        println!(
            "{nom:32} rien {rien:5} · section {section:5} · palette {palette:5} · \
             complément {complement:5} · bloc {bloc:5}"
        );
    }

    let mut g = c.benchmark_group("etages");
    g.sample_size(10);
    g.throughput(Throughput::Elements(t.blocs() as u64));

    for (nom, plan, sel) in [
        ("1_cible_absente", &absent, &sel),
        ("2_set_uniforme", &poser, &sel),
        ("3_replace_palette", &remplacer, &sel),
        ("4_replace_bloc_borde", &remplacer, &borde),
        ("5_melange_bloc", &melanger, &sel),
    ] {
        g.bench_function(nom, |b| {
            b.iter_batched_ref(
                || sections.clone(),
                |secs| black_box(joue(plan, secs, sel)),
                BatchSize::LargeInput,
            )
        });
    }

    // Le COMPTAGE exact à l'étage palette : c'est le parcours qu'on vient
    // d'éviter, et le chiffre dit s'il faut le proposer ou l'imposer.
    let compte = remplacer.clone().en_comptant();
    g.bench_function("6_replace_palette_en_comptant", |b| {
        b.iter_batched_ref(
            || sections.clone(),
            |secs| black_box(joue(&compte, secs, &sel)),
            BatchSize::LargeInput,
        )
    });

    // L'étage bloc BORDÉ par une forme : une sphère qui se calcule case par
    // case, puis la même sphère TENUE en ensemble, dont l'étage lit les bits.
    // Les deux paient leur surface, pas leur volume — le cœur garde l'étage
    // palette.
    let sphere = Forme::sphere([256, 128, 256], 200.0);
    let mut tenue = Ensemble::new();
    let r: i64 = 200;
    for dy in -r..=r {
        for dz in -r..=r {
            let reste = r * r + r - dy * dy - dz * dz;
            if reste < 0 {
                continue;
            }
            let w = reste.isqrt() as i32;
            tenue.inserer_rangee(128 + dy as i32, 256 + dz as i32, 256 - w, 256 + w);
        }
    }
    let par_formule = remplacer.clone().dans(sphere);
    let par_bits = remplacer.clone().dans(Forme::cases(tenue));
    for (nom, p) in [
        ("sphère (formule)", &par_formule),
        ("sphère (ensemble)", &par_bits),
    ] {
        let [rien, section, palette, bloc, complement] = compte_etages(p, &sections, &sel);
        println!(
            "{nom:32} rien {rien:5} · section {section:5} · palette {palette:5} · \
             complément {complement:5} · bloc {bloc:5}"
        );
    }
    for (nom, plan) in [
        ("7_sphere_formule", &par_formule),
        ("8_sphere_ensemble", &par_bits),
    ] {
        g.bench_function(nom, |b| {
            b.iter_batched_ref(
                || sections.clone(),
                |secs| black_box(joue(plan, secs, &sel)),
                BatchSize::LargeInput,
            )
        });
    }

    // Le DÉGRADÉ : il dépend de la position par sa géométrie, donc toujours
    // l'étage bloc — ce qu'il coûte de plus qu'un mélange, c'est sa
    // position (un produit scalaire, ou trois carrés) et, dans la zone de
    // passage, sa fraction. Du bas au haut de la région, trois bandes.
    let bandes = vec![(1, pierre), (1, terre), (1, pierre)];
    for (nom, forme, passage) in [
        (
            "9_degrade_plan_lineaire",
            FormeDegrade::Plan,
            Passage::Lineaire,
        ),
        ("9_degrade_sphere_doux", FormeDegrade::Sphere, Passage::Doux),
    ] {
        let d = Degrade::nouveau(
            bandes.clone(),
            [256, -64, 256],
            [256, 319, 256],
            forme,
            passage,
            false,
        )
        .expect("un dégradé valide");
        let plan = Plan::nouveau(Masque::Tout, Motif::degrade(d)).avec_seed(7);
        g.bench_function(nom, |b| {
            b.iter_batched_ref(
                || sections.clone(),
                |secs| black_box(joue(&plan, secs, &sel)),
                BatchSize::LargeInput,
            )
        });
    }

    g.finish();

    // Le BRUIT : un champ par case — huit nœuds hachés pour le Perlin,
    // vingt-sept germes pour les cellules, par octave —, puis son rang dans
    // la répartition. Le plus cher des motifs, donc mesuré sur un PILIER
    // d'un seizième de la région, avec le mélange pour témoin sur le même
    // pilier : le coût se lit en rapport, pas en absolu.
    let pilier = BBox::new(
        BlockPos { x: 0, y: -64, z: 0 },
        BlockPos {
            x: 127,
            y: 319,
            z: 127,
        },
    );
    let mut g = c.benchmark_group("bruit");
    g.sample_size(10);
    g.throughput(Throughput::Elements(128 * 384 * 128));
    let bandes = vec![(3, pierre), (1, terre), (2, pierre)];
    let bruit = |genre, octaves, passage| {
        let champ = Champ {
            genre,
            echelle: 12,
            octaves,
            ..Champ::default()
        };
        let b = Bruit::nouveau(bandes.clone(), champ, passage).expect("un bruit valide");
        Plan::nouveau(Masque::Tout, Motif::bruit(b)).avec_seed(7)
    };
    for (nom, plan) in [
        ("0_melange_temoin", melanger.clone()),
        ("1_perlin", bruit(GenreBruit::Perlin, 1, Passage::Net)),
        ("2_perlin_doux", bruit(GenreBruit::Perlin, 1, Passage::Doux)),
        (
            "3_perlin_3_octaves",
            bruit(GenreBruit::Perlin, 3, Passage::Net),
        ),
        ("4_cellules", bruit(GenreBruit::Cellules, 1, Passage::Net)),
        ("5_blanc", bruit(GenreBruit::Blanc, 1, Passage::Net)),
    ] {
        g.bench_function(nom, |b| {
            b.iter_batched_ref(
                || sections.clone(),
                |secs| black_box(joue(&plan, secs, &pilier)),
                BatchSize::LargeInput,
            )
        });
    }
    g.finish();
}

criterion_group!(etages, bench);
criterion_main!(etages);
