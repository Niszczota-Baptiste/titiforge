//! Le montage : des assets et un monde vers ce que le GPU dessine.
//!
//! La coque ne décode pas les chunks elle-même et ne lit pas les packs : elle
//! assemble ce que `tf-assets`, `tf-mesh` et `tf-render` savent déjà faire.
//! Ce qu'elle ajoute est la COUTURE vers le monde pour viser — un prédicat,
//! comme le mailleur en prend un.

use tf_anvil::{Interner, StateId};
use tf_mesh::{Grille, TableFormes};
use tf_render::{Arene, AreneFluides, AreneModeles, Lignes};
use tf_world::coords::{BBox, BlockPos};
use tf_world::decoupe::{cellules_autour, Niveau};

use crate::etat::Quadrillage;

/// **Le budget de résidence par défaut**, en octets.
///
/// Mesuré, pas choisi au jugé (`cargo run --release -p tf-app --example
/// residence`) : une région BÂTIE de 1 024 chunks laisse 186 Mo résidents —
/// 85 Mo de grille et 101 de maillage — quand une région de TERRAIN n'en
/// laisse que 28. Le rapport entre les deux est de 6,7, et celui de leurs
/// maillages de 168 : c'est pourquoi le plafond se compte en octets et pas en
/// cellules, et pourquoi il se mesure sur du bâti.
///
/// 1,5 Go font donc huit régions bâties, ou cinquante-quatre de terrain. Le
/// reste de l'enveloppe d'un processus 64 bits va aux textures, au pack, aux
/// tampons du GPU et à la copie de travail.
///
/// **C'est une cible, pas une limite dure** : rien de modifié ni d'épinglé
/// n'est jamais évincé pour la tenir. Et c'est un défaut, réglable par
/// `budget_residence` — une machine à 8 Go et une à 64 ne veulent pas le
/// même.
pub const BUDGET_RESIDENCE: usize = 1_500_000_000;

/// Ce qu'une cellule résidente coûte, et de quoi la retirer.
///
/// La fenêtre de résidence est ici un COMPTABLE, pas un magasin : les blocs
/// restent dans la grille et le maillage dans le chantier. Elle ne tient que
/// le poids et la récence, et dit quoi évincer. Y ranger les sections
/// elles-mêmes obligerait à les en ressortir à chaque lecture de bloc, c'est-
/// à-dire des millions de fois par opération.
struct Resident {
    cellule: tf_world::Cellule,
    octets: usize,
}

impl tf_world::Weighed for Resident {
    /// Le poids de la CELLULE, pas celui de la fiche.
    ///
    /// La `Cellule` gardée ici pèse une quarantaine d'octets qu'on ne compte
    /// pas exprès : les additionner ferait diverger `Residency::used` de ce
    /// que la scène porte vraiment, et c'est justement cette égalité qui rend
    /// la comptabilité vérifiable au lieu d'être une fiction.
    fn bytes(&self) -> usize {
        self.octets
    }
}

/// La clé d'une cellule résidente.
///
/// Le NIVEAU en fait partie : la cellule de chunk (3, 4) et la cellule de
/// région (3, 4) ne désignent pas la même chose, et une clé qui les
/// confondrait ferait évincer 512 × 512 blocs en croyant en lâcher 16 × 16.
type Cle = (Niveau, i32, i32);

/// Un maillage parti hors du fil principal, et revenu.
struct Fini {
    id: u64,
    visees: Vec<tf_mesh::Adresse>,
    chantier: tf_mesh::Chantier,
    /// Ce que le maillage a coûté au fil qui l'a fait — pour la découpe.
    duree: std::time::Duration,
    /// Le mailleur a paniqué : le chantier est vide, et on le DIT.
    panique: bool,
}

/// **Le maillage, hors du fil principal.**
///
/// Mesuré en vol sur du bâti, le maillage prenait 3,5 ms par image en
/// médiane et jusqu'à 7 — l'essentiel de la queue au-delà de 8 ms — pour un
/// travail que rien n'oblige à faire sur le fil qui dessine. Il part donc
/// avec un EXTRAIT de la grille (`Grille::extrait`) sur la réserve de fils,
/// et revient plus tard.
///
/// **Les résultats s'appliquent dans l'ORDRE où les travaux sont partis**,
/// jamais dans celui où ils reviennent. Chaque extrait est la grille à son
/// départ ; appliqués dans l'ordre, ils rendent exactement la scène qu'un
/// maillage synchrone aurait rendue — une section refaite par deux travaux
/// finit avec le plus récent. Dans le désordre, un vieux maillage pourrait
/// écraser un neuf.
struct Atelier {
    envoi: std::sync::mpsc::Sender<Fini>,
    retour: std::sync::mpsc::Receiver<Fini>,
    /// Numéro du prochain travail soumis.
    prochain: u64,
    /// Numéro du prochain travail à APPLIQUER.
    attendu: u64,
    /// Travaux revenus avant leur tour.
    prets: std::collections::BTreeMap<u64, Fini>,
    /// Travaux appliqués depuis l'ouverture : ce qui dit à l'hôte que les
    /// arènes ont changé.
    appliques: u64,
    /// Un retard imposé au PROCHAIN travail — pour les tests, qui doivent
    /// pouvoir faire revenir un travail après un plus récent. Sans lui,
    /// l'ordre d'application ne se vérifierait que par chance.
    retard: Option<std::time::Duration>,
}

/// **La réserve de fils du maillage hors fil** — un cœur de moins que la
/// machine.
///
/// La réserve globale de `rayon` prend TOUS les cœurs : le fil principal s'y
/// retrouvait à six fils pour quatre cœurs avec le fil de chargement, et
/// perdait la main au hasard, au milieu de n'importe quelle phase. Mesuré en
/// vol sur du bâti : médiane 3,3 à 4,5 ms et p95 7 à 10 ms avec quatre fils
/// de maillage, 2,7 et 5,4 avec trois — pour le même nombre de cellules
/// posées. Le cœur laissé libre est celui du fil qui dessine.
///
/// Une par processus, pas une par monde ouvert : le compte des cœurs est une
/// affaire de machine.
fn reserve_de_maillage() -> &'static rayon::ThreadPool {
    static RESERVE: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    RESERVE.get_or_init(|| {
        let coeurs = std::thread::available_parallelism().map_or(2, |n| n.get());
        rayon::ThreadPoolBuilder::new()
            .num_threads(coeurs.saturating_sub(1).max(1))
            .thread_name(|i| format!("titiforge-maillage-{i}"))
            .build()
            .expect("la réserve de fils du maillage")
    })
}

impl Atelier {
    fn neuf() -> Atelier {
        let (envoi, retour) = std::sync::mpsc::channel();
        Atelier {
            envoi,
            retour,
            prochain: 0,
            attendu: 0,
            prets: std::collections::BTreeMap::new(),
            appliques: 0,
            retard: None,
        }
    }

    fn en_vol(&self) -> usize {
        (self.prochain - self.attendu) as usize
    }

    /// Range ce qui est revenu. Un travail d'avant un rechargement est JETÉ :
    /// il maillait un monde qui n'est plus.
    fn ranger(&mut self, f: Fini) {
        if f.id >= self.attendu {
            self.prets.insert(f.id, f);
        }
    }

    /// Oublie ce qui est en vol : un rechargement remplace le monde entier.
    fn oublier(&mut self) {
        self.attendu = self.prochain;
        self.prets.clear();
    }
}

/// **Les adresses de section qu'une cellule couvre**, déduites de sa
/// géométrie.
///
/// Pas d'un balayage de la grille : `Grille::adresses` alloue et trie la
/// scène entière, donc l'appeler une fois par cellule coûte O(scène ×
/// cellules) là où la cellule sait elle-même ce qu'elle couvre. Et le
/// balayage filtrait sur `a.0 == cellule.x`, ce qui n'est vrai qu'au niveau
/// CHUNK — une cellule de RÉGION en couvre 32 × 32, donc on n'en retirait
/// qu'un millième.
fn adresses_de(c: &tf_world::Cellule) -> Vec<tf_mesh::Adresse> {
    let b = &c.boite;
    let (cx0, cx1) = (b.min.x.div_euclid(16), b.max.x.div_euclid(16));
    let (cz0, cz1) = (b.min.z.div_euclid(16), b.max.z.div_euclid(16));
    let (sy0, sy1) = (b.min.y.div_euclid(16), b.max.y.div_euclid(16));
    let mut v = Vec::new();
    for cz in cz0..=cz1 {
        for cx in cx0..=cx1 {
            for sy in sy0..=sy1 {
                v.push((cx, cz, sy as i8));
            }
        }
    }
    v
}

/// Tout ce qu'une scène chargée porte.
pub struct Monde {
    pub grille: Grille,
    /// Partagée avec le fil de maillage : l'étendre la recopie si un travail
    /// en cours la tient encore (`Arc::make_mut`), ce qui n'arrive qu'à
    /// l'arrivée d'un état jamais vu.
    pub table: std::sync::Arc<TableFormes>,
    pub arene: Arene,
    pub modeles: AreneModeles,
    /// L'eau et la lave, à leur place — les mêmes emplacements que l'arène
    /// des quads.
    pub fluides: AreneFluides,
    pub atlas: tf_assets::Atlas,
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// `min`/`max` sont-ils un DÉFAUT, faute de rien à borner ? Un monde vide
    /// n'a pas de bornes ; ses `min`/`max` sont un cube arbitraire à
    /// l'origine, qu'il ne faut pas prendre pour un contenu
    /// (`bornes_d_ouverture`).
    sans_contenu: bool,
    pub quoi: String,
    pub quads: usize,
    pub poses: usize,
    /// Les faces d'eau et de lave de la scène.
    pub faces_fluides: usize,
    /// Le maillage, gardé LOT PAR LOT et indexé par section.
    ///
    /// C'est ce qui rend le remaillage incrémental possible : on remplace les
    /// lots des sections touchées au lieu de remailler le monde entier pour
    /// trois blocs — et on les remplace en O(visées), pas en O(scène)
    /// (`tf_mesh::Maillages`).
    maillages: tf_mesh::Maillages,
    /// L'habillage, indexé par `StateId`. Sa LONGUEUR est aussi le nombre
    /// d'états que l'atlas connaît : un état au-delà n'a pas de texture.
    habillage: Vec<tf_assets::apparence::Habillage>,
    /// La table d'états de CETTE scène. Un `StateId` n'a de sens que
    /// relativement à elle.
    interner: Interner,
}

impl Monde {
    /// **Le nom de l'état posé en `(x, y, z)`**, tel que la scène le tient —
    /// `minecraft:air` hors de ce qu'elle porte.
    ///
    /// Ce que la pipette de la coque lira, et ce qu'un test peut comparer
    /// sans connaître la table d'états : un `StateId` n'a de sens que
    /// relativement à elle.
    pub fn etat_en(&self, x: i32, y: i32, z: i32) -> &str {
        self.interner
            .resolve(self.grille.bloc(x, y, z))
            .unwrap_or("minecraft:air")
    }

    /// **Les états que la scène a rencontrés**, dans l'ordre de sa table —
    /// qui ne fait que grandir : un lecteur qui en a vu `n` n'a qu'à lire la
    /// suite. Ce que le sélecteur de blocs propose sous « monde ».
    pub fn etats(&self) -> impl Iterator<Item = &str> + '_ {
        (0..self.interner.len() as StateId).filter_map(|i| self.interner.resolve(i))
    }

    /// Combien d'états la table de la scène porte.
    pub fn nb_etats(&self) -> usize {
        self.interner.len()
    }

    /// **Les bornes de ce que la scène montrait en s'OUVRANT**, ou `None` si
    /// elle ne montrait rien — `min`/`max` ne sont alors qu'un défaut.
    ///
    /// À l'ouverture seulement, comme `min`/`max` : une édition ne les
    /// déplace pas. Les tenir à jour coûterait un parcours de toute la scène à
    /// chaque geste, pour décider d'un cadrage qui ne se fait qu'une fois.
    pub fn bornes_d_ouverture(&self) -> Option<([f32; 3], [f32; 3])> {
        (!self.sans_contenu).then_some((self.min, self.max))
    }

    /// **Les hauteurs du découpage** : celles du contenu, étendues au plan de
    /// référence s'il est allumé. Sans ça, dans un monde vide, les boîtes des
    /// chunks flotteraient à l'origine, loin du seul repère qu'il y ait.
    pub fn hauteurs_du_decoupage(&self, plan: Option<i32>) -> (i32, i32) {
        match (self.bornes_d_ouverture(), plan) {
            (Some((a, b)), Some(h)) => ((a[1] as i32).min(h - 1), (b[1] as i32).max(h - 1)),
            (Some((a, b)), None) => (a[1] as i32, b[1] as i32),
            (None, Some(h)) => (h - 1, h - 1),
            (None, None) => (self.min[1] as i32, self.max[1] as i32),
        }
    }

    /// **La couture vers le monde, pour viser.** Un prédicat, comme le
    /// mailleur en prend un : la coque demande « cette case arrête-t-elle le
    /// rayon ? » et ne sait rien d'autre.
    ///
    /// **Une mémoire d'UNE section**, comme [`Monde::plein`] : la visée lance
    /// un rayon par image, mais le relevé des notes en lance un par note
    /// visible, et chaque rayon traverse des dizaines de cases dans la même
    /// section. Mesuré (`examples/notes.rs`), deux cents notes à la portée
    /// entière : la table de hachage consultée à chaque case coûtait le
    /// gros de l'image.
    pub fn solide(&self) -> impl Fn([i32; 3]) -> bool + '_ {
        let lire = self.lecteur();
        move |c| !tf_mesh::forme::Formes::est_air(&*self.table, lire(c))
    }

    /// **L'emprise de ce qui peut être plein** : la boîte des sections dont la
    /// palette porte autre chose que de l'air — min inclus, max EXCLU, en
    /// blocs. Une palette peut garder des entrées que plus aucune case
    /// n'emploie (l'étage palette ne dédoublonne pas) : la boîte est alors un
    /// peu trop grande, jamais trop petite, et c'est le sens sûr.
    pub fn emprise_pleine(&self) -> Option<crate::lasso::Emprise> {
        let mut b: Option<crate::lasso::Emprise> = None;
        for a in self.grille.adresses() {
            let Some(s) = self.grille.section(a) else {
                continue;
            };
            if s.palette
                .iter()
                .all(|&id| tf_mesh::forme::Formes::est_air(&*self.table, id))
            {
                continue;
            }
            let min = [a.0 * 16, a.2 as i32 * 16, a.1 * 16];
            let max = [min[0] + 16, min[1] + 16, min[2] + 16];
            b = Some(match b {
                None => (min, max),
                Some((m, n)) => (
                    [m[0].min(min[0]), m[1].min(min[1]), m[2].min(min[2])],
                    [n[0].max(max[0]), n[1].max(max[1]), n[2].max(max[2])],
                ),
            });
        }
        b
    }

    /// **La version des blocs de la scène** : elle change à chaque section
    /// posée ou retirée — une édition, une cellule qui arrive ou qui part.
    pub fn version(&self) -> u64 {
        self.grille.version()
    }

    /// **Lire des cases à la suite**, avec la mémoire d'UNE section de
    /// [`Monde::plein`] : une face se lit case voisine par case voisine.
    fn lecteur(&self) -> impl Fn([i32; 3]) -> StateId + '_ {
        type Memo<'a> = Option<(tf_mesh::chantier::Adresse, Option<&'a tf_anvil::Section>)>;
        let memo: std::cell::Cell<Memo<'_>> = std::cell::Cell::new(None);
        move |c| {
            let Some(a) = tf_mesh::chantier::adresse_de(c[0], c[1], c[2]) else {
                return tf_mesh::chantier::ABSENT;
            };
            let section = match memo.get() {
                Some((m, s)) if m == a => s,
                _ => {
                    let s = self.grille.section(a);
                    memo.set(Some((a, s)));
                    s
                }
            };
            section
                .and_then(|s| {
                    s.get(
                        c[0].rem_euclid(16) as usize,
                        c[1].rem_euclid(16) as usize,
                        c[2].rem_euclid(16) as usize,
                    )
                })
                .unwrap_or(tf_mesh::chantier::ABSENT)
        }
    }

    /// **La face sous un clic de l'outil Extruder**, lue sur la scène : les
    /// cases du plan de `depart` que le critère prend, et qu'aucun bloc
    /// PLEIN ne cache du côté `sortie` — une fleur ou une torche au pied du
    /// mur ne coupe pas la face en deux.
    ///
    /// Le critère se juge une fois par ÉTAT, pas par case : une face de cent
    /// mille cases n'en porte que quelques-uns.
    pub fn face(
        &self,
        depart: BlockPos,
        sortie: tf_world::selection::Direction,
        critere: tf_ops::Critere,
        limite: u64,
    ) -> tf_ops::extrusion::Face {
        use tf_mesh::forme::Formes;
        let bloc = self.lecteur();
        let plein = self.plein(false);
        let t = &*self.table;
        // Une face qui part de l'air est vide d'elle-même : `juger` refuse
        // l'air avant tout critère, donc la case de départ aussi.
        let id0 = bloc([depart.x, depart.y, depart.z]);
        let nom_de = |id: StateId| {
            self.interner
                .resolve(id)
                .map(|k| k.split('|').next().unwrap_or(k))
        };
        let nom0 = nom_de(id0);
        let juges: std::cell::RefCell<std::collections::HashMap<StateId, bool>> =
            Default::default();
        let juger = |id: StateId| -> bool {
            if let Some(&v) = juges.borrow().get(&id) {
                return v;
            }
            let v = !Formes::est_air(t, id)
                && match critere {
                    tf_ops::Critere::MemeEtat => id == id0,
                    tf_ops::Critere::MemeBloc => {
                        id == id0 || (nom0.is_some() && nom_de(id) == nom0)
                    }
                    tf_ops::Critere::ToutSaufAir => true,
                };
            juges.borrow_mut().insert(id, v);
            v
        };
        let accepte = |c: BlockPos| juger(bloc([c.x, c.y, c.z]));
        let expose = |c: BlockPos| !plein([c.x, c.y, c.z]);
        tf_ops::extrusion::face(depart, sortie, &accepte, &expose, limite)
    }

    /// **Ce que le LASSO peut prendre** : ce qui n'est pas de l'air et
    /// OCCUPE sa case — un cube, de verre compris, ou un modèle qui a un
    /// volume, comme un escalier. Une fleur, une herbe, une torche n'en sont
    /// pas, sauf à le demander (`non_solides`) : on entoure un terrain pour
    /// son SOL, et l'herbe haute qui le couvre le cacherait.
    ///
    /// **Une mémoire d'UNE section** : un rayon traverse des dizaines de cases
    /// dans la même, et un lasso en lance des centaines de milliers — la
    /// table de hachage de la grille se consulte une fois par section
    /// traversée, plus une fois par case.
    pub fn plein(&self, non_solides: bool) -> impl Fn([i32; 3]) -> bool + '_ {
        use tf_mesh::forme::{Cuboide, Formes};
        type Memo<'a> = Option<(tf_mesh::chantier::Adresse, Option<&'a tf_anvil::Section>)>;
        let memo: std::cell::Cell<Memo<'_>> = std::cell::Cell::new(None);
        move |c| {
            // Au-delà de ce qu'une adresse désigne, rien n'existe
            // (`adresse_de`).
            let Some(a) = tf_mesh::chantier::adresse_de(c[0], c[1], c[2]) else {
                return false;
            };
            let section = match memo.get() {
                Some((m, s)) if m == a => s,
                _ => {
                    let s = self.grille.section(a);
                    memo.set(Some((a, s)));
                    s
                }
            };
            let Some(id) = section.and_then(|s| {
                s.get(
                    c[0].rem_euclid(16) as usize,
                    c[1].rem_euclid(16) as usize,
                    c[2].rem_euclid(16) as usize,
                )
            }) else {
                return false;
            };
            let t = &*self.table;
            if t.est_air(id) {
                return false;
            }
            if non_solides {
                return true;
            }
            let k = t.cuboides(id);
            k.is_empty() || k.iter().any(Cuboide::epais)
        }
    }
}

/// **Le pack, lu UNE fois.**
///
/// Le séparer du monde n'est pas de la cosmétique : sur le pack du serveur,
/// ouvrir le catalogue, bâtir l'atlas complet et classer les translucides
/// coûte des secondes. Une opération d'édition remaille la zone ; elle ne doit
/// pas relire deux mille modèles au passage.
pub struct Assets {
    /// Partagé : les règles de rotation s'en dérivent dans un fil à elles
    /// (`regles_en_fond`), pendant que la scène s'en sert.
    cat: std::sync::Arc<tf_assets::Catalogue>,
    src: tf_assets::Pile,
    disposition: tf_assets::catalogue::Disposition,
    translucides: std::collections::BTreeSet<String>,
    climat: tf_assets::climat::Climat,
    teintes: tf_assets::Teintes,
    /// La couleur de chaque bloc — l'assistant de dégradé la lit.
    couleurs: std::sync::Arc<tf_assets::couleur::Couleurs>,
    /// L'icône de chaque bloc, dessinée dans un fil à elle.
    vignettes: crate::vignettes::Vignettes,
}

impl Assets {
    /// **La couleur de chaque bloc du pack**, calculée au chargement depuis
    /// l'atlas complet que les translucides lisent déjà : pas un PNG relu.
    pub fn couleurs(&self) -> std::sync::Arc<tf_assets::couleur::Couleurs> {
        self.couleurs.clone()
    }

    /// **L'icône de chaque bloc du pack** — prête, ou en train de se dessiner
    /// dans son fil (`Vignettes::en_fond`).
    pub fn vignettes(&self) -> crate::vignettes::Vignettes {
        self.vignettes.clone()
    }

    /// **Les règles de rotation de ce pack, dérivées dans un fil à elles** —
    /// 629 ms sur le codex du serveur, qu'aucune image ne doit payer. Le
    /// moteur ne les attend que quand une opération tourne un extrait.
    pub fn regles_en_fond(&self) -> crate::regles::Regles {
        crate::regles::Regles::deriver_en_fond(self.cat.clone())
    }

    /// **Les noms de blocs que le pack déclare**, et les blocs `minefield:*`
    /// embarqués (`crate::minefield`) — ce que le sélecteur propose sous
    /// « pack » et que le catalogue montre : les blocs du serveur y sont même
    /// quand le pack du serveur n'est pas là. Un nom qui est des deux côtés
    /// passe deux fois ; le nuancier dédoublonne.
    pub fn noms(&self) -> impl Iterator<Item = &str> + '_ {
        // Une référence qu'on laisse raccourcir à la durée de `self` : les
        // deux moitiés de la chaîne doivent rendre le MÊME type.
        let embarques: &[crate::minefield::BlocMinefield] = crate::minefield::embarques();
        self.cat
            .blocs()
            .map(|(n, _)| n.as_str())
            .chain(embarques.iter().map(|b| b.cle.as_str()))
    }

    /// **Les propriétés d'état de chaque bloc**, telles que son blockstate les
    /// déclare — ce que la fenêtre « Bloc actif » propose de régler —,
    /// complétées par celles des blocs `minefield:*` embarqués que le pack ne
    /// déclare pas.
    pub fn proprietes(&self) -> std::sync::Arc<crate::palettes::Proprietes> {
        let mut p: crate::palettes::Proprietes = self
            .cat
            .blocs()
            .map(|(n, b)| (n.clone(), b.valeurs()))
            .collect();
        crate::minefield::completer(&mut p, crate::minefield::embarques());
        std::sync::Arc::new(p)
    }

    /// **Ce que le pack dit des blocs** : lesquels se relient, lesquels sont
    /// des portes — lu dans les propriétés que chaque blockstate déclare.
    pub fn familles(&self) -> crate::etat::Familles {
        crate::etat::Familles::depuis(self.cat.blocs().map(|(n, b)| (n.as_str(), b.valeurs())))
    }

    pub fn charger(racine: &str) -> Result<Assets, String> {
        let (cat, src, genre) =
            tf_assets::jeu::catalogue(racine).map_err(|e| format!("assets illisibles : {e:?}"))?;
        let disposition = genre.disposition();
        let atlas_complet =
            tf_assets::Atlas::batir(&src, tf_assets::catalogue::textures_citees(&cat), &|n| {
                disposition.chemins_texture(n)
            });
        let translucides = tf_assets::catalogue::blocs_translucides(&cat, &atlas_complet);
        let teintes = tf_assets::Teintes::default();
        let couleurs = tf_assets::couleur::couleurs_des_blocs(&cat, &atlas_complet, &teintes);
        let climat = tf_assets::climat::Climat::charger(&src);
        let cat = std::sync::Arc::new(cat);
        // L'atlas complet part avec le fil des vignettes : c'est le dernier à
        // le lire, et il ne doit pas rester en mémoire après lui.
        let vignettes = crate::vignettes::Vignettes::en_fond(cat.clone(), atlas_complet, teintes);
        Ok(Assets {
            cat,
            src,
            disposition,
            translucides,
            climat,
            teintes,
            couleurs: std::sync::Arc::new(couleurs),
            vignettes,
        })
    }
}

/// **Une cellule que le fil de chargement vient de rendre.**
///
/// Elle porte sa TABLE d'états : les identifiants de ses palettes sont
/// numérotés dedans et nulle part ailleurs. C'est la même structure que
/// `chargeur::Reponse::Prete`, mais `scene` ne dépend pas du chargeur — un
/// hôte qui lirait autrement (un test, un import de schematic) passe par la
/// même porte.
pub struct Arrivee {
    pub cellule: tf_world::Cellule,
    pub sections: Vec<tf_world::lecture::SectionLue>,
    pub interner: Interner,
}

/// D'où viennent les chunks.
///
/// **La copie de travail compte autant que la save.** Après une opération, ce
/// qu'il faut redessiner est ce que le staging porte — relire la source
/// rendrait le monde d'AVANT, ce qui se lit « le bouton ne fait rien ».
pub enum Ou<'a> {
    /// La fixture de BUILD, quand aucun monde n'est ouvert.
    Fixture,
    /// Une source quelconque : une save, ou la copie de travail par-dessus.
    Source(
        &'a (dyn tf_world::source::RegionSource + 'a),
        [i32; 4],
        String,
    ),
}

/// Charge un monde — une VRAIE save, ou la fixture — avec des assets déjà lus.
///
/// La borne est toujours EXPLICITE : il n'existe aucun état « le monde est
/// chargé », une région pleine faisant déjà cent millions de blocs. Sans
/// `zone`, on prend un petit rectangle de chunks, ce qui est un aperçu et pas
/// un défaut à étendre.
pub fn charger_monde(a: &Assets, ou: Ou) -> Result<Monde, String> {
    let (cat, src) = (&a.cat, &a.src);
    let disposition = a.disposition;
    let mut grille = Grille::new();
    let mut interner = Interner::new();
    let quoi = match ou {
        Ou::Source(source, zone, nom) => {
            let [x0, z0, x1, z1] = zone;
            let sel = tf_world::BBox::new(
                BlockPos::new(x0 * 16, -64, z0 * 16),
                BlockPos::new(x1 * 16 + 15, 319, z1 * 16 + 15),
            );
            let bilan = tf_world::sections_de(
                source,
                &tf_world::Dimension::Overworld,
                tf_world::Folder::Region,
                &sel,
                &mut interner,
                |s| {
                    let y = s.section.y;
                    if let Some(b) = s.biomes {
                        grille.poser_biomes(s.chunk.x, s.chunk.z, y, b);
                    }
                    grille.poser(s.chunk.x, s.chunk.z, s.section);
                },
            );
            let mut quoi = format!(
                "{nom} · chunks {x0}..{x1} × {z0}..{z1} · {} chunks, {} sections",
                bilan.chunks, bilan.sections
            );
            if bilan.illisibles > 0 {
                quoi.push_str(&format!(
                    " · {} chunk(s) illisible(s){}",
                    bilan.illisibles,
                    bilan.pourquoi()
                ));
            }
            quoi
        }
        Ou::Fixture => {
            // La fixture de BUILD : un bâtiment décoré, pas du terrain. C'est
            // elle qui mesure le rendu dans tout le dépôt — la confondre avec
            // `Terrain` fausserait la comparaison.
            let b = tf_bench::Build {
                side: 4,
                sections: 5,
                ..Default::default()
            };
            let octets = tf_bench::build::region(&b);
            let r = tf_anvil::read(&octets, 0, 0).map_err(|e| format!("fixture : {e:?}"))?;
            for cz in 0..b.side as i32 {
                for cx in 0..b.side as i32 {
                    let Some(brut) = r.get(cx, cz) else { continue };
                    let inflated = tf_anvil::inflate(&brut.payload, brut.compression)
                        .map_err(|e| format!("fixture : {e:?}"))?;
                    let sc = tf_anvil::scan(&inflated).map_err(|e| format!("fixture : {e:?}"))?;
                    for sec in &sc.sections {
                        if let Ok(Some(s)) =
                            tf_anvil::decode_section(&inflated, &sc, sec, &mut interner)
                        {
                            grille.poser(cx, cz, s);
                        }
                    }
                }
            }
            format!("fixture · {} × {} blocs", b.side * 16, b.side * 16)
        }
    };

    let cles: Vec<String> = (0..interner.len() as StateId)
        .map(|i| interner.resolve(i).unwrap_or("minecraft:air").to_string())
        .collect();
    // **On ne monte que les textures des blocs PRÉSENTS.** Un tableau de
    // textures est plafonné à 2 048 couches, et le pack du serveur en cite
    // 2 207 : tout charger dépasse la limite ET paie ce qu'aucun bloc de la
    // scène n'emploie.
    let voulues = tf_assets::textures_des_etats(cat, cles.iter().cloned());
    let atlas = tf_assets::Atlas::batir(src, voulues, &|n| disposition.chemins_texture(n));
    let (climat, teintes) = (&a.climat, &a.teintes);
    let (table, habillage) =
        tf_assets::table_rendu(cat, &atlas, teintes, cles.iter().cloned(), &|n| {
            a.translucides.contains(n)
        });

    let chantier = grille.mailler_parallele(&table);
    let (arene, modeles) = arenes(&chantier, &table, &habillage, &interner, climat);
    let fluides = AreneFluides::depuis(
        &chantier,
        arene.emplacements(),
        &apparence_fluide(&atlas, &interner, climat, teintes),
    );

    let bornes = arene.bornes();
    let (min, max) = bornes.unwrap_or(([0.0; 3], [64.0; 3]));
    Ok(Monde {
        sans_contenu: bornes.is_none(),
        quads: chantier.quads(),
        poses: chantier.poses(),
        faces_fluides: chantier.fluides(),
        maillages: tf_mesh::Maillages::depuis(chantier),
        quoi,
        grille,
        table: std::sync::Arc::new(table),
        arene,
        modeles,
        fluides,
        atlas,
        min,
        max,
        habillage,
        interner,
    })
}

/// **Les deux arènes GPU, depuis un chantier.** Écrite une fois : le
/// chargement et le remaillage incrémental y passent tous les deux, et deux
/// copies finiraient par teinter différemment ce qui vient d'être édité.
/// L'habillage d'une FACE : sa couche d'atlas et sa teinte finale.
///
/// Écrite une fois et partagée par le chemin complet et le chemin
/// incrémental. Deux copies décideraient de la couleur de chaque face, et
/// elles divergeraient le jour où l'une apprend une teinte que l'autre ignore
/// — ce dépôt a payé QUATRE fois le piège des tables qui divergent.
fn apparence<'a>(
    habillage: &'a [tf_assets::apparence::Habillage],
    interner: &'a Interner,
    climat: &'a tf_assets::climat::Climat,
) -> impl Fn(StateId, tf_mesh::forme::Face, StateId) -> (u32, [f32; 3], tf_render::Sens) + 'a {
    move |id, face, biome| match habillage.get(id as usize) {
        Some(h) => {
            let a = h.cube[face.indice()];
            (
                a.couche,
                teinte_de(interner, climat, a.genre, biome).unwrap_or(a.teinte),
                tf_render::Sens::depuis_uv(a.uv, a.echange),
            )
        }
        None => (0, [1.0; 3], tf_render::Sens::DROIT),
    }
}

/// La teinte de biome d'un genre donné, ou rien.
fn teinte_de(
    interner: &Interner,
    climat: &tf_assets::climat::Climat,
    genre: tf_assets::GenreTeinte,
    biome: StateId,
) -> Option<[f32; 3]> {
    if genre == tf_assets::GenreTeinte::Aucune {
        return None;
    }
    let nom = interner.resolve(biome)?;
    let c = match genre {
        tf_assets::GenreTeinte::Herbe => climat.herbe(nom),
        tf_assets::GenreTeinte::Feuillage => climat.feuillage(nom),
        tf_assets::GenreTeinte::Eau => climat.eau(nom),
        tf_assets::GenreTeinte::Aucune => None,
    }?;
    Some(tf_assets::apparence::teinte_finale(c))
}

/// **L'habillage d'une face de FLUIDE** : sa couche d'atlas, et pour l'eau la
/// couleur de son biome — le défaut du jeu quand le biome ne dit rien.
///
/// Écrite une fois pour le chargement et le remaillage, comme `apparence` :
/// deux copies finiraient par colorer l'eau d'un lac différemment selon
/// qu'on vient de l'ouvrir ou d'y poser un bloc.
fn apparence_fluide<'a>(
    atlas: &'a tf_assets::Atlas,
    interner: &'a Interner,
    climat: &'a tf_assets::climat::Climat,
    teintes: &'a tf_assets::Teintes,
) -> impl Fn(tf_mesh::GenreFluide, tf_mesh::TextureFluide, StateId) -> (u32, [f32; 3]) + 'a {
    move |genre, texture, biome| {
        let couche = tf_assets::fluides::couche(atlas, genre, texture);
        let teinte = match genre {
            tf_mesh::GenreFluide::Eau => {
                teinte_de(interner, climat, tf_assets::GenreTeinte::Eau, biome)
                    .unwrap_or_else(|| tf_assets::apparence::teinte_finale(teintes.eau))
            }
            tf_mesh::GenreFluide::Lave => [1.0; 3],
        };
        (couche, teinte)
    }
}

fn arenes(
    chantier: &tf_mesh::Chantier,
    table: &TableFormes,
    habillage: &[tf_assets::apparence::Habillage],
    interner: &Interner,
    climat: &tf_assets::climat::Climat,
) -> (Arene, AreneModeles) {
    let arene = Arene::depuis(chantier, &apparence(habillage, interner, climat));
    let modeles = arene_modeles(chantier, table, habillage, interner, climat);
    (arene, modeles)
}

/// **La passe de modèles, seule.**
///
/// Séparée parce que le chemin incrémental n'a plus besoin de la passe des
/// quads : les appeler ensemble faisait rebâtir l'arène des quads pour la
/// jeter aussitôt — mesuré, la correction ne gagnait rien du tout, et le
/// chiffre l'a dit avant que je l'annonce.
fn arene_modeles(
    chantier: &tf_mesh::Chantier,
    table: &TableFormes,
    habillage: &[tf_assets::apparence::Habillage],
    interner: &Interner,
    climat: &tf_assets::climat::Climat,
) -> AreneModeles {
    AreneModeles::depuis(chantier, &modele_de(table, habillage, interner, climat))
}

/// La géométrie d'un état pour un biome : ses faces, habillées.
///
/// Écrite une fois et partagée par le chemin complet et le chemin
/// incrémental, comme [`apparence`] — deux copies décideraient de la FORME de
/// chaque bloc-modèle.
fn modele_de<'a>(
    table: &'a TableFormes,
    habillage: &'a [tf_assets::apparence::Habillage],
    interner: &'a Interner,
    climat: &'a tf_assets::climat::Climat,
) -> impl Fn(StateId, StateId) -> Vec<tf_render::FaceModele> + 'a {
    let teinte_de = move |genre: tf_assets::GenreTeinte, biome: StateId| -> Option<[f32; 3]> {
        teinte_de(interner, climat, genre, biome)
    };
    move |id, biome| {
        let Some(h) = habillage.get(id as usize) else {
            return Vec::new();
        };
        let hab: Vec<tf_render::HabillageFaces> = h
            .cuboides
            .iter()
            .map(|f| {
                std::array::from_fn(|k| {
                    (
                        f[k].couche,
                        teinte_de(f[k].genre, biome).unwrap_or(f[k].teinte),
                        f[k].uv,
                        f[k].echange,
                    )
                })
            })
            .collect();
        tf_render::faces_de(tf_mesh::forme::Formes::cuboides(table, id), &hab)
    }
}

/// **Le monde OUVERT : le pack, la copie de travail, et ce que le GPU dessine.**
///
/// Les trois ensemble parce qu'ils ne se séparent pas en pratique : remailler
/// après une opération demande le pack (déjà lu), la copie de travail (pas la
/// save — elle rendrait le monde d'AVANT) et la zone regardée.
pub struct Ouvert {
    pub assets: Assets,
    pub monde: Monde,
    /// La copie de travail, PARTAGÉE avec le fil moteur.
    ///
    /// Le fil écrit, la coque relit. Un `Arc` et pas un verrou : `Staging`
    /// prend `&self` partout, et tout ce qui écrit passe par le fil — la
    /// coque ne fait que lire. `None` pour la fixture, qui n'a pas de save
    /// derrière elle et n'est donc pas éditable.
    pub staging: Option<std::sync::Arc<tf_world::Staging<tf_world::FsSource, tf_world::FsSource>>>,
    pub zone: [i32; 4],
    pub nom: String,
    /// Le dossier temporaire de la copie de travail, à effacer en partant.
    /// `None` quand la copie appartient à une SÉANCE : c'est elle qui décide
    /// de ce qui survit à la fermeture.
    couche: Option<std::path::PathBuf>,
    /// **Combien de fois la ZONE ENTIÈRE a été rechargée.**
    ///
    /// Un compteur, pas un chronomètre : ce qu'on veut interdire est un
    /// rechargement de zone après une édition de trois blocs, et un
    /// chronomètre ne sait le dire qu'avec un seuil, c'est-à-dire une
    /// opinion. Le compteur, lui, répond oui ou non.
    ///
    /// C'est le défaut qui a coûté le plus cher aux deux applications qui
    /// précèdent celle-ci : `ExeWorldEdit` chauffait le build ENTIER avant
    /// toute opération (`warmup(extent)`) — mesuré chez un utilisateur, une
    /// sphère de 62 blocs prenait 5,2 s sur une sélection de 413 millions de
    /// cases, dont 47 % à décoder des chunks jamais lus et 52 % à recoller
    /// l'aperçu entier. Un test qui lit ce compteur est le seul moyen de ne
    /// pas le repayer une troisième fois.
    pub rechargements: u32,
    /// **Combien de sections le dernier remaillage a refaites.**
    ///
    /// Un compteur, pas un chronomètre — encore une fois, et pour la raison
    /// que ce dépôt répète : les temps ABSOLUS dérivent avec la charge de la
    /// machine (facteur 2,4 mesuré à code identique). Une assertion « une
    /// édition ne paie pas la zone » écrite en millisecondes passe seule et
    /// tombe quand la suite entière tourne en parallèle — c'est arrivé, et
    /// c'est le genre d'échec qui fait douter du code au lieu du test.
    ///
    /// Le nombre de sections refaites, lui, ne dépend de rien : il vaut la
    /// poignée que l'édition a touchée, ou la grille entière quand on
    /// recharge.
    pub sections_remaillees: usize,
    /// **Combien de chunks le dernier remaillage a DÉCOMPRESSÉS** pour relire
    /// ce qu'il remaille. L'autre moitié du coût : relire la boîte qui
    /// contient deux bouts d'un déplacement décompressait tout ce qui est
    /// entre eux, pour n'en garder que les deux bouts — le même résultat, et
    /// rien d'autre que ce compteur pour le voir.
    pub chunks_relus: usize,
    /// **La fenêtre de résidence** : ce que la scène s'autorise à tenir.
    ///
    /// Sans elle, un vol continu ne rend jamais rien — mesuré, une région
    /// bâtie laisse 186 Mo, donc onze tiennent dans 2 Go et la douzième tue
    /// l'application. C'est la moitié du contrat de la phase 5 : la demande
    /// dit quoi charger, la résidence dit quoi LÂCHER.
    ///
    /// Un comptable et pas un magasin : la valeur ne porte que le poids et de
    /// quoi retrouver la cellule (voir `Resident`).
    residence: tf_world::Residency<Cle, Resident>,
    /// **Les cellules évincées qu'il reste à retirer de la scène.**
    ///
    /// Le poids exact d'une cellule n'est connu QU'APRÈS son maillage : le
    /// maillage d'une région bâtie pèse 168 fois celui d'une région de
    /// terrain, donc l'estimer avant reviendrait à inventer un facteur. On
    /// l'inscrit donc après `refaire`, et l'éviction que cette inscription
    /// déclenche est reportée à l'appel SUIVANT.
    ///
    /// Ce report est ce qui garde **une seule recopie d'arène par appel** :
    /// retirer tout de suite demanderait un second `refaire`, c'est-à-dire un
    /// second travail en O(scène) — 27 ms mesurés — à chaque image d'un vol.
    /// C'est exactement la famille de défaut que ce dépôt traque.
    ///
    /// Le dépassement est donc borné par ce qu'UN lot fait évincer, et il se
    /// résorbe au prochain appel. `integrer(vec![])` suffit à le vider : un
    /// hôte qui appelle à chaque image converge même quand plus rien
    /// n'arrive.
    a_degager: Vec<tf_world::Cellule>,
    /// **Les cellules que la caméra REGARDE**, protégées de l'éviction.
    ///
    /// Sans elles, un budget plus petit que le champ de vision fait tourner la
    /// machine à vide pour toujours : le LRU évince une cellule que la caméra
    /// veut encore, la demande la redemande aussitôt, elle arrive, elle en
    /// évince une autre du champ, et ainsi de suite. Mesuré sur un budget à la
    /// moitié du disque : **180 évictions en 100 images**, sans fin, pour une
    /// scène qui n'avance pas d'un bloc — et rien ne le dit, la fenêtre répond
    /// et le monde a l'air de charger.
    ///
    /// Épinglées, elles ne peuvent plus être évincées : le LRU ne prend que
    /// dans la TRAÎNÉE, ce qui est exactement ce qu'on veut lâcher. Et si le
    /// champ à lui seul dépasse le budget, on le DÉPASSE en le disant
    /// (`deborde`) plutôt que de tourner en rond — « le plafond est une CIBLE,
    /// pas une limite dure », et montrer ce que l'utilisateur regarde vaut
    /// mieux que de ne rien montrer.
    ///
    /// L'ensemble qu'on a soi-même épinglé, et pas un compteur remis à zéro :
    /// les épingles se COMPTENT, et une opération en cours peut tenir le même
    /// chunk.
    protegees: std::collections::HashSet<Cle>,
    /// Le budget est-il dépassé faute de candidat évinçable ?
    deborde: bool,
    /// **Combien de cellules ont été RETIRÉES de la scène depuis l'ouverture.**
    ///
    /// Un compteur, comme `rechargements` et `sections_remaillees`. Et
    /// distinct de `Residency::evictions` : évincer, c'est sortir de la
    /// comptabilité ; DÉGAGER, c'est retirer les sections de la grille et
    /// refaire le maillage. Les deux sont séparés d'un appel (voir
    /// `a_degager`), et c'est le second qui change ce qui est à l'écran —
    /// donc le seul qui dise à l'hôte qu'il doit regarnir son GPU.
    degagees: usize,
    /// Le maillage hors du fil principal.
    atelier: Atelier,
}

impl Ouvert {
    pub fn ouvrir(racine: &str, monde: Option<&str>, zone: [i32; 4]) -> Result<Ouvert, String> {
        let assets = Assets::charger(racine)?;
        let Some(dir) = monde else {
            let m = charger_monde(&assets, Ou::Fixture)?;
            return Ok(Ouvert {
                assets,
                monde: m,
                staging: None,
                zone,
                nom: "fixture".into(),
                couche: None,
                rechargements: 0,
                sections_remaillees: 0,
                chunks_relus: 0,
                // **La fixture n'inscrit rien**, et c'est voulu : son contenu
                // ne vient pas de `zone` mais d'un bâtiment engendré en
                // mémoire. Inscrire la zone ferait tenir la comptabilité sur
                // des cellules qui ne correspondent à rien, et évincer
                // effacerait le seul contenu qu'il y ait à montrer.
                residence: tf_world::Residency::new(BUDGET_RESIDENCE),
                a_degager: Vec::new(),
                protegees: std::collections::HashSet::new(),
                deborde: false,
                degagees: 0,
                atelier: Atelier::neuf(),
            });
        };
        // Le ménage d'abord : une séance qui s'est mal terminée a laissé sa
        // copie de travail, et personne ne la verra jamais autrement.
        let balayes = balayer_les_abandons();
        if balayes > 0 {
            eprintln!("{balayes} copie(s) de travail abandonnée(s) effacée(s)");
        }
        let source = tf_world::FsSource::open(dir).map_err(|e| format!("monde : {e:?}"))?;
        // **La copie de travail vit à côté.** La save n'est pas ouverte en
        // écriture tant qu'on ne l'a pas demandé — invariant n° 1.
        //
        // Le nom porte un compteur en plus du processus : deux mondes ouverts
        // en même temps partageraient sinon la même couche, et le second
        // écrirait par-dessus les régions du premier. Trouvé par deux tests
        // qui tournaient en parallèle — un utilisateur qui ouvre deux fenêtres
        // l'aurait trouvé autrement.
        static SUIVANT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = SUIVANT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let couche = std::env::temp_dir().join(format!("titiforge-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&couche).map_err(|e| format!("copie de travail : {e}"))?;
        let overlay =
            tf_world::FsSource::open(&couche).map_err(|e| format!("copie de travail : {e:?}"))?;
        // Un monde VIDE, comme la séance le dit au sien : sans ça, un essai
        // sur cette copie verrait refuser la création des chunks qu'une
        // fenêtre, elle, ferait.
        let vide =
            tf_world::niveau::lire_fichier(std::path::Path::new(dir)).and_then(|n| n.monde_vide());
        let staging =
            std::sync::Arc::new(tf_world::Staging::new(source, overlay).avec_monde_vide(vide));
        Self::monter(assets, staging, dir, zone, Some(couche))
    }

    /// **Ouvre un monde sur une copie de travail DONNÉE** — celle d'une
    /// séance, qui survit à la fermeture. `ouvrir` en fabrique une jetable,
    /// effacée en partant : c'est ce que veulent un test et une capture.
    pub fn sur_staging(
        racine: &str,
        staging: std::sync::Arc<tf_world::Staging<tf_world::FsSource, tf_world::FsSource>>,
        nom: &str,
        zone: [i32; 4],
    ) -> Result<Ouvert, String> {
        let assets = Assets::charger(racine)?;
        Self::monter(assets, staging, nom, zone, None)
    }

    fn monter(
        assets: Assets,
        staging: std::sync::Arc<tf_world::Staging<tf_world::FsSource, tf_world::FsSource>>,
        dir: &str,
        zone: [i32; 4],
        couche: Option<std::path::PathBuf>,
    ) -> Result<Ouvert, String> {
        let m = charger_monde(&assets, Ou::Source(staging.as_ref(), zone, dir.to_string()))?;
        let mut o = Ouvert {
            assets,
            monde: m,
            staging: Some(staging),
            zone,
            nom: dir.to_string(),
            couche,
            rechargements: 0,
            sections_remaillees: 0,
            chunks_relus: 0,
            residence: tf_world::Residency::new(BUDGET_RESIDENCE),
            a_degager: Vec::new(),
            protegees: std::collections::HashSet::new(),
            deborde: false,
            degagees: 0,
            atelier: Atelier::neuf(),
        };
        o.inscrire_la_zone();
        Ok(o)
    }

    /// Le plafond de résidence, en octets, et de quoi le changer.
    ///
    /// Réglable parce qu'une machine à 8 Go et une à 64 ne veulent pas le
    /// même — et parce qu'un test doit pouvoir le serrer assez pour que
    /// l'éviction ARRIVE : un budget de 1,5 Go ne se remplit pas avec une
    /// fixture, donc un test qui garderait le défaut ne prouverait rien.
    ///
    /// Ne provoque aucune éviction immédiate : elle a lieu à la prochaine
    /// intégration, comme le reste.
    pub fn budget_residence(&mut self, octets: usize) {
        self.residence.set_budget(octets);
    }

    /// Ce que la fenêtre de résidence CROIT tenir.
    pub fn octets_comptes(&self) -> usize {
        self.residence.used()
    }

    /// Le plafond en vigueur.
    pub fn budget_actuel(&self) -> usize {
        self.residence.budget()
    }

    /// **Protège de l'éviction ce que la caméra regarde**, et rend le reste
    /// évinçable.
    ///
    /// À appeler avec la demande du moment. Une cellule pas encore résidente
    /// est notée quand même : elle sera épinglée à son arrivée, sinon une
    /// cellule chargée au dernier moment se ferait évincer par la suivante
    /// alors qu'elle est en plein champ.
    pub fn proteger(&mut self, voulues: &[tf_world::Cellule]) {
        let neuf: std::collections::HashSet<Cle> =
            voulues.iter().map(|c| (c.niveau, c.x, c.z)).collect();
        // On ne retire QUE ses propres épingles : elles se comptent, et une
        // opération en cours peut tenir le même chunk.
        for k in self.protegees.difference(&neuf) {
            self.residence.unpin(k);
        }
        for k in neuf.difference(&self.protegees) {
            self.residence.pin(k);
        }
        self.protegees = neuf;
    }

    /// **Le budget est-il dépassé faute de candidat évinçable ?**
    ///
    /// Vrai quand tout ce qui reste est protégé : le champ de vision à lui
    /// seul ne tient pas dans le budget. L'hôte doit le DIRE — réduire la
    /// distance d'affichage ou relever le plafond — plutôt que de laisser
    /// l'utilisateur deviner pourquoi sa machine rame.
    pub fn deborde(&self) -> bool {
        self.deborde
    }

    /// Combien de cellules ont été retirées de la scène depuis l'ouverture.
    pub fn degagees(&self) -> usize {
        self.degagees
    }

    /// Combien de cellules sont résidentes.
    pub fn residentes(&self) -> usize {
        self.residence.len()
    }

    /// **Les cellules résidentes**, de la plus récemment vue à la plus
    /// froide, pour les croiser à la demande de la caméra (`Suivi`).
    ///
    /// Les cellules et non leurs clés : `planifier` compare des cellules, et
    /// reconstruire une `Cellule` depuis une clé demanderait de refabriquer
    /// sa boîte — donc de réécrire, ailleurs, la règle qui la produit.
    pub fn cellules_residentes(&self) -> Vec<tf_world::Cellule> {
        self.residence
            .keys_mru()
            .into_iter()
            .filter_map(|k| self.residence.peek(&k).map(|r| r.cellule.clone()))
            .collect()
    }

    /// **Combien de cellules évincées attendent encore d'être retirées.**
    ///
    /// Zéro veut dire que la comptabilité est EXACTE : `octets_comptes` et
    /// `octets_residents` sont alors égaux. Non nul, la scène porte en plus
    /// ce que le prochain appel va dégager.
    pub fn en_attente(&self) -> usize {
        self.a_degager.len()
    }

    /// Combien de cellules ont été évincées depuis l'ouverture.
    ///
    /// Un compteur, comme `rechargements` et `sections_remaillees` — et pour
    /// la même raison : un test qui vérifie qu'un vol continu se borne doit
    /// pouvoir dire que l'éviction a EU LIEU, sinon il passe aussi bien sur
    /// un monde trop petit pour la déclencher.
    pub fn evictions(&self) -> u64 {
        self.residence.evictions()
    }

    /// Ce que la scène porte VRAIMENT : les sections de la grille, le
    /// maillage en mémoire vive, et sa forme packée pour le GPU.
    ///
    /// Compté depuis les structures elles-mêmes, pas depuis la fenêtre de
    /// résidence. C'est ce qui rend la comptabilité vérifiable : une fois
    /// dégagé ce qui est en attente, les deux nombres doivent être ÉGAUX —
    /// un budget qui ne se compare à rien est un budget qu'on peut tenir en
    /// se trompant.
    pub fn octets_residents(&self) -> usize {
        self.monde.grille.octets()
            + self.monde.maillages.octets()
            + self.monde.maillages.octets_vive()
    }

    /// **Inscrit la zone d'ouverture dans la fenêtre de résidence.**
    ///
    /// Sans ça elle ne serait jamais évinçable : on ouvre un monde à un
    /// endroit, on vole cinq mille blocs plus loin, et les chunks du départ
    /// restent en mémoire pour toujours. C'est exactement la fuite que la
    /// fenêtre existe pour empêcher, et elle serait passée inaperçue — la
    /// scène a l'air bornée tant qu'on ne regarde que ce qui ARRIVE.
    fn inscrire_la_zone(&mut self) {
        let [x0, z0, x1, z1] = self.zone;
        let mut cs = Vec::new();
        for cz in z0..=z1 {
            for cx in x0..=x1 {
                cs.push(tf_world::Cellule {
                    niveau: Niveau::Chunk,
                    x: cx,
                    z: cz,
                    // La même hauteur que `charger_monde` a lue : une boîte
                    // plus courte laisserait des sections hors de toute
                    // cellule, donc hors de tout budget.
                    boite: tf_world::BBox::new(
                        BlockPos::new(cx * 16, -64, cz * 16),
                        BlockPos::new(cx * 16 + 15, 319, cz * 16 + 15),
                    ),
                    region: tf_world::coords::RegionPos {
                        x: cx.div_euclid(32),
                        z: cz.div_euclid(32),
                    },
                });
            }
        }
        // Les visées : la zone est TOUTE la scène à ce moment, donc repeser
        // les cellules touchées revient à peser les cellules posées. On passe
        // leurs adresses telles quelles.
        let visees: Vec<tf_mesh::Adresse> = cs.iter().flat_map(adresses_de).collect();
        self.inscrire(&cs);
        self.repeser(&visees);
    }

    /// **Inscrit les cellules qui arrivent**, avec le poids de leurs seules
    /// sections : leur maillage n'existe pas encore, il est parti au fil de
    /// maillage (`Atelier`). [`Ouvert::repeser`] corrige quand il revient.
    ///
    /// Inscrites DÈS leur arrivée, et pas au retour du maillage : c'est ce qui
    /// empêche la demande de les redemander pendant qu'elles se maillent — et
    /// ce qui les fait compter tout de suite dans le budget.
    ///
    /// `insert` pour elles — elles viennent d'être demandées, leur récence est
    /// juste. L'éviction qu'il déclenche part à l'appel SUIVANT (`a_degager`).
    fn inscrire(&mut self, arrivees: &[tf_world::Cellule]) {
        for c in arrivees {
            let k = (c.niveau, c.x, c.z);
            let n: usize = adresses_de(c)
                .into_iter()
                .map(|a| self.monde.grille.octets_de(a))
                .sum();
            let ev = self.residence.insert(
                k,
                Resident {
                    cellule: c.clone(),
                    octets: n,
                },
                tf_world::State::Clean,
            );
            self.deborde = ev.over_budget;
            self.a_degager
                .extend(ev.items.into_iter().map(|(_, r)| r.cellule));
            // **Une cellule en plein champ arrive épinglée.** Sans ça, la
            // dernière chargée serait évincée par la suivante avant même
            // d'être dessinée, et la demande la redemanderait aussitôt.
            // `insert` ne touche pas aux épingles d'une clé déjà là, d'où la
            // garde : ré-épingler doublerait le compte à chaque rechargement.
            if self.protegees.contains(&k) && self.residence.pins(&k) == 0 {
                self.residence.pin(&k);
            }
        }
    }

    /// **Repèse les cellules résidentes qui possèdent une section VISÉE** :
    /// ce sont exactement celles dont un remaillage vient de changer le poids
    /// — sections et maillage.
    ///
    /// Par `update`, qui corrige le poids SANS toucher à la récence : les
    /// faire remonter ferait garder au LRU exactement ce qu'il faudrait lâcher.
    /// Les cellules qui viennent d'arriver sont déjà inscrites
    /// ([`Ouvert::inscrire`]) : elles sont repesées comme les autres.
    ///
    /// **Une seule passe sur les visées.** Demander à chaque cellule ce que
    /// ses lots pèsent coûterait O(scène × cellules) — la faute exacte que ce
    /// dépôt a payée trois fois sous le nom de « chauffer le build entier
    /// pour écrire trois blocs ».
    fn repeser(&mut self, visees: &[tf_mesh::Adresse]) {
        // 1. Les cellules à repeser : les résidentes qui possèdent une section
        //    visée.
        let mut cles: std::collections::HashSet<Cle> = std::collections::HashSet::new();
        let mut touchees: Vec<tf_world::Cellule> = Vec::new();
        for a in visees {
            // Les deux niveaux, plutôt qu'un champ qui dirait lequel la scène
            // emploie : deux constantes pour une même vérité finissent par
            // diverger, et celle-ci ne coûte qu'une recherche de plus.
            for n in [Niveau::Chunk, Niveau::Region] {
                let k = (n, n.cellule_axe(a.0 * 16), n.cellule_axe(a.1 * 16));
                if cles.contains(&k) {
                    continue;
                }
                if let Some(r) = self.residence.peek(&k) {
                    touchees.push(r.cellule.clone());
                    cles.insert(k);
                }
            }
        }
        if cles.is_empty() {
            return;
        }

        // 2. Le poids de chaque cellule.
        let mut octets: std::collections::HashMap<Cle, usize> =
            std::collections::HashMap::with_capacity(cles.len());
        let mut ou: std::collections::HashMap<tf_mesh::Adresse, Cle> =
            std::collections::HashMap::new();
        for c in &touchees {
            let k = (c.niveau, c.x, c.z);
            for a in adresses_de(c) {
                ou.insert(a, k);
            }
            octets.insert(k, 0);
        }
        // **Une section ne compte que pour UNE cellule.** Sommer les adresses
        // cellule par cellule compterait deux fois ce que deux cellules
        // couvrent toutes les deux — ce qui arrive dès qu'un hôte mêle les
        // niveaux, une cellule de RÉGION contenant 32 × 32 cellules de chunk.
        // La table d'appartenance tranche : un propriétaire par adresse.
        for (a, k) in &ou {
            *octets.get_mut(k).expect("clé posée juste au-dessus") +=
                self.monde.grille.octets_de(*a);
            // Par RECHERCHE, pas par parcours : les lots de la scène entière
            // étaient visités pour en trouver quelques dizaines, à chaque
            // image — 0,4 ms à 264 Mo résidents, et ça grandissait avec elle.
            if let Some(l) = self.monde.maillages.lot(a) {
                // Les DEUX formes : le `Vec<Quad>` en mémoire vive et sa copie
                // packée dans l'arène. Ne compter que l'une sous-compterait le
                // maillage d'un tiers, sur la moitié la plus lourde d'une
                // région bâtie.
                *octets.get_mut(k).expect("clé posée juste au-dessus") +=
                    l.octets() + l.octets_vive();
            }
        }

        // 3. Les corrections, sans toucher à la récence.
        for c in touchees {
            let k = (c.niveau, c.x, c.z);
            let n = octets.get(&k).copied().unwrap_or(0);
            self.residence.update(
                &k,
                Resident {
                    cellule: c,
                    octets: n,
                },
            );
        }
    }

    /// Relit et remaille. **Depuis la copie de travail**, pas la source :
    /// c'est elle qui porte ce qu'on vient d'écrire.
    ///
    /// `bornes` est ce que l'opération a VRAIMENT écrit. Sans elles, on
    /// recharge tout ; avec, on ne relit et ne remaille que les sections
    /// touchées, **plus une case de débordement** — le mailleur travaille avec
    /// un padding, donc un bloc au bord d'une section change les faces
    /// visibles de la voisine.
    ///
    /// **Un état inconnu force le rechargement complet.** L'atlas ne monte que
    /// les textures des blocs PRÉSENTS : poser un bloc dont la scène n'avait
    /// jamais vu l'état lui donnerait une texture prise au hasard dans la
    /// table voisine. Ça arrive une fois par type de bloc et par séance, et
    /// c'est le seul moment où l'on paie le prix fort.
    pub fn remailler(&mut self, bornes: Option<tf_world::coords::BBox>) -> Result<(), String> {
        match bornes {
            None => {
                if self.staging.is_none() {
                    return Err("la fixture n'a pas de save derrière elle".into());
                }
                self.recharger()
            }
            Some(b) => self.remailler_zones(&[b]),
        }
    }

    /// **Relit et remaille des ZONES** — pas la boîte qui les contient.
    ///
    /// Un `//move` de deux cents blocs en diagonale écrit à ses deux bouts ;
    /// leur boîte commune contient tout ce qui est entre. Remaillée d'un
    /// bloc, elle coûtait 196 sections pour un build de 5 × 3 × 5 — et le
    /// compte grandit comme le CARRÉ de la distance, c'est-à-dire le
    /// rechargement de zone que ce dépôt s'interdit, arrivé par la porte des
    /// bornes. Même chose pour une mise à jour de composant sur des instances
    /// éparpillées.
    ///
    /// Chaque zone reçoit sa marge d'une case ; la lecture se fait région par
    /// région, et seuls les chunks visés y sont décompressés.
    pub fn remailler_zones(&mut self, zones: &[tf_world::coords::BBox]) -> Result<(), String> {
        if self.staging.is_none() {
            return Err("la fixture n'a pas de save derrière elle".into());
        }
        if zones.is_empty() {
            return Ok(());
        }
        // **Ce qui est parti au mailleur revient D'ABORD.** L'édition se
        // maille ici, sur ce fil ; un travail plus ancien appliqué après elle
        // remettrait l'ancien maillage par-dessus le neuf.
        self.attendre_maillage()?;
        let st = self.staging.as_ref().expect("vérifié juste au-dessus");
        let mut visees: Vec<tf_mesh::Adresse> = zones
            .iter()
            .flat_map(|b| {
                Grille::sections_touchees([b.min.x, b.min.y, b.min.z], [b.max.x, b.max.y, b.max.z])
            })
            .collect();
        visees.sort_unstable();
        visees.dedup();
        if visees.is_empty() {
            return Ok(());
        }
        // **Les voisines qui portent du FLUIDE**, arêtes et coins compris : la
        // surface d'un lac lit en diagonale. Elles se REMAILLENT sans se
        // relire — l'édition ne les a pas touchées, seule leur surface peut
        // changer. Là où il n'y a pas d'eau, la liste est vide et rien ne
        // coûte de plus.
        let mut fluides: Vec<tf_mesh::Adresse> = zones
            .iter()
            .flat_map(|b| {
                self.monde.grille.voisines_fluides(
                    [b.min.x, b.min.y, b.min.z],
                    [b.max.x, b.max.y, b.max.z],
                    &*self.monde.table,
                )
            })
            .filter(|a| visees.binary_search(a).is_err())
            .collect();
        fluides.sort_unstable();
        fluides.dedup();
        // **On relit ce que la scène PORTE, là où l'édition a eu lieu** : les
        // visées dont la cellule est résidente — la zone d'ouverture l'est
        // aussi, elle y est inscrite. La lecture était serrée sur la ZONE,
        // règle d'avant le streaming : toutes les visées étaient retirées,
        // seules celles de la zone relues, et éditer là où l'on avait volé
        // effaçait la cellule de la scène — un trou définitif, puisqu'elle
        // restait inscrite et que personne ne la redemandait.
        //
        // Ce qui n'est pas résident n'est pas relu : le poser ferait naître
        // des sections qu'aucune cellule ne porte, donc qu'aucune éviction
        // ne lâcherait. L'édition est dans la copie de travail ; elle
        // arrivera avec la cellule, le jour où la caméra la demandera.
        let presentes: std::collections::HashSet<tf_mesh::Adresse> =
            visees.iter().copied().filter(|a| self.porte(a)).collect();
        if presentes.is_empty() {
            return Ok(());
        }
        // Par RÉGION : une boîte par fichier, et seuls les chunks visés y sont
        // décompressés. Une boîte unique ouvrirait tous les fichiers entre les
        // deux bouts d'un déplacement.
        let mut par_region: std::collections::BTreeMap<(i32, i32), Vec<tf_mesh::Adresse>> =
            std::collections::BTreeMap::new();
        for a in &presentes {
            par_region
                .entry((a.0.div_euclid(32), a.1.div_euclid(32)))
                .or_default()
                .push(*a);
        }
        let colonnes: std::collections::HashSet<(i32, i32)> =
            presentes.iter().map(|a| (a.0, a.1)).collect();
        let t0 = std::time::Instant::now();
        let connus = self.monde.interner.len();
        let mut interner = std::mem::take(&mut self.monde.interner);
        let grille = &mut self.monde.grille;
        for a in &presentes {
            grille.retirer(*a);
        }
        self.chunks_relus = 0;
        for groupe in par_region.values() {
            let x0 = groupe.iter().map(|a| a.0).min().expect("non vide") * 16;
            let x1 = groupe.iter().map(|a| a.0).max().expect("non vide") * 16 + 15;
            let z0 = groupe.iter().map(|a| a.1).min().expect("non vide") * 16;
            let z1 = groupe.iter().map(|a| a.1).max().expect("non vide") * 16 + 15;
            let y0 = groupe.iter().map(|a| a.2 as i32).min().expect("non vide") * 16;
            let y1 = groupe.iter().map(|a| a.2 as i32).max().expect("non vide") * 16 + 15;
            let lu = tf_world::BBox::new(BlockPos::new(x0, y0, z0), BlockPos::new(x1, y1, z1));
            let bilan = tf_world::sections_de_si(
                st.as_ref(),
                &tf_world::Dimension::Overworld,
                tf_world::Folder::Region,
                &lu,
                |c| colonnes.contains(&(c.x, c.z)),
                &mut interner,
                |s| {
                    let y = s.section.y;
                    // La boîte lue peut déborder des présentes — deux
                    // sections en diagonale l'étirent sur des colonnes que la
                    // scène ne porte pas.
                    if !presentes.contains(&(s.chunk.x, s.chunk.z, y)) {
                        return;
                    }
                    if let Some(bi) = s.biomes {
                        grille.poser_biomes(s.chunk.x, s.chunk.z, y, bi);
                    }
                    grille.poser(s.chunk.x, s.chunk.z, s.section);
                },
            );
            self.chunks_relus += bilan.decompresses;
        }
        self.monde.interner = interner;
        phase("relecture", t0);
        // Le poids des cellules éditées change — leurs sections comme leur
        // maillage : `appliquer` les repèse. Sans cette repesée, la fenêtre
        // de résidence dériverait à chaque geste d'édition.
        visees.extend(fluides.into_iter().filter(|a| self.porte(a)));
        visees.sort_unstable();
        self.refaire(&visees, connus);
        Ok(())
    }

    /// La scène porte-t-elle cette section — c'est-à-dire sa cellule est-elle
    /// RÉSIDENTE, à l'un des deux niveaux ?
    fn porte(&self, a: &tf_mesh::Adresse) -> bool {
        [Niveau::Chunk, Niveau::Region].iter().any(|n| {
            self.residence
                .peek(&(*n, n.cellule_axe(a.0 * 16), n.cellule_axe(a.1 * 16)))
                .is_some()
        })
    }

    /// **Intègre une cellule que le chargeur vient de rendre.**
    ///
    /// C'est la jonction entre le fil et la scène, et elle n'existe qu'ici :
    /// écrite dans chaque appelant, elle se tromperait à trois endroits — la
    /// fusion des tables d'états, le retrait de ce qui n'existe plus, et la
    /// marge du remaillage.
    ///
    /// **La table d'états d'abord.** Un `StateId` n'a de sens que relativement
    /// à SON interner : ceux que le fil rend sont numérotés dans sa table à
    /// lui. On fusionne, on remappe les palettes, et alors seulement les
    /// identifiants veulent dire quelque chose ici. Sauter ce pas ferait
    /// prendre à chaque bloc l'état d'un autre, sans la moindre erreur.
    ///
    /// **Un LOT de cellules, pas une seule**, et c'est la mesure qui l'impose.
    ///
    /// Le remplacement de tranches recopie les deux arènes, donc son coût est
    /// en O(scène) quel que soit le nombre de cellules intégrées. Mesuré une
    /// par une sur du bâti : **médiane 23 ms, pire 84** — trois à dix fois le
    /// budget d'image, et ça EMPIRE à mesure que la scène grandit. Intégrer
    /// par lot amortit cette recopie sur tout le lot ; l'hôte passe ce que le
    /// fil lui a rendu dans l'image, et paie une recopie au lieu de N.
    ///
    /// C'est la même leçon que l'unité de LECTURE du chargeur, à l'autre bout
    /// de la chaîne : le coût fixe décide du grain, pas l'envie d'une API
    /// simple.
    ///
    /// Rend le nombre de sections posées.
    pub fn integrer(&mut self, lot: Vec<Arrivee>) -> Result<usize, String> {
        // **Ce que le mailleur a rendu passe d'abord**, dans l'ordre où c'est
        // parti : les arènes rattrapent ce que la grille porte depuis les
        // images précédentes.
        let echec = self.recolter();
        let posees = self.poser_et_mailler(lot);
        match echec {
            Some(e) => Err(e),
            None => Ok(posees),
        }
    }

    /// Pose les arrivées dans la grille, retire ce qui a été évincé, et
    /// envoie le remaillage au fil de maillage. Rend le nombre de sections
    /// posées.
    fn poser_et_mailler(&mut self, lot: Vec<Arrivee>) -> usize {
        // Rien à poser, rien à dégager, et rien au-dessus du budget : il n'y a
        // rien à remailler.
        if lot.is_empty()
            && self.a_degager.is_empty()
            && self.residence.used() <= self.residence.budget()
        {
            return 0;
        }
        let connus = self.monde.interner.len();
        let mut posees = 0;
        let mut visees: Vec<tf_mesh::Adresse> = Vec::new();
        let mut arrivees: Vec<tf_world::Cellule> = Vec::new();

        // **Ce que l'appel précédent a évincé part d'ABORD**, et dans le même
        // remaillage que ce qui arrive. C'est tout l'intérêt du report : une
        // seule recopie d'arène par appel au lieu de deux.
        //
        // La marge vaut pour un RETRAIT autant que pour une pose : retirer une
        // cellule découvre les faces de ses voisines, et sans le débordement
        // d'une case il resterait un mur de faces fantômes le long de chaque
        // frontière dégagée.
        //
        // Le `trim` vient AVANT le dégagement, donc ce qu'il évince part dans
        // le même remaillage. C'est ce qui fait qu'un budget qu'on RESSERRE
        // prend effet : sans lui, l'éviction n'aurait lieu qu'à la prochaine
        // arrivée, et une caméra immobile garderait indéfiniment ce qu'on
        // vient de lui interdire. Il décide sur les poids du dernier appel,
        // qui sont justes — la correction, elle, n'a lieu qu'après le
        // maillage.
        let t0 = std::time::Instant::now();
        let coupes = self.residence.trim();
        self.deborde = coupes.over_budget;
        self.a_degager
            .extend(coupes.items.into_iter().map(|(_, r)| r.cellule));
        for c in std::mem::take(&mut self.a_degager) {
            self.degagees += 1;
            // Ce que la cellule touchait, lu AVANT de la retirer : une
            // voisine ne change que si la couche qui la bordait avait
            // quelque chose d'opaque.
            visees.extend(self.touchees(&c.boite));
            for a in adresses_de(&c) {
                self.monde.grille.retirer(a);
            }
        }
        let mut boites = Vec::new();

        for Arrivee {
            cellule,
            mut sections,
            interner: local,
        } in lot
        {
            // **La table d'états d'abord.** Un `StateId` n'a de sens que
            // relativement à SON interner : ceux que le fil rend sont
            // numérotés dans sa table à lui. On fusionne, on remappe, et
            // alors seulement les identifiants veulent dire quelque chose
            // ici. Sauter ce pas ferait prendre à chaque bloc l'état d'un
            // autre, sans la moindre erreur.
            //
            // La correspondance se calcule UNE fois par cellule : c'est ce
            // que `merge_from` est fait pour, mesuré à 1,06 ms par région
            // pleine, soit 3,9 % du décodage.
            let corr = self.monde.interner.merge_from(&local);
            for s in &mut sections {
                Interner::remap_palette(&corr, &mut s.section.palette);
                if let Some(b) = s.biomes.as_mut() {
                    Interner::remap_palette(&corr, b);
                }
            }

            // **On retire ce que la cellule portait AVANT de poser.** Une
            // section que la save n'a plus ne revient pas du chargement :
            // sans ce retrait son ancien contenu resterait, et les blocs
            // effacés resteraient à l'écran. Contrairement au cas de
            // `remailler`, celui-ci est RÉEL — une cellule évincée puis
            // rechargée peut avoir changé entre-temps.
            //
            // Les adresses se DÉDUISENT de la cellule. Le balayage qui était
            // écrit ici allouait et triait la grille entière par cellule
            // intégrée — O(scène × cellules) — et filtrait sur `a.0 ==
            // cellule.x`, ce qui n'est vrai qu'au niveau CHUNK : d'une cellule
            // de RÉGION il n'aurait retiré qu'un millième des sections.
            visees.extend(self.touchees(&cellule.boite));
            for a in adresses_de(&cellule) {
                self.monde.grille.retirer(a);
            }

            posees += sections.len();
            for s in sections {
                let y = s.section.y;
                if let Some(b) = s.biomes {
                    self.monde.grille.poser_biomes(s.chunk.x, s.chunk.z, y, b);
                }
                self.monde.grille.poser(s.chunk.x, s.chunk.z, s.section);
            }

            boites.push(cellule.boite);
            arrivees.push(cellule);
        }
        // **Les visées DÉBORDENT de la cellule — là où elle touche.** Poser
        // une cellule change les faces visibles de ses VOISINES : sans la
        // marge, un mur de faces fantômes resterait le long de chaque
        // frontière. Mais une voisine ne lit d'elle que l'opacité de la couche
        // qui la borde : une couche sans rien d'opaque, avant comme après,
        // ne lui change rien (`touchees_par_le_contenu`). La croix entière
        // remaillait quatre colonnes voisines par cellule quoi qu'elle porte.
        //
        // Les états neufs entrent dans la table AVANT ce relevé : un état
        // qu'elle ne connaît pas se lit « pas opaque », et la voisine qu'il
        // bouche garderait son mur de faces.
        if self.monde.interner.len() > connus {
            self.etendre_atlas(connus);
        }
        for b in &boites {
            visees.extend(self.touchees(b));
        }
        // Deux cellules voisines partagent leur marge : sans dédoublonnage, la
        // section frontière serait maillée deux fois et `Chantier::remplacer`
        // en garderait deux lots.
        visees.sort_unstable();
        visees.dedup();
        phase("poser    ", t0);
        // **Inscrites maintenant, repesées au retour du maillage.** La
        // demande ne doit pas redemander ce qui se maille, et le budget doit
        // compter ce qui est déjà dans la grille.
        self.inscrire(&arrivees);
        self.soumettre(visees);
        posees
    }

    /// **Le remaillage SYNCHRONE d'une édition** : accueillir les états
    /// neufs, remailler les visées sur ce fil, et appliquer.
    ///
    /// Une édition attend son résultat — on la voit tout de suite, et elle ne
    /// porte que quelques sections. C'est l'hôte qui a d'abord vidé l'atelier
    /// (`attendre_maillage`) : un vieux travail appliqué APRÈS l'édition
    /// remettrait l'ancien maillage par-dessus.
    ///
    /// `connus` est la taille de la table d'états AVANT l'arrivée : ce qui est
    /// au-delà est neuf et n'a pas encore de texture.
    fn refaire(&mut self, visees: &[tf_mesh::Adresse], connus: usize) {
        self.sections_remaillees = visees.len();
        // **Un état jamais vu ÉTEND l'atlas ; il ne recharge pas la zone.**
        //
        // C'était la dernière porte vers le chemin complet, et elle s'ouvrait
        // au geste le plus banal d'un éditeur : prendre un bloc dans la
        // palette et le poser. Mesuré sur une zone de 64 chunks, poser un bloc
        // connu coûtait 0,7 ms et poser un bloc NEUF 22,3 — × 33 — et ce coût
        // est en O(zone), donc 867 ms sur une région bâtie.
        if self.monde.interner.len() > connus {
            self.etendre_atlas(connus);
        }
        let t1 = std::time::Instant::now();
        let neufs = self
            .monde
            .grille
            .mailler_ces_parallele(&*self.monde.table, visees);
        phase("mailler  ", t1);
        self.appliquer(visees.to_vec(), neufs);
    }

    /// **Envoie le remaillage des visées au fil de maillage**, avec un
    /// extrait de la grille telle qu'elle est maintenant.
    fn soumettre(&mut self, visees: Vec<tf_mesh::Adresse>) {
        self.sections_remaillees = visees.len();
        let id = self.atelier.prochain;
        self.atelier.prochain += 1;
        let t = std::time::Instant::now();
        let extrait = self.monde.grille.extrait(&visees);
        phase("extraire ", t);
        let table = std::sync::Arc::clone(&self.monde.table);
        let envoi = self.atelier.envoi.clone();
        let retard = self.atelier.retard.take();
        reserve_de_maillage().spawn(move || {
            if let Some(d) = retard {
                std::thread::sleep(d);
            }
            let t = std::time::Instant::now();
            // Un mailleur qui panique ne doit pas bloquer l'ordre : le
            // travail revient VIDE, et l'hôte le dit.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                extrait.mailler_ces_parallele(&*table, &visees)
            }));
            let (chantier, panique) = match r {
                Ok(c) => (c, false),
                Err(_) => (tf_mesh::Chantier::default(), true),
            };
            // L'hôte a pu fermer entre-temps : personne n'attend plus.
            let _ = envoi.send(Fini {
                id,
                visees,
                chantier,
                duree: t.elapsed(),
                panique,
            });
        });
    }

    /// **Applique ce que le mailleur a rendu**, dans l'ordre de départ, sans
    /// attendre ce qui n'est pas revenu. Rend l'échec d'un travail, s'il y en
    /// a eu un.
    fn recolter(&mut self) -> Option<String> {
        while let Ok(f) = self.atelier.retour.try_recv() {
            self.atelier.ranger(f);
        }
        self.appliquer_dans_l_ordre()
    }

    fn appliquer_dans_l_ordre(&mut self) -> Option<String> {
        let mut echec = None;
        while let Some(f) = self.atelier.prets.remove(&self.atelier.attendu) {
            self.atelier.attendu += 1;
            phase_texte(&format!(
                "mailler (fil) : {:.1} ms",
                f.duree.as_secs_f64() * 1000.0
            ));
            if f.panique {
                echec = Some(format!(
                    "le maillage de {} section(s) a échoué : elles ne sont pas dessinées",
                    f.visees.len()
                ));
            }
            self.appliquer(f.visees, f.chantier);
        }
        echec
    }

    /// **Attend que tout ce qui est parti au mailleur soit revenu**, et
    /// l'applique. Pour ce qui doit voir la scène À JOUR : une édition, qui
    /// passerait sinon sous un vieux travail, et les tests.
    pub fn attendre_maillage(&mut self) -> Result<(), String> {
        let mut echec = self.recolter();
        while self.atelier.en_vol() > 0 {
            // Un délai, pas une attente sans fin : un fil de maillage perdu
            // ne doit pas figer l'éditeur sans rien dire.
            match self
                .atelier
                .retour
                .recv_timeout(std::time::Duration::from_secs(120))
            {
                Ok(f) => self.atelier.ranger(f),
                Err(_) => return Err("le maillage ne revient pas".into()),
            }
            if let Some(e) = self.appliquer_dans_l_ordre() {
                echec = Some(e);
            }
        }
        match echec {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Travaux partis au mailleur et pas encore appliqués.
    pub fn maillages_en_vol(&self) -> usize {
        self.atelier.en_vol()
    }

    /// Fait attendre le PROCHAIN travail de maillage avant de commencer.
    /// Pour les tests : c'est ce qui fait revenir un travail après un plus
    /// récent, donc ce qui rend l'ordre d'application vérifiable.
    #[doc(hidden)]
    pub fn retarder_le_prochain_maillage(&mut self, d: std::time::Duration) {
        self.atelier.retard = Some(d);
    }

    /// **Le maillage de la scène est-il celui de sa grille ?** Remaille
    /// tout et compare, lot par lot. Coûteux — pour les tests, qui ne peuvent
    /// pas deviner quel travail aurait dû gagner.
    #[doc(hidden)]
    pub fn maillage_juste(&self) -> Result<(), String> {
        let mut complet = self.monde.grille.mailler(&*self.monde.table);
        complet.trier();
        let tenus: Vec<&tf_mesh::Lot> = self.monde.maillages.lots().collect();
        if tenus.len() != complet.lots.len() {
            return Err(format!(
                "{} lots tenus pour {} dans la grille",
                tenus.len(),
                complet.lots.len()
            ));
        }
        for (a, b) in tenus.iter().zip(complet.lots.iter()) {
            if a.adresse != b.adresse
                || a.quads.quads != b.quads.quads
                || a.poses.poses != b.poses.poses
                || a.fluides != b.fluides
            {
                return Err(format!(
                    "la section {:?} ne porte pas le maillage de son contenu",
                    b.adresse
                ));
            }
        }
        Ok(())
    }

    /// Travaux de maillage appliqués depuis l'ouverture. Quand il bouge, les
    /// arènes ont changé : c'est ce qui dit à l'hôte de regarnir son GPU.
    pub fn maillages_appliques(&self) -> u64 {
        self.atelier.appliques
    }

    /// **Remplace les tranches des visées** dans les deux arènes et dans le
    /// maillage de la scène, puis repèse ce qui a changé.
    ///
    /// Écrite UNE fois et partagée par le maillage hors fil et celui d'une
    /// édition. Ce dépôt a payé quatre fois le piège des deux implémentations
    /// d'une même règle, et celle-ci en porte trois d'un coup — l'ordre des
    /// tranches, la somme préfixe des poses, la pesée.
    fn appliquer(&mut self, visees: Vec<tf_mesh::Adresse>, neufs: tf_mesh::Chantier) {
        let t2 = std::time::Instant::now();
        // **Les arènes reçoivent les lots NEUFS, pas le chantier.** Elles
        // rangent chaque section à une place stable et ne réécrivent que les
        // visées.
        self.monde.arene.remplacer(
            &visees,
            &neufs.lots,
            &apparence(
                &self.monde.habillage,
                &self.monde.interner,
                &self.assets.climat,
            ),
        );
        phase("quads    ", t2);
        let t3 = std::time::Instant::now();
        self.monde.modeles.remplacer(
            self.monde.arene.emplacements(),
            &visees,
            &neufs.lots,
            &modele_de(
                &self.monde.table,
                &self.monde.habillage,
                &self.monde.interner,
                &self.assets.climat,
            ),
        );
        phase("modèles  ", t3);
        // Les fluides APRÈS les quads : c'est l'arène des quads qui attribue
        // les emplacements qu'elle lit.
        self.monde.fluides.remplacer(
            self.monde.arene.emplacements(),
            &visees,
            &neufs.lots,
            &apparence_fluide(
                &self.monde.atlas,
                &self.monde.interner,
                &self.assets.climat,
                &self.assets.teintes,
            ),
        );
        let t1b = std::time::Instant::now();
        self.monde.maillages.remplacer(&visees, neufs);
        phase("chantier ", t1b);
        self.monde.quads = self.monde.maillages.quads();
        self.monde.poses = self.monde.maillages.poses();
        self.monde.faces_fluides = self.monde.maillages.fluides();
        // **La pesée vient APRÈS le maillage** — le poids ne se connaît
        // qu'alors — et l'éviction qu'elle déclenche part au prochain appel :
        // voir `a_degager`.
        let t = std::time::Instant::now();
        self.repeser(&visees);
        phase("peser    ", t);
        self.atelier.appliques += 1;
    }

    /// Ce qu'un changement du contenu de la boîte oblige à remailler, d'après
    /// ce que la grille porte MAINTENANT — voir
    /// `Grille::touchees_par_le_contenu`, à appeler avant et après.
    fn touchees(&self, b: &tf_world::BBox) -> Vec<tf_mesh::Adresse> {
        self.monde.grille.touchees_par_le_contenu(
            [b.min.x, b.min.y, b.min.z],
            [b.max.x, b.max.y, b.max.z],
            &*self.monde.table,
        )
    }

    /// **Accueille les états découverts depuis `connus`**, sans rien rebâtir.
    ///
    /// Toujours possible : une texture neuve plus grande que le côté du
    /// tableau le fait grandir sur place (`Atlas::etendre`). Ce cas
    /// RECHARGEAIT la zone, et sous le streaming il rechargeait en boucle —
    /// voir `une_texture_plus_grande_qui_arrive_en_volant_ne_recharge_pas`.
    fn etendre_atlas(&mut self, connus: usize) {
        let neuves: Vec<String> = (connus..self.monde.interner.len())
            .map(|i| {
                self.monde
                    .interner
                    .resolve(i as StateId)
                    .unwrap_or("minecraft:air")
                    .to_string()
            })
            .collect();
        let voulues = tf_assets::textures_des_etats(&self.assets.cat, neuves.iter().cloned());
        let ajout = self.monde.atlas.etendre(&self.assets.src, voulues, &|n| {
            self.assets.disposition.chemins_texture(n)
        });
        if let Some((avant, apres)) = ajout.agrandi {
            phase_texte(&format!("atlas agrandi : {avant} → {apres} px"));
        }
        // La table et l'habillage se prolongent par les états neufs, DANS
        // l'ordre d'internement : c'est ce qui garde `StateId` valide comme
        // indice des deux.
        tf_assets::catalogue::prolonger_rendu(
            &self.assets.cat,
            &self.monde.atlas,
            &self.assets.teintes,
            neuves.into_iter(),
            &|n| self.assets.translucides.contains(n),
            // Recopiée seulement si un travail de maillage la tient encore.
            std::sync::Arc::make_mut(&mut self.monde.table),
            &mut self.monde.habillage,
        );
        debug_assert_eq!(
            self.monde.habillage.len(),
            self.monde.interner.len(),
            "l'habillage est indexé par StateId : il doit couvrir tous les états"
        );
    }

    /// Tout relire et tout remailler — y compris l'atlas.
    ///
    /// **Le chemin coûteux, et il se COMPTE** (`rechargements`). Il paie la
    /// ZONE, pas ce qui a changé : sur une région bâtie, 867 ms contre
    /// quelques millisecondes pour un remaillage incrémental. Tout appel
    /// après une édition ordinaire est un bug, et un test le vérifie.
    fn recharger(&mut self) -> Result<(), String> {
        let st = self
            .staging
            .as_ref()
            .expect("un monde éditable a un staging");
        let monde = charger_monde(
            &self.assets,
            Ou::Source(st.as_ref(), self.zone, self.nom.clone()),
        )?;
        self.repartir(monde);
        Ok(())
    }

    /// **Ouvre un AUTRE monde dans la même fenêtre** — sur sa copie de
    /// travail, avec les mêmes assets, ou d'autres quand le monde vient d'une
    /// autre installation.
    ///
    /// Le monde neuf se charge AVANT que quoi que ce soit ne change : s'il ne
    /// se charge pas, l'ancien reste affiché et éditable, et l'erreur remonte.
    /// Un échec qui laisserait une fenêtre sans monde obligerait à relancer.
    pub fn changer_de_monde(
        &mut self,
        staging: std::sync::Arc<tf_world::Staging<tf_world::FsSource, tf_world::FsSource>>,
        nom: &str,
        zone: [i32; 4],
        assets: Option<Assets>,
    ) -> Result<(), String> {
        let monde = charger_monde(
            assets.as_ref().unwrap_or(&self.assets),
            Ou::Source(staging.as_ref(), zone, nom.to_string()),
        )?;
        if let Some(a) = assets {
            self.assets = a;
        }
        // La copie jetable de l'ancien monde part avec lui ; celle d'une
        // séance, elle, appartient à la séance (`couche` vaut alors `None`).
        if let Some(c) = self.couche.take() {
            let _ = std::fs::remove_dir_all(c);
        }
        self.staging = Some(staging);
        self.nom = nom.to_string();
        self.zone = zone;
        self.repartir(monde);
        Ok(())
    }

    /// Repart d'un monde fraîchement chargé : tout ce qui décrivait l'ancien
    /// est oublié.
    fn repartir(&mut self, monde: Monde) {
        self.rechargements += 1;
        // Ce qui est parti au mailleur maillait le monde qu'on remplace : il
        // est oublié, et jeté à son retour.
        self.atelier.oublier();
        self.monde = monde;
        // Un rechargement refait TOUT : c'est ce que le compteur doit dire.
        self.sections_remaillees = self.monde.grille.len();
        // **La fenêtre de résidence repart de zéro avec lui.** `recharger`
        // remplace le monde par la seule ZONE : les cellules streamées ne sont
        // plus là, et les laisser inscrites ferait évincer des sections qui
        // n'existent plus tout en comptant des octets que personne ne porte.
        let budget = self.residence.budget();
        self.residence = tf_world::Residency::new(budget);
        self.a_degager.clear();
        // Les épingles portaient sur des cellules qui n'existent plus. Les
        // garder ferait épingler, à la prochaine arrivée, des clés que la
        // caméra ne demande peut-être plus.
        self.protegees.clear();
        self.deborde = false;
        self.inscrire_la_zone();
    }

    /// Le monde est-il éditable ? La fixture ne l'est pas, et l'interface doit
    /// le DIRE plutôt que de griser un bouton sans raison.
    pub fn editable(&self) -> bool {
        self.staging.is_some()
    }
}

impl Drop for Ouvert {
    fn drop(&mut self) {
        // La copie de travail est jetable par construction : la save n'a pas
        // été touchée. La laisser derrière remplirait le disque d'un
        // utilisateur qui ouvre dix mondes.
        if let Some(c) = &self.couche {
            let _ = std::fs::remove_dir_all(c);
        }
    }
}

/// Depuis quand une copie de travail abandonnée peut être effacée.
///
/// Généreux exprès. Le risque de ce balayage n'est PAS de perdre une save —
/// la source n'est jamais touchée — mais de jeter la copie de travail d'une
/// séance encore ouverte, donc les opérations non écrites. Vingt-quatre heures
/// veulent dire qu'il faudrait laisser l'application ouverte un jour entier
/// SANS une seule édition pour que ça arrive — à condition de mesurer l'âge
/// là où une édition se voit, ce que fait [`plus_recente`].
const AGE_ABANDON: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Combien d'entrées le balayage consent à regarder, en tout.
///
/// Un budget, pas une limite de profondeur : une copie de travail, c'est
/// `level.dat` et les régions matérialisées, donc quelques dizaines
/// d'entrées. Le budget est là pour qu'un dossier temporaire inattendu ne
/// puisse pas retarder l'ouverture d'un monde, jamais pour tronquer un cas
/// normal. Épuisé, on garde le dossier (voir [`plus_recente`]).
const BUDGET_BALAYAGE: u32 = 10_000;

/// **La date la plus récente de l'arborescence** — surtout pas celle du
/// dossier racine.
///
/// Mesuré : réécrire `region/r.0.0.mca` ne change NI la date du dossier
/// racine, NI celle de `region/`. Un dossier ne voit passer que les créations
/// et les suppressions d'entrées ; une édition qui réécrit une région DÉJÀ
/// matérialisée ne touche que le fichier. Se fier à la date de la racine
/// reviendrait donc à effacer la copie de travail d'une séance ouverte depuis
/// un jour et toujours en train d'éditer — c'est-à-dire ses opérations non
/// écrites, le seul endroit du programme où elles existent.
///
/// Rend `None` quand rien n'est lisible ou que le budget est épuisé.
/// L'appelant traite `None` comme « pas vieux » : dans le doute, on garde.
fn plus_recente(dir: &std::path::Path, reste: &mut u32) -> Option<std::time::SystemTime> {
    let entrees = std::fs::read_dir(dir).ok()?;
    let mut max = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    for e in entrees.flatten() {
        if *reste == 0 {
            return None;
        }
        *reste -= 1;
        let chemin = e.path();
        let date = if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            plus_recente(&chemin, reste)?
        } else {
            e.metadata().and_then(|m| m.modified()).ok()?
        };
        if max.is_none_or(|m| date > m) {
            max = Some(date);
        }
    }
    max
}

/// **Efface les copies de travail qu'un arrêt brutal a laissées.**
///
/// Une copie de travail se supprime à la fermeture (`Drop`), mais un `kill`,
/// une panne de courant ou un plantage la laissent derrière. Elles ne se
/// voient pas — elles vivent dans le dossier temporaire — et elles pèsent ce
/// que pèsent les régions qu'on a éditées : des mégaoctets par séance, sans
/// fin. Mesuré après une séance de développement : dix-sept mégaoctets en
/// dix-sept dossiers.
///
/// **On ne touche qu'à ce qui porte notre préfixe et qui est VIEUX.** Un
/// processus vivant n'est pas détectable de façon portable — c'est la même
/// limite que `session.lock` de Minecraft, qui n'est consultable que sous
/// Windows — donc on se fie à l'âge plutôt que d'affirmer qu'un dossier est
/// abandonné. Et « vieux » se mesure sur le fichier le plus récent de
/// l'arborescence ([`plus_recente`]), pas sur le dossier racine, dont la date
/// ne bouge plus une fois la copie faite.
///
/// Rend le nombre de dossiers effacés. Une erreur ne remonte pas : ne pas
/// pouvoir faire le ménage n'est pas une raison de refuser d'ouvrir un monde.
pub fn balayer_les_abandons() -> usize {
    let base = std::env::temp_dir();
    let Ok(entrees) = std::fs::read_dir(&base) else {
        return 0;
    };
    let maintenant = std::time::SystemTime::now();
    let mut budget = BUDGET_BALAYAGE;
    let mut n = 0;
    for e in entrees.flatten() {
        let nom = e.file_name();
        let Some(nom) = nom.to_str() else { continue };
        if !nom.starts_with("titiforge-") {
            continue;
        }
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let vieux = plus_recente(&e.path(), &mut budget)
            .and_then(|t| maintenant.duration_since(t).ok())
            .map(|d| d > AGE_ABANDON)
            .unwrap_or(false);
        if vieux && std::fs::remove_dir_all(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

/// **Ce que chaque phase du remaillage coûte**, quand on le demande
/// (`TF_PHASES=1`).
///
/// Ce n'est pas du débogage oublié : découper une chaîne AVANT de choisir quoi
/// accélérer est la seule façon de ne pas travailler pour rien, et ce dépôt l'a
/// payé deux fois. Ici, la découpe a dit que le remaillage « incrémental » que
/// je venais d'écrire passait 18 ms sur 18,3 à RELIRE — le maillage optimisé
/// pesait 0,2. La ligne reste pour que la prochaine mesure soit une commande et
/// pas une réécriture.
pub fn phase(quoi: &str, depuis: std::time::Instant) {
    phase_texte(&format!(
        "{quoi} : {:.1} ms",
        depuis.elapsed().as_secs_f64() * 1000.0
    ));
}

/// Une ligne de la même découpe, qui n'est pas un temps.
pub fn phase_texte(quoi: &str) {
    if std::env::var_os("TF_PHASES").is_some() {
        eprintln!("  {quoi}");
    }
}

/// Le quadrillage à dessiner, depuis l'état et le point regardé.
///
/// Les chunks D'ABORD : les `.mca` passent par-dessus et restent lisibles là
/// où les deux se superposent. L'inverse noierait la frontière de fichier dans
/// le quadrillage fin.
pub fn quadrillage(q: &Quadrillage, centre: BlockPos, y: (i32, i32)) -> Lignes {
    let mut l = Lignes::new();
    let coins = |c: &tf_world::decoupe::Cellule| {
        let b = c.boite;
        (
            [b.min.x as f32, b.min.y as f32, b.min.z as f32],
            [
                b.max.x as f32 + 1.0,
                b.max.y as f32 + 1.0,
                b.max.z as f32 + 1.0,
            ],
        )
    };
    if let Some(r) = q.chunks {
        for c in cellules_autour(centre, r, Niveau::Chunk, y) {
            let (a, b) = coins(&c);
            // La parité du .MCA, pas celle du chunk : c'est elle qui fait voir
            // à quel fichier appartient ce qu'on regarde.
            let t = if (c.region.x.rem_euclid(2) ^ c.region.z.rem_euclid(2)) == 0 {
                tf_render::rgba(90, 170, 255, 110)
            } else {
                tf_render::rgba(255, 190, 90, 110)
            };
            l.contour(a, b, t);
        }
    }
    if let Some(r) = q.mca {
        for c in cellules_autour(centre, r, Niveau::Region, y) {
            let (a, b) = coins(&c);
            l.contour(a, b, tf_render::rgba(255, 90, 90, 230));
        }
    }
    l
}

/// Le demi-côté, en blocs, de la grille FINE du plan de référence — une
/// ligne par bloc. Plus loin, un bloc fait moins d'un pixel et la grille
/// deviendrait un aplat moiré.
pub const PLAN_FIN: i32 = 32;
/// Le demi-côté, en CHUNKS, de la grille des chunks sur le plan.
pub const PLAN_CHUNKS: i32 = 8;

/// **Le plan de référence** `y = h`, quadrillé autour de la colonne
/// `centre` : une ligne pâle par bloc tout près, une plus vive par chunk plus
/// loin — les chunks sont ce qu'une opération crée dans le vide.
///
/// Dessiné un CHEVEU au-dessus du plan : pile dessus, la ligne se battrait
/// avec la face supérieure d'un bloc posé en `h − 1`. Un bloc posé SUR le plan
/// (en `h`) la cache, puisqu'elle passe en lui.
pub fn grille_du_plan(h: i32, centre: [i32; 2]) -> Lignes {
    const CHEVEU: f32 = 0.01;
    let mut l = Lignes::new();
    let y = h as f32 + CHEVEU;
    let fine = tf_render::rgba(200, 210, 230, 40);
    let vive = tf_render::rgba(200, 210, 230, 130);
    // Les chunks : alignés sur les multiples de 16, quelle que soit la
    // colonne regardée — une grille qui glisserait avec la caméra ne dirait
    // plus où sont les frontières.
    let (cx, cz) = (
        tf_world::floor_div(centre[0], 16),
        tf_world::floor_div(centre[1], 16),
    );
    let (x0, x1) = ((cx - PLAN_CHUNKS) * 16, (cx + PLAN_CHUNKS + 1) * 16);
    let (z0, z1) = ((cz - PLAN_CHUNKS) * 16, (cz + PLAN_CHUNKS + 1) * 16);
    for k in 0..=(2 * PLAN_CHUNKS + 1) {
        let x = (x0 + k * 16) as f32;
        l.segment([x, y, z0 as f32], [x, y, z1 as f32], vive);
        let z = (z0 + k * 16) as f32;
        l.segment([x0 as f32, y, z], [x1 as f32, y, z], vive);
    }
    // Les blocs, sauf là où passe déjà une ligne de chunk.
    let (a0, a1) = (centre[0] - PLAN_FIN, centre[0] + PLAN_FIN);
    let (b0, b1) = (centre[1] - PLAN_FIN, centre[1] + PLAN_FIN);
    for x in a0..=a1 {
        if x.rem_euclid(16) != 0 {
            l.segment([x as f32, y, b0 as f32], [x as f32, y, b1 as f32], fine);
        }
    }
    for z in b0..=b1 {
        if z.rem_euclid(16) != 0 {
            l.segment([a0 as f32, y, z as f32], [a1 as f32, y, z as f32], fine);
        }
    }
    l
}

/// **Les boîtes des instances de composants** de la dimension regardée :
/// violettes, plus vives pour celles de la définition choisie — ce qu'une
/// mise à jour réestamperait —, blanche pour celle que le curseur désigne.
///
/// Une instance ne se voit pas autrement : ses blocs sont des blocs. Sans son
/// contour, rien ne dit qu'une fenêtre est l'une des vingt et pas une copie
/// détachée.
pub fn contours_composants(
    p: &tf_ops::composant::Projet,
    choisie: Option<u64>,
    visee: Option<u64>,
) -> Lignes {
    let mut l = Lignes::new();
    for i in p
        .instances
        .iter()
        .filter(|i| i.dim == crate::etat::DIMENSION_VUE)
    {
        let Some(b) = p.boite(i) else { continue };
        let (min, max) = b.coins();
        let couleur = if Some(i.id) == visee {
            tf_render::rgba(255, 255, 255, 255)
        } else if Some(i.definition) == choisie {
            tf_render::rgba(205, 150, 255, 255)
        } else {
            tf_render::rgba(150, 110, 220, 150)
        };
        l.contour(min, max, couleur);
    }
    l
}

/// Le bleu de l'élément CHOISI — celui de Revit pour ce qu'on a sélectionné :
/// ni le vert de la sélection de cases, ni le violet des instances.
pub const BLEU_ELEMENT_CHOISI: (u8, u8, u8) = (96, 170, 255);

/// L'ambre de ce qui n'est pas encore posé : l'arrivée d'une pose, l'élément
/// choisi tel que ses champs le feraient.
pub const AMBRE_EN_ATTENTE: (u8, u8, u8) = (255, 196, 64);

/// **L'élément choisi** : sa boîte telle que le document la porte, en bleu ;
/// et, quand des champs attendent, celle qu'« Appliquer » lui donnerait, en
/// ambre — on voit où il irait avant de l'envoyer. Rien d'autre à relire :
/// les deux viennent de l'emprise du moteur (`Document::emprise`), celle
/// qui borne ce qu'une modification réécrit.
pub fn contour_de_l_element_choisi(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    let Some(ch) = &e.element_choisi else {
        return l;
    };
    let mut boite = |b: tf_world::coords::BBox, (r, g, bl): (u8, u8, u8)| {
        let (min, max) = b.coins();
        l.contour(min, max, tf_render::rgba(r, g, bl, 255));
    };
    if let Some(b) = e.elements.doc.emprise(ch.vu()) {
        boite(b, BLEU_ELEMENT_CHOISI);
    }
    if let Some(b) = e.emprise_en_attente() {
        boite(b, AMBRE_EN_ATTENTE);
    }
    l
}

/// **Où la pose irait** — le presse-papiers ou le composant choisi, sur la
/// case visée — en ambre : ni le vert de la sélection, ni le violet des
/// instances. Poser par le coin sans le voir, c'était recommencer sa pose à
/// chaque fois qu'on l'avait manquée d'un bloc.
pub fn contour_d_arrivee(b: Option<tf_world::coords::BBox>) -> Lignes {
    let mut l = Lignes::new();
    if let Some(b) = b {
        let (min, max) = b.coins();
        let (r, g, bl) = AMBRE_EN_ATTENTE;
        l.contour(min, max, tf_render::rgba(r, g, bl, 255));
    }
    l
}

/// **Le repère du TAMPON** : le « L » posé sur le dessus de sa boîte
/// (`tampon::repere`) — les axes PROPRES du plan, comme SketchUp dessine
/// ceux d'un composant : le bras long en rouge, le x du plan, le court en
/// bleu, son z (`COULEURS_D_AXE`). Un arbre carré a la même boîte dans ses
/// quatre quarts de tour : sans lui, l'aperçu ne dirait pas COMMENT le plan
/// arrive, seulement où. Il était d'abord dans l'ambre du contour, et la
/// première capture ne le montrait pas : vu de biais, il se confondait avec
/// les arêtes du dessus.
pub fn repere_du_tampon(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    if e.outil != crate::etat::Outil::Tampon {
        return l;
    }
    if let Ok(p) = e.pose_du_tampon() {
        if let Some([coin, long, court]) = crate::tampon::repere(p.boite, p.taille, p.transfo) {
            let couleur = |(r, g, b): (u8, u8, u8)| tf_render::rgba(r, g, b, 255);
            l.segment(coin, long, couleur(COULEURS_D_AXE[0]));
            l.segment(coin, court, couleur(COULEURS_D_AXE[2]));
        }
    }
    l
}

/// **Le bloc sous le curseur**, en blanc — le blanc de ce que le curseur
/// désigne, comme l'instance visée.
///
/// Sans lui, rien ne montrait où l'on vise : le réticule du centre de l'écran
/// était le seul repère, et il ne disait plus rien une fois la visée passée
/// sous la souris. Le contour déborde d'un cheveu du bloc : posé pile sur ses
/// arêtes, il se confondrait avec celui d'une sélection qui s'arrête là.
pub fn contour_vise(case: Option<BlockPos>) -> Lignes {
    let mut l = Lignes::new();
    if let Some(c) = case {
        const MARGE: f32 = 0.02;
        let min = [c.x as f32 - MARGE, c.y as f32 - MARGE, c.z as f32 - MARGE];
        let max = [
            c.x as f32 + 1.0 + MARGE,
            c.y as f32 + 1.0 + MARGE,
            c.z as f32 + 1.0 + MARGE,
        ];
        l.contour(min, max, tf_render::rgba(255, 255, 255, 230));
    }
    l
}

/// Le rouge d'une fuite — celui de l'extrusion qui recule : ce qui ne
/// tiendra pas.
pub const ROUGE_FUITE: (u8, u8, u8) = (255, 90, 90);

/// **Le pot de peinture dans la vue** : la PORTÉE sous le curseur, pâle —
/// ce que le clic lirait —, et la case par où le dernier remplissage est
/// SORTI, en rouge, avec un trait qui part vers le dehors : c'est elle
/// qu'on va boucher, et un message seul ne dit pas où elle est.
pub fn portee_et_fuite(
    portee: Option<tf_world::coords::BBox>,
    fuite: Option<tf_ops::remplissage::Sortie>,
) -> Lignes {
    let mut l = Lignes::new();
    if let Some(b) = portee {
        let (min, max) = b.coins();
        l.contour(min, max, tf_render::rgba(245, 245, 245, 70));
    }
    if let Some(f) = fuite {
        let (r, g, bl) = ROUGE_FUITE;
        let rouge = tf_render::rgba(r, g, bl, 255);
        const MARGE: f32 = 0.06;
        let c = f.case;
        let min = [c.x as f32 - MARGE, c.y as f32 - MARGE, c.z as f32 - MARGE];
        let max = [
            c.x as f32 + 1.0 + MARGE,
            c.y as f32 + 1.0 + MARGE,
            c.z as f32 + 1.0 + MARGE,
        ];
        l.contour(min, max, rouge);
        // Le trait part du centre de la case, d'un bloc et demi vers le
        // dehors — le sens de la sortie, qu'une case seule ne dit pas.
        let centre = [c.x as f32 + 0.5, c.y as f32 + 0.5, c.z as f32 + 0.5];
        let v = f.direction.pas();
        let bout = [
            centre[0] + 1.5 * v[0] as f32,
            centre[1] + 1.5 * v[1] as f32,
            centre[2] + 1.5 * v[2] as f32,
        ];
        l.segment(centre, bout, rouge);
    }
    l
}

/// Le contour de la sélection, en vert.
pub fn contour_selection(sel: &tf_world::Selection) -> Lignes {
    let mut l = Lignes::new();
    if let Some(b) = sel.boite() {
        let (min, max) = b.coins();
        l.contour(min, max, tf_render::rgba(120, 220, 140, 255));
    }
    l
}

/// Le vert de la sélection — une seule valeur, pour la boîte et la forme
/// libre : deux verts différents diraient deux choses.
const VERT_SELECTION: (u8, u8, u8) = (120, 220, 140);

/// **Tout ce que l'état dessine dans la scène**, dans un ordre fixe. UNE
/// fonction pour la fenêtre ET la capture : la liste était recopiée aux deux
/// endroits, et une liste recopiée finit par dessiner deux choses
/// différentes — or seule la capture est vérifiée au pixel.
pub struct Calque {
    pub lignes: Lignes,
    /// Le nombre de SEGMENTS de chaque couche, dans l'ordre où elles sont
    /// posées — ce que la capture imprime.
    pub couches: Vec<(&'static str, usize)>,
}

impl Calque {
    /// Le premier sommet de la couche `nom`, s'il y en a un.
    pub fn premier_sommet(&self, nom: &str) -> Option<[f32; 3]> {
        let mut avant = 0;
        for &(n, k) in &self.couches {
            if n == nom {
                return (k > 0).then(|| self.lignes.sommets[avant * 2].position);
            }
            avant += k;
        }
        None
    }
}

pub fn calque(e: &crate::etat::Etat, camera: &tf_render::Camera, m: &Monde) -> Calque {
    let mut c = Calque {
        lignes: Lignes::new(),
        couches: Vec::new(),
    };
    let mut poser = |nom: &'static str, l: Lignes| {
        c.couches.push((nom, l.len()));
        c.lignes.sommets.extend(l.sommets);
    };
    poser(
        "plan de référence",
        match e.plan_a_dessiner(camera) {
            Some((h, centre)) => grille_du_plan(h, centre),
            None => Lignes::new(),
        },
    );
    // Le quadrillage suit le JOUEUR, pas le build : c'est autour de lui qu'on
    // veut voir le découpage.
    let oeil = BlockPos::new(
        camera.oeil[0] as i32,
        camera.oeil[1] as i32,
        camera.oeil[2] as i32,
    );
    let y = m.hauteurs_du_decoupage(e.plan.hauteur());
    poser("découpage", quadrillage(&e.quadrillage, oeil, y));
    poser("sélection", contour_de_la_selection(e));
    let visee = e.instance_visee().map(|i| i.id);
    poser(
        "instances de composants",
        contours_composants(&e.composants.projet, e.composant_choisi, visee),
    );
    poser("élément choisi", contour_de_l_element_choisi(e));
    poser("arrivée", contour_d_arrivee(e.contour_d_arrivee()));
    poser("repère du tampon", repere_du_tampon(e));
    let geste = geste_en_cours(e);
    let forme = filaire_de_la_forme(e);
    let texte = apercu_du_texte(e);
    let chemin = apercu_du_chemin(e);
    let degrade = apercu_du_degrade(e);
    let pente = apercu_de_la_pente(e);
    let vise = contour_vise(e.vise.case);
    // Les images se calculent sur les aperçus MÊMES, pas sur une seconde
    // description du geste : elles ne peuvent pas montrer autre chose.
    let images = images_de_symetrie(
        e,
        &[&geste, &forme, &texte, &chemin, &degrade, &pente, &vise],
    );
    poser("geste", geste);
    poser("forme", forme);
    poser("texte", texte);
    poser("chemin", chemin);
    poser("dégradé", degrade);
    poser("pente", pente);
    poser("autour d'un axe", apercu_autour_d_un_axe(e));
    poser(
        "pot de peinture",
        portee_et_fuite(e.portee_du_pot(), e.fuite),
    );
    poser("mètre", trait_du_metre(e.metre.as_ref()));
    poser("bloc visé", vise);
    poser("pivot de l'orbite", pivot_de_l_orbite(e));
    poser("symétrie", symetrie_dans_la_vue(e));
    poser("images de symétrie", images);
    c
}

/// **Le pivot de l'orbite** : une croix sur les trois axes, là où l'on tourne
/// — dans la vue 3D seulement, où l'orbite vaut. Sa taille suit la distance,
/// pour se lire de près comme de loin.
pub fn pivot_de_l_orbite(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    if let (Some(o), None, None) = (&e.orbite, &e.en_plan, &e.en_elevation) {
        marque(
            &mut l,
            o.pivot,
            (o.distance * TAILLE_DU_PIVOT).clamp(0.3, 8.0),
            tf_render::rgba(255, 255, 255, 230),
        );
    }
    l
}

/// La demi-branche de la croix du pivot, par bloc de distance.
pub const TAILLE_DU_PIVOT: f32 = 0.04;

/// Le demi-côté des plans de miroir dessinés, en blocs. Un plan est infini ;
/// son dessin, non — assez grand pour se lire autour d'un bâtiment, assez
/// petit pour ne pas barrer la vue.
pub const PLAN_DE_MIROIR: f32 = 16.0;

/// Au-delà de ce nombre de segments, les images d'un aperçu se réduisent à
/// sa BOÎTE : un trait de pinceau de cent mille arêtes, répété huit fois,
/// partirait au GPU à chaque image.
pub const SEGMENTS_D_IMAGES_MAX: usize = 200_000;

/// Un nœud en demi-blocs, en blocs.
fn en_blocs(n: [i64; 3]) -> [f32; 3] {
    [n[0] as f32 * 0.5, n[1] as f32 * 0.5, n[2] as f32 * 0.5]
}

/// **L'image d'un POINT quelconque**, dérivée de [`tf_ops::Symetrie::coin`] :
/// une image est AFFINE, trois coins la déterminent. Une seconde écriture de
/// la règle aurait fini par diverger de celle du moteur — c'est le piège des
/// deux tables, déjà payé quatre fois ici — et l'aperçu aurait montré une
/// case pendant que le moteur en écrivait une autre. Les coins de référence
/// sont pris PRÈS du nœud : les flottants restent petits là où ils comptent.
pub fn image_affine(s: &tf_ops::Symetrie, im: tf_ops::Image) -> impl Fn([f32; 3]) -> [f32; 3] {
    let c = s.centre();
    let k = [c[0].div_euclid(2), c[1].div_euclid(2), c[2].div_euclid(2)];
    let o = s.coin(im, k);
    let ex = s.coin(im, [k[0] + 1, k[1], k[2]]);
    let ez = s.coin(im, [k[0], k[1], k[2] + 1]);
    let a = [(ex[0] - o[0]) as f32, (ex[2] - o[2]) as f32];
    let b = [(ez[0] - o[0]) as f32, (ez[2] - o[2]) as f32];
    let (kx, kz) = (k[0] as f32, k[2] as f32);
    let (ox, oz) = (o[0] as f32, o[2] as f32);
    move |p| {
        let (dx, dz) = (p[0] - kx, p[2] - kz);
        [ox + dx * a[0] + dz * b[0], p[1], oz + dx * a[1] + dz * b[1]]
    }
}

/// La couleur d'une image : celle de l'original, plus pâle — ce qui se
/// posera AUSSI, pas ce qu'on tient.
fn pali(couleur: u32) -> u32 {
    let a = couleur >> 24;
    (couleur & 0x00ff_ffff) | ((a * 11 / 20) << 24)
}

/// **Les IMAGES des aperçus** : ce qu'un geste écrira aussi, sur chaque image
/// de la symétrie, en plus pâle. Seulement pour un outil que la symétrie
/// répète — un aperçu d'images pour un geste qui ne se répète pas mentirait —,
/// et pour l'outil Symétrie lui-même : le bloc visé s'y dédouble, ce qui
/// montre ce que le nœud FERA avant de peindre.
pub fn images_de_symetrie(e: &crate::etat::Etat, apercus: &[&Lignes]) -> Lignes {
    use crate::etat::Outil;
    let mut l = Lignes::new();
    if !e
        .outil_en_main()
        .is_some_and(|o| o.repete_en_symetrie() || o == Outil::Symetrie)
    {
        return l;
    }
    let Some(Ok(s)) = e.symetrie.symetrie() else {
        return l;
    };
    let total: usize = apercus.iter().map(|a| a.len()).sum();
    let reduire = total * (s.nombre() - 1) > SEGMENTS_D_IMAGES_MAX;
    for &im in s.images() {
        if im == tf_ops::Image::IDENTITE {
            continue;
        }
        let f = image_affine(&s, im);
        for a in apercus {
            if reduire {
                // Une isométrie qui garde les axes envoie une boîte sur une
                // boîte : deux coins opposés suffisent.
                if let Some((min, max)) = boite_des_lignes(a) {
                    let (p, q) = (f(min), f(max));
                    let lo = [p[0].min(q[0]), p[1].min(q[1]), p[2].min(q[2])];
                    let hi = [p[0].max(q[0]), p[1].max(q[1]), p[2].max(q[2])];
                    let couleur = a.sommets.first().map_or(0, |s| s.couleur);
                    l.contour(lo, hi, pali(couleur));
                }
                continue;
            }
            for paire in a.sommets.chunks_exact(2) {
                l.segment(
                    f(paire[0].position),
                    f(paire[1].position),
                    pali(paire[0].couleur),
                );
            }
        }
    }
    l
}

/// La boîte de tous les sommets d'un aperçu.
fn boite_des_lignes(l: &Lignes) -> Option<([f32; 3], [f32; 3])> {
    let mut it = l.sommets.iter();
    let premier = it.next()?.position;
    let (mut min, mut max) = (premier, premier);
    for s in it {
        for k in 0..3 {
            min[k] = min[k].min(s.position[k]);
            max[k] = max[k].max(s.position[k]);
        }
    }
    Some((min, max))
}

/// Une croix à trois branches, de demi-longueur `r`, sur un point.
fn marque(l: &mut Lignes, p: [f32; 3], r: f32, couleur: u32) {
    for k in 0..3 {
        let (mut a, mut b) = (p, p);
        a[k] -= r;
        b[k] += r;
        l.segment(a, b, couleur);
    }
}

/// **La symétrie dans la vue** — ce qu'Axiom dessine : le NŒUD, jaune allumée
/// et gris éteinte ; le PLAN de chaque miroir, avec sa médiane ; l'AXE de la
/// rotation, et autour un cercle marqué d'un cran par position. Avec l'outil
/// en main, aussi le nœud que le prochain clic poserait — au milieu de la
/// face, d'une arête, ou sur un coin : c'est ce qu'on choisit en déplaçant
/// la souris, il faut le voir. Rien en Édition, où aucun geste ne se répète.
pub fn symetrie_dans_la_vue(e: &crate::etat::Etat) -> Lignes {
    use crate::etat::Outil;
    let mut l = Lignes::new();
    if e.outil_en_main().is_none() {
        return l;
    }
    if e.tient(Outil::Symetrie) {
        if let Some(n) = e.vise.noeud {
            marque(
                &mut l,
                en_blocs(n),
                0.3,
                tf_render::rgba(255, 255, 255, 230),
            );
        }
    }
    let r = &e.symetrie;
    let Some(c) = r.centre else {
        return l;
    };
    let (fort, leger) = if r.active {
        (
            tf_render::rgba(255, 214, 64, 255),
            tf_render::rgba(255, 214, 64, 120),
        )
    } else {
        (
            tf_render::rgba(160, 160, 160, 230),
            tf_render::rgba(160, 160, 160, 90),
        )
    };
    let p = en_blocs(c);
    marque(&mut l, p, 0.6, fort);
    const R: f32 = PLAN_DE_MIROIR;
    let h = R * 0.5;
    // Un plan vertical : `axe` est l'axe qu'il coupe (0 : x, 2 : z).
    let mut plan = |axe: usize| {
        let autre = 2 - axe;
        let coin = |u: f32, v: f32| {
            let mut q = p;
            q[autre] += u;
            q[1] += v;
            q
        };
        let c4 = [coin(-R, -h), coin(R, -h), coin(R, h), coin(-R, h)];
        for k in 0..4 {
            l.segment(c4[k], c4[(k + 1) % 4], leger);
        }
        l.segment(coin(-R, 0.0), coin(R, 0.0), leger);
        l.segment(coin(0.0, -h), coin(0.0, h), leger);
    };
    if r.miroir_x {
        plan(0);
    }
    if r.miroir_z {
        plan(2);
    }
    if r.ordre > 1 {
        l.segment([p[0], p[1] - h, p[2]], [p[0], p[1] + h, p[2]], fort);
        const RAYON: f32 = 3.0;
        const PAS: usize = 32;
        let point = |t: f32| {
            let a = t * std::f32::consts::TAU;
            [p[0] + RAYON * a.cos(), p[1], p[2] + RAYON * a.sin()]
        };
        for k in 0..PAS {
            l.segment(
                point(k as f32 / PAS as f32),
                point((k + 1) as f32 / PAS as f32),
                leger,
            );
        }
        for k in 0..r.ordre {
            let a = point(k as f32 / r.ordre as f32);
            let dedans = [p[0] + (a[0] - p[0]) * 0.7, p[1], p[2] + (a[2] - p[2]) * 0.7];
            l.segment(dedans, a, fort);
        }
    }
    l
}

/// **L'aperçu de l'outil Forme** : la forme qu'un clic GAUCHE poserait, en
/// ambre — ce qui sera écrit —, et, sur la face, celle qu'un clic DROIT
/// creuserait, en rouge léger, dans la matière. Rien hors de l'outil.
pub fn filaire_de_la_forme(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    if !e.tient(crate::etat::Outil::Forme) {
        return l;
    }
    let r = &e.reglage_forme;
    if let Some((b, haut)) = e.placement_de_forme(false) {
        filaire_de_forme(&mut l, r, &b, haut, tf_render::rgba(255, 196, 64, 255));
    }
    // Centrée, les deux boutons visent la même boîte : un seul aperçu. Sur
    // le plan de référence, il n'y a rien à creuser.
    if r.pivot == crate::gestes::Pivot::SurLaFace && !e.vise.sur_le_plan {
        if let Some((b, haut)) = e.placement_de_forme(true) {
            filaire_de_forme(&mut l, r, &b, haut, tf_render::rgba(255, 120, 120, 110));
        }
    }
    l
}

/// **L'aperçu de l'outil Texte** : le contour des lettres qu'un clic GAUCHE
/// écrirait, en ambre, sur leur face EXTÉRIEURE — en l'air, devant la face
/// visée — et, sur la face, celui qu'un clic DROIT graverait, en rouge
/// léger. Le même raster que le clic : l'aperçu ne peut pas montrer une
/// lettre et en poser une autre.
pub fn apercu_du_texte(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    if !e.tient(crate::etat::Outil::Texte) {
        return l;
    }
    let Ok(t) = e.raster_texte() else {
        return l;
    };
    if let Some(p) = e.placement_de_texte(false) {
        let k = p.profondeur as f32;
        contour_du_texte(&mut l, &t, &p, k, tf_render::rgba(255, 196, 64, 255));
    }
    // Sur le plan de référence, il n'y a rien à graver.
    if !e.vise.sur_le_plan {
        if let Some(p) = e.placement_de_texte(true) {
            // Décollé de la face vers l'EXTÉRIEUR (l'épaisseur d'une gravure
            // va dedans), sinon le trait se bat avec elle pour la profondeur.
            contour_du_texte(&mut l, &t, &p, -0.02, tf_render::rgba(255, 120, 120, 110));
        }
    }
    l
}

/// **L'aperçu de l'outil Chemin** : la courbe que les nœuds dessinent —
/// le curseur compris, comme le prochain nœud —, et une petite boîte sur
/// chaque nœud posé. Ambre pour poser, rouge pour creuser ; la courbe se
/// relit dans le mémo de l'état (`Etat::courbe_du_chemin`), refaite
/// seulement quand un nœud ou la fiche change.
pub fn apercu_du_chemin(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    if !e.tient(crate::etat::Outil::Chemin) {
        return l;
    }
    let couleur = if e.reglage_chemin.creuser {
        tf_render::rgba(255, 120, 120, 255)
    } else {
        tf_render::rgba(255, 196, 64, 255)
    };
    if let Ok(c) = e.courbe_du_chemin().as_ref() {
        for w in c.points.windows(2) {
            l.segment(w[0].map(|v| v as f32), w[1].map(|v| v as f32), couleur);
        }
    }
    // Une boîte un peu plus petite que la case : elle se lit comme un
    // NŒUD, pas comme le contour du bloc visé, qui l'enveloppe.
    const RETRAIT: f32 = 0.25;
    for n in &e.noeuds_chemin {
        let min = [
            n.x as f32 + RETRAIT,
            n.y as f32 + RETRAIT,
            n.z as f32 + RETRAIT,
        ];
        let max = [
            n.x as f32 + 1.0 - RETRAIT,
            n.y as f32 + 1.0 - RETRAIT,
            n.z as f32 + 1.0 - RETRAIT,
        ];
        l.contour(min, max, couleur);
    }
    l
}

/// Le contour d'un texte rastérisé, couché par son placement, sur le plan
/// d'épaisseur `kappa`. Au-delà de [`crate::texte::ARETES_APERCU_MAX`]
/// arêtes, la boîte du raster seule : l'aperçu se refait à chaque image.
pub fn contour_du_texte(
    l: &mut Lignes,
    t: &crate::texte::TexteRasterise,
    p: &crate::texte::PlacementTexte,
    kappa: f32,
    couleur: u32,
) {
    let r = &t.raster;
    if t.aretes.len() <= crate::texte::ARETES_APERCU_MAX {
        for (a, b) in &t.aretes {
            l.segment(
                p.coin(a[0], a[1], kappa),
                p.coin(b[0], b[1], kappa),
                couleur,
            );
        }
        return;
    }
    let (x0, y0) = (r.min[0], r.min[1]);
    let (x1, y1) = (x0 + r.largeur as i32, y0 + r.hauteur as i32);
    let coins = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    for i in 0..4 {
        let (a, b) = (coins[i], coins[(i + 1) % 4]);
        l.segment(p.coin(a.0, a.1, kappa), p.coin(b.0, b.1, kappa), couleur);
    }
}

/// Les segments d'une courbe fermée ou d'un arc, échantillonnée en `n` pas.
const PAS_DE_COURBE: usize = 48;

/// **Le filaire d'une forme** : quelques courbes tracées sur sa boîte — les
/// trois grands cercles d'une sphère, la base et les arêtes d'un cône ou
/// d'une pyramide, les cercles d'un tore. Une centaine de segments par
/// image QUELLE QUE SOIT la taille : les cases exactes ne se calculent
/// qu'au clic. La boîte elle-même, d'un trait léger, dit où la forme
/// s'arrête.
///
/// Les courbes vivent dans le repère de la FORME — largeur `u`, hauteur
/// `v`, profondeur `w`, de 0 à sa taille — puis se couchent comme elle,
/// par [`crate::gestes::axes_de_forme`] : l'aperçu ne peut pas pencher d'un
/// côté et les cases de l'autre.
pub fn filaire_de_forme(
    l: &mut Lignes,
    r: &crate::gestes::ReglageForme,
    b: &BBox,
    haut: [i32; 3],
    couleur: u32,
) {
    use crate::gestes::GenreDeForme as G;
    use std::f32::consts::{PI, TAU};
    let Some((axes, renverse)) = crate::gestes::axes_de_forme(haut) else {
        return;
    };
    let s = r.taille_serree().map(|t| t as f32);
    let origine = [b.min.x as f32, b.min.y as f32, b.min.z as f32];
    let monde = |[u, v, w]: [f32; 3]| {
        let mut p = origine;
        p[axes[0]] += u;
        p[axes[1]] += if renverse { s[1] - v } else { v };
        p[axes[2]] += w;
        p
    };
    let mut courbe = |f: &dyn Fn(f32) -> [f32; 3], t0: f32, t1: f32| {
        let mut avant = monde(f(t0));
        for i in 1..=PAS_DE_COURBE {
            let t = t0 + (t1 - t0) * i as f32 / PAS_DE_COURBE as f32;
            let p = monde(f(t));
            l.segment(avant, p, couleur);
            avant = p;
        }
    };
    let (cu, cv, cw) = (s[0] / 2.0, s[1] / 2.0, s[2] / 2.0);
    let (h, ru, rw) = (s[1], s[0] / 2.0, s[2] / 2.0);
    // Un anneau horizontal à la hauteur `v`, de rayon relatif `k`.
    let anneau = |v: f32, k: f32| move |t: f32| [cu + k * ru * t.cos(), v, cw + k * rw * t.sin()];
    let sommet = [cu, h, cw];
    let mut traits: Vec<([f32; 3], [f32; 3])> = Vec::new();
    match r.genre {
        G::Sphere => {
            courbe(&anneau(cv, 1.0), 0.0, TAU);
            courbe(
                &|t: f32| [cu + ru * t.cos(), cv + cv * t.sin(), cw],
                0.0,
                TAU,
            );
            courbe(
                &|t: f32| [cu, cv + cv * t.sin(), cw + rw * t.cos()],
                0.0,
                TAU,
            );
        }
        G::Dome => {
            courbe(&anneau(0.0, 1.0), 0.0, TAU);
            courbe(&|t: f32| [cu + ru * t.cos(), h * t.sin(), cw], 0.0, PI);
            courbe(&|t: f32| [cu, h * t.sin(), cw + rw * t.cos()], 0.0, PI);
        }
        G::Cube => {}
        G::Cylindre => {
            courbe(&anneau(0.0, 1.0), 0.0, TAU);
            courbe(&anneau(h, 1.0), 0.0, TAU);
            for [u, w] in [[0.0, cw], [s[0], cw], [cu, 0.0], [cu, s[2]]] {
                traits.push(([u, 0.0, w], [u, h, w]));
            }
        }
        G::Cone => {
            courbe(&anneau(0.0, 1.0), 0.0, TAU);
            for [u, w] in [[0.0, cw], [s[0], cw], [cu, 0.0], [cu, s[2]]] {
                traits.push(([u, 0.0, w], sommet));
            }
        }
        G::Pyramide => {
            let coins = [[0.0, 0.0], [s[0], 0.0], [s[0], s[2]], [0.0, s[2]]];
            for (i, [u, w]) in coins.iter().copied().enumerate() {
                let [u2, w2] = coins[(i + 1) % 4];
                traits.push(([u, 0.0, w], [u2, 0.0, w2]));
                traits.push(([u, 0.0, w], sommet));
            }
        }
        G::Tore => {
            let (a, e) = crate::gestes::tore_rayons(r.taille_serree());
            let (a, e) = (a as f32, e as f32);
            courbe(&anneau(cv, a + e), 0.0, TAU);
            courbe(&anneau(cv, a - e), 0.0, TAU);
            courbe(&anneau(0.0, a), 0.0, TAU);
            courbe(&anneau(h, a), 0.0, TAU);
        }
    }
    for (p, q) in traits {
        l.segment(monde(p), monde(q), couleur);
    }
    // La boîte : la forme entière pour un cube, un trait léger sinon.
    let (min, max) = b.coins();
    let boite = if r.genre == G::Cube {
        couleur
    } else {
        (couleur & 0x00ff_ffff) | (60 << 24)
    };
    l.contour(min, max, boite);
}

/// Les couleurs d'inférence de SketchUp, axe par axe : rouge x, vert y,
/// bleu z. Un trait du mètre qui suit UN axe en prend la couleur — c'est ce
/// qui dit, sans lire de chiffre, qu'il est droit.
pub const COULEURS_D_AXE: [(u8, u8, u8); 3] = [(235, 90, 90), (110, 210, 110), (90, 150, 255)];

/// **L'aperçu du dégradé** : le trait du départ à l'arrivée — au curseur
/// tant qu'elle n'est pas posée, et alors plus pâle —, les deux cases
/// encadrées, et une GRADUATION là où chaque bloc prend le relais : un carré
/// ambre dans le plan où le bloc change, perpendiculaire au trait. En
/// sphère, le trait est un RAYON, et la sphère d'arrivée se dessine en trois
/// cercles. Les graduations viennent du dégradé que le clic enverrait
/// (`Etat::apercu_degrade`, par la lecture même de l'opération) : l'aperçu
/// ne peut pas en montrer un autre.
pub fn apercu_du_degrade(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    let Some(a) = e.apercu_degrade() else {
        return l;
    };
    let opaque = if a.posee { 255 } else { 170 };
    let blanc = tf_render::rgba(245, 245, 245, opaque);
    let ambre = tf_render::rgba(255, 196, 64, opaque);
    let (min, max) = BBox::single(a.depart).coins();
    l.contour(min, max, blanc);
    if a.arrivee == a.depart {
        return l;
    }
    let (min, max) = BBox::single(a.arrivee).coins();
    l.contour(min, max, blanc);
    let centre = |p: BlockPos| [p.x as f32 + 0.5, p.y as f32 + 0.5, p.z as f32 + 0.5];
    let (p0, p1) = (centre(a.depart), centre(a.arrivee));
    l.segment(p0, p1, blanc);
    let d = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let longueur = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let u = d.map(|v| v / longueur);
    // Deux directions perpendiculaires au trait : un repère du plan où le
    // bloc change. On croise avec l'axe le MOINS aligné, jamais avec un axe
    // presque parallèle, qui donnerait un vecteur presque nul.
    let autre = if u[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let v = normer(croix(u, autre));
    let w = croix(u, v);
    // Assez grand pour se voir de loin, jamais plus large qu'un mur.
    let demi = (longueur / 24.0).clamp(0.75, 4.0);
    for &t in a.debuts.iter().skip(1) {
        let c = [p0[0] + d[0] * t, p0[1] + d[1] * t, p0[2] + d[2] * t];
        let coin = |s: f32, r: f32| {
            [
                c[0] + (v[0] * s + w[0] * r) * demi,
                c[1] + (v[1] * s + w[1] * r) * demi,
                c[2] + (v[2] * s + w[2] * r) * demi,
            ]
        };
        let carre = [
            coin(-1.0, -1.0),
            coin(1.0, -1.0),
            coin(1.0, 1.0),
            coin(-1.0, 1.0),
        ];
        for k in 0..4 {
            l.segment(carre[k], carre[(k + 1) % 4], ambre);
        }
    }
    if a.sphere {
        // Trois grands cercles : assez pour lire une sphère, peu de traits.
        const PAS: usize = 64;
        let pale = tf_render::rgba(245, 245, 245, opaque / 3);
        for (i, j) in [(0, 1), (1, 2), (0, 2)] {
            let point = |k: usize| {
                let a = k as f32 / PAS as f32 * std::f32::consts::TAU;
                let mut q = p0;
                q[i] += longueur * a.cos();
                q[j] += longueur * a.sin();
                q
            };
            for k in 0..PAS {
                l.segment(point(k), point(k + 1), pale);
            }
        }
    }
    l
}

/// **L'aperçu d'une opération autour d'un axe** — réseau, révolution, torsion
/// ([`Etat::apercu_axe`](crate::etat::Etat::apercu_axe)) : l'AXE, une colonne
/// blanche sur la hauteur de la sélection, puis, en ambre — la couleur de
/// « où il irait » —, ce que l'opération en ferait. Un réseau : la boîte de
/// chaque copie, tournée. Une révolution : les arcs que balaient le bord le
/// plus proche et le plus loin de la sélection, et ses deux bouts. Une
/// torsion : la couche du haut tournée, et l'hélice que suit chaque coin.
///
/// Les coins tournés sont ceux du MOTEUR (`Axe::coins`, sa rotation en
/// virgule fixe), jamais une seconde trigonométrie : un quart de tour y tombe
/// exactement sur les cases. Seuls les arcs d'une révolution sont tracés en
/// flottant — ils passent par le centre des cases que le moteur remplit, au
/// rayon arrondi qu'il leur donne.
pub fn apercu_autour_d_un_axe(e: &crate::etat::Etat) -> Lignes {
    use tf_ops::axe::{angles_de_torsion, angles_du_reseau, rayon_arrondi, Angle, Axe, UN};
    use tf_ops::catalogue::Composee;
    let mut l = Lignes::new();
    let Some((op, sel)) = e.apercu_axe() else {
        return l;
    };
    let blanc = tf_render::rgba(245, 245, 245, 230);
    let ambre = tf_render::rgba(255, 196, 92, 220);
    let (y0, y1) = (sel.min.y as f32, sel.max.y as f32 + 1.0);
    // Des demi-blocs ×UN aux blocs.
    let bloc = |v: i128| (v as f64 / (2.0 * UN as f64)) as f32;
    let colonne = |l: &mut Lignes, a: Axe| {
        let (x, z) = (a.x2 as f32 / 2.0, a.z2 as f32 / 2.0);
        l.segment([x, y0, z], [x, y1, z], blanc);
    };
    let boite = |l: &mut Lignes, c: [(i128, i128); 4], bas: f32, haut: f32| {
        let p = c.map(|(x, z)| (bloc(x), bloc(z)));
        for k in 0..4 {
            let (a, b) = (p[k], p[(k + 1) % 4]);
            l.segment([a.0, bas, a.1], [b.0, bas, b.1], ambre);
            l.segment([a.0, haut, a.1], [b.0, haut, b.1], ambre);
            l.segment([a.0, bas, a.1], [a.0, haut, a.1], ambre);
        }
    };
    let coins = |a: Axe, r| a.coins(r, sel.min.x, sel.max.x, sel.min.z, sel.max.z);
    match op {
        Composee::Reseau { axe, nombre, angle } => {
            let a = Axe::colonne(axe[0], axe[2]);
            colonne(&mut l, a);
            for r in angles_du_reseau(nombre, angle)
                .into_iter()
                .map(Angle::rotation)
            {
                boite(&mut l, coins(a, r), y0, y1);
            }
        }
        Composee::Torsion { angle } => {
            let a = Axe::centre(&sel);
            let (_, hauteur, _) = sel.size();
            let couches: Vec<[(i128, i128); 4]> = angles_de_torsion(hauteur, angle)
                .into_iter()
                .map(|t| coins(a, t.rotation()))
                .collect();
            // Une seule couche n'a pas d'« entre » : le moteur refuserait, et
            // l'aperçu ne montre pas une torsion qui ne partira pas.
            if couches.is_empty() {
                return l;
            }
            colonne(&mut l, a);
            // Chaque coin, du milieu d'une couche au milieu de la suivante.
            for k in 0..4 {
                for (j, w) in couches.windows(2).enumerate() {
                    let (p, q) = (w[0][k], w[1][k]);
                    let y = y0 + j as f32 + 0.5;
                    l.segment(
                        [bloc(p.0), y, bloc(p.1)],
                        [bloc(q.0), y + 1.0, bloc(q.1)],
                        ambre,
                    );
                }
            }
            let haut = couches[couches.len() - 1];
            boite(&mut l, haut, y1 - 1.0, y1);
        }
        Composee::Revolution { axe, angle } => {
            let a = Axe::colonne(axe[0], axe[2]);
            colonne(&mut l, a);
            // Les rayons que le moteur remplit : celui de la case la plus
            // proche de l'axe, et de la plus loin — arrondis comme lui.
            let pres = |b0: i32, b1: i32, o: i32| i64::from(o.clamp(b0, b1)) - i64::from(o);
            let loin = |b0: i32, b1: i32, o: i32| {
                (i64::from(b0) - i64::from(o))
                    .abs()
                    .max((i64::from(b1) - i64::from(o)).abs())
            };
            let dedans = rayon_arrondi(
                pres(sel.min.x, sel.max.x, axe[0]),
                pres(sel.min.z, sel.max.z, axe[2]),
            ) as f64;
            let dehors = rayon_arrondi(
                loin(sel.min.x, sel.max.x, axe[0]),
                loin(sel.min.z, sel.max.z, axe[2]),
            ) as f64;
            // D'où part le balayage : du centre de la sélection vu de l'axe,
            // de l'est s'il est SUR l'axe — la règle du moteur.
            let u = (
                f64::from(sel.min.x) + f64::from(sel.max.x) - 2.0 * f64::from(axe[0]),
                f64::from(sel.min.z) + f64::from(sel.max.z) - 2.0 * f64::from(axe[2]),
            );
            // Un profil centré sur l'axe part de l'est, comme dans le moteur :
            // `atan2(+0, +0)` vaut +0, et une différence d'entiers égaux
            // donne +0, jamais −0.
            let depart = u.1.atan2(u.0);
            let balaye = f64::from(angle).to_radians();
            let (cx, cz) = (f64::from(axe[0]) + 0.5, f64::from(axe[2]) + 0.5);
            let point = |r: f64, t: f64, y: f32| {
                let phi = depart + t * balaye;
                [(cx + r * phi.cos()) as f32, y, (cz + r * phi.sin()) as f32]
            };
            // Jamais plus de quatre degrés par trait : l'arc reste rond quel
            // que soit l'angle, et un degré balayé en fait un.
            let pas = angle.unsigned_abs().div_ceil(4) as usize;
            // Les rayons DISTINCTS et non nuls : une colonne de profil n'en a
            // qu'un, et le rayon nul est l'axe, déjà tracé.
            let mut rayons = vec![dedans, dehors];
            rayons.dedup();
            rayons.retain(|&r| r > 0.0);
            for &r in &rayons {
                for y in [y0, y1] {
                    for k in 0..pas {
                        let (t0, t1) = (k as f64 / pas as f64, (k + 1) as f64 / pas as f64);
                        l.segment(point(r, t0, y), point(r, t1, y), ambre);
                    }
                }
            }
            // Ses deux bouts, quand il ne fait pas le tour : le contour du
            // profil, là où le balayage commence et finit.
            if angle.unsigned_abs() < 360 {
                for t in [0.0, 1.0] {
                    if dedans != dehors {
                        for y in [y0, y1] {
                            l.segment(point(dedans, t, y), point(dehors, t, y), ambre);
                        }
                    }
                    for &r in &rayons {
                        l.segment(point(r, t, y0), point(r, t, y1), ambre);
                    }
                }
            }
        }
        _ => {}
    }
    l
}

/// **L'aperçu de la pente** : le départ et l'arrivée encadrés, le trait qui
/// les joint — au curseur tant que l'arrivée n'est pas posée, et alors plus
/// pâle. En rampe, un trait EN TRAVERS à chaque bout : la pente est
/// constante le long de ces lignes, et plate au-delà. En cône, le cercle où
/// la pente s'arrête, à la hauteur de l'arrivée, autour du départ.
pub fn apercu_de_la_pente(e: &crate::etat::Etat) -> Lignes {
    let mut l = Lignes::new();
    let Some(a) = e.apercu_pente() else {
        return l;
    };
    let opaque = if a.posee { 255 } else { 170 };
    let blanc = tf_render::rgba(245, 245, 245, opaque);
    let bleu = tf_render::rgba(130, 190, 255, opaque);
    let (min, max) = BBox::single(a.depart).coins();
    l.contour(min, max, blanc);
    let (dx, dz) = (
        (a.arrivee.x - a.depart.x) as f32,
        (a.arrivee.z - a.depart.z) as f32,
    );
    let horizontale = (dx * dx + dz * dz).sqrt();
    if horizontale == 0.0 {
        // Même colonne : pas de direction, rien d'autre à montrer — le
        // moteur refuserait.
        return l;
    }
    let (min, max) = BBox::single(a.arrivee).coins();
    l.contour(min, max, blanc);
    // Le DESSUS de chaque case : c'est la hauteur de surface que la pente
    // y donne.
    let dessus = |p: BlockPos| [p.x as f32 + 0.5, p.y as f32 + 1.0, p.z as f32 + 0.5];
    let (p0, p1) = (dessus(a.depart), dessus(a.arrivee));
    l.segment(p0, p1, blanc);
    if a.cone {
        const PAS: usize = 64;
        let point = |k: usize| {
            let t = k as f32 / PAS as f32 * std::f32::consts::TAU;
            [
                p0[0] + horizontale * t.cos(),
                p1[1],
                p0[2] + horizontale * t.sin(),
            ]
        };
        for k in 0..PAS {
            l.segment(point(k), point(k + 1), bleu);
        }
    } else {
        // En travers : perpendiculaire au trait, dans le plan horizontal.
        let (ux, uz) = (-dz / horizontale, dx / horizontale);
        let demi = (horizontale / 4.0).clamp(1.5, 8.0);
        for p in [p0, p1] {
            l.segment(
                [p[0] - ux * demi, p[1], p[2] - uz * demi],
                [p[0] + ux * demi, p[1], p[2] + uz * demi],
                bleu,
            );
        }
    }
    l
}

fn croix(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normer(a: [f32; 3]) -> [f32; 3] {
    let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    a.map(|v| v / n)
}

/// **Le mètre** : un trait de centre à centre, les deux cases encadrées, et
/// la boîte qu'il mesure d'un trait léger. Le trait prend la couleur de son
/// axe quand il n'en suit qu'un, sinon il est blanc ; il est plus pâle tant
/// que son second point suit encore la souris.
pub fn trait_du_metre(m: Option<&crate::gestes::Mesure>) -> Lignes {
    let mut l = Lignes::new();
    let Some(m) = m else { return l };
    let (r, g, b) = m.axe().map_or((245, 245, 245), |k| COULEURS_D_AXE[k]);
    let opaque = if m.fige { 255 } else { 170 };
    let couleur = tf_render::rgba(r, g, b, opaque);
    // Un seul point : sa case, et rien d'autre — ni trait de longueur nulle,
    // ni seconde case par-dessus la première.
    if m.a == m.b {
        let (min, max) = BBox::single(m.a).coins();
        l.contour(min, max, couleur);
        return l;
    }
    let centre = |p: BlockPos| [p.x as f32 + 0.5, p.y as f32 + 0.5, p.z as f32 + 0.5];
    l.segment(centre(m.a), centre(m.b), couleur);
    for p in [m.a, m.b] {
        let (min, max) = BBox::single(p).coins();
        l.contour(min, max, couleur);
    }
    if m.axe().is_none() {
        let (min, max) = BBox::new(m.a, m.b).coins();
        l.contour(min, max, tf_render::rgba(r, g, b, 70));
    }
    l
}

/// **La sélection** : la boîte, ou la FORME LIBRE — ses arêtes fusionnées en
/// vert, sa boîte d'un trait léger autour pour dire où elle s'étend. Trop
/// détaillée pour être dessinée, elle se montre par sa boîte, et
/// l'inspecteur le dit.
pub fn contour_de_la_selection(e: &crate::etat::Etat) -> Lignes {
    let (r, g, b) = VERT_SELECTION;
    match (&e.cases, &e.contour_cases) {
        (Some(_), Some(aretes)) => {
            // Pendant un DÉPLACEMENT, les cases glissent avec la souris : le
            // contour se décale d'autant, sans qu'aucune case ne bouge
            // encore — c'est au lâcher qu'elles suivront leur contenu.
            let mut l =
                aretes_decalees(aretes, e.decalage_en_cours(), tf_render::rgba(r, g, b, 255));
            if let Some(bo) = e.selection.boite() {
                let (min, max) = bo.coins();
                l.contour(min, max, tf_render::rgba(r, g, b, 60));
            }
            l
        }
        _ => contour_selection(&e.selection),
    }
}

/// Des arêtes d'ensemble — coordonnées du SOLIDE, coin exclusif — en
/// segments de la scène.
pub fn aretes_en_lignes(aretes: &[tf_ops::ensemble::Arete], couleur: u32) -> Lignes {
    aretes_decalees(aretes, [0; 3], couleur)
}

/// Les mêmes, décalées de `d` blocs.
pub fn aretes_decalees(aretes: &[tf_ops::ensemble::Arete], d: [i32; 3], couleur: u32) -> Lignes {
    let mut l = Lignes::new();
    l.sommets.reserve(aretes.len() * 2);
    // Les arêtes sont en `i64` (un coin exclusif peut valoir `i32::MAX + 1`).
    let f = |p: &[i64; 3]| {
        [
            (p[0] + d[0] as i64) as f32,
            (p[1] + d[1] as i64) as f32,
            (p[2] + d[2] as i64) as f32,
        ]
    };
    for [a, b] in aretes {
        l.segment(f(a), f(b), couleur);
    }
    l
}

/// **Le geste en cours** : le trait de pinceau qui grandit, le tracé d'un mur
/// ou d'une dalle et son élastique jusqu'à la souris, ou — avant de cliquer —
/// la taille de la brosse autour de la case visée.
///
/// Les couleurs disent ce que le geste FERA : vert ce qui entre dans la
/// sélection, rouge ce qui en sort, ambre ce qui sera ÉCRIT dans le monde —
/// l'ambre du contour d'arrivée.
pub fn geste_en_cours(e: &crate::etat::Etat) -> Lignes {
    use crate::gestes::{But, Combinaison, GesteRelief, OutilSelection, Sculpture};
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let rouge = tf_render::rgba(255, 120, 120, 255);
    let mut l = Lignes::new();

    if let Some(t) = &e.trait_en_cours {
        // La couleur dit ce que le trait FERA : retirer est rouge, qu'il
        // retire de la sélection ou de la matière ; la matière en main est
        // ambre, qu'on la peigne ou qu'on l'ajoute.
        let couleur = match &t.but {
            But::Selection(Combinaison::Retirer) => rouge,
            But::Selection(_) => tf_render::rgba(170, 240, 190, 255),
            But::Peinture { .. }
            | But::Degrade { .. }
            | But::Bruit { .. }
            | But::Sculpture {
                geste: Sculpture::Ajouter,
                ..
            } => ambre,
            But::Sculpture {
                geste: Sculpture::Creuser,
                ..
            } => rouge,
            But::Sculpture {
                geste: Sculpture::Lisser | Sculpture::LisserFormes,
                ..
            } => tf_render::rgba(130, 190, 255, 255),
            // Le relief : monter apporte de la matière, descendre en retire ;
            // aplanir et mettre en pente font les deux, comme lisser.
            But::Relief(GesteRelief::Elever(d)) if *d < 0 => rouge,
            But::Relief(GesteRelief::Elever(_)) => ambre,
            But::Relief(GesteRelief::Aplanir(_) | GesteRelief::Pente { .. }) => {
                tf_render::rgba(130, 190, 255, 255)
            }
        };
        match &t.apercu {
            Some((_, Some(aretes))) => l = aretes_en_lignes(aretes, couleur),
            // Trop détaillé pour l'aperçu : sa boîte.
            _ => {
                if let Some(b) = t.trait_.cases().bornes() {
                    let (min, max) = b.coins();
                    l.contour(min, max, couleur);
                }
            }
        }
        return l;
    }

    // Avant le clic : la brosse, d'un trait léger.
    let brosse = match e.outil_en_main() {
        None => e.outil_selection == OutilSelection::Pinceau,
        Some(o) => matches!(
            o,
            crate::etat::Outil::Peindre
                | crate::etat::Outil::Degrade
                | crate::etat::Outil::Bruit
                | crate::etat::Outil::Sculpter
                | crate::etat::Outil::Relief
                | crate::etat::Outil::Pente
        ),
    };
    if brosse {
        // Sur le plan de référence, seul AJOUTER a de quoi faire : la brosse
        // se montre là où la matière naîtrait.
        let centre = if e.vise.sur_le_plan && e.outil == crate::etat::Outil::Sculpter {
            e.vise.pose
        } else {
            e.vise.case.filter(|_| !e.vise.sur_le_plan)
        };
        if let Some(c) = centre {
            let r = e.pinceau.rayon as f32;
            l.contour(
                [c.x as f32 - r, c.y as f32 - r, c.z as f32 - r],
                [
                    c.x as f32 + 1.0 + r,
                    c.y as f32 + 1.0 + r,
                    c.z as f32 + 1.0 + r,
                ],
                tf_render::rgba(255, 255, 255, 70),
            );
        }
        return l;
    }

    if e.tient(crate::etat::Outil::Extruder) {
        extrusion_en_cours(e, &mut l);
    }
    if e.tient(crate::etat::Outil::Volume) {
        volume_en_cours(e, &mut l);
    }
    if e.outil_en_main().is_some_and(|o| o.trace()) {
        trace_en_cours(e, &mut l);
    }
    if e.tient(crate::etat::Outil::Ouverture) {
        ouverture_en_cours(e, &mut l);
    }
    // Un DÉPLACEMENT laisse sa place de départ en filigrane : on voit d'où
    // le contenu part pendant qu'on montre où il arrive.
    if let Some(b) = e
        .tirage
        .as_ref()
        .filter(|t| t.deplace && t.blocs != 0)
        .and_then(|t| t.depart.boite())
    {
        let (min, max) = b.coins();
        l.contour(min, max, tf_render::rgba(255, 255, 255, 70));
    }
    l
}

/// **La face que l'outil Extruder pousserait**, d'un trait blanc — ce que le
/// curseur désigne —, et pendant le geste, la face à l'ARRIVÉE : ambre si
/// elle avance (de la matière sera posée), rouge si elle recule, reliée à
/// son départ par les arêtes de sa boîte. Trop détaillée pour être
/// dessinée, elle se montre par sa boîte.
fn extrusion_en_cours(e: &crate::etat::Etat, l: &mut Lignes) {
    let (face, couches) = match &e.extrusion {
        Some(x) => (&x.face, x.couches),
        None => match &e.face_survolee {
            Some(f) => (f, 0),
            None => return,
        },
    };
    let pas = face.sortie.pas();
    let d = [pas[0] * couches, pas[1] * couches, pas[2] * couches];
    let depart = tf_render::rgba(255, 255, 255, if couches == 0 { 200 } else { 90 });
    let dessiner = |l: &mut Lignes, decalage: [i32; 3], couleur: u32| match &face.contour {
        Some(a) => l
            .sommets
            .extend(aretes_decalees(a, decalage, couleur).sommets),
        None => {
            if let Some(b) = face.cases.bornes() {
                let (min, max) = b.coins();
                let f = |p: [f32; 3]| {
                    [
                        p[0] + decalage[0] as f32,
                        p[1] + decalage[1] as f32,
                        p[2] + decalage[2] as f32,
                    ]
                };
                l.contour(f(min), f(max), couleur);
            }
        }
    };
    dessiner(l, [0; 3], depart);
    if couches == 0 {
        return;
    }
    let couleur = if couches > 0 {
        tf_render::rgba(255, 196, 64, 255)
    } else {
        tf_render::rgba(255, 120, 120, 255)
    };
    dessiner(l, d, couleur);
    // Les quatre coins de la boîte de la face, reliés à leur arrivée : on
    // voit le volume que le geste balaie.
    if let Some(b) = face.cases.bornes() {
        let (min, max) = b.coins();
        let a = face.sortie.axe();
        // La face est plate sur son axe : son plan est le côté de sortie.
        let plan = if face.sortie.positif() {
            max[a]
        } else {
            min[a]
        };
        let (u, v) = ((a + 1) % 3, (a + 2) % 3);
        for (pu, pv) in [
            (min[u], min[v]),
            (max[u], min[v]),
            (min[u], max[v]),
            (max[u], max[v]),
        ] {
            let mut p = [0.0; 3];
            p[a] = plan;
            p[u] = pu;
            p[v] = pv;
            let q = [p[0] + d[0] as f32, p[1] + d[1] as f32, p[2] + d[2] as f32];
            l.segment(p, q, couleur);
        }
    }
}

/// **Le volume en cours.** En traçant : ses points SUR la face, reliés par
/// le centre des cases — c'est là que le générateur les prend —,
/// l'élastique jusqu'au point que le prochain clic poserait, la fermeture
/// en léger dès trois points, et la case visée à plat sur la face. Avant le
/// premier point, cette case dit quelle face le volume prendrait.
///
/// La face fermée : son CONTOUR au bloc près — ce que le volume occupera —,
/// à la face et à l'arrivée, et les arêtes qui les relient à chaque coin.
/// Ambre si de la matière sera posée, rouge si elle sera creusée.
fn volume_en_cours(e: &crate::etat::Etat, l: &mut Lignes) {
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let elastique = tf_render::rgba(255, 220, 140, 170);
    let v = &e.volume_en_main;
    let Some(plan) = v.plan.or(e.vise.pour_le_volume.map(|(_, p)| p)) else {
        return;
    };
    // Un cheveu DEVANT la face, du côté où elle regarde : posé sur elle, le
    // trait se battrait avec ses pixels.
    let w0 = plan.frontiere as f32 + if plan.face.positif() { 0.03 } else { -0.03 };
    if let Some(x) = &v.poussee {
        let n = x.couches;
        let depart = tf_render::rgba(255, 255, 255, if n == 0 { 200 } else { 90 });
        let coin = |c: [i64; 2], w: f32| plan.coin(c[0] as f32, c[1] as f32, w);
        for &(a, b) in x.contour.iter() {
            l.segment(coin(a, w0), coin(b, w0), depart);
        }
        let Some((c0, c1)) = plan.couches(n) else {
            return;
        };
        // Le plan d'arrivée : le côté des couches qui n'est pas la face.
        let loin = if c0 == plan.frontiere {
            c1 as f32 + 1.0
        } else {
            c0 as f32
        };
        let couleur = if n > 0 {
            ambre
        } else {
            tf_render::rgba(255, 120, 120, 255)
        };
        for &(a, b) in x.contour.iter() {
            l.segment(coin(a, loin), coin(b, loin), couleur);
        }
        let mut coins: Vec<[i64; 2]> = x.contour.iter().flat_map(|&(a, b)| [a, b]).collect();
        coins.sort_unstable();
        coins.dedup();
        for c in coins {
            l.segment(coin(c, w0), coin(c, loin), couleur);
        }
        return;
    }
    let centre = |p: [i32; 2]| plan.coin(p[0] as f32 + 0.5, p[1] as f32 + 0.5, w0);
    let pts = &e.polyligne.points;
    let suivant = e.point_de_trace();
    if let Some(c) = e.courbe_en_cours() {
        // **La courbe de la face**, fermée — une face l'est toujours —, la
        // souris comprise : c'est elle qui partira, donc elle bouge avec la
        // souris tout entière, d'un trait d'élastique. Les points posés, en
        // ambre : ce sont eux que la courbe ne quittera pas.
        if let Ok(r) = c.as_ref() {
            for w in r.windows(2) {
                l.segment(centre(w[0]), centre(w[1]), elastique);
            }
            if r.len() > 2 {
                l.segment(centre(r[r.len() - 1]), centre(r[0]), elastique);
            }
        }
        for &p in pts {
            let (u, v) = (p[0] as f32 + 0.25, p[1] as f32 + 0.25);
            l.segment(plan.coin(u, v, w0), plan.coin(u + 0.5, v + 0.5, w0), ambre);
            l.segment(plan.coin(u + 0.5, v, w0), plan.coin(u, v + 0.5, w0), ambre);
        }
    } else if !e.mode_de_trace.par_points() {
        // Une figure : son tour, fermé ; deux points : un segment, pas un
        // aller-retour ; un seul — la souris sur le premier coin — : rien.
        if let Some(Ok(r)) = e.figure_en_cours() {
            for w in r.windows(2) {
                l.segment(centre(w[0]), centre(w[1]), elastique);
            }
            if r.len() > 2 {
                l.segment(centre(r[r.len() - 1]), centre(r[0]), elastique);
            }
        }
        // Le rayon d'un cercle, d'un polygone ou d'un secteur, du centre à la
        // souris — refusée, la figure le garde : il dit pourquoi elle est
        // trop grande.
        // La boîte d'une ellipse, pâle : c'est elle que les coins désignent.
        if let (Some(&c), Some(q)) = (pts.first(), suivant) {
            if e.mode_de_trace.depuis_le_centre() {
                l.segment(centre(c), centre(q), elastique);
            } else if e.mode_de_trace == crate::gestes::ModeDeTrace::Ellipse {
                // Aplatie, la boîte est la figure elle-même : rien à ajouter.
                let r = crate::gestes::rectangle(c, q);
                if r.len() > 2 {
                    for i in 0..r.len() {
                        l.segment(centre(r[i]), centre(r[(i + 1) % r.len()]), boite_pale());
                    }
                }
            }
        }
    } else {
        for w in pts.windows(2) {
            l.segment(centre(w[0]), centre(w[1]), ambre);
        }
        if let (Some(&d), Some(q)) = (pts.last(), suivant) {
            if q != d {
                l.segment(centre(d), centre(q), elastique);
            }
        }
        // Une face est toujours fermée : sa fermeture se montre, légère.
        if pts.len() >= 3 {
            l.segment(centre(pts[pts.len() - 1]), centre(pts[0]), elastique);
        }
    }
    // La case visée : un carré SUR la face — une boîte aplatie tracerait
    // chaque côté deux fois, et quatre montants de longueur nulle.
    if let Some(q) = suivant {
        let (u, v) = (q[0] as f32, q[1] as f32);
        let c = [
            plan.coin(u, v, w0),
            plan.coin(u + 1.0, v, w0),
            plan.coin(u + 1.0, v + 1.0, w0),
            plan.coin(u, v + 1.0, w0),
        ];
        for (i, &a) in c.iter().enumerate() {
            l.segment(a, c[(i + 1) % 4], ambre);
        }
    }
}

/// **L'ouverture que le clic percerait** : la boîte qu'elle videra, en ambre
/// — ce qui sera ÉCRIT —, et pour une porte le côté où elle s'ouvre : un
/// trait du milieu du seuil vers son `facing`. Calculée par la même fonction
/// que le clic (`Etat::ouverture_visee`), donc l'aperçu ne peut pas montrer
/// une autre place que celle où elle tombera.
fn ouverture_en_cours(e: &crate::etat::Etat, l: &mut Lignes) {
    use tf_ops::elements::{self, Gabarit, GenreOuverture, Implantation};
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let Ok((imp, b)) = e.ouverture_visee() else {
        return;
    };
    let (min, max) = b.coins();
    l.contour(min, max, ambre);
    let Implantation::Ouverture {
        hote,
        segment,
        debut,
        retourne,
        ..
    } = imp
    else {
        return;
    };
    let Ok(Gabarit::Ouverture(g)) = e.type_ouverture.gabarit.normaliser() else {
        return;
    };
    if g.genre != GenreOuverture::Porte || g.remplissage.is_none() {
        return;
    }
    let doc = &e.elements.doc;
    let Some(mur) = doc.element(hote) else {
        return;
    };
    let Some(Gabarit::Mur(m)) = doc.type_(mur.type_id).map(|t| &t.gabarit) else {
        return;
    };
    let Ok(Some(baie)) = elements::baie(m, mur, &g, segment, debut, false) else {
        return;
    };
    let (dx, dz) = match elements::facing_de_porte(&baie, retourne) {
        "north" => (0.0, -1.0),
        "south" => (0.0, 1.0),
        "west" => (-1.0, 0.0),
        _ => (1.0, 0.0),
    };
    let y = min[1] + 0.05;
    let (cx, cz) = ((min[0] + max[0]) / 2.0, (min[2] + max[2]) / 2.0);
    // Du milieu du seuil jusqu'à un bloc et demi au-delà du nu du mur.
    let demi = if dx != 0.0 {
        (max[0] - min[0]) / 2.0
    } else {
        (max[2] - min[2]) / 2.0
    };
    let bout = [cx + dx * (demi + 1.5), y, cz + dz * (demi + 1.5)];
    l.segment([cx, y, cz], bout, ambre);
    // La pointe : deux barbes à 45°.
    let (px, pz) = (-dz, dx);
    for s in [-1.0f32, 1.0] {
        l.segment(
            bout,
            [
                bout[0] - dx * 0.4 + px * 0.4 * s,
                y,
                bout[2] - dz * 0.4 + pz * 0.4 * s,
            ],
            ambre,
        );
    }
}

/// La boîte d'une ellipse pendant son tracé : l'élastique, en plus pâle —
/// elle explique les deux clics, elle ne sera pas construite.
fn boite_pale() -> u32 {
    tf_render::rgba(255, 220, 140, 80)
}

/// Le tracé d'un mur ou d'une dalle : les points sur le plan, reliés par le
/// CENTRE des cases — c'est là que le générateur les prend —, et l'élastique
/// jusqu'au point que le prochain clic poserait. Un mur montre aussi son
/// sommet et ses montants : sa hauteur se voit avant d'être construite.
fn trace_en_cours(e: &crate::etat::Etat, l: &mut Lignes) {
    use crate::etat::Outil;
    use tf_ops::elements;
    const CHEVEU: f32 = 0.03;
    let ambre = tf_render::rgba(255, 196, 64, 255);
    let elastique = tf_render::rgba(255, 220, 140, 170);
    let y0 = e.plan.y as f32 + CHEVEU;
    // **La bande de Suivre**, ses deux bords à plat sur le plan : ce que le
    // profil couvrira, AU PLUS, avant le clic qui l'envoie. L'état dit s'il
    // y en a une — pas d'autre outil, deux points au moins.
    // Un tracé qui MONTE relève ses bords : la hauteur 0 est celle du plan
    // au premier clic.
    if let Some(Ok(d)) = e.directrice_en_cours() {
        if let Some(crate::etat::Bande::De(lo, hi)) = e.bande_de(&d) {
            let bleu = tf_render::rgba(120, 190, 255, 200);
            let y = e.hauteur_de_depart_du_trace() as f32 + CHEVEU;
            let au = |p: [f64; 3]| [p[0] as f32 + 0.5, y + p[1] as f32, p[2] as f32 + 0.5];
            for (a, b) in bords_releves(&d, lo, hi) {
                l.segment(au(a), au(b), bleu);
            }
        }
    }
    let haut = match e.outil {
        Outil::Mur => e.type_mur.hauteur().map(|h| e.plan.y as f32 + h as f32),
        _ => None,
    };
    let centre = |p: [i32; 2], y: f32| [p[0] as f32 + 0.5, y, p[1] as f32 + 0.5];
    let pts = &e.polyligne.points;
    let mut relier = |a: [i32; 2], b: [i32; 2], couleur: u32| {
        l.segment(centre(a, y0), centre(b, y0), couleur);
        if let Some(h) = haut {
            l.segment(centre(a, h), centre(b, h), couleur);
        }
    };
    // Les points d'un tracé de Suivre qui monte, à la hauteur du plan à leur
    // clic, et l'élastique jusqu'à la souris, sur le plan d'aujourd'hui. En
    // courbe, la courbe des points posés, chaque sommet à SA hauteur — celle
    // qui partira (`gestes::courbe`).
    if let (Outil::Suivre, true, Some(h)) = (
        e.outil,
        e.mode_de_trace.par_points(),
        e.polyligne.hauteurs(),
    ) {
        let (cp, ch) = match e.mode_de_trace {
            crate::gestes::ModeDeTrace::Courbe => crate::gestes::courbe(pts, Some(h), false)
                .ok()
                .and_then(|(p, h)| Some((p, h?)))
                .unwrap_or_else(|| (pts.clone(), h.to_vec())),
            _ => (pts.clone(), h.to_vec()),
        };
        let a = |i: usize| centre(cp[i], ch[i] as f32 + CHEVEU);
        for i in 1..cp.len() {
            l.segment(a(i - 1), a(i), ambre);
        }
        let a = |i: usize| centre(pts[i], h[i] as f32 + CHEVEU);
        let suivant = e.point_de_trace();
        if let (Some(i), Some(q)) = (pts.len().checked_sub(1), suivant) {
            if q != pts[i] {
                l.segment(a(i), centre(q, y0), elastique);
            }
        }
        if let Some(q) = suivant {
            carre_a_plat(l, q, y0, ambre);
        }
        return;
    }
    // **La figure en cours** : son tour jusqu'à la souris, d'un trait
    // d'élastique — et, pour un rectangle, ses montants : une pièce se voit
    // debout avant d'être construite. Une figure courbe a des dizaines de
    // sommets, autant de montants seraient une forêt : son sommet suffit.
    // L'arc d'un mur reste OUVERT : le mur ne posera pas sa corde.
    if !e.mode_de_trace.par_points() {
        if let Some(Ok(r)) = e.figure_en_cours() {
            let n = r.len();
            for w in r.windows(2) {
                relier(w[0], w[1], elastique);
            }
            if n > 2 && e.figure_fermee() {
                relier(r[n - 1], r[0], elastique);
            }
            // Un toit se montre DEBOUT : ses égouts, son faîtage, ses
            // arêtiers ou ses pignons, à la hauteur où il montera. Le filaire
            // ne sait dessiner que celui d'un rectangle.
            if let (Outil::Toit, crate::gestes::ModeDeTrace::Rectangle, Some(&a), Some(&b)) =
                (e.outil, e.mode_de_trace, r.first(), r.get(2).or(r.get(1)))
            {
                if let Ok(elements::Gabarit::Toit(g)) = e.type_toit.gabarit.normaliser() {
                    let o = e.orientation_du_toit(&r);
                    let montee = g.formes.as_ref().map_or(1.0, |h| h.pente as f32 / 2.0);
                    for (p, q) in filaire_toit(a, b, g.forme, o, g.debord, e.plan.y, montee) {
                        l.segment(p, q, elastique);
                    }
                }
            }
            if let (Some(h), true) = (haut, n <= 4) {
                for &p in &r {
                    l.segment(centre(p, y0), centre(p, h), elastique);
                }
            }
        }
        // Le rayon d'un cercle, d'un polygone ou d'un arc, du centre à la
        // souris ; la boîte d'une ellipse, pâle, à plat sur le plan.
        if let (Some(&c), Some(q)) = (pts.first(), e.point_de_trace()) {
            if e.mode_de_trace.depuis_le_centre() {
                l.segment(centre(c, y0), centre(q, y0), elastique);
            } else if e.mode_de_trace == crate::gestes::ModeDeTrace::Ellipse {
                let r = crate::gestes::rectangle(c, q);
                if r.len() > 2 {
                    for i in 0..r.len() {
                        l.segment(
                            centre(r[i], y0),
                            centre(r[(i + 1) % r.len()], y0),
                            boite_pale(),
                        );
                    }
                }
            }
        }
        if let Some(q) = e.point_de_trace() {
            carre_a_plat(l, q, y0, ambre);
        }
        return;
    }
    let suivant = e.point_de_trace();
    if let Some(c) = e.courbe_en_cours() {
        // **La courbe** jusqu'à la souris, telle qu'elle partira : la souris
        // en est un point, donc toute la courbe la suit, d'un trait
        // d'élastique — au sommet du mur aussi. Fermée pour une dalle ou un
        // toit, qui le sont toujours.
        if let Ok(r) = c.as_ref() {
            for w in r.windows(2) {
                relier(w[0], w[1], elastique);
            }
            if r.len() > 2 && matches!(e.outil, Outil::Dalle | Outil::Toit) {
                relier(r[r.len() - 1], r[0], elastique);
            }
        }
    } else {
        for w in pts.windows(2) {
            relier(w[0], w[1], ambre);
        }
        if let (Some(&d), Some(q)) = (pts.last(), suivant) {
            if q != d {
                relier(d, q, elastique);
            }
        }
        // Une dalle — et l'emprise d'un toit — est toujours fermée : sa
        // fermeture se montre, légère.
        if matches!(e.outil, Outil::Dalle | Outil::Toit) && pts.len() >= 3 {
            relier(pts[pts.len() - 1], pts[0], elastique);
        }
    }
    if let Some(h) = haut {
        for &p in pts {
            l.segment(centre(p, y0), centre(p, h), ambre);
        }
    }
    // La case que le prochain clic prendrait, à plat sur le plan.
    if let Some(q) = suivant {
        carre_a_plat(l, q, y0, ambre);
    }
}

/// **Les bords de la bande que Suivre balaierait**, à `dmin` et `dmax` du
/// tracé, en coordonnées de CASES — le centre de la case `(x, z)` est
/// `(x, z)` : les lignes que l'aperçu pose à plat sur le plan, par la règle
/// du champ du moteur (`tf_ops::suivre`). Une polyligne se décale tronçon
/// par tronçon, ses coins en ONGLET jusqu'à 120° de virage et ARRONDIS
/// au-delà du côté extérieur, ses deux bouts coupés net s'il est ouvert ;
/// un cercle et un arc ont pour bords leurs anneaux à `rayon + d`, l'arc
/// fermé par ses deux rayons ; une ellipse, celles des boîtes grandies de
/// `d` par côté. Un écart vient du champ, qui n'en rend jamais un qui
/// passe le centre : au pis −R pour un cercle (son centre), 1 − R pour un
/// arc (le sien n'est pas à lui), une couche d'une case pour une ellipse —
/// un bord y est un point ou un trait, jamais l'anneau d'en face. Croisé
/// au champ du moteur dans `tests/outils.rs`.
pub fn bords_de_bande(d: &tf_ops::suivre::Directrice, dmin: i64, dmax: i64) -> Vec<Vec<[f64; 2]>> {
    use std::f64::consts::{FRAC_PI_4, TAU};
    use tf_ops::suivre::Directrice;
    let ecarts: Vec<f64> = if dmin == dmax {
        vec![dmin as f64]
    } else {
        vec![dmin as f64, dmax as f64]
    };
    let anneau = |c: [f64; 2], rx: f64, rz: f64, a0: f64, a1: f64| -> Vec<[f64; 2]> {
        let n = ((a1 - a0).abs() / TAU * 8.0 * rx.max(rz))
            .ceil()
            .clamp(8.0, 720.0) as usize;
        (0..=n)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f64 / n as f64;
                [c[0] + rx * a.cos(), c[1] + rz * a.sin()]
            })
            .collect()
    };
    match d {
        Directrice::Polyligne { points, fermee } => {
            let mut v: Vec<Vec<[f64; 2]>> = ecarts
                .iter()
                .map(|&e| decaler_polyligne(points, *fermee, e))
                .collect();
            // Ouverte, elle s'arrête net : chaque bout se ferme d'un trait.
            if !fermee {
                let (a, b) = (v[0].clone(), v[v.len() - 1].clone());
                if let (Some(&a0), Some(&b0), Some(&a1), Some(&b1)) =
                    (a.first(), b.first(), a.last(), b.last())
                {
                    v.push(vec![a0, b0]);
                    v.push(vec![a1, b1]);
                }
            }
            v
        }
        Directrice::Cercle { centre, rayon } => {
            let c = [f64::from(centre[0]), f64::from(centre[1])];
            ecarts
                .iter()
                .map(|&e| f64::from(*rayon) + e)
                .map(|r| anneau(c, r, r, 0.0, TAU))
                .collect()
        }
        Directrice::Arc {
            centre,
            rayon,
            huitieme,
            angle,
        } => {
            let c = [f64::from(centre[0]), f64::from(centre[1])];
            let milieu = f64::from(*huitieme) * FRAC_PI_4;
            let demi = f64::from(*angle).to_radians() / 2.0;
            let (a0, a1) = (milieu - demi, milieu + demi);
            let r = |e: f64| f64::from(*rayon) + e;
            let mut v: Vec<Vec<[f64; 2]>> = ecarts
                .iter()
                .map(|&e| r(e))
                .map(|r| anneau(c, r, r, a0, a1))
                .collect();
            let (r0, r1) = (r(dmin as f64), r(dmax as f64));
            for a in [a0, a1] {
                let (x, z) = (a.cos(), a.sin());
                v.push(vec![
                    [c[0] + r0 * x, c[1] + r0 * z],
                    [c[0] + r1 * x, c[1] + r1 * z],
                ]);
            }
            v
        }
        Directrice::Ellipse { a, b } => {
            let c = [
                (f64::from(a[0]) + f64::from(b[0])) / 2.0,
                (f64::from(a[1]) + f64::from(b[1])) / 2.0,
            ];
            // La couche `d` a pour demi-axes `côté / 2 + d` ; ses cases ont
            // leur centre entre elle et la couche d'avant — la ligne passe
            // au milieu, un demi-bloc plus près.
            let (hx, hz) = (
                f64::from(a[0].abs_diff(b[0])) / 2.0,
                f64::from(a[1].abs_diff(b[1])) / 2.0,
            );
            ecarts
                .iter()
                .map(|&e| (hx + e, hz + e))
                .map(|(rx, rz)| anneau(c, rx, rz, 0.0, TAU))
                .collect()
        }
        // Monter ne change pas la bande à plat : celle de la base, que
        // `bords_releves` remonte.
        Directrice::Montante { base, .. } => bords_de_bande(base, dmin, dmax),
    }
}

/// **Les bords de la bande, RELEVÉS à la hauteur du tracé** — en segments
/// `([x, y, z], [x, y, z])`, `y` en blocs au-dessus du profil : chaque point
/// d'un bord prend la hauteur que le champ du moteur donne à SA case (celle
/// où l'aperçu le pose). Un point que le champ ne couvre pas — le bout d'un
/// arc, arrondi juste hors de son angle, et les deux points du trait qui le
/// ferme — prend celle du point couvert le plus PROCHE, sur n'importe quel
/// bord : sinon le trait du bout d'un colimaçon retomberait au pied. Une
/// hélice se dessine une fois par tour, un pas plus haut ; là où sa marche
/// retombe — au départ —, le trait rejoint le tour SUIVANT au lieu de
/// redescendre : l'hélice se lit d'un seul tenant. À plat, tout est à 0.
pub fn bords_releves(
    d: &tf_ops::suivre::Directrice,
    dmin: i64,
    dmax: i64,
) -> Vec<([f64; 3], [f64; 3])> {
    let champ = d.champ();
    let (tours, pas) = champ.repetitions();
    let (tours, pas) = (i64::from(tours), pas as f64);
    let bords = bords_de_bande(d, dmin, dmax);
    let lu: Vec<Vec<Option<i64>>> = bords
        .iter()
        .map(|bord| {
            bord.iter()
                .map(|p| {
                    champ
                        .ecart(p[0].round() as i64, p[1].round() as i64)
                        .map(|e| e.y)
                })
                .collect()
        })
        .collect();
    let connus: Vec<([f64; 2], i64)> = bords
        .iter()
        .zip(&lu)
        .flat_map(|(bord, h)| bord.iter().zip(h).filter_map(|(&p, h)| h.map(|y| (p, y))))
        .collect();
    let le_plus_proche = |p: [f64; 2]| {
        connus
            .iter()
            .min_by(|a, b| {
                let d = |q: [f64; 2]| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
                d(a.0).total_cmp(&d(b.0))
            })
            .map_or(0, |c| c.1)
    };
    let mut v = Vec::new();
    for (bord, h) in bords.iter().zip(&lu) {
        let h: Vec<f64> = bord
            .iter()
            .zip(h)
            .map(|(&p, y)| y.unwrap_or_else(|| le_plus_proche(p)) as f64)
            .collect();
        let au = |i: usize, dy: f64| [bord[i][0], h[i] + dy, bord[i][1]];
        for i in 1..bord.len() {
            let saut = h[i] - h[i - 1];
            for k in 0..tours {
                let dy = k as f64 * pas;
                // Seule une hélice saute — au départ ; une rampe se dessine
                // d'un bout à l'autre.
                if pas == 0.0 || saut.abs() * 2.0 <= pas {
                    v.push((au(i - 1, dy), au(i, dy)));
                } else if k + 1 < tours {
                    // Le départ : on passe au tour suivant, dans le sens
                    // où la marche monte.
                    let (a, b) = if saut < 0.0 {
                        (dy, dy + pas)
                    } else {
                        (dy + pas, dy)
                    };
                    v.push((au(i - 1, a), au(i, b)));
                }
            }
        }
    }
    v
}

/// Une polyligne décalée de `d` à DROITE du sens de marche (`d < 0` : à
/// gauche) — l'iso-ligne du champ de Suivre : chaque tronçon parallèle à
/// lui-même, chaque coin à l'intersection de ses deux voisins (l'onglet,
/// `max(du, dw)` côté extérieur), sauf au-delà de 120° de virage côté
/// extérieur, où le champ prend la distance au coin : un arc de rayon `|d|`.
/// À l'intérieur d'un virage serré, l'intersection file loin du coin ;
/// au-delà du plus court des deux tronçons, d'autres candidats répondent,
/// et l'aperçu la ramène sur la bissectrice, au bout du plus court.
fn decaler_polyligne(points: &[[i32; 2]], fermee: bool, d: f64) -> Vec<[f64; 2]> {
    use std::f64::consts::{PI, TAU};
    let p: Vec<[f64; 2]> = points
        .iter()
        .map(|q| [f64::from(q[0]), f64::from(q[1])])
        .collect();
    let n = p.len();
    if n < 2 {
        return Vec::new();
    }
    let m = if fermee { n } else { n - 1 };
    // Chaque tronçon : sa direction unitaire et sa longueur.
    let t: Vec<([f64; 2], f64)> = (0..m)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let (x, z) = (b[0] - a[0], b[1] - a[1]);
            let l = x.hypot(z);
            ([x / l, z / l], l)
        })
        .collect();
    // À droite du sens de marche : vers l'est, c'est le sud.
    let droite = |t: [f64; 2]| [-t[1], t[0]];
    let coin = |v: &mut Vec<[f64; 2]>,
                s: [f64; 2],
                (tu, lu): ([f64; 2], f64),
                (tw, lw): ([f64; 2], f64)| {
        let (nu, nw) = (droite(tu), droite(tw));
        let ps = tu[0] * tw[0] + tu[1] * tw[1];
        let tour = tu[0] * tw[1] - tu[1] * tw[0];
        if ps >= -0.5 || d * tour >= 0.0 {
            let mut k = d / (1.0 + ps);
            // Le long des tronçons, l'onglet est à `|k × tour|` du coin.
            let recul = (k * tour).abs();
            if d * tour > 0.0 && recul > lu.min(lw) {
                k *= lu.min(lw) / recul;
            }
            v.push([s[0] + k * (nu[0] + nw[0]), s[1] + k * (nu[1] + nw[1])]);
        } else {
            let a0 = (d * nu[1]).atan2(d * nu[0]);
            let mut da = (d * nw[1]).atan2(d * nw[0]) - a0;
            if da > PI {
                da -= TAU;
            } else if da < -PI {
                da += TAU;
            }
            let pas = ((da.abs() / (PI / 16.0)).ceil() as usize).max(1);
            for k in 0..=pas {
                let a = a0 + da * k as f64 / pas as f64;
                v.push([s[0] + d.abs() * a.cos(), s[1] + d.abs() * a.sin()]);
            }
        }
    };
    let mut v = Vec::new();
    if fermee {
        for i in 0..n {
            coin(&mut v, p[i], t[(i + n - 1) % n], t[i]);
        }
        if let Some(&f) = v.first() {
            v.push(f);
        }
    } else {
        let (n0, n1) = (droite(t[0].0), droite(t[m - 1].0));
        v.push([p[0][0] + d * n0[0], p[0][1] + d * n0[1]]);
        for i in 1..n - 1 {
            coin(&mut v, p[i], t[i - 1], t[i]);
        }
        v.push([p[n - 1][0] + d * n1[0], p[n - 1][1] + d * n1[1]]);
    }
    v
}

/// Le carré de la case `q` à plat sur le plan horizontal `y` : quatre côtés
/// — une boîte aplatie (`Lignes::contour`) tracerait chacun deux fois, et
/// quatre montants de longueur nulle.
fn carre_a_plat(l: &mut Lignes, q: [i32; 2], y: f32, couleur: u32) {
    let (x, z) = (q[0] as f32, q[1] as f32);
    let c = [
        [x, y, z],
        [x + 1.0, y, z],
        [x + 1.0, y, z + 1.0],
        [x, y, z + 1.0],
    ];
    for i in 0..4 {
        l.segment(c[i], c[(i + 1) % 4], couleur);
    }
}

/// **Le filaire d'un toit tracé en rectangle** — ses égouts, son faîtage,
/// ses arêtiers ou ses pignons, à la hauteur où il montera : un toit se juge
/// DEBOUT, avant d'être posé. `a` et `b` sont deux coins opposés de
/// l'emprise, en cases ; le filaire est en coordonnées du SOLIDE (un bloc va
/// de `x` à `x + 1`), sur le plan à 45° que les marches dessinent — au ras de
/// leurs creux, donc au ras exact du faîtage, quelle que soit la parité.
/// `montee` est ce que le pan gagne par bloc : 1 pour les escaliers, la
/// moitié de la pente d'un toit en formes, qui monte en demi-blocs.
pub fn filaire_toit(
    a: [i32; 2],
    b: [i32; 2],
    forme: tf_ops::toit::FormeToit,
    orientation: tf_ops::toit::Orientation,
    debord: u32,
    base: i32,
    montee: f32,
) -> Vec<([f32; 3], [f32; 3])> {
    use tf_ops::toit::{FormeToit, Orientation};
    let d = debord.min(tf_ops::toit::DEBORD_MAX) as f32;
    let x0 = a[0].min(b[0]) as f32 - d;
    let x1 = a[0].max(b[0]) as f32 + 1.0 + d;
    let z0 = a[1].min(b[1]) as f32 - d;
    let z1 = a[1].max(b[1]) as f32 + 1.0 + d;
    let bas = base as f32 - d * montee;
    let (w, p) = (x1 - x0, z1 - z0);
    let at = |c: [f32; 2], y: f32| [c[0], y, c[1]];
    let coins = [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
    // Les égouts : le bord bas, tout autour.
    let mut v: Vec<([f32; 3], [f32; 3])> = (0..4)
        .map(|i| (at(coins[i], bas), at(coins[(i + 1) % 4], bas)))
        .collect();
    let nord_sud = matches!(orientation, Orientation::Nord | Orientation::Sud);
    match forme {
        FormeToit::DeuxPans if nord_sud => {
            let (zm, haut) = ((z0 + z1) / 2.0, bas + montee * p / 2.0);
            v.push(([x0, haut, zm], [x1, haut, zm]));
            for x in [x0, x1] {
                v.push(([x, bas, z0], [x, haut, zm]));
                v.push(([x, haut, zm], [x, bas, z1]));
            }
        }
        FormeToit::DeuxPans => {
            let (xm, haut) = ((x0 + x1) / 2.0, bas + montee * w / 2.0);
            v.push(([xm, haut, z0], [xm, haut, z1]));
            for z in [z0, z1] {
                v.push(([x0, bas, z], [xm, haut, z]));
                v.push(([xm, haut, z], [x1, bas, z]));
            }
        }
        FormeToit::Croupe => {
            // Le faîtage : ce qui reste de la longueur une fois les deux
            // croupes montées ; un carré n'en a pas, c'est une pointe.
            let demi = w.min(p) / 2.0;
            let haut = bas + montee * demi;
            let (f0, f1) = if w >= p {
                let zm = (z0 + z1) / 2.0;
                ([x0 + demi, haut, zm], [x1 - demi, haut, zm])
            } else {
                let xm = (x0 + x1) / 2.0;
                ([xm, haut, z0 + demi], [xm, haut, z1 - demi])
            };
            if f0 != f1 {
                v.push((f0, f1));
            }
            // Les arêtiers : chaque angle monte au bout de faîtage le plus
            // proche.
            let loin = |c: [f32; 2], f: [f32; 3]| (c[0] - f[0]).hypot(c[1] - f[2]);
            for c in coins {
                let bout = if loin(c, f0) <= loin(c, f1) { f0 } else { f1 };
                v.push((at(c, bas), bout));
            }
        }
        FormeToit::Appentis => {
            // Le bord HAUT est à l'opposé de celui que le pan regarde.
            let (bas_a, bas_b, haut_a, haut_b, montee_du_pan) = match orientation {
                Orientation::Sud => ([x0, z1], [x1, z1], [x0, z0], [x1, z0], p),
                Orientation::Nord => ([x0, z0], [x1, z0], [x0, z1], [x1, z1], p),
                Orientation::Est => ([x1, z0], [x1, z1], [x0, z0], [x0, z1], w),
                Orientation::Ouest => ([x0, z0], [x0, z1], [x1, z0], [x1, z1], w),
            };
            let haut = bas + montee_du_pan * montee;
            v.push((at(haut_a, haut), at(haut_b, haut)));
            v.push((at(bas_a, bas), at(haut_a, haut)));
            v.push((at(bas_b, bas), at(haut_b, haut)));
        }
    }
    v
}
