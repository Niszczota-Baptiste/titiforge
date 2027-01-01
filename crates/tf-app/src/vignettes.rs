//! **Les vignettes des blocs, pour l'interface** : l'icône de chaque bloc du
//! pack — le dessus et deux côtés, texturés —, là où l'on CHOISIT un bloc :
//! la barre de blocs, le sélecteur, un champ de bloc. Un carré de couleur ne
//! dit pas quel bloc c'est ; trente nuances de gris se ressemblent toutes.
//!
//! Le dessin est `tf_assets::vignette` (pur, testé sur un pack écrit à la
//! main). Ici, seulement QUAND il se fait : 270 ms pour les 2 447 vignettes
//! du codex du serveur (`cargo run --release -p tf-assets --example
//! vignettes -- ../titisite/public/codex`), qu'aucune image ne doit payer.
//! Elles se calculent dans un fil à elles, dès que les assets sont lus, avec
//! l'atlas que la couleur des blocs vient de lire — qui part avec le fil et
//! meurt avec lui : ne restent que les vignettes, 4 Ko par bloc. Tant
//! qu'elles ne sont pas prêtes, l'interface montre la couleur du bloc.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use tf_assets::apparence::teinte_finale;
use tf_assets::vignette::{vignette, Vignette, COTE};
use tf_assets::{Atlas, Catalogue, Teintes};

type Table = HashMap<String, Vignette>;

/// Les vignettes, partagées entre le fil qui les dessine et l'interface qui
/// les montre. Cloner ne coûte qu'un compteur. Le nombre est leur
/// GÉNÉRATION (`generation`).
#[derive(Clone)]
pub struct Vignettes(Arc<OnceLock<Table>>, u64);

/// La génération suivante. Un NUMÉRO, jamais une adresse : une table neuve
/// peut réoccuper l'adresse d'une table jetée, et ses textures passeraient
/// pour les siennes.
fn generation_suivante() -> u64 {
    static SUIVANTE: AtomicU64 = AtomicU64::new(1);
    SUIVANTE.fetch_add(1, Ordering::Relaxed)
}

/// Ce qui remet les vignettes, une fois. Abandonnée sans rien remettre — un
/// fil qui panique —, elle remet une table VIDE : rien n'attend pour toujours.
struct Livraison(Arc<OnceLock<Table>>);

impl Drop for Livraison {
    fn drop(&mut self) {
        let _ = self.0.set(Table::new());
    }
}

impl Default for Vignettes {
    /// Aucune vignette — et surtout pas « en attente » : une capture qui
    /// attendrait un fil jamais lancé attendrait pour toujours.
    fn default() -> Self {
        Vignettes::depuis(Table::new())
    }
}

impl std::fmt::Debug for Vignettes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0.get() {
            None => write!(f, "Vignettes(en cours)"),
            Some(t) => write!(f, "Vignettes({} blocs)", t.len()),
        }
    }
}

impl Vignettes {
    /// Des vignettes déjà dessinées.
    pub fn depuis(t: Table) -> Vignettes {
        let l = OnceLock::new();
        let _ = l.set(t);
        Vignettes(Arc::new(l), generation_suivante())
    }

    /// **Toutes les vignettes d'un pack**, par nom de bloc — ce que le fil
    /// calcule. Un bloc sans rien à dessiner n'a pas de vignette.
    pub fn calculer(cat: &Catalogue, atlas: &Atlas, teintes: &Teintes) -> Table {
        cat.blocs()
            .filter_map(|(nom, _)| {
                let m = cat.modele_de(nom)?;
                let v = vignette(m, atlas, teinte_finale(teintes.pour(nom)), COTE)?;
                Some((nom.clone(), v))
            })
            .collect()
    }

    /// **Dessine en fond**, dans un fil à lui : l'atlas y part, et n'en
    /// revient pas.
    pub fn en_fond(cat: Arc<Catalogue>, atlas: Atlas, teintes: Teintes) -> Vignettes {
        let l = Arc::new(OnceLock::new());
        let livraison = Livraison(l.clone());
        let lance = std::thread::Builder::new()
            .name("vignettes".into())
            .spawn(move || {
                let t = Vignettes::calculer(&cat, &atlas, &teintes);
                let _ = livraison.0.set(t);
            });
        // Un fil qui ne se lance pas a déjà lâché sa livraison : une table
        // vide, et rien n'attend.
        drop(lance);
        Vignettes(l, generation_suivante())
    }

    /// **La vignette d'un bloc**, SANS attendre : `None` tant qu'elles ne
    /// sont pas prêtes, ou pour un bloc qui n'en a pas. La clé est ce qu'un
    /// champ de bloc contient — un nom court, un état : la vignette est celle
    /// du BLOC (`nom_du_bloc`).
    pub fn de(&self, cle: &str) -> Option<&Vignette> {
        self.0.get()?.get(&nom_du_bloc(cle))
    }

    /// Sont-elles prêtes ? Sans attendre.
    pub fn pretes(&self) -> bool {
        self.0.get().is_some()
    }

    /// Les vignettes, en les ATTENDANT — ce que fait une capture, qui doit
    /// montrer ce que la fenêtre montrera.
    pub fn attendre(&self) -> usize {
        self.0.wait().len()
    }

    /// Ce qui distingue ces vignettes de celles d'un autre pack : une
    /// texture gardée sous le nom d'un bloc ne doit pas survivre au pack qui
    /// l'a dessinée. Les clones la partagent.
    pub fn generation(&self) -> u64 {
        self.1
    }
}

/// **Le nom du bloc** qu'une clé désigne : sans son état (`|k=v` ou
/// `[k=v]`), avec son espace de noms — `stone` est `minecraft:stone`.
pub fn nom_du_bloc(cle: &str) -> String {
    let nom = cle.split(['|', '[']).next().unwrap_or("").trim();
    if nom.contains(':') {
        nom.to_string()
    } else {
        format!("minecraft:{nom}")
    }
}
