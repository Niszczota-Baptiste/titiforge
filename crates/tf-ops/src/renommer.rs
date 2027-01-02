//! **Remplacer par NOM, en gardant l'état.** Un escalier de chêne tourné au
//! nord devient un escalier de sapin tourné au nord ; une maison de chêne
//! devient une maison de sapin, escaliers, dalles, portes et barrières compris,
//! chacun dans SON état.
//!
//! C'est le `//replace oak_stairs ^spruce_stairs` de WorldEdit — le `^` garde
//! les propriétés — et sa généralisation, l'ESSENCE : un exemple
//! (« planches de chêne → planches de sapin ») suffit à dire ce qui change
//! dans tous les noms.
//!
//! ## Pourquoi ce n'est pas un `Plan`
//!
//! Un plan pose UN état sur tout ce que son masque accepte. Ici chaque état
//! visé a son PROPRE arrivant — `facing=north` donne `facing=north` —, et la
//! correspondance se calcule sur des NOMS. Or un état que ce chunk fait
//! découvrir n'existe que dans la copie de l'interner du fil qui le décode
//! (`edition::un_chunk`) : l'opération a donc besoin de cet interner, d'où
//! `Operation::appliquer_nommee`.
//!
//! Le chemin rapide reste celui du cœur : une section entièrement couverte
//! réécrit ses ENTRÉES de palette, sans toucher un indice ; seule une section
//! de bordure lit ses cases.
//!
//! ## Ce que le pack décide, et ce qu'il ne sait pas
//!
//! Un nom calculé (`spruce_chair`) peut ne pas exister, et **un bloc inconnu
//! devient de l'AIR dans le jeu** : le registre des blocs rend l'air pour un
//! nom qu'il ne connaît pas. L'essence exige donc le pack (`Noms`), et n'écrit
//! que ce qu'il connaît — le reste est NOMMÉ dans le compte rendu.
//!
//! Les propriétés suivent deux règles :
//!
//!  1. celles que l'arrivant DÉCLARE passent si leur valeur lui est connue
//!     (`type=double` d'une dalle ne devient pas la `type` d'autre chose) ;
//!  2. les autres ne passent qu'entre deux blocs de la MÊME FAMILLE — mêmes
//!     noms de propriétés déclarés. C'est ce qui garde `waterlogged` ou
//!     `powered`, que le pack ne nomme pas parce qu'ils ne changent pas le
//!     modèle : un escalier inondé reste inondé en sapin. Et c'est ce qui
//!     jette le `facing` d'un escalier devenu planche : une planche ne
//!     déclare rien, ce n'est pas la même famille.
//!
//! Une propriété que seul le DÉPART déclare n'a pas besoin d'une règle à
//! elle : si l'arrivant ne la déclare pas, les deux ne sont pas de la même
//! famille, et la règle 2 la jette déjà.
//!
//! Une propriété jetée ne s'écrit pas « pour le cas où » : le jeu l'ignorerait
//! au chargement, mais l'entrée de palette, elle, resterait — un
//! `oak_planks|waterlogged=true` que tout `//replace oak_planks` exact rate.

use std::collections::BTreeSet;
use std::sync::Mutex;

use tf_anvil::section::VOL;
use tf_anvil::{split_key, state_key, Interner, Section, StateId};
use tf_world::coords::{BBox, BlockPos, LocalBox, SectionPos};

use crate::forme::{Couverture, Forme};
use crate::plan::{Etage, Operation, Rapport};

/// Ce que le PACK sait des noms de blocs. Injecté, comme la règle de
/// rotation : `tf-ops` reste testable sans pack.
pub trait Noms: Sync {
    /// Les propriétés que le blockstate de ce bloc DÉCLARE, et leurs valeurs ;
    /// `None` s'il ne le connaît pas. Une planche rend une table vide.
    fn declarees(&self, nom: &str) -> Option<&tf_blocks::Declarees>;

    /// **Les états que le pack déclare pour ce bloc, et leur OCCUPATION** en
    /// huitièmes de case (`tf_assets::occupation`), dans l'ordre où il les
    /// déclare ; `None` s'il ne le connaît pas. C'est ce que le lissage en
    /// formes lit pour poser la dalle, l'escalier ou le quart de bloc qui
    /// épouse la surface. Par défaut, rien : un hôte qui ne sait que les noms
    /// ne ment pas sur les formes.
    fn formes(&self, _nom: &str) -> Option<&[(String, u8)]> {
        None
    }
}

impl Noms for tf_blocks::Table {
    fn declarees(&self, nom: &str) -> Option<&tf_blocks::Declarees> {
        tf_blocks::Table::declarees(self, nom)
    }

    fn formes(&self, nom: &str) -> Option<&[(String, u8)]> {
        tf_blocks::Table::formes(self, nom)
    }
}

impl Noms for std::collections::BTreeMap<String, tf_blocks::Declarees> {
    fn declarees(&self, nom: &str) -> Option<&tf_blocks::Declarees> {
        self.get(nom)
    }
}

/// Ce qu'un renommage vise, et ce qu'il en fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegleDeNom {
    /// Un bloc précis en devient un autre.
    Bloc {
        /// Le nom visé, espace de noms compris.
        de: String,
        /// Les propriétés qu'un état DOIT porter pour être visé : `[half=top]`
        /// ne prend que les escaliers du haut. Vide : tous les états du bloc.
        filtre: Vec<(String, String)>,
        vers: String,
        /// Les propriétés que l'arrivant prend quoi qu'il arrive :
        /// `^spruce_stairs[waterlogged=false]` assèche en renommant.
        imposees: Vec<(String, String)>,
    },
    /// Une ESSENCE en remplace une autre dans tous les noms : les MOTS `de`
    /// deviennent `vers`, dans chaque espace de noms, qui ne change jamais —
    /// un `minefield:*` reste un `minefield:*`.
    Essence { de: Vec<String>, vers: Vec<String> },
}

/// Ce que la règle fait d'UN état.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// Pas visé.
    Hors,
    /// Visé : voici la clé de l'état d'arrivée.
    Devient(String),
    /// Visé, mais l'arrivant n'existe pas dans le pack : voici son nom.
    SansEquivalent(String),
}

/// Les mots d'un chemin de bloc. `_` sépare les mots : c'est ce qui fait que
/// `oak` est dans `dark_oak_planks` et pas dans `cloak`.
fn mots(chemin: &str) -> Vec<&str> {
    chemin.split('_').collect()
}

/// **L'essence d'un exemple** : ce qui DIFFÈRE entre deux noms, une fois
/// retirés leurs mots communs en tête et en queue.
///
/// `oak_planks → spruce_planks` donne `oak → spruce` ; `dark_oak_log →
/// birch_log` donne `dark_oak → birch`. Refuse ce qui ne dit pas une
/// substitution : deux noms identiques, deux espaces de noms différents, ou
/// un ajout (`oak_log → stripped_oak_log` : rien à remplacer).
pub fn essence_depuis(de: &str, vers: &str) -> Result<RegleDeNom, String> {
    let nom = |k: &str| split_key(k).0.to_string();
    let (a, b) = (nom(de), nom(vers));
    let (Some((na, ca)), Some((nb, cb))) = (a.split_once(':'), b.split_once(':')) else {
        return Err(format!("« {a} » ou « {b} » n'a pas d'espace de noms"));
    };
    if na != nb {
        return Err(format!(
            "« {a} » et « {b} » ne sont pas du même espace de noms : une essence \
             change le bois, jamais le jeu d'où vient le bloc"
        ));
    }
    let (ma, mb) = (mots(ca), mots(cb));
    let mut tete = 0;
    while tete < ma.len() && tete < mb.len() && ma[tete] == mb[tete] {
        tete += 1;
    }
    let mut queue = 0;
    while queue < ma.len() - tete
        && queue < mb.len() - tete
        && ma[ma.len() - 1 - queue] == mb[mb.len() - 1 - queue]
    {
        queue += 1;
    }
    let d: Vec<String> = ma[tete..ma.len() - queue]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let v: Vec<String> = mb[tete..mb.len() - queue]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if d.is_empty() || v.is_empty() {
        return Err(if a == b {
            format!("« {a} » deux fois : rien ne change")
        } else {
            format!(
                "de « {a} » à « {b} », rien n'est REMPLACÉ — un mot s'ajoute ou \
                 disparaît. Donner deux blocs de la même famille : \
                 minecraft:oak_planks → minecraft:spruce_planks"
            )
        });
    }
    Ok(RegleDeNom::Essence { de: d, vers: v })
}

/// Remplace la suite de mots `de` par `vers` dans `chemin`, à chaque
/// occurrence, de gauche à droite. `None` s'il n'y en a aucune.
fn substituer(chemin: &str, de: &[String], vers: &[String]) -> Option<String> {
    let m = mots(chemin);
    let mut out: Vec<&str> = Vec::with_capacity(m.len() + vers.len());
    let mut i = 0;
    let mut vu = false;
    while i < m.len() {
        if i + de.len() <= m.len() && m[i..i + de.len()].iter().zip(de).all(|(a, b)| a == b) {
            out.extend(vers.iter().map(|s| s.as_str()));
            i += de.len();
            vu = true;
        } else {
            out.push(m[i]);
            i += 1;
        }
    }
    vu.then(|| out.join("_"))
}

impl RegleDeNom {
    /// Le NOM d'arrivée d'un nom de départ, ou `None` s'il n'est pas visé.
    fn nom_d_arrivee(&self, nom: &str) -> Option<String> {
        match self {
            RegleDeNom::Bloc { de, vers, .. } => (nom == de).then(|| vers.clone()),
            RegleDeNom::Essence { de, vers } => {
                let (ns, chemin) = nom.split_once(':')?;
                substituer(chemin, de, vers).map(|c| format!("{ns}:{c}"))
            }
        }
    }

    /// Ce que la règle fait d'un état, par sa clé.
    ///
    /// **Pure**, et c'est elle que l'opération appelle par entrée de palette
    /// comme le test l'appelle par case : le chemin rapide et le chemin lent
    /// partagent la règle, et leur croisement porte sur ce qui les sépare —
    /// les étages.
    pub fn issue(&self, cle: &str, noms: Option<&dyn Noms>) -> Issue {
        let (nom, props) = split_key(cle);
        let Some(arrivee) = self.nom_d_arrivee(nom) else {
            return Issue::Hors;
        };
        if let RegleDeNom::Bloc { filtre, .. } = self {
            if !filtre.iter().all(|f| props.contains(f)) {
                return Issue::Hors;
            }
        }
        let depart = noms.and_then(|n| n.declarees(nom));
        let cible = noms.and_then(|n| n.declarees(&arrivee));
        // L'essence CALCULE un nom : il doit exister, sinon le jeu en ferait
        // de l'air. Un bloc nommé par l'utilisateur, lui, s'écrit comme il
        // l'a tapé — c'est la règle de `//replace`.
        if matches!(self, RegleDeNom::Essence { .. }) && cible.is_none() {
            return Issue::SansEquivalent(arrivee);
        }
        let mut garde: Vec<(String, String)> = match (depart, cible) {
            // Le pack ne connaît pas l'arrivant : on ne sait rien, on garde
            // tout. Le retirer serait deviner.
            (_, None) => props,
            (d, Some(c)) => {
                let meme_famille = d.is_some_and(|d| d.keys().eq(c.keys()));
                props
                    .into_iter()
                    .filter(|(k, v)| match c.get(k) {
                        // 1. l'arrivant la déclare : sa valeur doit lui être
                        //    connue.
                        Some(vals) => vals.contains(v),
                        // 2. il ne la déclare pas : elle ne passe qu'en
                        //    famille.
                        None => meme_famille,
                    })
                    .collect()
            }
        };
        if let RegleDeNom::Bloc { imposees, .. } = self {
            for (k, v) in imposees {
                garde.retain(|(k2, _)| k2 != k);
                garde.push((k.clone(), v.clone()));
            }
        }
        let cle_arrivee = state_key(&arrivee, &mut garde);
        if cle_arrivee == cle {
            return Issue::Hors;
        }
        Issue::Devient(cle_arrivee)
    }
}

/// Ce qu'un renommage a fait, en NOMS — ce que le compte rendu dit.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Bilan {
    /// Les blocs renommés, nom de départ → nom d'arrivée.
    pub renommes: BTreeSet<(String, String)>,
    /// Les blocs visés dont l'arrivant n'existe pas, laissés tels quels.
    pub sans_equivalent: BTreeSet<(String, String)>,
}

/// L'opération.
pub struct Renommer<'a> {
    pub regle: RegleDeNom,
    pub noms: Option<&'a dyn Noms>,
    pub forme: Forme,
    pub compter: bool,
    bilan: Mutex<Bilan>,
}

impl<'a> Renommer<'a> {
    pub fn nouveau(regle: RegleDeNom, noms: Option<&'a dyn Noms>) -> Renommer<'a> {
        Renommer {
            regle,
            noms,
            forme: Forme::Boite,
            compter: false,
            bilan: Mutex::new(Bilan::default()),
        }
    }

    /// Ce que l'opération a fait jusqu'ici, en noms.
    pub fn bilan(&self) -> Bilan {
        self.bilan.lock().map(|b| b.clone()).unwrap_or_default()
    }

    /// La table d'une palette : l'état d'arrivée de chaque ENTRÉE, ou `None`.
    ///
    /// O(palette) — c'est tout ce que l'étage palette paie. Une entrée vaut
    /// ce que vaut son état : une palette qui porte deux fois le même rend
    /// deux fois la même réponse, ce qui est l'invariant n° 4.
    fn table(&self, palette: &[StateId], interner: &mut Interner) -> Vec<Option<StateId>> {
        let mut renommes: Vec<(String, String)> = Vec::new();
        let mut manques: Vec<(String, String)> = Vec::new();
        let table = palette
            .iter()
            .map(|&id| {
                let cle = interner.resolve(id)?.to_string();
                match self.regle.issue(&cle, self.noms) {
                    Issue::Hors => None,
                    Issue::Devient(neuve) => {
                        let (a, b) = (split_key(&cle).0, split_key(&neuve).0);
                        renommes.push((a.to_string(), b.to_string()));
                        Some(interner.intern(&neuve))
                    }
                    Issue::SansEquivalent(arrivee) => {
                        manques.push((split_key(&cle).0.to_string(), arrivee));
                        None
                    }
                }
            })
            .collect();
        if !renommes.is_empty() || !manques.is_empty() {
            if let Ok(mut b) = self.bilan.lock() {
                b.renommes.extend(renommes);
                b.sans_equivalent.extend(manques);
            }
        }
        table
    }
}

impl Operation for Renommer<'_> {
    /// **Ne s'appelle jamais.** Décider sur un NOM demande l'interner du fil
    /// (`appliquer_nommee`) ; un appel sans lui ne pourrait que ne rien faire,
    /// et une opération qui ne fait silencieusement rien est exactement
    /// l'absence qui ne se voit pas.
    fn appliquer(&self, _: &mut Section, _: &BBox, _: SectionPos) -> Rapport {
        unreachable!("un renommage décide sur des NOMS : il passe par `appliquer_nommee`")
    }

    fn appliquer_nommee(
        &self,
        section: &mut Section,
        sel: &BBox,
        pos: SectionPos,
        interner: &mut Interner,
    ) -> Rapport {
        if section.palette.is_empty() {
            return Rapport::RIEN;
        }
        let couverture = self.forme.couverture(pos);
        if couverture == Couverture::Dehors {
            return Rapport::RIEN;
        }
        let table = self.table(&section.palette, interner);
        if table.iter().all(|t| t.is_none()) {
            return Rapport::RIEN;
        }
        if sel.covers_section(pos) && couverture == Couverture::Dedans {
            return self.etage_palette(section, &table, sel, pos);
        }
        let Some(zone) = sel.clip_to_section(pos) else {
            return Rapport::RIEN;
        };
        self.etage_bloc(section, &table, &zone, sel, pos, couverture)
    }

    fn compte(&self) -> bool {
        self.compter
    }

    /// **Le coffre reste.** Un renommage change le NOM d'un bloc, pas ce qu'il
    /// est : le texte d'un panneau de chêne devenu sapin, le contenu d'une
    /// boîte de Shulker rouge devenue bleue appartiennent au bloc. La jonction
    /// retirerait leur block entity, puisque l'état de leur case a changé.
    fn garde_entites(&self) -> bool {
        true
    }
}

impl Renommer<'_> {
    /// Section entièrement couverte : on réécrit les ENTRÉES, sans dédoublonner
    /// — la longueur ne bouge pas, donc `bits` non plus, donc aucun indice.
    fn etage_palette(
        &self,
        section: &mut Section,
        table: &[Option<StateId>],
        sel: &BBox,
        pos: SectionPos,
    ) -> Rapport {
        let blocs = self.compter.then(|| {
            if section.is_uniform() {
                return VOL as u64;
            }
            let idx = section.unpack();
            idx.iter()
                .filter(|&&v| table.get(v as usize).is_some_and(|t| t.is_some()))
                .count() as u64
        });
        for (e, t) in section.palette.iter_mut().zip(table) {
            if let Some(neuf) = t {
                *e = *neuf;
            }
        }
        Rapport {
            etage: Etage::Palette,
            blocs,
            bornes: bornes_de(sel, pos, LocalBox::PLEINE),
        }
    }

    /// Section de bordure : seules les cases de la zone — et de la forme —
    /// changent, donc les arrivants entrent dans la palette AVANT la boucle,
    /// et seules les cases visées pointent vers eux.
    fn etage_bloc(
        &self,
        section: &mut Section,
        table: &[Option<StateId>],
        zone: &LocalBox,
        sel: &BBox,
        pos: SectionPos,
        couverture: Couverture,
    ) -> Rapport {
        // Dépacker AVANT de toucher à la palette (piège de `etage_bloc`).
        let mut idx = section.unpack();
        let mut palette = std::mem::take(&mut section.palette);
        let avant = palette.len();
        let vers: Vec<Option<u16>> = table
            .iter()
            .map(|t| {
                t.map(|neuf| match palette.iter().position(|&e| e == neuf) {
                    Some(i) => i as u16,
                    None => {
                        palette.push(neuf);
                        (palette.len() - 1) as u16
                    }
                })
            })
            .collect();
        let base = [pos.x * 16, pos.y * 16, pos.z * 16];
        let bits = (couverture == Couverture::Partielle)
            .then(|| self.forme.bits_de_section(pos))
            .flatten();
        let mut n = 0u64;
        for y in zone.y0..=zone.y1 {
            for z in zone.z0..=zone.z1 {
                for x in zone.x0..=zone.x1 {
                    let i = (y << 8) | (z << 4) | x;
                    if couverture == Couverture::Partielle {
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
                    // Un indice hors palette (fichier corrompu) : on n'y
                    // touche pas, il ressort à l'identique.
                    let Some(Some(neuf)) = vers.get(idx[i] as usize) else {
                        continue;
                    };
                    idx[i] = *neuf;
                    n += 1;
                }
            }
        }
        if n == 0 {
            palette.truncate(avant);
            section.palette = palette;
            return Rapport::RIEN;
        }
        section.palette = palette;
        section.repack(&idx);
        Rapport {
            etage: Etage::Bloc,
            blocs: Some(n),
            bornes: bornes_de(sel, pos, *zone),
        }
    }
}

/// L'emprise MONDE d'une zone locale de section, intersectée avec la sélection.
fn bornes_de(sel: &BBox, pos: SectionPos, zone: LocalBox) -> Option<BBox> {
    let base = [pos.x * 16, pos.y * 16, pos.z * 16];
    let boite = BBox::new(
        BlockPos {
            x: base[0] + zone.x0 as i32,
            y: base[1] + zone.y0 as i32,
            z: base[2] + zone.z0 as i32,
        },
        BlockPos {
            x: base[0] + zone.x1 as i32,
            y: base[1] + zone.y1 as i32,
            z: base[2] + zone.z1 as i32,
        },
    );
    sel.intersection(&boite)
}
