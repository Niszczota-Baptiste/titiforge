//! Le DÉGRADÉ : des blocs DANS L'ORDRE, deux points, et un passage de l'un
//! à l'autre — le *Gradient Painter* d'Axiom.
//!
//! Un motif comme les autres — une DONNÉE que le cœur compile —, mais qui
//! dépend de la POSITION par sa géométrie, pas seulement par un tirage : il
//! descend donc toujours à l'étage bloc, et n'en paie que la portée.
//!
//! **Le modèle des BANDES.** Chaque bloc occupe une bande dont la largeur
//! est son poids. « Net » coupe au BORD entre deux bandes ; « linéaire »
//! tire le bloc suivant avec une chance qui monte en ligne droite à travers
//! un PASSAGE centré sur ce bord ; « doux » fait de même sur une courbe en S
//! (3f² − 2f³) — vive au milieu, adoucie aux bouts. Le passage s'étend de
//! part et d'autre du bord de la moitié de la PLUS ÉTROITE des deux bandes :
//! à largeurs égales, il va d'un centre à l'autre ; à largeurs inégales, le
//! bloc étroit ne déborde pas plus chez son voisin que le voisin chez lui.
//! Un passage symétrique rend à chaque bloc ce qu'il lui prend, donc chaque
//! bloc couvre sa PART — sa largeur sur la somme —, en net comme tramé. Un
//! passage d'un centre à l'autre ne la tiendrait qu'à largeurs égales :
//! « 1 de mousse pour 9 de pierre » donnerait 30 % de mousse. Et des arrêts
//! posés aux deux bouts n'en donneraient qu'une demi-part aux blocs
//! extrêmes : avant le premier passage et après le dernier, le bloc est pur.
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
    /// La chance du bloc suivant monte en ligne droite à travers le passage.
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
/// **La longueur d'une RAMPE** ([`Degrade::rampe`]) : un dégradé dont un
/// autre motif calcule la position, de 0 à `RAMPE`. Le plafond de l'axe —
/// seize bits de finesse, plus qu'aucun nuancier n'en demandera.
pub const RAMPE: i32 = AXE_MAX as i32;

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

    /// **Une RAMPE** : les mêmes bandes et le même passage, le long d'un axe
    /// de `0` à [`RAMPE`] — pour un motif qui CALCULE la position de chaque
    /// case au lieu de la mesurer (le bruit, qui la tire d'un champ). Elle
    /// refuse ce que [`Degrade::nouveau`] refuse des bandes, et rien d'autre.
    pub fn rampe(bandes: Vec<(u32, StateId)>, passage: Passage) -> Result<Degrade, Refus> {
        Degrade::nouveau(
            bandes,
            [0, 0, 0],
            [RAMPE, 0, 0],
            FormeDegrade::Plan,
            passage,
            false,
        )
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
        // largeur impaire, et le bout d'un passage, restent entiers.
        let mut departs = Vec::with_capacity(self.bandes.len());
        let mut cumul = 0i64;
        for (w, _) in &self.bandes {
            departs.push(2 * cumul);
            cumul += *w as i64;
        }
        // Un passage par bord : de part et d'autre, la moitié de la plus
        // étroite des deux bandes — soit sa largeur entière, doublée.
        let passages: Vec<(i64, i64)> = self
            .bandes
            .windows(2)
            .zip(departs.iter().skip(1))
            .map(|(w, &bord)| {
                let m = w[0].0.min(w[1].0) as i64;
                (bord - m, bord + m)
            })
            .collect();
        let echelle = |m: i64| -> i128 {
            if sphere {
                (m as i128) * (m as i128) * d2 as i128
            } else {
                m as i128 * d2 as i128
            }
        };
        let debuts = passages.iter().map(|&(a, _)| echelle(a)).collect();
        let fins = passages.iter().map(|&(_, b)| echelle(b)).collect();
        let bords = departs.iter().skip(1).map(|&b| echelle(b)).collect();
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
            departs,
            passages,
            debuts,
            fins,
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
    /// Le début de chaque bande, en unités doublées, croissants ; le premier
    /// vaut 0.
    departs: Vec<i64>,
    /// Le passage de la bande k à la suivante, en unités doublées : `[bord −
    /// m, bord + m[`, m la plus étroite des deux largeurs. Rangés et
    /// disjoints — chacun tient entre les centres de ses deux bandes.
    passages: Vec<(i64, i64)>,
    /// Le début et la fin de chaque passage à l'ÉCHELLE de la position d'une
    /// case : `M·d2` le long d'un plan, `M²·d2` le long d'une sphère.
    /// Comparés à elle, ils trouvent le passage sans une division.
    debuts: Vec<i128>,
    fins: Vec<i128>,
    /// Le bord NET entre une bande et la suivante, à la même échelle — le
    /// milieu de son passage.
    bords: Vec<i128>,
}

impl TirageDegrade {
    /// Le nombre de bandes — donc d'états que le motif peut poser.
    pub fn bandes(&self) -> usize {
        self.departs.len()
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
        if self.departs.is_empty() {
            return None;
        }
        let pos = self.position(x, y, z)?;
        Some(self.choisir(pos, [x, y, z], seed ^ SEL))
    }

    /// **Le long d'une RAMPE** ([`Degrade::rampe`]) : la bande de la position
    /// `u`, de 0 à [`RAMPE`], que l'appelant a CALCULÉE. Le tramage se hache
    /// sur la `case` et sur la `graine` déjà salée par l'appelant — jamais
    /// sur `u` : toutes les cases d'un même niveau de bruit trameraient
    /// pareil, et le passage dessinerait des courbes de niveau.
    #[inline]
    pub(crate) fn indice_le_long(&self, u: i32, case: [i32; 3], graine: u64) -> Option<usize> {
        if self.departs.is_empty() {
            return None;
        }
        let pos = self.position(u, 0, 0)?;
        Some(self.choisir(pos, case, graine))
    }

    /// **La bande que prend TOUTE une boîte de cases, si elle n'en prend
    /// qu'une** — aucune case dans un passage, aucune laissée telle quelle
    /// par un bout borné. Bornes comprises, en coordonnées de blocs.
    ///
    /// C'est ce qui sort le dégradé de l'étage bloc : une bande large couvre
    /// des sections entières, qui n'avaient rien à tirer — mesuré, deux tiers
    /// des sections de trois bandes sur la hauteur d'une région. Même règle
    /// que `choisir`, sur les bornes de la position dans la boîte : elle est
    /// LINÉAIRE le long d'un plan, et le carré d'une distance le long d'une
    /// sphère — dans les deux cas, ses bornes se lisent axe par axe. Si tout
    /// l'intervalle tombe avant le passage de la bande où tombe son bas, ou
    /// dans la dernière bande, chaque case y tombe. Le début d'un passage
    /// compte encore pour sa bande : la fraction y vaut zéro, et les trois
    /// passages y rendent la bande de départ.
    pub fn bande_de_la_boite(&self, min: [i32; 3], max: [i32; 3]) -> Option<usize> {
        let n = self.departs.len();
        if n == 0 {
            return None;
        }
        let (bas, haut) = self.etendue(min, max)?;
        let mut i = 0;
        while i + 1 < n && bas >= self.fins[i] {
            i += 1;
        }
        (i + 1 == n || haut <= self.debuts[i]).then_some(i)
    }

    /// Les bornes de `position` sur une boîte — `None` si un bout borné
    /// peut en laisser une case.
    fn etendue(&self, min: [i32; 3], max: [i32; 3]) -> Option<(i128, i128)> {
        // Sur chaque axe, l'écart à l'origine du dégradé, du bas au haut.
        let ecarts = |a: usize| {
            (
                min[a] as i128 - self.depuis[a] as i128,
                max[a] as i128 - self.depuis[a] as i128,
            )
        };
        let (mut bas, mut haut) = (0i128, 0i128);
        if self.sphere {
            for a in 0..3 {
                let (lo, hi) = ecarts(a);
                // L'écart le plus PETIT en valeur absolue : nul si l'axe
                // passe par l'origine, son bout le plus proche sinon.
                let m = lo.max(-hi).max(0);
                bas += m * m;
                haut += (lo * lo).max(hi * hi);
            }
            if self.borne && haut > self.d2 as i128 {
                return None;
            }
            let w2 = self.deux_w as i128 * self.deux_w as i128;
            Some((w2 * bas, w2 * haut))
        } else {
            for a in 0..3 {
                let (lo, hi) = ecarts(a);
                let k = self.axe[a] as i128;
                bas += (k * lo).min(k * hi);
                haut += (k * lo).max(k * hi);
            }
            if self.borne && (bas < 0 || haut > self.d2 as i128) {
                return None;
            }
            let w = self.deux_w as i128;
            Some((w * bas, w * haut))
        }
    }

    /// **Le choix, la position connue** : le passage, puis net ou tramé.
    /// Une seule règle pour le dégradé et pour ce qui en reprend les bandes.
    #[inline]
    fn choisir(&self, pos: i128, case: [i32; 3], graine: u64) -> usize {
        // Le premier passage dont la case n'a pas atteint la fin. Les
        // dégradés ont deux à vingt blocs : une recherche linéaire y bat une
        // binaire. Au-delà du dernier — et pour une seule bande, qui n'en a
        // aucun —, le dernier bloc.
        let n = self.departs.len();
        let mut i = 0;
        while i + 1 < n && pos >= self.fins[i] {
            i += 1;
        }
        if i + 1 == n {
            return i;
        }
        // Avant le passage : la bande pure.
        if pos < self.debuts[i] {
            return i;
        }
        let suivant = match self.passage {
            Passage::Net => pos >= self.bords[i],
            Passage::Lineaire | Passage::Doux => {
                let g = hash3(case[0], case[1], case[2], graine) >> 32;
                if self.passage == Passage::Lineaire && !self.sphere {
                    // `g < ⌊f·2³²⌋`, écrit sans diviser : f = rem / den.
                    let rem = (pos - self.debuts[i]) as u128;
                    let den = (self.fins[i] - self.debuts[i]) as u128;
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
        if suivant {
            i + 1
        } else {
            i
        }
    }

    /// **Où la case en est dans le passage `i`** : `⌊f·2³²⌋`, f de 0 (à son
    /// début) à 1 (à sa fin).
    ///
    /// Le long d'un plan, f est une fraction EXACTE. Le long d'une sphère, la
    /// position vraie est une racine : on la prend en virgule fixe — 2²⁰ par
    /// unité doublée, par une racine entière ARRONDIE AU PLANCHER —, ce qui
    /// fixe la règle sans un flottant, à un vingt-millionième d'unité près.
    fn fraction(&self, i: usize, pos: i128) -> u64 {
        let (rem, den) = if self.sphere {
            // U·2²⁰ = √(pos · 2⁴⁰ / d2). La case est sous la fin du passage,
            // donc pos < 2⁶⁸ (largeur et axe plafonnés) et pos · 2⁴⁰ tient
            // dans un u128.
            let u = (((pos as u128) << 40) / self.d2 as u128).isqrt();
            let (a, b) = self.passages[i];
            let debut = (a as u128) << 20;
            let fin = (b as u128) << 20;
            // debut ≤ u < fin : pos est entre a²·d2 (compris) et b²·d2
            // (exclu), et les deux planchers — la division, puis la racine —
            // ne font franchir aucun des deux bords.
            (u - debut, fin - debut)
        } else {
            (
                (pos - self.debuts[i]) as u128,
                (self.fins[i] - self.debuts[i]) as u128,
            )
        };
        // rem < den : le quotient est sous 2³².
        ((rem << 32) / den) as u64
    }

    /// Le rang de la bande où tombe la case sans tramage : la bande
    /// « nette » qu'elle verrait. Sert aux aperçus — et aux tests, qui y
    /// lisent l'ordre.
    pub fn bande_nette(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let pos = self.position(x, y, z)?;
        if self.departs.is_empty() {
            return None;
        }
        Some(self.bords.iter().take_while(|&&b| pos >= b).count())
    }

    /// La part du dégradé où commence chaque bande, de 0 à 1 — pour dessiner
    /// les graduations d'un aperçu. Le premier vaut 0, et il y en a autant
    /// que de bandes.
    pub fn debuts_de_bande(&self) -> Vec<f32> {
        let total = self.deux_w.max(1) as f32;
        self.departs.iter().map(|&d| d as f32 / total).collect()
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
