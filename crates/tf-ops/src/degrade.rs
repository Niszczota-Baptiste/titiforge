//! Le DÉGRADÉ : des blocs DANS L'ORDRE, deux points, et un passage de l'un
//! à l'autre — le *Gradient Painter* d'Axiom.
//!
//! Un motif comme les autres — une DONNÉE que le cœur compile —, mais qui
//! dépend de la POSITION par sa géométrie, pas seulement par un tirage : il
//! descend donc toujours à l'étage bloc, et n'en paie que la portée.
//!
//! **Le modèle des BANDES.** Chaque bloc occupe une bande dont la largeur
//! est son poids ; le passage d'un bloc au suivant se fait entre les CENTRES
//! de deux bandes voisines. « Net » coupe au bord de la bande ; « linéaire »
//! tire le bloc suivant avec une chance qui monte d'un centre à l'autre ;
//! « doux » fait de même sur une courbe en S (3f² − 2f³) — vive au milieu,
//! adoucie aux bouts. Avant le premier centre et après le dernier, le bloc
//! est pur. À poids égaux, chaque bloc couvre donc la même part du dégradé,
//! en « net » comme en « linéaire » — ce que des arrêts posés aux deux bouts
//! ne donnent pas : les deux blocs extrêmes n'y auraient qu'une demi-part.
//!
//! **Tout est ENTIER.** La position d'une case le long du plan est une
//! fraction exacte (un produit scalaire sur un carré de longueur), comparée
//! à des seuils précalculés par produit croisé : aucune division dans la
//! boucle. Le long d'une sphère, on compare des CARRÉS, et seule la part
//! tramée passe par une racine entière. Pas un flottant : un build fait avec
//! une graine se rejoue à l'identique sur toute machine, et un croisement
//! avec une référence est exact au bloc près.
//!
//! **Le tramage se hache sur la POSITION** (invariant n° 5), avec un sel qui
//! lui est propre : un mélange puis un dégradé de la même graine ne doivent
//! pas tirer les mêmes cases.

use tf_anvil::StateId;

use crate::hash::hash3;

/// La forme d'un dégradé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormeDegrade {
    /// Il avance du départ vers l'arrivée par PLANS perpendiculaires à
    /// l'axe : deux cases à la même distance du départ, mesurée le long de
    /// l'axe, ont la même chance.
    Plan,
    /// Il rayonne depuis le départ ; l'arrivée donne le RAYON.
    Sphere,
}

impl FormeDegrade {
    pub const TOUTES: [FormeDegrade; 2] = [FormeDegrade::Plan, FormeDegrade::Sphere];

    /// Le mot qu'on tape et qu'on lit — celui du catalogue.
    pub const fn nom(self) -> &'static str {
        match self {
            FormeDegrade::Plan => "plan",
            FormeDegrade::Sphere => "sphère",
        }
    }

    pub fn depuis_nom(nom: &str) -> Option<FormeDegrade> {
        FormeDegrade::TOUTES.into_iter().find(|f| f.nom() == nom)
    }
}

/// Comment un bloc passe au suivant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Passage {
    /// Au bord de la bande, sans mélange : des rayures.
    Net,
    /// La chance du bloc suivant monte en ligne droite d'un centre à l'autre.
    Lineaire,
    /// La même chose sur une courbe en S : le *Bezier* d'Axiom, « plus vif
    /// au milieu, adouci aux bouts ».
    Doux,
}

impl Passage {
    pub const TOUS: [Passage; 3] = [Passage::Net, Passage::Lineaire, Passage::Doux];

    pub const fn nom(self) -> &'static str {
        match self {
            Passage::Net => "net",
            Passage::Lineaire => "linéaire",
            Passage::Doux => "doux",
        }
    }

    pub fn depuis_nom(nom: &str) -> Option<Passage> {
        Passage::TOUS.into_iter().find(|p| p.nom() == nom)
    }
}

/// **Les plafonds d'un dégradé.** Ils tiennent l'arithmétique entière dans
/// ses types — ce ne sont pas des limites de goût : un axe de 65 536 blocs
/// couvre plus que n'importe quel build, et 256 bandes plus que n'importe
/// quel nuancier.
pub const AXE_MAX: i64 = 65_536;
/// La somme des largeurs de bande.
pub const LARGEUR_MAX: u64 = 65_535;
pub const BANDES_MAX: usize = 256;

/// Le sel du tramage : « gradient » en ASCII. **FIGÉ**, comme `hash3` — le
/// changer changerait tous les dégradés déjà posés, sans que rien ne le dise.
const SEL: u64 = 0x6772_6164_6965_6e74;

/// **Un dégradé décrit.** Ses champs sont privés : il ne se fabrique que par
/// [`Degrade::nouveau`], qui refuse ce que l'arithmétique ne tiendrait pas —
/// un dégradé qui existe est un dégradé qui se compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Degrade {
    bandes: Vec<(u32, StateId)>,
    depuis: [i32; 3],
    vers: [i32; 3],
    forme: FormeDegrade,
    passage: Passage,
    borne: bool,
}

/// Ce qui empêche un dégradé d'exister : le CHAMP en cause, et pourquoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refus {
    /// `"blocs"` ou `"vers"` — le nom du paramètre du catalogue, pour que
    /// l'interface désigne le bon champ.
    pub champ: &'static str,
    pub raison: String,
}

impl Degrade {
    /// Un dégradé, ou ce qui l'en empêche.
    ///
    /// Les bandes de largeur NULLE sont retirées : c'est une ligne qu'on a
    /// mise à zéro dans un formulaire, pas une erreur — mais la garder
    /// fausserait la longueur, donc toutes les bandes.
    ///
    /// `borne` : rien n'est posé au-delà des deux bouts (le *clamp to edge*
    /// d'Axiom). Sans lui, ce qui est avant le départ prend le premier bloc,
    /// ce qui est après l'arrivée le dernier.
    pub fn nouveau(
        bandes: Vec<(u32, StateId)>,
        depuis: [i32; 3],
        vers: [i32; 3],
        forme: FormeDegrade,
        passage: Passage,
        borne: bool,
    ) -> Result<Degrade, Refus> {
        let bandes: Vec<(u32, StateId)> = bandes.into_iter().filter(|(w, _)| *w > 0).collect();
        if depuis == vers {
            return Err(Refus {
                champ: "vers",
                raison: "le départ et l'arrivée sont la même case : un dégradé a besoin \
                         d'une longueur"
                    .into(),
            });
        }
        for (a, nom) in ["x", "y", "z"].iter().enumerate() {
            let d = (vers[a] as i64 - depuis[a] as i64).abs();
            if d > AXE_MAX {
                return Err(Refus {
                    champ: "vers",
                    raison: format!(
                        "{d} blocs de long sur {nom} : un dégradé s'arrête à {AXE_MAX}"
                    ),
                });
            }
        }
        if bandes.len() > BANDES_MAX {
            return Err(Refus {
                champ: "blocs",
                raison: format!(
                    "{} blocs : un dégradé en prend {BANDES_MAX} au plus",
                    bandes.len()
                ),
            });
        }
        let largeur: u64 = bandes.iter().map(|(w, _)| *w as u64).sum();
        if largeur > LARGEUR_MAX {
            return Err(Refus {
                champ: "blocs",
                raison: format!(
                    "des largeurs qui font {largeur} en tout : le total s'arrête à {LARGEUR_MAX}"
                ),
            });
        }
        Ok(Degrade {
            bandes,
            depuis,
            vers,
            forme,
            passage,
            borne,
        })
    }

    pub fn bandes(&self) -> &[(u32, StateId)] {
        &self.bandes
    }
    pub fn depuis(&self) -> [i32; 3] {
        self.depuis
    }
    pub fn vers(&self) -> [i32; 3] {
        self.vers
    }
    pub fn forme(&self) -> FormeDegrade {
        self.forme
    }
    pub fn passage(&self) -> Passage {
        self.passage
    }
    pub fn borne(&self) -> bool {
        self.borne
    }

    /// **Le dégradé COMPILÉ** : ses seuils, calculés une fois, hors de la
    /// boucle de blocs.
    pub fn compiler(&self) -> TirageDegrade {
        let axe = [
            self.vers[0] as i64 - self.depuis[0] as i64,
            self.vers[1] as i64 - self.depuis[1] as i64,
            self.vers[2] as i64 - self.depuis[2] as i64,
        ];
        let d2 = axe[0] * axe[0] + axe[1] * axe[1] + axe[2] * axe[2];
        let sphere = self.forme == FormeDegrade::Sphere;
        // Les positions sont en unités DOUBLÉES : le centre d'une bande de
        // largeur impaire reste entier.
        let mut centres = Vec::with_capacity(self.bandes.len());
        let mut largeurs = Vec::with_capacity(self.bandes.len());
        let mut cumul = 0i64;
        for (w, _) in &self.bandes {
            let w = *w as i64;
            centres.push(2 * cumul + w);
            largeurs.push(w);
            cumul += w;
        }
        let echelle = |m: i64| -> i128 {
            if sphere {
                (m as i128) * (m as i128) * d2 as i128
            } else {
                m as i128 * d2 as i128
            }
        };
        let seuils = centres.iter().map(|&m| echelle(m)).collect();
        let bords = centres
            .iter()
            .zip(&largeurs)
            .map(|(&m, &w)| echelle(m + w))
            .collect();
        TirageDegrade {
            depuis: [
                self.depuis[0] as i64,
                self.depuis[1] as i64,
                self.depuis[2] as i64,
            ],
            axe,
            d2,
            sphere,
            borne: self.borne,
            passage: self.passage,
            deux_w: 2 * cumul,
            centres,
            largeurs,
            seuils,
            bords,
        }
    }
}

/// **Un dégradé compilé.** Ce que la boucle de l'étage bloc interroge, case
/// par case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TirageDegrade {
    depuis: [i64; 3],
    axe: [i64; 3],
    /// |axe|² : le dénominateur de la position le long du plan, et R² pour
    /// la sphère.
    d2: i64,
    sphere: bool,
    borne: bool,
    passage: Passage,
    /// La longueur du dégradé, en unités doublées.
    deux_w: i64,
    /// Le centre de chaque bande, en unités doublées, croissants.
    centres: Vec<i64>,
    /// La largeur de chaque bande, en unités simples : le bord entre la
    /// bande k et la suivante est à `centres[k] + largeurs[k]`.
    largeurs: Vec<i64>,
    /// Chaque centre à l'ÉCHELLE de la position d'une case : `M·d2` le long
    /// d'un plan, `M²·d2` le long d'une sphère. Comparés à elle, ils trouvent
    /// le segment sans une division.
    seuils: Vec<i128>,
    /// Le bord NET entre une bande et la suivante, à la même échelle.
    bords: Vec<i128>,
}

impl TirageDegrade {
    /// Le nombre de bandes — donc d'états que le motif peut poser.
    pub fn bandes(&self) -> usize {
        self.centres.len()
    }

    /// **La position de la case le long du dégradé**, à l'échelle des seuils
    /// — ou `None` si elle est au-delà d'un bout et que le dégradé est borné.
    ///
    /// Le long d'un plan : `2W · num`, où `num` est la projection de la case
    /// sur l'axe multipliée par |axe|² ; la position vraie, en unités
    /// doublées, est `2W · num / d2`. Le long d'une sphère : `(2W)² · r²`,
    /// dont la racine sur `d2` est la position vraie.
    ///
    /// Rien n'est ramené aux bouts : au-delà, la position passe le premier
    /// ou le dernier seuil, et `indice` rend le bloc du bout sans autre
    /// calcul. **Les types tiennent pour toute case d'un `i32`**, pas
    /// seulement pour un monde de ±30 millions : un écart atteint 2³², et
    /// son carré ne tient plus dans un `i64` — r² se calcule en `i128`.
    #[inline]
    fn position(&self, x: i32, y: i32, z: i32) -> Option<i128> {
        let e = [
            x as i64 - self.depuis[0],
            y as i64 - self.depuis[1],
            z as i64 - self.depuis[2],
        ];
        if self.sphere {
            let [a, b, c] = e.map(|v| v as i128);
            let r2 = a * a + b * b + c * c;
            if self.borne && r2 > self.d2 as i128 {
                return None;
            }
            let w = self.deux_w as i128;
            Some(w * w * r2)
        } else {
            // |e| < 2³² et |axe| ≤ 2¹⁶ : la projection tient dans un i64.
            let num = e[0] * self.axe[0] + e[1] * self.axe[1] + e[2] * self.axe[2];
            if self.borne && !(0..=self.d2).contains(&num) {
                return None;
            }
            Some(self.deux_w as i128 * num as i128)
        }
    }

    /// **Lequel des blocs tombe en (x, y, z)** — par son rang dans la liste.
    ///
    /// `None` veut dire « ne touche pas à cette case » : un dégradé borné,
    /// au-delà de ses bouts, ou un dégradé sans bande.
    ///
    /// **Cette règle est FIGÉE**, comme celle du mélange : un dégradé posé
    /// avec une graine doit se rejouer à l'identique.
    #[inline]
    pub fn indice(&self, x: i32, y: i32, z: i32, seed: u64) -> Option<usize> {
        let n = self.centres.len();
        if n == 0 {
            return None;
        }
        let pos = self.position(x, y, z)?;
        // Une seule bande : son seuil est le premier ET le dernier, et l'un
        // des deux retours la rend.
        if pos < self.seuils[0] {
            return Some(0);
        }
        if pos >= self.seuils[n - 1] {
            return Some(n - 1);
        }
        // Le segment : le dernier centre que la case a passé. `pos` est sous
        // le dernier seuil, donc la boucle s'arrête avant lui. Les dégradés
        // ont deux à vingt blocs : une recherche linéaire y bat une binaire.
        let mut i = 0;
        while pos >= self.seuils[i + 1] {
            i += 1;
        }
        let suivant = match self.passage {
            Passage::Net => pos >= self.bords[i],
            Passage::Lineaire | Passage::Doux => {
                let g = hash3(x, y, z, seed ^ SEL) >> 32;
                if self.passage == Passage::Lineaire && !self.sphere {
                    // `g < ⌊f·2³²⌋`, écrit sans diviser : f = rem / den.
                    let rem = (pos - self.seuils[i]) as u128;
                    let den = (self.seuils[i + 1] - self.seuils[i]) as u128;
                    (g as u128 + 1) * den <= rem << 32
                } else {
                    let f = self.fraction(i, pos);
                    let seuil = if self.passage == Passage::Doux {
                        douce(f)
                    } else {
                        f
                    };
                    g < seuil
                }
            }
        };
        Some(if suivant { i + 1 } else { i })
    }

    /// **Où la case en est entre le centre `i` et le suivant** : `⌊f·2³²⌋`,
    /// f de 0 (au centre `i`) à 1 (au suivant).
    ///
    /// Le long d'un plan, f est une fraction EXACTE. Le long d'une sphère, la
    /// position vraie est une racine : on la prend en virgule fixe — 2²⁰ par
    /// unité doublée, par une racine entière ARRONDIE AU PLANCHER —, ce qui
    /// fixe la règle sans un flottant, à un vingt-millionième d'unité près.
    fn fraction(&self, i: usize, pos: i128) -> u64 {
        let (rem, den) = if self.sphere {
            // U·2²⁰ = √(pos · 2⁴⁰ / d2). La case est sous le seuil suivant,
            // donc pos < 2⁶⁸ (largeur et axe plafonnés) et pos · 2⁴⁰ tient
            // dans un u128.
            let u = (((pos as u128) << 40) / self.d2 as u128).isqrt();
            let debut = (self.centres[i] as u128) << 20;
            let fin = (self.centres[i + 1] as u128) << 20;
            // debut ≤ u < fin : pos est entre M_i²·d2 (compris) et
            // M_{i+1}²·d2 (exclu), et les deux planchers — la division,
            // puis la racine — ne font franchir aucun des deux bords.
            (u - debut, fin - debut)
        } else {
            (
                (pos - self.seuils[i]) as u128,
                (self.seuils[i + 1] - self.seuils[i]) as u128,
            )
        };
        // rem < den : le quotient est sous 2³².
        ((rem << 32) / den) as u64
    }

    /// Le rang de la bande dont la case est au CENTRE ou au-delà, sans
    /// tramage : la bande « nette » qu'elle verrait. Sert aux aperçus — et
    /// aux tests, qui y lisent l'ordre.
    pub fn bande_nette(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let n = self.centres.len();
        let pos = self.position(x, y, z)?;
        if n == 0 {
            return None;
        }
        Some(
            self.bords[..n - 1]
                .iter()
                .take_while(|&&b| pos >= b)
                .count(),
        )
    }

    /// La part du dégradé où commence chaque bande, de 0 à 1 — pour dessiner
    /// les graduations d'un aperçu. Le premier vaut 0, et il y en a autant
    /// que de bandes.
    pub fn debuts_de_bande(&self) -> Vec<f32> {
        let total = self.deux_w.max(1) as f32;
        self.centres
            .iter()
            .zip(&self.largeurs)
            .map(|(&m, &w)| (m - w) as f32 / total)
            .collect()
    }
}

/// La courbe en S, en virgule fixe 32 bits : `3f² − 2f³`. Entière, donc
/// rejouable ; f = 1/2 rend exactement 1/2.
#[inline]
pub fn douce(f: u64) -> u64 {
    let f = f as u128;
    let f2 = f * f;
    ((3 * (f2 << 32) - 2 * f2 * f) >> 64) as u64
}
