//! **Le navigateur de projet** — le *Project Browser* de Revit : ce qu'un
//! monde PORTE, en un arbre — ses niveaux, ses vues, ses types et leurs
//! éléments, ses composants et leurs instances, ses notes —, et un clic qui
//! y mène.
//!
//! Tout se décide ici, sur l'état : l'arbre ([`Etat::navigateur`]) et ce
//! qu'un clic fait ([`Etat::aller_a`]). L'interface ne fait que le dessiner
//! (`interface::navigateur`), et `tests/navigateur.rs` le tient sans écran.
//!
//! **Y aller, c'est le VOIR.** Un élément montré en plan sous une coupe qui
//! passe au-dessus de lui serait un plan vide centré sur rien ; une
//! élévation dont la coupe le tranche en montrerait la moitié. Le cadrage
//! choisit donc le niveau ou la coupe qui le laissent voir, par la même
//! règle que les shaders (`Coupe::laisse_voir`, `Coupe::ote`) — et les
//! tests le croisent à cette règle, pas à une constante.

use std::sync::Arc;

use tf_ops::elements::Categorie;
use tf_render::controles::Vue;
use tf_world::coords::BBox;
use tf_world::selection::Direction;

use crate::bibliotheque::plier;
use crate::etat::{
    hauteur_de_plan, Etat, Outil, PlanDeReference, VueElevation, COUPE_AU_DESSUS_DU_NIVEAU,
    DEMI_PLAN, DIMENSION_VUE,
};
use crate::gestes::Action;

/// Une RUBRIQUE de l'arbre. L'ordre des variantes est celui de l'arbre :
/// d'abord où l'on travaille (niveaux, vues), puis ce qui est posé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rubrique {
    Niveaux,
    Vues,
    /// Les types d'une catégorie, chacun avec ses éléments.
    Types(Categorie),
    /// Les définitions de composants, chacune avec ses instances.
    Composants,
    Notes,
}

impl Rubrique {
    /// Toutes, dans l'ordre de l'arbre — les catégories dans celui de
    /// `Categorie::TOUTES`, jamais dans une liste recopiée.
    pub fn toutes() -> Vec<Rubrique> {
        let mut v = vec![Rubrique::Niveaux, Rubrique::Vues];
        v.extend(Categorie::TOUTES.into_iter().map(Rubrique::Types));
        v.extend([Rubrique::Composants, Rubrique::Notes]);
        v
    }

    pub fn titre(self) -> &'static str {
        match self {
            Rubrique::Niveaux => "Niveaux",
            Rubrique::Vues => "Vues",
            Rubrique::Types(Categorie::Mur) => "Murs",
            Rubrique::Types(Categorie::Dalle) => "Dalles",
            Rubrique::Types(Categorie::Ouverture) => "Ouvertures",
            Rubrique::Types(Categorie::Toit) => "Toits",
            Rubrique::Composants => "Composants",
            Rubrique::Notes => "Notes",
        }
    }
}

/// **Où un clic du navigateur mène.** Des numéros, pas des références : le
/// document peut changer entre l'image et le clic, et [`Etat::aller_a`] le
/// dit au lieu de suivre une référence morte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Destination {
    /// Le PLAN du niveau n° i — Revit ouvre ainsi la vue en plan d'un niveau.
    Niveau(usize),
    /// La vue enregistrée n° i.
    Vue(usize),
    /// Un type du document : il passe en main, avec l'outil qui le pose.
    Type(u64),
    /// Un élément typé : la vue le montre.
    Element(u64),
    /// Une définition de composant : elle passe en main, avec l'outil.
    Definition(u64),
    /// Une instance de composant : la vue la montre.
    Instance(u64),
    /// La note n° i : choisie, et montrée du côté de sa face.
    Note(usize),
}

impl Destination {
    /// Ce qu'un clic fera — l'info-bulle de la ligne.
    pub fn aide(self) -> &'static str {
        match self {
            Destination::Niveau(_) => "Ouvrir le plan de ce niveau",
            Destination::Vue(_) => "Aller à cette vue",
            Destination::Type(_) => "Le prendre en main, avec l'outil qui le pose",
            Destination::Element(_) | Destination::Instance(_) => "Le montrer dans la vue",
            Destination::Definition(_) => "Le prendre en main, avec l'outil Composant",
            Destination::Note(_) => "La choisir et la montrer, du côté de sa face",
        }
    }
}

/// Une ligne de l'arbre.
#[derive(Debug, Clone, PartialEq)]
pub struct Entree {
    pub destination: Destination,
    /// Ce qui la nomme.
    pub texte: String,
    /// Ce qui la situe — une hauteur, une taille, un compte —, en petit.
    pub detail: String,
    /// Celle qui est EN SERVICE : le niveau du plan, la vue active, le type
    /// en main, le composant choisi, la note choisie.
    pub courante: bool,
    /// Les éléments d'un type, les instances d'un composant.
    pub enfants: Vec<Entree>,
}

/// La demi-taille minimale de ce qu'un cadrage montre, en blocs : une porte
/// cadrée au plus juste mettrait l'œil à trois blocs d'elle, sans rien
/// autour pour dire où l'on est.
pub const DEMI_CADRAGE_MIN: f32 = 3.0;

/// La marge d'un cadrage en plan et en élévation : la boîte prend les quatre
/// cinquièmes de l'image, pas son bord.
pub const MARGE: f32 = 1.25;

/// « 3 murs », « 1 dalle » : un compte et son nom.
fn compter(n: usize, c: Categorie) -> String {
    let nom = c.nom();
    let s = if n > 1 { "s" } else { "" };
    format!("{n} {nom}{s}")
}

/// « Mur », « Ouverture » : le nom d'une catégorie en tête de phrase.
fn en_tete(c: Categorie) -> String {
    let mut l = c.nom().chars();
    l.next()
        .map(|p| p.to_uppercase().chain(l).collect())
        .unwrap_or_default()
}

/// « 11 × 4 × 1 en 0, 64, 0 » : la taille d'une boîte et son coin bas.
fn situer(b: &BBox) -> String {
    let t = |a: i32, z: i32| z as i64 - a as i64 + 1;
    format!(
        "{} × {} × {} en {}, {}, {}",
        t(b.min.x, b.max.x),
        t(b.min.y, b.max.y),
        t(b.min.z, b.max.z),
        b.min.x,
        b.min.y,
        b.min.z
    )
}

/// Chaque MOT de la recherche se trouve-t-il dans le texte ? Sans casse ni
/// accent (`plier`) : « eglise » trouve « Église ».
fn repond(mots: &[String], texte: &str) -> bool {
    let t = plier(texte);
    mots.iter().all(|m| t.contains(m.as_str()))
}

/// **Ce qui répond à la recherche**, enfants compris. Le texte d'une ligne,
/// pour la recherche, porte celui de ce qui l'ENGLOBE (la rubrique, la ligne
/// parente) : « mur pierre » trouve le type « Pierre » des murs, et ses
/// éléments avec. Une ligne reste si elle répond, ou si l'un de ses enfants
/// répond — elle ne garde alors que ceux-là.
fn filtrer(entrees: Vec<Entree>, mots: &[String], contexte: &str) -> Vec<Entree> {
    entrees
        .into_iter()
        .filter_map(|mut e| {
            let ici = format!("{contexte} {} {}", e.texte, e.detail);
            let enfants = std::mem::take(&mut e.enfants);
            e.enfants = filtrer(enfants, mots, &ici);
            (repond(mots, &ici) || !e.enfants.is_empty()).then_some(e)
        })
        .collect()
}

/// **D'où regarder une note** : de SON côté — la normale de sa face, un peu
/// tirée vers les trois quarts pour qu'on voie aussi ce qui la porte. De
/// trois quarts seulement, une note posée sur une face nord se verrait par
/// le dos du bloc.
pub fn vers_la_face(f: Direction) -> [f32; 3] {
    let n = f.pas();
    let t = tf_render::camera::TROIS_QUARTS;
    std::array::from_fn(|k| n[k] as f32 + 0.6 * t[k])
}

/// La demi-étendue d'une boîte le long d'un axe de l'écran — la somme de ce
/// que chaque axe du monde y projette.
fn demi_selon(axe: [f32; 3], demi: [f32; 3]) -> f32 {
    (0..3).map(|k| axe[k].abs() * demi[k]).sum()
}

impl Etat {
    /// **L'arbre du monde**, rubrique par rubrique, filtré par `recherche`
    /// (chaque mot, sans casse ni accent — voir [`filtrer`]). Une rubrique
    /// vide disparaît ; les niveaux et les vues ne le sont jamais sans
    /// recherche : un monde a toujours un niveau et une vue.
    ///
    /// Seule la dimension VUE compte : un élément du Nether n'est pas dans ce
    /// qu'on regarde, et un clic qui y mènerait ne montrerait rien.
    pub fn navigateur(&self, recherche: &str) -> Vec<(Rubrique, Vec<Entree>)> {
        let mots: Vec<String> = plier(recherche)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        Rubrique::toutes()
            .into_iter()
            .filter_map(|r| {
                let gardees = filtrer(self.entrees_de(r), &mots, r.titre());
                (!gardees.is_empty()).then_some((r, gardees))
            })
            .collect()
    }

    /// Les lignes d'une rubrique, sans filtre.
    fn entrees_de(&self, r: Rubrique) -> Vec<Entree> {
        let feuille = |destination, texte: String, detail: String, courante| Entree {
            destination,
            texte,
            detail,
            courante,
            enfants: Vec::new(),
        };
        match r {
            Rubrique::Niveaux => {
                let au_plan = self.niveau_du_plan().filter(|_| self.plan.actif);
                self.niveaux
                    .liste
                    .iter()
                    .enumerate()
                    .map(|(i, n)| {
                        let d = format!("y = {}", n.y);
                        feuille(Destination::Niveau(i), n.nom.clone(), d, au_plan == Some(i))
                    })
                    .collect()
            }
            Rubrique::Vues => self
                .vues
                .liste()
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let d = if v.epinglee { "épinglée" } else { "" };
                    let active = i == self.vues.active();
                    feuille(Destination::Vue(i), v.nom.clone(), d.into(), active)
                })
                .collect(),
            Rubrique::Types(c) => {
                let doc = &self.elements.doc;
                let en_main = self.type_en_main(c).id;
                doc.types_de(c)
                    .map(|t| {
                        let enfants: Vec<Entree> = doc
                            .elements_de(t.id)
                            .filter(|e| e.dim == DIMENSION_VUE)
                            .map(|e| {
                                let ou = doc.emprise(e).map(|b| situer(&b));
                                let detail = match (e.implantation.hote(), ou) {
                                    (Some(h), Some(ou)) => format!("dans le mur n° {h} · {ou}"),
                                    (Some(h), None) => format!("dans le mur n° {h}"),
                                    (None, Some(ou)) => ou,
                                    (None, None) => "hors des bornes du monde".into(),
                                };
                                feuille(
                                    Destination::Element(e.id),
                                    format!("n° {}", e.id),
                                    detail,
                                    false,
                                )
                            })
                            .collect();
                        Entree {
                            destination: Destination::Type(t.id),
                            texte: t.nom.clone(),
                            detail: compter(enfants.len(), c),
                            courante: en_main == Some(t.id),
                            enfants,
                        }
                    })
                    .collect()
            }
            Rubrique::Composants => {
                let projet = &self.composants.projet;
                projet
                    .definitions
                    .iter()
                    .map(|d| {
                        let enfants: Vec<Entree> = projet
                            .instances_de(d.id)
                            .filter(|i| i.dim == DIMENSION_VUE)
                            .map(|i| {
                                let detail = situer(&i.boite(d));
                                feuille(
                                    Destination::Instance(i.id),
                                    format!("n° {}", i.id),
                                    detail,
                                    false,
                                )
                            })
                            .collect();
                        let [x, y, z] = d.contenu.taille;
                        let n = enfants.len();
                        let s = if n > 1 { "s" } else { "" };
                        Entree {
                            destination: Destination::Definition(d.id),
                            texte: d.nom.clone(),
                            detail: format!("{x} × {y} × {z} · {n} instance{s}"),
                            courante: self.composant_choisi == Some(d.id),
                            enfants,
                        }
                    })
                    .collect()
            }
            Rubrique::Notes => self
                .notes
                .liste()
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    let c = n.case;
                    let d = format!("{}, {}, {} · {}", c.x, c.y, c.z, n.face.nom());
                    feuille(
                        Destination::Note(i),
                        n.texte.clone(),
                        d,
                        self.note_choisie == Some(i),
                    )
                })
                .collect(),
        }
    }

    /// **Y aller** — ce qu'un clic du navigateur fait :
    ///
    /// - un NIVEAU ouvre son plan (on y entre s'il le faut, et depuis une
    ///   élévation, au même endroit) ;
    /// - une VUE y ramène, comme son onglet ;
    /// - un TYPE ou un COMPOSANT passe en main, avec l'outil qui le pose, en
    ///   Conception ;
    /// - un ÉLÉMENT ou une INSTANCE se montre dans la vue où l'on est ;
    /// - une NOTE se choisit (son texte se change dans la fiche) et se
    ///   montre du côté de sa face.
    ///
    /// Une destination qui n'existe plus ne bouge rien, et le dit.
    pub fn aller_a(&mut self, d: Destination) {
        match d {
            Destination::Niveau(i) => {
                let Some(nom) = self.niveaux.liste.get(i).map(|n| n.nom.clone()) else {
                    self.message = format!("pas de niveau n° {}", i + 1);
                    return;
                };
                self.activer_niveau(i);
                if self.en_plan.is_none() {
                    self.basculer_plan();
                }
                self.message = match self.hauteur_de_coupe() {
                    Some(c) => format!("plan de « {nom} » — coupé à y = {c} (F5 : retour au vol)"),
                    None => format!("plan de « {nom} » (F5 : retour au vol)"),
                };
            }
            Destination::Vue(i) => self.aller_a_la_vue(i),
            Destination::Type(id) => {
                let Some(c) = self.elements.doc.type_(id).map(|t| t.gabarit.categorie()) else {
                    self.message = format!("le type n° {id} n'est plus dans ce monde");
                    return;
                };
                self.agir(Action::Outil(Etat::outil_de(c)));
                self.choisir_type(id);
                self.message = format!("en main : le type « {} »", self.type_en_main(c).nom);
            }
            Destination::Element(id) => {
                let doc = Arc::clone(&self.elements.doc);
                let Some(e) = doc.element(id).filter(|e| e.dim == DIMENSION_VUE) else {
                    self.message = format!("l'élément n° {id} n'est plus dans ce monde");
                    return;
                };
                let nom = en_tete(e.implantation.categorie());
                match doc.emprise(e) {
                    Some(b) => {
                        self.montrer(b, None);
                        let ou = self.ou_l_on_voit();
                        self.message = format!("{nom} n° {id} : {}{ou}", situer(&b));
                    }
                    None => {
                        self.message =
                            format!("{nom} n° {id} : hors des bornes du monde, rien à montrer")
                    }
                }
                // Montré, il est aussi CHOISI : c'est pour le changer qu'on
                // va le chercher, et sa fiche s'ouvre à côté.
                if self.prendre_element(id).is_ok() {
                    self.message
                        .push_str(" — choisi, sa fiche est dans la fenêtre Élément");
                }
            }
            Destination::Definition(id) => {
                let Some(nom) = self.composants.projet.definition(id).map(|d| d.nom.clone()) else {
                    self.message = format!("le composant n° {id} n'est plus dans ce monde");
                    return;
                };
                self.agir(Action::Outil(Outil::Composant));
                self.composant_choisi = Some(id);
                self.message = format!("en main : le composant « {nom} »");
            }
            Destination::Instance(id) => {
                let projet = Arc::clone(&self.composants.projet);
                let trouve = projet
                    .instance(id)
                    .filter(|i| i.dim == DIMENSION_VUE)
                    .and_then(|i| {
                        projet
                            .definition(i.definition)
                            .map(|d| (i.boite(d), &d.nom))
                    });
                let Some((b, nom)) = trouve else {
                    self.message = format!("l'instance n° {id} n'est plus dans ce monde");
                    return;
                };
                self.montrer(b, None);
                let ou = self.ou_l_on_voit();
                self.message = format!("« {nom} » n° {id} : {}{ou}", situer(&b));
            }
            Destination::Note(i) => {
                let Some(n) = self.notes.liste().get(i).cloned() else {
                    self.message = format!("pas de note n° {}", i + 1);
                    return;
                };
                self.choisir_note(i);
                self.montrer(BBox::new(n.case, n.case), Some(n.face));
                let ou = self.ou_l_on_voit();
                self.message = format!("note « {} »{ou}", n.texte);
            }
        }
    }

    /// Ce que le message ajoute quand un cadrage a déplacé le plan : le
    /// niveau où l'on est, ou le plan posé sans niveau — un plan qui change
    /// de hauteur sans le dire laisserait croire qu'on dessine toujours au
    /// même étage.
    fn ou_l_on_voit(&self) -> String {
        let coupe = match self.hauteur_de_coupe() {
            Some(c) if self.en_elevation.is_none() && (self.en_plan.is_some() || self.coupe_3d) => {
                c
            }
            _ => return String::new(),
        };
        match self
            .niveau_du_plan()
            .and_then(|i| self.niveaux.liste.get(i))
        {
            Some(n) => format!(" — au plan de « {} »", n.nom),
            None => format!(
                " — plan posé à y = {}, coupé à y = {coupe} : aucun niveau ne le montre",
                self.plan.y
            ),
        }
    }

    /// **La vue montre cette boîte**, dans la vue où l'on est :
    ///
    /// - en ÉLÉVATION, centrée sur elle, la coupe une demi-couche DEVANT
    ///   elle : ce qui la cacherait est ôté, et rien d'elle n'est tranché.
    ///   L'élévation garde son regard — c'est la façade qu'on a choisie —,
    ///   sauf pour une note posée sur une face verticale, qu'on regarde EN
    ///   FACE : elle est faite pour être lue de ce côté ;
    /// - en PLAN coupé (et en vol coupé), au niveau qui la montre
    ///   ([`Etat::porter_le_plan_a`]), centrée sur elle ;
    /// - en VOL, cadrée — de trois quarts, ou du côté de `face`.
    ///
    /// Une petite boîte est agrandie à [`DEMI_CADRAGE_MIN`] : on doit voir
    /// ce qui l'entoure.
    fn montrer(&mut self, b: BBox, face: Option<Direction>) {
        let aspect = if self.aspect_de_l_image.is_finite() && self.aspect_de_l_image > 0.0 {
            self.aspect_de_l_image
        } else {
            1.0
        };
        // Le SOLIDE de la boîte : ses bornes sont incluses.
        let bas = [b.min.x, b.min.y, b.min.z];
        let haut = [b.max.x, b.max.y, b.max.z];
        let centre: [f32; 3] =
            std::array::from_fn(|k| (bas[k] as f32 + haut[k] as f32 + 1.0) * 0.5);
        let demi: [f32; 3] = std::array::from_fn(|k| {
            ((haut[k] as f32 - bas[k] as f32 + 1.0) * 0.5).max(DEMI_CADRAGE_MIN)
        });
        if let Some(el) = self.en_elevation {
            let regard = match face {
                Some(f) if f.axe() != 1 => f.opposee(),
                _ => el.regard(),
            };
            let k = regard.axe();
            let mut c = centre;
            // La coupe passe au MILIEU d'une couche (`profondeur`) : celle
            // d'avant la boîte, en venant de l'œil. La boîte commence une
            // demi-couche derrière elle, entière.
            c[k] = if regard.pas()[k] > 0 {
                bas[k] as f32 - 0.5
            } else {
                haut[k] as f32 + 1.5
            };
            let Some(mut el) = VueElevation::nouvelle(c, el.demi, regard) else {
                return;
            };
            let (h, dr) = el.axes();
            let tient = demi_selon(h, demi).max(demi_selon(dr, demi) / aspect);
            el.demi = (tient * MARGE).clamp(DEMI_PLAN.0, DEMI_PLAN.1);
            // Un quart de tour entamé AVANT ne s'achève pas sur la vue
            // montrée : elle repart de zéro, comme une vue enregistrée
            // (`prendre_cadrage`) — le geste visait l'autre façade.
            self.quart_de_tour = 0.0;
            self.en_elevation = Some(el);
            return;
        }
        if self.hauteur_de_coupe().is_some() && (self.en_plan.is_some() || self.coupe_3d) {
            self.porter_le_plan_a(b);
        }
        if let Some(p) = &mut self.en_plan {
            let (h, dr) = p.axes();
            let a = |v: [f32; 2]| [v[0], 0.0, v[1]];
            let tient = demi_selon(a(h), demi).max(demi_selon(a(dr), demi) / aspect);
            p.centre = [centre[0], centre[2]];
            p.demi = (tient * MARGE).clamp(DEMI_PLAN.0, DEMI_PLAN.1);
            return;
        }
        let vers = face
            .map(vers_la_face)
            .unwrap_or(tf_render::camera::TROIS_QUARTS);
        let min = std::array::from_fn(|k| centre[k] - demi[k]);
        let max = std::array::from_fn(|k| centre[k] + demi[k]);
        self.regarder(Vue::cadrer_depuis(min, max, aspect, vers), centre);
    }

    /// **Le plan qui montre une boîte** : le niveau le plus BAS dont la
    /// tranche la touche — la boîte commence sous sa coupe (sa couche du bas
    /// reste, `Coupe::laisse_voir`) et monte au moins jusqu'à sa dalle, un
    /// bloc sous lui (`finir_trace` y pend les dalles). Un mur posé sur un
    /// niveau, la dalle qui le porte, une porte, un toit qui part de lui :
    /// chacun se montre au plan de son niveau.
    ///
    /// Une boîte qu'aucune tranche ne touche — une fenêtre plus haute que la
    /// coupe, une fondation sous la dalle, un composant posé n'importe où —
    /// serait ôtée par la coupe, ou cachée sous une dalle. Le plan descend
    /// alors se poser à sa BASE, sans niveau : c'est le seul plan qui la
    /// montre à coup sûr. Le message le dit.
    pub fn porter_le_plan_a(&mut self, b: BBox) {
        let bas = [b.min.x, b.min.y, b.min.z];
        let porteur = self
            .niveaux
            .liste
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let y = hauteur_de_plan(n.y);
                let coupe = y as f32 + COUPE_AU_DESSUS_DU_NIVEAU;
                let touche =
                    b.max.y >= y - 1 && tf_render::Coupe::horizontale(coupe).laisse_voir(bas);
                touche.then_some((i, coupe))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match porteur {
            Some((i, _)) => self.activer_niveau(i),
            None => {
                self.plan = PlanDeReference {
                    actif: true,
                    y: hauteur_de_plan(b.min.y),
                }
            }
        }
    }
}
