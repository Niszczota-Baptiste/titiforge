//! **Les blocs qu'on garde sous la main** — les favoris et les palettes
//! nommées de la fenêtre « Palette », celles d'Axiom (*Custom* : « Sable »,
//! « Pierre »…). Un favori est une ÉTOILE posée sur un bloc, d'où qu'on le
//! voie : le bloc actif, le catalogue, la barre, ce qui est sous le curseur.
//! Une palette est une liste nommée qu'on remplit à la main et qu'on vide
//! dans la barre d'un clic.
//!
//! Pur, et relu au bit près (`encoder` / `decoder`) : le fichier vit à côté
//! des blocs récents (`fichier`), et un fichier qu'on ne sait pas relire ne
//! s'écrase jamais (voir `fichier_de_monde::lire`).
//!
//! Et la règle du BLOC ACTIF : régler une propriété d'état d'un bloc
//! (`avec_propriete`), par la règle des clés de tout le dépôt — nom seul s'il
//! n'a pas d'état, sinon `nom|k=v,k=v` trié.

use std::collections::{BTreeMap, BTreeSet};

/// Plafonds : une liste que l'œil parcourt, pas un second catalogue.
pub const FAVORIS_MAX: usize = 256;
pub const PALETTES_MAX: usize = 64;
pub const BLOCS_PAR_PALETTE_MAX: usize = 128;
pub const NOM_MAX: usize = 40;

/// Une palette nommée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteNommee {
    pub nom: String,
    pub blocs: Vec<String>,
}

/// **Les favoris et les palettes.** Champs privés : ce sont les méthodes qui
/// tiennent les règles — pas de doublon, des noms propres et distincts à la
/// casse près, les plafonds —, et le décodeur les vérifie sur ce qui vient du
/// disque.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Palettes {
    favoris: Vec<String>,
    nommees: Vec<PaletteNommee>,
}

/// Un nom propre à une palette, ou ce qui ne va pas, dit pour un humain.
pub fn nom_propre(nom: &str) -> Result<String, String> {
    let n = nom.trim();
    if n.is_empty() {
        return Err("une palette a besoin d'un nom".into());
    }
    if n.chars().count() > NOM_MAX {
        return Err(format!("nom trop long ({NOM_MAX} caractères au plus)"));
    }
    if n.chars().any(char::is_control) {
        return Err("un nom de palette tient sur une ligne".into());
    }
    Ok(n.to_string())
}

/// Une clé de bloc qu'on accepte de garder : une ligne, sans espace — c'est
/// la forme que le reste du dépôt écrit.
fn cle_gardable(cle: &str) -> bool {
    !cle.is_empty() && cle.len() <= 512 && !cle.chars().any(|c| c.is_whitespace())
}

impl Palettes {
    pub fn favoris(&self) -> &[String] {
        &self.favoris
    }

    pub fn nommees(&self) -> &[PaletteNommee] {
        &self.nommees
    }

    pub fn est_favori(&self, cle: &str) -> bool {
        self.favoris.iter().any(|f| f == cle)
    }

    /// **Pose ou retire l'étoile.** Rend l'état d'après — `true` : favori.
    /// Au plafond, l'étoile ne se pose pas, et l'état d'après le dit.
    pub fn basculer_favori(&mut self, cle: &str) -> bool {
        if let Some(i) = self.favoris.iter().position(|f| f == cle) {
            self.favoris.remove(i);
            return false;
        }
        if !cle_gardable(cle) || self.favoris.len() >= FAVORIS_MAX {
            return false;
        }
        self.favoris.push(cle.to_string());
        true
    }

    /// Déplace un favori à la place `vers` (glisser dans la grille).
    pub fn deplacer_favori(&mut self, de: usize, vers: usize) {
        if de < self.favoris.len() {
            let f = self.favoris.remove(de);
            let vers = vers.min(self.favoris.len());
            self.favoris.insert(vers, f);
        }
    }

    fn nom_libre(&self, nom: &str, sauf: Option<usize>) -> bool {
        let bas = nom.to_lowercase();
        self.nommees
            .iter()
            .enumerate()
            .all(|(i, p)| Some(i) == sauf || p.nom.to_lowercase() != bas)
    }

    /// **Une palette neuve, vide.** Son rang, ou pourquoi non.
    pub fn nouvelle(&mut self, nom: &str) -> Result<usize, String> {
        let nom = nom_propre(nom)?;
        if self.nommees.len() >= PALETTES_MAX {
            return Err(format!("{PALETTES_MAX} palettes au plus"));
        }
        if !self.nom_libre(&nom, None) {
            return Err(format!("une palette s'appelle déjà « {nom} »"));
        }
        self.nommees.push(PaletteNommee {
            nom,
            blocs: Vec::new(),
        });
        Ok(self.nommees.len() - 1)
    }

    /// Un nom qui n'est pas encore pris : « Palette 1 », « Palette 2 »…
    pub fn nom_suivant(&self) -> String {
        (1..)
            .map(|k| format!("Palette {k}"))
            .find(|n| self.nom_libre(n, None))
            .unwrap_or_default()
    }

    pub fn renommer(&mut self, i: usize, nom: &str) -> Result<(), String> {
        let nom = nom_propre(nom)?;
        if i >= self.nommees.len() {
            return Err("pas de telle palette".into());
        }
        if !self.nom_libre(&nom, Some(i)) {
            return Err(format!("une palette s'appelle déjà « {nom} »"));
        }
        self.nommees[i].nom = nom;
        Ok(())
    }

    pub fn supprimer(&mut self, i: usize) -> Option<PaletteNommee> {
        (i < self.nommees.len()).then(|| self.nommees.remove(i))
    }

    /// **Ajoute un bloc à la palette `i`** — une fois : un bloc déjà là ne
    /// se répète pas. Rend s'il est entré.
    pub fn ajouter(&mut self, i: usize, cle: &str) -> bool {
        let Some(p) = self.nommees.get_mut(i) else {
            return false;
        };
        if !cle_gardable(cle)
            || p.blocs.len() >= BLOCS_PAR_PALETTE_MAX
            || p.blocs.iter().any(|b| b == cle)
        {
            return false;
        }
        p.blocs.push(cle.to_string());
        true
    }

    pub fn retirer(&mut self, i: usize, cle: &str) -> bool {
        let Some(p) = self.nommees.get_mut(i) else {
            return false;
        };
        let avant = p.blocs.len();
        p.blocs.retain(|b| b != cle);
        p.blocs.len() != avant
    }

    /// **Le texte du fichier.** Une ligne par entrée : l'étoile d'un favori,
    /// le nom d'une palette, puis ses blocs. Une clé de bloc n'a jamais
    /// d'espace ; un nom de palette prend le reste de sa ligne.
    pub fn encoder(&self) -> String {
        let mut t = String::from("titiforge-palettes 1\n");
        for f in &self.favoris {
            t.push_str("favori ");
            t.push_str(f);
            t.push('\n');
        }
        for p in &self.nommees {
            t.push_str("palette ");
            t.push_str(&p.nom);
            t.push('\n');
            for b in &p.blocs {
                t.push_str("bloc ");
                t.push_str(b);
                t.push('\n');
            }
        }
        t
    }

    /// **Relit le fichier** — `None` au moindre doute : un autre en-tête,
    /// une ligne qu'on ne connaît pas, un bloc avant toute palette, un
    /// doublon, un plafond dépassé. Un fichier à moitié compris donnerait des
    /// palettes à moitié justes, et la prochaine écriture effacerait le
    /// reste.
    pub fn decoder(texte: &str) -> Option<Palettes> {
        let mut lignes = texte.lines();
        if lignes.next()? != "titiforge-palettes 1" {
            return None;
        }
        let mut p = Palettes::default();
        for l in lignes {
            if l.is_empty() {
                continue;
            }
            let (mot, reste) = l.split_once(' ')?;
            match mot {
                "favori" => {
                    if !cle_gardable(reste) || p.est_favori(reste) || p.favoris.len() >= FAVORIS_MAX
                    {
                        return None;
                    }
                    p.favoris.push(reste.to_string());
                }
                "palette" => {
                    let nom = nom_propre(reste).ok()?;
                    if nom != reste {
                        return None;
                    }
                    p.nouvelle(&nom).ok()?;
                }
                "bloc" => {
                    let i = p.nommees.len().checked_sub(1)?;
                    if !p.ajouter(i, reste) {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        Some(p)
    }
}

/// Le fichier des palettes, à côté des blocs récents et des séances :
/// `<données>/titiforge/palettes.txt`.
pub fn fichier(seances: &std::path::Path) -> Option<std::path::PathBuf> {
    Some(seances.parent()?.join("palettes.txt"))
}

// ── le bloc actif ───────────────────────────────────────────────────────────

/// **Ce que le pack dit des propriétés de chaque bloc** : pour chaque nom,
/// les propriétés que son blockstate déclare et les valeurs qu'il leur
/// connaît (`Blockstate::valeurs`). Pas l'espace d'états du jeu — une
/// propriété qui ne change pas le modèle n'y est pas —, mais ce que le pack
/// AFFIRME : c'est ce que la fenêtre « Bloc actif » propose, rien de plus.
pub type Proprietes = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

/// Le nom d'une clé de bloc et ses propriétés, dans l'ordre de la clé.
pub fn decouper(cle: &str) -> (&str, Vec<(&str, &str)>) {
    match cle.split_once('|') {
        None => (cle, Vec::new()),
        Some((nom, props)) => (
            nom,
            props
                .split(',')
                .filter_map(|kv| kv.split_once('='))
                .collect(),
        ),
    }
}

/// **La clé d'un bloc dont une propriété prend une autre valeur** — `None`
/// retire la propriété. Triée, par la règle de tout le dépôt : deux règles
/// différentes dédoubleraient les palettes.
pub fn avec_propriete(cle: &str, k: &str, v: Option<&str>) -> String {
    let (nom, props) = decouper(cle);
    let mut m: BTreeMap<&str, &str> = props.into_iter().collect();
    match v {
        Some(v) => {
            m.insert(k, v);
        }
        None => {
            m.remove(k);
        }
    }
    if m.is_empty() {
        return nom.to_string();
    }
    let props: Vec<String> = m.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{nom}|{}", props.join(","))
}
