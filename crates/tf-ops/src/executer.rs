//! **Un seul aiguillage, pour tous les hôtes.**
//!
//! `catalogue.rs` dit ce qu'une opération PREND ; ce fichier dit comment on la
//! FAIT. Les deux ensemble ferment la boucle : un hôte nomme une opération,
//! remplit ses paramètres, appelle `executer`, et n'a plus rien à savoir.
//!
//! Sans lui, le catalogue n'aurait décrit qu'à moitié. L'exemple `editer`
//! portait deux cent cinquante lignes d'aiguillage — copier, transformer,
//! creuser, coller, déplacer, empiler, lisser, naturaliser, poser un biome —
//! et la coque en aurait écrit une seconde copie. C'est le piège des tables
//! qui divergent dans sa forme la plus coûteuse : pas deux constantes, deux
//! CHAÎNES D'APPELS, dont l'une finirait par oublier que `//hollow` pose de
//! l'air et ne changerait donc rien du tout.
//!
//! ## Il ne parle à personne
//!
//! Le moteur ne s'adresse pas à l'utilisateur — invariant hérité
//! d'`ExeWorldEdit`. `executer` rend donc un `CompteRendu` en DONNÉES : ce
//! qu'il a copié, ce qu'une rotation n'a pas su réécrire, combien de colonnes
//! il a relevées. La ligne de commande l'imprime, la coque l'affiche. Ni l'une
//! ni l'autre ne le reformule, et aucune des deux ne peut se tromper sur un
//! chiffre que l'autre a juste.

use crate::catalogue::{Composee, Travail};
use crate::creuser::{creuser, extrait_creuse};
use crate::edition::{
    appliquer, coller, copier_blocs, deplacer_dans, empiler, extrait_de_forme, Erreur, Pas,
    RapportRegion, HORS_FORME, OCTETS_CREUSAGE, OCTETS_REMPLISSAGE,
};
use crate::forme::Forme;
use crate::masque::Masque;
use crate::naturaliser::Naturaliser;
use crate::plan::Plan;
use crate::presse::Collage;
use crate::relief::{relever, Lissage, SANS_SOL};
use crate::renommer::{Bilan, Noms, RegleDeNom, Renommer};
use crate::terrassement::{boite_d_ecriture, emprise, Remodelage};
use crate::PoserBiome;
use tf_anvil::{Interner, StateId};
use tf_blocks::Transfo;
use tf_world::coords::{BBox, BlockPos};
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{RegionStore, Staging};

/// La règle de réécriture d'un état sous transformation.
///
/// Un type nommé plutôt qu'écrit en place : il apparaît dans `Options`, dans
/// `Presse::transformer` et chez chaque hôte qui en fournit une, et un
/// `Option<&dyn Fn(&str, Transfo) -> Option<String>>` recopié trois fois est
/// trois occasions de se tromper d'un `&`.
pub type Regle<'a> = &'a dyn Fn(&str, Transfo) -> Option<String>;

/// Ce que l'hôte choisit, et que le catalogue ne décrit pas.
///
/// **Ce ne sont pas des paramètres d'opération** : une forme vient des gestes
/// de sélection, une graine du projet, un pack des réglages. Les mettre dans
/// le descripteur les ferait apparaître comme des champs de formulaire pour
/// chaque opération, ce qu'ils ne sont pas.
pub struct Options<'a> {
    /// Compter les blocs modifiés exactement. **× 21 à l'étage palette** :
    /// c'est le parcours qu'on vient d'éviter. Jamais rendu d'office.
    pub compter: bool,
    pub seed: u64,
    /// L'air d'un extrait écrase-t-il la destination ? `false` est le défaut
    /// de WorldEdit, et c'est le bon : on colle un bâtiment sur un terrain.
    pub avec_air: bool,
    /// Le volume visé DANS la sélection. `Boite` ne coûte rien.
    pub forme: Forme,
    /// La règle de réécriture des états sous rotation, INJECTÉE.
    ///
    /// `tf-ops` ne dépend pas de `tf-assets` : les règles se dérivent d'un
    /// pack, et une opération doit rester testable sans pack. Absente, les
    /// cases bougent et les orientations non — ce que le compte rendu DIT.
    pub regle: Option<Regle<'a>>,
    /// Ce que le pack sait des NOMS de blocs, injecté pour la même raison.
    /// Les opérations qui en ont besoin le déclarent (`Cout::pack`) ; sans
    /// lui, un renommage garde toutes les propriétés, et l'essence REFUSE —
    /// elle calcule des noms, et un nom que le jeu ne connaît pas devient de
    /// l'air.
    pub noms: Option<&'a dyn Noms>,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            compter: false,
            seed: 0,
            avec_air: false,
            forme: Forme::Boite,
            regle: None,
            noms: None,
        }
    }
}

/// Ce qu'une exécution a fait, en données.
#[derive(Debug, Default)]
pub struct CompteRendu {
    pub rapport: RapportRegion,
    /// La taille de l'extrait, quand l'opération en a copié un.
    pub extrait: Option<[u32; 3]>,
    pub entites_copiees: usize,
    /// Les ENTITÉS copiées — cadres, tableaux, bêtes.
    pub mobiles_copies: usize,
    /// Ce que la transformation des entités n'a pas su porter exactement.
    pub approches: Vec<crate::mobiles::Approche>,
    /// Les états qu'une rotation n'a pas su réécrire, laissés TELS QUELS.
    ///
    /// **Rendus plutôt que tus** : à moitié tourné, un build est faux d'une
    /// façon qu'aucune capture d'écran ne montre.
    pub intacts: Vec<StateId>,
    /// Vrai si aucune règle n'a été fournie. Sans elle, TOUS les états sont
    /// intacts, et les nommer un par un noierait la seule information utile :
    /// il manque un pack.
    pub sans_regle: bool,
    pub colonnes_relevees: usize,
    /// Les OCTETS que l'opération a tenus en mémoire d'un coup — ses cases
    /// matérialisées, à son appétit par case. Zéro pour tout ce qui
    /// travaille sur des sections packées.
    pub octets_materialises: u64,
    /// Le pas effectif d'un `//stack`, calculé depuis la taille de la
    /// sélection. L'hôte ne le devine pas.
    pub pas: Option<[i32; 3]>,
    /// Ce qu'un RENOMMAGE a fait, en noms : les blocs renommés, et ceux qu'il
    /// a visés sans leur trouver d'équivalent — laissés tels quels, NOMMÉS.
    pub bilan: Option<Bilan>,
    /// Ce qu'un peintre qui GARDE les formes en a fait : les formes changées
    /// de matière (`renommes`), et celles que la matière n'a pas
    /// (`sans_equivalent`) — laissées telles quelles, NOMMÉES. Pas un
    /// renommage : un peintre qui n'a croisé aucune forme n'a rien raté.
    pub formes: Option<Bilan>,
    /// Ce qu'un REMPLISSAGE a pris : ses cases, comptées sans rien coûter, et
    /// en bassin le dessus de l'eau.
    pub rempli: Option<crate::remplissage::Rempli>,
}

impl CompteRendu {
    /// **Ajoute le compte rendu d'une passe de plus** — ce qu'une opération
    /// faite en plusieurs exécutions rend en UN : les correctifs bout à bout
    /// (`RapportRegion::absorber`), les comptes additionnés, les états
    /// intacts une fois chacun, les bilans de renommage UNIS — garder le
    /// premier tairait ce que les passes suivantes ont renommé. La taille
    /// d'un extrait et le pas d'un `//stack` sont ceux de la première passe.
    pub fn absorber(&mut self, autre: CompteRendu) {
        self.rapport.absorber(autre.rapport);
        for s in autre.intacts {
            if !self.intacts.contains(&s) {
                self.intacts.push(s);
            }
        }
        self.approches.extend(autre.approches);
        self.sans_regle |= autre.sans_regle;
        self.entites_copiees += autre.entites_copiees;
        self.mobiles_copies += autre.mobiles_copies;
        self.colonnes_relevees += autre.colonnes_relevees;
        self.octets_materialises += autre.octets_materialises;
        if self.extrait.is_none() {
            self.extrait = autre.extrait;
        }
        if self.pas.is_none() {
            self.pas = autre.pas;
        }
        // Les images d'une symétrie remplissent chacune SA région : les cases
        // s'additionnent, et l'eau la plus haute est celle qu'on annonce.
        match (&mut self.rempli, autre.rempli) {
            (Some(r), Some(a)) => {
                r.cases += a.cases;
                r.niveau = r.niveau.max(a.niveau);
            }
            (r @ None, a) => *r = a,
            (Some(_), None) => {}
        }
        for (mien, sien) in [
            (&mut self.bilan, autre.bilan),
            (&mut self.formes, autre.formes),
        ] {
            match (mien, sien) {
                (Some(b), Some(a)) => {
                    b.renommes.extend(a.renommes);
                    b.sans_equivalent.extend(a.sans_equivalent);
                }
                (b @ None, a) => *b = a,
                (Some(_), None) => {}
            }
        }
    }
}

/// **Exécute un travail. Le seul chemin.**
///
/// `sel` est la sélection FINALE — les gestes (`//expand`, `//chunk`) ont déjà
/// été appliqués par l'hôte, parce que c'est elle qui décide de la portée, des
/// formes et de ce que le rapport annoncera. Les appliquer après rendrait un
/// chiffre qui ne correspond à rien.
pub fn executer<S: RegionSource, O: RegionStore>(
    travail: &Travail,
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    interner: &mut Interner,
    opts: &Options,
) -> Result<CompteRendu, Erreur> {
    let mut cr = CompteRendu::default();
    let air = interner.intern("minecraft:air");

    // ── ce qui n'est pas « un masque et un motif »
    let composee = match travail {
        Travail::Direct { plan, .. } => {
            let plan = plan.clone().avec_seed(opts.seed);
            let plan = if opts.compter {
                plan.en_comptant()
            } else {
                plan
            };
            let plan = match &opts.forme {
                Forme::Boite => plan,
                f => plan.dans(f.clone()),
            };
            let portee = plan.portee(sel);
            cr.rapport = appliquer(staging, dim, folder, &portee, &plan, interner)?;
            return Ok(cr);
        }
        Travail::Composee(c) => c,
    };

    match composee {
        // ── celles qui s'appliquent directement
        Composee::Biome { nom } => {
            let op = PoserBiome {
                biome: interner.intern(nom),
                compter: opts.compter,
            };
            cr.rapport = appliquer(staging, dim, folder, sel, &op, interner)?;
        }
        Composee::Naturaliser {
            surface,
            sous_sol,
            roche,
            profondeur,
        } => {
            let mut n = Naturaliser::nouveau(
                interner.intern(surface),
                interner.intern(sous_sol),
                interner.intern(roche),
                air,
            );
            n.profondeur = *profondeur;
            n.compter = opts.compter;
            cr.rapport = appliquer(staging, dim, folder, sel, &n, interner)?;
        }
        Composee::Deplacer { decalage, remplir } => {
            let remplissage = interner.intern(remplir);
            // La FORME voyage : un lasso ou une baguette se déplace pour ce
            // qu'il est, pas pour sa boîte.
            cr.rapport = deplacer_dans(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                pas(*decalage, opts, air),
                remplissage,
                interner,
            )?;
        }
        Composee::Empiler { fois, direction } => {
            // **Le pas d'un `//stack` est la TAILLE de la sélection**, pas un
            // bloc : c'est ce que fait WorldEdit, et c'est ce qu'on veut neuf
            // fois sur dix — un mur qu'on prolonge.
            let (sx, sy, sz) = sel.size();
            let d = direction.pas();
            let d = [d[0] * sx as i32, d[1] * sy as i32, d[2] * sz as i32];
            cr.pas = Some(d);
            cr.rapport = empiler(
                staging,
                dim,
                folder,
                sel,
                pas(d, opts, air),
                *fois,
                interner,
            )?;
        }
        Composee::Lisser { rayon, passes } => {
            // **La lecture DÉBORDE de la sélection**, du rayon du noyau. Sans
            // cette marge, le bord se moyennerait contre des colonnes qu'on
            // n'a pas lues — donc contre du vide — et s'effondrerait.
            let m = *rayon as i32;
            let large = BBox::new(
                BlockPos {
                    x: sel.min.x - m,
                    y: sel.min.y,
                    z: sel.min.z - m,
                },
                BlockPos {
                    x: sel.max.x + m,
                    y: sel.max.y,
                    z: sel.max.z + m,
                },
            );
            let solide = Masque::Non(Box::new(Masque::Etat(air)));
            let brute = relever(staging, dim, folder, &large, &solide, interner)?;
            cr.colonnes_relevees = brute.h.len();
            let (sx, _, sz) = sel.size();
            let voulue = brute
                .lissee(*rayon, (*passes).max(1))
                .resserree(sel.min.x, sel.min.z, sx, sz);
            let op = Lissage {
                carte: &voulue,
                vide: air,
                compter: opts.compter,
                forme: &opts.forme,
            };
            cr.rapport = appliquer(staging, dim, folder, sel, &op, interner)?;
        }
        Composee::GarderFormes { id, masque, motif } => {
            let Some(noms) = opts.noms else {
                return Err(Erreur::SansPack {
                    operation: crate::catalogue::descripteur(id).map_or(id, |d| d.label),
                    pourquoi: "garder les formes demande de savoir quelles dalles, quels \
                               escaliers, quels quarts de bloc la matière a",
                });
            };
            let mut op =
                crate::garde_forme::PeintureEnFormes::nouveau(masque.clone(), motif.clone(), noms);
            op.seed = opts.seed;
            op.compter = opts.compter;
            op.forme = opts.forme.clone();
            // Une opération ne paie que sa PORTÉE, comme le plan qu'elle
            // enveloppe : la sélection resserrée sur la forme.
            let portee = match op.forme.bornes() {
                Some(b) => sel.intersection(&b).unwrap_or(*sel),
                None => *sel,
            };
            cr.rapport = appliquer(staging, dim, folder, &portee, &op, interner)?;
            cr.formes = Some(op.bilan());
        }
        Composee::LisserFormes(d) => {
            const OPERATION: &str = "Lisser en formes";
            let Some(noms) = opts.noms else {
                return Err(Erreur::SansPack {
                    operation: OPERATION,
                    pourquoi: "ses formes — dalles, escaliers, quarts de bloc — et ce \
                               qu'elles remplissent ne se lisent que dans le pack",
                });
            };
            let fam =
                crate::lissage_formes::famille(noms, d).map_err(|pourquoi| Erreur::Famille {
                    operation: OPERATION,
                    pourquoi,
                })?;
            let pret = crate::lissage_formes::preparer(&fam, interner);
            // La lecture DÉBORDE du rayon, comme celle du lissage : le bord se
            // moyenne contre ce qui est là, et les quarts d'une colonne du
            // bord lisent leur voisine du dehors.
            let m = d.rayon.max(1) as i32;
            let large = BBox::new(
                BlockPos {
                    x: sel.min.x - m,
                    y: sel.min.y,
                    z: sel.min.z - m,
                },
                BlockPos {
                    x: sel.max.x + m,
                    y: sel.max.y,
                    z: sel.max.z + m,
                },
            );
            let brute = crate::lissage_formes::relever_surface(
                staging,
                dim,
                folder,
                &large,
                &pret.airs,
                &pret.connues,
                interner,
            )?;
            cr.colonnes_relevees = brute.s.len();
            let lisse = brute.lissee(d.rayon, d.passes.max(1));
            // Hors de la sélection, la surface reste celle du MONDE : c'est ce
            // qui y sera encore après, et le bord s'y raccorde.
            let mut voulue = brute.clone();
            for z in sel.min.z..=sel.max.z {
                for x in sel.min.x..=sel.max.x {
                    if let Some(v) = lisse.get(x, z) {
                        voulue.set(x, z, v);
                    }
                }
            }
            let op = pret.ecrivain(&voulue, air, opts.compter, &opts.forme);
            cr.rapport = appliquer(staging, dim, folder, sel, &op, interner)?;
        }
        Composee::PoserFormes { famille, garder } => {
            const OPERATION: &str = "Poser en formes";
            let Some(noms) = opts.noms else {
                return Err(Erreur::SansPack {
                    operation: OPERATION,
                    pourquoi: "le dessus s'habille de dalles, d'escaliers et de quarts de \
                               bloc, qui ne se lisent que dans le pack",
                });
            };
            let fam = crate::lissage_formes::famille(noms, famille).map_err(|pourquoi| {
                Erreur::Famille {
                    operation: OPERATION,
                    pourquoi,
                }
            })?;
            // Une forme au huitième près s'habille dans TOUTES les
            // orientations, d'une passe : dessus, flancs, dessous.
            if let Forme::Huitiemes(h) = &opts.forme {
                let fam =
                    crate::lissage_formes::famille_toutes(noms, famille).map_err(|pourquoi| {
                        Erreur::Famille {
                            operation: OPERATION,
                            pourquoi,
                        }
                    })?;
                let pret = crate::lissage_formes::preparer(&fam, interner);
                let habilleur = crate::lissage_formes::Habilleur::nouveau(h, &fam);
                let op = crate::lissage_formes::HabitEnHuitiemes {
                    habilleur: &habilleur,
                    pret: &pret,
                    garder: *garder,
                    compter: opts.compter,
                };
                let portee = h
                    .bornes()
                    .and_then(|b| sel.intersection(&b))
                    .unwrap_or(*sel);
                cr.rapport = appliquer(staging, dim, folder, &portee, &op, interner)?;
                return Ok(cr);
            }
            let pret = crate::lissage_formes::preparer(&fam, interner);
            // 1. La forme, du bloc PLEIN — dans l'air seul si l'on garde ce
            //    qui est bâti.
            let masque = if *garder {
                Masque::parmi(pret.airs.to_vec())
            } else {
                Masque::Tout
            };
            let mut plan =
                Plan::nouveau(masque, crate::motif::Motif::Bloc(pret.plein)).avec_seed(opts.seed);
            if opts.compter {
                plan = plan.en_comptant();
            }
            let plan = match &opts.forme {
                Forme::Boite => plan,
                f => plan.dans(f.clone()),
            };
            let portee = plan.portee(sel);
            let mut total = appliquer(staging, dim, folder, &portee, &plan, interner)?;
            // 2. Son dessus, habillé : la surface de la FORME, moyennée le
            //    long d'elle seule, écrite dans la case du dessus de chaque
            //    colonne et celle d'au-dessus.
            let (dessus, habit) = dessus_de_la_forme(&opts.forme, &portee);
            let voulue = dessus.lissee(famille.rayon, 1);
            if voulue != dessus {
                let habit = Forme::cases(habit);
                // La portée suffit : une moyenne ne monte jamais au-dessus de
                // la plus haute colonne, donc la case d'au-dessus d'une
                // colonne qui monte est sous le haut de la forme.
                let op = pret.ecrivain(&voulue, air, opts.compter, &habit);
                match appliquer(staging, dim, folder, &portee, &op, interner) {
                    Ok(r) => total.absorber(r),
                    Err(e) => return Err(crate::edition::echouer(staging, &total, e)),
                }
            }
            cr.rapport = total;
        }
        Composee::ReliefFormes { relief: t, famille } => {
            let operation =
                crate::catalogue::descripteur(travail.id()).map_or("Relief", |d| d.label);
            let Some(noms) = opts.noms else {
                return Err(Erreur::SansPack {
                    operation,
                    pourquoi: "en formes, la surface s'habille de dalles, d'escaliers et de \
                               quarts de bloc, qui ne se lisent que dans le pack",
                });
            };
            let fam = crate::lissage_formes::famille(noms, famille).map_err(|pourquoi| {
                Erreur::Famille {
                    operation,
                    pourquoi,
                }
            })?;
            let pret = crate::lissage_formes::preparer(&fam, interner);
            // La lecture : une colonne de MARGE — les quarts d'une colonne du
            // bord lisent leur voisine du dehors — et une case au-dessus de
            // la sélection, comme le relief : une colonne dont le dessus est
            // plus haut n'est pas à nous.
            let lecture = BBox::new(
                BlockPos {
                    x: sel.min.x - 1,
                    y: sel.min.y,
                    z: sel.min.z - 1,
                },
                BlockPos {
                    x: sel.max.x + 1,
                    y: sel.max.y + 1,
                    z: sel.max.z + 1,
                },
            );
            let mut lue = crate::lissage_formes::relever_surface(
                staging,
                dim,
                folder,
                &lecture,
                &pret.airs,
                &pret.connues,
                interner,
            )?;
            let plafond = (sel.max.y as i64 + 1) * crate::lissage_formes::UN;
            for s in lue.s.iter_mut() {
                if *s != crate::lissage_formes::SANS && *s > plafond {
                    *s = crate::lissage_formes::SANS;
                }
            }
            cr.colonnes_relevees = lue.s.len();
            let dedans = emprise(&opts.forme, sel).dedans;
            let voulue = relief_en_formes(t, &lue, &dedans, sel);
            // La forme ne dit que QUELLES colonnes bougent, comme au bloc près :
            // l'écriture va à la hauteur que la surface demande, pas seulement
            // dans les cases de la forme — un trait qui élève de quatre pose
            // au-dessus de ses propres cases.
            if let Some((boite, cases)) =
                crate::lissage_formes::cases_des_changements(&lue, &voulue, sel)
            {
                let cases = Forme::cases(cases);
                let op = pret.ecrivain(&voulue, air, opts.compter, &cases);
                cr.rapport = appliquer(staging, dim, folder, &boite, &op, interner)?;
            }
        }
        Composee::Relief(t) => {
            // Les TROIS airs ne sont pas du sol : `cave_air` sous la surface
            // d'un monde ancien n'est pas une surface.
            let airs = crate::catalogue::AIRS.map(|a| interner.intern(a));
            let solide = Masque::Non(Box::new(Masque::parmi(airs.to_vec())));
            // La lecture monte d'UNE case au-dessus de la sélection : une
            // colonne dont le premier bloc plein est plus haut — sous un
            // surplomb, un arbre — n'est pas à nous, et on ne la creuse pas
            // par en dessous.
            let lecture = BBox::new(
                sel.min,
                BlockPos {
                    y: sel.max.y + 1,
                    ..sel.max
                },
            );
            let mut lue = relever(staging, dim, folder, &lecture, &solide, interner)?;
            for h in lue.h.iter_mut().filter(|h| **h > sel.max.y) {
                *h = SANS_SOL;
            }
            cr.colonnes_relevees = lue.h.len();
            let dedans = emprise(&opts.forme, sel).dedans;
            let visee = t.visee(&lue, &dedans, (sel.min.y, sel.max.y));
            // Rien ne change : rien à décoder, rien à écrire.
            if let Some(boite) = boite_d_ecriture(&lue, &visee, sel) {
                let op = Remodelage {
                    lue: &lue,
                    visee: &visee,
                    airs,
                    vide: air,
                    compter: opts.compter,
                };
                cr.rapport = appliquer(staging, dim, folder, &boite, &op, interner)?;
            }
        }

        // ── celles qui passent par un extrait
        Composee::CopierVers { decalage, transfo } => {
            // Une forme libre ne copie que ce qu'elle CONTIENT : dupliquer un
            // lasso pose le lasso, pas sa boîte — et son dehors ne s'écrit
            // jamais, même quand l'air de la forme écrase l'arrivée.
            let (mut p, pas) = extrait_de_forme(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                pas(*decalage, opts, air),
                interner,
            )?;
            if folder == Folder::Region {
                p.mobiles = crate::mobiles::copier_mobiles_dans(staging, dim, sel, &opts.forme)?;
            }
            cr.extrait = Some(p.taille);
            cr.entites_copiees = p.entites.len();
            cr.mobiles_copies = p.mobiles.len();
            if let Some(t) = transfo {
                cr.sans_regle = opts.regle.is_none();
                let r = p.transformer(*t, interner, &|cle, t| opts.regle.and_then(|f| f(cle, t)));
                // Le marqueur du dehors n'est pas un état que la règle
                // ignore : le compter annoncerait un trou qui n'existe pas.
                cr.intacts = r.intacts.into_iter().filter(|&s| s != HORS_FORME).collect();
                cr.approches = r.approches;
                p = r.presse;
            }
            // `coller` et non un `Collage` nu : c'est lui qui pose AUSSI les
            // entités de l'extrait. Un collage monté ici les aurait perdues
            // en route — la jonction s'écrit une fois.
            cr.rapport = coller(staging, dim, folder, &p, sel.min, pas, interner)?;
        }
        Composee::Pivoter { transfo } => {
            cr.sans_regle = opts.regle.is_none();
            let r = crate::pivot::pivoter(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                *transfo,
                pas([0; 3], opts, air),
                interner,
                &|cle, t| opts.regle.and_then(|f| f(cle, t)),
            )?;
            cr.extrait = Some(r.taille);
            cr.entites_copiees = r.entites;
            cr.intacts = r.intacts;
            cr.approches = r.approches;
            cr.rapport = r.rapport;
        }
        Composee::Reseau { axe, nombre, angle } => {
            cr.sans_regle = opts.regle.is_none();
            let t = crate::axe::reseau(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                *axe,
                *nombre,
                *angle,
                pas([0; 3], opts, air),
                interner,
                &|cle, t| opts.regle.and_then(|f| f(cle, t)),
            )?;
            rendre_tour(&mut cr, t);
        }
        Composee::Revolution { axe, angle } => {
            cr.sans_regle = opts.regle.is_none();
            let t = crate::axe::revolution(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                *axe,
                *angle,
                pas([0; 3], opts, air),
                interner,
                &|cle, t| opts.regle.and_then(|f| f(cle, t)),
            )?;
            rendre_tour(&mut cr, t);
        }
        Composee::Suivre { trace } => {
            cr.sans_regle = opts.regle.is_none();
            let t = crate::suivre::suivre(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                trace,
                pas([0; 3], opts, air),
                interner,
                &|cle, t| opts.regle.and_then(|f| f(cle, t)),
            )?;
            rendre_tour(&mut cr, t);
        }
        Composee::Torsion { angle } => {
            cr.sans_regle = opts.regle.is_none();
            let t = crate::axe::torsion(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                *angle,
                pas([0; 3], opts, air),
                interner,
                &|cle, t| opts.regle.and_then(|f| f(cle, t)),
            )?;
            rendre_tour(&mut cr, t);
        }
        Composee::RemplacerEtat { regle } => {
            cr.bilan = Some(renommer(
                staging, dim, folder, sel, regle, opts, interner, &mut cr,
            )?);
        }
        Composee::Essence { regle } => {
            if opts.noms.is_none() {
                return Err(Erreur::SansPack {
                    operation: "Changer d'essence",
                    pourquoi: "elle CALCULE des noms de blocs, et seul le pack dit \
                               lesquels existent — un nom que le jeu ne connaît pas \
                               devient de l'air",
                });
            }
            cr.bilan = Some(renommer(
                staging, dim, folder, sel, regle, opts, interner, &mut cr,
            )?);
        }
        Composee::Extruder { direction, couches } => {
            // La FORME est la face : celle que l'outil a trouvée sous le
            // curseur, ou la tranche de la sélection qui regarde par là.
            let (rapport, lues) = crate::extrusion::extruder(
                staging,
                dim,
                folder,
                sel,
                &opts.forme,
                *direction,
                *couches,
                opts.compter,
                interner,
            )?;
            cr.rapport = rapport;
            cr.octets_materialises = lues * crate::edition::OCTETS_COPIE;
        }
        Composee::Creuser { epaisseur } => {
            // Le creusage a son PROPRE appétit — la copie, les quatre tampons
            // de diffusion, et l'extrait creusé. Vérifier avec celui de
            // `//copy` laisserait passer trois fois trop, et une allocation
            // refusée ABANDONNE le processus au lieu de rendre une erreur.
            cr.octets_materialises =
                crate::edition::verifier_materialisable(sel, OCTETS_CREUSAGE)? * OCTETS_CREUSAGE;
            // Les blocs SEULS : l'extrait creusé se repose à sa propre place,
            // et des entités qui le suivraient seraient reposées par-dessus
            // elles-mêmes avec d'autres `UUID` — des doublons.
            let p = copier_blocs(staging, dim, folder, sel, interner)?;
            cr.extrait = Some(p.taille);
            let solide = Masque::Non(Box::new(Masque::Etat(air)));
            let c = creuser(&p, &solide, (*epaisseur).max(1));
            let vide = extrait_creuse(&p, &c, air);
            let collage = Collage {
                presse: &vide,
                coin: sel.min,
                // **Creuser POSE de l'air.** Sans `avec_air`, le collage
                // sauterait exactement les cases qu'on vient de calculer et ne
                // changerait rien — une opération qui s'exécute, se rapporte,
                // et ne fait rien.
                avec_air: true,
                air,
                compter: opts.compter,
            };
            let portee = collage.bornes();
            cr.rapport = appliquer(staging, dim, folder, &portee, &collage, interner)?;
        }
        Composee::Remplissage {
            bloc,
            depart,
            etendue,
            face,
            critere,
            bord,
        } => {
            let depart = BlockPos::new(depart[0], depart[1], depart[2]);
            if !sel.contains(depart) {
                return Err(Erreur::Refus {
                    operation: crate::remplissage::LIBELLE,
                    pourquoi: "le départ est hors de la sélection — c'est elle qui borne \
                               la région",
                });
            }
            // La sélection ET une case autour, qui dit si la région fuit. Son
            // appétit à elle, vérifié AVANT de lire — `Materialise` dans le
            // descripteur annonce le même chiffre.
            let lue = crate::remplissage::boite_lue(sel);
            cr.octets_materialises =
                crate::edition::verifier_materialisable(&lue, OCTETS_REMPLISSAGE)?
                    * OCTETS_REMPLISSAGE;
            let p = copier_blocs(staging, dim, folder, &lue, interner)?;
            cr.extrait = Some(p.taille);
            let bloc = interner.intern(bloc);
            let airs = crate::catalogue::AIRS.map(|a| interner.intern(a));
            let lecteur: &Interner = interner;
            // Le nom seul, avant le `|` des propriétés : la clé d'identité.
            let nom_de = |id: StateId| {
                lecteur
                    .resolve(id)
                    .map(|k| k.split('|').next().unwrap_or(k))
            };
            // Les trois airs ne font qu'UN vide, quelle que soit la
            // ressemblance : une grotte est pleine de `cave_air`, ce qu'on y a
            // creusé d'`air`. Chaque état lu a été interné par la copie : son
            // nom se résout toujours.
            let accepte = |id0: StateId, id: StateId| -> bool {
                if airs.contains(&id0) {
                    return airs.contains(&id);
                }
                match critere {
                    crate::remplissage::Ressemblance::MemeEtat => id == id0,
                    crate::remplissage::Ressemblance::MemeBloc => nom_de(id) == nom_de(id0),
                }
            };
            let demande = crate::remplissage::Demande {
                sel: *sel,
                depart,
                etendue: *etendue,
                face: *face,
                bord: *bord,
                accepte: &accepte,
            };
            let region =
                crate::remplissage::region(&p, lue.min, &demande).map_err(|s| Erreur::Fuite {
                    operation: crate::remplissage::LIBELLE,
                    case: s.case,
                    sortie: s.direction,
                })?;
            cr.rempli = Some(crate::remplissage::Rempli {
                cases: region.cases.len(),
                niveau: region.niveau,
            });
            let mut plan = Plan::nouveau(Masque::Tout, crate::motif::Motif::Bloc(bloc))
                .dans(Forme::cases(region.cases));
            if opts.compter {
                plan = plan.en_comptant();
            }
            let portee = plan.portee(sel);
            cr.rapport = appliquer(staging, dim, folder, &portee, &plan, interner)?;
        }
    }
    Ok(cr)
}

/// **Le dessus d'une forme**, colonne par colonne — le haut de sa plus haute
/// case, en [`UN`]-ièmes, une colonne de marge autour, `SANS` là où la forme
/// n'est pas —, et les cases que son habit peut toucher : ce dessus et la
/// case juste au-dessus, dans chaque colonne. Une boîte pleine a un dessus
/// plat : rien à habiller.
///
/// [`UN`]: crate::lissage_formes::UN
pub fn dessus_de_la_forme(
    forme: &Forme,
    b: &BBox,
) -> (crate::lissage_formes::Surface, crate::ensemble::Ensemble) {
    use crate::lissage_formes::{Surface, UN};
    let (sx, _, sz) = b.size();
    let mut s = Surface::vide(b.min.x - 1, b.min.z - 1, sx + 2, sz + 2);
    let mut haut = |x: i32, y: i32, z: i32| {
        let v = (y as i64 + 1) * UN;
        if s.get(x, z).is_none_or(|h| h < v) {
            s.set(x, z, v);
        }
    };
    match forme {
        Forme::Boite => {}
        Forme::Cases(e) => {
            for c in e.cases().filter(|c| b.contains(*c)) {
                haut(c.x, c.y, c.z);
            }
        }
        Forme::Huitiemes(h) => {
            for c in h.cases().cases().filter(|c| b.contains(*c)) {
                haut(c.x, c.y, c.z);
            }
        }
        f => {
            for z in b.min.z..=b.max.z {
                for x in b.min.x..=b.max.x {
                    if let Some(y) = (b.min.y..=b.max.y).rev().find(|&y| f.contient(x, y, z)) {
                        haut(x, y, z);
                    }
                }
            }
        }
    }
    let mut habit = crate::ensemble::Ensemble::new();
    for z in b.min.z..=b.max.z {
        for x in b.min.x..=b.max.x {
            if let Some(v) = s.get(x, z) {
                let y = (v / UN - 1) as i32;
                habit.inserer(BlockPos { x, y, z });
                if let Some(au_dessus) = y.checked_add(1) {
                    habit.inserer(BlockPos { x, y: au_dessus, z });
                }
            }
        }
    }
    (s, habit)
}

/// **La surface que le relief VEUT, en fractions de bloc** : la carte visée
/// du relief (`Terrassement::visee_en`), calculée en [`UN`]-ièmes sur le
/// DESSUS de chaque colonne — une dalle du bas est un dessus à mi-case —, puis
/// rendue comme une surface (le haut de ce qui est rempli). Hors de
/// l'emprise, et dans la marge, la surface reste celle du monde : c'est ce
/// qui y sera encore après, et le bord s'y raccorde.
///
/// [`UN`]: crate::lissage_formes::UN
pub fn relief_en_formes(
    t: &crate::terrassement::Terrassement,
    lue: &crate::lissage_formes::Surface,
    dedans: &[bool],
    sel: &BBox,
) -> crate::lissage_formes::Surface {
    use crate::lissage_formes::UN;
    let (sx, _, sz) = sel.size();
    let (l, p) = (sx as usize, sz as usize);
    let dessus: Vec<Option<i64>> = (0..l * p)
        .map(|i| {
            lue.get(sel.min.x + (i % l) as i32, sel.min.z + (i / l) as i32)
                .map(|s| s - UN)
        })
        .collect();
    let visees = t.visee_en(
        (sel.min.x, sel.min.z),
        (l, p),
        &dessus,
        dedans,
        (sel.min.y, sel.max.y),
        UN,
    );
    let mut voulue = lue.clone();
    for (i, v) in visees.into_iter().enumerate() {
        if let Some(v) = v {
            voulue.set(
                sel.min.x + (i % l) as i32,
                sel.min.z + (i / l) as i32,
                v + UN,
            );
        }
    }
    voulue
}

/// Un renommage, de bout en bout : la forme, la portée, puis le bilan en noms.
#[allow(clippy::too_many_arguments)]
fn renommer<S: RegionSource, O: RegionStore>(
    staging: &Staging<S, O>,
    dim: &Dimension,
    folder: Folder,
    sel: &BBox,
    regle: &RegleDeNom,
    opts: &Options,
    interner: &mut Interner,
    cr: &mut CompteRendu,
) -> Result<Bilan, Erreur> {
    let mut op = Renommer::nouveau(regle.clone(), opts.noms);
    op.compter = opts.compter;
    op.forme = opts.forme.clone();
    // Une opération ne paie que sa PORTÉE : la sélection resserrée sur la
    // forme, comme un plan.
    let portee = match op.forme.bornes() {
        Some(b) => sel.intersection(&b).unwrap_or(*sel),
        None => *sel,
    };
    cr.rapport = appliquer(staging, dim, folder, &portee, &op, interner)?;
    Ok(op.bilan())
}

/// Ce qu'une opération autour d'un axe rend, versé au compte rendu.
fn rendre_tour(cr: &mut CompteRendu, t: crate::axe::Tour) {
    cr.extrait = Some(t.taille);
    cr.entites_copiees = t.entites;
    cr.intacts = t.intacts;
    cr.rapport = t.rapport;
}

fn pas(d: [i32; 3], opts: &Options, air: StateId) -> Pas {
    Pas {
        d,
        avec_air: opts.avec_air,
        air,
        compter: opts.compter,
    }
}

/// Le plan nu d'un travail direct, pour un hôte qui veut l'inspecter avant de
/// l'exécuter (ce que coûtera l'étage, par exemple) sans rien écrire.
pub fn plan_de(travail: &Travail) -> Option<&Plan> {
    match travail {
        Travail::Direct { plan, .. } => Some(plan),
        Travail::Composee(_) => None,
    }
}
