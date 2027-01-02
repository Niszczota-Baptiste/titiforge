//! **Ce que les opérations DISENT d'elles-mêmes.**
//!
//! Une opération n'est pas seulement du code qui écrit des blocs : c'est aussi
//! un nom, des paramètres, des bornes, et une phrase qui dit ce qu'elle fait.
//! Tant que ce savoir-là n'existe qu'en commentaire, chaque hôte le réécrit —
//! la ligne de commande a son `usage()`, la coque aurait ses formulaires, un
//! greffon aurait les siens, et les trois divergeraient. Ce dépôt a payé
//! **quatre fois** le piège des tables qui divergent ; c'en serait la
//! cinquième, et la plus chère, parce qu'elle grandirait à chaque opération
//! ajoutée.
//!
//! D'où ce module : le **catalogue**. Il est de la DONNÉE — c'est la règle
//! « le greffon décrit, le cœur exécute », appliquée au cœur lui-même. Il ne
//! connaît ni écran, ni ligne de commande, ni widget : un paramètre déclare ce
//! qu'il ATTEND (un bloc, un compte, une direction), jamais comment on le
//! saisit.
//!
//! ## Le descripteur est SUR LE CHEMIN, il n'est pas à côté
//!
//! `ExeWorldEdit` a payé la version faible : un normaliseur écrit, testé, et
//! qu'aucun hôte n'appelait — « Naturaliser → Personnalisé » plantait sur
//! `s.includes is not a function`, parce que l'inspecteur envoyait un objet là
//! où l'opération attendait une chaîne. Ici `construire` commence par chercher
//! le descripteur et normaliser : **il n'existe aucune façon de fabriquer un
//! travail sans passer par sa description.** Ce qui exige que la
//! normalisation soit IDEMPOTENTE, et un test l'exige pour chaque opération.
//!
//! ## Ce qu'il ne fait pas
//!
//! Il ne remplace pas `Plan` : il le construit. Les trois étages, les masques,
//! les motifs n'ont pas bougé d'une ligne — le catalogue est la couche qui les
//! rend NOMMABLES depuis l'extérieur.

use crate::masque::Masque;
use crate::motif::Motif;
use crate::plan::Plan;
use tf_blocks::Transfo;
use tf_world::selection::{Direction, DIRECTIONS};

/// Ce qu'un paramètre attend. **Ce qu'il VEUT DIRE, jamais comment on le
/// saisit** : un hôte en fait un champ de texte, une liste ou un sélecteur de
/// blocs, et le cœur n'en sait rien.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saisie {
    /// Un état de bloc : `minecraft:stone`, `minefield:chaise[facing=north]`.
    Bloc,
    /// Un nom de biome.
    Biome,
    /// Un mélange pondéré : `3:minecraft:stone, 1:minecraft:dirt`.
    Melange,
    /// Des blocs DANS L'ORDRE, chacun avec sa largeur :
    /// `1:minecraft:stone, 2:minecraft:andesite`. La même valeur qu'un
    /// mélange — mais réordonner un mélange ne change rien de ce qu'il pose,
    /// et réordonner ceci change tout : le formulaire propose de déplacer
    /// une ligne ici, et pas là, où ce serait mentir sur ce qui compte.
    Bandes,
    /// Un compte, BORNÉ. Les bornes vivent ici et nulle part ailleurs :
    /// l'interface génère son champ depuis elles, et le normaliseur serre
    /// dessus. Deux sources pour la même borne divergeraient.
    Entier { min: i64, max: i64 },
    /// Trois entiers : un décalage en blocs.
    Vecteur,
    /// Trois entiers : une POSITION dans le monde.
    ///
    /// Même valeur qu'un [`Saisie::Vecteur`], pas le même sens — et c'est
    /// ce qu'une symétrie doit savoir : un décalage n'a pas de centre, il ne
    /// suit que la partie linéaire d'un miroir (est devient ouest) ; un
    /// point le suit entier, centre compris. Le départ d'un dégradé réfléchi
    /// comme un décalage tomberait de l'autre côté de l'ORIGINE du monde au
    /// lieu de l'autre côté du plan de symétrie.
    Point,
    /// Une des six directions du repère Minecraft.
    Direction,
    /// Une rotation ou un miroir, ou rien.
    Transformation,
    /// Un mot parmi des mots FIXES : `plan` ou `sphère`.
    ///
    /// **La valeur est le MOT, pas son rang** : une ligne de commande ou un
    /// journal qui dit « sphère » se relit sans table, et réordonner les
    /// choix ne change le sens de rien de ce qui est déjà écrit. Un mot qui
    /// n'est pas dans la liste est REFUSÉ en nommant les choix — jamais
    /// ramené au premier.
    Choix(&'static [&'static str]),
    /// Un TRACÉ horizontal à suivre : une polyligne, un cercle, un arc, une
    /// ellipse (`suivre::Directrice`). Ses points sont des POSITIONS — une
    /// symétrie les réfléchit comme des cases.
    Directrice,
}

impl Saisie {
    /// Toutes les saisies, une par variante.
    ///
    /// **Elle sert à EXIGER qu'un hôte sache les saisir toutes.**
    /// `ExeWorldEdit` a livré trois types de paramètres déclarés sans champ
    /// pour les saisir : `blocklist`, `pattern` et `mask` retombaient sur la
    /// case de texte par défaut, et la chaîne partait telle quelle vers une
    /// opération qui attend un tableau. « Remplacer » et « Mélange » ne
    /// pouvaient pas fonctionner, sans la moindre erreur à l'écran.
    ///
    /// Les bornes des entiers sont ici celles du type : cette table sert à
    /// énumérer des GENRES, pas à décrire un paramètre.
    pub const TOUTES: [Saisie; 11] = [
        Saisie::Bloc,
        Saisie::Biome,
        Saisie::Melange,
        Saisie::Bandes,
        Saisie::Entier {
            min: i64::MIN,
            max: i64::MAX,
        },
        Saisie::Vecteur,
        Saisie::Direction,
        Saisie::Transformation,
        Saisie::Choix(&[]),
        Saisie::Point,
        Saisie::Directrice,
    ];

    /// Un rang par variante. L'exhaustivité est portée par le `match` : une
    /// saisie ajoutée sans être mise dans `TOUTES` ne compile pas, et un test
    /// exige que les rangs couvrent exactement `0..TOUTES.len()`.
    pub const fn rang(self) -> usize {
        match self {
            Saisie::Bloc => 0,
            Saisie::Biome => 1,
            Saisie::Melange => 2,
            Saisie::Entier { .. } => 3,
            Saisie::Vecteur => 4,
            Saisie::Direction => 5,
            Saisie::Transformation => 6,
            Saisie::Choix(_) => 7,
            Saisie::Bandes => 8,
            Saisie::Point => 9,
            Saisie::Directrice => 10,
        }
    }
}

/// La valeur d'un paramètre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Valeur {
    Texte(String),
    Entier(i64),
    Vecteur([i32; 3]),
    Melange(Vec<(u32, String)>),
    Direction(Direction),
    /// `None` = aucune transformation.
    Transformation(Option<Transfo>),
    /// Un tracé à suivre.
    Directrice(crate::suivre::Directrice),
}

impl Valeur {
    pub fn texte(s: &str) -> Valeur {
        Valeur::Texte(s.to_string())
    }

    /// La saisie à laquelle cette valeur répond. Sert au contrôle de type —
    /// une valeur du mauvais genre est REFUSÉE, jamais convertie en silence :
    /// une conversion muette est exactement ce qui a fait planter
    /// « Naturaliser → Personnalisé ».
    pub fn genre(&self) -> &'static str {
        match self {
            Valeur::Texte(_) => "texte",
            Valeur::Entier(_) => "entier",
            Valeur::Vecteur(_) => "vecteur",
            Valeur::Melange(_) => "mélange",
            Valeur::Direction(_) => "direction",
            Valeur::Transformation(_) => "transformation",
            Valeur::Directrice(_) => "tracé",
        }
    }

    fn accepte(&self, s: Saisie) -> bool {
        matches!(
            (self, s),
            (Valeur::Texte(_), Saisie::Bloc)
                | (Valeur::Texte(_), Saisie::Biome)
                | (Valeur::Texte(_), Saisie::Choix(_))
                | (Valeur::Melange(_), Saisie::Melange | Saisie::Bandes)
                | (Valeur::Entier(_), Saisie::Entier { .. })
                | (Valeur::Vecteur(_), Saisie::Vecteur | Saisie::Point)
                | (Valeur::Direction(_), Saisie::Direction)
                | (Valeur::Transformation(_), Saisie::Transformation)
                | (Valeur::Directrice(_), Saisie::Directrice)
        )
    }
}

/// **Une valeur, dite comme un humain l'écrirait.**
///
/// Une seule table : l'aide de la ligne de commande et le champ de la coque y
/// lisent la même chose. Sans elle, l'aide affichait `Texte("minecraft:stone")`
/// et `Direction(PlusX)` — des noms de types Rust dans un texte destiné à
/// quelqu'un qui tape une commande.
impl std::fmt::Display for Valeur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Valeur::Texte(s) if s.is_empty() => write!(f, "—"),
            // Une clé de bloc se montre dans la syntaxe du JEU : c'est celle
            // qu'on tape, et elle se relit (`cle_de_bloc`, `lire_melange`).
            Valeur::Texte(s) => write!(f, "{}", bloc_affiche(s)),
            Valeur::Entier(n) => write!(f, "{n}"),
            Valeur::Vecteur([x, y, z]) => write!(f, "{x},{y},{z}"),
            Valeur::Melange(v) if v.is_empty() => write!(f, "aucun"),
            Valeur::Melange(v) => {
                let parts: Vec<String> = v
                    .iter()
                    .map(|(n, b)| format!("{n}:{}", bloc_affiche(b)))
                    .collect();
                write!(f, "{}", parts.join(","))
            }
            Valeur::Direction(d) => write!(f, "{}", d.nom()),
            Valeur::Transformation(None) => write!(f, "aucune"),
            Valeur::Transformation(Some(t)) => write!(f, "{}", t.nom()),
            Valeur::Directrice(d) => write!(f, "{d}"),
        }
    }
}

/// Un paramètre d'opération.
#[derive(Debug, Clone, Copy)]
pub struct Param {
    /// La clé. Stable : elle finira sérialisée dans un journal rejouable.
    pub nom: &'static str,
    /// Ce que l'écran affiche, en français.
    pub label: &'static str,
    pub saisie: Saisie,
    /// Ce que vaut le paramètre quand l'hôte ne le donne pas. `None` = il est
    /// obligatoire, et son absence est une erreur plutôt qu'une supposition.
    pub defaut: Option<Defaut>,
}

impl Param {
    /// **« Aucune transformation » est-elle une réponse ?** Oui pour
    /// copier-vers ou une pose de composant (rien = tel quel), non pour
    /// tourner sur place, qui n'aurait rien à faire. C'est le défaut qui le
    /// dit : un paramètre qui part de « aucune » l'accepte, un paramètre qui
    /// part d'une transformation précise ne l'accepte pas. Le formulaire ne
    /// propose donc que ce que `construire` prendra — un test croise les deux
    /// pour chaque opération.
    pub fn accepte_sans_transformation(&self) -> bool {
        matches!(self.defaut, Some(Defaut::SansTransformation))
    }
}

/// Le défaut d'un paramètre. Un `const` ne peut pas porter de `String` : on
/// garde la forme statique et `Valeur` naît à la lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Defaut {
    Texte(&'static str),
    Entier(i64),
    Vecteur([i32; 3]),
    Direction(Direction),
    /// Aucune transformation.
    SansTransformation,
    /// Une transformation précise — là où « aucune » n'aurait pas de sens.
    Transformation(Transfo),
    /// Un mélange vide — il n'y a pas de mélange par défaut qui ait un sens.
    MelangeVide,
}

impl Defaut {
    pub fn valeur(self) -> Valeur {
        match self {
            Defaut::Texte(s) => Valeur::texte(s),
            Defaut::Entier(n) => Valeur::Entier(n),
            Defaut::Vecteur(v) => Valeur::Vecteur(v),
            Defaut::Direction(d) => Valeur::Direction(d),
            Defaut::SansTransformation => Valeur::Transformation(None),
            Defaut::Transformation(t) => Valeur::Transformation(Some(t)),
            Defaut::MelangeVide => Valeur::Melange(Vec::new()),
        }
    }
}

/// Ce qu'une opération qui MATÉRIALISE lit en mémoire : la boîte, et ce
/// qu'une case en coûte. Une donnée et non un drapeau : l'annonce de la
/// coque et la garde du moteur lisent le MÊME chiffre — un drapeau laissait
/// la coque annoncer l'appétit de `//hollow` pour toute opération.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Materialise {
    pub boite: BoiteLue,
    /// Octets par case de la boîte lue.
    pub octets: u64,
}

/// La boîte qu'une opération qui matérialise lit, depuis la sélection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoiteLue {
    /// La sélection, rien de plus.
    Selection,
    /// La sélection et une case de plus de chaque côté — celle qui dit si
    /// une région fuit (`remplissage::boite_lue`).
    AvecMarge,
}

impl Materialise {
    /// La boîte lue pour cette sélection.
    pub fn boite(&self, sel: &tf_world::coords::BBox) -> tf_world::coords::BBox {
        match self.boite {
            BoiteLue::Selection => *sel,
            BoiteLue::AvecMarge => crate::remplissage::boite_lue(sel),
        }
    }

    /// La garde du moteur sur cette boîte : le nombre de cases, quand ça
    /// passe.
    pub fn verifier(&self, sel: &tf_world::coords::BBox) -> Result<u64, crate::edition::Erreur> {
        crate::edition::verifier_materialisable(&self.boite(sel), self.octets)
    }
}

/// Ce qu'une opération lit autour d'elle, et ce qu'elle coûte à dire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cout {
    /// Accepte-t-elle une forme (`//sphere`, `//cyl`, `//walls`…) ?
    pub forme: bool,
    /// **Matérialise-t-elle toute la sélection en mémoire ?** `//hollow` et
    /// `//fill` le font — c'est assumé, borné, et ça doit s'ANNONCER avant
    /// de commencer, pas se découvrir quand l'éditeur disparaît.
    pub materialise: Option<Materialise>,
    /// Lit-elle hors de sa section ? Une opération qui lit une colonne ne peut
    /// pas atteindre l'étage palette.
    pub colonne: bool,
    /// **A-t-elle besoin du PACK** — de savoir quels blocs existent et ce
    /// qu'ils déclarent (`Options::noms`) ? Un hôte qui le lit attend les
    /// règles avant de lancer, au lieu de rendre un résultat qui dépendrait
    /// de l'heure à laquelle on a cliqué.
    pub pack: bool,
}

/// Une opération, telle qu'un hôte peut la nommer et la remplir.
#[derive(Debug, Clone, Copy)]
pub struct Descripteur {
    /// L'identifiant stable. Il part dans le journal ; il ne change jamais.
    pub id: &'static str,
    /// Les noms WorldEdit, pour qu'on la trouve en tapant ce qu'on connaît.
    pub we: &'static [&'static str],
    pub label: &'static str,
    pub resume: &'static str,
    pub params: &'static [Param],
    pub cout: Cout,
}

impl Descripteur {
    pub fn param(&self, nom: &str) -> Option<&'static Param> {
        self.params.iter().find(|p| p.nom == nom)
    }

    /// Les paramètres au complet, aux valeurs par défaut.
    pub fn defauts(&self) -> Params {
        let mut p = Params::new();
        for d in self.params {
            if let Some(v) = d.defaut {
                p.poser(d.nom, v.valeur());
            }
        }
        p
    }
}

const PAS_DE_FORME: Cout = Cout {
    forme: false,
    materialise: None,
    colonne: false,
    pack: false,
};
const AVEC_FORME: Cout = Cout {
    forme: true,
    materialise: None,
    colonne: false,
    pack: false,
};
const AVEC_FORME_ET_PACK: Cout = Cout {
    pack: true,
    ..AVEC_FORME
};

/// Les mots des choix du dégradé. Les deux premiers viennent des `nom` de
/// `degrade.rs` — une seule table, que `construire` relit par `depuis_nom`.
pub const FORMES_DE_DEGRADE: [&str; 2] = [
    crate::degrade::FormeDegrade::TOUTES[0].nom(),
    crate::degrade::FormeDegrade::TOUTES[1].nom(),
];
pub const PASSAGES: [&str; 3] = [
    crate::degrade::Passage::TOUS[0].nom(),
    crate::degrade::Passage::TOUS[1].nom(),
    crate::degrade::Passage::TOUS[2].nom(),
];
/// Les mots des profils de relief, des sens et des formes de pente, tirés
/// des `nom` de `terrassement.rs` — la même règle que les formes de dégradé.
pub const PROFILS: [&str; 3] = [
    crate::terrassement::Profil::TOUS[0].nom(),
    crate::terrassement::Profil::TOUS[1].nom(),
    crate::terrassement::Profil::TOUS[2].nom(),
];
pub const SENS_DU_RELIEF: [&str; 3] = [
    crate::terrassement::Sens::TOUS[0].nom(),
    crate::terrassement::Sens::TOUS[1].nom(),
    crate::terrassement::Sens::TOUS[2].nom(),
];
pub const FORMES_DE_PENTE: [&str; 2] = [
    crate::terrassement::FormePente::TOUTES[0].nom(),
    crate::terrassement::FormePente::TOUTES[1].nom(),
];
/// Le coût des outils de relief : une forme (le pinceau) qui ne dit que
/// QUELLES colonnes bougent, une lecture par colonne — comme `//smooth`.
const RELIEF: Cout = Cout {
    forme: true,
    materialise: None,
    colonne: true,
    pack: false,
};
/// Les étendues, les bords et les ressemblances du remplissage, tirés des
/// `nom` de `remplissage.rs` — qui reprend ceux de la baguette pour « ce qui
/// continue » —, et que `construire` relit.
pub const ETENDUES: [&str; 4] = [
    crate::remplissage::Etendue::TOUTES[0].nom(),
    crate::remplissage::Etendue::TOUTES[1].nom(),
    crate::remplissage::Etendue::TOUTES[2].nom(),
    crate::remplissage::Etendue::TOUTES[3].nom(),
];
pub const BORDS: [&str; 2] = [
    crate::remplissage::Bord::TOUS[0].nom(),
    crate::remplissage::Bord::TOUS[1].nom(),
];
pub const CRITERES_DE_REMPLISSAGE: [&str; 2] = [
    crate::remplissage::Ressemblance::TOUTES[0].nom(),
    crate::remplissage::Ressemblance::TOUTES[1].nom(),
];
/// Les sens d'une rotation vus du dessus, tirés des `nom` d'`axe.rs` — la
/// même table, que `construire` relit par `depuis_nom`.
pub const SENS_DE_ROTATION: [&str; 2] = [
    crate::axe::SensDeRotation::TOUS[0].nom(),
    crate::axe::SensDeRotation::TOUS[1].nom(),
];
/// Ce qui est au-delà du départ et de l'arrivée : le premier et le dernier
/// bloc, ou RIEN (le *clamp to edge* d'Axiom).
pub const BOUTS: [&str; 2] = ["prolonger", "rien"];
/// Ce que le dégradé peint : ce qui est BÂTI (l'air reste de l'air, comme le
/// pinceau d'Axiom), ou tout — l'air compris.
pub const CIBLES: [&str; 2] = ["bâti", "tout"];
/// Les mots des genres de bruit, tirés des `nom` de `bruit.rs` — la même
/// règle que les formes de dégradé.
pub const GENRES_DE_BRUIT: [&str; 5] = [
    crate::bruit::GenreBruit::TOUS[0].nom(),
    crate::bruit::GenreBruit::TOUS[1].nom(),
    crate::bruit::GenreBruit::TOUS[2].nom(),
    crate::bruit::GenreBruit::TOUS[3].nom(),
    crate::bruit::GenreBruit::TOUS[4].nom(),
];

/// **Le catalogue.** Une opération qui n'y est pas est inatteignable ; une
/// opération qui y est doit se construire, et un test l'exige pour chacune.
pub const OPS: &[Descripteur] = &[
    Descripteur {
        id: "poser",
        we: &["//set"],
        label: "Remplir",
        resume: "Pose le même bloc partout dans la sélection.",
        params: &[Param {
            nom: "bloc",
            label: "Bloc",
            saisie: Saisie::Bloc,
            defaut: Some(Defaut::Texte("minecraft:stone")),
        }],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "remplacer",
        we: &["//replace"],
        label: "Remplacer",
        resume: "Ne touche que les cases qui portent déjà l'état visé.",
        params: &[
            Param {
                nom: "de",
                label: "Remplacer",
                saisie: Saisie::Bloc,
                defaut: None,
            },
            Param {
                nom: "vers",
                label: "Par",
                saisie: Saisie::Bloc,
                defaut: None,
            },
        ],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "remplacer-etat",
        we: &["//replace"],
        label: "Remplacer en gardant l'état",
        resume: "Change le BLOC sans toucher à son état : un escalier de chêne tourné \
                 au nord devient un escalier de sapin tourné au nord. Des propriétés \
                 tapées au départ FILTRENT ([half=top]) ; à l'arrivée, elles \
                 S'IMPOSENT. Un panneau garde son texte, un coffre son contenu.",
        params: &[
            Param {
                nom: "de",
                label: "Remplacer",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:oak_stairs")),
            },
            Param {
                nom: "vers",
                label: "Par",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:spruce_stairs")),
            },
        ],
        cout: AVEC_FORME_ET_PACK,
    },
    Descripteur {
        id: "essence",
        we: &["//replace ^"],
        label: "Changer d'essence",
        resume: "Un exemple suffit : planches de chêne → planches de sapin, et tout ce \
                 dont le nom porte « oak » suit — escaliers, dalles, portes, \
                 barrières, bûches —, chacun dans son état. Ce que le pack ne \
                 connaît pas dans la nouvelle essence reste tel quel, et se dit.",
        params: &[
            Param {
                nom: "de",
                label: "Par exemple",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:oak_planks")),
            },
            Param {
                nom: "vers",
                label: "Devient",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:spruce_planks")),
            },
        ],
        cout: AVEC_FORME_ET_PACK,
    },
    Descripteur {
        id: "peindre",
        we: &["//brush paint", "//replace !air"],
        label: "Peindre",
        resume: "Change la MATIÈRE de ce qui est bâti : l'air reste de l'air. Le \
                 pinceau d'Axiom. « Garder les formes » : une dalle, un escalier, un \
                 quart de bloc repeints restent une dalle, un escalier, un quart de bloc.",
        params: &[
            Param {
                nom: "bloc",
                label: "Bloc",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:stone")),
            },
            GARDER_LES_FORMES,
        ],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "ajouter",
        we: &["//replace air"],
        label: "Ajouter",
        resume: "Remplit l'AIR seulement : ce qui est bâti reste tel quel. Le \
                 contraire exact de « Peindre », et ce que fait le pinceau de \
                 sculpture quand il fait AVANCER une surface.",
        params: &[Param {
            nom: "bloc",
            label: "Bloc",
            saisie: Saisie::Bloc,
            defaut: Some(Defaut::Texte("minecraft:stone")),
        }],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "melanger",
        we: &["//set", "//pattern"],
        label: "Mélange",
        resume: "Un tirage pondéré, haché sur la POSITION : rejouable, et \
                 indépendant de l'ordre de parcours.",
        params: &[
            Param {
                nom: "melange",
                label: "Mélange",
                saisie: Saisie::Melange,
                defaut: Some(Defaut::MelangeVide),
            },
            GARDER_LES_FORMES,
        ],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "degrade",
        // WorldEdit n'en a pas : le nom qu'on TAPERAIT, comme `//extrude` —
        // le *Gradient Painter* d'Axiom s'y retrouve.
        we: &["//gradient"],
        label: "Dégradé",
        resume: "Des blocs DANS L'ORDRE, du départ à l'arrivée — le Gradient Painter \
                 d'Axiom. Le poids d'un bloc est la LARGEUR de sa bande ; le passage se \
                 tire case par case, haché sur la position : rejouable.",
        params: &[
            Param {
                nom: "blocs",
                label: "Blocs, du départ à l'arrivée",
                saisie: Saisie::Bandes,
                defaut: Some(Defaut::MelangeVide),
            },
            Param {
                nom: "depuis",
                label: "Départ (x, y, z)",
                saisie: Saisie::Point,
                defaut: Some(Defaut::Vecteur([0, 0, 0])),
            },
            Param {
                nom: "vers",
                label: "Arrivée (x, y, z)",
                saisie: Saisie::Point,
                defaut: Some(Defaut::Vecteur([0, 16, 0])),
            },
            Param {
                nom: "forme",
                label: "Forme",
                saisie: Saisie::Choix(&FORMES_DE_DEGRADE),
                defaut: Some(Defaut::Texte(FORMES_DE_DEGRADE[0])),
            },
            Param {
                nom: "passage",
                label: "Passage",
                saisie: Saisie::Choix(&PASSAGES),
                defaut: Some(Defaut::Texte(PASSAGES[1])),
            },
            Param {
                nom: "bouts",
                label: "Au-delà des bouts",
                saisie: Saisie::Choix(&BOUTS),
                defaut: Some(Defaut::Texte(BOUTS[0])),
            },
            Param {
                nom: "cible",
                label: "Peint",
                saisie: Saisie::Choix(&CIBLES),
                defaut: Some(Defaut::Texte(CIBLES[0])),
            },
            GARDER_LES_FORMES,
        ],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "bruit",
        // WorldEdit n'en a pas : le nom qu'on TAPERAIT — le *Noise Painter*
        // d'Axiom s'y retrouve.
        we: &["//noise"],
        label: "Bruit",
        resume: "Des blocs tirés par un champ de BRUIT — le Noise Painter d'Axiom : \
                 perlin, veines, cellules, fissures ou blanc. Le champ est ÉGALISÉ : la \
                 largeur d'un bloc est sa PART des cases. Haché sur la position : rejouable.",
        params: &[
            Param {
                nom: "blocs",
                label: "Blocs, du creux à la crête",
                saisie: Saisie::Bandes,
                defaut: Some(Defaut::MelangeVide),
            },
            Param {
                nom: "genre",
                label: "Bruit",
                saisie: Saisie::Choix(&GENRES_DE_BRUIT),
                defaut: Some(Defaut::Texte(GENRES_DE_BRUIT[0])),
            },
            Param {
                nom: "echelle",
                label: "Échelle (blocs)",
                saisie: Saisie::Entier {
                    min: 1,
                    max: crate::bruit::ECHELLE_MAX as i64,
                },
                defaut: Some(Defaut::Entier(16)),
            },
            Param {
                nom: "etirement",
                label: "Hauteur (% de la largeur, 0 : à plat)",
                saisie: Saisie::Entier {
                    min: 0,
                    max: crate::bruit::ETIREMENT_MAX as i64,
                },
                defaut: Some(Defaut::Entier(100)),
            },
            Param {
                nom: "octaves",
                label: "Octaves",
                saisie: Saisie::Entier {
                    min: 1,
                    max: crate::bruit::OCTAVES_MAX as i64,
                },
                defaut: Some(Defaut::Entier(1)),
            },
            Param {
                nom: "lacunarite",
                label: "Finesse d'une octave à l'autre (%)",
                saisie: Saisie::Entier {
                    min: crate::bruit::LACUNARITE_MIN as i64,
                    max: crate::bruit::LACUNARITE_MAX as i64,
                },
                defaut: Some(Defaut::Entier(200)),
            },
            Param {
                nom: "gain",
                label: "Force d'une octave à l'autre (%)",
                saisie: Saisie::Entier {
                    min: 0,
                    max: crate::bruit::GAIN_MAX as i64,
                },
                defaut: Some(Defaut::Entier(50)),
            },
            Param {
                nom: "desordre",
                label: "Désordre des germes (%)",
                saisie: Saisie::Entier {
                    min: 0,
                    max: crate::bruit::DESORDRE_MAX as i64,
                },
                defaut: Some(Defaut::Entier(100)),
            },
            Param {
                nom: "variante",
                label: "Motif n°",
                saisie: Saisie::Entier {
                    min: 0,
                    max: crate::bruit::VARIANTE_MAX as i64,
                },
                defaut: Some(Defaut::Entier(0)),
            },
            Param {
                nom: "passage",
                label: "Passage",
                saisie: Saisie::Choix(&PASSAGES),
                defaut: Some(Defaut::Texte(PASSAGES[0])),
            },
            Param {
                nom: "cible",
                label: "Peint",
                saisie: Saisie::Choix(&CIBLES),
                defaut: Some(Defaut::Texte(CIBLES[0])),
            },
            GARDER_LES_FORMES,
        ],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "copier-vers",
        we: &["//copy", "//paste"],
        label: "Copier vers",
        resume: "Copie la sélection, la transforme, la repose décalée. Les \
                 états de blocs sont réécrits ; les coffres suivent. Une forme \
                 ne copie que ce qu'elle contient.",
        params: &[
            Param {
                nom: "decalage",
                label: "Décalage",
                saisie: Saisie::Vecteur,
                defaut: Some(Defaut::Vecteur([0, 0, 0])),
            },
            Param {
                nom: "transformation",
                label: "Transformation",
                saisie: Saisie::Transformation,
                defaut: Some(Defaut::SansTransformation),
            },
        ],
        // Dupliquer un lasso ou une baguette ne copie qu'eux.
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "deplacer",
        we: &["//move"],
        label: "Déplacer",
        resume: "Déplace le contenu ; la source est remplie. Une seule entrée \
                 de journal, donc un seul Ctrl+Z. Une forme ne déplace que \
                 ce qu'elle contient.",
        params: &[
            Param {
                nom: "decalage",
                label: "Décalage",
                saisie: Saisie::Vecteur,
                defaut: Some(Defaut::Vecteur([0, 0, 0])),
            },
            Param {
                nom: "remplir",
                label: "Laisser derrière",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:air")),
            },
        ],
        // Une forme est un VRAI choix ici : déplacer une sphère, un lasso ou
        // une baguette ne déplace qu'eux (`deplacer_dans`).
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "pivoter",
        we: &["//rotate", "//flip"],
        label: "Tourner sur place",
        resume: "Tourne ou retourne le contenu là où il est, autour du centre \
                 de la sélection. Les états de blocs sont réécrits ; coffres \
                 et entités suivent. Une seule entrée de journal.",
        params: &[Param {
            nom: "transformation",
            label: "Transformation",
            saisie: Saisie::Transformation,
            defaut: Some(Defaut::Transformation(Transfo::Rot90)),
        }],
        // Tourner un lasso ne tourne que lui (`pivot::pivoter`).
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "empiler",
        we: &["//stack"],
        label: "Empiler",
        resume: "Répète la sélection, d'un pas égal à sa propre taille.",
        params: &[
            Param {
                nom: "fois",
                label: "Répétitions",
                saisie: Saisie::Entier { min: 1, max: 4096 },
                defaut: Some(Defaut::Entier(1)),
            },
            Param {
                nom: "direction",
                label: "Direction",
                saisie: Saisie::Direction,
                defaut: Some(Defaut::Direction(Direction::PlusX)),
            },
        ],
        cout: PAS_DE_FORME,
    },
    Descripteur {
        id: "reseau",
        // Pas une commande de WorldEdit : le nom qu'on tape en venant de la
        // CAO (le réseau polaire) ou d'Axiom (*Modify*).
        we: &["//array"],
        label: "Copies en réseau",
        resume: "Répète le contenu de la sélection autour d'un AXE vertical : N \
                 exemplaires, l'original compris, à égale distance. Un tour complet les \
                 espace de 360/N ; moins d'un tour pose le dernier au bout de l'angle. \
                 Chaque case prend le bloc le plus proche de son image, les états \
                 tournent du quart de tour le plus proche ; les coffres suivent, pas les \
                 entités. Une seule entrée de journal.",
        params: &[
            Param {
                nom: "axe",
                label: "Axe (x, y, z) — seule sa colonne compte",
                saisie: Saisie::Point,
                defaut: Some(Defaut::Vecteur([0, 0, 0])),
            },
            Param {
                nom: "nombre",
                label: "Exemplaires, l'original compris",
                saisie: Saisie::Entier { min: 2, max: 360 },
                defaut: Some(Defaut::Entier(4)),
            },
            Param {
                nom: "angle",
                label: "Angle couvert (°)",
                saisie: Saisie::Entier { min: 1, max: 360 },
                defaut: Some(Defaut::Entier(360)),
            },
            Param {
                nom: "sens",
                label: "Sens, vu du dessus",
                saisie: Saisie::Choix(&SENS_DE_ROTATION),
                defaut: Some(Defaut::Texte(SENS_DE_ROTATION[0])),
            },
        ],
        // Une forme libre ne copie que ce qu'elle contient.
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "revolution",
        we: &["//revolve", "//lathe"],
        label: "Révolution",
        resume: "Fait tourner le PROFIL qu'est la sélection — une tranche dessinée de \
                 côté — autour d'un AXE vertical : chaque colonne prend le bloc du profil \
                 à SA distance de l'axe, à la même hauteur. Un vase, un dôme, une tour \
                 ronde en un geste. Moins d'un tour part du côté du profil ; les états \
                 tournent avec la colonne, les coffres du profil se répètent.",
        params: &[
            Param {
                nom: "axe",
                label: "Axe (x, y, z) — seule sa colonne compte",
                saisie: Saisie::Point,
                defaut: Some(Defaut::Vecteur([0, 0, 0])),
            },
            Param {
                nom: "angle",
                label: "Angle balayé (°)",
                saisie: Saisie::Entier { min: 1, max: 360 },
                defaut: Some(Defaut::Entier(360)),
            },
            Param {
                nom: "sens",
                label: "Sens, vu du dessus",
                saisie: Saisie::Choix(&SENS_DE_ROTATION),
                defaut: Some(Defaut::Texte(SENS_DE_ROTATION[0])),
            },
        ],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "torsion",
        we: &["//twist"],
        label: "Torsion",
        resume: "Tord la sélection autour de son axe vertical : la couche du BAS reste, \
                 celle du HAUT tourne de l'angle, chacune entre les deux d'autant plus \
                 qu'elle est haute. Chaque case prend le bloc le plus proche de son image, \
                 les états tournent du quart de tour le plus proche ; les coffres suivent \
                 sans se dédoubler. Une seule entrée de journal.",
        params: &[
            Param {
                nom: "angle",
                label: "Angle du haut (°)",
                saisie: Saisie::Entier {
                    min: 1,
                    max: crate::axe::TORSION_MAX,
                },
                defaut: Some(Defaut::Entier(90)),
            },
            Param {
                nom: "sens",
                label: "Sens, vu du dessus",
                saisie: Saisie::Choix(&SENS_DE_ROTATION),
                defaut: Some(Defaut::Texte(SENS_DE_ROTATION[0])),
            },
        ],
        // Tordre un lasso ne tord que lui.
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "suivre",
        we: &["//follow", "//sweep"],
        label: "Suivre un tracé",
        resume: "Balaie le PROFIL qu'est la sélection — une tranche dessinée en travers \
                 du chemin — le long d'un TRACÉ horizontal : chaque colonne prend le bloc \
                 du profil à SA distance du tracé, à la même hauteur. Une muraille et son \
                 chemin de ronde le long des remparts, les gradins d'une arène, un fossé. \
                 Polyligne (coins carrés jusqu'à 120°, arrondis au-delà), cercle, arc ou \
                 ellipse ; les états tournent avec le tracé, les coffres se répètent. Le \
                 tracé peut MONTER : une hauteur par point d'une rampe (« 0,0 20,0@10 »), \
                 un cercle ou un arc qui s'enroule (« cercle 0,0 9 monte 8 tours 3 »).",
        params: &[Param {
            nom: "trace",
            label: "Tracé — « x,z x,z@h … », « cercle x,z r [monte N] », « arc x,z r angle sud »…",
            saisie: Saisie::Directrice,
            defaut: None,
        }],
        cout: AVEC_FORME,
    },
    Descripteur {
        id: "extruder",
        // Pas une commande de WorldEdit : le nom qu'on tape en venant
        // d'Axiom, dont c'est l'outil « Extrude ». Le chercher sous ce nom
        // est tout ce que ce champ promet.
        we: &["//extrude"],
        label: "Extruder",
        resume: "Fait AVANCER la face qui regarde vers la direction — la tranche de la \
                 sélection de ce côté — de N couches : chaque colonne prolonge l'état de \
                 SA case, dans l'air seulement, et s'arrête à ce qui est bâti. N négatif \
                 la fait RECULER d'autant, jusqu'au vide. Avec l'outil « Extruder » (X), \
                 la face est celle qu'on vise : un mur, un sol, un toit, d'un clic.",
        params: &[
            Param {
                nom: "direction",
                label: "Direction",
                saisie: Saisie::Direction,
                defaut: Some(Defaut::Direction(Direction::PlusY)),
            },
            Param {
                nom: "couches",
                label: "Couches (négatif : la face recule)",
                saisie: Saisie::Entier {
                    min: -(crate::extrusion::COUCHES_MAX as i64),
                    max: crate::extrusion::COUCHES_MAX as i64,
                },
                defaut: Some(Defaut::Entier(1)),
            },
        ],
        // Elle lit des COLONNES le long de son axe : pas d'étage palette pour
        // décider, même si ses passes d'écriture peuvent y descendre.
        cout: Cout {
            forme: true,
            materialise: None,
            colonne: true,
            pack: false,
        },
    },
    Descripteur {
        id: "naturaliser",
        we: &["//naturalize"],
        label: "Naturaliser",
        resume: "Refait la stratigraphie colonne par colonne : une surface, \
                 un sous-sol, de la roche.",
        params: &[
            Param {
                nom: "surface",
                label: "Surface",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:grass_block")),
            },
            Param {
                nom: "sous-sol",
                label: "Sous-sol",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:dirt")),
            },
            Param {
                nom: "roche",
                label: "Roche",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:stone")),
            },
            Param {
                nom: "profondeur",
                label: "Épaisseur du sous-sol",
                saisie: Saisie::Entier { min: 0, max: 64 },
                defaut: Some(Defaut::Entier(3)),
            },
        ],
        cout: Cout {
            forme: false,
            materialise: None,
            colonne: true,
            pack: false,
        },
    },
    Descripteur {
        id: "biome",
        we: &["//setbiome"],
        label: "Biome",
        resume: "Pose un biome. ATTENTION : la grille d'un biome est de \
                 4 × 4 × 4 blocs — une sélection qui ne tombe pas sur un \
                 multiple de 4 déborde d'autant.",
        params: &[Param {
            nom: "biome",
            label: "Biome",
            saisie: Saisie::Biome,
            defaut: Some(Defaut::Texte("minecraft:plains")),
        }],
        cout: PAS_DE_FORME,
    },
    Descripteur {
        id: "lisser",
        we: &["//smooth"],
        label: "Lisser",
        resume: "Moyenne la hauteur du terrain avec celle de ses voisines. La \
                 LECTURE déborde de la sélection du rayon, sinon le bord se \
                 lisserait contre le vide ; une FORME ne borne que l'écriture \
                 — c'est le pinceau de lissage.",
        params: &[
            Param {
                nom: "rayon",
                label: "Rayon",
                saisie: Saisie::Entier { min: 1, max: 64 },
                defaut: Some(Defaut::Entier(2)),
            },
            Param {
                nom: "passes",
                label: "Passes",
                saisie: Saisie::Entier { min: 1, max: 16 },
                defaut: Some(Defaut::Entier(1)),
            },
        ],
        cout: Cout {
            forme: true,
            materialise: None,
            colonne: true,
            pack: false,
        },
    },
    Descripteur {
        id: "lisser-formes",
        we: &["//smooth"],
        label: "Lisser en formes",
        resume: "Lisse le terrain en gardant la surface FRACTIONNAIRE, puis habille chaque \
                 case du bord de la forme qui l'épouse le mieux — dalles, escaliers, droits \
                 ou verticaux, quarts de bloc —, tirées du pack à partir du bloc plein. Sous \
                 la surface, le bloc plein ; au-dessus, de l'air. Les escaliers prennent la \
                 forme que le jeu leur recalculerait.",
        params: &[
            MATIERE_DE_FAMILLE,
            ESCALIERS,
            ESCALIERS_VERTICAUX,
            DALLES,
            DALLES_VERTICALES,
            QUARTS,
            Param {
                nom: "rayon",
                label: "Rayon",
                saisie: Saisie::Entier { min: 1, max: 64 },
                defaut: Some(Defaut::Entier(2)),
            },
            Param {
                nom: "passes",
                label: "Passes",
                saisie: Saisie::Entier { min: 1, max: 16 },
                defaut: Some(Defaut::Entier(1)),
            },
        ],
        // Le PACK : les formes de la famille et ce qu'elles remplissent ne se
        // lisent que là.
        cout: Cout {
            forme: true,
            materialise: None,
            colonne: true,
            pack: true,
        },
    },
    Descripteur {
        id: "poser-formes",
        we: &["//set"],
        label: "Poser en formes",
        resume: "Pose la FORME du bloc plein d'une famille, puis habille son DESSUS de \
                 dalles, d'escaliers et de quarts de bloc : chaque colonne prend pour surface \
                 le dessus de ses cases, moyenné le long de la forme SEULE — le terrain d'à \
                 côté n'y entre pas. Un chemin à plat devient une route en pente douce, un \
                 dôme s'arrondit. L'habit ne touche que la case du dessus de chaque colonne \
                 et celle juste au-dessus.",
        params: &[
            MATIERE_DE_FAMILLE,
            ESCALIERS,
            ESCALIERS_VERTICAUX,
            DALLES,
            DALLES_VERTICALES,
            QUARTS,
            Param {
                nom: "rayon",
                label: "Lissage du dessus (rayon)",
                saisie: Saisie::Entier { min: 0, max: 8 },
                defaut: Some(Defaut::Entier(2)),
            },
            Param {
                nom: "garder",
                label: "Garder ce qui est bâti",
                saisie: Saisie::Choix(&OUI_NON),
                defaut: Some(Defaut::Texte("non")),
            },
        ],
        cout: Cout {
            forme: true,
            materialise: None,
            colonne: true,
            pack: true,
        },
    },
    Descripteur {
        id: "elever",
        // WorldEdit n'en a pas : le nom qu'on TAPERAIT — l'outil Elevation
        // d'Axiom s'y retrouve.
        we: &["//elevation", "//raise"],
        label: "Élever",
        resume: "Monte le terrain de la forme, ou le descend en négatif — l'outil Elevation \
                 d'Axiom. Chaque colonne bouge d'autant plus qu'elle est loin du BORD de la \
                 forme : l'atténuation dit sur quelle part, le profil comment. La surface \
                 monte avec sa peau : l'herbe reste dessus, la fleur aussi.",
        params: &[
            Param {
                nom: "hauteur",
                label: "Hauteur (en blocs ; négatif : descendre)",
                saisie: Saisie::Entier {
                    min: -128,
                    max: 128,
                },
                defaut: Some(Defaut::Entier(4)),
            },
            Param {
                nom: "attenuation",
                label: "Atténuation (%)",
                saisie: Saisie::Entier { min: 0, max: 100 },
                defaut: Some(Defaut::Entier(100)),
            },
            Param {
                nom: "profil",
                label: "Profil",
                saisie: Saisie::Choix(&PROFILS),
                defaut: Some(Defaut::Texte(PROFILS[1])),
            },
            EN_FORMES,
            MATIERE_DE_FAMILLE,
            ESCALIERS,
            ESCALIERS_VERTICAUX,
            DALLES,
            DALLES_VERTICALES,
            QUARTS,
        ],
        cout: RELIEF,
    },
    Descripteur {
        id: "aplanir",
        we: &["//flatten"],
        label: "Aplanir",
        resume: "Amène le terrain de la forme à une hauteur — l'outil Flatten d'Axiom. \
                 Niveler monte ce qui est dessous et coupe ce qui dépasse ; remblayer ne \
                 fait que combler, araser que couper. L'atténuation fond le plat dans ce \
                 qui l'entoure.",
        params: &[
            Param {
                nom: "niveau",
                label: "Hauteur du sol",
                saisie: Saisie::Entier { min: -64, max: 319 },
                defaut: Some(Defaut::Entier(64)),
            },
            Param {
                nom: "sens",
                label: "Sens",
                saisie: Saisie::Choix(&SENS_DU_RELIEF),
                defaut: Some(Defaut::Texte(SENS_DU_RELIEF[0])),
            },
            Param {
                nom: "attenuation",
                label: "Atténuation (%)",
                saisie: Saisie::Entier { min: 0, max: 100 },
                defaut: Some(Defaut::Entier(25)),
            },
            Param {
                nom: "profil",
                label: "Profil",
                saisie: Saisie::Choix(&PROFILS),
                defaut: Some(Defaut::Texte(PROFILS[1])),
            },
            EN_FORMES,
            MATIERE_DE_FAMILLE,
            ESCALIERS,
            ESCALIERS_VERTICAUX,
            DALLES,
            DALLES_VERTICALES,
            QUARTS,
        ],
        cout: RELIEF,
    },
    Descripteur {
        id: "pente",
        we: &["//slope"],
        label: "Mettre en pente",
        resume: "Pose le terrain de la forme sur la rampe qui joint deux points — l'outil \
                 Slope d'Axiom —, ou sur le cône qui tourne autour du départ : un pic, un \
                 cratère. Niveler, remblayer ou araser, comme pour aplanir.",
        params: &[
            Param {
                nom: "depuis",
                label: "Départ (x, y, z)",
                saisie: Saisie::Point,
                defaut: Some(Defaut::Vecteur([0, 0, 0])),
            },
            Param {
                nom: "vers",
                label: "Arrivée (x, y, z)",
                saisie: Saisie::Point,
                defaut: Some(Defaut::Vecteur([16, 8, 0])),
            },
            Param {
                nom: "forme",
                label: "Forme",
                saisie: Saisie::Choix(&FORMES_DE_PENTE),
                defaut: Some(Defaut::Texte(FORMES_DE_PENTE[0])),
            },
            Param {
                nom: "sens",
                label: "Sens",
                saisie: Saisie::Choix(&SENS_DU_RELIEF),
                defaut: Some(Defaut::Texte(SENS_DU_RELIEF[0])),
            },
            Param {
                nom: "attenuation",
                label: "Atténuation (%)",
                saisie: Saisie::Entier { min: 0, max: 100 },
                defaut: Some(Defaut::Entier(25)),
            },
            Param {
                nom: "profil",
                label: "Profil",
                saisie: Saisie::Choix(&PROFILS),
                defaut: Some(Defaut::Texte(PROFILS[1])),
            },
            EN_FORMES,
            MATIERE_DE_FAMILLE,
            ESCALIERS,
            ESCALIERS_VERTICAUX,
            DALLES,
            DALLES_VERTICALES,
            QUARTS,
        ],
        cout: RELIEF,
    },
    Descripteur {
        id: "creuser",
        we: &["//hollow"],
        label: "Creuser",
        resume: "Vide ce qu'aucun chemin de VIDE ne relie au dehors. \
                 TOPOLOGIQUE : une salle déjà ouverte par une porte ne se \
                 remplit pas, une sphère pleine se vide. Seule opération qui \
                 matérialise toute la sélection.",
        params: &[Param {
            nom: "epaisseur",
            label: "Épaisseur de paroi",
            saisie: Saisie::Entier { min: 1, max: 64 },
            defaut: Some(Defaut::Entier(1)),
        }],
        cout: Cout {
            forme: false,
            materialise: Some(Materialise {
                boite: BoiteLue::Selection,
                octets: crate::edition::OCTETS_CREUSAGE,
            }),
            colonne: false,
            pack: false,
        },
    },
    Descripteur {
        id: "remplissage",
        we: &["//fill", "//fillr"],
        label: crate::remplissage::LIBELLE,
        resume: "Remplit, depuis le DÉPART, ce qui lui est relié et lui ressemble — le \
                 vide d'une salle, d'une cuve, d'une grotte, ou les blocs d'un même mur — \
                 sans sortir de la sélection : son bord fait mur, ou, avec « refuser », une \
                 région qui le touche est refusée et la case par où elle sort, nommée. À \
                 plat, elle reste dans le plan d'une face ; sous le départ, elle ne monte \
                 jamais plus haut que lui ; en bassin, elle monte comme l'eau jusqu'au bord \
                 le plus bas. Les trois airs ne font qu'un vide. Matérialise la sélection, \
                 et une case autour.",
        params: &[
            Param {
                nom: "bloc",
                label: "Bloc posé",
                saisie: Saisie::Bloc,
                defaut: Some(Defaut::Texte("minecraft:stone")),
            },
            // Sans défaut : aucun point n'a de sens partout, et un départ hors
            // de la sélection serait refusé. La coque le propose d'un clic.
            Param {
                nom: "depart",
                label: "Départ (x, y, z)",
                saisie: Saisie::Point,
                defaut: None,
            },
            Param {
                nom: "etendue",
                label: "Étendue",
                saisie: Saisie::Choix(&ETENDUES),
                defaut: Some(Defaut::Texte(ETENDUES[0])),
            },
            Param {
                nom: "face",
                label: "À plat : le plan de cette face",
                saisie: Saisie::Direction,
                defaut: Some(Defaut::Direction(Direction::PlusY)),
            },
            Param {
                nom: "critere",
                label: "Ce qui continue la région",
                saisie: Saisie::Choix(&CRITERES_DE_REMPLISSAGE),
                defaut: Some(Defaut::Texte(CRITERES_DE_REMPLISSAGE[0])),
            },
            Param {
                nom: "bord",
                label: "Si elle sort de la sélection",
                saisie: Saisie::Choix(&BORDS),
                defaut: Some(Defaut::Texte(BORDS[0])),
            },
        ],
        cout: Cout {
            forme: false,
            materialise: Some(Materialise {
                boite: BoiteLue::AvecMarge,
                octets: crate::edition::OCTETS_REMPLISSAGE,
            }),
            colonne: false,
            pack: false,
        },
    },
];

/// **Un paramètre de bloc qui devient un masque d'état EXACT**, et
/// l'opération qui vise le même bloc par son NOM.
///
/// Un habitué de WorldEdit tape `grass_block` dans « Remplacer ». Le jeu, lui,
/// écrit toujours `grass_block[snowy=false]` — et un escalier, toujours ses
/// quatre propriétés : le masque exact ne vise RIEN, et l'opération réussit
/// sans avoir rien changé. L'hôte doit pouvoir le dire et proposer l'autre
/// voie ; c'est cette table qui la lui donne. Un test la relie au masque que
/// `construire` fabrique vraiment, dans les deux sens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasqueExact {
    pub op: &'static str,
    pub param: &'static str,
    /// L'opération qui vise TOUS les états du nom. Elle prend les paramètres
    /// de `op` sous les mêmes clés, donc on y passe sans rien retaper.
    pub par_nom: &'static str,
}

/// Les masques d'état exact du catalogue.
pub const MASQUES_EXACTS: &[MasqueExact] = &[MasqueExact {
    op: "remplacer",
    param: "de",
    par_nom: "remplacer-etat",
}];

/// Le masque exact que porte ce paramètre, s'il en porte un.
pub fn masque_exact(op: &str, param: &str) -> Option<&'static MasqueExact> {
    MASQUES_EXACTS
        .iter()
        .find(|m| m.op == op && m.param == param)
}

/// Le descripteur d'un identifiant, ou à défaut d'un nom WorldEdit.
///
/// **L'identifiant d'abord, TOUJOURS.** Un nom WorldEdit n'est pas une clé :
/// `//set` désigne aussi bien « remplir » que « mélange », parce que dans le
/// jeu les deux sont la même commande à un motif près. Chercher les deux dans
/// la même passe ferait dépendre la réponse de l'ordre du tableau — et un
/// identifiant finirait un jour par tomber sur le nom WorldEdit d'une autre
/// opération, ce qu'un test refuse.
pub fn descripteur(nom: &str) -> Option<&'static Descripteur> {
    OPS.iter()
        .find(|d| d.id == nom)
        .or_else(|| OPS.iter().find(|d| d.we.contains(&nom)))
}

/// Tout ce qui répond à un bout de texte — pour une palette où l'on tape
/// « //walls » ou « mur » et où l'on veut VOIR les candidats, pas en recevoir
/// un choisi à sa place.
pub fn chercher(texte: &str) -> impl Iterator<Item = &'static Descripteur> + '_ {
    let t = texte.trim().to_lowercase();
    OPS.iter().filter(move |d| {
        t.is_empty()
            || d.id.contains(&t)
            || d.label.to_lowercase().contains(&t)
            || d.we.iter().any(|w| w.contains(&t))
    })
}

/// Les paramètres d'une opération, remplis.
///
/// Une liste et non une table de hachage : il y en a cinq au plus, l'ordre est
/// celui du descripteur — donc celui de l'écran — et il est DÉTERMINISTE, ce
/// qui compte le jour où ça part dans un journal rejouable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params(Vec<(String, Valeur)>);

impl Params {
    pub fn new() -> Params {
        Params(Vec::new())
    }

    pub fn poser(&mut self, nom: &str, v: Valeur) -> &mut Params {
        match self.0.iter_mut().find(|(n, _)| n == nom) {
            Some(e) => e.1 = v,
            None => self.0.push((nom.to_string(), v)),
        }
        self
    }

    pub fn get(&self, nom: &str) -> Option<&Valeur> {
        self.0.iter().find(|(n, _)| n == nom).map(|(_, v)| v)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Valeur)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v))
    }

    fn entier(&self, nom: &str) -> i64 {
        match self.get(nom) {
            Some(Valeur::Entier(n)) => *n,
            _ => 0,
        }
    }

    fn texte(&self, nom: &str) -> &str {
        match self.get(nom) {
            Some(Valeur::Texte(s)) => s.as_str(),
            _ => "",
        }
    }

    fn vecteur(&self, nom: &str) -> [i32; 3] {
        match self.get(nom) {
            Some(Valeur::Vecteur(v)) => *v,
            _ => [0; 3],
        }
    }

    fn directrice(&self, nom: &str) -> crate::suivre::Directrice {
        match self.get(nom) {
            Some(Valeur::Directrice(d)) => d.clone(),
            _ => crate::suivre::Directrice::default(),
        }
    }
}

/// Ce qui peut mal se passer entre un hôte et une opération.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Erreur {
    /// Aucune opération ne porte ce nom.
    Inconnue(String),
    /// Un paramètre que le descripteur ne déclare pas. **Refusé, jamais
    /// ignoré** : un paramètre qu'on jette en silence, c'est la graine qui
    /// disparaît entre le descripteur et l'opération.
    ParamInconnu { op: String, nom: String },
    /// Un paramètre obligatoire absent.
    ParamManquant { op: String, nom: String },
    /// Une valeur du mauvais genre. Refusée plutôt que convertie.
    MauvaisGenre {
        op: String,
        nom: String,
        attendu: &'static str,
        recu: &'static str,
    },
    /// Un bloc qui ne se lit pas comme un identifiant du jeu. Refusé : écrit
    /// tel quel, il deviendrait un nom de bloc que le jeu ne connaît pas.
    BlocInvalide {
        op: String,
        nom: String,
        raison: String,
    },
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erreur::Inconnue(n) => write!(f, "opération inconnue : « {n} »"),
            Erreur::ParamInconnu { op, nom } => {
                write!(f, "« {op} » ne prend pas de paramètre « {nom} »")
            }
            Erreur::ParamManquant { op, nom } => {
                write!(f, "« {op} » exige le paramètre « {nom} »")
            }
            Erreur::MauvaisGenre {
                op,
                nom,
                attendu,
                recu,
            } => write!(
                f,
                "« {op} », paramètre « {nom} » : {attendu} attendu, {recu} reçu"
            ),
            Erreur::BlocInvalide { op, nom, raison } => {
                write!(f, "« {op} », paramètre « {nom} » : {raison}")
            }
        }
    }
}

/// **La clé d'un bloc TAPÉ** : la forme interne, `nom|k=v,k=v` triée, à
/// partir de ce que l'utilisateur écrit — `stone`, `minecraft:stone`, la
/// syntaxe du jeu et de WorldEdit `minecraft:oak_stairs[facing=east]`, ou la
/// clé elle-même.
///
/// **Sans elle, un bloc tapé était interné TEL QUEL.** La syntaxe du jeu —
/// celle que tout le monde tape — devenait un nom de bloc crochets compris,
/// que l'écriture recopiait dans la save : un bloc que le jeu ne connaît pas.
/// Refuser coûte une phrase ; deviner aurait coûté un mur.
///
/// Sans espace de noms, c'est `minecraft:`, comme dans le jeu. Les
/// identifiants du jeu sont en minuscules : « Stone » ne désigne rien d'autre
/// que « stone ».
pub fn cle_de_bloc(texte: &str) -> Result<String, String> {
    let t = texte.trim().to_ascii_lowercase();
    if t.is_empty() {
        return Err("aucun bloc".into());
    }
    let (nom, props) = match (t.find('['), t.find('|')) {
        (Some(i), None) => {
            let Some(dedans) = t[i + 1..].strip_suffix(']') else {
                return Err(format!("« {texte} » : un « [ » sans « ] » final"));
            };
            (&t[..i], dedans)
        }
        (None, Some(i)) => (&t[..i], &t[i + 1..]),
        (None, None) => (t.as_str(), ""),
        (Some(_), Some(_)) => {
            return Err(format!(
                "« {texte} » mélange deux écritures des propriétés — « [k=v] » OU « |k=v »"
            ))
        }
    };
    let nom = nom.trim();
    let nom = if nom.contains(':') {
        nom.to_string()
    } else {
        format!("minecraft:{nom}")
    };
    let (ns, chemin) = nom.split_once(':').unwrap_or(("", ""));
    let permis = |c: char, slash: bool| {
        c.is_ascii_lowercase()
            || c.is_ascii_digit()
            || matches!(c, '_' | '-' | '.')
            || (slash && c == '/')
    };
    if ns.is_empty()
        || chemin.is_empty()
        || !ns.chars().all(|c| permis(c, false))
        || !chemin.chars().all(|c| permis(c, true))
    {
        return Err(format!(
            "« {texte} » n'est pas un identifiant de bloc — lettres, chiffres, « _ - . » \
             seulement, et un seul « : » (minecraft:oak_stairs[facing=east])"
        ));
    }
    let mut paires: Vec<(String, String)> = Vec::new();
    for kv in props.split(',').map(str::trim).filter(|kv| !kv.is_empty()) {
        let Some((k, v)) = kv.split_once('=') else {
            return Err(format!(
                "« {texte} » : la propriété « {kv} » n'a pas de « = »"
            ));
        };
        let (k, v) = (k.trim(), v.trim());
        if k.is_empty()
            || v.is_empty()
            || !k.chars().all(|c| permis(c, false))
            || !v.chars().all(|c| permis(c, false))
        {
            return Err(format!("« {texte} » : propriété « {kv} » mal formée"));
        }
        if paires.iter().any(|(x, _)| x == k) {
            return Err(format!(
                "« {texte} » : la propriété « {k} » est donnée deux fois"
            ));
        }
        paires.push((k.to_string(), v.to_string()));
    }
    Ok(tf_anvil::state_key(&nom, &mut paires))
}

/// **Une clé de bloc dans la syntaxe du jeu** : `nom|k=v,k=v` devient
/// `nom[k=v,k=v]`, un nom seul reste tel quel. C'est ce qu'on montre, et ce
/// que `cle_de_bloc` relit.
///
/// La clé interne a ses raisons — une seule règle de tri, donc une seule
/// palette — mais une barre verticale n'est pas ce que l'utilisateur tape, et
/// ses virgules couperaient un mélange en morceaux.
pub fn bloc_affiche(cle: &str) -> String {
    match cle.split_once('|') {
        Some((nom, props)) => format!("{nom}[{props}]"),
        None => cle.to_string(),
    }
}

/// **Lit un mélange tapé** : `3:minecraft:stone, 1:oak_stairs[facing=east,half=top]`.
///
/// Les entrées se séparent par des virgules ou des espaces — PowerShell
/// remplace les unes par les autres — mais JAMAIS à l'intérieur de crochets :
/// les propriétés d'un bloc sont elles aussi séparées par des virgules, et
/// couper là ferait d'un escalier orienté deux entrées absurdes.
///
/// Le poids est facultatif (`stone` vaut `1:stone`) et s'écrit aussi à la
/// WorldEdit (`50%stone`). Un préfixe qui n'est pas un nombre est un espace de
/// noms : `minefield:chaise` est un bloc, pas un poids. Chaque bloc sort sous
/// sa clé canonique.
pub fn lire_melange(texte: &str) -> Result<Vec<(u32, String)>, String> {
    let mut entrees = Vec::new();
    let mut profondeur = 0usize;
    let mut debut = 0usize;
    let mut morceaux = Vec::new();
    for (i, c) in texte.char_indices() {
        match c {
            '[' => profondeur += 1,
            ']' => profondeur = profondeur.saturating_sub(1),
            c if profondeur == 0 && (c == ',' || c.is_whitespace()) => {
                morceaux.push(&texte[debut..i]);
                debut = i + c.len_utf8();
            }
            _ => {}
        }
    }
    morceaux.push(&texte[debut..]);
    for m in morceaux
        .into_iter()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        let poids_et_bloc = m
            .split_once('%')
            .filter(|(p, _)| est_un_nombre(p))
            .or_else(|| m.split_once(':').filter(|(p, _)| est_un_nombre(p)));
        let (poids, bloc) = match poids_et_bloc {
            Some((p, b)) => {
                let p: u32 = p
                    .trim()
                    .parse()
                    .map_err(|_| format!("« {m} » : le poids doit être un entier positif"))?;
                (p, b)
            }
            None => (1, m),
        };
        entrees.push((poids, cle_de_bloc(bloc)?));
    }
    if entrees.is_empty() {
        return Err("mélange vide".into());
    }
    Ok(entrees)
}

/// `3`, `-3`, `+3` : de quoi reconnaître un POIDS avant de le lire — même
/// négatif, pour le refuser en le nommant plutôt que d'en faire un espace de
/// noms.
fn est_un_nombre(p: &str) -> bool {
    let p = p.trim();
    let chiffres = p.strip_prefix(['-', '+']).unwrap_or(p);
    !chiffres.is_empty() && chiffres.bytes().all(|b| b.is_ascii_digit())
}

impl std::error::Error for Erreur {}

/// Complète, contrôle et SERRE les paramètres d'une opération.
///
/// **Idempotent, et un test l'exige pour chaque opération du catalogue.** Il
/// est sur le chemin de toute construction, donc il sera appliqué plusieurs
/// fois à la même chose (une fois par l'hôte, une fois par `construire`, une
/// fois au rejeu) : un normaliseur qui ne l'est pas déplacerait la valeur un
/// peu plus à chaque passage.
///
/// Le serrage est un endroit où une unité fausse devient invisible — `//smooth`
/// avec un rayon de 10 000 ne rend pas une erreur, il rend un monde plat et
/// une attente de dix minutes. Les bornes viennent du descripteur, donc de
/// l'endroit où l'interface est allée chercher les siennes.
pub fn normaliser(d: &Descripteur, p: &Params) -> Result<Params, Erreur> {
    for (nom, _) in p.iter() {
        if d.param(nom).is_none() {
            return Err(Erreur::ParamInconnu {
                op: d.id.to_string(),
                nom: nom.to_string(),
            });
        }
    }
    let mut out = Params::new();
    for decl in d.params {
        let donne = p.get(decl.nom);
        let v = match (donne, decl.defaut) {
            (Some(v), _) => {
                if !v.accepte(decl.saisie) {
                    return Err(Erreur::MauvaisGenre {
                        op: d.id.to_string(),
                        nom: decl.nom.to_string(),
                        attendu: attendu(decl.saisie),
                        recu: v.genre(),
                    });
                }
                v.clone()
            }
            (None, Some(def)) => def.valeur(),
            (None, None) => {
                return Err(Erreur::ParamManquant {
                    op: d.id.to_string(),
                    nom: decl.nom.to_string(),
                })
            }
        };
        let v = serrer(decl.saisie, v).map_err(|raison| Erreur::BlocInvalide {
            op: d.id.to_string(),
            nom: decl.nom.to_string(),
            raison,
        })?;
        out.poser(decl.nom, v);
    }
    Ok(out)
}

fn attendu(s: Saisie) -> &'static str {
    match s {
        Saisie::Bloc | Saisie::Biome => "texte",
        Saisie::Melange => "mélange",
        Saisie::Bandes => "blocs dans l'ordre",
        Saisie::Entier { .. } => "entier",
        Saisie::Vecteur => "vecteur",
        Saisie::Point => "point",
        Saisie::Direction => "direction",
        Saisie::Transformation => "transformation",
        Saisie::Choix(_) => "choix",
        Saisie::Directrice => "tracé",
    }
}

/// Ramène une valeur dans ce que le descripteur admet : un entier dans ses
/// bornes, un bloc à sa clé canonique. Idempotent — le normaliseur l'est.
fn serrer(s: Saisie, v: Valeur) -> Result<Valeur, String> {
    Ok(match (s, v) {
        (Saisie::Entier { min, max }, Valeur::Entier(n)) => Valeur::Entier(n.clamp(min, max)),
        (Saisie::Bloc, Valeur::Texte(t)) => Valeur::Texte(cle_de_bloc(&t)?),
        (Saisie::Melange | Saisie::Bandes, Valeur::Melange(entrees)) => Valeur::Melange(
            entrees
                .into_iter()
                .map(|(n, b)| cle_de_bloc(&b).map(|c| (n, c)))
                .collect::<Result<_, _>>()?,
        ),
        (Saisie::Choix(mots), Valeur::Texte(t)) => Valeur::Texte(choix(mots, &t)?.to_string()),
        (Saisie::Directrice, Valeur::Directrice(d)) => Valeur::Directrice(d.normaliser()?),
        (_, v) => v,
    })
}

/// **Le mot d'un choix**, tel que le catalogue l'écrit, depuis ce qu'on a
/// tapé : sans casse ni accent — « sphere » est « sphère », une ligne de
/// commande ne se tape pas en français accentué. Un mot inconnu est REFUSÉ
/// en nommant les choix : le ramener au premier, c'est la conversion muette
/// qui a fait planter « Naturaliser → Personnalisé ».
pub fn choix(mots: &'static [&'static str], tape: &str) -> Result<&'static str, String> {
    let cle = sans_accent(tape.trim());
    mots.iter()
        .copied()
        .find(|m| sans_accent(m) == cle)
        .ok_or_else(|| format!("« {tape} » n'est pas un choix — {}", mots.join(", ")))
}

/// Minuscules, sans accent : la forme sous laquelle deux mots tapés se
/// comparent.
pub(crate) fn sans_accent(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Ce qu'une opération demande de faire, une fois ses paramètres tenus pour
/// justes.
///
/// **La distinction n'est pas esthétique** : un `Plan` se répartit sur les
/// trois étages et ne connaît qu'une section ; les autres ont besoin de la
/// copie de travail pour lire ce qu'elles reposent. Les mélanger donnerait une
/// opération qui a l'air d'être à l'étage palette et qui décode tout.
#[derive(Debug)]
pub enum Travail {
    /// Un masque et un motif. Les trois étages s'appliquent tels quels.
    ///
    /// L'identifiant voyage AVEC le plan plutôt que de se déduire de sa forme.
    /// La déduction paraissait plus sûre — elle ne l'est pas : `Motif::melange`
    /// d'une liste vide rend `Garder`, et d'une seule entrée rend `Bloc`, donc
    /// un « mélange » se relirait « remplir ». Un identifiant qui change selon
    /// ce qu'on a tapé dans un formulaire n'est pas un identifiant.
    Direct { id: &'static str, plan: Plan },
    /// Ce qui demande la copie de travail.
    Composee(Composee),
}

/// Les opérations qui ne sont pas « un masque et un motif ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Composee {
    CopierVers {
        decalage: [i32; 3],
        transfo: Option<Transfo>,
    },
    Deplacer {
        decalage: [i32; 3],
        remplir: String,
    },
    Empiler {
        fois: u32,
        direction: Direction,
    },
    Naturaliser {
        surface: String,
        sous_sol: String,
        roche: String,
        profondeur: u32,
    },
    Biome {
        nom: String,
    },
    Lisser {
        rayon: u32,
        passes: u32,
    },
    /// Le lissage qui habille la surface de dalles, d'escaliers et de quarts.
    LisserFormes(crate::lissage_formes::Demande),
    /// Un peintre — masque et motif — dont chaque case GARDE sa forme
    /// (`garde_forme.rs`). L'identifiant est celui du peintre.
    GarderFormes {
        id: &'static str,
        masque: Masque,
        motif: Motif,
    },
    /// Une forme posée du bloc plein d'une famille, son dessus habillé
    /// (`executer::dessus_de_la_forme`).
    PoserFormes {
        famille: crate::lissage_formes::Demande,
        garder: bool,
    },
    /// Un relief dont la surface visée garde sa FRACTION et s'habille des
    /// formes d'une famille (`executer::relief_en_formes`).
    ReliefFormes {
        relief: crate::terrassement::Terrassement,
        famille: crate::lissage_formes::Demande,
    },
    Creuser {
        epaisseur: u32,
    },
    /// Un bloc en devient un autre, état gardé.
    RemplacerEtat {
        regle: crate::renommer::RegleDeNom,
    },
    /// Une essence en remplace une autre dans tous les noms.
    Essence {
        regle: crate::renommer::RegleDeNom,
    },
    /// La face qui regarde vers `direction` avance (ou recule) de `couches`.
    Extruder {
        direction: Direction,
        couches: i32,
    },
    /// Le contenu tourne (ou se retourne) sur place, autour du centre.
    Pivoter {
        transfo: Transfo,
    },
    /// `nombre` exemplaires autour de la colonne `axe` (`axe.rs`). L'angle
    /// est SIGNÉ : positif dans le sens de `Rot90`, l'est vers le sud.
    Reseau {
        axe: [i32; 3],
        nombre: u32,
        angle: i32,
    },
    /// Le profil tourné autour de la colonne `axe`, sur `angle` degrés signés.
    Revolution {
        axe: [i32; 3],
        angle: i32,
    },
    /// Chaque couche tournée autour du centre, de zéro en bas à `angle` en
    /// haut — signé.
    Torsion {
        angle: i32,
    },
    /// Le profil balayé le long d'un tracé (`suivre.rs`).
    Suivre {
        trace: crate::suivre::Directrice,
    },
    /// Le terrain monte, s'aplanit ou se met en pente (`terrassement.rs`).
    /// L'identifiant se DÉDUIT de la cible : une seule variante pour trois
    /// opérations, qui partagent tout le reste.
    Relief(crate::terrassement::Terrassement),
    /// Ce qui est relié au départ et lui ressemble prend le bloc
    /// (`remplissage.rs`), sans sortir de la sélection.
    Remplissage {
        bloc: String,
        depart: [i32; 3],
        etendue: crate::remplissage::Etendue,
        face: Direction,
        critere: crate::remplissage::Ressemblance,
        bord: crate::remplissage::Bord,
    },
}

impl Travail {
    /// L'identifiant de l'opération qui a produit ce travail.
    ///
    /// L'aller-retour `descripteur → travail → identifiant` doit être
    /// l'identité, et un test l'exige pour chaque entrée du catalogue : une
    /// ligne de `match` copiée-collée construirait la MAUVAISE opération, et
    /// rien d'autre ne le verrait. Pour les opérations directes, où
    /// l'identifiant est recopié et non déduit, c'est le masque et le motif
    /// qu'un second test regarde — c'est là que la faute serait.
    pub fn id(&self) -> &'static str {
        match self {
            Travail::Direct { id, .. } => id,
            Travail::Composee(c) => match c {
                Composee::CopierVers { .. } => "copier-vers",
                Composee::Deplacer { .. } => "deplacer",
                Composee::Empiler { .. } => "empiler",
                Composee::Naturaliser { .. } => "naturaliser",
                Composee::Biome { .. } => "biome",
                Composee::Lisser { .. } => "lisser",
                Composee::LisserFormes(_) => "lisser-formes",
                Composee::GarderFormes { id, .. } => id,
                Composee::PoserFormes { .. } => "poser-formes",
                Composee::Creuser { .. } => "creuser",
                Composee::RemplacerEtat { .. } => "remplacer-etat",
                Composee::Essence { .. } => "essence",
                Composee::Extruder { .. } => "extruder",
                Composee::Pivoter { .. } => "pivoter",
                Composee::Reseau { .. } => "reseau",
                Composee::Revolution { .. } => "revolution",
                Composee::Torsion { .. } => "torsion",
                Composee::Suivre { .. } => "suivre",
                Composee::Relief(t) | Composee::ReliefFormes { relief: t, .. } => match t.cible {
                    crate::terrassement::Cible::Decalage(_) => "elever",
                    crate::terrassement::Cible::Niveau(_) => "aplanir",
                    crate::terrassement::Cible::Pente { .. } => "pente",
                },
                Composee::Remplissage { .. } => "remplissage",
            },
        }
    }
}

/// Les états que le jeu tient pour de l'AIR. Ce que « peindre » laisse tel
/// quel ; la baguette les écarte par la même liste.
pub const AIRS: [&str; 3] = ["minecraft:air", "minecraft:cave_air", "minecraft:void_air"];

/// Un interrupteur : la fiche le dessine comme tel, et la valeur reste le MOT
/// — un journal qui dit « oui » se relit sans table.
pub const OUI_NON: [&str; 2] = ["non", "oui"];

/// **« Garder les formes »**, le paramètre des peintres : allumé, une dalle,
/// un escalier, un quart de bloc repeints gardent leur forme dans la
/// nouvelle matière (`garde_forme.rs`). Éteint par défaut : un journal d'hier
/// se rejoue comme hier.
pub const GARDER_LES_FORMES: Param = Param {
    nom: "formes",
    label: "Garder les formes",
    saisie: Saisie::Choix(&OUI_NON),
    defaut: Some(Defaut::Texte("non")),
};

/// **« En formes »**, le paramètre du relief : allumé, la surface visée garde
/// sa FRACTION et s'habille des formes de la famille du bloc plein — dalles,
/// escaliers, quarts de bloc —, comme le lissage en formes. Éteint par
/// défaut : un journal d'hier se rejoue comme hier.
pub const EN_FORMES: Param = Param {
    nom: "en_formes",
    label: "En formes",
    saisie: Saisie::Choix(&OUI_NON),
    defaut: Some(Defaut::Texte("non")),
};

/// Le bloc PLEIN d'une famille de formes : ce qui comble sous la surface, et
/// le nom d'où se tirent ses dalles, ses escaliers, ses quarts de bloc.
pub const MATIERE_DE_FAMILLE: Param = Param {
    nom: "matiere",
    label: "Bloc plein",
    saisie: Saisie::Bloc,
    defaut: Some(Defaut::Texte("minecraft:stone")),
};

const fn genre_de_famille(nom: &'static str, label: &'static str) -> Param {
    Param {
        nom,
        label,
        saisie: Saisie::Choix(&OUI_NON),
        defaut: Some(Defaut::Texte("oui")),
    }
}

pub const ESCALIERS: Param = genre_de_famille("escaliers", "Escaliers");
pub const ESCALIERS_VERTICAUX: Param =
    genre_de_famille("escaliers_verticaux", "Escaliers verticaux");
pub const DALLES: Param = genre_de_famille("dalles", "Dalles");
pub const DALLES_VERTICALES: Param = genre_de_famille("dalles_verticales", "Dalles verticales");
pub const QUARTS: Param = genre_de_famille("quarts", "Quarts de bloc");

/// Les paramètres qui décrivent une FAMILLE de formes, dans l'ordre des
/// fiches. Une fiche les cache tant que « En formes » est éteint : ils ne
/// changeraient rien.
pub const PARAMS_DE_FAMILLE: [&str; 6] = [
    MATIERE_DE_FAMILLE.nom,
    ESCALIERS.nom,
    ESCALIERS_VERTICAUX.nom,
    DALLES.nom,
    DALLES_VERTICALES.nom,
    QUARTS.nom,
];

/// La famille que ces paramètres (normalisés) désignent.
fn demande_de_famille(p: &Params, rayon: u32, passes: u32) -> crate::lissage_formes::Demande {
    crate::lissage_formes::Demande {
        matiere: p.texte(MATIERE_DE_FAMILLE.nom).to_string(),
        escaliers: p.texte(ESCALIERS.nom) == "oui",
        escaliers_verticaux: p.texte(ESCALIERS_VERTICAUX.nom) == "oui",
        dalles: p.texte(DALLES.nom) == "oui",
        dalles_verticales: p.texte(DALLES_VERTICALES.nom) == "oui",
        quarts: p.texte(QUARTS.nom) == "oui",
        rayon,
        passes,
    }
}

/// Un interrupteur allumé.
fn allume(p: &Params, nom: &str) -> bool {
    matches!(p.get(nom), Some(Valeur::Texte(t)) if t == "oui")
}

/// **L'opération a-t-elle besoin du PACK avec ces paramètres ?** Son
/// descripteur le dit (`Cout::pack`) — ou son paramètre « formes », allumé :
/// garder une forme demande de savoir quelles formes existent. L'hôte lit
/// CETTE fonction pour attendre les règles, jamais le seul descripteur : un
/// pinceau ordinaire ne les attend pas.
pub fn besoin_du_pack(op: &str, p: &Params) -> bool {
    descripteur(op).is_some_and(|d| {
        d.cout.pack
            || d.params.iter().any(|x| {
                (x.nom == GARDER_LES_FORMES.nom || x.nom == EN_FORMES.nom) && allume(p, x.nom)
            })
    })
}

/// **Le dégradé que ces paramètres décrivent**, sans le plan autour : ce
/// que `construire` fait de « degrade », et ce qu'un APERÇU dessine.
///
/// Une seule lecture des mots — forme, passage, bouts — pour les deux : un
/// aperçu qui les relirait de son côté finirait par tracer un autre dégradé
/// que celui qui part, et la fiche refuserait autre chose que le moteur.
/// Les paramètres sont normalisés ici ; les blocs sont internés dans
/// `interner`, qu'un aperçu peut jeter.
pub fn degrade_de(
    p: &Params,
    interner: &mut tf_anvil::Interner,
) -> Result<crate::degrade::Degrade, Erreur> {
    let d = descripteur("degrade").ok_or_else(|| Erreur::Inconnue("degrade".into()))?;
    lire_degrade(d, &normaliser(d, p)?, interner)
}

/// Le dégradé de paramètres DÉJÀ normalisés.
fn lire_degrade(
    d: &Descripteur,
    p: &Params,
    interner: &mut tf_anvil::Interner,
) -> Result<crate::degrade::Degrade, Erreur> {
    use crate::degrade::{Degrade, FormeDegrade, Passage};
    let v = match p.get("blocs") {
        Some(Valeur::Melange(v)) => v.clone(),
        _ => Vec::new(),
    };
    // Les mots ont été serrés par le normaliseur : un mot inconnu n'arrive
    // pas jusqu'ici.
    let forme = FormeDegrade::depuis_nom(p.texte("forme")).unwrap_or(FormeDegrade::Plan);
    let passage = Passage::depuis_nom(p.texte("passage")).unwrap_or(Passage::Lineaire);
    Degrade::nouveau(
        v.iter().map(|(n, b)| (*n, interner.intern(b))).collect(),
        p.vecteur("depuis"),
        p.vecteur("vers"),
        forme,
        passage,
        p.texte("bouts") == BOUTS[1],
    )
    .map_err(|r| Erreur::BlocInvalide {
        op: d.id.into(),
        nom: r.champ.into(),
        raison: r.raison,
    })
}

/// **Le bruit que des paramètres décrivent** — la même lecture pour
/// l'opération, l'aperçu de la fiche et la ligne de commande, comme
/// [`degrade_de`]. Il MESURE la répartition du champ : quelques
/// millisecondes, à ne pas refaire à chaque image.
pub fn bruit_de(
    p: &Params,
    interner: &mut tf_anvil::Interner,
) -> Result<crate::bruit::Bruit, Erreur> {
    let d = descripteur("bruit").ok_or_else(|| Erreur::Inconnue("bruit".into()))?;
    lire_bruit(d, &normaliser(d, p)?, interner)
}

/// Le bruit de paramètres DÉJÀ normalisés : les entiers sont serrés dans
/// leurs bornes, les mots sont des mots de la liste.
fn lire_bruit(
    d: &Descripteur,
    p: &Params,
    interner: &mut tf_anvil::Interner,
) -> Result<crate::bruit::Bruit, Erreur> {
    use crate::bruit::{Bruit, Champ, GenreBruit};
    use crate::degrade::Passage;
    let v = match p.get("blocs") {
        Some(Valeur::Melange(v)) => v.clone(),
        _ => Vec::new(),
    };
    let entier = |nom: &str| p.entier(nom).clamp(0, u32::MAX as i64) as u32;
    let champ = Champ {
        genre: GenreBruit::depuis_nom(p.texte("genre")).unwrap_or(GenreBruit::Perlin),
        echelle: entier("echelle"),
        etirement: entier("etirement"),
        octaves: entier("octaves"),
        lacunarite: entier("lacunarite"),
        gain: entier("gain"),
        desordre: entier("desordre"),
        variante: entier("variante"),
    };
    let passage = Passage::depuis_nom(p.texte("passage")).unwrap_or(Passage::Net);
    Bruit::nouveau(
        v.iter().map(|(n, b)| (*n, interner.intern(b))).collect(),
        champ,
        passage,
    )
    .map_err(|r| Erreur::BlocInvalide {
        op: d.id.into(),
        nom: r.champ.into(),
        raison: r.raison,
    })
}

/// **Ce que peint une opération à `cible`** — le dégradé, le bruit : sur
/// le BÂTI, le masque du pinceau, tout sauf les trois airs ; sur « tout »,
/// l'air compris. Une règle, pour que deux peintres ne divergent pas.
fn masque_de_cible(p: &Params, interner: &mut tf_anvil::Interner) -> Masque {
    if p.texte("cible") == CIBLES[1] {
        Masque::Tout
    } else {
        Masque::Non(Box::new(Masque::parmi(
            AIRS.iter().map(|a| interner.intern(a)).collect(),
        )))
    }
}

/// **La seule façon de fabriquer un travail depuis un nom.**
///
/// Elle commence par le descripteur et par `normaliser` : il n'existe donc pas
/// de chemin qui les saute. C'est le remède au piège d'`ExeWorldEdit` — un
/// maillon de la chaîne qu'aucun hôte n'appelle — dans sa forme forte : plutôt
/// qu'espérer que chacun pense à valider, on rend la validation inévitable.
///
/// `interner` est passé parce qu'un `StateId` n'a de sens que relativement au
/// sien. Le lui faire deviner serait rouvrir une heure déjà perdue.
/// **Un peintre**, qui garde les formes si son paramètre « formes » le
/// demande : le même plan, exécuté case par case sur les NOMS
/// (`garde_forme.rs`) au lieu des étages du plan.
fn peintre(id: &'static str, plan: Plan, p: &Params) -> Travail {
    if allume(p, GARDER_LES_FORMES.nom) {
        Travail::Composee(Composee::GarderFormes {
            id,
            masque: plan.masque,
            motif: plan.motif,
        })
    } else {
        Travail::Direct { id, plan }
    }
}

pub fn construire(
    nom: &str,
    p: &Params,
    interner: &mut tf_anvil::Interner,
) -> Result<Travail, Erreur> {
    let d = descripteur(nom).ok_or_else(|| Erreur::Inconnue(nom.to_string()))?;
    let p = normaliser(d, p)?;
    Ok(match d.id {
        "poser" => Travail::Direct {
            id: "poser",
            plan: Plan::nouveau(Masque::Tout, Motif::Bloc(interner.intern(p.texte("bloc")))),
        },
        "remplacer" => Travail::Direct {
            id: "remplacer",
            plan: Plan::nouveau(
                Masque::Etat(interner.intern(p.texte("de"))),
                Motif::Bloc(interner.intern(p.texte("vers"))),
            ),
        },
        // **Tout sauf les TROIS airs.** `cave_air` et `void_air` sont de l'air
        // pour le jeu ; les peindre remplirait les grottes d'un monde ancien
        // et le dessous de ses îles. Un masque sur l'ÉTAT : il s'évalue par
        // entrée de palette, donc une section pleine garde l'étage palette.
        "peindre" => peintre(
            "peindre",
            Plan::nouveau(
                Masque::Non(Box::new(Masque::parmi(
                    AIRS.iter().map(|a| interner.intern(a)).collect(),
                ))),
                Motif::Bloc(interner.intern(p.texte("bloc"))),
            ),
            &p,
        ),
        // **Les TROIS airs, et rien d'autre** : le contraire exact de
        // « peindre », avec le même masque retourné. Un masque sur l'ÉTAT :
        // une section d'air pleine garde l'étage palette, donc remplir le
        // ciel d'une sélection ne paie que ses palettes.
        "ajouter" => Travail::Direct {
            id: "ajouter",
            plan: Plan::nouveau(
                Masque::parmi(AIRS.iter().map(|a| interner.intern(a)).collect()),
                Motif::Bloc(interner.intern(p.texte("bloc"))),
            ),
        },
        "melanger" => {
            let v = match p.get("melange") {
                Some(Valeur::Melange(v)) => v.clone(),
                _ => Vec::new(),
            };
            peintre(
                "melanger",
                Plan::nouveau(
                    Masque::Tout,
                    Motif::melange(v.iter().map(|(n, b)| (*n, interner.intern(b))).collect()),
                ),
                &p,
            )
        }
        "degrade" => {
            let degrade = lire_degrade(d, &p, interner)?;
            peintre(
                "degrade",
                Plan::nouveau(masque_de_cible(&p, interner), Motif::degrade(degrade)),
                &p,
            )
        }
        "bruit" => {
            let bruit = lire_bruit(d, &p, interner)?;
            peintre(
                "bruit",
                Plan::nouveau(masque_de_cible(&p, interner), Motif::bruit(bruit)),
                &p,
            )
        }
        "copier-vers" => Travail::Composee(Composee::CopierVers {
            decalage: p.vecteur("decalage"),
            transfo: match p.get("transformation") {
                Some(Valeur::Transformation(t)) => *t,
                _ => None,
            },
        }),
        "deplacer" => Travail::Composee(Composee::Deplacer {
            decalage: p.vecteur("decalage"),
            remplir: p.texte("remplir").to_string(),
        }),
        // « Aucune » transformation n'est pas une rotation sur place : c'est
        // effacer la sélection pour la reposer à l'identique, au prix de deux
        // passes et d'une entrée de journal. Refusé plutôt que fait pour rien.
        "pivoter" => match p.get("transformation") {
            Some(Valeur::Transformation(Some(t))) => {
                Travail::Composee(Composee::Pivoter { transfo: *t })
            }
            _ => {
                return Err(Erreur::ParamManquant {
                    op: d.id.into(),
                    nom: "transformation".into(),
                })
            }
        },
        "empiler" => Travail::Composee(Composee::Empiler {
            fois: p.entier("fois").max(0) as u32,
            direction: match p.get("direction") {
                Some(Valeur::Direction(d)) => *d,
                _ => DIRECTIONS[0],
            },
        }),
        "reseau" | "revolution" | "torsion" => {
            // Le sens a été serré par le normaliseur : il porte un des deux mots.
            let signe = crate::axe::SensDeRotation::depuis_nom(p.texte("sens"))
                .map_or(1, crate::axe::SensDeRotation::signe);
            let angle = signe * p.entier("angle") as i32;
            Travail::Composee(match d.id {
                "reseau" => Composee::Reseau {
                    axe: p.vecteur("axe"),
                    nombre: p.entier("nombre") as u32,
                    angle,
                },
                "revolution" => Composee::Revolution {
                    axe: p.vecteur("axe"),
                    angle,
                },
                _ => Composee::Torsion { angle },
            })
        }
        "suivre" => Travail::Composee(Composee::Suivre {
            trace: p.directrice("trace"),
        }),
        "naturaliser" => Travail::Composee(Composee::Naturaliser {
            surface: p.texte("surface").to_string(),
            sous_sol: p.texte("sous-sol").to_string(),
            roche: p.texte("roche").to_string(),
            profondeur: p.entier("profondeur").max(0) as u32,
        }),
        "biome" => Travail::Composee(Composee::Biome {
            nom: p.texte("biome").to_string(),
        }),
        "lisser" => Travail::Composee(Composee::Lisser {
            rayon: p.entier("rayon").max(0) as u32,
            passes: p.entier("passes").max(0) as u32,
        }),
        "lisser-formes" => Travail::Composee(Composee::LisserFormes(demande_de_famille(
            &p,
            p.entier("rayon").max(0) as u32,
            p.entier("passes").max(0) as u32,
        ))),
        "poser-formes" => Travail::Composee(Composee::PoserFormes {
            famille: demande_de_famille(&p, p.entier("rayon").max(0) as u32, 1),
            garder: allume(&p, "garder"),
        }),
        "creuser" => Travail::Composee(Composee::Creuser {
            epaisseur: p.entier("epaisseur").max(0) as u32,
        }),
        // Les mots ont été serrés par le normaliseur : chacun est l'un des
        // `nom` de sa table.
        "remplissage" => Travail::Composee(Composee::Remplissage {
            bloc: p.texte("bloc").to_string(),
            depart: p.vecteur("depart"),
            etendue: crate::remplissage::Etendue::depuis_nom(p.texte("etendue"))
                .unwrap_or_default(),
            face: match p.get("face") {
                Some(Valeur::Direction(d)) => *d,
                _ => Direction::PlusY,
            },
            critere: crate::remplissage::Ressemblance::depuis_nom(p.texte("critere"))
                .unwrap_or_default(),
            bord: crate::remplissage::Bord::depuis_nom(p.texte("bord")).unwrap_or_default(),
        }),
        "elever" | "aplanir" | "pente" => {
            use crate::terrassement::{Cible, FormePente, Profil, Sens, Terrassement};
            // Les mots ont été serrés par le normaliseur : un mot inconnu
            // n'arrive pas jusqu'ici, et les entiers sont dans leurs bornes.
            let sens = Sens::depuis_nom(p.texte("sens")).unwrap_or(Sens::Niveler);
            let cible = match d.id {
                "elever" => Cible::Decalage(p.entier("hauteur") as i32),
                "aplanir" => Cible::Niveau(p.entier("niveau") as i32),
                _ => {
                    let (depuis, vers) = (p.vecteur("depuis"), p.vecteur("vers"));
                    if depuis[0] == vers[0] && depuis[2] == vers[2] {
                        return Err(Erreur::BlocInvalide {
                            op: d.id.into(),
                            nom: "vers".into(),
                            raison: "l'arrivée est sur la colonne du départ : la pente \
                                     n'aurait pas de direction — écartez-les en x ou en z"
                                .into(),
                        });
                    }
                    Cible::Pente {
                        depuis,
                        vers,
                        forme: FormePente::depuis_nom(p.texte("forme")).unwrap_or(FormePente::Plan),
                    }
                }
            };
            let relief = Terrassement {
                cible,
                sens,
                attenuation: p.entier("attenuation") as u32,
                profil: Profil::depuis_nom(p.texte("profil")).unwrap_or(Profil::Doux),
            };
            Travail::Composee(if allume(&p, EN_FORMES.nom) {
                Composee::ReliefFormes {
                    relief,
                    famille: demande_de_famille(&p, 1, 1),
                }
            } else {
                Composee::Relief(relief)
            })
        }
        "remplacer-etat" => {
            let (de, filtre) = tf_anvil::split_key(p.texte("de"));
            let (vers, imposees) = tf_anvil::split_key(p.texte("vers"));
            if de == vers && imposees.is_empty() {
                return Err(Erreur::BlocInvalide {
                    op: d.id.into(),
                    nom: "vers".into(),
                    raison: format!(
                        "« {de} » deux fois et rien à imposer : rien ne change — \
                         « {de}[waterlogged=false] » assècherait, par exemple"
                    ),
                });
            }
            Travail::Composee(Composee::RemplacerEtat {
                regle: crate::renommer::RegleDeNom::Bloc {
                    de: de.to_string(),
                    filtre,
                    vers: vers.to_string(),
                    imposees,
                },
            })
        }
        "essence" => Travail::Composee(Composee::Essence {
            regle: crate::renommer::essence_depuis(p.texte("de"), p.texte("vers")).map_err(
                |raison| Erreur::BlocInvalide {
                    op: d.id.into(),
                    nom: "vers".into(),
                    raison,
                },
            )?,
        }),
        "extruder" => Travail::Composee(Composee::Extruder {
            direction: match p.get("direction") {
                Some(Valeur::Direction(d)) => *d,
                _ => Direction::PlusY,
            },
            couches: p.entier("couches").clamp(
                -(crate::extrusion::COUCHES_MAX as i64),
                crate::extrusion::COUCHES_MAX as i64,
            ) as i32,
        }),
        // Inatteignable tant que `OPS` et ce `match` s'accordent — et c'est
        // très exactement ce qu'un test vérifie, pour chaque descripteur.
        autre => return Err(Erreur::Inconnue(autre.to_string())),
    })
}
