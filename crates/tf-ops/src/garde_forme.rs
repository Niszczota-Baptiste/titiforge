//! **Peindre en gardant la forme.**
//!
//! Peindre change la MATIÈRE de ce qui est bâti, pas sa forme. Un terrain
//! lissé en formes porte des dalles, des escaliers, des quarts de bloc ; le
//! repeindre en andésite au pinceau ordinaire en ferait des blocs pleins —
//! toute la pente perdue d'un coup de pinceau. Ici, chaque case garde sa
//! forme et prend la matière : un escalier de pierre tourné vers l'est
//! devient un escalier d'andésite tourné vers l'est, une dalle verticale une
//! dalle verticale, un quart de bloc le quart de bloc du serveur.
//!
//! ## La règle, par case
//!
//! La forme d'un état se lit sur son NOM ([`forme_du_nom`] : `_stairs`,
//! `_slab`, `_quarter_block`, `_wall`…) ; le bloc de la même forme dans la
//! nouvelle matière se cherche comme le lissage en formes cherche sa famille
//! ([`candidats`]) et doit EXISTER dans le pack ; les propriétés passent si
//! l'arrivant les déclare avec cette valeur — la règle de « Remplacer en
//! gardant l'état ». Une forme que la matière n'a pas RESTE telle quelle, et
//! le bilan le dit : en faire un bloc plein casserait la forme qu'on voulait
//! justement garder. Une case qui n'a pas de forme prend la matière, comme
//! au pinceau ordinaire — sur un terrain sans formes, les deux peignent la
//! même chose, case pour case.
//!
//! Le peintre garde SON choix de matière par case (le bloc en main, un
//! mélange, un dégradé, un bruit) : cette opération l'enveloppe, elle ne le
//! recalcule pas.

use std::sync::Mutex;

use tf_anvil::{split_key, Interner, Section, StateId};
use tf_world::coords::{BBox, BlockPos, LocalBox, SectionPos};

use crate::forme::{Couverture, Forme};
use crate::lissage_formes::candidats;
use crate::masque::Masque;
use crate::motif::{Compile, Motif};
use crate::plan::{Etage, Operation, Rapport};
use crate::renommer::{Bilan, Issue, Noms, RegleDeNom};

/// Les formes qu'on sait garder, la plus longue d'abord : `_fence_gate`
/// avant `_fence`, `_flat_stairs` (le serveur) avant `_stairs`.
pub const SUFFIXES_DE_FORME: [&str; 11] = [
    "_quarter_block",
    "_flat_stairs",
    "_stairs",
    "_slab",
    "_wall",
    "_fence_gate",
    "_fence",
    "_pressure_plate",
    "_button",
    "_trapdoor",
    "_door",
];

/// **La forme d'un nom de bloc**, s'il en porte une : le suffixe, et ce
/// qui le précède n'est pas vide.
pub fn forme_du_nom(nom: &str) -> Option<&'static str> {
    let chemin = nom.rsplit_once(':').map_or(nom, |(_, c)| c);
    SUFFIXES_DE_FORME
        .into_iter()
        .find(|s| chemin.len() > s.len() && chemin.ends_with(s))
}

/// **L'occupation d'un état**, en huitièmes, lue dans le pack : l'union des
/// entrées de [`Noms::formes`] dont TOUTES les propriétés sont celles de
/// l'état — une variante du jeu ne cite que les propriétés qui la
/// distinguent (pas `waterlogged`), et un bloc en plusieurs parties
/// (`multipart`, le quart de bloc du serveur) remplit l'union des siennes.
/// `None` si le pack ne dit rien de ce bloc, ou rien de cet état.
pub fn occupation_de(noms: &dyn Noms, cle: &str) -> Option<u8> {
    let (nom, props) = split_key(cle);
    let mut trouve = None;
    for (k, o) in noms.formes(nom)? {
        let (_, siennes) = split_key(k);
        if siennes.iter().all(|p| props.contains(p)) {
            trouve = Some(trouve.unwrap_or(0) | o);
        }
    }
    trouve
}

/// **Ce que devient l'état `actuel` peint de la matière `materiau`**, en
/// gardant sa forme — les deux par leur clé canonique.
///
/// `Hors` : rien à changer. `SansEquivalent` : une forme que la matière n'a
/// pas dans le pack — l'arrivant n'existe pas, ou il existe mais ne remplit
/// pas les MÊMES huitièmes (une propriété qu'il ne déclare pas, `vertical`
/// par exemple, changerait la forme sans rien dire) —, laissée telle quelle.
/// Les propriétés passent par la règle de « Remplacer en gardant l'état »
/// (`RegleDeNom::issue`) : une seule règle pour les deux. Une matière qui est
/// elle-même une forme (on peint avec un escalier) se pose telle quelle,
/// partout : elle n'a pas de famille à offrir.
pub fn garder_la_forme(materiau: &str, actuel: &str, noms: &dyn Noms) -> Issue {
    let peindre = || {
        if actuel == materiau {
            Issue::Hors
        } else {
            Issue::Devient(materiau.to_string())
        }
    };
    let (nom_materiau, _) = split_key(materiau);
    if forme_du_nom(nom_materiau).is_some() {
        return peindre();
    }
    let (nom, _) = split_key(actuel);
    let Some(suffixe) = forme_du_nom(nom) else {
        return peindre();
    };
    let essais = candidats(nom_materiau, suffixe);
    let Some(arrivee) = essais.iter().find(|c| noms.declarees(c).is_some()) else {
        return Issue::SansEquivalent(essais.into_iter().next().unwrap_or_default());
    };
    if arrivee == nom {
        return Issue::Hors;
    }
    let regle = RegleDeNom::Bloc {
        de: nom.to_string(),
        filtre: Vec::new(),
        vers: arrivee.clone(),
        imposees: Vec::new(),
    };
    match regle.issue(actuel, Some(noms)) {
        Issue::Devient(cle) => match (occupation_de(noms, actuel), occupation_de(noms, &cle)) {
            (Some(a), Some(b)) if a != b => Issue::SansEquivalent(arrivee.clone()),
            _ => Issue::Devient(cle),
        },
        autre => autre,
    }
}

/// L'indice que le motif compilé tire en une case.
fn indice(c: &Compile, x: i32, y: i32, z: i32, seed: u64) -> Option<usize> {
    match c {
        Compile::Poids(t) => t.indice(x, y, z, seed),
        Compile::Degrade(t) => t.indice(x, y, z, seed),
        Compile::Bruit(t) => t.indice(x, y, z, seed),
    }
}

/// **L'opération** : un peintre — son masque, son motif — dont chaque case
/// garde sa forme.
pub struct PeintureEnFormes<'a> {
    pub masque: Masque,
    pub motif: Motif,
    pub seed: u64,
    pub forme: Forme,
    pub compter: bool,
    pub noms: &'a dyn Noms,
    compile: Compile,
    materiaux: Vec<StateId>,
    bilan: Mutex<Bilan>,
}

impl<'a> PeintureEnFormes<'a> {
    pub fn nouveau(masque: Masque, motif: Motif, noms: &'a dyn Noms) -> PeintureEnFormes<'a> {
        let compile = motif.compiler();
        let materiaux = motif.etats();
        PeintureEnFormes {
            masque,
            motif,
            seed: 0,
            forme: Forme::Boite,
            compter: false,
            noms,
            compile,
            materiaux,
            bilan: Mutex::new(Bilan::default()),
        }
    }

    /// Les formes changées de matière, et celles que la matière n'avait pas.
    pub fn bilan(&self) -> Bilan {
        self.bilan.lock().map(|b| b.clone()).unwrap_or_default()
    }

    /// La table d'une palette : pour chaque matière du motif, l'état
    /// d'arrivée de chaque ENTRÉE, ou `None` — pas peinte, ou déjà ce qu'elle
    /// deviendrait, ou une forme sans équivalent.
    fn table(&self, palette: &[StateId], interner: &mut Interner) -> Vec<Vec<Option<StateId>>> {
        let mut changes: Vec<(String, String)> = Vec::new();
        let mut manques: Vec<(String, String)> = Vec::new();
        let cles_materiaux: Vec<Option<String>> = self
            .materiaux
            .iter()
            .map(|&m| interner.resolve(m).map(str::to_string))
            .collect();
        let mut table = Vec::with_capacity(self.materiaux.len());
        for cle_m in &cles_materiaux {
            let mut ligne = Vec::with_capacity(palette.len());
            for &id in palette {
                let cible = (|| {
                    if !self.masque.accepte(id) {
                        return None;
                    }
                    let cle_m = cle_m.as_ref()?;
                    let actuel = interner.resolve(id)?.to_string();
                    match garder_la_forme(cle_m, &actuel, self.noms) {
                        Issue::Hors => None,
                        Issue::Devient(neuve) => {
                            let (a, b) = (split_key(&actuel).0, split_key(&neuve).0);
                            if forme_du_nom(a).is_some() && forme_du_nom(b).is_some() {
                                changes.push((a.to_string(), b.to_string()));
                            }
                            Some(interner.intern(&neuve))
                        }
                        Issue::SansEquivalent(arrivee) => {
                            manques.push((split_key(&actuel).0.to_string(), arrivee));
                            None
                        }
                    }
                })();
                ligne.push(cible);
            }
            table.push(ligne);
        }
        if !changes.is_empty() || !manques.is_empty() {
            if let Ok(mut b) = self.bilan.lock() {
                b.renommes.extend(changes);
                b.sans_equivalent.extend(manques);
            }
        }
        table
    }
}

impl Operation for PeintureEnFormes<'_> {
    /// **Ne s'appelle jamais** : garder la forme décide sur des NOMS, par
    /// l'interner du fil (`appliquer_nommee`).
    fn appliquer(&self, _: &mut Section, _: &BBox, _: SectionPos) -> Rapport {
        unreachable!("peindre en gardant la forme décide sur des NOMS")
    }

    fn appliquer_nommee(
        &self,
        section: &mut Section,
        sel: &BBox,
        pos: SectionPos,
        interner: &mut Interner,
    ) -> Rapport {
        if section.palette.is_empty() || self.materiaux.is_empty() {
            return Rapport::RIEN;
        }
        let couverture = self.forme.couverture(pos);
        if couverture == Couverture::Dehors {
            return Rapport::RIEN;
        }
        let table = self.table(&section.palette, interner);
        if table.iter().flatten().all(|t| t.is_none()) {
            return Rapport::RIEN;
        }
        // Un seul bloc, partout : la matière ne dépend pas de la case, donc
        // une section entière se repeint par sa PALETTE — comme le pinceau
        // ordinaire, et comme un renommage.
        if self.motif.uniforme().is_some()
            && sel.covers_section(pos)
            && couverture == Couverture::Dedans
        {
            return self.etage_palette(section, &table[0], sel, pos);
        }
        let Some(zone) = sel.clip_to_section(pos) else {
            return Rapport::RIEN;
        };
        self.etage_bloc(section, &table, &zone, pos, couverture)
    }

    fn compte(&self) -> bool {
        self.compter
    }
}

impl PeintureEnFormes<'_> {
    fn etage_palette(
        &self,
        section: &mut Section,
        table: &[Option<StateId>],
        sel: &BBox,
        pos: SectionPos,
    ) -> Rapport {
        let blocs = self.compter.then(|| {
            if section.is_uniform() {
                return 4096;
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

    fn etage_bloc(
        &self,
        section: &mut Section,
        table: &[Vec<Option<StateId>>],
        zone: &LocalBox,
        pos: SectionPos,
        couverture: Couverture,
    ) -> Rapport {
        // Dépacker AVANT de toucher à la palette ; les arrivants y entrent
        // avant la boucle : une palette qui grandit en plein parcours ferait
        // grandir `bits`.
        let mut idx = section.unpack();
        let mut palette = std::mem::take(&mut section.palette);
        let avant = palette.len();
        let vers: Vec<Vec<Option<u16>>> = table
            .iter()
            .map(|ligne| {
                ligne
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
                    .collect()
            })
            .collect();
        let base = [pos.x * 16, pos.y * 16, pos.z * 16];
        let bits = (couverture == Couverture::Partielle)
            .then(|| self.forme.bits_de_section(pos))
            .flatten();
        let mut n = 0u64;
        let mut bornes: Option<BBox> = None;
        for y in zone.y0..=zone.y1 {
            for z in zone.z0..=zone.z1 {
                for x in zone.x0..=zone.x1 {
                    let i = (y << 8) | (z << 4) | x;
                    let (wx, wy, wz) = (base[0] + x as i32, base[1] + y as i32, base[2] + z as i32);
                    if couverture == Couverture::Partielle {
                        let dedans = match bits {
                            Some(b) => b.get(i),
                            None => self.forme.contient(wx, wy, wz),
                        };
                        if !dedans {
                            continue;
                        }
                    }
                    let Some(k) = indice(&self.compile, wx, wy, wz, self.seed) else {
                        continue;
                    };
                    let Some(Some(neuf)) = vers.get(k).and_then(|l| l.get(idx[i] as usize)) else {
                        continue;
                    };
                    idx[i] = *neuf;
                    n += 1;
                    let p = BlockPos {
                        x: wx,
                        y: wy,
                        z: wz,
                    };
                    match bornes.as_mut() {
                        Some(b) => b.extend(p),
                        None => bornes = Some(BBox::single(p)),
                    }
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
            blocs: self.compter.then_some(n),
            bornes,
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
