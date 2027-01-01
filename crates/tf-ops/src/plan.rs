//! La répartition à TROIS ÉTAGES — le cœur de la promesse de performance.
//!
//! Une section Anvil porte une palette et 4 096 indices. Presque toutes les
//! opérations WorldEdit s'expriment sur la palette seule. Le chemin rapide
//! n'est donc pas « itérer plus vite », c'est **ne pas itérer** :
//!
//! | Étage | Quand | Coût |
//! |---|---|---|
//! | **Rien** | le masque n'accepte aucune entrée de la palette | O(palette) |
//! | **Section** | section couverte, et le résultat est UNIFORME | O(1) |
//! | **Palette** | section couverte, correspondance état → état | O(palette) |
//! | **Bloc** | bordure de sélection, ou motif qui dépend de la position | O(blocs) |
//!
//! Mesuré dans le prototype sur 100 663 296 blocs : **0,26 ms par palette
//! contre 26,8 ms par bloc**, et 11 718 ms pour le moteur JS.
//!
//! ## Le piège qui a failli coûter tout le gain
//!
//! L'étage palette ne **dédoublonne pas**. Sur du vrai terrain, une section qui
//! contient de la pierre contient presque toujours de la terre : remplacer
//! l'une par l'autre fusionnerait deux entrées, ce qui obligerait à remapper
//! les 4 096 indices. Mesuré, le chemin rapide ne se déclenchait sur AUCUNE
//! section et l'étage palette retombait au niveau de l'étage bloc.
//!
//! Or Anvil n'interdit pas deux entrées identiques : le jeu lit
//! `palette[indice]` et obtient un état valide dans les deux cas. En laissant
//! le doublon, la longueur ne bouge pas, donc `bits` non plus, donc aucun
//! indice n'est touché. Le compactage se fait à l'écriture — jamais ici.
//!
//! **Corollaire dangereux :** la palette peut donc contenir le même état deux
//! fois. Tout ce qui y cherche un état doit chercher TOUTES les occurrences,
//! jamais la première.

use std::collections::BTreeSet;
use tf_anvil::entites::Entite;
use tf_anvil::section::VOL;
use tf_anvil::Biomes;
use tf_anvil::{Section, StateId};

use tf_world::coords::{BBox, ChunkPos, LocalBox, SectionPos};

use crate::colonnes::{Colonnes, Portee};
use crate::forme::{Couverture, Forme};
use crate::masque::Masque;
use crate::motif::{Compile, Motif, Tireur};

/// Par où une opération est passée sur une section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etage {
    /// Rien à faire : le masque n'accepte aucune entrée de la palette.
    Rien,
    /// O(1) : la section devient homogène.
    Section,
    /// O(palette) : on réécrit des entrées, pas des indices.
    Palette,
    /// O(blocs) : il faut lire chaque case.
    Bloc,
    /// O(complément) : une section que la sélection ne couvre qu'en partie,
    /// et une opération qui s'exprime sur la palette — les entrées changent
    /// dans la palette, et seules les cases HORS de la sélection sont
    /// repointées vers un doublon qui garde leur état
    /// (`Section::changer_dans`). Ni dépack, ni repack.
    Complement,
}

/// Ce qu'une opération a fait à une section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rapport {
    pub etage: Etage,
    /// Combien de blocs ont VRAIMENT changé d'état.
    ///
    /// `None` quand on ne l'a pas compté — compter à l'étage palette coûte
    /// exactement le parcours qu'on vient d'éviter, et c'est un choix de
    /// l'appelant, pas une fatalité. Voir `Plan::compter`.
    pub blocs: Option<u64>,
    /// Ce que l'opération a pu écrire, en coordonnées MONDE.
    ///
    /// C'est une borne SUPÉRIEURE honnête : l'instantané d'annulation et le
    /// remaillage s'y fient, et `tf-anvil` compare les octets, donc une
    /// opération qui n'a rien changé n'écrit rien même si ses bornes sont
    /// larges. Trop étroites, en revanche, et on perdrait de quoi annuler.
    pub bornes: Option<BBox>,
}

impl Rapport {
    pub const RIEN: Rapport = Rapport {
        etage: Etage::Rien,
        blocs: Some(0),
        bornes: None,
    };
}

/// Une opération compilée : un masque, un motif, une graine.
///
/// C'est une DONNÉE, pas une fermeture — c'est la couture qui permettra à un
/// greffon de décrire une opération sans que le cœur perde le droit de choisir
/// son étage.
#[derive(Debug, Clone)]
pub struct Plan {
    pub masque: Masque,
    pub motif: Motif,
    pub seed: u64,
    /// Compter les blocs modifiés exactement.
    ///
    /// **Coûteux à l'étage palette**, où c'est le parcours qu'on vient
    /// d'économiser. Laissé au choix de l'appelant : une interface qui affiche
    /// « 12 345 blocs » le veut, un script qui enchaîne vingt opérations non.
    pub compter: bool,
    /// Le VOLUME visé à l'intérieur de la sélection.
    ///
    /// `Forme::Boite` — le défaut — ne coûte rien : le test par bloc n'est
    /// même pas branché, et une section entièrement couverte garde son étage
    /// palette. Une sphère, elle, répond par SECTION avant de répondre par
    /// case : c'est le même chemin rapide que le masque, sur l'autre axe.
    pub forme: Forme,
}

/// Ce qu'une opération sait faire d'une section.
///
/// Un `Plan` en est une, et c'est la seule qui sache choisir un étage : masque
/// et motif sont des données, donc le cœur peut décider de NE PAS itérer. Mais
/// toutes les opérations ne s'expriment pas ainsi — un collage lit un extrait,
/// une déformation lit ses voisins — et celles-là ont quand même besoin du
/// staging, du journal, du recollement par plages et de la parallélisation par
/// chunk.
///
/// D'où ce trait : `tf-ops/src/edition.rs` est la jonction, et elle doit être
/// écrite une fois. Le coût de la répartition dynamique est UNE indirection
/// par section — 24 576 sur une région pleine, contre 1,38 ms de travail.
///
/// `Sync` parce que la chaîne tourne sur tous les cœurs, et que c'est cette
/// parallélisation qui vaut × 3,65.
pub trait Operation: Sync {
    /// Applique l'opération à une section, et dit par quel étage elle est
    /// passée. `sel` et `pos` sont en coordonnées MONDE.
    fn appliquer(&self, section: &mut Section, sel: &BBox, pos: SectionPos) -> Rapport;

    /// Applique l'opération à une section, avec l'interner de TRAVAIL du fil.
    ///
    /// C'est ce que la jonction appelle ; le défaut renvoie à `appliquer`,
    /// parce que presque toute opération décide sur des identifiants qu'elle
    /// connaît d'avance. Celles qui décident sur le NOM d'un état — « tout ce
    /// qui est en chêne » — ne le peuvent pas : un état que ce chunk fait
    /// découvrir n'existe que dans la copie de l'interner de ce fil
    /// (`edition::un_chunk`), et ce qu'elles y internent n'en sort pas — le
    /// fichier porte des noms, pas des identifiants.
    fn appliquer_nommee(
        &self,
        section: &mut Section,
        sel: &BBox,
        pos: SectionPos,
        interner: &mut tf_anvil::Interner,
    ) -> Rapport {
        let _ = interner;
        self.appliquer(section, sel, pos)
    }

    /// La block entity d'une case que l'opération a RÉÉCRITE reste-t-elle ?
    ///
    /// Non par défaut, et c'est la jonction qui l'applique : une case qui
    /// change d'état perd ce qui l'habitait — un `//set` écrase un coffre, il
    /// ne le déplace pas. Une opération qui ne change que le NOM d'un bloc
    /// (un panneau de chêne devenu sapin) répond oui : le texte appartient au
    /// bloc, pas à son essence.
    fn garde_entites(&self) -> bool {
        false
    }

    /// L'opération compte-t-elle les blocs modifiés ?
    ///
    /// Compter coûte × 21 à l'étage palette : c'est un choix de l'appelant,
    /// jamais un service rendu d'office.
    fn compte(&self) -> bool;

    /// Les block entities que l'opération POSE dans ce chunk, en coordonnées
    /// MONDE. Chacune prend la place de celle qui occupait sa case.
    ///
    /// **Le RETRAIT n'est pas ici**, et c'est délibéré. Une entité dont la
    /// case a changé d'état part avec son bloc : c'est vrai de toute opération
    /// qui écrit, donc `edition.rs` le fait une fois pour toutes plutôt que de
    /// le confier à chaque implémentation — où il finirait par manquer dans la
    /// seule qui compte. Ce qu'une opération sait, et qu'elle seule sait,
    /// c'est ce qu'elle APPORTE.
    ///
    /// Le défaut — rien — est le bon pour tout ce qui ne déplace pas de blocs :
    /// `//set`, `//replace`, un lissage. Ces opérations écrasent des coffres,
    /// elles n'en posent pas.
    fn entites_posees(&self, chunk: ChunkPos) -> Vec<Entite> {
        let _ = chunk;
        Vec::new()
    }

    /// Ce que l'opération a besoin de LIRE pour décider.
    ///
    /// `Section` par défaut, et c'est le seul qui donne accès aux étages
    /// `Section` et `Palette` : ils supposent qu'une section se décide seule.
    /// Déclarer `Colonne` fait décoder tout le chunk d'un coup et ferme les
    /// chemins rapides — à ne demander que pour ce qui en a vraiment besoin.
    fn portee(&self) -> Portee {
        Portee::Section
    }

    /// L'opération touche-t-elle les BIOMES ?
    ///
    /// Faux par défaut, et ce n'est pas de la paresse : les biomes sont une
    /// seconde palette par section, et les décoder pour un `//replace` qui
    /// n'y touchera pas serait payer deux fois la lecture d'un monde. Celles
    /// qui répondent vrai voient `appliquer_biomes` appelée pour chaque
    /// section que la sélection atteint.
    fn touche_biomes(&self) -> bool {
        false
    }

    /// Modifie les biomes d'une section. Rend vrai si quelque chose a changé.
    ///
    /// La grille est celle des biomes — 4 × 4 × 4 cellules par section, une
    /// pour 4 × 4 × 4 blocs — et pas celle des blocs. Les confondre écrirait
    /// un biome soixante-quatre fois trop petit, ce qui se voit comme un
    /// damier et ne désigne pas la cause.
    fn appliquer_biomes(&self, b: &mut Biomes, sel: &BBox, pos: SectionPos) -> bool {
        let _ = (b, sel, pos);
        false
    }

    /// Appliquée à tout un chunk, quand la portée l'exige.
    ///
    /// Jamais appelée pour une portée `Section` : c'est `edition.rs` qui
    /// choisit d'après `portee()`. Le défaut PANIQUE plutôt que de ne rien
    /// faire — déclarer une portée qu'on n'implémente pas est une faute
    /// d'écriture, et une opération qui ne ferait silencieusement rien serait
    /// exactement le genre d'absence qui ne se voit pas.
    fn appliquer_colonnes(&self, c: &mut Colonnes, sel: &BBox, chunk: ChunkPos) -> Rapport {
        let _ = (c, sel, chunk);
        unreachable!("portée `Colonne` déclarée sans `appliquer_colonnes`")
    }

    /// **Les SEULS chunks où l'opération peut écrire**, quand elle le sait.
    ///
    /// `None` — le défaut — veut dire : tous ceux de la sélection. Une
    /// muraille autour d'une ville n'écrit que son tour, et sans ça la jonction
    /// décompressait chaque chunk de sa BOÎTE pour l'y chercher : mesuré
    /// (`examples/suivre.rs`), 12 769 chunks décodés pour 448 écrits.
    ///
    /// C'est une PROMESSE, pas un conseil : un chunk hors de l'ensemble n'est
    /// ni lu, ni créé, ni compté — présent comme absent —, et une région qui
    /// n'en porte aucun n'est pas même ouverte. L'opération ne doit donc rien
    /// avoir à y écrire, entités comprises. Une opération ne le dit pas
    /// elle-même : on l'enveloppe dans une [`Visee`], qui le dit pour elle.
    fn chunks_vises(&self) -> Option<&BTreeSet<ChunkPos>> {
        None
    }
}

/// **Une opération, et les seuls chunks où elle écrit** — la promesse
/// d'[`Operation::chunks_vises`], posée du dehors par qui la connaît : un
/// collage sait où son extrait n'est pas que de l'air (`Collage::chunks_ecrits`),
/// un mur typé sait les sections de ses cases.
///
/// Elle TRANSMET tout le reste, méthode par méthode. Une méthode du trait
/// qu'elle oublierait prendrait son défaut, et l'opération enveloppée
/// cesserait de faire ce qu'elle fait sans un mot : une méthode ajoutée au
/// trait s'ajoute ici, et `la_visee_ne_change_que_ce_qu_on_decode`
/// (`tests/edition.rs`) croise le monde écrit avec et sans elle.
pub struct Visee<'a> {
    pub op: &'a dyn Operation,
    pub chunks: BTreeSet<ChunkPos>,
}

impl Operation for Visee<'_> {
    fn appliquer(&self, section: &mut Section, sel: &BBox, pos: SectionPos) -> Rapport {
        self.op.appliquer(section, sel, pos)
    }

    fn appliquer_nommee(
        &self,
        section: &mut Section,
        sel: &BBox,
        pos: SectionPos,
        interner: &mut tf_anvil::Interner,
    ) -> Rapport {
        self.op.appliquer_nommee(section, sel, pos, interner)
    }

    fn garde_entites(&self) -> bool {
        self.op.garde_entites()
    }

    fn compte(&self) -> bool {
        self.op.compte()
    }

    fn entites_posees(&self, chunk: ChunkPos) -> Vec<Entite> {
        self.op.entites_posees(chunk)
    }

    fn portee(&self) -> Portee {
        self.op.portee()
    }

    fn touche_biomes(&self) -> bool {
        self.op.touche_biomes()
    }

    fn appliquer_biomes(&self, b: &mut Biomes, sel: &BBox, pos: SectionPos) -> bool {
        self.op.appliquer_biomes(b, sel, pos)
    }

    fn appliquer_colonnes(&self, c: &mut Colonnes, sel: &BBox, chunk: ChunkPos) -> Rapport {
        self.op.appliquer_colonnes(c, sel, chunk)
    }

    fn chunks_vises(&self) -> Option<&BTreeSet<ChunkPos>> {
        Some(&self.chunks)
    }
}

impl Operation for Plan {
    fn appliquer(&self, section: &mut Section, sel: &BBox, pos: SectionPos) -> Rapport {
        Plan::appliquer(self, section, sel, pos)
    }

    fn compte(&self) -> bool {
        self.compter
    }
}

impl Plan {
    pub fn nouveau(masque: Masque, motif: Motif) -> Plan {
        Plan {
            masque,
            motif,
            seed: 0,
            compter: false,
            forme: Forme::Boite,
        }
    }

    /// Restreint le plan à une forme.
    pub fn dans(mut self, forme: Forme) -> Plan {
        self.forme = forme;
        self
    }

    /// La sélection à passer à `appliquer` : celle qu'on demande, resserrée
    /// sur la forme.
    ///
    /// **Une opération ne paie que sa PORTÉE.** Une sphère de rayon 20 posée
    /// dans une sélection « tout le build » ne doit pas faire parcourir le
    /// build — c'est le piège `warmup(extent)` d'`ExeWorldEdit`, qui faisait
    /// payer 5,2 s pour soixante-deux blocs.
    pub fn portee(&self, sel: &BBox) -> BBox {
        match self.forme.bornes() {
            Some(b) => sel.intersection(&b).unwrap_or(*sel),
            None => *sel,
        }
    }

    pub fn avec_seed(mut self, seed: u64) -> Plan {
        self.seed = seed;
        self
    }

    pub fn en_comptant(mut self) -> Plan {
        self.compter = true;
        self
    }

    /// L'étage que cette opération prendra sur cette section — sans rien
    /// modifier.
    ///
    /// Publique parce qu'un plan doit pouvoir s'EXPLIQUER : c'est ce qui permet
    /// à un bench de vérifier que le chemin rapide s'est vraiment déclenché, au
    /// lieu de le supposer. C'est exactement l'erreur que le prototype a faite
    /// une fois, et la mesure a dit « 0 sections rapides sur 9 216 ».
    pub fn etage(&self, section: &Section, sel: &BBox, pos: SectionPos) -> Etage {
        self.etage_et_couverture(section, sel, pos).0
    }

    /// L'étage ET ce que la forme a dit de la section.
    ///
    /// Les deux sortent ensemble parce qu'ils se calculent ensemble :
    /// `appliquer` a besoin des deux, et les demander séparément payait deux
    /// fois le seul coût que les formes ajoutent.
    ///
    /// **L'ordre des tests est un choix de performance.** La forme n'est
    /// consultée qu'APRÈS le masque : sur un `//replace` visant un bloc rare,
    /// 999 sections sur 1 000 sont écartées par la palette, et leur faire
    /// calculer une couverture qu'on n'utilisera pas coûtait 6 % du
    /// `cible_absente`. Ce qui ne coûte rien passe en premier.
    fn etage_et_couverture(
        &self,
        section: &Section,
        sel: &BBox,
        pos: SectionPos,
    ) -> (Etage, Couverture) {
        // `Dehors` en repli : l'étage `Rien` ne s'en sert pas, et c'est la
        // valeur qui ne peut pas faire écrire par erreur.
        if self.motif.est_muet() || section.palette.is_empty() {
            return (Etage::Rien, Couverture::Dehors);
        }
        if self.masque.n_accepte_rien(&section.palette) {
            return (Etage::Rien, Couverture::Dehors);
        }
        // La forme répond pour les 4 096 cases d'un coup. « Dehors » est le
        // cas le plus fréquent sur une sphère — 48 % de sa boîte englobante —
        // et il évite jusqu'au parcours.
        let couverture = self.forme.couverture(pos);
        if couverture == Couverture::Dehors {
            return (Etage::Rien, couverture);
        }
        // Une sélection qui MANQUE la section n'y écrit rien, quoi que dise
        // la forme : le verdict le dit, au lieu d'annoncer un étage bloc que
        // `appliquer` quitte aussitôt. C'est le cas de toutes les sections
        // d'un chunk au-dessus et au-dessous de la sélection.
        let bordee = if sel.covers_section(pos) {
            None
        } else {
            match sel.clip_to_section(pos) {
                Some(zone) => Some(zone),
                None => return (Etage::Rien, Couverture::Dehors),
            }
        };
        if couverture == Couverture::Partielle {
            return (Etage::Bloc, couverture);
        }
        if let Some(zone) = bordee {
            return (self.etage_borde(section, zone, pos), couverture);
        }
        let etage = match self.uniforme_sur(pos) {
            None => Etage::Bloc,
            Some(_) if self.masque.accepte_toute(&section.palette) => Etage::Section,
            Some(_) => Etage::Palette,
        };
        (etage, couverture)
    }

    /// **L'état que le motif pose dans TOUTE cette section, s'il n'en pose
    /// qu'un** : un bloc seul, partout ; un dégradé, là où la section tient
    /// entière dans une bande pure (`TirageDegrade::bande_de_la_boite`). C'est
    /// ce qui ouvre au dégradé les étages section, palette et complément —
    /// et le verdict le lit sans rien dépacker : c'est une question sur la
    /// GÉOMÉTRIE de la section, pas sur ses cases.
    fn uniforme_sur(&self, pos: SectionPos) -> Option<StateId> {
        match &self.motif {
            Motif::Degrade(d) => {
                let min = [pos.x * 16, pos.y * 16, pos.z * 16];
                let max = min.map(|v| v + 15);
                let i = d.compiler().bande_de_la_boite(min, max)?;
                d.bandes().get(i).map(|&(_, id)| id)
            }
            m => m.uniforme(),
        }
    }

    /// **L'étage d'une section que la SÉLECTION ne couvre qu'en partie** — la
    /// forme, elle, la contient entière. Le complément quand il paie et
    /// qu'il est sûr de s'appliquer, l'étage bloc sinon.
    ///
    /// Il paie quand la sélection couvre au moins la MOITIÉ de la section :
    /// il coûte ce qui est dehors, l'étage bloc ce qui est dedans. Il
    /// s'applique à une opération dont le motif est uniforme — la palette dit
    /// tout —, sur une section que `Section::complement_possible` accepte :
    /// la règle que `changer_dans` relit, donc il ne refusera jamais ce que
    /// ce verdict accepte, et `etage` dit vrai sans rien dépacker.
    fn etage_borde(&self, section: &Section, zone: LocalBox, pos: SectionPos) -> Etage {
        let Some(cible) = self.uniforme_sur(pos) else {
            return Etage::Bloc;
        };
        let couverts = (zone.x1 - zone.x0 + 1) * (zone.y1 - zone.y0 + 1) * (zone.z1 - zone.z0 + 1);
        if 2 * couverts < VOL {
            return Etage::Bloc;
        }
        let table = self.masque.table(&section.palette);
        let changent = section
            .palette
            .iter()
            .enumerate()
            .filter(|&(i, &e)| table[i] && e != cible)
            .count();
        if section.complement_possible(changent) {
            Etage::Complement
        } else {
            Etage::Bloc
        }
    }

    /// Applique l'opération à une section.
    pub fn appliquer(&self, section: &mut Section, sel: &BBox, pos: SectionPos) -> Rapport {
        let (etage, couverture) = self.etage_et_couverture(section, sel, pos);
        match etage {
            Etage::Rien => Rapport::RIEN,
            Etage::Section => {
                let cible = self.uniforme_sur(pos).expect("l'étage section l'exige");
                let avant = self.compter.then(|| section.count_of(cible) as u64);
                section.set_uniform(cible);
                Rapport {
                    etage,
                    blocs: avant.map(|deja| VOL as u64 - deja),
                    bornes: bornes_de(sel, pos, LocalBox::PLEINE),
                }
            }
            Etage::Palette => {
                let cible = self.uniforme_sur(pos).expect("l'étage palette l'exige");
                // La table du masque devient celle des entrées qui CHANGENT :
                // une entrée qui valait déjà la cible est acceptée et ne
                // change rien — la compter annonçait des cases qui n'avaient
                // pas bougé (trouvé par le croisement au hasard du
                // complément : 873 annoncées pour 813).
                let mut changent = self.masque.table(&section.palette);
                // **Sans dédoublonnage** : on écrase l'entrée sur place. La
                // longueur ne bouge pas, donc `bits` non plus, donc aucun des
                // 4 096 indices n'est touché.
                let mut touchees = false;
                for (change, e) in changent.iter_mut().zip(section.palette.iter_mut()) {
                    if *change && *e == cible {
                        *change = false;
                    } else if *change {
                        *e = cible;
                        touchees = true;
                    }
                }
                let blocs = self.compter.then(|| {
                    if !touchees {
                        return 0;
                    }
                    // Le coût qu'on vient d'éviter, payé sciemment — sur les
                    // mots packés, sans dépacker, tant que peu d'entrées
                    // changent.
                    section.compter_marquees(&changent)
                });
                Rapport {
                    etage,
                    blocs,
                    bornes: touchees
                        .then(|| bornes_de(sel, pos, LocalBox::PLEINE))
                        .flatten(),
                }
            }
            Etage::Complement => {
                let cible = self.uniforme_sur(pos).expect("l'étage complément l'exige");
                let zone = sel
                    .clip_to_section(pos)
                    .expect("l'étage complément l'exige");
                let table = self.masque.table(&section.palette);
                let boite = [[zone.x0, zone.y0, zone.z0], [zone.x1, zone.y1, zone.z1]];
                let blocs = section
                    .changer_dans(&table, cible, boite)
                    .expect("le verdict de l'étage garantit qu'il s'applique");
                Rapport {
                    etage,
                    blocs: Some(blocs),
                    bornes: (blocs > 0).then(|| bornes_de(sel, pos, zone)).flatten(),
                }
            }
            Etage::Bloc => {
                let zone = match sel.clip_to_section(pos) {
                    Some(z) => z,
                    None => return Rapport::RIEN,
                };
                // Le test par bloc n'existe QUE si la forme hésite. Le
                // booléen est effacé à la compilation, pas prédit à
                // l'exécution : un branchement par bloc, même parfaitement
                // prédit, coûtait 5,9 % sur 100 millions de cases.
                let blocs = if couverture == Couverture::Partielle {
                    self.etage_bloc::<true>(section, &zone, pos)
                } else {
                    self.etage_bloc::<false>(section, &zone, pos)
                };
                Rapport {
                    etage,
                    blocs: Some(blocs),
                    bornes: (blocs > 0).then(|| bornes_de(sel, pos, zone)).flatten(),
                }
            }
        }
    }

    /// Le seul chemin qui lit chaque case. Tout le reste existe pour l'éviter.
    /// `BORDE` dit si la forme hésite sur cette section. C'est un paramètre
    /// de COMPILATION : la boucle sans forme ne porte alors pas une
    /// instruction de plus qu'avant que les formes existent.
    fn etage_bloc<const BORDE: bool>(
        &self,
        section: &mut Section,
        zone: &LocalBox,
        pos: SectionPos,
    ) -> u64 {
        // Le tirage se COMPILE une fois : hors de la boucle il ne coûte rien,
        // dedans il coûtait 1,88 s par région. Et la boucle est GÉNÉRIQUE sur
        // lui : chaque motif a la sienne, sans un `match` par case.
        match self.motif.compiler() {
            Compile::Poids(t) => self.etage_bloc_tire::<BORDE, _>(section, zone, pos, &t),
            Compile::Degrade(t) => self.etage_bloc_tire::<BORDE, _>(section, zone, pos, &t),
            Compile::Bruit(t) => self.etage_bloc_tire::<BORDE, _>(section, zone, pos, &t),
        }
    }

    fn etage_bloc_tire<const BORDE: bool, T: Tireur>(
        &self,
        section: &mut Section,
        zone: &LocalBox,
        pos: SectionPos,
        tirage: &T,
    ) -> u64 {
        let table = self.masque.table(&section.palette);
        // **Dépacker AVANT de toucher à la palette.** `unpack` la consulte pour
        // savoir si la section est homogène : la lui retirer d'abord la faisait
        // répondre « homogène », donc rendre 4 096 zéros, donc écraser toute la
        // section avec sa première entrée. Un mur entier changé de bloc, sans
        // la moindre erreur — attrapé par le croisement avec le chemin lent, et
        // par rien d'autre.
        let mut idx = section.unpack();

        // Les états du motif entrent dans la palette AVANT la boucle : ajouter
        // une entrée en plein parcours ferait grandir `bits` au milieu, et le
        // `repack` final travaillerait sur des indices de deux largeurs.
        let mut palette = std::mem::take(&mut section.palette);
        let avant_palette = palette.len();
        let cibles: Vec<u16> = self
            .motif
            .etats()
            .into_iter()
            .map(|id| indice_ou_ajoute(&mut palette, id))
            .collect();

        let base = [pos.x * 16, pos.y * 16, pos.z * 16];
        // Un ensemble de cases TIENT déjà la réponse de cette section, bit par
        // case : on la prend une fois, au lieu de chercher la section dans son
        // arbre 4 096 fois. Pour toute autre forme c'est `None`, un test
        // invariant de la boucle.
        let bits = if BORDE {
            self.forme.bits_de_section(pos)
        } else {
            None
        };
        let mut n = 0u64;
        for y in zone.y0..=zone.y1 {
            for z in zone.z0..=zone.z1 {
                for x in zone.x0..=zone.x1 {
                    let i = (y << 8) | (z << 4) | x;
                    // La forme, quand elle hésite. `borde` est invariant de la
                    // boucle : pour `Forme::Boite` c'est du code mort, et pour
                    // une section entièrement dedans aussi.
                    if BORDE {
                        let dedans = match bits {
                            Some(b) => b.get(i),
                            None => self.forme.contient(
                                base[0] + x as i32,
                                base[1] + y as i32,
                                base[2] + z as i32,
                            ),
                        };
                        if !dedans {
                            continue;
                        }
                    }
                    // **Un indice que la palette ne contient pas ne fait pas
                    // paniquer.** `bits` se DÉDUIT de la longueur de palette :
                    // deux entrées se lisent sur quatre bits, donc seize
                    // valeurs sont représentables pour deux valides. Un `.mca`
                    // corrompu, tronqué ou forgé en porte, et un éditeur qui
                    // meurt dessus est un éditeur qui meurt sur la sauvegarde
                    // de quelqu'un. On ne touche pas à ce qu'on ne comprend
                    // pas : la case reste telle quelle, et comme `repack_brut`
                    // réémet les indices tels qu'on les lui donne, elle ressort
                    // à l'identique.
                    let Some(&pris) = table.get(idx[i] as usize) else {
                        continue;
                    };
                    if !pris {
                        continue;
                    }
                    let Some(k) = tirage.indice(
                        base[0] + x as i32,
                        base[1] + y as i32,
                        base[2] + z as i32,
                        self.seed,
                    ) else {
                        continue;
                    };
                    let neuf = cibles[k];
                    // On compare les ÉTATS, pas les indices : la palette peut
                    // porter le même état deux fois, et compter un
                    // « changement » qui n'en est pas remplirait le journal
                    // d'entrées vides.
                    n += u64::from(palette[idx[i] as usize] != palette[neuf as usize]);
                    idx[i] = neuf;
                }
            }
        }
        if n == 0 {
            // **Rien n'a changé : on ne repacke pas.** Le repack coûte le même
            // parcours que le dépack, et sur une sélection bordée d'un bloc,
            // beaucoup de sections sont visitées pour rien. Il faut aussi
            // rendre la palette telle qu'on l'a trouvée : les entrées ajoutées
            // pour le motif ne sont référencées par aucun indice, et les
            // laisser ferait grandir `bits` à la prochaine écriture — une
            // section réécrite plus large sans qu'un seul bloc ait bougé.
            palette.truncate(avant_palette);
            section.palette = palette;
            return 0;
        }
        section.palette = palette;
        section.repack(&idx);
        n
    }
}

/// L'emprise MONDE d'une zone locale de section, intersectée avec la sélection.
fn bornes_de(sel: &BBox, pos: SectionPos, zone: LocalBox) -> Option<BBox> {
    let base = [pos.x * 16, pos.y * 16, pos.z * 16];
    let boite = BBox::new(
        tf_world::coords::BlockPos {
            x: base[0] + zone.x0 as i32,
            y: base[1] + zone.y0 as i32,
            z: base[2] + zone.z0 as i32,
        },
        tf_world::coords::BlockPos {
            x: base[0] + zone.x1 as i32,
            y: base[1] + zone.y1 as i32,
            z: base[2] + zone.z1 as i32,
        },
    );
    sel.intersection(&boite)
}

/// L'indice de cet état dans la palette, en l'ajoutant s'il n'y est pas.
///
/// On cherche la PREMIÈRE occurrence, et c'est correct ici : on veut un indice
/// qui désigne cet état, n'importe lequel fait l'affaire. Ce qui serait faux,
/// c'est de s'en servir pour REMPLACER — là il faut toutes les occurrences.
fn indice_ou_ajoute(palette: &mut Vec<StateId>, id: StateId) -> u16 {
    match palette.iter().position(|&e| e == id) {
        Some(i) => i as u16,
        None => {
            palette.push(id);
            (palette.len() - 1) as u16
        }
    }
}
