//! **Les notes** — un texte et sa flèche posés dans le monde : les
//! étiquettes de Revit, le texte à repère de SketchUp. Une note désigne la
//! FACE d'une case — la pointe de sa flèche est au milieu de cette face — et
//! tient son texte à un DÉCALAGE fixe à l'écran : elle reste lisible d'où
//! qu'on la regarde, et suit sa case quand la vue bouge (le repère « selon
//! la vue » de SketchUp).
//!
//! **Une note n'est pas dans la save.** C'est un mot pour soi — « porte du
//! donjon ici », « à finir » —, pas un bloc : Minecraft n'en saurait rien
//! faire. Comme les vues enregistrées, elle vit dans un fichier par monde à
//! côté des séances ([`fichier_de`]), relu au bit près, mis de côté au
//! moindre doute, jamais écrasé s'il n'a pas pu se lire.
//!
//! Les règles sont pures, sans fenêtre : l'état décide (`Etat::poser_note`…),
//! l'interface dessine.

use std::path::{Path, PathBuf};

use tf_world::coords::BlockPos;
use tf_world::selection::Direction;

/// **Le fichier des notes d'un monde** : `<données>/titiforge/notes/`, sous
/// la même clé que ses séances et ses vues.
pub fn fichier_de(seances: &Path, monde: &Path) -> Option<PathBuf> {
    crate::fichier_de_monde::chemin(seances, monde, "notes")
}

/// Un texte de note tient sur une étiquette : au-delà, elle couvrirait ce
/// qu'elle désigne.
pub const TEXTE_MAX: usize = 80;

/// Assez pour annoter tout un chantier ; au-delà, la vue ne serait plus
/// qu'étiquettes.
pub const NOTES_MAX: usize = 200;

/// L'étiquette reste à portée de sa pointe, en points d'écran : au-delà,
/// elle quitterait l'écran d'un portable, et sa flèche ne désignerait plus
/// rien de lisible.
pub const DECALAGE_MAX: i32 = 400;

/// Où se pose l'étiquette d'une note neuve : en haut à droite de la pointe,
/// assez loin pour que la flèche se voie.
pub const DECALAGE_PAR_DEFAUT: [i32; 2] = [28, -36];

/// L'en-tête du fichier, et sa VERSION. Une version plus ancienne se relit
/// encore ; une plus récente, jamais — ses lignes diraient des choses qu'on
/// ne sait pas tenir.
const ENTETE: &str = "titiforge-notes";
const VERSION: u32 = 1;

/// **Une note** : la face qu'elle désigne, où se tient son étiquette, et son
/// texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// La case qui porte la face désignée.
    pub case: BlockPos,
    /// La face : la pointe de la flèche est en son milieu, du côté qu'on
    /// voyait en posant la note.
    pub face: Direction,
    /// L'étiquette, en points d'écran depuis la pointe : x vers la droite,
    /// y vers le BAS — le sens de l'écran, pas celui du monde.
    pub decalage: [i32; 2],
    pub texte: String,
}

impl Note {
    /// **La pointe de la flèche**, en coordonnées du monde : le milieu de la
    /// face désignée, sur la face — ni dedans, où la case la cacherait, ni
    /// devant, où elle flotterait.
    pub fn pointe(&self) -> [f32; 3] {
        let d = self.face.pas();
        let c = [self.case.x, self.case.y, self.case.z];
        std::array::from_fn(|k| c[k] as f32 + 0.5 + 0.5 * d[k] as f32)
    }
}

/// Un texte propre à une note, ou ce qui ne va pas, dit pour un humain. Les
/// blancs du bord partent ; un texte vide, trop long ou qui porte un
/// caractère de contrôle (un saut de ligne casserait le fichier) se refuse.
pub fn verifier_texte(texte: &str) -> Result<String, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("une note a besoin d'un texte".into());
    }
    if t.chars().any(char::is_control) {
        return Err("une note tient sur une ligne, sans tabulation".into());
    }
    if t.chars().count() > TEXTE_MAX {
        return Err(format!("une note tient en {TEXTE_MAX} caractères"));
    }
    Ok(t.to_string())
}

/// **Un décalage d'étiquette tenable** : arrondi au point, borné à
/// [`DECALAGE_MAX`] sur chaque axe. Un `NaN` — une souris qu'egui n'a pas
/// su placer — vaut zéro : `as` le dit déjà, sans une ligne de plus.
pub fn borner_decalage(d: [f32; 2]) -> [i32; 2] {
    d.map(|v| (v.round() as i32).clamp(-DECALAGE_MAX, DECALAGE_MAX))
}

/// La face que désigne un rayon : celle qui sépare la case touchée de la
/// case d'avant, celle où l'on poserait. `None` si les deux ne sont pas
/// voisines par une face — rien qu'un rayon ne rende, mais une note posée
/// sur une face inventée désignerait le mauvais côté du mur.
pub fn face_entre(case: BlockPos, avant: BlockPos) -> Option<Direction> {
    let d = [avant.x - case.x, avant.y - case.y, avant.z - case.z];
    tf_world::selection::DIRECTIONS
        .into_iter()
        .find(|f| f.pas() == d)
}

/// **Les notes d'un monde**, dans l'ordre où on les a posées. Jamais plus de
/// [`NOTES_MAX`], chaque texte vérifié, chaque décalage borné — d'où un
/// champ privé : ce sont les méthodes qui tiennent ces règles, et le
/// décodeur qui les vérifie sur ce qui vient du disque.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Notes {
    liste: Vec<Note>,
}

impl Notes {
    pub fn liste(&self) -> &[Note] {
        &self.liste
    }

    pub fn len(&self) -> usize {
        self.liste.len()
    }

    pub fn is_empty(&self) -> bool {
        self.liste.is_empty()
    }

    /// **Pose une note** et rend son rang — ou ce qui ne va pas. Le texte se
    /// vérifie, le décalage se borne.
    pub fn ajouter(
        &mut self,
        case: BlockPos,
        face: Direction,
        decalage: [i32; 2],
        texte: &str,
    ) -> Result<usize, String> {
        let texte = verifier_texte(texte)?;
        if self.liste.len() >= NOTES_MAX {
            return Err(format!(
                "{NOTES_MAX} notes au plus par monde : retirez-en une d'abord"
            ));
        }
        self.liste.push(Note {
            case,
            face,
            decalage: decalage.map(|v| v.clamp(-DECALAGE_MAX, DECALAGE_MAX)),
            texte,
        });
        Ok(self.liste.len() - 1)
    }

    /// Retire la note `i`, et la rend.
    pub fn retirer(&mut self, i: usize) -> Option<Note> {
        (i < self.liste.len()).then(|| self.liste.remove(i))
    }

    /// **Retire toutes les notes de la case** `case`, quelle que soit leur
    /// face, et dit combien.
    pub fn retirer_de(&mut self, case: BlockPos) -> usize {
        let avant = self.liste.len();
        self.liste.retain(|n| n.case != case);
        avant - self.liste.len()
    }

    /// Change le texte de la note `i` — vérifié comme à la pose.
    pub fn modifier(&mut self, i: usize, texte: &str) -> Result<(), String> {
        let texte = verifier_texte(texte)?;
        let n = self.liste.get_mut(i).ok_or("cette note n'existe plus")?;
        n.texte = texte;
        Ok(())
    }

    /// Déplace l'étiquette de la note `i` — bornée. Vrai si elle a bougé.
    pub fn deplacer(&mut self, i: usize, decalage: [i32; 2]) -> bool {
        let Some(n) = self.liste.get_mut(i) else {
            return false;
        };
        let d = decalage.map(|v| v.clamp(-DECALAGE_MAX, DECALAGE_MAX));
        let bouge = n.decalage != d;
        n.decalage = d;
        bouge
    }
}

/// **Des notes tapées d'un coup** — `x,y,z face texte`, séparées de « ; » :
/// ce que la capture prend en ligne de commande (`--notes`). La face se tape
/// par son nom (`Direction::nom` : ouest, est, bas, haut, nord, sud), sans
/// souci de casse ; le texte prend le reste, et se vérifie comme à la pose.
pub fn depuis_texte(texte: &str) -> Result<Notes, String> {
    let mut n = Notes::default();
    for morceau in texte.split(';').map(str::trim).filter(|m| !m.is_empty()) {
        let (lieu, reste) = morceau
            .split_once(char::is_whitespace)
            .unwrap_or((morceau, ""));
        let c: Vec<i32> = lieu
            .split(',')
            .map(|v| v.trim().parse::<i32>())
            .collect::<Result<_, _>>()
            .map_err(|_| format!("« {lieu} » : il faut trois entiers, x,y,z"))?;
        let [x, y, z] = c[..] else {
            return Err(format!("« {lieu} » : il faut trois entiers, x,y,z"));
        };
        let reste = reste.trim_start();
        let (face, texte) = reste.split_once(char::is_whitespace).unwrap_or((reste, ""));
        let face = Direction::depuis_nom(face).ok_or_else(|| {
            format!("« {face} » n'est pas une face : ouest, est, bas, haut, nord ou sud")
        })?;
        n.ajouter(BlockPos::new(x, y, z), face, DECALAGE_PAR_DEFAUT, texte)
            .map_err(|e| format!("« {morceau} » : {e}"))?;
    }
    Ok(n)
}

// ── le fichier ──────────────────────────────────────────────────────────────

/// **Le texte du fichier** : une en-tête, une ligne par note, puis `fin`. Le
/// texte prend le reste de la ligne, donc il vient en DERNIER ; la face
/// s'écrit en toutes lettres (« haut ») — la table des noms est celle de
/// `Direction`, la seule du dépôt.
pub fn encoder(n: &Notes) -> String {
    use std::fmt::Write;
    let mut s = format!("{ENTETE} {VERSION}\n");
    for x in &n.liste {
        let _ = writeln!(
            s,
            "note {} {} {} {} {} {} {}",
            x.case.x,
            x.case.y,
            x.case.z,
            x.face.nom(),
            x.decalage[0],
            x.decalage[1],
            x.texte
        );
    }
    s.push_str("fin\n");
    s
}

/// **Relit le fichier des notes** — `None` au moindre doute : une en-tête ou
/// une version inconnue, pas de `fin` ou quelque chose après elle (des
/// lignes vides exceptées : un éditeur de texte en ajoute), un champ qui
/// manque ou ne se lit pas, une face qui n'est pas l'un des six noms exacts,
/// un décalage hors de ses bornes, un texte refusé ou qui ne ressortirait
/// pas tel quel, plus de [`NOTES_MAX`] notes. Une note à moitié comprise
/// désignerait autre chose que ce qu'on a annoté ; la coque met alors le
/// fichier de côté au lieu de l'écraser.
pub fn decoder(texte: &str) -> Option<Notes> {
    let mut lignes = texte.lines();
    let version: u32 = lignes
        .next()?
        .strip_prefix(ENTETE)?
        .strip_prefix(' ')?
        .parse()
        .ok()?;
    if !(1..=VERSION).contains(&version) {
        return None;
    }
    let mut liste = Vec::new();
    let mut fin = false;
    for l in lignes {
        if fin {
            if l.trim().is_empty() {
                continue;
            }
            return None;
        }
        if l == "fin" {
            fin = true;
            continue;
        }
        liste.push(note_de_ligne(l)?);
    }
    if !fin || liste.len() > NOTES_MAX {
        return None;
    }
    Some(Notes { liste })
}

fn note_de_ligne(l: &str) -> Option<Note> {
    // Le texte prend le reste de la ligne, espaces comprises.
    let mut t = l.strip_prefix("note ")?.splitn(7, ' ');
    let mut entier = || t.next()?.parse::<i32>().ok();
    let (x, y, z) = (entier()?, entier()?, entier()?);
    let face = t.next()?;
    let face = Direction::depuis_nom(face).filter(|d| d.nom() == face)?;
    let mut entier = || t.next()?.parse::<i32>().ok();
    let decalage = [entier()?, entier()?];
    if decalage.iter().any(|v| v.abs() > DECALAGE_MAX) {
        return None;
    }
    let texte = t.next()?;
    if verifier_texte(texte).ok()? != texte {
        return None;
    }
    Some(Note {
        case: BlockPos::new(x, y, z),
        face,
        decalage,
        texte: texte.to_string(),
    })
}

/// Ce que la lecture du fichier des notes a trouvé.
pub type Lecture = crate::fichier_de_monde::Lecture<Notes>;

/// **Relit les notes d'un monde.** Absent n'est pas une faute ; illisible,
/// le fichier part à côté (`….txt.illisible`) et le monde s'ouvre sans
/// notes ; inaccessible, il reste où il est, intact.
pub fn lire(fichier: &Path) -> Lecture {
    crate::fichier_de_monde::lire(fichier, decoder)
}

/// **Écrit les notes d'un monde**, d'un coup — voir
/// [`crate::fichier_de_monde::ecrire`].
pub fn ecrire(fichier: &Path, texte: &str) -> std::io::Result<()> {
    crate::fichier_de_monde::ecrire(fichier, texte)
}
