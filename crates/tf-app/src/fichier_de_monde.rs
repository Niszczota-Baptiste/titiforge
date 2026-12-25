//! **Un fichier par MONDE, à côté des séances** — ce que les vues
//! enregistrées et les notes ont en commun : un texte court qu'on relit au
//! bit près, qu'on met de côté au moindre doute et qu'on n'écrase jamais
//! s'il n'a pas pu se LIRE.
//!
//! Une seule écriture de ces règles : deux copies finiraient par diverger,
//! et c'est toujours celle qu'on teste le moins qui perd le travail de
//! quelqu'un.

use std::path::{Path, PathBuf};

/// **Le fichier `dossier` d'un monde** : `<données>/titiforge/<dossier>/`,
/// sous la clé du dossier de séance du même monde — son nom lisible et
/// l'empreinte de son chemin canonique (`tf_world::session::dossier_de`).
///
/// À CÔTÉ des séances, jamais DEDANS : une séance qui n'a plus rien à
/// reprendre efface son dossier en se fermant (`Seance::fermer`), donc le
/// fichier partirait à chaque « Écrire dans la save ». Ce qu'il garde vaut
/// tant que le monde existe, travail en cours ou non.
pub fn chemin(seances: &Path, monde: &Path, dossier: &str) -> Option<PathBuf> {
    let racine = seances.parent()?.join(dossier);
    // La clé n'a ni point ni séparateur : l'extension s'AJOUTE.
    Some(tf_world::session::dossier_de(&racine, monde).with_extension("txt"))
}

/// Ce que la lecture d'un fichier de monde a trouvé.
#[derive(Debug)]
pub enum Lecture<T> {
    /// Pas de fichier : un monde qu'on ouvre pour la première fois.
    Absent,
    Lues(T),
    /// Un fichier qui ne se relit pas — mis de côté sous ce nom plutôt
    /// qu'écrasé à la prochaine écriture : c'est peut-être le travail de
    /// quelqu'un, tapé à la main ou écrit par une version plus récente.
    Illisible(PathBuf),
    /// Un fichier qu'on n'a pas pu OUVRIR — verrouillé par un autre
    /// programme, interdit, un dossier à sa place —, ou pas pu mettre de
    /// côté. Rien ne dit qu'il est abîmé : on n'y touche pas, et on
    /// n'écrira pas par-dessus ([`Lecture::laisse_ecrire`]).
    Inaccessible(String),
}

impl<T> Lecture<T> {
    /// **Peut-on écrire le fichier ensuite ?** Pas s'il n'a pas pu se lire :
    /// écrire par-dessus un fichier qu'on n'a pas lu, c'est perdre ce qu'il
    /// portait — et sous Windows, l'antivirus qui l'ouvre au mauvais moment
    /// suffit.
    pub fn laisse_ecrire(&self) -> bool {
        !matches!(self, Lecture::Inaccessible(_))
    }
}

/// **Relit un fichier de monde** avec son décodeur. Absent n'est pas une
/// faute ; illisible, le fichier part à côté (`….txt.illisible`) ;
/// inaccessible, il reste où il est, intact.
pub fn lire<T>(fichier: &Path, decoder: impl FnOnce(&str) -> Option<T>) -> Lecture<T> {
    let octets = match std::fs::read(fichier) {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Lecture::Absent,
        Err(e) => return Lecture::Inaccessible(e.to_string()),
    };
    // Des octets qui ne sont pas du texte sont un CONTENU fautif, pas un
    // accès refusé : ils partent à côté comme le reste.
    if let Some(v) = std::str::from_utf8(&octets).ok().and_then(decoder) {
        return Lecture::Lues(v);
    }
    let mut de_cote = fichier.as_os_str().to_owned();
    de_cote.push(".illisible");
    let de_cote = PathBuf::from(de_cote);
    match std::fs::rename(fichier, &de_cote) {
        Ok(()) => Lecture::Illisible(de_cote),
        Err(e) => Lecture::Inaccessible(e.to_string()),
    }
}

/// **Écrit un fichier de monde**, d'un coup : dans un fichier voisin, puis
/// renommé par-dessus. Une coupure en pleine écriture laisse l'ANCIEN
/// fichier, jamais une moitié du nouveau — que [`lire`] mettrait de côté,
/// et tout ce qu'il portait serait perdu.
pub fn ecrire(fichier: &Path, texte: &str) -> std::io::Result<()> {
    if let Some(d) = fichier.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut tmp = fichier.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, texte)?;
    std::fs::rename(&tmp, fichier)
}
