//! **Le moteur dans un fil à part. L'interface ne bloque jamais.**
//!
//! C'est une règle d'architecture, pas une optimisation, et elle ne se
//! retrofite pas : une opération de trois secondes sur la boucle d'images fige
//! la fenêtre, et une fenêtre figée est indistinguable d'une fenêtre plantée.
//! L'utilisateur clique ailleurs, Windows la grise, et on ne peut même plus lui
//! dire que ça travaille.
//!
//! ## Ce qui traverse la frontière
//!
//! Des COMMANDES et des RÉPONSES, jamais un monde. Le fil est propriétaire du
//! chantier — la copie de travail, le journal, la table d'états — et rien
//! d'autre ne le touche. Ce n'est pas de la prudence : un `StateId` n'a de
//! sens que relativement à SON interner, et deux fils qui en tiendraient
//! chacun un compareraient deux systèmes de coordonnées.
//!
//! ## Et si le fil meurt ?
//!
//! Une opération qui panique tuerait le moteur en silence : l'interface
//! resterait vivante, les boutons répondraient, et plus rien n'arriverait. Le
//! fil attrape donc ce qu'il peut (`catch_unwind` autour de CHAQUE commande)
//! et rend un `Echec` qui nomme la panique et son rapport — puis continue. Un
//! moteur mort se dit ; il ne se devine pas. (Cette phrase a précédé le code
//! d'une bonne vingtaine de commits : le fil mourait bel et bien à la première
//! panique, et seul un test qui en PROVOQUE une l'a montré.)

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;

use tf_anvil::Interner;
use tf_blocks::Transfo;
use tf_formats::{Format, Meta};
use tf_ops::catalogue::{construire, Params, Valeur};
use tf_ops::composant::{self, Projet};
use tf_ops::edition::{coller, copier_dans, rejouer, Pas, Sens};
use tf_ops::elements::{self, Categorie, Choix, Gabarit, Implantation};
use tf_ops::executer::{executer, Options};
use tf_ops::{Forme, Presse, Symetrie};
use tf_world::coords::{BBox, BlockPos, Height};
use tf_world::journal::{Journal, Record};
use tf_world::source::{Dimension, Folder, RegionSource};
use tf_world::staging::{CommitError, RegionStore, Staging};
use tf_world::{Fermeture, Seance};

/// **Ce qui garde la trace du chantier sur le disque** — la séance.
///
/// Un trait et pas `Seance` directement : le moteur se teste sur une copie de
/// travail en mémoire, qui n'a pas de disque derrière elle.
pub trait Carnet: Send {
    /// Une action commence. Si le programme s'arrête pendant, la reprise
    /// saura laquelle.
    fn commencer(&mut self, label: &str);
    /// Elle est finie, réussie ou non.
    fn terminer(&mut self);
    /// Range des enregistrements du journal. Le journal en mémoire est
    /// prêté : au-delà de son plafond, le carnet l'élague.
    fn noter(&mut self, journal: &mut Journal, records: &[Record]) -> Result<(), String>;
    /// Le chantier s'arrête. Rend ce qu'il faut en dire.
    fn fermer(self: Box<Self>) -> String;
}

impl Carnet for Seance {
    fn commencer(&mut self, label: &str) {
        // Une marque qui ne s'écrit pas n'empêche pas d'éditer : elle ne
        // servirait qu'à DIRE une interruption qui n'a pas eu lieu.
        let _ = Seance::commencer(self, label);
    }

    fn terminer(&mut self) {
        let _ = Seance::terminer(self);
    }

    fn noter(&mut self, journal: &mut Journal, records: &[Record]) -> Result<(), String> {
        Seance::noter(self, journal, records).map_err(|e| e.to_string())
    }

    fn fermer(self: Box<Self>) -> String {
        match Seance::fermer(*self) {
            Ok(Fermeture::Effacee) => "séance close : la save porte tout".into(),
            Ok(Fermeture::Gardee { regions, fichiers }) => format!(
                "séance gardée : {regions} région(s) modifiée(s){} pas encore écrites dans \
                 la save — elles seront là à la prochaine ouverture de ce monde",
                if fichiers > 0 {
                    " et les documents du monde (composants, murs et dalles typés)"
                } else {
                    ""
                }
            ),
            Err(e) => format!("{e} — la séance est gardée telle quelle"),
        }
    }
}

/// **Ce qu'un geste d'outil écrit**, et que le FIL juge case par case.
///
/// L'état décide OÙ — la boîte, le sens —, le fil calcule QUOI. Une sphère
/// de 256 blocs a seize millions de cases à juger, 70 à 80 ms mesurés
/// (`cargo run --release -p tf-app --example forme`) : cinq images figées
/// si l'interface s'en chargeait au clic, et l'interface n'attend jamais.
#[derive(Debug, Clone)]
pub enum Trace {
    /// Une forme de l'outil Forme, posée dans sa boîte, sa hauteur le long
    /// de `haut`.
    Forme {
        reglage: crate::gestes::ReglageForme,
        boite: BBox,
        haut: [i32; 3],
        /// Au HUITIÈME près (`Forme::Huitiemes`) : ce que « Poser en
        /// formes » habille dessus, flancs et dessous.
        huitiemes: bool,
    },
    /// Un texte de l'outil Texte : son raster, couché sur la face visée. Le
    /// raster vient de l'interface, qui le montre déjà en aperçu ; les CASES
    /// du monde se rangent ici — jusqu'à seize millions, que l'interface ne
    /// doit pas attendre.
    Texte {
        raster: Arc<crate::texte::Raster>,
        placement: crate::texte::PlacementTexte,
        /// La hauteur du monde : ce qui en sort n'est pas posé.
        monde: Height,
    },
    /// Un chemin de l'outil Chemin : ses nœuds et son réglage. La courbe
    /// s'échantillonne et ses cases se rangent ICI — un tube de rayon seize
    /// sur des milliers de blocs, que l'interface ne doit pas attendre.
    Chemin {
        noeuds: Vec<tf_world::coords::BlockPos>,
        reglage: crate::chemin::ReglageChemin,
        /// La hauteur du monde : ce qui en sort n'est pas posé.
        monde: Height,
        /// Au HUITIÈME près, comme la forme.
        huitiemes: bool,
    },
    /// Un VOLUME de l'outil Volume : la face tracée — ses points dans le
    /// plan perpendiculaire à `axe` — poussée de la première couche à la
    /// dernière. Le prisme se range ICI : une face de cent mille cases sur
    /// deux cents couches, que l'interface ne doit pas attendre.
    Prisme {
        points: Vec<[i32; 2]>,
        axe: usize,
        couches: (i32, i32),
        /// La hauteur du monde : ce qui en sort n'est pas posé.
        monde: Height,
    },
    /// Rien à juger : la boîte et la forme sont DONNÉES — un trait de
    /// relief, rangé par le pinceau lui-même, et la boîte que l'opération
    /// doit LIRE, plus haute que ses cases (`GesteRelief::boite`) ; ou la
    /// sélection.
    Donnee { sel: BBox, forme: Forme },
}

impl Trace {
    /// Les cases du geste et la boîte que l'opération reçoit : leurs bornes
    /// EXACTES — elle ne paie que la forme, jamais sa boîte —, sauf la
    /// boîte d'un relief, qu'il doit lire plus haut et plus bas.
    pub fn cases(&self) -> Result<(BBox, Forme), String> {
        match self {
            Trace::Forme {
                reglage,
                boite,
                haut,
                huitiemes: true,
            } => {
                let h = reglage
                    .huitiemes_dans(boite, *haut)
                    .ok_or("la forme ne tient pas dans sa boîte")?;
                let bornes = h.bornes().ok_or("la forme ne contient aucun bloc")?;
                Ok((bornes, Forme::Huitiemes(std::sync::Arc::new(h))))
            }
            Trace::Forme {
                reglage,
                boite,
                haut,
                huitiemes: false,
            } => {
                let cases = reglage
                    .cases_dans(boite, *haut)
                    .ok_or("la forme ne tient pas dans sa boîte")?;
                let bornes = cases.bornes().ok_or("la forme ne contient aucun bloc")?;
                Ok((bornes, Forme::Cases(std::sync::Arc::new(cases))))
            }
            Trace::Texte {
                raster,
                placement,
                monde,
            } => {
                if placement.demi {
                    let (bornes, h) = placement.huitiemes(raster, *monde)?;
                    return Ok((bornes, Forme::Huitiemes(std::sync::Arc::new(h))));
                }
                let (bornes, cases) = placement.cases(raster, *monde)?;
                Ok((bornes, Forme::Cases(std::sync::Arc::new(cases))))
            }
            Trace::Chemin {
                noeuds,
                reglage,
                monde,
                huitiemes,
            } => {
                if *huitiemes {
                    let (bornes, h) = crate::chemin::huitiemes(noeuds, reglage, *monde)?;
                    return Ok((bornes, Forme::Huitiemes(std::sync::Arc::new(h))));
                }
                let (bornes, cases) = crate::chemin::cases(noeuds, reglage, *monde)?;
                Ok((bornes, Forme::Cases(std::sync::Arc::new(cases))))
            }
            Trace::Prisme {
                points,
                axe,
                couches,
                monde,
            } => {
                let p = tf_ops::trace::prisme(
                    points,
                    *axe,
                    couches.0,
                    couches.1,
                    (monde.min_y, monde.max_y),
                )
                .map_err(|e| e.to_string())?;
                let bornes = p.bornes().ok_or("le volume ne contient aucun bloc")?;
                Ok((bornes, Forme::Cases(std::sync::Arc::new(p.construire()))))
            }
            Trace::Donnee { sel, forme } => Ok((*sel, forme.clone())),
        }
    }
}

/// Ce qu'on demande au moteur.
#[derive(Debug, Clone)]
pub enum Commande {
    Appliquer {
        /// L'identifiant CATALOGUE. Le fil appellera `construire`, donc la
        /// normalisation est faite là-bas — l'interface ne peut pas la sauter.
        op: &'static str,
        params: Params,
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
    },
    Annuler,
    Refaire,
    /// **Écrit la copie de travail dans la save.**
    ///
    /// L'ordre est celui que le projet s'impose et que `Staging::commit` fait
    /// respecter : refuser si Minecraft tient le monde, sauvegarder en copie
    /// horodatée, PUIS écrire. Une sauvegarde prise après la première écriture
    /// ne sauvegarde plus rien.
    ///
    /// `confirme_sans_verrou` : hors Windows le verrou est consultatif et une
    /// ouverture réussie ne prouve rien. On ne réduit PAS ça à un booléen dans
    /// le moteur — c'est l'utilisateur qui confirme que le jeu est fermé, et
    /// l'interface qui le lui demande.
    Ecrire {
        confirme_sans_verrou: bool,
    },
    /// Une action sur les COMPOSANTS du monde. Une entrée de journal, comme
    /// une opération : un Ctrl+Z défait la mise à jour d'une définition ET ses
    /// réestampages.
    Composant(ActionComposant),
    /// Une action sur les ÉLÉMENTS TYPÉS — murs et dalles. Une entrée de
    /// journal : un Ctrl+Z défait la modification d'un type ET tous les murs
    /// qu'elle a redessinés.
    Element(ActionElement),
    /// **Copie la sélection dans un fichier d'échange.** Ni le monde ni le
    /// journal ne sont touchés. Le fichier n'est JAMAIS écrasé : un nom déjà
    /// pris devient « nom (2) » — l'export d'hier est peut-être celui qu'on
    /// voulait garder. La FORME décide de ce qui part, comme pour une copie :
    /// un lasso exporte ce qu'il a entouré, de l'air autour.
    Exporter {
        sel: BBox,
        forme: Forme,
        format: Format,
        chemin: PathBuf,
        meta: Meta,
    },
    /// Lit un fichier d'échange dans le PRESSE-PAPIERS du chantier.
    Importer {
        chemin: PathBuf,
    },
    /// **Range le PRESSE-PAPIERS dans la bibliothèque de plans** — le
    /// *Create Blueprint* d'Axiom (Ctrl+P). Un `.schem` (Sponge v3), que
    /// WorldEdit relit ; jamais écrasé, comme un export : un nom pris
    /// devient « nom (2) ». Ni le monde ni le journal ne sont touchés.
    RangerPlan {
        chemin: PathBuf,
        meta: Meta,
    },
    /// La sélection devient le presse-papiers — `//copy`. La FORME décide
    /// de ce qui part : hors d'elle, l'extrait porte de l'air.
    Copier {
        sel: BBox,
        forme: Forme,
    },
    /// **Un trait de SCULPTURE** : l'opération du geste
    /// (`Sculpture::op`), sur les cases du trait, journalisée sous le nom du
    /// geste — « Sculpter · creuser » est une peinture d'air, mais
    /// l'historique doit dire ce que l'utilisateur a fait.
    Sculpter {
        geste: crate::gestes::Sculpture,
        params: Params,
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
    },
    /// **Le geste d'un OUTIL** : une opération du catalogue, journalisée sous
    /// le nom du geste — « Poser une sphère » est un remplissage dans une
    /// forme, mais l'historique doit dire ce que l'utilisateur a fait. Ses
    /// cases se jugent ICI, dans le fil ([`Trace`]).
    Geste {
        libelle: String,
        op: &'static str,
        params: Params,
        trace: Trace,
        compter: bool,
        seed: u64,
    },
    /// **Un geste d'outil et ses IMAGES** — le *Setup Symmetry* d'Axiom.
    /// La commande enveloppée est un `Appliquer`, un `Sculpter` ou un
    /// `Geste` ; ses cases et ses paramètres se transportent ICI, dans le
    /// fil, une fois les cases d'un `Geste` jugées. UNE entrée de journal :
    /// un Ctrl+Z défait le geste et toutes ses images.
    Symetrique {
        commande: Box<Commande>,
        symetrie: Symetrie,
    },
    /// **Couper** — `//cut` : copier la sélection dans le presse-papiers,
    /// puis la vider, en UNE entrée de journal. Un Ctrl+Z rend les blocs ;
    /// le presse-papiers garde l'extrait.
    Couper {
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
    },
    /// **Tourne ou retourne la sélection SUR PLACE** (Ctrl+R, Ctrl+M) :
    /// l'opération « pivoter », journalisée sous le nom du GESTE —
    /// « Retourner · miroir est-ouest » se lit mieux dans l'historique que
    /// « Tourner sur place ».
    Pivoter {
        transfo: Transfo,
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
    },
    /// **Duplique la sélection** à `decalage` d'elle (Ctrl+J) :
    /// l'opération « copier-vers », journalisée « Dupliquer la sélection ».
    Dupliquer {
        decalage: [i32; 3],
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
    },
    /// **Colle le presse-papiers**, son coin de plus petites coordonnées en
    /// `coin`, dans l'orientation donnée. Une entrée de journal.
    Coller {
        coin: BlockPos,
        transfo: Option<Transfo>,
        avec_air: bool,
    },
    /// **Lit les plans du TAMPON et les garde** : il tire parmi eux à chaque
    /// clic, et son aperçu a besoin de leur taille AVANT le clic. La liste
    /// est celle du tampon entier : ce qui n'y est plus est oublié. La
    /// réponse est [`Reponse::Plans`], qui ne touche ni au monde ni au
    /// presse-papiers.
    ChargerPlans {
        chemins: Vec<PathBuf>,
    },
    /// **Le tampon** : pose le presse-papiers (`plan` à `None`) ou un plan
    /// gardé, CONTRE la face visée et centré sur elle
    /// ([`crate::tampon::boite`]), dans l'orientation tirée. La boîte se
    /// calcule ICI, sur la taille de ce qu'on pose vraiment : un plan changé
    /// sur le disque depuis l'aperçu se pose quand même centré. Une entrée
    /// de journal.
    Tamponner {
        plan: Option<PathBuf>,
        pose: BlockPos,
        face: tf_world::selection::Direction,
        transfo: Option<Transfo>,
        avec_air: bool,
    },
    /// **La baguette magique** : ce qui est RELIÉ à `depart`, lu sur la copie
    /// de travail. Ni le monde ni le journal ne sont touchés : la réponse est
    /// une sélection ([`Reponse::Selection`]), que la coque combine à la
    /// sienne selon `combinaison` — qui fait l'aller-retour plutôt que
    /// d'attendre dans l'état, parce que deux clics peuvent être en vol.
    Baguette {
        depart: BlockPos,
        reglage: tf_ops::Reglage,
        /// La hauteur du MONDE : la lecture s'y borne, et la diffusion ne se
        /// dit pas « coupée » au plafond du jeu.
        hauteur: Height,
        combinaison: crate::gestes::Combinaison,
    },
    /// **La nomenclature** : ce que `quoi` porte, état par état, puis en
    /// OBJETS à réunir (`tf_ops::nomenclature`). Rien n'est écrit — ni le
    /// monde, ni le journal, ni le presse-papiers. `numero` revient avec la
    /// réponse : deux demandes peuvent être en vol, et la coque ne montre
    /// que la DERNIÈRE.
    Recenser {
        numero: u64,
        quoi: ARecenser,
    },
    /// **Remonte l'historique** jusqu'à se trouver juste APRÈS l'entrée
    /// `apres` — avant la toute première quand `None`. Une suite
    /// d'annulations ou de rétablissements, et UNE réponse.
    ///
    /// Par identifiant, jamais par position : les positions bougent à chaque
    /// élagage, et un clic posé sur une position désignerait un jour une
    /// autre action.
    Remonter {
        apres: Option<u64>,
    },
    /// Range le chantier et termine le fil.
    Arreter,
}

impl Commande {
    /// **Ce qu'on dit qu'elle faisait**, quand elle a cassé : le nom que
    /// l'utilisateur lui connaît, pas sa variante.
    pub fn nom(&self) -> String {
        match self {
            Commande::Appliquer { op, .. } => tf_ops::catalogue::descripteur(op)
                .map(|d| d.label.to_string())
                .unwrap_or_else(|| op.to_string()),
            Commande::Annuler => "annuler".into(),
            Commande::Refaire => "refaire".into(),
            Commande::Ecrire { .. } => "écrire dans la save".into(),
            Commande::Composant(_) => "composant".into(),
            Commande::Element(_) => "élément typé".into(),
            Commande::Exporter { .. } => "exporter".into(),
            Commande::Importer { .. } => "importer".into(),
            Commande::RangerPlan { .. } => "ranger un plan".into(),
            Commande::Copier { .. } => "copier".into(),
            Commande::Sculpter { geste, .. } => format!("sculpter · {}", geste.nom()),
            Commande::Geste { libelle, .. } => libelle.to_lowercase(),
            Commande::Symetrique { commande, .. } => format!("{} en symétrie", commande.nom()),
            Commande::Couper { .. } => "couper".into(),
            Commande::Pivoter { transfo, .. } => libelle_pivot(*transfo).to_lowercase(),
            Commande::Dupliquer { .. } => "dupliquer".into(),
            Commande::Coller { .. } => "coller".into(),
            Commande::ChargerPlans { .. } => "lire les plans du tampon".into(),
            Commande::Tamponner { .. } => "tamponner".into(),
            Commande::Baguette { .. } => "baguette magique".into(),
            Commande::Recenser { .. } => "nomenclature".into(),
            Commande::Remonter { .. } => "remonter l'historique".into(),
            Commande::Arreter => "arrêter".into(),
        }
    }

    /// Écrit-elle dans la copie de travail ? Seules celles-là marquent la
    /// séance « action en cours » : un export interrompu n'a rien laissé à
    /// réparer, et la reprise ne doit pas prétendre le contraire.
    fn ecrit(&self) -> bool {
        match self {
            Commande::Symetrique { commande, .. } => commande.ecrit(),
            c => !matches!(
                c,
                Commande::Exporter { .. }
                    | Commande::Importer { .. }
                    | Commande::RangerPlan { .. }
                    | Commande::Copier { .. }
                    | Commande::ChargerPlans { .. }
                    | Commande::Baguette { .. }
                    | Commande::Recenser { .. }
                    | Commande::Arreter
            ),
        }
    }
}

/// Le nom qu'un trait de sculpture porte dans l'historique.
pub fn libelle_sculpture(g: crate::gestes::Sculpture) -> String {
    format!("Sculpter · {}", g.nom())
}

/// Le nom qu'une rotation sur place porte dans l'historique : un miroir se
/// RETOURNE, une rotation TOURNE.
pub fn libelle_pivot(t: Transfo) -> String {
    if t.est_miroir() {
        format!("Retourner · {}", t.nom())
    } else {
        format!("Tourner sur place · {}", t.nom())
    }
}

/// Le nom d'une duplication dans l'historique.
pub const LIBELLE_DUPLIQUER: &str = "Dupliquer la sélection";

/// Le verbe du tampon dans l'historique : « Tamponner « chêne » ».
pub const VERBE_TAMPON: &str = "Tamponner";

/// Un plan du tampon que le fil garde : son empreinte sur le disque quand on
/// l'a lu — taille et date —, et ce que la lecture a donné.
struct PlanGarde {
    empreinte: Option<(u64, Option<std::time::SystemTime>)>,
    lu: Result<std::sync::Arc<Extrait>, String>,
}

/// Ce qu'on pose : le presse-papiers, ou un plan du tampon.
enum Quelle {
    Presse,
    Plan(PathBuf),
}

/// Où on le pose : son coin de plus petites coordonnées sur une case (Coller),
/// ou CONTRE une face et centré sur elle (le tampon).
#[derive(Clone, Copy)]
enum Placement {
    Coin(BlockPos),
    Contre {
        pose: BlockPos,
        face: tf_world::selection::Direction,
    },
}

/// **Le presse-papiers du fil** : l'extrait, sa provenance, et — s'il vient
/// d'une FORME — les cases qui n'en sont pas.
struct Extrait {
    presse: Presse,
    source: String,
    /// `Some` pour une forme : une entrée par case de `presse` (ordre YZX),
    /// `true` hors de la forme. L'extrait y porte de l'air, et c'est ce que
    /// le résumé, un export ou une rotation doivent voir ; mais coller AVEC
    /// l'air ne doit pas l'écrire — l'air de la boîte n'est pas celui de la
    /// forme, et l'écrire viderait tout autour de ce qu'on a entouré.
    hors_forme: Option<Vec<bool>>,
}

impl Extrait {
    /// Ce que `copier_dans` a pris de `sel` sous `forme`.
    fn de_la_selection(presse: Presse, source: &str, sel: &BBox, forme: &Forme) -> Extrait {
        let hors_forme = (!matches!(forme, Forme::Boite)).then(|| {
            let [sx, sy, sz] = presse.taille;
            let mut v = Vec::with_capacity(presse.blocs.len());
            for y in 0..sy as i32 {
                for z in 0..sz as i32 {
                    for x in 0..sx as i32 {
                        v.push(!forme.contient(sel.min.x + x, sel.min.y + y, sel.min.z + z));
                    }
                }
            }
            v
        });
        Extrait {
            presse,
            source: source.into(),
            hors_forme,
        }
    }
}

/// **Le presse-papiers du chantier, tel que le fil l'a publié** — sans sa
/// grille : la coque n'en a besoin que pour montrer où il ira, et le dire.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PressePapiers {
    /// Sa boîte ; `None` quand il est vide.
    pub taille: Option<[u32; 3]>,
    pub ancre: [i32; 3],
    /// D'où il vient : un fichier, ou la sélection.
    pub source: String,
    /// Le `DataVersion` du fichier, quand il en porte un : plus récent que le
    /// monde, ses blocs peuvent ne pas y exister, et c'est la coque — qui
    /// connaît le monde — qui le dit.
    pub data_version: Option<i32>,
    /// Ce que la lecture n'a pas su porter, une phrase chacun.
    pub remarques: Vec<String>,
    /// Change à chaque publication.
    pub version: u64,
}

/// Ce qu'on fait aux composants. Les identifiants sont ceux du document que
/// le fil PUBLIE (`Moteur::composants`) : l'interface ne les invente pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionComposant {
    /// La sélection devient un composant — et sa première instance, sur
    /// place. Le monde n'est pas touché.
    Creer {
        sel: BBox,
        nom: String,
    },
    /// Une instance de plus, son coin de plus petites coordonnées en `coin`.
    Poser {
        definition: u64,
        coin: BlockPos,
        transfo: Option<Transfo>,
    },
    /// La définition prend ce que CETTE instance porte, et toutes les autres
    /// suivent — dans toutes les dimensions.
    MettreAJour {
        instance: u64,
    },
    /// L'instance garde ses blocs et ne suit plus sa définition.
    Detacher {
        instance: u64,
    },
    Renommer {
        definition: u64,
        nom: String,
    },
}

/// Ce qu'on fait aux murs et aux dalles typés. Les identifiants sont ceux du
/// document que le fil PUBLIE (`Moteur::elements`) : l'interface ne les
/// invente pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionElement {
    /// Trace un mur ou une dalle d'un type — du document, ou neuf : le
    /// premier tracé avec un modèle le crée, les suivants le reprennent.
    Tracer {
        choix: Choix,
        implantation: Implantation,
        /// Les bornes verticales du monde : le rendu ne les dépasse jamais.
        monde: Height,
    },
    /// Le type prend ce nom et ce gabarit, et TOUS ses éléments suivent —
    /// dans toutes les dimensions. Un nom seul ne redessine rien.
    ModifierType {
        id: u64,
        nom: String,
        gabarit: Gabarit,
    },
    /// Un type de plus, sans rien poser — « Dupliquer ».
    CreerType { nom: String, gabarit: Gabarit },
    /// Un type que plus rien n'emploie.
    SupprimerType { id: u64 },
    /// Retire un élément : ses cases rendent ce que les autres y montrent, ou
    /// de l'air.
    Supprimer { id: u64 },
    /// UN élément prend ce type — de sa catégorie — et cette implantation :
    /// la palette « Propriétés » de Revit. Ses ouvertures le suivent.
    Modifier {
        id: u64,
        type_id: u64,
        implantation: Implantation,
    },
}

/// **Le document des murs et dalles typés, tel que le fil l'a lu** — publié
/// comme celui des composants, et pour les mêmes raisons : la coque ne
/// décode rien, et n'a qu'une règle pour « le mur sous le curseur », celle
/// du document.
#[derive(Debug, Clone, Default)]
pub struct Elements {
    pub doc: std::sync::Arc<elements::Document>,
    /// Le document ne se lit pas : ce qu'il faut en dire. Les actions sur les
    /// éléments sont alors refusées par le moteur — rien n'est écrit
    /// par-dessus.
    pub erreur: Option<String>,
    /// Change à chaque publication : la coque ne recopie que ce qui a changé.
    pub version: u64,
}

/// **Le document des composants, tel que le fil l'a lu** — publié après chaque
/// action qui a pu le changer, et au lancement.
///
/// Décodé par le FIL : la coque ne décode rien, elle prend un `Arc` sous un
/// verrou tenu le temps d'un clone. Le document entier plutôt qu'un résumé :
/// un résumé aurait sa propre règle pour « l'instance sous le réticule », et
/// deux règles pour la même chose finissent par diverger.
#[derive(Debug, Clone, Default)]
pub struct Composants {
    pub projet: std::sync::Arc<Projet>,
    /// Le document ne se lit pas : ce qu'il faut en dire. Les actions sur
    /// les composants sont alors refusées par le moteur — rien n'est écrit
    /// par-dessus.
    pub erreur: Option<String>,
    /// Change à chaque publication : la coque ne recopie que ce qui a changé.
    pub version: u64,
}

/// **L'historique, tel que le fil l'a publié** — la fenêtre « History »
/// d'Axiom. Des étiquettes et des identifiants, pas les correctifs : la coque
/// n'a besoin que de les MONTRER, et de désigner celle où remonter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Historique {
    pub entrees: Vec<LigneHistorique>,
    /// Combien d'entrées sont APPLIQUÉES : celles d'après sont défaites, et
    /// attendent qu'on les refasse.
    pub curseur: usize,
    /// Change à chaque publication.
    pub version: u64,
}

/// Une ligne de l'historique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneHistorique {
    pub id: u64,
    pub label: String,
    /// Un point de reprise nommé : un repère, qui ne défait rien.
    pub reprise: bool,
}

impl Historique {
    fn depuis(j: &Journal, version: u64) -> Historique {
        Historique {
            entrees: j
                .entrees()
                .iter()
                .map(|e| LigneHistorique {
                    id: e.id,
                    label: e.label.clone(),
                    reprise: e.est_reprise(),
                })
                .collect(),
            curseur: j.curseur(),
            version,
        }
    }
}

/// Ce qu'il répond. **Une réponse par commande, toujours** : sans ça, le
/// compteur d'en-vol dériverait et l'interface resterait grise pour toujours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reponse {
    /// L'opération a écrit. `bornes` est ce qu'elle a VRAIMENT écrit, d'un
    /// bloc ; `zones` le même, chunk par chunk — c'est d'elles que part le
    /// remaillage incrémental (voir [`zones_de`]).
    Fait {
        op: String,
        resume: String,
        bornes: Option<BBox>,
        zones: Vec<BBox>,
    },
    Defait {
        label: String,
        bornes: Option<BBox>,
        zones: Vec<BBox>,
    },
    Refait {
        label: String,
        bornes: Option<BBox>,
        zones: Vec<BBox>,
    },
    /// Elle s'est exécutée et n'a rien changé. Ce n'est pas un échec, et le
    /// taire ferait croire à un bouton qui ne marche pas.
    Rien(String),
    /// La save a été écrite. `sauvegarde` est le dossier horodaté qu'on a
    /// posé avant — le DIRE compte autant que le faire, parce que c'est là
    /// qu'on va chercher quand on regrette.
    Ecrit {
        regions: usize,
        sauvegarde: String,
    },
    /// Ce qui s'est fait sans toucher au monde : un fichier écrit, un
    /// presse-papiers rempli.
    Note(String),
    /// Une SÉLECTION calculée par le fil — la baguette. Rien n'a été écrit.
    Selection {
        cases: tf_ops::Ensemble,
        texte: String,
        combinaison: crate::gestes::Combinaison,
    },
    /// **Un remplissage qui n'est pas fermé** : rien n'a été écrit, et la
    /// case par où la région sort — hors de la sélection ou de la portée —
    /// voyage AVEC le texte, pour que la vue la montre : c'est elle qu'on
    /// va boucher.
    Fuite {
        texte: String,
        case: BlockPos,
        sortie: tf_world::selection::Direction,
    },
    /// **Les plans du tampon, lus par le fil**, dans l'ordre demandé : la
    /// taille de chacun, ou la phrase qui dit pourquoi il ne se lit pas.
    Plans(Vec<PlanLu>),
    /// **Une nomenclature**, pour la demande `numero` — ou ce qui l'a
    /// empêchée. Rien n'a été écrit. Un relevé raté revient SOUS SON NUMÉRO,
    /// pas en `Echec` : la coque attend cette réponse-là, et un échec
    /// anonyme laisserait la demande pendante — « relevé en cours » à jamais.
    Nomenclature {
        numero: u64,
        releve: Result<Box<Releve>, String>,
    },
    Echec(String),
}

/// Un plan du tampon tel que le fil l'a lu : son chemin, et sa taille — ou
/// ce qui l'empêche.
pub type PlanLu = (PathBuf, Result<[u32; 3], String>);

/// **Ce qu'une nomenclature recense.**
#[derive(Debug, Clone, PartialEq)]
pub enum ARecenser {
    /// La sélection, restreinte à sa forme : lue sur la copie de travail
    /// section par section, sans être matérialisée — une sélection qu'un
    /// `//copy` refuserait pour sa taille se recense quand même.
    Selection { sel: BBox, forme: Forme },
    /// Le presse-papiers, un plan remis en main compris : ses cases, sans
    /// l'air que la BOÎTE d'une forme y porte hors de la forme.
    PressePapiers,
}

/// **Une nomenclature telle que le fil la rend** : de quoi on l'a tirée, ce
/// qu'on y a compté, et ce que ça demande d'objets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Releve {
    /// « la sélection », « le presse-papiers « porte » ».
    pub source: String,
    pub recensement: tf_ops::recensement::Recensement,
    pub nomenclature: tf_ops::nomenclature::Nomenclature,
    /// La version PUBLIÉE du presse-papiers recensé
    /// ([`PressePapiers::version`]) : la coque voit qu'il a changé depuis.
    /// `None` pour une sélection.
    pub presse: Option<u64>,
}

impl Releve {
    /// Le relevé d'un recensement : la conversion en objets se fait ICI, une
    /// seule fois, et la coque comme la capture passent par elle.
    pub fn depuis(
        source: String,
        recensement: tf_ops::recensement::Recensement,
        presse: Option<u64>,
    ) -> Releve {
        let nomenclature = tf_ops::nomenclature::nomenclature(
            recensement.etats.iter().map(|(cle, n)| (cle.as_str(), *n)),
        );
        Releve {
            source,
            recensement,
            nomenclature,
            presse,
        }
    }

    /// Ce que la ligne d'état en dit.
    pub fn texte(&self) -> String {
        let n = &self.nomenclature;
        let mut s = format!(
            "nomenclature de {} : {} objet(s) en {} ligne(s), sur {} case(s)",
            self.source,
            n.total(),
            n.lignes.len(),
            self.recensement.cases()
        );
        if !n.sans_objet.is_empty() {
            let cases: u64 = n.sans_objet.iter().map(|b| b.cases).sum();
            s.push_str(&format!(" · {cases} case(s) sans objet"));
        }
        if self.recensement.chunks_absents > 0 {
            s.push_str(&format!(
                " · {} chunk(s) jamais générés, comptés comme de l'air",
                self.recensement.chunks_absents
            ));
        }
        s
    }
}

impl Reponse {
    /// Les bornes de ce qui a bougé, quand il y en a. Ce que le remaillage
    /// incrémental regarde.
    pub fn bornes(&self) -> Option<BBox> {
        match self {
            Reponse::Fait { bornes, .. }
            | Reponse::Defait { bornes, .. }
            | Reponse::Refait { bornes, .. } => *bornes,
            _ => None,
        }
    }

    /// Ce qui a bougé, chunk par chunk, dans la dimension regardée. C'est ce
    /// qu'on REMAILLE — jamais l'union, qui contient tout ce qui est entre
    /// les deux bouts d'un déplacement.
    pub fn zones(&self) -> &[BBox] {
        match self {
            Reponse::Fait { zones, .. }
            | Reponse::Defait { zones, .. }
            | Reponse::Refait { zones, .. } => zones,
            _ => &[],
        }
    }

    pub fn texte(&self) -> String {
        match self {
            Reponse::Fait { op, resume, .. } => format!("{op} : {resume}"),
            Reponse::Defait { label, .. } => format!("annulé : {label}"),
            Reponse::Refait { label, .. } => format!("refait : {label}"),
            Reponse::Rien(s) => format!("{s} — rien n'a changé"),
            Reponse::Ecrit {
                regions,
                sauvegarde,
            } => format!("écrit : {regions} région(s) · sauvegarde dans {sauvegarde}"),
            Reponse::Note(s) | Reponse::Echec(s) => s.clone(),
            Reponse::Selection { texte, .. } => format!("baguette : {texte}"),
            Reponse::Fuite { texte, .. } => texte.clone(),
            Reponse::Nomenclature { releve, .. } => match releve {
                Ok(r) => r.texte(),
                Err(raison) => raison.clone(),
            },
            Reponse::Plans(plans) => {
                let mauvais: Vec<&str> = plans
                    .iter()
                    .filter_map(|(_, t)| t.as_ref().err().map(String::as_str))
                    .collect();
                if mauvais.is_empty() {
                    format!("tampon : {} plan(s) prêt(s)", plans.len())
                } else {
                    mauvais.join(" · ")
                }
            }
        }
    }

    pub fn echoue(&self) -> bool {
        match self {
            Reponse::Echec(_) | Reponse::Fuite { .. } => true,
            Reponse::Plans(plans) => plans.iter().any(|(_, t)| t.is_err()),
            Reponse::Nomenclature { releve, .. } => releve.is_err(),
            _ => false,
        }
    }
}

/// Le côté INTERFACE du moteur. Il ne contient qu'un tuyau.
pub struct Moteur {
    vers: Sender<Commande>,
    depuis: Receiver<Reponse>,
    /// Commandes envoyées dont la réponse n'est pas revenue. Il n'y a rien à
    /// verrouiller : c'est un simple compte, et c'est ce qui grise le bouton.
    en_vol: usize,
    vivant: bool,
    fil: Option<std::thread::JoinHandle<()>>,
    /// Les règles de rotation des états, partagées avec le fil. Une case et
    /// non un paramètre de lancement : un monde d'une autre installation
    /// apporte ses propres assets, donc ses propres règles, sans relancer le
    /// moteur.
    regles: std::sync::Arc<std::sync::Mutex<crate::regles::Regles>>,
    /// Le document des composants, publié par le fil.
    composants: std::sync::Arc<std::sync::Mutex<Composants>>,
    /// Le document des murs et dalles typés, publié par le fil.
    elements: std::sync::Arc<std::sync::Mutex<Elements>>,
    /// Le presse-papiers, publié par le fil.
    presse: std::sync::Arc<std::sync::Mutex<PressePapiers>>,
    /// L'historique, publié par le fil.
    historique: std::sync::Arc<std::sync::Mutex<Historique>>,
}

impl Moteur {
    /// Lance le fil sur une copie de travail.
    ///
    /// **Un `Arc` et non une possession exclusive**, parce que la coque doit
    /// RELIRE ce que le fil vient d'écrire pour le remailler. Il n'y a rien à
    /// verrouiller : `Staging` prend `&self` partout, et tout ce qui écrit
    /// passe par ce fil-ci. Donner la possession obligerait à faire revenir
    /// les octets par le canal — c'est-à-dire à recopier une région entière à
    /// chaque coup de pinceau.
    pub fn lancer<S, O>(
        staging: std::sync::Arc<Staging<S, O>>,
        dim: Dimension,
        journal: Journal,
        monde: Option<std::path::PathBuf>,
    ) -> Moteur
    where
        S: RegionSource + Send + Sync + 'static,
        O: RegionStore + Send + Sync + 'static,
    {
        Self::demarrer(staging, dim, journal, monde, None)
    }

    /// Lance le fil sur la copie de travail d'une SÉANCE : chaque action est
    /// rangée dans son journal sur disque, et la séance se ferme quand le fil
    /// s'arrête — dans le fil qui la tient, après la dernière écriture.
    pub fn lancer_en_seance<S, O>(
        staging: std::sync::Arc<Staging<S, O>>,
        dim: Dimension,
        journal: Journal,
        monde: Option<std::path::PathBuf>,
        carnet: Box<dyn Carnet>,
    ) -> Moteur
    where
        S: RegionSource + Send + Sync + 'static,
        O: RegionStore + Send + Sync + 'static,
    {
        Self::demarrer(staging, dim, journal, monde, Some(carnet))
    }

    fn demarrer<S, O>(
        staging: std::sync::Arc<Staging<S, O>>,
        dim: Dimension,
        journal: Journal,
        monde: Option<std::path::PathBuf>,
        carnet: Option<Box<dyn Carnet>>,
    ) -> Moteur
    where
        S: RegionSource + Send + Sync + 'static,
        O: RegionStore + Send + Sync + 'static,
    {
        let (vers, commandes) = channel::<Commande>();
        let (reponses, depuis) = channel::<Reponse>();
        let regles = std::sync::Arc::new(std::sync::Mutex::new(crate::regles::Regles::absentes()));
        let regles_du_fil = regles.clone();
        // Le document des composants est publié AVANT que le fil ne démarre :
        // la première image le montre déjà, et rien n'a à l'attendre.
        let (doc_vu, lu) = lire_document(staging.as_ref());
        let composants = std::sync::Arc::new(std::sync::Mutex::new(Composants::depuis(lu, 1)));
        let composants_du_fil = composants.clone();
        let (elements_vus, lus) = lire_elements(staging.as_ref());
        let elements = std::sync::Arc::new(std::sync::Mutex::new(Elements::depuis(lus, 1)));
        let elements_du_fil = elements.clone();
        let presse = std::sync::Arc::new(std::sync::Mutex::new(PressePapiers::default()));
        let presse_du_fil = presse.clone();
        // L'historique aussi, AVANT le fil : une séance reprise montre ses
        // actions dès la première image.
        let historique =
            std::sync::Arc::new(std::sync::Mutex::new(Historique::depuis(&journal, 1)));
        let historique_du_fil = historique.clone();
        let fil = std::thread::Builder::new()
            .name("moteur".into())
            .spawn(move || {
                let mut c = Chantier {
                    staging,
                    dim,
                    journal,
                    interner: Interner::new(),
                    monde,
                    carnet,
                    regles: regles_du_fil,
                    composants: composants_du_fil,
                    doc_vu,
                    elements: elements_du_fil,
                    elements_vus,
                    presse: None,
                    presse_publiee: presse_du_fil,
                    plans_du_tampon: std::collections::HashMap::new(),
                    historique: historique_du_fil,
                    historique_vu: None,
                };
                c.publier_historique();
                while let Ok(cmd) = commandes.recv() {
                    if matches!(cmd, Commande::Arreter) {
                        break;
                    }
                    // **Une panique ne tue pas le fil.** Elle rend un échec
                    // qui la nomme, et la commande suivante part : sans
                    // cette garde, la première panique laissait l'interface
                    // vivante et le moteur mort jusqu'au redémarrage. Ce
                    // qu'elle a pu écrire dans la copie est DIT, pas deviné
                    // (`plantage::dire`) — le journal, lui, n'en a rien
                    // reçu : il n'enregistre qu'après coup.
                    let quoi = cmd.nom();
                    let r = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        c.traiter(cmd)
                    })) {
                        Ok(r) => r,
                        Err(charge) => Reponse::Echec(crate::plantage::dire(
                            &quoi,
                            charge.as_ref(),
                            crate::plantage::derniere().as_ref(),
                        )),
                    };
                    // AVANT la réponse : la coque qui la reçoit doit trouver
                    // l'historique déjà à jour, sinon la liste retarde d'une
                    // action sur le message qui l'annonce.
                    c.publier_historique();
                    if reponses.send(r).is_err() {
                        break;
                    }
                }
                // Après la dernière action, jamais pendant : fermer une séance
                // dont une écriture est en vol la jugerait sur un état faux.
                if let Some(k) = c.carnet.take() {
                    println!("{}", k.fermer());
                }
            })
            .expect("le fil du moteur doit démarrer");
        Moteur {
            vers,
            depuis,
            en_vol: 0,
            vivant: true,
            fil: Some(fil),
            regles,
            composants,
            elements,
            presse,
            historique,
        }
    }

    /// **L'historique**, tel que le fil l'a publié en dernier.
    pub fn historique(&self) -> Historique {
        self.historique
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// **Le presse-papiers**, tel que le fil l'a publié en dernier.
    pub fn presse_papiers(&self) -> PressePapiers {
        self.presse.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// **Le document des composants**, tel que le fil l'a publié en dernier.
    /// Ne bloque pas : le verrou n'est tenu que le temps d'un clone d'`Arc`.
    pub fn composants(&self) -> Composants {
        self.composants
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// **Le document des murs et dalles typés**, tel que le fil l'a publié en
    /// dernier. Ne bloque pas, comme celui des composants.
    pub fn elements(&self) -> Elements {
        self.elements.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// **Donne au fil les règles de rotation des états.** Sans elles, une
    /// opération qui tourne un extrait déplace les cases et laisse chaque
    /// orientation telle quelle — et la réponse le dit.
    ///
    /// Elles peuvent être encore EN COURS de dérivation : le fil ne les attend
    /// que le jour où une opération en demande une.
    pub fn poser_regles(&self, r: crate::regles::Regles) {
        if let Ok(mut g) = self.regles.lock() {
            *g = r;
        }
    }

    /// Envoie une commande. **Ne bloque jamais** : le canal n'a pas de borne.
    pub fn envoyer(&mut self, c: Commande) -> bool {
        if !self.vivant {
            return false;
        }
        match self.vers.send(c) {
            Ok(()) => {
                self.en_vol += 1;
                true
            }
            Err(_) => {
                self.vivant = false;
                false
            }
        }
    }

    /// Ramasse ce qui est revenu. **Ne bloque jamais** — c'est le point de
    /// toute cette machinerie, et un test le mesure.
    pub fn recevoir(&mut self) -> Vec<Reponse> {
        let mut out = Vec::new();
        loop {
            match self.depuis.try_recv() {
                Ok(r) => {
                    self.en_vol = self.en_vol.saturating_sub(1);
                    out.push(r);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // Le fil est mort. Ce qui était en vol ne reviendra jamais :
                    // on le dit, une fois, plutôt que de laisser l'interface
                    // grise pour toujours.
                    if self.en_vol > 0 {
                        out.push(Reponse::Echec(
                            "le moteur s'est arrêté — l'opération en cours est perdue".into(),
                        ));
                        self.en_vol = 0;
                    }
                    self.vivant = false;
                    break;
                }
            }
        }
        out
    }

    /// Y a-t-il du travail en vol ? C'est ce qui grise le bouton.
    pub fn occupe(&self) -> bool {
        self.en_vol > 0
    }

    pub fn vivant(&self) -> bool {
        self.vivant
    }

    /// Arrête le fil et l'attend. Appelé à la fermeture ; le `Drop` le fait
    /// aussi, parce qu'un fil qui survit à sa fenêtre tient la copie de
    /// travail ouverte.
    pub fn arreter(&mut self) {
        if self.vivant {
            let _ = self.vers.send(Commande::Arreter);
            self.vivant = false;
        }
        if let Some(f) = self.fil.take() {
            let _ = f.join();
        }
    }
}

impl Drop for Moteur {
    fn drop(&mut self) {
        self.arreter();
    }
}

/// Le côté FIL : tout ce qui touche au monde.
struct Chantier<S: RegionSource, O: RegionStore> {
    staging: std::sync::Arc<Staging<S, O>>,
    dim: Dimension,
    journal: Journal,
    interner: Interner,
    /// Le dossier de la save, quand il y en a une. `None` = rien à écrire.
    monde: Option<std::path::PathBuf>,
    /// La séance, quand il y en a une. `None` : rien ne survit à la
    /// fermeture — une copie jetable, ou un test.
    carnet: Option<Box<dyn Carnet>>,
    regles: std::sync::Arc<std::sync::Mutex<crate::regles::Regles>>,
    /// Le document des composants publié pour la coque.
    composants: std::sync::Arc<std::sync::Mutex<Composants>>,
    /// Ses octets à la dernière publication : on ne décode que ce qui a
    /// changé. `None` : illisible la dernière fois, à relire.
    doc_vu: Option<Vec<u8>>,
    /// Le document des murs et dalles typés publié pour la coque, et ses
    /// octets à la dernière publication.
    elements: std::sync::Arc<std::sync::Mutex<Elements>>,
    elements_vus: Option<Vec<u8>>,
    /// Le presse-papiers : un fichier importé, ou la sélection copiée — ses
    /// états dans l'interner de CE fil, et sa provenance.
    presse: Option<Extrait>,
    presse_publiee: std::sync::Arc<std::sync::Mutex<PressePapiers>>,
    /// Les plans du TAMPON, lus dans l'interner de ce fil — ceux de la
    /// dernière liste demandée (`Commande::ChargerPlans`), et aucun autre.
    plans_du_tampon: std::collections::HashMap<PathBuf, PlanGarde>,
    historique: std::sync::Arc<std::sync::Mutex<Historique>>,
    /// `(entrées, curseur, dernier identifiant)` à la dernière publication :
    /// on ne republie que ce qui a bougé.
    historique_vu: Option<(usize, usize, Option<u64>)>,
}

impl Composants {
    fn depuis(lu: Result<Projet, String>, version: u64) -> Composants {
        match lu {
            Ok(p) => Composants {
                projet: std::sync::Arc::new(p),
                erreur: None,
                version,
            },
            Err(e) => Composants {
                projet: std::sync::Arc::default(),
                erreur: Some(e),
                version,
            },
        }
    }

    /// Le nom d'une définition, pour les messages.
    fn nom(&self, definition: u64) -> String {
        self.projet
            .definition(definition)
            .map(|d| d.nom.clone())
            .unwrap_or_else(|| format!("composant n° {definition}"))
    }
}

impl Elements {
    fn depuis(lu: Result<elements::Document, String>, version: u64) -> Elements {
        match lu {
            Ok(d) => Elements {
                doc: std::sync::Arc::new(d),
                erreur: None,
                version,
            },
            Err(e) => Elements {
                doc: std::sync::Arc::default(),
                erreur: Some(e),
                version,
            },
        }
    }

    /// Le nom d'un type, pour les messages.
    fn nom(&self, id: u64) -> String {
        self.doc
            .type_(id)
            .map(|t| t.nom.clone())
            .unwrap_or_else(|| format!("type n° {id}"))
    }
}

/// Le document des murs et dalles typés de la copie de travail : ses octets,
/// et ce qu'ils disent — comme [`lire_document`].
fn lire_elements<S: RegionSource, O: RegionStore>(
    st: &Staging<S, O>,
) -> (Option<Vec<u8>>, Result<elements::Document, String>) {
    match st.lire_fichier(elements::FICHIER) {
        Ok(b) => {
            let lu = elements::Document::decoder(&b)
                .map_err(|e| format!("document des murs et dalles illisible : {e}"));
            (Some(b), lu)
        }
        Err(tf_world::source::SourceError::NotFound) => {
            (Some(Vec::new()), Ok(elements::Document::default()))
        }
        Err(e) => (
            None,
            Err(format!("document des murs et dalles illisible : {e}")),
        ),
    }
}

/// Le document des composants de la copie de travail : ses octets, et ce
/// qu'ils disent. Des octets `None` quand on n'a pas pu les lire du tout.
fn lire_document<S: RegionSource, O: RegionStore>(
    st: &Staging<S, O>,
) -> (Option<Vec<u8>>, Result<Projet, String>) {
    match st.lire_fichier(composant::FICHIER) {
        Ok(b) => {
            let lu = Projet::decoder(&b);
            (Some(b), lu)
        }
        Err(tf_world::source::SourceError::NotFound) => (Some(Vec::new()), Ok(Projet::default())),
        Err(e) => (
            None,
            Err(format!("document des composants illisible : {e}")),
        ),
    }
}

impl<S: RegionSource, O: RegionStore> Chantier<S, O> {
    /// **Publie le document des composants** s'il a changé depuis la dernière
    /// fois — après une action sur eux, une annulation, un rétablissement.
    fn publier(&mut self) {
        let (octets, lu) = lire_document(self.staging.as_ref());
        if octets.is_none() || octets != self.doc_vu {
            self.doc_vu = octets;
            if let Ok(mut g) = self.composants.lock() {
                let version = g.version + 1;
                *g = Composants::depuis(lu, version);
            }
        }
        let (octets, lu) = lire_elements(self.staging.as_ref());
        if octets.is_none() || octets != self.elements_vus {
            self.elements_vus = octets;
            if let Ok(mut g) = self.elements.lock() {
                let version = g.version + 1;
                *g = Elements::depuis(lu, version);
            }
        }
    }

    /// L'étiquette d'une action sur les éléments — son entrée de journal et
    /// ce que la réponse dit.
    fn label_element(&self, a: &ActionElement) -> String {
        let el = self.elements.lock().map(|g| g.clone()).unwrap_or_default();
        let categorie = |c: Categorie| match c {
            Categorie::Mur => "Mur",
            Categorie::Dalle => "Dalle",
            Categorie::Ouverture => "Ouverture",
            Categorie::Toit => "Toit",
        };
        match a {
            ActionElement::Tracer {
                choix,
                implantation,
                ..
            } => {
                let nom = match choix {
                    Choix::Existant(id) => el.nom(*id),
                    Choix::Nouveau { nom, .. } => nom.trim().to_string(),
                };
                format!("{} « {nom} »", categorie(implantation.categorie()))
            }
            ActionElement::ModifierType { id, nom, gabarit } => {
                // Un nom seul ne redessine rien, et l'historique le dit.
                // Un nom vide GARDE le nom : ce n'est pas un renommage.
                let renomme = el.doc.type_(*id).is_some_and(|t| {
                    gabarit.normaliser().as_ref() == Ok(&t.gabarit)
                        && !nom.trim().is_empty()
                        && t.nom != nom.trim()
                });
                if renomme {
                    format!("Renommer le type « {} » en « {} »", el.nom(*id), nom.trim())
                } else {
                    format!("Modifier le type « {} »", el.nom(*id))
                }
            }
            ActionElement::CreerType { nom, .. } => format!("Créer le type « {} »", nom.trim()),
            ActionElement::SupprimerType { id } => {
                format!("Supprimer le type « {} »", el.nom(*id))
            }
            ActionElement::Supprimer { id } => match el.doc.element(*id) {
                Some(e) => format!(
                    "Retirer {} « {} »",
                    designation(e.implantation.categorie()),
                    el.nom(e.type_id)
                ),
                None => format!("Retirer l'élément n° {id}"),
            },
            // Le NUMÉRO : deux murs du même type se distinguent par lui, et
            // c'est lui que la fiche et le navigateur montrent.
            ActionElement::Modifier { id, type_id, .. } => match el.doc.element(*id) {
                Some(e) => format!(
                    "Modifier {} n° {id} « {} »",
                    designation(e.implantation.categorie()),
                    el.nom(*type_id)
                ),
                None => format!("Modifier l'élément n° {id}"),
            },
        }
    }

    /// L'étiquette d'une action sur les composants — son entrée de journal
    /// et ce que la réponse dit.
    fn label_composant(&self, a: &ActionComposant) -> String {
        let doc = self
            .composants
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        match a {
            ActionComposant::Creer { nom, .. } => format!("Créer « {} »", nom.trim()),
            ActionComposant::Poser { definition, .. } => {
                format!("Poser « {} »", doc.nom(*definition))
            }
            ActionComposant::MettreAJour { instance } => match doc.projet.instance(*instance) {
                Some(i) => format!("Mettre à jour « {} »", doc.nom(i.definition)),
                None => format!("Mettre à jour depuis l'instance n° {instance}"),
            },
            ActionComposant::Detacher { instance } => format!("Détacher l'instance n° {instance}"),
            ActionComposant::Renommer { definition, nom } => {
                format!(
                    "Renommer « {} » en « {} »",
                    doc.nom(*definition),
                    nom.trim()
                )
            }
        }
    }

    fn traiter(&mut self, c: Commande) -> Reponse {
        let quoi = self.libelle(&c);
        // Ce qui a pu changer les documents du monde : une action sur les
        // composants ou les éléments, et le journal qu'on rejoue — il porte
        // leurs correctifs aussi.
        let doc = matches!(
            c,
            Commande::Composant(_)
                | Commande::Element(_)
                | Commande::Annuler
                | Commande::Refaire
                | Commande::Remonter { .. }
        );
        let marque = c.ecrit();
        if marque {
            if let Some(k) = &mut self.carnet {
                k.commencer(&quoi);
            }
        }
        let r = self.executer(c);
        if doc {
            self.publier();
        }
        if marque {
            if let Some(k) = &mut self.carnet {
                k.terminer();
            }
        }
        r
    }

    /// Le nom d'une commande dans la séance — celui que l'historique dira.
    fn libelle(&self, c: &Commande) -> String {
        match c {
            Commande::Appliquer { op, .. } => tf_ops::catalogue::descripteur(op)
                .map(|d| d.label.to_string())
                .unwrap_or_else(|| op.to_string()),
            Commande::Annuler => "Annuler".into(),
            Commande::Refaire => "Refaire".into(),
            Commande::Ecrire { .. } => "Écrire dans la save".into(),
            Commande::Composant(a) => self.label_composant(a),
            Commande::Element(a) => self.label_element(a),
            Commande::Exporter { format, .. } => format!("Exporter en {}", format.nom()),
            Commande::Importer { chemin } => format!("Importer « {} »", nom_de(chemin)),
            Commande::RangerPlan { chemin, .. } => format!("Ranger « {} »", nom_de(chemin)),
            Commande::Copier { .. } => "Copier la sélection".into(),
            Commande::Sculpter { geste, .. } => libelle_sculpture(*geste),
            Commande::Geste { libelle, .. } => libelle.clone(),
            Commande::Symetrique { commande, symetrie } => {
                format!(
                    "{} · symétrie ×{}",
                    self.libelle(commande),
                    symetrie.nombre()
                )
            }
            Commande::Couper { .. } => "Couper la sélection".into(),
            Commande::Pivoter { transfo, .. } => libelle_pivot(*transfo),
            Commande::Dupliquer { .. } => LIBELLE_DUPLIQUER.into(),
            Commande::Coller { .. } => self.label_coller(),
            Commande::ChargerPlans { .. } => "Lire les plans du tampon".into(),
            Commande::Tamponner { plan, .. } => match plan {
                Some(c) => format!("{VERBE_TAMPON} « {} »", nom_de(c)),
                None => match &self.presse {
                    Some(x) => format!("{VERBE_TAMPON} « {} »", x.source),
                    None => VERBE_TAMPON.into(),
                },
            },
            Commande::Baguette { .. } => "Baguette magique".into(),
            // N'écrit rien : ce libellé n'entre dans aucun carnet.
            Commande::Recenser { .. } => "Nomenclature".into(),
            Commande::Remonter { .. } => "Remonter l'historique".into(),
            Commande::Arreter => "Arrêter".into(),
        }
    }

    fn label_coller(&self) -> String {
        match &self.presse {
            Some(x) => format!("Coller « {} »", x.source),
            None => "Coller".into(),
        }
    }

    /// **Publie le presse-papiers** pour la coque.
    fn publier_presse(&mut self, data_version: Option<i32>, remarques: Vec<String>) {
        if let Ok(mut g) = self.presse_publiee.lock() {
            let version = g.version + 1;
            *g = match &self.presse {
                Some(Extrait {
                    presse: p, source, ..
                }) => PressePapiers {
                    taille: Some(p.taille),
                    ancre: p.ancre,
                    source: source.clone(),
                    data_version,
                    remarques,
                    version,
                },
                None => PressePapiers {
                    version,
                    ..Default::default()
                },
            };
        }
    }

    /// Range des enregistrements dans la séance. Rend de quoi compléter le
    /// compte rendu — vide si tout va bien : un historique qui ne survivra
    /// pas à la fermeture se DIT.
    fn noter(&mut self, records: &[Record]) -> String {
        let Some(k) = &mut self.carnet else {
            return String::new();
        };
        match k.noter(&mut self.journal, records) {
            Ok(()) => String::new(),
            Err(e) => format!(
                " · historique non enregistré sur le disque ({e}) : il ne survivra pas \
                 à la fermeture"
            ),
        }
    }

    fn executer(&mut self, c: Commande) -> Reponse {
        match c {
            Commande::Appliquer {
                op,
                params,
                sel,
                forme,
                compter,
                seed,
            } => self.appliquer(op, &params, sel, forme, compter, seed),
            Commande::Annuler => self.defaire(Sens::Annuler),
            Commande::Refaire => self.defaire(Sens::Refaire),
            Commande::Ecrire {
                confirme_sans_verrou,
            } => self.ecrire(confirme_sans_verrou),
            Commande::Composant(a) => self.composant(a),
            Commande::Element(a) => self.element(a),
            Commande::Exporter {
                sel,
                forme,
                format,
                chemin,
                meta,
            } => self.exporter(sel, &forme, format, &chemin, &meta),
            Commande::Importer { chemin } => self.importer(&chemin),
            Commande::RangerPlan { chemin, meta } => self.ranger_plan(&chemin, &meta),
            Commande::Copier { sel, forme } => self.copier(sel, &forme),
            Commande::Sculpter {
                geste,
                params,
                sel,
                forme,
                compter,
                seed,
            } => self.appliquer_sous(
                geste.op(),
                &params,
                sel,
                forme,
                compter,
                seed,
                Some(libelle_sculpture(geste)),
            ),
            Commande::Geste {
                libelle,
                op,
                params,
                trace,
                compter,
                seed,
            } => match trace.cases() {
                Ok((sel, forme)) => {
                    self.appliquer_sous(op, &params, sel, forme, compter, seed, Some(libelle))
                }
                Err(e) => Reponse::Echec(format!("{} : {e}", libelle.to_lowercase())),
            },
            Commande::Symetrique { commande, symetrie } => self.symetrique(*commande, &symetrie),
            Commande::Couper {
                sel,
                forme,
                compter,
                seed,
            } => self.couper(sel, forme, compter, seed),
            Commande::Pivoter {
                transfo,
                sel,
                forme,
                compter,
                seed,
            } => {
                let mut p = Params::new();
                p.poser("transformation", Valeur::Transformation(Some(transfo)));
                self.appliquer_sous(
                    "pivoter",
                    &p,
                    sel,
                    forme,
                    compter,
                    seed,
                    Some(libelle_pivot(transfo)),
                )
            }
            Commande::Dupliquer {
                decalage,
                sel,
                forme,
                compter,
                seed,
            } => {
                let mut p = Params::new();
                p.poser("decalage", Valeur::Vecteur(decalage));
                self.appliquer_sous(
                    "copier-vers",
                    &p,
                    sel,
                    forme,
                    compter,
                    seed,
                    Some(LIBELLE_DUPLIQUER.into()),
                )
            }
            Commande::Coller {
                coin,
                transfo,
                avec_air,
            } => self.poser_extrait(Quelle::Presse, Placement::Coin(coin), transfo, avec_air),
            Commande::ChargerPlans { chemins } => self.charger_plans(chemins),
            Commande::Tamponner {
                plan,
                pose,
                face,
                transfo,
                avec_air,
            } => {
                let quelle = plan.map_or(Quelle::Presse, Quelle::Plan);
                self.poser_extrait(quelle, Placement::Contre { pose, face }, transfo, avec_air)
            }
            Commande::Baguette {
                depart,
                reglage,
                hauteur,
                combinaison,
            } => self.baguette(depart, &reglage, hauteur, combinaison),
            Commande::Recenser { numero, quoi } => self.recenser(numero, quoi),
            Commande::Remonter { apres } => self.remonter(apres),
            Commande::Arreter => Reponse::Rien("arrêt".into()),
        }
    }

    /// Voir `Commande::Baguette`.
    fn baguette(
        &mut self,
        depart: BlockPos,
        reglage: &tf_ops::Reglage,
        hauteur: Height,
        combinaison: crate::gestes::Combinaison,
    ) -> Reponse {
        match tf_ops::baguette(
            self.staging.as_ref(),
            &self.dim,
            Folder::Region,
            depart,
            reglage,
            hauteur,
            &mut self.interner,
        ) {
            Ok(d) => {
                let texte = d.texte();
                Reponse::Selection {
                    cases: d.cases,
                    texte,
                    combinaison,
                }
            }
            Err(e) => Reponse::Echec(format!("baguette : {e}")),
        }
    }

    /// Voir `Commande::Recenser`. La sélection se lit sur la copie de travail
    /// (`tf_ops::recensement::recenser`) ; le presse-papiers, ce qu'il porte
    /// déjà, dans l'interner du fil — le seul où ses états ont un nom.
    fn recenser(&mut self, numero: u64, quoi: ARecenser) -> Reponse {
        Reponse::Nomenclature {
            numero,
            releve: self.relever(quoi).map(Box::new),
        }
    }

    fn relever(&mut self, quoi: ARecenser) -> Result<Releve, String> {
        Ok(match quoi {
            ARecenser::Selection { sel, forme } => match tf_ops::recensement::recenser(
                self.staging.as_ref(),
                &self.dim,
                &sel,
                &forme,
                &mut self.interner,
            ) {
                Ok(r) => Releve::depuis("la sélection".into(), r, None),
                Err(e) => return Err(format!("nomenclature : {e}")),
            },
            ARecenser::PressePapiers => {
                let Some(x) = &self.presse else {
                    return Err("nomenclature : le presse-papiers est vide — copier une \
                                sélection (Ctrl+C) ou prendre un plan d'abord"
                        .into());
                };
                // Hors de la forme, la boîte porte de l'air que personne
                // n'a pris : ce ne sont pas des cases de l'extrait.
                let hors = x.hors_forme.as_deref();
                let cases = x
                    .presse
                    .blocs
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| !hors.is_some_and(|h| h.get(i).copied().unwrap_or(false)))
                    .map(|(_, &id)| id);
                let r = tf_ops::recensement::Recensement::des_cases(cases, &self.interner);
                let version = self.presse_publiee.lock().map(|g| g.version).ok();
                Releve::depuis(format!("le presse-papiers « {} »", x.source), r, version)
            }
        })
    }

    /// **Publie l'historique** s'il a bougé depuis la dernière fois.
    fn publier_historique(&mut self) {
        let j = &self.journal;
        let cle = (
            j.entrees().len(),
            j.curseur(),
            j.entrees().last().map(|e| e.id),
        );
        if self.historique_vu == Some(cle) {
            return;
        }
        self.historique_vu = Some(cle);
        if let Ok(mut g) = self.historique.lock() {
            let version = g.version + 1;
            *g = Historique::depuis(&self.journal, version);
        }
    }

    /// Voir `Commande::Remonter`. **Chaque pas est un vrai `defaire`** : le
    /// même rejeu, la même séance, le même retour en arrière sur erreur. Un
    /// chemin de plus qui rejouerait les correctifs à sa façon serait une
    /// jonction de plus à tenir juste — ce dépôt a payé deux fois celle-là.
    ///
    /// Un pas qui échoue ARRÊTE la remontée là où elle est : ce qui est fait
    /// est fait et se dit, et le reste n'est pas tenté par-dessus un monde
    /// qui ne correspond plus.
    fn remonter(&mut self, apres: Option<u64>) -> Reponse {
        let vise = match apres {
            None => 0,
            Some(id) => match self.journal.entrees().iter().position(|e| e.id == id) {
                Some(i) => i + 1,
                None => {
                    return Reponse::Echec(
                        "cette action n'est plus dans l'historique — il a été élagué".into(),
                    )
                }
            },
        };
        let depart = self.journal.curseur();
        if vise == depart {
            return Reponse::Rien("l'historique est déjà là".into());
        }
        let sens = if vise < depart {
            Sens::Annuler
        } else {
            Sens::Refaire
        };
        let mut zones = Vec::new();
        let mut bornes: Option<BBox> = None;
        let mut faits = 0usize;
        let mut arret = String::new();
        for _ in 0..vise.abs_diff(depart) {
            let r = self.defaire(sens);
            if let Reponse::Echec(e) = &r {
                arret = format!(" — arrêté : {e}");
                break;
            }
            zones.extend_from_slice(r.zones());
            if let Some(b) = r.bornes() {
                match &mut bornes {
                    Some(t) => {
                        t.extend(b.min);
                        t.extend(b.max);
                    }
                    None => bornes = Some(b),
                }
            }
            faits += 1;
        }
        if faits == 0 {
            return Reponse::Echec(format!("rien n'a été remonté{arret}"));
        }
        let ou = match self.journal.curseur() {
            0 => "avant la première action".to_string(),
            c => match self.journal.entree(c - 1) {
                Some(e) => format!("jusqu'à « {} »", e.label),
                None => String::new(),
            },
        };
        let label = format!("{faits} action(s), {ou}{arret}");
        match sens {
            Sens::Annuler => Reponse::Defait {
                label,
                bornes,
                zones,
            },
            Sens::Refaire => Reponse::Refait {
                label,
                bornes,
                zones,
            },
        }
    }

    /// Voir `Commande::Exporter`. La sélection est relue MAINTENANT — ce qui
    /// part dans le fichier est ce que la copie de travail porte, retouches
    /// comprises.
    fn exporter(
        &mut self,
        sel: BBox,
        forme: &Forme,
        format: Format,
        chemin: &Path,
        meta: &Meta,
    ) -> Reponse {
        let p = match copier_dans(
            self.staging.as_ref(),
            &self.dim,
            Folder::Region,
            &sel,
            forme,
            &mut self.interner,
        ) {
            Ok(p) => p,
            Err(e) => return Reponse::Echec(format!("exporter : {e}")),
        };
        let ecrit = match tf_formats::ecrire(&p, format, &self.interner, meta) {
            Ok(e) => e,
            Err(e) => return Reponse::Echec(format!("exporter : {e}")),
        };
        let chemin = match ecrire_sans_ecraser(chemin, &ecrit.octets) {
            Ok(c) => c,
            Err(e) => {
                return Reponse::Echec(format!("exporter : {} — {e}", chemin.display()));
            }
        };
        let mut s = format!(
            "exporté : {} · {} · {} Ko",
            chemin.display(),
            resume_presse(&p),
            ecrit.octets.len().div_ceil(1024)
        );
        for r in &ecrit.remarques {
            s.push_str(&format!(" · {r}"));
        }
        Reponse::Note(s)
    }

    /// **Lit un fichier d'échange** dans l'interner de ce fil : un fichier
    /// qu'on importe, ou un plan du tampon. L'erreur nomme le fichier.
    fn lire_echange(&mut self, chemin: &Path) -> Result<tf_formats::Lu, String> {
        let nom = nom_de(chemin);
        // Un fichier plus gros que ce que la lecture accepte décompressé ne
        // se lit pas — on ne le charge pas en mémoire pour le découvrir.
        match std::fs::metadata(chemin) {
            Ok(m) if m.len() > tf_formats::MAX_OCTETS_NBT => {
                return Err(format!("« {nom} » : {} Mo, trop gros", m.len() >> 20));
            }
            Ok(_) => {}
            Err(e) => return Err(format!("« {nom} » : {e}")),
        }
        let octets = std::fs::read(chemin).map_err(|e| format!("« {nom} » : {e}"))?;
        tf_formats::lire(&octets, &mut self.interner).map_err(|e| format!("« {nom} » : {e}"))
    }

    /// Voir `Commande::Importer`.
    fn importer(&mut self, chemin: &Path) -> Reponse {
        let nom = nom_de(chemin);
        let lu = match self.lire_echange(chemin) {
            Ok(lu) => lu,
            Err(e) => return Reponse::Echec(e),
        };
        let mut s = format!(
            "« {nom} » dans le presse-papiers : {} · {}",
            lu.lecture,
            resume_presse(&lu.presse)
        );
        let remarques: Vec<String> = lu.remarques.iter().map(|r| r.to_string()).collect();
        for r in &remarques {
            s.push_str(&format!(" · {r}"));
        }
        self.presse = Some(Extrait {
            presse: lu.presse,
            source: nom,
            hors_forme: None,
        });
        self.publier_presse(lu.data_version, remarques);
        Reponse::Note(s)
    }

    /// Voir `Commande::RangerPlan`. Ce qui part est le presse-papiers tel
    /// qu'il est — tourné, retourné, importé —, pas la sélection : c'est ce
    /// qu'Axiom range, et ce qu'on vient de regarder dans le contour
    /// d'arrivée.
    fn ranger_plan(&mut self, chemin: &Path, meta: &Meta) -> Reponse {
        let Some(x) = &self.presse else {
            return Reponse::Echec(
                "presse-papiers vide : rien à ranger — copier une sélection (Ctrl+C) \
                 ou importer un fichier d'abord"
                    .into(),
            );
        };
        let ecrit = match tf_formats::ecrire(&x.presse, Format::SpongeV3, &self.interner, meta) {
            Ok(e) => e,
            Err(e) => return Reponse::Echec(format!("ranger : {e}")),
        };
        let chemin = match ecrire_sans_ecraser(chemin, &ecrit.octets) {
            Ok(c) => c,
            Err(e) => {
                return Reponse::Echec(format!("ranger : {} — {e}", chemin.display()));
            }
        };
        let mut s = format!(
            "rangé dans la bibliothèque : {} · {} · {} Ko",
            nom_de(&chemin),
            resume_presse(&x.presse),
            ecrit.octets.len().div_ceil(1024)
        );
        for r in &ecrit.remarques {
            s.push_str(&format!(" · {r}"));
        }
        Reponse::Note(s)
    }

    /// Voir `Commande::Copier`.
    fn copier(&mut self, sel: BBox, forme: &Forme) -> Reponse {
        let p = match copier_dans(
            self.staging.as_ref(),
            &self.dim,
            Folder::Region,
            &sel,
            forme,
            &mut self.interner,
        ) {
            Ok(p) => p,
            Err(e) => return Reponse::Echec(format!("copier : {e}")),
        };
        let s = format!("sélection copiée : {}", resume_presse(&p));
        self.presse = Some(Extrait::de_la_selection(p, "la sélection", &sel, forme));
        self.publier_presse(None, Vec::new());
        Reponse::Note(s)
    }

    /// Voir `Commande::Couper`. La copie d'abord — elle n'écrit rien —, puis
    /// le vidage, journalisé sous « Couper ». **Le presse-papiers ne change
    /// que si le vidage a réussi** : une coupe refusée ne doit pas avoir
    /// remplacé ce qu'on avait copié avant.
    fn couper(&mut self, sel: BBox, forme: Forme, compter: bool, seed: u64) -> Reponse {
        let forme_copiee = forme.clone();
        let p = match copier_dans(
            self.staging.as_ref(),
            &self.dim,
            Folder::Region,
            &sel,
            &forme,
            &mut self.interner,
        ) {
            Ok(p) => p,
            Err(e) => return Reponse::Echec(format!("couper : {e}")),
        };
        let extrait = resume_presse(&p);
        let mut params = Params::new();
        params.poser("bloc", Valeur::texte("minecraft:air"));
        let r = self.appliquer_sous(
            "poser",
            &params,
            sel,
            forme,
            compter,
            seed,
            Some("Couper".into()),
        );
        match r {
            Reponse::Fait {
                op,
                resume,
                bornes,
                zones,
            } => {
                self.presse = Some(Extrait::de_la_selection(
                    p,
                    "la sélection coupée",
                    &sel,
                    &forme_copiee,
                ));
                self.publier_presse(None, Vec::new());
                Reponse::Fait {
                    op,
                    resume: format!("{resume} · presse-papiers : {extrait}"),
                    bornes,
                    zones,
                }
            }
            // Rien n'a changé : la sélection n'était que de l'air. Il n'y a
            // donc rien à rendre non plus — mais l'extrait est pris, c'est
            // ce que la copie aurait fait.
            Reponse::Rien(t) => {
                self.presse = Some(Extrait::de_la_selection(
                    p,
                    "la sélection coupée",
                    &sel,
                    &forme_copiee,
                ));
                self.publier_presse(None, Vec::new());
                Reponse::Rien(t)
            }
            autre => autre,
        }
    }

    /// **Un plan du tampon, à jour** : lu s'il ne l'est pas, relu si le
    /// fichier a changé depuis — sa taille ou sa date —, ou si la dernière
    /// lecture a échoué : un fichier qu'un autre programme tenait ouvert se
    /// lit à la seconde tentative, sans avoir changé. Ce qui est rendu se
    /// partage avec le cache : le collage le lit pendant qu'il écrit le
    /// monde et l'interner.
    fn garder_plan(&mut self, chemin: &Path) -> Result<std::sync::Arc<Extrait>, String> {
        let empreinte = std::fs::metadata(chemin)
            .ok()
            .map(|m| (m.len(), m.modified().ok()));
        if let Some(g) = self.plans_du_tampon.get(chemin) {
            // Garder ce qu'on a lu ne sert qu'à ne pas relire : ce test est
            // une économie, la relecture rendrait la même chose.
            if g.lu.is_ok() && g.empreinte == empreinte {
                return g.lu.clone();
            }
        }
        let lu = self.lire_echange(chemin).map(|lu| {
            std::sync::Arc::new(Extrait {
                presse: lu.presse,
                source: nom_de(chemin),
                hors_forme: None,
            })
        });
        self.plans_du_tampon.insert(
            chemin.to_path_buf(),
            PlanGarde {
                empreinte,
                lu: lu.clone(),
            },
        );
        lu
    }

    /// Voir `Commande::ChargerPlans`.
    fn charger_plans(&mut self, chemins: Vec<PathBuf>) -> Reponse {
        // Ce que le tampon ne tient plus ne reste pas en mémoire : une
        // économie, encore — un plan oublié qu'on reprendrait serait relu.
        self.plans_du_tampon.retain(|c, _| chemins.contains(c));
        Reponse::Plans(
            chemins
                .into_iter()
                .map(|c| {
                    let taille = self.garder_plan(&c).map(|x| x.presse.taille);
                    (c, taille)
                })
                .collect(),
        )
    }

    /// **Pose un extrait** — le presse-papiers, ou un plan du tampon — à
    /// son coin (Coller), ou contre une face et centré sur elle (le tampon).
    /// Un seul corps pour les deux : ce que le collage sait faire (une forme
    /// libre, l'air, les orientations, les coffres, ce qu'il faut dire), le
    /// tampon le sait aussi.
    fn poser_extrait(
        &mut self,
        quelle: Quelle,
        ou: Placement,
        transfo: Option<Transfo>,
        avec_air: bool,
    ) -> Reponse {
        let regles = self.regles.lock().map(|r| r.clone()).unwrap_or_default();
        let demandee = std::cell::Cell::new(false);
        let regle = |cle: &str, t: Transfo| {
            demandee.set(true);
            regles.table().and_then(|table| table.transformer(cle, t))
        };
        let plan;
        let x: &Extrait =
            match &quelle {
                Quelle::Presse => match &self.presse {
                    Some(x) => x,
                    None => return Reponse::Echec(
                        "le presse-papiers est vide — importer un fichier ou copier la sélection"
                            .into(),
                    ),
                },
                Quelle::Plan(c) => match self.garder_plan(c) {
                    Ok(x) => {
                        plan = x;
                        &plan
                    }
                    Err(e) => return Reponse::Echec(e),
                },
            };
        let verbe = match ou {
            Placement::Coin(_) => "Coller",
            Placement::Contre { .. } => VERBE_TAMPON,
        };
        let label = format!("{verbe} « {} »", x.source);
        let coin = match ou {
            Placement::Coin(c) => c,
            Placement::Contre { pose, face } => {
                let taille = crate::tampon::taille_orientee(x.presse.taille, transfo);
                match crate::tampon::boite(pose, face, taille) {
                    Some(b) => b.min,
                    None => return Reponse::Echec(format!("{label} : ne tient pas ici")),
                }
            }
        };
        let air = self.interner.intern("minecraft:air");
        // **Une forme collée AVEC l'air n'écrit que l'air de la forme.**
        // Hors d'elle, l'extrait porte de l'air — c'est ce que le résumé et
        // un export doivent voir —, mais l'écrire viderait toute la BOÎTE
        // autour de ce qu'on a entouré. Ces cases deviennent transparentes,
        // et le collage ne saute plus que celles-là : la même ruse que le
        // `//move` d'une forme (`HORS_FORME`), sur un id que le collage
        // connaît par l'interner.
        let mut transparent = None;
        let (base, pas) = match (&x.hors_forme, avec_air) {
            (Some(hors), true) => {
                let t = self.interner.intern(composant::TRANSPARENT);
                transparent = Some(t);
                let mut q = x.presse.clone();
                for (b, &h) in q.blocs.iter_mut().zip(hors) {
                    if h {
                        *b = t;
                    }
                }
                let pas = Pas {
                    d: [0; 3],
                    avec_air: false,
                    air: t,
                    compter: true,
                };
                (std::borrow::Cow::Owned(q), pas)
            }
            _ => (
                std::borrow::Cow::Borrowed(&x.presse),
                Pas {
                    d: [0; 3],
                    avec_air,
                    air,
                    compter: true,
                },
            ),
        };
        let (p, intacts, approches) = match transfo {
            Some(t) => {
                let tr = base.transformer(t, &mut self.interner, &regle);
                // Le transparent n'est pas un bloc : ne pas savoir le tourner
                // n'est pas un manque à annoncer.
                let intacts = tr
                    .intacts
                    .iter()
                    .filter(|&&id| Some(id) != transparent)
                    .count();
                (
                    std::borrow::Cow::Owned(tr.presse),
                    intacts,
                    tr.approches.len(),
                )
            }
            None => (base, 0, 0),
        };
        let rap = match coller(
            self.staging.as_ref(),
            &self.dim,
            Folder::Region,
            &p,
            coin,
            pas,
            &self.interner,
        ) {
            Ok(r) => r,
            Err(e) => return Reponse::Echec(format!("{label} : {e}")),
        };
        let Some(records) = rap.journaliser(
            &mut self.journal,
            &label,
            match ou {
                Placement::Coin(_) => "coller",
                Placement::Contre { .. } => "tampon",
            },
            Vec::new(),
            horodatage(),
        ) else {
            // Rien d'écrit : le terrain n'a jamais été généré — un collage
            // n'ENGENDRE pas de chunk —, ou le monde portait déjà ce qu'on
            // pose, un tampon cliqué deux fois au même endroit. Dire lequel,
            // sinon c'est un bouton mort.
            return Reponse::Rien(if rap.chunks_absents > 0 {
                format!("{label} (aucun terrain généré sous l'extrait)")
            } else {
                format!("{label} : le monde porte déjà ce qu'il pose")
            });
        };
        let mut s = match rap.blocs {
            Some(b) => format!("{b} blocs"),
            None => format!("{} chunk(s)", rap.patches.len()),
        };
        if rap.entites_posees > 0 {
            s.push_str(&format!(" · {} coffre(s) et autres", rap.entites_posees));
        }
        if rap.mobiles_poses > 0 {
            s.push_str(&format!(" · {} entité(s)", rap.mobiles_poses));
        }
        let laissees = rap.mobiles_sans_terrain + rap.mobiles_autre_version;
        if laissees > 0 {
            s.push_str(&format!(
                " · {laissees} entité(s) laissée(s) (pas de terrain à l'arrivée, ou chunk \
                 d'une autre version)"
            ));
        }
        if approches > 0 {
            s.push_str(&format!(" · {approches} entité(s) approchée(s)"));
        }
        s.push_str(&non_generes(
            rap.chunks_absents,
            rap.chunks_crees,
            self.staging.monde_vide(&self.dim).is_some(),
        ));
        if demandee.get() && regles.table().is_none() {
            s.push_str(" · orientations NON réécrites : les règles de rotation du pack manquent");
        } else if intacts > 0 {
            s.push_str(&format!(
                " · {intacts} état(s) que le pack ne sait pas tourner, laissés tels quels"
            ));
        }
        s.push_str(&self.noter(&records));
        Reponse::Fait {
            op: label,
            resume: s,
            bornes: rap.bornes,
            zones: zones_de(rap.patches.iter().map(|p| &p.cible), rap.bornes, &self.dim),
        }
    }

    /// **Une action sur les murs et dalles typés**, par la seule porte qui en
    /// fait UNE entrée de journal (`elements::faire`).
    fn element(&mut self, a: ActionElement) -> Reponse {
        let label = self.label_element(&a);
        // Un document illisible n'est pas réécrit : `faire` le relit, et le
        // refuse avant la moindre écriture.
        let staging = self.staging.as_ref();
        let dim = self.dim.clone();
        let interner = &mut self.interner;
        let fait = elements::faire(
            staging,
            &mut self.journal,
            &label,
            horodatage(),
            |d| match &a {
                ActionElement::Tracer {
                    choix,
                    implantation,
                    monde,
                } => elements::tracer(
                    staging,
                    &dim,
                    d,
                    choix.clone(),
                    implantation.clone(),
                    *monde,
                    interner,
                ),
                ActionElement::ModifierType { id, nom, gabarit } => {
                    elements::modifier_type(staging, &dim, d, *id, nom, gabarit, interner)
                }
                ActionElement::CreerType { nom, gabarit } => elements::creer_type(d, nom, gabarit),
                ActionElement::SupprimerType { id } => elements::supprimer_type(d, *id),
                ActionElement::Supprimer { id } => elements::supprimer(staging, d, *id, interner),
                ActionElement::Modifier {
                    id,
                    type_id,
                    implantation,
                } => elements::modifier(staging, d, *id, *type_id, implantation.clone(), interner),
            },
        );
        let (action, records) = match fait {
            Ok(x) => x,
            Err(e) => return Reponse::Echec(format!("{label} : {e}")),
        };
        let Some(records) = records else {
            return Reponse::Rien(label);
        };
        let mut resume = resume_element(&a, &action);
        let r = &action.rapport;
        resume.push_str(&non_generes(
            r.chunks_absents,
            r.chunks_crees,
            self.staging.monde_vide(&self.dim).is_some(),
        ));
        resume.push_str(&self.noter(&records));
        let r = &action.rapport;
        Reponse::Fait {
            op: label,
            resume,
            bornes: r.bornes,
            zones: zones_de(r.patches.iter().map(|p| &p.cible), r.bornes, &self.dim),
        }
    }

    /// **Une action sur les composants**, par la seule porte qui en fait UNE
    /// entrée de journal (`composant::faire`).
    fn composant(&mut self, a: ActionComposant) -> Reponse {
        let label = self.label_composant(&a);
        // Un document illisible n'est pas réécrit : `faire` le relit, et le
        // refuse avant la moindre écriture.
        // La règle est demandée, pas supposée — comme pour une opération.
        let regles = self.regles.lock().map(|r| r.clone()).unwrap_or_default();
        let demandee = std::cell::Cell::new(false);
        let regle = |cle: &str, t: Transfo| {
            demandee.set(true);
            regles.table().and_then(|table| table.transformer(cle, t))
        };
        let staging = self.staging.as_ref();
        let dim = self.dim.clone();
        let interner = &mut self.interner;
        let fait = composant::faire(
            staging,
            &mut self.journal,
            &label,
            horodatage(),
            |p| match &a {
                ActionComposant::Creer { sel, nom } => {
                    composant::creer(staging, &dim, sel, nom, p, interner)
                }
                ActionComposant::Poser {
                    definition,
                    coin,
                    transfo,
                } => composant::poser(
                    staging,
                    &dim,
                    p,
                    *definition,
                    *coin,
                    *transfo,
                    interner,
                    Some(&regle),
                ),
                ActionComposant::MettreAJour { instance } => {
                    composant::mettre_a_jour(staging, p, *instance, interner, Some(&regle))
                }
                ActionComposant::Detacher { instance } => composant::detacher(p, *instance),
                ActionComposant::Renommer { definition, nom } => {
                    composant::renommer(p, *definition, nom)
                }
            },
        );
        let (action, records) = match fait {
            Ok(x) => x,
            Err(e) => return Reponse::Echec(format!("{label} : {e}")),
        };
        let Some(records) = records else {
            return Reponse::Rien(label);
        };
        let mut resume = resume_composant(&a, &action);
        if demandee.get() && regles.table().is_none() {
            resume.push_str(
                " · orientations NON réécrites : les règles de rotation du pack \
                 manquent — les escaliers, portes et échelles regardent toujours \
                 du même côté",
            );
        } else if action.intacts > 0 {
            resume.push_str(&format!(
                " · {} état(s) que le pack ne sait pas tourner, laissés tels quels",
                action.intacts
            ));
        }
        resume.push_str(&self.noter(&records));
        let r = &action.rapport;
        Reponse::Fait {
            op: label,
            resume,
            bornes: r.bornes,
            zones: zones_de(r.patches.iter().map(|p| &p.cible), r.bornes, &self.dim),
        }
    }

    fn appliquer(
        &mut self,
        op: &'static str,
        params: &Params,
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
    ) -> Reponse {
        self.appliquer_sous(op, params, sel, forme, compter, seed, None)
    }

    /// [`Chantier::appliquer`], sous un LIBELLÉ de journal choisi — celui du
    /// descripteur sinon. « Couper » est un remplissage d'air, mais
    /// l'historique doit dire ce que l'utilisateur a fait.
    #[allow(clippy::too_many_arguments)]
    fn appliquer_sous(
        &mut self,
        op: &'static str,
        params: &Params,
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
        libelle: Option<String>,
    ) -> Reponse {
        self.appliquer_en(op, params, sel, forme, compter, seed, libelle, None)
    }

    /// Voir `Commande::Symetrique`. La commande enveloppée passe par le même
    /// chemin que seule — mais avec ses images.
    fn symetrique(&mut self, c: Commande, s: &Symetrie) -> Reponse {
        match c {
            Commande::Appliquer {
                op,
                params,
                sel,
                forme,
                compter,
                seed,
            } => self.appliquer_en(op, &params, sel, forme, compter, seed, None, Some(s)),
            Commande::Sculpter {
                geste,
                params,
                sel,
                forme,
                compter,
                seed,
            } => self.appliquer_en(
                geste.op(),
                &params,
                sel,
                forme,
                compter,
                seed,
                Some(libelle_sculpture(geste)),
                Some(s),
            ),
            Commande::Geste {
                libelle,
                op,
                params,
                trace,
                compter,
                seed,
            } => match trace.cases() {
                Ok((sel, forme)) => self.appliquer_en(
                    op,
                    &params,
                    sel,
                    forme,
                    compter,
                    seed,
                    Some(libelle),
                    Some(s),
                ),
                Err(e) => Reponse::Echec(format!("{} : {e}", libelle.to_lowercase())),
            },
            // La coque n'enveloppe que des gestes d'outil ; le reste ne se
            // répète pas, il se fait une fois.
            autre => self.executer(autre),
        }
    }

    /// Le chemin commun : une opération, ses images s'il y a une symétrie, et
    /// UNE entrée de journal.
    #[allow(clippy::too_many_arguments)]
    fn appliquer_en(
        &mut self,
        op: &'static str,
        params: &Params,
        sel: BBox,
        forme: Forme,
        compter: bool,
        seed: u64,
        libelle: Option<String>,
        symetrie: Option<&Symetrie>,
    ) -> Reponse {
        let travail = match construire(op, params, &mut self.interner) {
            Ok(t) => t,
            Err(e) => return Reponse::Echec(e.to_string()),
        };
        // **La règle est demandée, pas supposée.** Elle n'attend la
        // dérivation qu'au premier état qu'une opération veut tourner : un
        // `//set` lancé pendant qu'elle tourne encore ne l'attend pas.
        let regles = self.regles.lock().map(|r| r.clone()).unwrap_or_default();
        let demandee = std::cell::Cell::new(false);
        let regle = |cle: &str, t: tf_blocks::Transfo| {
            demandee.set(true);
            regles.table().and_then(|table| table.transformer(cle, t))
        };
        // Ce que le pack sait des NOMS, pour les opérations qui le déclarent.
        // Attendu, lui : un renommage dont le résultat dépendrait de l'heure
        // à laquelle la dérivation finit ne serait pas rejouable.
        let besoin_du_pack = tf_ops::catalogue::besoin_du_pack(op, params);
        let noms: Option<&dyn tf_ops::Noms> = if besoin_du_pack {
            regles.table().map(|t| t as &dyn tf_ops::Noms)
        } else {
            None
        };
        let opts = Options {
            compter,
            seed,
            avec_air: false,
            forme: forme.clone(),
            regle: Some(&regle),
            noms,
        };
        // Un GESTE d'outil n'a pas de sélection dessinée : sa boîte est la
        // portée de l'outil, et c'est ce mot que ses refus doivent dire.
        let geste = libelle.is_some();
        let label = libelle.unwrap_or_else(|| {
            tf_ops::catalogue::descripteur(op)
                .map(|d| d.label.to_string())
                .unwrap_or_else(|| op.to_string())
        });
        let symetrie = symetrie.filter(|s| !s.est_triviale());
        // **Les images d'abord, puis UNE exécution** : les passes se
        // construisent avant la première écriture — une image que le moteur
        // refuserait (une forme qu'on ne transporte pas, des paramètres hors
        // bornes) ne laisse donc rien derrière elle.
        let mut reflets = tf_ops::symetrie::Manques::default();
        let resultat = match symetrie {
            None => executer(
                &travail,
                self.staging.as_ref(),
                &self.dim,
                Folder::Region,
                &sel,
                &mut self.interner,
                &opts,
            ),
            Some(s) => {
                let Some(d) = tf_ops::catalogue::descripteur(op) else {
                    return Reponse::Echec(format!("{label} : opération inconnue"));
                };
                let decoupe = match s.passes(d, params, &sel, &forme, Some(&regle)) {
                    Ok(x) => x,
                    Err(e) => return Reponse::Echec(format!("{label} en symétrie : {e}")),
                };
                let mut travaux = Vec::with_capacity(decoupe.passes.len());
                for p in decoupe.passes {
                    match construire(op, &p.params, &mut self.interner) {
                        Ok(t) => travaux.push((t, p.sel, p.forme)),
                        Err(e) => return Reponse::Echec(format!("{label} en symétrie : {e}")),
                    }
                }
                reflets = decoupe.manques;
                tf_ops::symetrie::executer_passes(
                    &travaux,
                    self.staging.as_ref(),
                    &self.dim,
                    Folder::Region,
                    &mut self.interner,
                    &opts,
                )
            }
        };
        let cr = match resultat {
            Ok(cr) => cr,
            Err(tf_ops::edition::Erreur::Fuite {
                operation,
                case,
                sortie,
            }) => {
                let texte = if geste {
                    format!(
                        "{} : la région n'est pas fermée — elle sort de la portée par {}, \
                         en ({}, {}, {}), marquée en rouge. Rien n'a été écrit : boucher ce \
                         passage, agrandir la portée, ou choisir « rogner »",
                        label.to_lowercase(),
                        sortie.avec_article(),
                        case.x,
                        case.y,
                        case.z
                    )
                } else {
                    tf_ops::edition::Erreur::Fuite {
                        operation,
                        case,
                        sortie,
                    }
                    .to_string()
                };
                return Reponse::Fuite {
                    texte,
                    case,
                    sortie,
                };
            }
            Err(e) => return Reponse::Echec(e.to_string()),
        };
        let label = match symetrie {
            Some(s) => format!("{label} · symétrie ×{}", s.nombre()),
            None => label,
        };
        // **Une opération qui n'écrit rien ne remplit pas le journal.**
        // `journaliser` le refuse déjà ; on le DIT plutôt que de laisser
        // croire à un bouton mort — et POURQUOI, quand c'est que rien de la
        // zone n'existe : « rien n'a changé » seul se lit « c'était déjà
        // ça », sur une sélection tout entière hors de la carte.
        let Some(records) =
            cr.rapport
                .journaliser(&mut self.journal, &label, op, Vec::new(), horodatage())
        else {
            return Reponse::Rien(format!(
                "{label}{}{}",
                non_generes(
                    cr.rapport.chunks_absents,
                    cr.rapport.chunks_crees,
                    self.staging.monde_vide(&self.dim).is_some(),
                ),
                cr.bilan.as_ref().map(dire_le_bilan).unwrap_or_default()
                    + &cr.formes.as_ref().map(dire_les_formes).unwrap_or_default()
            ));
        };
        let note = self.noter(&records);
        let n = cr.rapport.patches.len();
        let mut blocs = match cr.rapport.blocs {
            Some(b) => format!("{b} blocs"),
            None => format!("{n} chunk(s)"),
        };
        let r = &cr.rapport;
        if r.mobiles_poses > 0 {
            blocs.push_str(&format!(" · {} entité(s)", r.mobiles_poses));
        }
        // Une entité laissée derrière se DIT : elle flotte à l'ancienne place,
        // et rien d'autre à l'écran ne l'expliquerait.
        let laissees = r.mobiles_sans_terrain + r.mobiles_autre_version;
        if laissees > 0 {
            blocs.push_str(&format!(
                " · {laissees} entité(s) laissée(s) (pas de terrain à l'arrivée, \
                 ou chunk d'une autre version)"
            ));
        }
        if !cr.approches.is_empty() {
            blocs.push_str(&format!(" · {} entité(s) approchée(s)", cr.approches.len()));
        }
        blocs.push_str(&non_generes(
            r.chunks_absents,
            r.chunks_crees,
            self.staging.monde_vide(&self.dim).is_some(),
        ));
        // **Un build à moitié tourné se DIT.** Sans règles, aucune
        // orientation n'a bougé ; avec, celles que le pack ne sait pas tourner
        // sont restées telles quelles. Les deux se lisent pareil à l'écran.
        if demandee.get() && regles.table().is_none() {
            blocs.push_str(
                " · orientations NON réécrites : les règles de rotation du pack \
                 manquent — les escaliers, portes et échelles regardent toujours \
                 du même côté",
            );
        } else if !cr.intacts.is_empty() {
            blocs.push_str(&format!(
                " · {} état(s) que le pack ne sait pas tourner, laissés tels quels",
                cr.intacts.len()
            ));
        }
        // **Une image à moitié réfléchie se DIT** — un escalier qui regarde du
        // même côté des deux côtés du miroir se lit « bug », et ne désigne
        // rien. Sans règles du tout, la phrase d'au-dessus l'a déjà dit.
        if !reflets.intacts.is_empty() && regles.table().is_some() {
            blocs.push_str(&format!(
                " · {} orientation(s) que le pack ne sait pas refléter, laissée(s) telle(s) \
                 quelle(s) dans les images",
                reflets.intacts.len()
            ));
        }
        if let Some(b) = &cr.bilan {
            blocs.push_str(&dire_le_bilan(b));
        }
        if let Some(b) = &cr.formes {
            blocs.push_str(&dire_les_formes(b));
        }
        // Un remplissage dit la taille de sa RÉGION — même sans comptage :
        // la diffusion l'a mesurée pour rien —, et un bassin jusqu'où l'eau
        // est montée.
        if let Some(r) = cr.rempli {
            blocs.push_str(&format!(" · région de {} case(s)", r.cases));
            if let Some(y) = r.niveau {
                blocs.push_str(&format!(", l'eau jusqu'en y = {y}"));
            }
        }
        blocs.push_str(&note);
        Reponse::Fait {
            op: label,
            resume: blocs,
            bornes: cr.rapport.bornes,
            zones: zones_de(
                cr.rapport.patches.iter().map(|p| &p.cible),
                cr.rapport.bornes,
                &self.dim,
            ),
        }
    }

    /// Écrit la copie de travail dans la save. Voir `Commande::Ecrire`.
    fn ecrire(&mut self, confirme_sans_verrou: bool) -> Reponse {
        let Some(monde) = self.monde.clone() else {
            return Reponse::Echec("aucune save derrière ce monde".into());
        };
        let sink = match tf_world::FsSource::open(&monde) {
            Ok(s) => s,
            Err(e) => return Reponse::Echec(format!("save illisible : {e:?}")),
        };
        let verrou = sink.probe_lock();
        let mut ou = String::new();
        // La sauvegarde est faite PAR `commit`, entre le refus et l'écriture.
        // La faire ici, avant, écrirait une copie même quand le verrou refuse.
        let r = self
            .staging
            .commit(&sink, verrou, confirme_sans_verrou, &mut || {
                let vers = tf_world::sauvegarder(&monde)?;
                ou = vers.display().to_string();
                Ok(())
            });
        match r {
            Ok(rap) => Reponse::Ecrit {
                regions: rap.regions_ecrites,
                sauvegarde: ou,
            },
            Err(e) => Reponse::Echec(match e {
                CommitError::WorldLocked => {
                    "Minecraft tient ce monde — le fermer d'abord. Rien n'a été écrit.".into()
                }
                CommitError::LockUnknown => {
                    "impossible de savoir si Minecraft tient ce monde (le verrou \
                     n'est consultable que sous Windows). Confirmer que le jeu est \
                     fermé, puis recommencer."
                        .into()
                }
                e @ CommitError::SaveModifiee(_) => format!(
                    "{e}. Pour repartir de la save : fermer puis rouvrir ce monde — la \
                     copie de travail sera mise de côté, intacte."
                ),
                autre => format!("écriture refusée : {autre}"),
            }),
        }
    }

    fn defaire(&mut self, sens: Sens) -> Reponse {
        // Le journal rend l'entrée ET son enregistrement ; on ne garde de
        // l'entrée que ce dont on a besoin AVANT de rejouer, parce qu'elle
        // emprunte le journal.
        let avant = self.journal.curseur();
        let pris = match sens {
            Sens::Annuler => self.journal.annuler(),
            Sens::Refaire => self.journal.refaire(),
        };
        let Some((entree, curseur)) = pris else {
            return Reponse::Rien(match sens {
                Sens::Annuler => "rien à annuler".into(),
                Sens::Refaire => "rien à refaire".into(),
            });
        };
        let label = entree.label.clone();
        let bornes = entree.bounds();
        let zones = zones_de(
            entree.a_refaire().filter_map(|c| match c {
                tf_world::journal::Correction::Chunk(p) => Some(&p.cible),
                _ => None,
            }),
            bornes,
            &self.dim,
        );
        // `rejouer` est la jonction : elle prend les correctifs dans le bon
        // SENS et dans le bon ORDRE — à l'envers pour annuler, et c'est le
        // genre de détail qu'un appelant refait mal une fois sur deux.
        match rejouer(self.staging.as_ref(), entree, sens) {
            Ok(n) => {
                let note = self.noter(&[curseur]);
                let label = label + &note;
                match (n, sens) {
                    (0, _) => Reponse::Rien(label),
                    (_, Sens::Annuler) => Reponse::Defait {
                        label,
                        bornes,
                        zones,
                    },
                    (_, Sens::Refaire) => Reponse::Refait {
                        label,
                        bornes,
                        zones,
                    },
                }
            }
            Err(e) => {
                // Rien n'a été écrit — `rejouer` valide tout avant d'écrire —
                // donc le curseur revient où il était. Resté avancé, il
                // désignerait comme défaite une entrée toujours appliquée, qui
                // ne se laisserait plus ni annuler ni refaire.
                self.journal.poser_curseur(avant);
                Reponse::Echec(format!("{label} : {e}"))
            }
        }
    }
}

/// Le nom d'un fichier, pour les messages.
fn nom_de(chemin: &Path) -> String {
    chemin
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| chemin.display().to_string())
}

/// Un extrait en une phrase : sa boîte, ses coffres, ses entités.
fn resume_presse(p: &Presse) -> String {
    let [x, y, z] = p.taille;
    let mut s = format!("{x} × {y} × {z}");
    if !p.entites.is_empty() {
        s.push_str(&format!(" · {} block entit(é/ies)", p.entites.len()));
    }
    if !p.mobiles.is_empty() {
        s.push_str(&format!(" · {} entité(s)", p.mobiles.len()));
    }
    s
}

/// **Écrit un fichier sans JAMAIS en écraser un** : un nom pris devient
/// « nom (2).ext », « nom (3).ext »… Rend le chemin écrit.
///
/// Le nom se RÉSERVE d'abord (`create_new`, atomique : deux exports
/// simultanés ne prennent pas le même), les octets s'écrivent dans un
/// temporaire, puis le temporaire remplace la réservation. Un arrêt en plein
/// milieu laisse au pire un fichier vide sous le nom voulu — jamais un
/// fichier tronqué qui se lirait à moitié.
pub fn ecrire_sans_ecraser(voulu: &Path, octets: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    if let Some(d) = voulu.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    let tige = voulu
        .file_stem()
        .map(|t| t.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = voulu
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for k in 1..10_000u32 {
        let c = if k == 1 {
            voulu.to_path_buf()
        } else {
            voulu.with_file_name(format!("{tige} ({k}){ext}"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&c)
        {
            Ok(reservation) => {
                drop(reservation);
                let tmp = c.with_file_name(format!(".{tige} ({k}){ext}.titiforge-tmp"));
                let ecrit = (|| {
                    let mut f = std::fs::File::create(&tmp)?;
                    f.write_all(octets)?;
                    f.sync_all()?;
                    std::fs::rename(&tmp, &c)
                })();
                if let Err(e) = ecrit {
                    let _ = std::fs::remove_file(&tmp);
                    let _ = std::fs::remove_file(&c);
                    return Err(e);
                }
                return Ok(c);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other(
        "dix mille fichiers de ce nom déjà là",
    ))
}

/// Ce qu'une action sur les murs et dalles typés a fait, en une phrase.
/// « le mur », « la dalle »… : ce que l'historique dit d'un élément — et la
/// fiche de l'élément choisi.
pub fn designation(c: Categorie) -> &'static str {
    match c {
        Categorie::Mur => "le mur",
        Categorie::Dalle => "la dalle",
        Categorie::Ouverture => "l'ouverture",
        Categorie::Toit => "le toit",
    }
}

fn resume_element(a: &ActionElement, act: &elements::Action) -> String {
    let nom = act
        .doc
        .type_(act.type_id)
        .map(|t| t.nom.clone())
        .unwrap_or_default();
    match a {
        ActionElement::Tracer { .. } => {
            let mut s = format!("n° {} · {} bloc(s)", act.element.unwrap_or(0), act.cases);
            if act.type_cree {
                s.push_str(&format!(" · type « {nom} » créé"));
            }
            s
        }
        ActionElement::ModifierType { .. } if act.redessines == 0 => {
            if act.doc.elements_de(act.type_id).next().is_none() {
                "aucun élément de ce type : seul le type change".into()
            } else {
                "aucun bloc ne change".into()
            }
        }
        ActionElement::ModifierType { .. } => {
            let mut s = format!(
                "{} élément(s) redessiné(s) · {} case(s) réécrite(s)",
                act.redessines, act.cases
            );
            // Ce qui change hors de la vue se DIT : rien à l'écran ne le
            // montrerait.
            if act.ailleurs > 0 {
                s.push_str(&format!(
                    " · dont {} dans une autre dimension",
                    act.ailleurs
                ));
            }
            s
        }
        ActionElement::CreerType { .. } => {
            format!("type n° {} « {nom} » · rien n'est posé", act.type_id)
        }
        ActionElement::SupprimerType { .. } => "le monde n'est pas touché".into(),
        ActionElement::Supprimer { .. } => {
            let mut s = format!(
                "{} case(s) rendue(s) aux éléments voisins ou à l'air",
                act.cases
            );
            // Un mur emporte ses portes et fenêtres : ça se DIT, sinon on
            // les chercherait après un Ctrl+Z qui les rend.
            if act.emportes > 0 {
                s.push_str(&format!(
                    " · {} ouverture(s) emportée(s) avec le mur",
                    act.emportes
                ));
            }
            s
        }
        // Retourner une fenêtre, ou une porte que son mur serre, ne change
        // aucun bloc : seul le document — et ça se DIT, sinon on chercherait
        // ce qui a changé.
        ActionElement::Modifier { .. } if act.cases == 0 => {
            "aucun bloc ne change : seul le document".into()
        }
        ActionElement::Modifier { .. } => {
            let mut s = format!("{} case(s) réécrite(s)", act.cases);
            // Les portes et fenêtres d'un mur déplacé le suivent : ça se DIT.
            let suivies = act.redessines.saturating_sub(1);
            if suivies > 0 {
                s.push_str(&format!(" · {suivies} ouverture(s) ont suivi le mur"));
            }
            s
        }
    }
}

/// Ce qu'une action sur les composants a fait, en une phrase.
fn resume_composant(a: &ActionComposant, act: &composant::Action) -> String {
    let def = act.projet.definition(act.definition);
    let mut s = match a {
        ActionComposant::Creer { .. } => {
            let (t, m) = def.map_or(([0; 3], 0), |d| (d.contenu.taille, d.contenu.matiere()));
            format!(
                "composant n° {} · {} × {} × {} · {m} bloc(s)",
                act.definition, t[0], t[1], t[2]
            )
        }
        ActionComposant::Poser { .. } => format!(
            "instance n° {} · {} chunk(s)",
            act.instance.unwrap_or(0),
            act.rapport.patches.len()
        ),
        ActionComposant::MettreAJour { .. } => {
            let mut s = format!("{} instance(s) réestampée(s)", act.reestampees);
            if act.ailleurs > 0 {
                s.push_str(&format!(" dont {} dans une autre dimension", act.ailleurs));
            }
            // Ce qui entre dans le composant se DIT : une instance posée dans
            // un mur en prend le mur, et rien d'autre ne le montrerait.
            s.push_str(&format!(
                " · {} case(s) entrée(s) dans le composant, {} sortie(s)",
                act.gagnees, act.perdues
            ));
            s
        }
        ActionComposant::Detacher { instance } => {
            format!("l'instance n° {instance} garde ses blocs et ne suit plus sa définition")
        }
        ActionComposant::Renommer { .. } => "l'identité ne change pas".into(),
    };
    if act.entites_laissees > 0 {
        s.push_str(&format!(
            " · {} entité(s) laissée(s) hors du composant (cadres, bêtes…)",
            act.entites_laissees
        ));
    }
    s
}

/// **Les zones à remailler**, une par chunk de BLOCS écrit dans la dimension
/// `dim` : la colonne du chunk, bornée par ce que l'opération a écrit.
///
/// Tirées des CORRECTIFS, et pas d'un compte rendu : une entrée de journal
/// les porte aussi, donc annuler et refaire les ont sans rien stocker de
/// plus. Les points d'intérêt et les entités n'en donnent pas — ils ne se
/// dessinent pas —, ni une autre dimension, qu'on ne regarde pas.
///
/// L'union des bornes ne sert qu'à borner chaque colonne : remailler l'union
/// elle-même, c'était remailler tout ce qui est entre les deux bouts d'un
/// `//move` — 196 sections pour un build de 5 × 3 × 5 déplacé de deux cents
/// blocs, et le CARRÉ de la distance pour un déplacement plus long.
pub fn zones_de<'a>(
    cibles: impl IntoIterator<Item = &'a tf_world::journal::Cible>,
    bornes: Option<BBox>,
    dim: &Dimension,
) -> Vec<BBox> {
    use tf_world::coords::BlockPos;
    let chunks: std::collections::BTreeSet<(i32, i32)> = cibles
        .into_iter()
        .filter(|c| c.folder == Folder::Region && c.dim == *dim)
        .map(|c| {
            (
                c.region.x * 32 + (c.chunk % 32) as i32,
                c.region.z * 32 + (c.chunk / 32) as i32,
            )
        })
        .collect();
    // Sans bornes, la colonne entière — toutes les hauteurs qu'une section
    // peut porter.
    let (y0, y1) = bornes.map_or((-2048, 2047), |b| (b.min.y, b.max.y));
    chunks
        .into_iter()
        .filter_map(|(cx, cz)| {
            let (mut x0, mut x1) = (cx * 16, cx * 16 + 15);
            let (mut z0, mut z1) = (cz * 16, cz * 16 + 15);
            if let Some(b) = bornes {
                x0 = x0.max(b.min.x);
                x1 = x1.min(b.max.x);
                z0 = z0.max(b.min.z);
                z1 = z1.min(b.max.z);
            }
            (x0 <= x1 && z0 <= z1)
                .then(|| BBox::new(BlockPos::new(x0, y0, z0), BlockPos::new(x1, y1, z1)))
        })
        .collect()
}

/// **Ce qu'un renommage a fait, en noms** — ce qui a changé de bloc, puis ce
/// qui a été visé sans équivalent. Le second se DIT : un build à moitié passé
/// au sapin se lit « il manque des blocs », et ne désigne rien.
/// Quatre paires « départ → arrivée » d'un bilan, et combien d'autres.
fn lister_paires(v: &std::collections::BTreeSet<(String, String)>) -> String {
    let court = |n: &str| n.strip_prefix("minecraft:").unwrap_or(n).to_string();
    let mut l: Vec<String> = v
        .iter()
        .take(4)
        .map(|(a, b)| format!("{} → {}", court(a), court(b)))
        .collect();
    if v.len() > 4 {
        l.push(format!("et {} autre(s)", v.len() - 4));
    }
    l.join(", ")
}

/// **Ce qu'un peintre qui garde les formes en a fait**, à ajouter à son
/// résumé : les formes qui ont changé de matière, et — surtout — celles que
/// la matière n'a PAS, laissées telles quelles. Rien quand il n'a croisé
/// aucune forme : un coup de pinceau sur des blocs pleins n'a rien raté.
pub fn dire_les_formes(b: &tf_ops::Bilan) -> String {
    let mut s = String::new();
    if !b.renommes.is_empty() {
        s.push_str(&format!(
            " · formes gardées : {}",
            lister_paires(&b.renommes)
        ));
    }
    if !b.sans_equivalent.is_empty() {
        s.push_str(&format!(
            " · CETTE FORME MANQUE à la matière dans le pack, laissée telle quelle : {}",
            lister_paires(&b.sans_equivalent)
        ));
    }
    s
}

pub fn dire_le_bilan(b: &tf_ops::Bilan) -> String {
    let lister = lister_paires;
    let mut s = String::new();
    if !b.renommes.is_empty() {
        s.push_str(&format!(" · {}", lister(&b.renommes)));
    }
    if !b.sans_equivalent.is_empty() {
        s.push_str(&format!(
            " · SANS ÉQUIVALENT dans le pack, laissés tels quels : {}",
            lister(&b.sans_equivalent)
        ));
    }
    if b.renommes.is_empty() && b.sans_equivalent.is_empty() {
        s.push_str(" · aucun bloc visé dans la sélection");
    }
    s
}

/// **Ce qu'une opération a SAUTÉ faute de terrain — ou CRÉÉ dans le vide**, à
/// ajouter à son résumé.
///
/// Une opération n'écrit que dans les chunks que le jeu a générés ; au-delà du
/// bord de la carte, elle s'arrête net. Sans cette phrase, l'arrêt se lisait
/// comme une limite d'affichage. Dans un monde VIDE, elle crée ce qui manque
/// — et ne laisse de côté que ce qui dépasse le plafond de création, ce qui
/// se dit autrement : aller en jeu n'y changerait rien.
pub fn non_generes(absents: u64, crees: u64, monde_vide: bool) -> String {
    let mut t = String::new();
    if crees > 0 {
        t.push_str(&format!(" · {crees} chunk(s) créé(s) dans le vide"));
    }
    if absents > 0 {
        t.push_str(&if monde_vide {
            format!(
                " · {absents} chunk(s) non créés : la zone dépasse le plafond d'un \
                 monde vide ({} chunks) — la découper",
                tf_ops::edition::CREATION_MAX
            )
        } else {
            format!(
                " · {absents} chunk(s) de la zone jamais générés par le jeu : rien \
                 n'y est écrit — y aller en jeu d'abord, ou prégénérer la carte"
            )
        });
    }
    t
}

/// L'heure, en secondes depuis l'époque. Zéro si l'horloge est absurde —
/// une date fausse vaut mieux qu'un plantage dans un journal.
fn horodatage() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ce que le compte rendu d'une mise à jour DIT, et qu'aucun monde de test
    /// à une seule dimension ne ferait dire : les instances d'ailleurs, et les
    /// entités laissées hors du composant.
    #[test]
    fn le_compte_rendu_dit_l_ailleurs_et_les_entites_laissees() {
        let a = ActionComposant::MettreAJour { instance: 2 };
        let mut act = composant::Action {
            reestampees: 3,
            ..Default::default()
        };
        let texte = resume_composant(&a, &act);
        assert!(!texte.contains("autre dimension"), "{texte}");
        assert!(!texte.contains("entité"), "{texte}");
        act.ailleurs = 1;
        act.entites_laissees = 2;
        let texte = resume_composant(&a, &act);
        assert!(texte.contains("dont 1 dans une autre dimension"), "{texte}");
        assert!(texte.contains("2 entité(s) laissée(s)"), "{texte}");
    }
}
