//! **La bibliothèque de plans** — le *Blueprint Browser* d'Axiom.
//!
//! Un DOSSIER, et rien d'autre : `plans/` dans le dossier de l'application,
//! celui des séances et des plantages (`TITIFORGE_PLANS` le déplace). Un plan
//! y est un fichier d'échange : un `.schem` quand c'est nous qui le rangeons
//! — WorldEdit le relit —, et ce que Litematica, WorldEdit ou un bloc de
//! structure ont écrit s'y dépose tel quel, en sous-dossiers si l'on veut.
//!
//! Pas d'index à côté des fichiers : un index se désaccorde du dossier dès
//! qu'on y copie un fichier à la main, et c'est le geste qu'on attend de
//! quelqu'un qui se fait une bibliothèque. Le dossier EST la vérité ; la
//! liste se relit quand on le demande, et après chaque rangement.
//!
//! Pur, sans fenêtre : on le teste sur un dossier temporaire.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Au-delà, la liste se tronque et le DIT : la relire à chaque rangement ne
/// doit pas figer l'interface, et dix mille plans ne se parcourent pas à
/// l'œil de toute façon — on les cherche.
pub const PLANS_MAX: usize = 2000;

/// Les sous-dossiers ne descendent pas plus bas que ça, racine comprise. Et
/// un lien symbolique vers un DOSSIER ne se suit pas : un lien vers un parent
/// ferait une boucle sans fin. Un lien vers un fichier, lui, se montre.
pub const PROFONDEUR_MAX: usize = 8;

/// Un plan de la bibliothèque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Son chemin depuis la racine, dossiers compris, séparé par « / » sur
    /// tous les systèmes — ce qu'on affiche, et ce que la recherche lit.
    pub relatif: String,
    pub chemin: PathBuf,
    pub octets: u64,
    pub modifie: SystemTime,
}

impl Plan {
    /// Son nom, sans dossier ni extension.
    pub fn nom(&self) -> &str {
        let fichier = self.relatif.rsplit('/').next().unwrap_or(&self.relatif);
        match fichier.rfind('.') {
            Some(i) if i > 0 => &fichier[..i],
            _ => fichier,
        }
    }

    /// Son dossier dans la bibliothèque — vide à la racine.
    pub fn dossier(&self) -> &str {
        match self.relatif.rfind('/') {
            Some(i) => &self.relatif[..i],
            None => "",
        }
    }
}

/// Ce que la lecture du dossier a trouvé.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rayonnage {
    /// Dans l'ordre du chemin, sans tenir compte de la casse : les dossiers
    /// se regroupent d'eux-mêmes.
    pub plans: Vec<Plan>,
    /// Des plans ou des dossiers ont été laissés de côté — au-delà de
    /// [`PLANS_MAX`] plans, ou de [`PROFONDEUR_MAX`] dossiers.
    pub tronque: bool,
}

/// **Où vit la bibliothèque**, l'environnement étant DONNÉ — pour se tester
/// sans toucher aux variables du processus, que les tests partagent. Une
/// variable VIDE vaut absente, comme pour les séances.
pub fn racine_selon(env: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(p) = env("TITIFORGE_PLANS").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(tf_world::session::dossier_de_l_application_selon(env)?.join("plans"))
}

/// [`racine_selon`], l'environnement du processus.
pub fn racine_par_defaut() -> Option<PathBuf> {
    racine_selon(&|n| std::env::var_os(n))
}

/// Une extension de fichier d'échange — reconnue pour la LISTE seulement :
/// c'est la lecture qui décidera, par les octets. Le `.schematic` d'avant
/// 1.13 en est : la lecture le refuse en le NOMMANT, ce qui vaut mieux
/// qu'un fichier que la liste tairait.
fn est_un_plan(chemin: &Path) -> bool {
    let Some(ext) = chemin
        .extension()
        .map(|x| x.to_string_lossy().to_ascii_lowercase())
    else {
        return false;
    };
    ext == "schematic"
        || tf_formats::Format::TOUS
            .iter()
            .any(|f| f.extension() == ext)
}

/// **Les plans du dossier**, sous-dossiers compris. Une racine qui n'existe
/// pas encore est une bibliothèque VIDE, pas une erreur : elle naît au
/// premier rangement.
pub fn parcourir(racine: &Path) -> Rayonnage {
    parcourir_borne(racine, PLANS_MAX, PROFONDEUR_MAX)
}

/// [`parcourir`], ses plafonds donnés.
///
/// Les noms qui commencent par un point sont ignorés — fichiers cachés, et
/// le temporaire qu'une écriture en cours laisse à côté de son nom
/// ([`crate::moteur::ecrire_sans_ecraser`]).
pub fn parcourir_borne(racine: &Path, max: usize, profondeur: usize) -> Rayonnage {
    let mut r = Rayonnage::default();
    // Une pile explicite : une récursion ne coûterait rien ici, mais une
    // pile se BORNE à la lecture du code.
    let mut a_lire: Vec<(PathBuf, String, usize)> = vec![(racine.to_path_buf(), String::new(), 0)];
    while let Some((dossier, prefixe, niveau)) = a_lire.pop() {
        let Ok(lecture) = std::fs::read_dir(&dossier) else {
            continue;
        };
        for entree in lecture.flatten() {
            let nom = entree.file_name().to_string_lossy().into_owned();
            if nom.starts_with('.') {
                continue;
            }
            // Le TYPE de l'entrée, pas celui de sa cible : un lien
            // symbolique n'est pas un dossier ici, donc jamais descendu.
            let Ok(genre) = entree.file_type() else {
                continue;
            };
            let relatif = if prefixe.is_empty() {
                nom.clone()
            } else {
                format!("{prefixe}/{nom}")
            };
            if genre.is_dir() {
                if niveau + 1 < profondeur {
                    a_lire.push((entree.path(), relatif, niveau + 1));
                } else {
                    r.tronque = true;
                }
                continue;
            }
            if !est_un_plan(Path::new(&nom)) {
                continue;
            }
            // `fs::metadata` SUIT le lien : c'est la cible qui doit être un
            // fichier, et c'est son poids qu'on montre.
            let chemin = entree.path();
            let Ok(m) = std::fs::metadata(&chemin) else {
                continue;
            };
            if !(genre.is_file() || genre.is_symlink()) || !m.is_file() {
                continue;
            }
            if r.plans.len() >= max {
                r.tronque = true;
                continue;
            }
            r.plans.push(Plan {
                relatif,
                chemin,
                octets: m.len(),
                modifie: m.modified().unwrap_or(std::time::UNIX_EPOCH),
            });
        }
    }
    // L'ordre de `read_dir` est celui du système de fichiers : il ne promet
    // rien. Le chemin entier départage, donc l'ordre est TOTAL.
    r.plans.sort_by(|a, b| {
        a.relatif
            .to_lowercase()
            .cmp(&b.relatif.to_lowercase())
            .then_with(|| a.relatif.cmp(&b.relatif))
    });
    r
}

/// Un texte tel qu'on le CHERCHE : en minuscules et sans accent. « eglise »
/// trouve « Église », et un clavier sans accents trouve tout.
pub fn plier(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            autre => out.push(autre),
        }
    }
    out
}

/// **Les plans qui répondent à une recherche** : CHAQUE mot doit se trouver
/// dans le chemin — dossier compris, donc « tours » trouve tout ce qui est
/// rangé sous `tours/`. Une recherche vide rend tout, dans l'ordre.
pub fn chercher<'a>(plans: &'a [Plan], recherche: &str) -> Vec<&'a Plan> {
    let mots: Vec<String> = plier(recherche)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    plans
        .iter()
        .filter(|p| {
            let chemin = plier(&p.relatif);
            mots.iter().all(|m| chemin.contains(m.as_str()))
        })
        .collect()
}

/// **Où ranger un plan d'après le nom tapé** — « tours/donjon » range
/// `donjon.schem` dans le sous-dossier `tours`. Chaque morceau devient un
/// nom de fichier valable sous Windows (`etat::nom_de_fichier`), accents et
/// hangeul compris. Un morceau qui commence par un point est REFUSÉ : « .. »
/// sortirait de la bibliothèque, et « .brouillon » y serait caché —
/// [`parcourir`] ne le montrerait jamais, un plan rangé pour disparaître.
/// Le chemin rendu peut être PRIS : c'est l'écriture qui le numérote, jamais
/// elle n'écrase.
pub fn chemin_pour(racine: &Path, nom: &str) -> Result<PathBuf, String> {
    let morceaux: Vec<&str> = nom
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect();
    let Some((dernier, dossiers)) = morceaux.split_last() else {
        return Err("un plan a besoin d'un nom".into());
    };
    for m in &morceaux {
        if *m == "." || *m == ".." {
            return Err(format!(
                "« {m} » ne désigne pas un dossier de la bibliothèque"
            ));
        }
        if m.starts_with('.') {
            return Err(format!(
                "« {m} » commence par un point : un nom caché, que la bibliothèque \
                 ne montrerait pas"
            ));
        }
    }
    let mut chemin = racine.to_path_buf();
    for d in dossiers {
        chemin.push(crate::etat::nom_de_fichier(d));
    }
    // « donjon.schem » tapé en entier ne devient pas « donjon.schem.schem ».
    let ext = format!(".{}", tf_formats::Format::SpongeV3.extension());
    let tige = match dernier.len().checked_sub(ext.len()) {
        Some(i) if dernier.is_char_boundary(i) && dernier[i..].eq_ignore_ascii_case(&ext) => {
            &dernier[..i]
        }
        _ => dernier,
    };
    chemin.push(format!("{}{ext}", crate::etat::nom_de_fichier(tige)));
    Ok(chemin)
}

/// **Le nom qu'un plan rangé prend d'abord** : celui du fichier d'où vient
/// le presse-papiers, sans son extension — « porte.litematic » propose
/// « porte » —, et « plan » pour une sélection copiée, qui n'a pas de nom.
pub fn nom_propose(source: &str) -> String {
    let est_fichier = Path::new(source)
        .extension()
        .is_some_and(|_| est_un_plan(Path::new(source)));
    if !est_fichier {
        return "plan".into();
    }
    Path::new(source)
        .file_stem()
        .map(|t| t.to_string_lossy().into_owned())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "plan".into())
}
