//! **Les blocs `minefield:*` embarqués** — la liste du WorldEdit du site.
//!
//! Le serveur déclare 1 678 blocs que le jeu n'a pas. Tant que le pack du
//! serveur n'était pas là — une installation vanilla, un pack sans ses
//! blockstates —, le catalogue ne les montrait pas, le sélecteur ne les
//! proposait pas, et le Bloc actif ignorait leurs propriétés (`vertical`,
//! `offset`, `model`, `position`…). Le site les connaît tous : son codex
//! (`titisite/public/codex`) porte le blockstate de chacun
//! (`blockstates.json`), son nom français et sa catégorie (`codex.json`) —
//! c'est la liste que propose son WorldEdit.
//!
//! On en EMBARQUE ce que la liste des blocs demande, et rien d'autre : le
//! nom, la catégorie, le nom français, les valeurs que chaque propriété peut
//! prendre. Ni texture ni modèle : l'icône vient du pack quand il est là.
//!
//! Le fichier (`minefield.txt`) est du TEXTE, relu en revue comme du code, et
//! ENGENDRÉ — jamais retouché à la main (`examples/engendrer_minefield.rs`).
//! Son décodeur rend `None` au moindre doute, et un test exige qu'il se
//! relise et soit exactement ce que l'encodeur écrit.

use std::collections::{BTreeMap, BTreeSet, HashMap};

/// La première ligne du fichier : son format et sa version.
pub const ENTETE: &str = "titiforge-minefield 1";

/// La deuxième : d'où il vient et comment le refaire. Une ligne qui commence
/// par `#` est un commentaire ; l'encodeur écrit celle-ci, et seulement elle.
pub const AVERTISSEMENT: &str =
    "# Engendré depuis le codex du site (titisite/public/codex) — ne pas \
retoucher : cargo run --release -p tf-app --example engendrer_minefield -- <codex> \
crates/tf-app/src/minefield.txt";

/// Le fichier embarqué.
pub const FICHIER: &str = include_str!("minefield.txt");

/// L'espace de noms du serveur.
pub const ESPACE: &str = "minefield:";

/// Ce qu'une propriété peut valoir — la forme de `Blockstate::valeurs`.
pub type Valeurs = BTreeMap<String, BTreeSet<String>>;

/// **Un bloc du serveur**, tel que la liste des blocs le montre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlocMinefield {
    /// `minefield:inkwell_with_feather`.
    pub cle: String,
    /// Sa catégorie dans le codex — « Construction », « Décoration »… ;
    /// vide si le codex n'en dit rien.
    pub categorie: String,
    /// Son nom français — « Encrier avec plume » ; vide si le codex n'en a
    /// pas.
    pub nom: String,
    /// Les valeurs de chaque propriété, telles que son blockstate les déclare.
    pub proprietes: Valeurs,
}

/// **Une entrée du codex du site** (`codex.json`) : l'identifiant SANS son
/// espace de noms, le nom français, la catégorie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntreeCodex {
    pub id: String,
    pub nom: String,
    pub categorie: String,
}

/// Un chemin d'identifiant du jeu : ce qu'une `ResourceLocation` accepte.
fn chemin_valide(c: &str) -> bool {
    !c.is_empty()
        && c.bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'/'))
}

/// Un nom ou une valeur de propriété : ce que `cle_de_bloc` accepte
/// (`tf_ops::catalogue`) — `left_level=-1` existe chez le serveur. Un test
/// relit chaque valeur embarquée par `cle_de_bloc` : deux règles qui
/// divergeraient proposeraient un état qu'on ne peut pas taper.
fn mot_valide(m: &str) -> bool {
    !m.is_empty()
        && m.bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.'))
}

/// Un texte libre (nom, catégorie) qui tient dans UN champ d'une ligne.
fn texte_valide(t: &str) -> bool {
    !t.contains(['\t', '\n', '\r']) && t.trim() == t
}

/// Ce qu'un bloc doit être pour s'écrire — et pour se relire.
fn verifier(b: &BlocMinefield) -> Result<(), String> {
    let chemin = b
        .cle
        .strip_prefix(ESPACE)
        .ok_or_else(|| format!("« {} » n'est pas un bloc minefield:", b.cle))?;
    if !chemin_valide(chemin) {
        return Err(format!("« {} » : identifiant hors de [a-z0-9_.-/]", b.cle));
    }
    if !texte_valide(&b.nom) || !texte_valide(&b.categorie) {
        return Err(format!(
            "« {} » : un nom ou une catégorie porte une tabulation, un saut de ligne ou une \
             espace au bord",
            b.cle
        ));
    }
    for (k, valeurs) in &b.proprietes {
        if !mot_valide(k) || valeurs.is_empty() || !valeurs.iter().all(|v| mot_valide(v)) {
            return Err(format!("« {} » : propriété « {k} » illisible", b.cle));
        }
    }
    Ok(())
}

/// **Écrit la liste** : l'en-tête, l'avertissement, puis un bloc par ligne —
/// `clé`, `catégorie`, `propriétés`, `nom`, séparés par des tabulations ; les
/// propriétés en `k=v1,v2;k2=w`, dans l'ordre. Le nom vient en dernier : il
/// est libre, et c'est le seul champ qui peut porter une espace.
pub fn encoder(blocs: &[BlocMinefield]) -> String {
    let mut t = String::new();
    t.push_str(ENTETE);
    t.push('\n');
    t.push_str(AVERTISSEMENT);
    t.push('\n');
    for b in blocs {
        let props: Vec<String> = b
            .proprietes
            .iter()
            .map(|(k, vs)| {
                let vs: Vec<&str> = vs.iter().map(String::as_str).collect();
                format!("{k}={}", vs.join(","))
            })
            .collect();
        t.push_str(&b.cle);
        t.push('\t');
        t.push_str(&b.categorie);
        t.push('\t');
        t.push_str(&props.join(";"));
        t.push('\t');
        t.push_str(&b.nom);
        t.push('\n');
    }
    t
}

/// **Relit la liste** écrite par [`encoder`] — ou `None` au moindre doute :
/// un autre en-tête, une ligne qui n'a pas ses quatre champs, une propriété
/// ou une valeur en double, un identifiant qui n'est pas un bloc du serveur,
/// des blocs dans le désordre ou en double. Une liste à moitié comprise
/// proposerait des blocs qui n'existent pas.
pub fn decoder(texte: &str) -> Option<Vec<BlocMinefield>> {
    let mut lignes = texte.lines();
    if lignes.next()? != ENTETE {
        return None;
    }
    let mut blocs: Vec<BlocMinefield> = Vec::new();
    for l in lignes {
        if l.starts_with('#') {
            continue;
        }
        let champs: Vec<&str> = l.split('\t').collect();
        let [cle, categorie, props, nom] = champs[..] else {
            return None;
        };
        let mut proprietes = Valeurs::new();
        if !props.is_empty() {
            for p in props.split(';') {
                let (k, vs) = p.split_once('=')?;
                let liste: Vec<&str> = vs.split(',').collect();
                let valeurs: BTreeSet<String> = liste.iter().map(|v| v.to_string()).collect();
                if valeurs.len() != liste.len()
                    || proprietes.insert(k.to_string(), valeurs).is_some()
                {
                    return None;
                }
            }
        }
        let b = BlocMinefield {
            cle: cle.to_string(),
            categorie: categorie.to_string(),
            nom: nom.to_string(),
            proprietes,
        };
        verifier(&b).ok()?;
        if blocs.last().is_some_and(|prec| prec.cle >= b.cle) {
            return None;
        }
        blocs.push(b);
    }
    Some(blocs)
}

/// **La liste depuis le codex du site** : chaque blockstate `minefield:*`
/// avec ses propriétés (`Blockstate::valeurs`, la règle qui lit un pack), son
/// nom français et sa catégorie pris dans `codex.json` — la PREMIÈRE entrée
/// d'un identifiant gagne, comme sur le site. Ce qui ne s'écrirait pas se
/// refuse en nommant le bloc, plutôt que de partir à moitié.
pub fn depuis_le_codex<'a>(
    blockstates: impl IntoIterator<Item = (&'a str, Valeurs)>,
    codex: &[EntreeCodex],
) -> Result<Vec<BlocMinefield>, String> {
    let mut fiches: HashMap<&str, &EntreeCodex> = HashMap::new();
    for e in codex {
        fiches.entry(e.id.as_str()).or_insert(e);
    }
    let mut blocs = Vec::new();
    for (nom, proprietes) in blockstates {
        let Some(id) = nom.strip_prefix(ESPACE) else {
            continue;
        };
        let fiche = fiches.get(id);
        let b = BlocMinefield {
            cle: nom.to_string(),
            categorie: fiche
                .map(|f| f.categorie.trim().to_string())
                .unwrap_or_default(),
            nom: fiche.map(|f| f.nom.trim().to_string()).unwrap_or_default(),
            proprietes,
        };
        verifier(&b)?;
        blocs.push(b);
    }
    blocs.sort_by(|a, b| a.cle.cmp(&b.cle));
    if let Some(w) = blocs.windows(2).find(|w| w[0].cle == w[1].cle) {
        return Err(format!("« {} » deux fois", w[0].cle));
    }
    Ok(blocs)
}

/// **La liste embarquée**, relue une fois. Un fichier qui ne se relirait pas
/// donnerait une liste vide — jamais une liste fausse ; un test exige qu'il
/// se relise.
pub fn embarques() -> &'static [BlocMinefield] {
    static LISTE: std::sync::OnceLock<Vec<BlocMinefield>> = std::sync::OnceLock::new();
    LISTE.get_or_init(|| decoder(FICHIER).unwrap_or_default())
}

/// Ce que le sélecteur en retient : la clé, le nom français, la catégorie
/// (`Nuancier::decrire`).
pub fn fiches() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    embarques()
        .iter()
        .map(|b| (b.cle.as_str(), b.nom.as_str(), b.categorie.as_str()))
}

/// **Complète les propriétés d'un pack** avec celles des blocs embarqués
/// qu'il ne déclare pas. Un bloc que le pack déclare garde SES propriétés :
/// c'est son blockstate qu'on dessine.
pub fn completer(proprietes: &mut crate::palettes::Proprietes, blocs: &[BlocMinefield]) {
    for b in blocs {
        proprietes
            .entry(b.cle.clone())
            .or_insert_with(|| b.proprietes.clone());
    }
}
