//! **Les vues enregistrées** — les
//! [*Saved Views*](https://axiomdocs.moulberry.com/editor/windows/views.html)
//! d'Axiom : des endroits NOMMÉS du monde, en onglets au-dessus de la vue,
//! entre lesquels on passe d'un clic ou de Ctrl+1 … 9.
//!
//! La règle d'Axiom, reprise telle quelle : une vue RETIENT où l'on était
//! quand on l'a quittée, et y ramène quand on y revient — des onglets de
//! caméra. Une vue ÉPINGLÉE ne retient rien : elle ramène toujours au même
//! endroit, et recliquer son onglet y ramène encore.
//!
//! **Une vue retient ce dont l'IMAGE dépend**, et rien d'autre : le vol, le
//! plan ou l'élévation s'il y en a une d'active, le plan de référence et la
//! coupe — plus l'ORBITE et son pivot, qui ne changent pas l'image mais ce
//! que la souris en fera : on y revient avec la caméra qu'on avait. Une vue
//! « Étage »
//! en plan coupe donc à l'étage, quel que soit le niveau qu'on a pris
//! entre-temps — c'est la règle de Revit, où chaque vue a SON plan de
//! travail. L'outil, la sélection, le bloc en main ne sont pas des
//! propriétés d'un point de vue.
//!
//! Les règles sont pures, sans fenêtre : l'état décide
//! (`Etat::aller_a_la_vue`…). Le fichier, un par monde ([`fichier_de`]), se
//! lit par [`lire`] et s'écrit par [`ecrire`] — la coque n'en sait pas plus.

use std::path::{Path, PathBuf};

use crate::etat::{PlanDeReference, VueElevation, VuePlan, DEMI_PLAN, PLAN_Y};
use tf_render::controles::{Orbite, Vue, DISTANCE_ORBITE, PENTE_MAX};
use tf_world::selection::Direction;

/// **Le fichier des vues d'un monde** : `<données>/titiforge/vues/`, sous la
/// clé du dossier de séance du même monde — à côté des séances, jamais
/// dedans (`crate::fichier_de_monde::chemin`). Une vue décrit un ENDROIT ;
/// elle vaut tant que le monde existe, travail en cours ou non.
pub fn fichier_de(seances: &Path, monde: &Path) -> Option<PathBuf> {
    crate::fichier_de_monde::chemin(seances, monde, "vues")
}

/// Un nom de vue tient dans un onglet.
pub const NOM_MAX: usize = 32;

/// Assez pour tout un projet ; au-delà, la rangée d'onglets ne tient plus
/// dans la vue — et Ctrl+1 … 9 n'en atteint de toute façon que neuf.
pub const VUES_MAX: usize = 20;

/// Le nom de la première vue, celle qui existe toujours : le *Main*
/// d'Axiom.
pub const PRINCIPALE: &str = "Principale";

/// L'en-tête du fichier, et sa VERSION : la 2 porte l'élévation, la 3
/// l'orbite. Une version plus ancienne se relit encore ; une plus récente,
/// jamais — ses lignes diraient des choses qu'on ne sait pas tenir.
const ENTETE: &str = "titiforge-vues";
const VERSION: u32 = 3;

/// **Ce qu'une vue retient** : tout ce dont l'image dépend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cadrage {
    /// Le vol : où est l'œil, où il regarde.
    pub vol: Vue,
    /// L'orbite si on l'avait choisie : `vol` en est alors la conséquence,
    /// exactement (`Orbite::vue`) — le fichier l'exige.
    pub orbite: Option<Orbite>,
    /// Le plan s'il est actif — il a son propre cadrage, et le vol reste
    /// là où on l'a laissé (voir [`VuePlan`]).
    pub plan: Option<VuePlan>,
    /// L'élévation si elle est active — jamais avec le plan.
    pub elevation: Option<VueElevation>,
    /// Le plan de référence : sa hauteur fait la COUPE, et c'est sur lui
    /// que les outils tracent.
    pub reference: PlanDeReference,
    /// La vue 3D coupée au niveau.
    pub coupe_3d: bool,
}

/// Une vue : un nom, un cadrage, et l'épingle.
#[derive(Debug, Clone, PartialEq)]
pub struct VueEnregistree {
    pub nom: String,
    /// Où la vue ramène : l'endroit où on l'a quittée, ou son épingle.
    pub cadrage: Cadrage,
    /// Épinglée, elle ramène toujours au même endroit et ne retient plus où
    /// on la quitte.
    pub epinglee: bool,
}

/// **Les vues d'un monde.** Jamais vides, l'active toujours dans la liste,
/// deux noms jamais égaux à la casse près — d'où des champs privés : ce
/// sont les méthodes qui tiennent ces règles, et le décodeur qui les
/// vérifie sur ce qui vient du disque.
#[derive(Debug, Clone, PartialEq)]
pub struct Vues {
    liste: Vec<VueEnregistree>,
    active: usize,
}

/// Un nom propre à une vue, ou ce qui ne va pas, dit pour un humain. Les
/// blancs du bord partent ; un nom vide, trop long ou qui porte un caractère
/// de contrôle (un saut de ligne casserait le fichier) se refuse.
pub fn verifier_nom(nom: &str) -> Result<String, String> {
    let nom = nom.trim();
    if nom.is_empty() {
        return Err("une vue a besoin d'un nom".into());
    }
    if nom.chars().any(char::is_control) {
        return Err("un nom de vue tient sur une ligne, sans tabulation".into());
    }
    if nom.chars().count() > NOM_MAX {
        return Err(format!("un nom de vue tient en {NOM_MAX} caractères"));
    }
    Ok(nom.to_string())
}

impl Vues {
    /// La vue principale seule, là où l'on est : l'état d'un monde qu'on
    /// ouvre pour la première fois.
    pub fn principale(courant: Cadrage) -> Vues {
        Vues {
            liste: vec![VueEnregistree {
                nom: PRINCIPALE.into(),
                cadrage: courant,
                epinglee: false,
            }],
            active: 0,
        }
    }

    pub fn liste(&self) -> &[VueEnregistree] {
        &self.liste
    }

    /// L'indice de la vue active.
    pub fn active(&self) -> usize {
        self.active
    }

    pub fn len(&self) -> usize {
        self.liste.len()
    }

    /// Jamais vrai — il reste toujours une vue. Pour clippy, qui l'exige
    /// d'un type qui a `len`.
    pub fn is_empty(&self) -> bool {
        self.liste.is_empty()
    }

    /// **La vue active retient où l'on est** — sauf épinglée : c'est tout ce
    /// qu'épingler veut dire.
    pub fn retenir(&mut self, courant: Cadrage) {
        let v = &mut self.liste[self.active];
        if !v.epinglee {
            v.cadrage = courant;
        }
    }

    /// **Passe à la vue `i`.** Celle qu'on quitte retient où l'on était.
    /// Rend le cadrage où aller — `None` s'il n'y a pas à bouger : la vue
    /// demandée est déjà là. Recliquer une vue ÉPINGLÉE ramène à son
    /// épingle : c'est le conseil d'Axiom, et ce qui rend l'épingle utile
    /// après s'être promené.
    pub fn aller(&mut self, i: usize, courant: Cadrage) -> Option<Cadrage> {
        let v = self.liste.get(i)?;
        if i == self.active {
            return v.epinglee.then_some(v.cadrage);
        }
        self.retenir(courant);
        self.active = i;
        Some(self.liste[i].cadrage)
    }

    /// **Une vue de plus, là où l'on est** — et elle devient l'active, sous
    /// le premier nom « Vue n » libre. Celle qu'on quitte retient où l'on
    /// était, comme pour un changement de vue.
    pub fn ajouter(&mut self, courant: Cadrage) -> Result<usize, String> {
        if self.liste.len() >= VUES_MAX {
            return Err(format!("{VUES_MAX} vues au plus — en retirer une d'abord"));
        }
        self.retenir(courant);
        let nom = (self.liste.len() + 1..)
            .map(|n| format!("Vue {n}"))
            .find(|n| self.porteur(n, None).is_none())
            .unwrap_or_default();
        self.liste.push(VueEnregistree {
            nom,
            cadrage: courant,
            epinglee: false,
        });
        self.active = self.liste.len() - 1;
        Ok(self.active)
    }

    /// La vue, autre que `sauf`, qui porte déjà ce nom — à la casse près :
    /// « tour » et « Tour » côte à côte ne se distingueraient pas d'un coup
    /// d'œil.
    fn porteur(&self, nom: &str, sauf: Option<usize>) -> Option<usize> {
        let cle = nom.to_lowercase();
        self.liste
            .iter()
            .enumerate()
            .position(|(j, v)| Some(j) != sauf && v.nom.to_lowercase() == cle)
    }

    /// **Épingle la vue `i`, ou la désépingle.** L'active s'épingle LÀ OÙ
    /// L'ON EST — c'est ce qu'on regarde qu'on veut garder ; une autre, là où
    /// elle ramène déjà. Rend le nouvel état.
    pub fn epingler(&mut self, i: usize, courant: Cadrage) -> Option<bool> {
        let active = self.active;
        let v = self.liste.get_mut(i)?;
        v.epinglee = !v.epinglee;
        if v.epinglee && i == active {
            v.cadrage = courant;
        }
        Some(v.epinglee)
    }

    /// **Renomme la vue `i`** — un nom vérifié ([`verifier_nom`]), qu'aucune
    /// autre vue ne porte. Garder son propre nom n'est pas une faute.
    pub fn renommer(&mut self, i: usize, nom: &str) -> Result<(), String> {
        if i >= self.liste.len() {
            return Err("cette vue n'existe plus".into());
        }
        let nom = verifier_nom(nom)?;
        if self.porteur(&nom, Some(i)).is_some() {
            return Err(format!("« {nom} » est déjà le nom d'une vue"));
        }
        self.liste[i].nom = nom;
        Ok(())
    }

    /// **Retire la vue `i`.** La dernière reste : on regarde toujours depuis
    /// QUELQUE PART. Retirer l'active passe à sa voisine — celle de gauche,
    /// celle de droite pour la première —, comme un onglet qu'on ferme : rend
    /// alors le cadrage où aller.
    pub fn retirer(&mut self, i: usize) -> Result<Option<Cadrage>, String> {
        if i >= self.liste.len() {
            return Err("cette vue n'existe plus".into());
        }
        if self.liste.len() == 1 {
            return Err("la dernière vue reste — on regarde toujours depuis quelque part".into());
        }
        self.liste.remove(i);
        if i == self.active {
            self.active = i.saturating_sub(1);
            return Ok(Some(self.liste[self.active].cadrage));
        }
        if i < self.active {
            self.active -= 1;
        }
        Ok(None)
    }

    /// **Déplace la vue `i` à la place `vers`**, comptée dans la liste
    /// D'ARRIVÉE — c'est ce qui évite le cran de trop des glisser-déposer,
    /// où l'indice vu à l'écran compte encore l'élément qu'on déplace.
    /// L'active reste la même VUE, à sa nouvelle place.
    pub fn deplacer(&mut self, i: usize, vers: usize) -> bool {
        let n = self.liste.len();
        if i >= n || vers >= n || i == vers {
            return false;
        }
        let v = self.liste.remove(i);
        self.liste.insert(vers, v);
        self.active = if self.active == i {
            vers
        } else if i < self.active && vers >= self.active {
            self.active - 1
        } else if i > self.active && vers <= self.active {
            self.active + 1
        } else {
            self.active
        };
        true
    }
}

// ── le fichier ──────────────────────────────────────────────────────────────

/// **Le texte du fichier des vues** : lisible, une vue par ligne, le nom en
/// dernier — il peut porter des espaces, il ne peut pas porter de saut de
/// ligne. Les flottants s'écrivent par `Display`, qui rend le plus court
/// texte qui se relit AU BIT PRÈS : une vue rouverte est la même vue.
///
/// La dernière ligne est `fin`. Sans elle, un fichier coupé au milieu d'un
/// nom se relirait — sous un nom raccourci, ou avec une vue de moins —
/// au lieu d'être mis de côté.
pub fn encoder(v: &Vues) -> String {
    use std::fmt::Write;
    let mut s = format!("{ENTETE} {VERSION}\nactive {}\n", v.active);
    for x in &v.liste {
        let c = &x.cadrage;
        let plan = match c.plan {
            None => "-".to_string(),
            Some(p) => format!("{},{},{},{}", p.centre[0], p.centre[1], p.demi, p.cap),
        };
        // Le regard en TOUTES LETTRES (« nord ») : la table des noms est
        // celle de `Direction`, la seule du dépôt.
        let elevation = match c.elevation {
            None => "-".to_string(),
            Some(e) => {
                let [cx, cy, cz] = e.centre;
                format!("{cx},{cy},{cz},{},{}", e.demi, e.regard().nom())
            }
        };
        let orbite = match c.orbite {
            None => "-".to_string(),
            Some(o) => {
                let [ox, oy, oz] = o.pivot;
                format!("{ox},{oy},{oz},{}", o.distance)
            }
        };
        let [px, py, pz] = c.vol.position;
        let _ = writeln!(
            s,
            "vue {} {px} {py} {pz} {} {} {plan} {} {} {} {elevation} {orbite} {}",
            u8::from(x.epinglee),
            c.vol.cap,
            c.vol.pente,
            u8::from(c.reference.actif),
            c.reference.y,
            u8::from(c.coupe_3d),
            x.nom,
        );
    }
    s.push_str("fin\n");
    s
}

/// **Relit le fichier des vues** — `None` au moindre doute : une en-tête ou
/// une version inconnue, pas de `fin` ou quelque chose après elle (des lignes
/// vides exceptées : un éditeur de texte en ajoute), un champ qui manque ou
/// ne se lit pas, un nombre qui n'est pas FINI (une caméra en `NaN` affiche
/// du noir, sans erreur), une hauteur ou un zoom hors de leurs bornes, une
/// élévation qui regarderait en haut ou en bas, un plan ET une élévation à
/// la fois, un nom refusé ou porté deux fois, l'active hors de la liste.
/// Une vue à moitié comprise ramènerait ailleurs que là où on l'a laissée ;
/// la coque repart alors de la vue principale, et met le fichier de côté au
/// lieu de l'écraser.
pub fn decoder(texte: &str) -> Option<Vues> {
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
    let active: usize = lignes.next()?.strip_prefix("active ")?.parse().ok()?;
    let mut liste: Vec<VueEnregistree> = Vec::new();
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
        let x = vue_de_ligne(l, version)?;
        let cle = x.nom.to_lowercase();
        if liste.iter().any(|v| v.nom.to_lowercase() == cle) {
            return None;
        }
        liste.push(x);
    }
    if !fin || liste.is_empty() || liste.len() > VUES_MAX || active >= liste.len() {
        return None;
    }
    Some(Vues { liste, active })
}

fn vue_de_ligne(l: &str, version: u32) -> Option<VueEnregistree> {
    // Le nom prend le reste de la ligne : un champ de plus par version.
    let champs = 10 + version as usize;
    let mut t = l.strip_prefix("vue ")?.splitn(champs, ' ');
    let mut champ = || t.next();
    let booleen = |s: Option<&str>| match s? {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    };
    let fini = |s: &str| s.parse::<f32>().ok().filter(|f| f.is_finite());
    let epinglee = booleen(champ())?;
    let x = fini(champ()?)?;
    let y = fini(champ()?)?;
    let z = fini(champ()?)?;
    let cap = fini(champ()?)?;
    // Une pente au-delà de la verticale ne sort d'aucune caméra : la
    // ramener dans ses bornes serait deviner ce que le fichier voulait dire.
    let pente = fini(champ()?)?;
    if pente.abs() > PENTE_MAX {
        return None;
    }
    let plan = match champ()? {
        "-" => None,
        p => {
            let f: Vec<f32> = p.split(',').map(fini).collect::<Option<_>>()?;
            let [cx, cz, demi, cap] = f[..] else {
                return None;
            };
            if !(DEMI_PLAN.0..=DEMI_PLAN.1).contains(&demi) {
                return None;
            }
            Some(VuePlan {
                centre: [cx, cz],
                demi,
                cap,
            })
        }
    };
    let actif = booleen(champ())?;
    let hauteur: i32 = champ()?.parse().ok()?;
    if !(PLAN_Y.0..=PLAN_Y.1).contains(&hauteur) {
        return None;
    }
    let coupe_3d = booleen(champ())?;
    let elevation = match version {
        1 => None,
        _ => match champ()? {
            "-" => None,
            e => {
                let f: Vec<&str> = e.split(',').collect();
                let [cx, cy, cz, demi, regard] = f[..] else {
                    return None;
                };
                let demi = fini(demi)?;
                if !(DEMI_PLAN.0..=DEMI_PLAN.1).contains(&demi) {
                    return None;
                }
                // `nouvelle` refuse le haut et le bas.
                Some(VueElevation::nouvelle(
                    [fini(cx)?, fini(cy)?, fini(cz)?],
                    demi,
                    Direction::depuis_nom(regard).filter(|d| d.nom() == regard)?,
                )?)
            }
        },
    };
    // Une vue est en plan OU en élévation : les deux à la fois ne sort
    // d'aucune bascule.
    if plan.is_some() && elevation.is_some() {
        return None;
    }
    let vol = Vue {
        position: [x, y, z],
        cap,
        pente,
    };
    let orbite = match version {
        1 | 2 => None,
        _ => match champ()? {
            "-" => None,
            o => {
                let f: Vec<f32> = o.split(',').map(fini).collect::<Option<_>>()?;
                let [ox, oy, oz, distance] = f[..] else {
                    return None;
                };
                if !(DISTANCE_ORBITE.0..=DISTANCE_ORBITE.1).contains(&distance) {
                    return None;
                }
                let o = Orbite {
                    pivot: [ox, oy, oz],
                    distance,
                };
                // Le vol est la CONSÉQUENCE de l'orbite, au bit près : un œil
                // qui n'est pas derrière son pivot ne sort d'aucun geste, et
                // le premier geste le ferait sauter ailleurs.
                if o.vue(cap, pente) != vol {
                    return None;
                }
                Some(o)
            }
        },
    };
    let nom = champ()?;
    if verifier_nom(nom).ok()? != nom {
        return None;
    }
    Some(VueEnregistree {
        nom: nom.to_string(),
        cadrage: Cadrage {
            vol,
            orbite,
            plan,
            elevation,
            reference: PlanDeReference { actif, y: hauteur },
            coupe_3d,
        },
        epinglee,
    })
}

// ── le disque ───────────────────────────────────────────────────────────────

/// Ce que la lecture du fichier des vues a trouvé — les règles de tout
/// fichier de monde (`crate::fichier_de_monde`).
pub type Lecture = crate::fichier_de_monde::Lecture<Vues>;

/// **Relit les vues d'un monde.** Absent n'est pas une faute ; illisible, le
/// fichier part à côté (`….txt.illisible`) et le monde s'ouvre sur sa vue
/// principale ; inaccessible, il reste où il est, intact.
pub fn lire(fichier: &Path) -> Lecture {
    crate::fichier_de_monde::lire(fichier, decoder)
}

/// **Écrit les vues d'un monde**, d'un coup : dans un fichier voisin, puis
/// renommé par-dessus (`crate::fichier_de_monde::ecrire`).
pub fn ecrire(fichier: &Path, texte: &str) -> std::io::Result<()> {
    crate::fichier_de_monde::ecrire(fichier, texte)
}
