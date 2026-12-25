//! **L'assistant de dégradé** — le
//! [*Gradient Helper*](https://axiomdocs.moulberry.com/builder/gradienthelper.html)
//! d'Axiom : une rangée de cases ; on y ÉPINGLE des blocs, et chaque case
//! libre prend le bloc dont la couleur est la plus proche de celle qui
//! l'attend entre ses deux voisines épinglées — interpolée en OKLab, comparée
//! en OKLab (`tf_assets::couleur`). La rangée part ensuite au peintre en
//! dégradé, au peintre à bruit, ou dans la barre de blocs.
//!
//! Pur : ni egui ni état. La table des couleurs vient du pack, la rangée de
//! l'utilisateur ; ce module dit ce qu'elles donnent.
//!
//! Une case libre ne choisit pas « le » bloc : elle choisit le `rang`-ième
//! plus proche — le bouton « suivant » d'Axiom. Les filtres ne concernent que
//! ce qui est PROPOSÉ : un bloc épinglé est un choix, il passe toujours.

use tf_assets::couleur::{ecart, CouleurDeBloc, Couleurs};

/// Le moins de cases d'une rangée : un départ et une arrivée.
pub const CASES_MIN: usize = 2;
/// Le plus de cases : au-delà, deux voisines ne se distinguent plus à l'œil,
/// et la rangée ne tient plus dans l'inspecteur.
pub const CASES_MAX: usize = 32;
/// Les cases d'une rangée neuve, celles d'Axiom.
pub const CASES_PAR_DEFAUT: usize = 8;

/// Ce qu'un bloc doit être pour être PROPOSÉ — les filtres d'Axiom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Filtres {
    /// Seulement des cubes pleins (*Full Cube*).
    pub cube: bool,
    /// Rien qu'on voie au travers (*Opaque*).
    pub opaque: bool,
    /// Une seule texture sur toutes les faces (*Same Texture*).
    pub une_texture: bool,
}

impl Default for Filtres {
    /// Des cubes opaques : un dégradé se peint sur un mur.
    fn default() -> Self {
        Filtres {
            cube: true,
            opaque: true,
            une_texture: false,
        }
    }
}

impl Filtres {
    pub fn admet(&self, b: &CouleurDeBloc) -> bool {
        (b.cube || !self.cube) && (b.opaque || !self.opaque) && (b.une_texture || !self.une_texture)
    }
}

/// Une case de la rangée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Case {
    /// Un bloc CHOISI — une clé de bloc, état compris s'il en porte un.
    Epinglee(String),
    /// Le `rang`-ième bloc le plus proche de la couleur qui l'attend : 0 est
    /// le plus proche, et « suivant » fait défiler.
    Libre { rang: usize },
}

/// La rangée de l'assistant, et ses filtres.
#[derive(Debug, Clone, PartialEq)]
pub struct Gamme {
    pub cases: Vec<Case>,
    pub filtres: Filtres,
}

/// Ce qu'une case est devenue.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolue {
    /// Son bloc. `None` quand rien ne la remplit : aucune case épinglée dont
    /// on connaisse la couleur, ou aucun bloc qui passe les filtres.
    pub bloc: Option<String>,
    /// La couleur qui l'attendait, en OKLab — celle de son bloc pour une
    /// case épinglée, `None` si on ne la connaît pas.
    pub cible: Option<[f32; 3]>,
    /// L'écart entre la couleur de son bloc et sa cible.
    pub ecart: Option<f32>,
    pub epinglee: bool,
    /// Le rang retenu — celui demandé, modulo le nombre de candidats —, et
    /// ce nombre : ce que « suivant » fait défiler.
    pub rang: usize,
    pub candidats: usize,
}

/// Le NOM d'une clé de bloc : `minecraft:oak_log|axis=x` → `minecraft:oak_log`.
/// La couleur est celle du nom ; l'état, lui, voyage avec le bloc.
pub fn nom_de_cle(cle: &str) -> &str {
    cle.split(['|', '[']).next().unwrap_or(cle)
}

/// La couleur d'une clé de bloc, par son nom.
pub fn couleur_de<'a>(couleurs: &'a Couleurs, cle: &str) -> Option<&'a CouleurDeBloc> {
    couleurs.de(nom_de_cle(cle))
}

/// Le point à `t` entre `a` et `b`.
fn entre(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// La couleur qu'attend la case `i` : entre la dernière épinglée connue
/// AVANT elle et la première APRÈS, au prorata de sa place ; celle de la
/// seule voisine s'il n'y en a que d'un côté ; rien s'il n'y en a aucune.
fn cible(i: usize, ancres: &[(usize, [f32; 3])]) -> Option<[f32; 3]> {
    let avant = ancres.iter().rev().find(|(j, _)| *j < i);
    let apres = ancres.iter().find(|(j, _)| *j > i);
    match (avant, apres) {
        (Some(&(a, ca)), Some(&(b, cb))) => Some(entre(ca, cb, (i - a) as f32 / (b - a) as f32)),
        (Some(&(_, c)), None) | (None, Some(&(_, c))) => Some(c),
        (None, None) => None,
    }
}

/// Un indice réparti : `k` sur `m`, ramené à `n` places, arrondi au plus
/// proche — le premier en 0, le dernier en `n - 1`.
fn reparti(k: usize, m: usize, n: usize) -> usize {
    if m <= 1 {
        return 0;
    }
    (k * (n - 1) + (m - 1) / 2) / (m - 1)
}

impl Gamme {
    /// **Une rangée de `n` cases, ces blocs ÉPINGLÉS dans l'ordre et répartis
    /// du premier au dernier** — c'est ainsi qu'une liste de blocs devient
    /// une rangée. `n` monte au nombre de blocs s'il le faut, dans les
    /// bornes ; au-delà de [`CASES_MAX`] blocs, les premiers.
    pub fn repartie(blocs: &[String], n: usize, filtres: Filtres) -> Gamme {
        let blocs = &blocs[..blocs.len().min(CASES_MAX)];
        let n = n.max(blocs.len()).clamp(CASES_MIN, CASES_MAX);
        let mut cases = vec![Case::Libre { rang: 0 }; n];
        for (k, b) in blocs.iter().enumerate() {
            cases[reparti(k, blocs.len(), n)] = Case::Epinglee(b.clone());
        }
        Gamme { cases, filtres }
    }

    /// **Une rangée TAPÉE** — la capture la prend ainsi : un nombre de cases
    /// facultatif, puis les blocs à épingler dans l'ordre, séparés par des
    /// espaces (`12 deepslate calcite`), répartis du premier au dernier. Un
    /// bloc se lit par `cle_de_bloc`, comme tout bloc tapé ; ce qui ne tient
    /// pas est REFUSÉ et dit, jamais serré.
    pub fn depuis_texte(texte: &str) -> Result<Gamme, String> {
        let mut mots = texte.split_whitespace().peekable();
        let n = match mots.peek().map(|m| m.parse::<usize>()) {
            Some(Ok(n)) => {
                mots.next();
                Some(n)
            }
            _ => None,
        };
        let blocs = mots
            .map(tf_ops::catalogue::cle_de_bloc)
            .collect::<Result<Vec<_>, _>>()?;
        if blocs.is_empty() {
            return Err("aucun bloc à épingler".into());
        }
        let n = n.unwrap_or(CASES_PAR_DEFAUT.max(blocs.len()));
        if !(CASES_MIN..=CASES_MAX).contains(&n) {
            return Err(format!(
                "{n} cases : une rangée en a de {CASES_MIN} à {CASES_MAX}"
            ));
        }
        if blocs.len() > n {
            return Err(format!(
                "{} blocs ne tiennent pas dans {n} cases",
                blocs.len()
            ));
        }
        Ok(Gamme::repartie(&blocs, n, Filtres::default()))
    }

    /// Les épinglées, dans l'ordre : leur case et leur bloc.
    pub fn epinglees(&self) -> Vec<(usize, &str)> {
        self.cases
            .iter()
            .enumerate()
            .filter_map(|(i, c)| match c {
                Case::Epinglee(b) => Some((i, b.as_str())),
                Case::Libre { .. } => None,
            })
            .collect()
    }

    /// **Change le nombre de cases** en gardant chaque épinglée à sa place
    /// RELATIVE, celles des bouts aux bouts : un nombre ne se change pas en
    /// perdant des choix. Jamais moins de cases que d'épinglées. Les rangs
    /// repartent de zéro — ils désignaient des voisins qui ne sont plus les
    /// mêmes.
    pub fn redimensionner(&mut self, n: usize) {
        let ancien = self.cases.len();
        let epinglees: Vec<(usize, String)> = self
            .epinglees()
            .into_iter()
            .map(|(i, b)| (i, b.to_string()))
            .collect();
        let n = n.max(epinglees.len()).clamp(CASES_MIN, CASES_MAX);
        let mut places: Vec<usize> = epinglees
            .iter()
            .map(|(i, _)| reparti(*i, ancien, n))
            .collect();
        // Deux épinglées sur une même case : on écarte vers la droite, puis
        // on ramène depuis la droite ce qui a débordé.
        for k in 1..places.len() {
            places[k] = places[k].max(places[k - 1] + 1);
        }
        for k in (0..places.len()).rev() {
            let borne = places.get(k + 1).map_or(n - 1, |p| p - 1);
            places[k] = places[k].min(borne);
        }
        self.cases = vec![Case::Libre { rang: 0 }; n];
        for ((_, b), i) in epinglees.into_iter().zip(places) {
            self.cases[i] = Case::Epinglee(b);
        }
    }

    /// Épingle un bloc sur la case `i`. Faux hors de la rangée.
    pub fn epingler(&mut self, i: usize, cle: String) -> bool {
        match self.cases.get_mut(i) {
            Some(c) => {
                *c = Case::Epinglee(cle);
                true
            }
            None => false,
        }
    }

    /// Rend la case `i` libre, au plus proche. Faux si elle l'était déjà.
    pub fn liberer(&mut self, i: usize) -> bool {
        match self.cases.get_mut(i) {
            Some(c @ Case::Epinglee(_)) => {
                *c = Case::Libre { rang: 0 };
                true
            }
            _ => false,
        }
    }

    /// **Le suivant ou le précédent** : le rang de la case libre `i` avance
    /// de `pas` parmi ses `candidats` — le nombre que la résolution a compté
    /// —, en BOUCLANT : après le plus lointain revient le plus proche. Rien
    /// sur une case épinglée, ni sans candidat.
    pub fn tourner(&mut self, i: usize, pas: i64, candidats: usize) -> bool {
        let Some(Case::Libre { rang }) = self.cases.get_mut(i) else {
            return false;
        };
        if candidats == 0 {
            return false;
        }
        let n = candidats as i64;
        *rang = (*rang as i64 + pas).rem_euclid(n) as usize;
        true
    }
}

/// **Ce que la rangée donne**, case par case.
pub fn resoudre(g: &Gamme, couleurs: &Couleurs) -> Vec<Resolue> {
    let ancres: Vec<(usize, [f32; 3])> = g
        .epinglees()
        .into_iter()
        .filter_map(|(i, b)| couleur_de(couleurs, b).map(|c| (i, c.oklab)))
        .collect();
    let candidats: Vec<&CouleurDeBloc> = couleurs
        .blocs()
        .iter()
        .filter(|b| g.filtres.admet(b))
        .collect();
    let mut tri: Vec<(f32, &str)> = Vec::with_capacity(candidats.len());
    g.cases
        .iter()
        .enumerate()
        .map(|(i, c)| match c {
            Case::Epinglee(b) => {
                let cible = couleur_de(couleurs, b).map(|c| c.oklab);
                Resolue {
                    bloc: Some(b.clone()),
                    cible,
                    ecart: cible.map(|_| 0.0),
                    epinglee: true,
                    rang: 0,
                    candidats: 0,
                }
            }
            Case::Libre { rang } => {
                let vide = Resolue {
                    bloc: None,
                    cible: cible(i, &ancres),
                    ecart: None,
                    epinglee: false,
                    rang: 0,
                    candidats: candidats.len(),
                };
                let Some(t) = vide.cible else {
                    return vide;
                };
                if candidats.is_empty() {
                    return vide;
                }
                // Le `r`-ième plus proche, sans trier le reste : l'ordre est
                // TOTAL — l'écart, puis le nom —, donc le même d'une image à
                // l'autre et d'une machine à l'autre.
                let r = rang % candidats.len();
                tri.clear();
                tri.extend(
                    candidats
                        .iter()
                        .map(|b| (ecart(t, b.oklab), b.nom.as_str())),
                );
                let (_, &mut (e, nom), _) =
                    tri.select_nth_unstable_by(r, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
                Resolue {
                    bloc: Some(nom.to_string()),
                    ecart: Some(e),
                    rang: r,
                    ..vide
                }
            }
        })
        .collect()
}

/// **Les bandes du peintre en dégradé** (ou les parts du peintre à bruit) :
/// une par suite de cases au même bloc, aussi large que la suite. Une case
/// vide ne donne rien.
pub fn bandes(resolues: &[Resolue]) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    for b in resolues.iter().filter_map(|r| r.bloc.as_ref()) {
        match out.last_mut() {
            Some((n, dernier)) if dernier == b => *n += 1,
            _ => out.push((1, b.clone())),
        }
    }
    out
}

/// **Ce que la barre de blocs en prend** : les blocs des bandes, dans
/// l'ordre ; s'il y en a plus que de `places`, autant d'entre eux RÉPARTIS
/// du premier au dernier — les deux bouts toujours.
pub fn pour_la_barre(bandes: &[(u32, String)], places: usize) -> Vec<String> {
    let m = bandes.len();
    if m <= places {
        return bandes.iter().map(|(_, b)| b.clone()).collect();
    }
    (0..places)
        .map(|k| bandes[reparti(k, places, m)].1.clone())
        .collect()
}
