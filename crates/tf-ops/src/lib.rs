//! Les opérations d'édition : ce qu'on lit, ce qu'on écrit, et à quel coût.
//!
//! Le crate tient en trois idées :
//!
//!  · un **masque** dit quels états une opération accepte — sur l'état SEUL,
//!    jamais sur la position, et c'est ce qui rend l'étage palette possible ;
//!  · un **motif** dit ce qu'elle pose — une donnée, pas une fermeture, parce
//!    qu'un greffon doit pouvoir en décrire un sans que le cœur perde le droit
//!    de choisir son plan ;
//!  · un **plan** croise les deux et choisit son ÉTAGE : rien, O(1),
//!    O(palette), ou O(blocs). Tout le reste du crate existe pour éviter le
//!    dernier.

#![forbid(unsafe_code)]

pub mod axe;
pub mod baguette;
pub mod biome;
pub mod bruit;
pub mod catalogue;
mod codec;
pub mod colonnes;
pub mod composant;
pub mod creuser;
pub mod degrade;
pub mod edition;
pub mod elements;
pub mod ensemble;
pub mod executer;
pub mod extrusion;
pub mod figure;
pub mod forme;
pub mod garde_forme;
pub mod hash;
pub mod huitiemes;
pub mod lissage_formes;
pub mod masque;
pub mod mobiles;
pub mod motif;
pub mod naturaliser;
pub mod nomenclature;
pub mod pivot;
pub mod plan;
pub mod poi;
pub mod presse;
pub mod recensement;
pub mod relief;
pub mod remplissage;
pub mod renommer;
pub mod suivre;
pub mod symetrie;
pub mod terrassement;
pub mod toit;
pub mod trace;

pub use baguette::{baguette, diffuser, Critere, Diffusion, Reglage, Voisinage};
pub use biome::PoserBiome;
pub use bruit::{Bruit, Champ, GenreBruit};
pub use catalogue::{
    chercher, construire, descripteur, normaliser, Composee, Cout, Defaut, Descripteur, Param,
    Params, Saisie, Travail, Valeur, OPS,
};
pub use colonnes::{Colonnes, Portee};
pub use creuser::{creuser, extrait_creuse, Creux};
pub use degrade::{Degrade, FormeDegrade, Passage};
pub use edition::{deplacer, empiler, Pas};
pub use ensemble::Ensemble;
pub use executer::{executer, CompteRendu, Options, Regle};
pub use forme::{Couverture, Forme, Volume};
pub use hash::hash3;
pub use masque::Masque;
pub use mobiles::{
    copier_mobiles, copier_mobiles_dans, deplacer_mobiles, deplacer_mobiles_dans, poser_mobiles,
    transformer_mobile, transformer_mobiles_dans, Approche,
};
pub use motif::{Compile, Motif, Tirage, Tireur};
pub use naturaliser::Naturaliser;
pub use plan::{Etage, Operation, Plan, Rapport, Visee};
pub use presse::{Collage, Presse, TransfoBoite, Transforme};
pub use relief::{relever, Carte, Lissage, SANS_SOL};
pub use renommer::{essence_depuis, Bilan, Issue, Noms, RegleDeNom, Renommer};
pub use symetrie::{Image, Symetrie};
pub use terrassement::{Cible, FormePente, Profil, Remodelage, Sens, Terrassement};
pub use trace::{colonnes_de_poteaux, dalle, mur, pinceau, poteaux, Pointe, Refus, Trace, Trait};
