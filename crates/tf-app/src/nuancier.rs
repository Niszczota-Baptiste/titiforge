//! **Choisir un bloc sans connaître son identifiant.**
//!
//! Un champ de bloc qui n'accepte que `minecraft:oak_stairs[facing=east]`
//! tapé à la main n'est utilisable que par qui connaît déjà l'identifiant —
//! c'est-à-dire par personne, sur un serveur qui en déclare 1 678 de plus que
//! le jeu. Le nuancier propose, dans l'ordre où l'on s'en sert :
//!
//! 1. le bloc **visé** — la pipette : on regarde un bloc, on le prend ;
//! 2. les **récents** — on repose presque toujours ce qu'on vient de poser ;
//! 3. ce que le **monde** porte déjà, sous l'état EXACT que le jeu a écrit —
//!    ce qu'un `//replace` doit viser pour ne rien rater ;
//! 4. tout ce que le **pack** déclare.
//!
//! Un bloc du serveur porte aussi son NOM FRANÇAIS et sa CATÉGORIE, ceux du
//! codex du site (`crate::minefield`) : la recherche lit le nom — « encrier »
//! trouve `minefield:inkwell_with_feather`, comme le sélecteur du WorldEdit
//! du site —, et le catalogue se range en RAYONS (`Rayon`).
//!
//! Pur : ce qui se décide ici — quel candidat, dans quel ordre, ce qui est
//! connu — se teste sans fenêtre. L'interface le dessine, la coque le nourrit.

use tf_ops::catalogue::{bloc_affiche, cle_de_bloc, Descripteur, Params, Saisie, Valeur};

/// Combien de blocs récents on retient.
pub const MAX_RECENTS: usize = 12;

/// L'air n'a pas de blockstate dans un pack — il n'a rien à dessiner — et
/// c'est pourtant le bloc qu'on pose le plus : vider, creuser, remplacer par
/// rien. Il est toujours proposé.
const AIR: &str = "minecraft:air";

/// D'où vient une proposition. L'ORDRE des variantes est l'ordre de
/// préférence, à rang de correspondance égal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origine {
    Vise,
    Recent,
    Monde,
    Pack,
}

impl Origine {
    /// Le mot qu'affiche la liste à côté du bloc.
    pub fn nom(self) -> &'static str {
        match self {
            Origine::Vise => "visé",
            Origine::Recent => "récent",
            Origine::Monde => "monde",
            Origine::Pack => "pack",
        }
    }
}

/// Une proposition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidat {
    /// La clé canonique (`nom|k=v`).
    pub cle: String,
    /// Ce qu'on montre ET ce qu'on écrit dans le champ : la syntaxe du jeu.
    pub affiche: String,
    pub origine: Origine,
}

/// Ce que le codex du site dit d'un bloc : son nom français, sa forme PLIÉE
/// (minuscules, sans accent — ce qu'on cherche), sa catégorie.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fiche {
    nom: String,
    plie: String,
    categorie: String,
}

/// **Un rayon du catalogue** : tout, les blocs du jeu, ceux du serveur, ou
/// une catégorie du codex du site — « Construction », « Décoration »…
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Rayon {
    #[default]
    Tout,
    Minecraft,
    Minefield,
    Categorie(String),
}

impl Rayon {
    /// Ce que le choix du rayon affiche.
    pub fn nom(&self) -> String {
        match self {
            Rayon::Tout => "Tous les blocs".into(),
            Rayon::Minecraft => "Minecraft".into(),
            Rayon::Minefield => "Minefield".into(),
            Rayon::Categorie(c) => format!("Minefield › {c}"),
        }
    }
}

/// Le nuancier.
#[derive(Debug, Clone, Default)]
pub struct Nuancier {
    /// Les noms que le pack déclare, triés et uniques.
    pack: Vec<String>,
    /// Les états que la scène a rencontrés, triés et uniques.
    monde: Vec<String>,
    /// Combien d'états de la table de la scène sont déjà dans `monde` : la
    /// table ne fait que grandir, on ne relit que la fin.
    monde_vus: usize,
    /// QUELLE table on suit — la scène en refait une à chaque rechargement.
    table: u32,
    /// Le plus récent d'abord.
    recents: Vec<String>,
    /// Nom français et catégorie, par NOM de bloc (sans état) — ceux du
    /// codex du site (`decrire`).
    fiches: std::sync::Arc<std::collections::HashMap<String, Fiche>>,
}

impl Nuancier {
    /// Un nuancier sur les noms d'un pack.
    pub fn new<S: AsRef<str>>(pack: impl IntoIterator<Item = S>) -> Nuancier {
        let mut pack: Vec<String> = pack
            .into_iter()
            .map(|s| s.as_ref().to_string())
            .chain(std::iter::once(AIR.to_string()))
            .collect();
        pack.sort_unstable();
        pack.dedup();
        Nuancier {
            pack,
            ..Default::default()
        }
    }

    /// Change de pack et de monde, en gardant les récents : ils sont une
    /// habitude de l'utilisateur, pas une propriété du monde.
    pub fn repartir<S: AsRef<str>>(&mut self, pack: impl IntoIterator<Item = S>) {
        let recents = std::mem::take(&mut self.recents);
        let fiches = self.fiches.clone();
        *self = Nuancier::new(pack);
        self.recents = recents;
        self.fiches = fiches;
    }

    /// **Donne leur nom français et leur catégorie aux blocs** — `(clé, nom,
    /// catégorie)`, ceux du codex du site (`crate::minefield::fiches`). Ils
    /// survivent à un changement de monde (`repartir`) : ils viennent de
    /// l'application, pas du monde.
    pub fn decrire<'a>(&mut self, fiches: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) {
        let m = fiches
            .into_iter()
            .map(|(cle, nom, categorie)| {
                (
                    cle.to_string(),
                    Fiche {
                        nom: nom.to_string(),
                        plie: crate::bibliotheque::plier(nom),
                        categorie: categorie.to_string(),
                    },
                )
            })
            .collect();
        self.fiches = std::sync::Arc::new(m);
    }

    /// La fiche d'un bloc, par son NOM : l'état n'y change rien.
    fn fiche(&self, cle: &str) -> Option<&Fiche> {
        let nom = cle.split_once('|').map_or(cle, |(n, _)| n);
        self.fiches.get(nom)
    }

    /// **Le nom français d'un bloc**, s'il en a un — « Encrier avec plume ».
    pub fn nom_francais(&self, cle: &str) -> Option<&str> {
        self.fiche(cle)
            .map(|f| f.nom.as_str())
            .filter(|n| !n.is_empty())
    }

    /// **La catégorie d'un bloc** dans le codex du site, s'il en a une.
    pub fn categorie(&self, cle: &str) -> Option<&str> {
        self.fiche(cle)
            .map(|f| f.categorie.as_str())
            .filter(|c| !c.is_empty())
    }

    /// **Comment appeler un bloc** : son nom français s'il en a un, son nom
    /// court sinon (`gestes::nom_court`) — le titre du Bloc actif, et ce dont
    /// une tuile sans icône tire ses initiales.
    pub fn titre(&self, cle: &str) -> String {
        self.nom_francais(cle)
            .map(str::to_string)
            .unwrap_or_else(|| crate::gestes::nom_court(cle))
    }

    /// **La bulle d'un bloc** : son nom français, puis son identifiant et sa
    /// catégorie — ou son nom court et son identifiant.
    pub fn bulle(&self, cle: &str) -> String {
        match (self.nom_francais(cle), self.categorie(cle)) {
            (Some(nom), Some(cat)) => format!("{nom}\n{cle} · {cat}"),
            (Some(nom), None) => format!("{nom}\n{cle}"),
            (None, _) => format!("{} — {cle}", crate::gestes::nom_court(cle)),
        }
    }

    /// **Ce bloc est-il dans ce rayon ?**
    pub fn dans_le_rayon(&self, rayon: &Rayon, cle: &str) -> bool {
        match rayon {
            Rayon::Tout => true,
            Rayon::Minecraft => cle.starts_with("minecraft:"),
            Rayon::Minefield => cle.starts_with("minefield:"),
            Rayon::Categorie(c) => self.categorie(cle) == Some(c.as_str()),
        }
    }

    /// **Les rayons qui ont des blocs**, et combien : tous, les blocs du jeu,
    /// ceux du serveur, puis chaque catégorie, de la plus fournie à la moins
    /// fournie — l'ordre alphabétique départage. Un rayon vide n'est pas
    /// proposé : il ne montrerait rien.
    pub fn rayons(&self) -> Vec<(Rayon, usize)> {
        let compte = |r: &Rayon| {
            self.pack
                .iter()
                .filter(|c| self.dans_le_rayon(r, c))
                .count()
        };
        let mut v: Vec<(Rayon, usize)> = [Rayon::Tout, Rayon::Minecraft, Rayon::Minefield]
            .into_iter()
            .map(|r| {
                let n = compte(&r);
                (r, n)
            })
            .filter(|(_, n)| *n > 0)
            .collect();
        let mut categories: std::collections::BTreeMap<&str, usize> = Default::default();
        for c in &self.pack {
            if let Some(cat) = self.categorie(c) {
                *categories.entry(cat).or_default() += 1;
            }
        }
        let mut categories: Vec<(&str, usize)> = categories.into_iter().collect();
        categories.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v.extend(
            categories
                .into_iter()
                .map(|(c, n)| (Rayon::Categorie(c.to_string()), n)),
        );
        v
    }

    /// **Ce que le catalogue montre** : le pack dans son ordre, ou ce qui
    /// répond à la recherche dans l'ordre de `chercher` — dans le rayon
    /// choisi, au plus `max`.
    pub fn catalogue(&self, recherche: &str, rayon: &Rayon, max: usize) -> Vec<String> {
        if recherche.trim().is_empty() {
            self.pack
                .iter()
                .filter(|c| self.dans_le_rayon(rayon, c))
                .take(max)
                .cloned()
                .collect()
        } else {
            self.chercher(recherche, None, usize::MAX)
                .into_iter()
                .map(|c| c.cle)
                .filter(|c| self.dans_le_rayon(rayon, c))
                .take(max)
                .collect()
        }
    }

    /// Combien d'états de la table de la scène ont déjà été lus.
    pub fn monde_vus(&self) -> usize {
        self.monde_vus
    }

    /// **Suit la table d'états de la scène**, à appeler à chaque image : rien
    /// n'est lu tant qu'elle n'a pas bougé. `etats` la parcourt du début ;
    /// seuls ceux d'après `monde_vus` sont lus.
    ///
    /// `table` dit LAQUELLE : la scène en refait une à chaque rechargement
    /// (`Ouvert::rechargements`), et une table neuve n'est pas la suite de
    /// l'ancienne. Deviner le changement à la longueur — « plus courte, donc
    /// une autre » — ratait une table rechargée plus LONGUE : on en aurait
    /// sauté le début, en gardant les blocs de l'ancienne. Une table plus
    /// courte que ce qu'on a vu repart aussi de zéro, qui qu'en dise l'appelant.
    pub fn suivre_monde<'a>(
        &mut self,
        table: u32,
        etats: impl Iterator<Item = &'a str>,
        total: usize,
    ) {
        if table == self.table && total == self.monde_vus {
            return;
        }
        if table != self.table || total < self.monde_vus {
            self.monde.clear();
            self.monde_vus = 0;
            self.table = table;
        }
        for e in etats.skip(self.monde_vus) {
            if let Err(i) = self.monde.binary_search_by(|x| x.as_str().cmp(e)) {
                self.monde.insert(i, e.to_string());
            }
        }
        self.monde_vus = total;
    }

    /// Les récents, le plus récent d'abord.
    pub fn recents(&self) -> &[String] {
        &self.recents
    }

    /// Les noms que le pack déclare, triés — ce que le catalogue montre
    /// quand on n'y cherche rien.
    pub fn pack(&self) -> &[String] {
        &self.pack
    }

    /// **Note qu'un bloc a servi.** Il passe en tête des récents — une seule
    /// fois. L'air n'y entre pas (il est toujours proposé), ni ce qui ne se
    /// lit pas comme un bloc : un récent qu'on ne pourrait pas reposer n'en
    /// est pas un. Rend `true` si la liste a changé.
    pub fn utiliser(&mut self, texte: &str) -> bool {
        let Ok(cle) = cle_de_bloc(texte) else {
            return false;
        };
        if cle == AIR || self.recents.first() == Some(&cle) {
            return false;
        }
        self.recents.retain(|r| *r != cle);
        self.recents.insert(0, cle);
        self.recents.truncate(MAX_RECENTS);
        true
    }

    /// Note tous les blocs qu'une opération va poser ou viser — ses
    /// paramètres de bloc et chaque entrée de ses mélanges. Rend `true` si
    /// les récents ont changé.
    pub fn utiliser_params(&mut self, d: &Descripteur, p: &Params) -> bool {
        let mut change = false;
        for decl in d.params {
            match (decl.saisie, p.get(decl.nom)) {
                (Saisie::Bloc, Some(Valeur::Texte(t))) => change |= self.utiliser(t),
                (Saisie::Melange | Saisie::Bandes, Some(Valeur::Melange(v))) => {
                    for (_, b) in v {
                        change |= self.utiliser(b);
                    }
                }
                _ => {}
            }
        }
        change
    }

    /// **Ce bloc est-il connu ?** Du pack par son nom, ou du monde par son
    /// état exact. Un bloc inconnu des deux est très probablement une faute
    /// de frappe — et le jeu remplace par de l'air ce qu'il ne connaît pas.
    ///
    /// Sans pack (aucun nom chargé), rien n'est jugé : `true`.
    pub fn connu(&self, cle: &str) -> bool {
        if self.pack.len() <= 1 {
            return true;
        }
        let nom = cle.split_once('|').map_or(cle, |(n, _)| n);
        self.pack.binary_search_by(|x| x.as_str().cmp(nom)).is_ok()
            || self.monde.binary_search_by(|x| x.as_str().cmp(cle)).is_ok()
    }

    /// **Combien d'états le monde porte sous ce NOM**, quand on l'a tapé nu.
    /// L'herbe que le jeu écrit est toujours `grass_block|snowy=false`, un
    /// escalier porte toujours ses quatre propriétés : un masque d'état
    /// EXACT tapé `grass_block` ne les visera pas — que le monde porte aussi
    /// le nom nu (ce que titiforge pose, il le pose sans état par défaut,
    /// `porte`) ou non.
    ///
    /// `None` quand le monde n'en porte aucun sous ce nom : rien à dire. Une
    /// clé qui porte déjà un état n'a, par construction, rien sous elle. Le
    /// monde, c'est ce que la scène a RENCONTRÉ — une partie jamais chargée
    /// peut porter autre chose, et ce compte ne prétend pas le contraire.
    pub fn etats_sous_le_nom(&self, cle: &str) -> Option<usize> {
        // Les états d'un nom sont CONTIGUS dans la liste triée : `|` passe
        // après tout caractère permis dans un nom, donc `grass_block_x` les
        // précède et `gravel` les suit.
        let prefixe = format!("{cle}|");
        let debut = self
            .monde
            .partition_point(|x| x.as_str() < prefixe.as_str());
        let n = self.monde[debut..]
            .iter()
            .take_while(|x| x.starts_with(&prefixe))
            .count();
        (n > 0).then_some(n)
    }

    /// **Le monde porte-t-il cet état EXACT ?** (Ce que la scène a rencontré.)
    pub fn porte(&self, cle: &str) -> bool {
        self.monde.binary_search_by(|x| x.as_str().cmp(cle)).is_ok()
    }

    /// **Les propositions pour ce qui est tapé**, au plus `n`.
    ///
    /// Sans rien de tapé : le visé, les récents, puis ce que le monde porte —
    /// pas le pack entier, deux mille noms ne sont pas une proposition.
    ///
    /// Sinon, classées par correspondance (exacte, préfixe, début de mot,
    /// contenu), puis par origine, puis les plus courtes d'abord — à
    /// correspondance égale, la plus courte est la moins spécialisée — puis
    /// par ordre alphabétique, pour un ordre TOTAL : une liste qui change
    /// d'une image à l'autre se lit « l'outil est instable ».
    pub fn chercher(&self, requete: &str, vise: Option<&str>, n: usize) -> Vec<Candidat> {
        let q = Requete::new(requete);
        let mut vus: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut trouves: Vec<(u32, Origine, &str)> = Vec::new();
        let sources = vise
            .into_iter()
            .map(|v| (Origine::Vise, v))
            .chain(self.recents.iter().map(|r| (Origine::Recent, r.as_str())))
            .chain(self.monde.iter().map(|m| (Origine::Monde, m.as_str())))
            .chain(
                self.pack
                    .iter()
                    .filter(|_| !q.vide())
                    .map(|p| (Origine::Pack, p.as_str())),
            );
        for (origine, cle) in sources {
            if !vus.insert(cle) {
                continue;
            }
            if q.vide() {
                trouves.push((0, origine, cle));
            } else if let Some(r) = q.rang(cle, self.fiche(cle).map(|f| f.plie.as_str())) {
                trouves.push((r, origine, cle));
            }
        }
        if !q.vide() {
            trouves.sort_unstable_by(|a, b| {
                (a.0, a.1, a.2.len(), a.2).cmp(&(b.0, b.1, b.2.len(), b.2))
            });
        }
        trouves
            .into_iter()
            .take(n)
            .map(|(_, origine, cle)| Candidat {
                cle: cle.to_string(),
                affiche: bloc_affiche(cle),
                origine,
            })
            .collect()
    }

    /// Les récents, une clé par ligne — pour les retrouver au prochain
    /// lancement.
    pub fn recents_en_texte(&self) -> String {
        let mut t = self.recents.join("\n");
        t.push('\n');
        t
    }

    /// Relit des récents écrits par [`recents_en_texte`](Self::recents_en_texte).
    /// Une ligne qui ne se lit pas comme un bloc est sautée : un fichier
    /// retouché à la main ne doit pas empêcher d'ouvrir.
    pub fn relire_recents(&mut self, texte: &str) {
        let mut v: Vec<String> = Vec::new();
        for l in texte.lines() {
            if let Ok(c) = cle_de_bloc(l) {
                if c != AIR && !v.contains(&c) {
                    v.push(c);
                }
            }
        }
        v.truncate(MAX_RECENTS);
        self.recents = v;
    }
}

/// Le fichier des blocs récents, à côté des séances et des mondes récents :
/// `<données>/titiforge/blocs.txt`.
pub fn fichier_blocs(seances: &std::path::Path) -> Option<std::path::PathBuf> {
    Some(seances.parent()?.join("blocs.txt"))
}

/// Ce qui est tapé, ramené à la forme des clés : minuscules, et la syntaxe du
/// jeu traduite — `[` devient `|`, `]` disparaît — pour qu'un début de
/// propriétés tapé à la main trouve les états qui les portent.
struct Requete {
    mots: Vec<String>,
    /// Les mêmes mots PLIÉS — minuscules, sans accent —, lus dans le nom
    /// français : « échelle » et « echelle » trouvent « Échelle en chêne ».
    plies: Vec<String>,
}

impl Requete {
    fn new(texte: &str) -> Requete {
        let t: String = texte
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| *c != ']')
            .map(|c| if c == '[' { '|' } else { c })
            .collect();
        let mots: Vec<String> = t.split_whitespace().map(str::to_string).collect();
        let plies = mots.iter().map(|m| crate::bibliotheque::plier(m)).collect();
        Requete { mots, plies }
    }

    fn vide(&self) -> bool {
        self.mots.is_empty()
    }

    /// Le rang de correspondance d'une clé — plus petit, meilleur — ou
    /// `None` si un mot n'y est pas. Celui d'une requête de plusieurs mots est
    /// la SOMME des rangs de ses mots : avec le seul pire, « oak st » classait
    /// `dark_oak_stool` à égalité avec `oak_stool`, parce que « st » y est
    /// dans les deux un début de mot — et perdait que « oak » COMMENCE l'un
    /// des deux noms.
    ///
    /// Un mot se lit aussi dans le NOM FRANÇAIS du bloc, plié (`nom_plie`),
    /// et le meilleur des deux rangs compte : « chaise » trouve une chaise
    /// que son identifiant appelle `chair`.
    fn rang(&self, cle: &str, nom_plie: Option<&str>) -> Option<u32> {
        let nom = cle.split_once('|').map_or(cle, |(n, _)| n);
        let chemin = nom.split_once(':').map_or(nom, |(_, c)| c);
        let mut somme = 0u32;
        for (m, plie) in self.mots.iter().zip(&self.plies) {
            let par_cle = if cle == m || nom == m || chemin == m {
                Some(0)
            } else if cle.starts_with(m.as_str()) || chemin.starts_with(m.as_str()) {
                Some(1)
            } else if chemin.split(['_', '/']).any(|w| w.starts_with(m.as_str())) {
                Some(2)
            } else if cle.contains(m.as_str()) {
                Some(3)
            } else {
                None
            };
            let par_nom = nom_plie.and_then(|n| rang_dans_le_nom(n, plie));
            somme += match (par_cle, par_nom) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => return None,
            };
        }
        Some(somme)
    }
}

/// **Le rang d'un mot dans un nom français plié** : un mot ENTIER du nom
/// (1), le début d'un mot (2), n'importe où (3) — ou `None`. Jamais 0 : le
/// rang exact reste à l'identifiant, qu'on a tapé en entier.
fn rang_dans_le_nom(nom_plie: &str, mot: &str) -> Option<u32> {
    let mut mots = nom_plie.split(|c: char| !c.is_alphanumeric());
    if mots.clone().any(|w| w == mot) {
        Some(1)
    } else if mots.any(|w| w.starts_with(mot)) {
        Some(2)
    } else if nom_plie.contains(mot) {
        Some(3)
    } else {
        None
    }
}
