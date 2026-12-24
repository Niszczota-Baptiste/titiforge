//! **Ce qui reste quand quelque chose casse.**
//!
//! Une panique est un défaut du PROGRAMME, jamais de l'utilisateur, et elle
//! doit laisser trois choses — il faut les trois :
//!
//! - **un rapport sur le disque** (`plantages/`, à côté des séances). Sous
//!   Windows l'application n'a pas de console : ce qui s'écrit sur la sortie
//!   d'erreur ne se lit nulle part, et « ça s'est fermé » ne désigne rien.
//!   Le rapport dit OÙ (fichier, ligne) et QUOI — de quoi corriger sans
//!   avoir à reproduire ;
//! - **un fil moteur qui continue** (`moteur.rs`) : l'opération qui casse
//!   rend un échec qui le dit, et la suivante part. Sans ça, la première
//!   panique laissait l'interface vivante et le moteur mort jusqu'au
//!   redémarrage — « les boutons ne font plus rien » ;
//! - **une boîte de dialogue** si c'est la fenêtre elle-même qui tombe
//!   (`main.rs`) : c'est la seule chose qu'un double clic laisse voir.
//!
//! Le crochet (`installer`) ne DÉCIDE rien : il écrit et retient. Ce qui
//! rattrape la panique — le fil moteur, `main` — lit `derniere` pour dire à
//! l'utilisateur où est le rapport.

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Au-delà, on n'écrit plus de rapport pour ce processus : une panique dans
/// une boucle (une région illisible relue à chaque image) remplirait le
/// disque de fichiers identiques. On continue de RETENIR la dernière.
pub const RAPPORTS_PAR_PROCESSUS: usize = 20;

/// Ce que le crochet a retenu de la dernière panique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panique {
    /// Ce que la panique a dit.
    pub message: String,
    /// `fichier:ligne:colonne`, quand le crochet l'a vu.
    pub lieu: Option<String>,
    /// Le rapport écrit, s'il a pu l'être.
    pub rapport: Option<PathBuf>,
}

static DERNIERE: Mutex<Option<Panique>> = Mutex::new(None);
static ECRITS: AtomicUsize = AtomicUsize::new(0);

/// **Le dossier des rapports** : `plantages/` dans le dossier de
/// l'application, celui des séances (`tf_world::session`). `TITIFORGE_PLANTAGES`
/// le déplace, comme `TITIFORGE_SEANCES` déplace les séances.
pub fn dossier_selon(env: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(p) = env("TITIFORGE_PLANTAGES").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    Some(tf_world::session::dossier_de_l_application_selon(env)?.join("plantages"))
}

/// [`dossier_selon`], l'environnement du processus.
pub fn dossier_par_defaut() -> Option<PathBuf> {
    dossier_selon(&|n| std::env::var_os(n))
}

/// **Le message d'une panique**, depuis ce que `catch_unwind` rend. Un
/// `panic!("…")` littéral porte un `&str`, un `panic!("{x}")` une `String` ;
/// le reste (un `panic_any` d'un autre type) n'a pas de texte à montrer.
pub fn message(charge: &(dyn Any + Send)) -> String {
    if let Some(s) = charge.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = charge.downcast_ref::<String>() {
        s.clone()
    } else {
        "panique sans message".to_string()
    }
}

/// **Le texte du rapport.** Lisible par un humain d'abord : c'est
/// l'utilisateur qui l'enverra, et il doit pouvoir RELIRE ce qu'il envoie.
/// Le rapport n'ajoute rien de ce qu'il a ouvert — ni chemin de save, ni nom
/// de monde : le lieu est dans le CODE. Le message d'une panique, lui, peut
/// en citer un ; c'est pour ça que c'est un fichier texte, et pas un envoi.
pub fn rapport(message: &str, lieu: Option<&str>, fil: &str, secondes: u64, pile: &str) -> String {
    format!(
        "titiforge {} — erreur interne\n\
         \n\
         quand   : {secondes} (secondes depuis 1970, UTC)\n\
         système : {} {}\n\
         fil     : {fil}\n\
         où      : {}\n\
         quoi    : {message}\n\
         \n\
         Le travail pas encore écrit dans la save est dans la copie de travail :\n\
         il se reprend en rouvrant le monde.\n\
         \n\
         pile :\n{pile}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        lieu.unwrap_or("inconnu"),
    )
}

/// **Écrit un rapport** dans `dossier`, sans jamais en écraser un : le nom
/// porte l'instant, le processus et un rang, et le fichier est créé NEUF.
pub fn ecrire(dossier: &Path, texte: &str, secondes: u64, rang: usize) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dossier)?;
    let chemin = dossier.join(format!(
        "plantage-{secondes}-{}-{rang}.txt",
        std::process::id()
    ));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&chemin)?;
    f.write_all(texte.as_bytes())?;
    Ok(chemin)
}

/// **Pose le crochet** : le crochet d'avant d'abord (le message habituel sur
/// la sortie d'erreur, utile dans un terminal), puis le rapport, puis la
/// panique RETENUE pour qui la rattrape.
///
/// `dossier = None` : rien n'est écrit, la panique est seulement retenue —
/// une machine sans dossier d'application n'est pas une raison de perdre le
/// message.
pub fn installer(dossier: Option<PathBuf>) {
    let avant = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        avant(info);
        let msg = message(info.payload());
        let lieu = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
        let rang = ECRITS.fetch_add(1, Ordering::Relaxed);
        let rapport = match &dossier {
            Some(d) if rang < RAPPORTS_PAR_PROCESSUS => {
                let fil = std::thread::current();
                let pile = std::backtrace::Backtrace::force_capture().to_string();
                let secondes = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let texte = rapport(
                    &msg,
                    lieu.as_deref(),
                    fil.name().unwrap_or("sans nom"),
                    secondes,
                    &pile,
                );
                ecrire(d, &texte, secondes, rang).ok()
            }
            _ => None,
        };
        retenir(Panique {
            message: msg,
            lieu,
            rapport,
        });
    }));
}

/// Retient une panique. Public pour qu'un test puisse jouer le crochet sans
/// le poser : le crochet est GLOBAL au processus, et les tests d'un même
/// binaire tournent en parallèle.
pub fn retenir(p: Panique) {
    if let Ok(mut g) = DERNIERE.lock() {
        *g = Some(p);
    }
}

/// La dernière panique retenue, s'il y en a une.
pub fn derniere() -> Option<Panique> {
    DERNIERE.lock().ok().and_then(|g| g.clone())
}

/// **Ce qu'on dit à l'utilisateur** d'une panique rattrapée pendant `quoi`.
///
/// `charge` est ce que `catch_unwind` a rendu ; `retenue`, ce que le crochet a
/// vu — elle ne sert que si elle parle de la MÊME panique (même message),
/// sinon on citerait le rapport d'une autre.
pub fn dire(quoi: &str, charge: &(dyn Any + Send), retenue: Option<&Panique>) -> String {
    let msg = message(charge);
    let retenue = retenue.filter(|p| p.message == msg);
    let lieu = retenue
        .and_then(|p| p.lieu.as_deref())
        .map(|l| format!(" ({l})"))
        .unwrap_or_default();
    let ou = match retenue.and_then(|p| p.rapport.as_ref()) {
        Some(r) => format!(" Le rapport : {}.", r.display()),
        None => String::new(),
    };
    format!(
        "erreur interne pendant « {quoi} » : {msg}{lieu}. Rien n'est entré dans \
         l'historique, et le moteur continue ; ce que l'opération avait déjà écrit \
         dans la copie de travail a pu y rester — vérifier la zone avant d'écrire \
         dans la save.{ou}"
    )
}

/// **Ce que dit la boîte quand la fenêtre elle-même tombe** — la seule chose
/// qu'un double clic laisse voir. Elle dit ce qui s'est passé, que le travail
/// n'est PAS perdu, et où est le rapport.
pub fn texte_d_arret(p: Option<&Panique>) -> String {
    let mut t = String::from("titiforge s'est arrêté sur une erreur interne.");
    if let Some(p) = p {
        t.push_str(&format!("\n\n{}", p.message));
        if let Some(l) = &p.lieu {
            t.push_str(&format!("\n({l})"));
        }
    }
    t.push_str(
        "\n\nLe travail pas encore écrit dans la save est dans la copie de \
         travail : il se reprend en rouvrant le monde.",
    );
    if let Some(r) = p.and_then(|p| p.rapport.as_ref()) {
        t.push_str(&format!("\n\nLe rapport : {}", r.display()));
    }
    t
}
