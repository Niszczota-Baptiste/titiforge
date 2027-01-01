//! **La coque de titiforge.**
//!
//! Elle tient la fenêtre, les outils et l'interface — et elle sait se dessiner
//! dans une TEXTURE, sans serveur graphique. Ce n'est pas un mode dégradé :
//! c'est ce qui permet de la vérifier au pixel, comme le rendu, et de montrer
//! à quoi elle ressemble depuis une machine qui n'a pas d'écran.
//!
//! - `etat` : ce que l'interface montre et modifie. Pur, testable.
//! - `accueil` : ouvrir un monde sans ligne de commande — les saves de la
//!   machine, les récents, un chemin collé. Pur, testable.
//! - `nuancier` : choisir un bloc sans connaître son identifiant — le visé,
//!   les récents, ce que le monde porte, ce que le pack déclare. Pur.
//! - `bibliotheque` : les plans rangés — un dossier qu'on parcourt, qu'on
//!   cherche, où l'on range le presse-papiers. Pur, testable.
//! - `chemin` : le *Path* d'Axiom — des nœuds, une courbe qui les relie
//!   (droite, Catmull-Rom, Bézier, chaînette), un rayon. Pur, testable.
//! - `interface` : le dessin egui. Il LIT l'état, il ne décide rien.
//! - `habit` : ses couleurs, ses polices et ses formes — les thèmes Nuit
//!   (le site) et Graphite (Apple), installés par la fenêtre ET la capture.
//! - `regles` : les règles de rotation des états, dérivées en fond et
//!   données au fil moteur.
//! - `scene` : le montage du monde vers l'arène GPU.
//! - `chargeur` : le fil qui lit les régions, une réponse par cellule.
//! - `pilote` : la boucle caméra → demande → fil → scène. Dans la
//!   bibliothèque et non dans la fenêtre, pour qu'un test puisse faire VOLER
//!   une caméra et vérifier que le monde arrive.
//! - `plantage` : ce qu'une panique laisse — un rapport sur le disque, et de
//!   quoi le citer à l'utilisateur. Sans fenêtre, donc testable.
//! - `vues` : les vues enregistrées d'un monde — des endroits nommés, en
//!   onglets, et leur fichier À CÔTÉ des séances (une séance sans travail
//!   s'efface en se fermant). Pur, testable.
//! - `disposition` : les FENÊTRES de l'interface — qu'on déplace, regroupe
//!   en onglets, fait flotter, ferme et rouvre — et leur arbre, un par mode,
//!   gardé d'une séance à l'autre. Pur, testable.
//! - `palettes` : les blocs qu'on garde sous la main — favoris, palettes
//!   nommées — et la règle qui règle une propriété du bloc actif. Pur.
//! - `minefield` : les blocs `minefield:*` du serveur, EMBARQUÉS — la liste
//!   du WorldEdit du site, avec nom français, catégorie et propriétés —, pour
//!   qu'ils soient dans la liste des blocs même sans le pack du serveur. Pur.
//! - `navigateur` : le *Project Browser* de Revit — ce que le monde porte
//!   (niveaux, vues, types et éléments, composants et instances, notes) en
//!   un arbre, et un clic qui y mène en le laissant VOIR. Pur, testable.

#![forbid(unsafe_code)]

pub mod accueil;
pub mod bibliotheque;
pub mod chargeur;
pub mod chemin;
pub mod disposition;
pub mod etat;
pub mod fichier_de_monde;
pub mod gamme;
pub mod gestes;
pub mod habit;
pub mod interface;
pub mod lasso;
pub mod melange;
pub mod minefield;
pub mod moteur;
pub mod navigateur;
pub mod notes;
pub mod nuancier;
pub mod palettes;
pub mod pilote;
pub mod plantage;
pub mod regles;
pub mod scene;
pub mod tampon;
pub mod texte;
pub mod vignettes;
pub mod volume;
pub mod vues;

pub use etat::{Etat, Quadrillage, ResumeSelection, SousLeCurseur};
pub use moteur::{Commande, Moteur, Reponse};
