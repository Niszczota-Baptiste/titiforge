//! Mailler un **paquet de sections** — et une peau qui ne ment pas.
//!
//! Une section seule ne peut pas être maillée juste : ses faces de bord
//! dépendent des six sections voisines, et trois d'entre elles sont dans
//! d'autres chunks. Un mailleur qui remplit sa peau d'air produit un mur de
//! faces fantômes le long de **chaque** frontière de chunk — invisible en
//! test, et le premier défaut qu'on voit à l'écran.
//!
//! `Grille` tient les sections décodées d'une zone et sait donc composer une
//! peau vraie. Elle ne connaît ni fichier, ni région, ni disque : on lui donne
//! des sections avec leurs coordonnées, elle rend des maillages.
//!
//! Elle sait aussi **ne pas travailler** : une section dont la palette est une
//! seule entrée d'air n'a rien à mailler, et ça se voit sur la palette, pas
//! après l'avoir parcourue. Mesuré, une section d'air coûte 17 µs au mailleur.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use tf_anvil::{Section, StateId};

use crate::forme::{Face, Formes, FACES};
use crate::maillage::{FaceFluide, Instances, Maillage};
use crate::opacite::Opacite;
use crate::voisinage::{Voisinage, COTE};

/// Où vit une section : coordonnées de chunk MONDE, et hauteur de section.
pub type Adresse = (i32, i32, i8);

/// **L'adresse de la section qui porte la case `(x, y, z)`**, ou `None` hors
/// de ce qu'une adresse sait désigner.
///
/// Une hauteur de section se range sur un `i8`, donc de −2 048 à 2 047 en
/// blocs. Au-delà, la conversion s'ENROULE : y = 4 100 tombait dans la
/// section de y = 4, et un mur se relisait 4 096 blocs plus haut — à la
/// visée comme à la pipette. La seule écriture de la règle : la grille, le
/// lecteur de la scène et le prédicat du lasso la lisent.
#[inline]
pub fn adresse_de(x: i32, y: i32, z: i32) -> Option<Adresse> {
    (-2048..2048)
        .contains(&y)
        .then(|| (x.div_euclid(16), z.div_euclid(16), y.div_euclid(16) as i8))
}

/// **Ce que vaut une case que la grille ne porte pas** : une section absente,
/// un chunk non chargé, un indice de palette corrompu.
///
/// Pas `0`. L'identifiant 0 est le premier état que la table de la scène a
/// rencontré en décodant — `minecraft:deepslate` sur un monde 1.18, le fond
/// de la première section lue — et non l'air. Le remplissage à zéro faisait
/// d'un chunk non chargé un mur de deepslate INVISIBLE : ses voisines
/// perdaient leurs faces de bord, et le réticule s'y arrêtait. Les tests ne
/// le voyaient pas, parce que leurs tables posent toutes l'air en 0.
///
/// Hors de toute table, donc lu comme de l'air par `Formes` : ni opaque, ni
/// modèle, `est_air`.
pub const ABSENT: StateId = StateId::MAX;

/// Les sections décodées d'une zone, adressables par leurs coordonnées.
///
/// **Partagées** (`Arc`) : un maillage qui part hors du fil principal emporte
/// un EXTRAIT de la grille (`Grille::extrait`) — les sections visées et leur
/// voisinage — et l'extrait coûte des compteurs, pas des copies de sections.
/// Poser ou retirer une section la remplace ; on n'en modifie jamais une en
/// place, donc un maillage en cours voit la grille telle qu'elle était à son
/// départ, et rien d'autre.
#[derive(Default, Clone)]
pub struct Grille {
    sections: HashMap<Adresse, Arc<Section>>,
    /// Les 64 cellules de biome d'une section, quand on les a.
    ///
    /// Une table à part plutôt qu'un champ de `Section` : les biomes sont une
    /// SECONDE palette, ils n'existent que depuis 1.18, et la moitié des
    /// appelants du mailleur — bancs, tests — n'en a rien à faire. Les rendre
    /// obligatoires ferait payer un décodage à tout le monde.
    biomes: HashMap<Adresse, Vec<StateId>>,
    /// **Combien de fois les blocs ont changé** : chaque section posée ou
    /// retirée l'avance d'un. Ce qui se calcule sur la grille et se GARDE
    /// d'une image à l'autre — la face qu'un outil survole — se compare à lui
    /// pour savoir s'il est encore vrai, sans relire une case.
    version: u64,
}

impl Grille {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn poser(&mut self, chunk_x: i32, chunk_z: i32, s: Section) {
        self.version = self.version.wrapping_add(1);
        self.sections.insert((chunk_x, chunk_z, s.y), Arc::new(s));
    }

    /// La version des blocs : elle change à chaque section posée ou retirée,
    /// et à rien d'autre.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// **Ce qu'un maillage de ces adresses doit emporter** : leurs sections,
    /// celles de leurs vingt-six voisines — le voisinage les relève toutes —
    /// et leurs biomes. Rien d'autre : c'est l'extrait qui voyage vers un fil
    /// de maillage, pendant que la grille continue de changer sur le fil
    /// principal.
    ///
    /// Mailler ces adresses dans l'extrait rend EXACTEMENT ce qu'on obtient
    /// dans la grille entière ; un test le croise.
    pub fn extrait(&self, adresses: &[Adresse]) -> Grille {
        let mut g = Grille::default();
        for &(cx, cz, sy) in adresses {
            for dy in -1..=1i32 {
                let Ok(y) = i8::try_from(sy as i32 + dy) else {
                    continue;
                };
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        let n = (cx + dx, cz + dz, y);
                        if let Some(s) = self.sections.get(&n) {
                            g.sections.entry(n).or_insert_with(|| Arc::clone(s));
                        }
                    }
                }
            }
            if let Some(b) = self.biomes.get(&(cx, cz, sy)) {
                g.biomes.insert((cx, cz, sy), b.clone());
            }
        }
        g
    }

    /// Pose les 64 cellules de biome d'une section. Une longueur inattendue
    /// est REFUSÉE plutôt que tronquée : un biome décalé donne un sol de la
    /// mauvaise couleur, et rien ne le dirait.
    pub fn poser_biomes(&mut self, chunk_x: i32, chunk_z: i32, y: i8, cells: Vec<StateId>) -> bool {
        if cells.len() != crate::voisinage::VOL_BIOME {
            return false;
        }
        self.biomes.insert((chunk_x, chunk_z, y), cells);
        true
    }

    pub fn len(&self) -> usize {
        self.sections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    pub fn adresses(&self) -> Vec<Adresse> {
        let mut v: Vec<Adresse> = self.sections.keys().copied().collect();
        v.sort_unstable();
        v
    }

    /// Retire une section. **Rend vrai s'il y en avait une.**
    ///
    /// Le pendant de `poser`, et il manquait : sans lui, une section qui se
    /// vide dans la save reste dans la grille — la relecture ne la rend plus,
    /// donc rien ne l'efface, donc les blocs supprimés restent à l'écran.
    pub fn retirer(&mut self, a: Adresse) -> bool {
        self.biomes.remove(&a);
        let la = self.sections.remove(&a).is_some();
        if la {
            self.version = self.version.wrapping_add(1);
        }
        la
    }

    pub fn section(&self, a: Adresse) -> Option<&Section> {
        self.sections.get(&a).map(|s| &**s)
    }

    /// Ce qu'UNE section coûte : sa palette, ses indices packés, et ses
    /// biomes quand on les a. Zéro pour une adresse absente.
    ///
    /// Par adresse et pas seulement en total, parce que la fenêtre de
    /// résidence évince par CELLULE : il faut pouvoir dire ce qu'une cellule
    /// pèse sans balayer la scène entière.
    ///
    /// Approximatif — les `HashMap` eux-mêmes ne sont pas comptés — mais
    /// STABLE, ce que `Weighed` demande : tant que la section ne change pas,
    /// le nombre ne bouge pas.
    pub fn octets_de(&self, a: Adresse) -> usize {
        let s = match self.sections.get(&a) {
            Some(s) => s.packed_bytes(),
            None => return 0,
        };
        let b = self
            .biomes
            .get(&a)
            .map(|v| v.len() * std::mem::size_of::<StateId>())
            .unwrap_or(0);
        s + b
    }

    /// Ce que la grille entière coûte, section par section.
    pub fn octets(&self) -> usize {
        self.sections
            .keys()
            .map(|a| self.octets_de(*a))
            .sum::<usize>()
    }

    /// Un bloc, en coordonnées MONDE. [`ABSENT`] pour ce qui n'est pas là.
    ///
    /// Ce qui manque vaut de l'air et non « opaque » : au bord d'une zone
    /// chargée, supposer opaque effacerait des faces réelles. Entre deux
    /// erreurs on prend celle qui se voit.
    #[inline]
    pub fn bloc(&self, x: i32, y: i32, z: i32) -> StateId {
        let Some(a) = adresse_de(x, y, z) else {
            return ABSENT;
        };
        match self.sections.get(&a) {
            Some(s) => s
                .get(
                    x.rem_euclid(16) as usize,
                    y.rem_euclid(16) as usize,
                    z.rem_euclid(16) as usize,
                )
                .unwrap_or(ABSENT),
            None => ABSENT,
        }
    }

    /// Vrai si cette section ne peut rien produire : sa palette n'a que de
    /// l'air.
    ///
    /// C'est l'appelant — pas le mailleur — qui peut le savoir gratuitement.
    /// Une section d'air et une section de plantes sont indiscernables du point
    /// de vue de l'opacité ; leurs PALETTES, elles, ne le sont pas.
    ///
    /// **L'eau n'est pas de l'air ici**, alors qu'elle l'est pour les passes de
    /// blocs : une section d'océan n'a que de l'eau dans sa palette, et la
    /// sauter perdrait la surface de la mer.
    pub fn sans_contenu<F: Formes + ?Sized>(&self, a: Adresse, f: &F) -> bool {
        match self.sections.get(&a) {
            None => true,
            Some(s) => s
                .palette
                .iter()
                .all(|id| f.est_air(*id) && f.fluide(*id).is_none()),
        }
    }

    /// **Vrai si la section est NOYÉE** : rien qu'un fluide, sans modèle, et le
    /// même fluide sur ses six faces. Elle ne peut rien produire — aucune case
    /// opaque ni modèle pour les passes de blocs, aucune face de fluide contre
    /// son propre fluide — et c'est le fond de chaque océan : mesuré, un océan
    /// de seize chunks de côté passait l'essentiel de son maillage à relever,
    /// case par case, trois sections d'eau par colonne pour n'en rien tirer.
    ///
    /// Sur les PALETTES, donc en O(1) par section, et c'est une borne sûre :
    /// une entrée que plus aucune case ne désigne ne peut que faire refuser le
    /// raccourci, jamais le faire prendre à tort. Une voisine ABSENTE vaut de
    /// l'air : la face qui la regarde se dessine, la section n'est pas noyée.
    /// Le haut compte comme les autres — sous de la pierre, les coins du
    /// dessus lisent les colonnes des sections d'à côté, et la face peut se
    /// voir.
    pub fn noyee<F: Formes + ?Sized>(&self, a: Adresse, f: &F) -> bool {
        let Some(s) = self.sections.get(&a) else {
            return false;
        };
        let Some(genre) = s
            .palette
            .first()
            .and_then(|id| f.fluide(*id))
            .map(|x| x.genre)
        else {
            return false;
        };
        let que_lui = |s: &Section| {
            s.palette
                .iter()
                .all(|id| f.est_air(*id) && f.fluide(*id).is_some_and(|x| x.genre == genre))
        };
        que_lui(s)
            && FACES.iter().all(|face| {
                let n = face.pas();
                let Ok(y) = i8::try_from(a.2 as i32 + n[1]) else {
                    return false;
                };
                self.sections
                    .get(&(a.0 + n[0], a.1 + n[2], y))
                    .is_some_and(|v| que_lui(v))
            })
    }

    /// Vrai si la PALETTE de cette section porte un fluide.
    ///
    /// Sur la palette et pas sur les cases : c'est gratuit, et c'est une borne
    /// supérieure — une palette peut garder une entrée que plus aucune case
    /// ne désigne (l'étage palette ne dédoublonne pas). Au pire on passe la
    /// section à la passe de fluides pour rien ; jamais l'inverse.
    pub fn porte_du_fluide<F: Formes + ?Sized>(&self, a: Adresse, f: &F) -> bool {
        self.sections
            .get(&a)
            .is_some_and(|s| s.palette.iter().any(|id| f.fluide(*id).is_some()))
    }

    /// **Maille UNE section**, les trois passes — ou rien si elle n'a pas de
    /// contenu.
    ///
    /// Écrite une fois pour les trois chemins (tout, une liste, en
    /// parallèle) : trois copies finiraient par ne plus rendre les mêmes
    /// lots, et c'est le croisement de deux d'entre eux qui prouve le
    /// remaillage partiel.
    fn mailler_section<F: Formes + ?Sized>(
        &self,
        a: Adresse,
        f: &F,
        v: &mut Voisinage,
    ) -> Option<Lot> {
        if self.sans_contenu(a, f) {
            return None;
        }
        // Noyée : le lot VIDE que les trois passes auraient rendu, sans les
        // faire. Pas `None` : la présence d'un lot ne dépend que de la palette
        // de SA section, et la noyade dépend de celles des voisines — une
        // voisine éditée loin de leur frontière ne fait pas remailler
        // celle-ci, et un rechargement complet la verrait autrement.
        if self.noyee(a, f) {
            return Some(Lot::vide(a));
        }
        self.voisinage(a, v);
        let op = Opacite::relever(v, f);
        let mut lot = Lot::vide(a);
        crate::glouton::mailler_avec(v, f, &op, &mut lot.quads);
        crate::modeles::instancier_avec(v, f, &op, &mut lot.poses);
        // La passe de fluides ne tourne que là où la palette en porte : une
        // section de pierre ou de ciel ne paie rien de plus qu'avant.
        if self.porte_du_fluide(a, f) {
            crate::fluides::mailler_avec(v, f, &op, &mut lot.fluides);
        }
        Some(lot)
    }

    /// Remplit un voisinage pour une section, peau comprise et VRAIE.
    ///
    /// Les VINGT-SEPT sections autour (la sienne comprise) sont relevées une
    /// fois, puis indexées par un tableau. Chercher la section de chaque case
    /// de peau coûtait 1 944 hachages par section — mesuré, un tiers du temps
    /// de maillage d'une région partait là.
    pub fn voisinage(&self, a: Adresse, v: &mut Voisinage) {
        let (cx, cz, sy) = a;
        let mut autour: [Option<&Section>; 27] = [None; 27];
        for dy in -1..=1i32 {
            let Some(ny) = i8::try_from(sy as i32 + dy).ok() else {
                continue;
            };
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    autour[((dy + 1) * 9 + (dz + 1) * 3 + (dx + 1)) as usize] =
                        self.sections.get(&(cx + dx, cz + dz, ny)).map(|s| &**s);
                }
            }
        }

        // Les biomes de LA section, sans peau : la teinte d'une face se prend
        // dans la case qui la porte.
        match self.biomes.get(&a) {
            Some(b) => v.poser_biomes(b),
            None => v.poser_biomes(&[]),
        }

        // Le cœur vient de la section elle-même, dépackée d'un coup : 4 096
        // extractions de bits valent mieux que 4 096 appels qui redécident du
        // packing à chaque case.
        let n = COTE as i32;
        match autour[13] {
            Some(s) => {
                let idx = s.unpack();
                for i in 0..4096usize {
                    let y = (i / 256) as i32;
                    let z = ((i / 16) % 16) as i32;
                    let x = (i % 16) as i32;
                    // Un indice que la palette ne contient pas vient d'un
                    // `.mca` corrompu ou forgé : `bits` se DÉDUIT de la
                    // longueur de palette, donc deux entrées se lisent sur
                    // quatre bits et seize valeurs sont représentables. Le
                    // mailleur ne doit pas mourir dessus — on ne DESSINE pas ce
                    // qu'on ne comprend pas, on rend de l'air.
                    v.set(
                        x,
                        y,
                        z,
                        s.palette.get(idx[i] as usize).copied().unwrap_or(ABSENT),
                    );
                }
            }
            None => {
                for y in 0..n {
                    for z in 0..n {
                        for x in 0..n {
                            v.set(x, y, z, ABSENT);
                        }
                    }
                }
            }
        }

        // La peau. Ce qui manque vaut de l'air et non « opaque » : au bord
        // d'une zone chargée, supposer opaque effacerait des faces RÉELLES.
        // Entre deux erreurs, on prend celle qui se voit.
        let cote = |k: i32| {
            if k < 0 {
                -1
            } else if k >= n {
                1
            } else {
                0
            }
        };
        for y in -1..=n {
            for z in -1..=n {
                for x in -1..=n {
                    if Voisinage::dedans(x, y, z) {
                        continue;
                    }
                    let k = ((cote(y) + 1) * 9 + (cote(z) + 1) * 3 + (cote(x) + 1)) as usize;
                    let id = match autour[k] {
                        Some(s) => s
                            .get(
                                x.rem_euclid(16) as usize,
                                y.rem_euclid(16) as usize,
                                z.rem_euclid(16) as usize,
                            )
                            .unwrap_or(ABSENT),
                        None => ABSENT,
                    };
                    v.set(x, y, z, id);
                }
            }
        }
    }

    /// **Les sections qu'une écriture oblige à remailler.**
    ///
    /// C'est la boîte des blocs écrits, convertie en sections, **plus une
    /// case de débordement sur chaque axe** — et cette marge n'est pas une
    /// précaution : le mailleur travaille avec une couche de padding, donc
    /// poser un bloc au bord d'une section change les faces visibles de la
    /// section d'à côté. Sans elle, un trait au bord laisse un mur de faces
    /// fantômes le long de la frontière, et il faut tout remailler pour le
    /// faire disparaître. Piège hérité d'`ExeWorldEdit` (`chunksInBounds`),
    /// payé une fois, écrit une fois.
    ///
    /// **Rend les adresses VISÉES, pas celles qui ont du contenu.** Une
    /// section qui vient de se vider ne figure plus dans la grille : si on ne
    /// rendait que ce qui existe, son maillage resterait à l'écran et les
    /// blocs effacés resteraient visibles. C'est l'appelant qui retire
    /// d'abord tout ce qui est visé, puis remaille ce qui a encore du
    /// contenu.
    ///
    /// Les bornes sont INCLUSES, comme partout dans ce dépôt.
    pub fn sections_autour(min: [i32; 3], max: [i32; 3]) -> Vec<Adresse> {
        let cell = |v: i32, marge: i32| -> i32 {
            // En `i64` : `min - 16` près de `i32::MIN` s'enroulerait, et la
            // marge enverrait le remaillage à l'autre bout du monde.
            ((v as i64 + marge as i64).div_euclid(16)).clamp(i32::MIN as i64, i32::MAX as i64)
                as i32
        };
        let (x0, x1) = (cell(min[0], -1), cell(max[0], 1));
        let (y0, y1) = (cell(min[1], -1), cell(max[1], 1));
        let (z0, z1) = (cell(min[2], -1), cell(max[2], 1));
        let mut out = Vec::new();
        for cz in z0..=z1 {
            for cx in x0..=x1 {
                for cy in y0..=y1 {
                    // Le Y d'une section tient dans un `i8` : au-delà, il n'y
                    // a pas de section à remailler.
                    if let Ok(y) = i8::try_from(cy) {
                        out.push((cx, cz, y));
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// **Les sections dont le maillage PEUT changer** quand les blocs de la
    /// boîte changent — une CROIX autour d'elle, pas une boîte.
    ///
    /// Le mailleur ne lit que les SIX voisins par face d'une case : la passe
    /// gloutonne compare une rangée à ses voisines parallèles, la passe de
    /// modèles relève `voisins_opaques` sur les six faces. Un bloc qui change
    /// ne touche donc que les sections de ses voisins par face, jamais celles
    /// d'arête ni de coin. `sections_autour` élargit la boîte des trois axes à
    /// la fois et remaille aussi les diagonales : pour une colonne qui arrive
    /// en vol, neuf colonnes remaillées quand cinq suffisent. Mesuré en vol sur
    /// du bâti, le maillage était le poste dominant une fois les arènes
    /// réglées.
    ///
    /// **Les lectures de la peau d'arête et de coin ne comptent pas**, et
    /// c'est vérifié : `Opacite::vide` et `bouchee` les lisent, mais ce sont
    /// des SORTIES ANTICIPÉES qui ne peuvent pas changer le résultat — une
    /// face visible ne se décide jamais que contre son voisin par face.
    ///
    /// **Le contrat est celui des passes de BLOCS.** La passe de fluides, elle,
    /// lit les voisins d'arête et de coin — un coin de surface est la moyenne
    /// de quatre colonnes, et on y regarde aussi au-dessus. Une section
    /// diagonale qui porte du fluide doit donc être remaillée avec la croix :
    /// c'est [`Grille::voisines_fluides`], qui ne coûte rien là où il n'y a
    /// pas d'eau. Le test qui croise la croix avec un remaillage complet
    /// rougit sans elle dès qu'on y met de l'eau — et rougira de même le jour
    /// où l'occlusion ambiante lira les diagonales des blocs : il faudra alors
    /// revenir à `sections_autour`, pas le faire taire.
    ///
    /// Comme `sections_autour` : les adresses VISÉES, qu'elles aient du
    /// contenu ou non, triées, bornes incluses.
    pub fn sections_touchees(min: [i32; 3], max: [i32; 3]) -> Vec<Adresse> {
        let cell = |v: i32, marge: i32| -> i32 {
            ((v as i64 + marge as i64).div_euclid(16)).clamp(i32::MIN as i64, i32::MAX as i64)
                as i32
        };
        let mut out = Vec::new();
        // Trois dalles : la boîte élargie d'une case le long d'UN axe à la
        // fois. Leur union est la croix.
        for axe in 0..3 {
            let m = |k: usize| if k == axe { 1 } else { 0 };
            let (x0, x1) = (cell(min[0], -m(0)), cell(max[0], m(0)));
            let (y0, y1) = (cell(min[1], -m(1)), cell(max[1], m(1)));
            let (z0, z1) = (cell(min[2], -m(2)), cell(max[2], m(2)));
            for cz in z0..=z1 {
                for cx in x0..=x1 {
                    for cy in y0..=y1 {
                        if let Ok(y) = i8::try_from(cy) {
                            out.push((cx, cz, y));
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// **Les sections AUTOUR d'une boîte — faces, arêtes et coins — dont la
    /// surface de fluide peut changer quand la boîte change.**
    ///
    /// La passe de fluides lit plus loin que les deux autres : la hauteur d'un
    /// coin de surface dépend des quatre colonnes qui le touchent et de ce
    /// qu'il y a au-dessus, le sens du courant des cases sous ses voisines.
    /// Une case qui change peut donc changer la surface d'une section en
    /// DIAGONALE — mais seulement celle d'une case de fluide À UN BLOC d'elle.
    ///
    /// **La règle est à la CASE, pas à la palette, et la mesure l'a imposé.**
    /// Sur la palette — « la voisine porte de l'eau quelque part » — la
    /// fixture `Terrain`, dont chaque section porte des poches d'eau et de
    /// lave comme un vrai sous-sol 1.18, remaillait les vingt-six voisines
    /// de toute édition : 60 sections pour les deux bouts d'un déplacement
    /// qui en demande 11. Le rechargement de zone qu'on traque, revenu par
    /// la porte des fluides. On ne regarde donc que la BANDE de la voisine
    /// qui tombe dans la boîte élargie d'un bloc — une couche, une arête ou
    /// une case — et seulement si sa palette porte un fluide.
    ///
    /// Les sections qui portent des cases de la boîte n'y sont pas : elles
    /// sont remaillées de toute façon. Triées.
    pub fn voisines_fluides<F: Formes + ?Sized>(
        &self,
        min: [i32; 3],
        max: [i32; 3],
        f: &F,
    ) -> Vec<Adresse> {
        let sec = |v: i64| v.div_euclid(16) as i32;
        // La boîte élargie d'un bloc, en `i64` : près de `i32::MIN` la marge
        // s'enroulerait et viserait l'autre bout du monde.
        let lo: [i64; 3] = std::array::from_fn(|k| min[k] as i64 - 1);
        let hi: [i64; 3] = std::array::from_fn(|k| max[k] as i64 + 1);
        // Les sections de la boîte (`b`) et de la boîte élargie (`e`) : la
        // seconde déborde d'au plus une section de chaque côté.
        let b0: [i32; 3] = std::array::from_fn(|k| sec(min[k] as i64));
        let b1: [i32; 3] = std::array::from_fn(|k| sec(max[k] as i64));
        let e0: [i32; 3] = std::array::from_fn(|k| sec(lo[k]));
        let e1: [i32; 3] = std::array::from_fn(|k| sec(hi[k]));
        let mut out = Vec::new();
        let mut voir = |cx: i32, cy: i32, cz: i32| {
            let Ok(y) = i8::try_from(cy) else {
                return;
            };
            let a = (cx, cz, y);
            if !self.porte_du_fluide(a, f) {
                return;
            }
            // La bande : la section, bornée à la boîte élargie.
            let base = [cx as i64 * 16, cy as i64 * 16, cz as i64 * 16];
            let d: [i64; 3] = std::array::from_fn(|k| lo[k].max(base[k]) - base[k]);
            let h: [i64; 3] = std::array::from_fn(|k| hi[k].min(base[k] + 15) - base[k]);
            if self.fluide_dans(a, d, h, f) {
                out.push(a);
            }
        };
        // La COQUILLE de la boîte élargie, pas son volume : une édition de
        // toute une région ne parcourt que son pourtour.
        for cz in e0[2]..=e1[2] {
            for cx in e0[0]..=e1[0] {
                let bord = cx < b0[0] || cx > b1[0] || cz < b0[2] || cz > b1[2];
                if bord {
                    for cy in e0[1]..=e1[1] {
                        voir(cx, cy, cz);
                    }
                } else {
                    if e0[1] < b0[1] {
                        voir(cx, e0[1], cz);
                    }
                    if e1[1] > b1[1] {
                        voir(cx, e1[1], cz);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Une case de fluide dans cette section, entre ces bornes LOCALES
    /// (incluses) ?
    fn fluide_dans<F: Formes + ?Sized>(
        &self,
        a: Adresse,
        lo: [i64; 3],
        hi: [i64; 3],
        f: &F,
    ) -> bool {
        let Some(s) = self.sections.get(&a) else {
            return false;
        };
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                for x in lo[0]..=hi[0] {
                    if s.get(x as usize, y as usize, z as usize)
                        .is_some_and(|id| f.fluide(id).is_some())
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// **Quelles faces de la section ont au moins une case OPAQUE dans leur
    /// couche de bord** : un bit par `Face` (`Face::bit`).
    ///
    /// C'est tout ce qu'une voisine lit d'elle. Le mailleur ne demande à la
    /// peau que l'OPACITÉ des cases voisines par face (`Opacite`), et une
    /// section ne touche sa voisine que par la couche de seize sur seize qui
    /// la borde. Une couche sans rien d'opaque vaut, pour la voisine, une
    /// section absente — donc de l'air.
    ///
    /// Une section absente, ou dont aucune entrée de palette n'est opaque,
    /// rend zéro sans rien dépaqueter ; une palette entièrement opaque rend
    /// les six faces de même.
    pub fn bords_opaques<F: Formes + ?Sized>(&self, a: Adresse, f: &F) -> u8 {
        let Some(s) = self.sections.get(&a) else {
            return 0;
        };
        let opaques: Vec<bool> = s.palette.iter().map(|id| f.opaque(*id)).collect();
        if !opaques.iter().any(|&o| o) {
            return 0;
        }
        if opaques.iter().all(|&o| o) {
            return 0x3F;
        }
        let idx = s.unpack();
        // Un indice hors palette vient d'un `.mca` corrompu : le mailleur le
        // rend en air, on fait de même.
        let op = |x: usize, y: usize, z: usize| {
            opaques
                .get(idx[y * 256 + z * 16 + x] as usize)
                .copied()
                .unwrap_or(false)
        };
        let couche = |face: Face| -> bool {
            (0..16).any(|u| {
                (0..16).any(|v| match face {
                    Face::MoinsX => op(0, u, v),
                    Face::PlusX => op(15, u, v),
                    Face::MoinsY => op(u, 0, v),
                    Face::PlusY => op(u, 15, v),
                    Face::MoinsZ => op(u, v, 0),
                    Face::PlusZ => op(u, v, 15),
                })
            })
        };
        FACES
            .iter()
            .filter(|&&face| couche(face))
            .fold(0, |m, face| m | face.bit())
    }

    /// **Ce qu'un changement du CONTENU d'une boîte oblige à remailler**,
    /// d'après ce que la grille porte maintenant : les sections de la boîte,
    /// et celles de ses voisines par face — présentes — dont la couche qui
    /// les touche a quelque chose d'opaque.
    ///
    /// À appeler AVANT et APRÈS le changement, et à unir les deux : une
    /// voisine dont la couche bordière était opaque avant ou l'est après a pu
    /// changer de faces ; une voisine dont la couche est vide des deux côtés
    /// n'a rien vu. C'est la croix de [`Grille::sections_touchees`] moins ce
    /// que la mesure dit inutile : une cellule qui arrive en vol remaillait
    /// ses quatre colonnes voisines en entier, quoi qu'elle porte à leur
    /// contact.
    ///
    /// Les sections de la boîte sont rendues qu'elles existent ou non, comme
    /// par `sections_touchees` : une section qui vient de partir doit être
    /// VISÉE pour que son maillage parte avec elle.
    ///
    /// **Et les voisines qui portent du FLUIDE**, faces, arêtes et coins
    /// (`voisines_fluides`) : leur surface lit plus loin que l'opacité d'une
    /// couche. Même contrat, aussi, face à l'occlusion ambiante : elle lira
    /// les voisines d'arête et de coin des BLOCS, et le test qui croise ce
    /// remaillage avec un remaillage complet rougira.
    pub fn touchees_par_le_contenu<F: Formes + ?Sized>(
        &self,
        min: [i32; 3],
        max: [i32; 3],
        f: &F,
    ) -> Vec<Adresse> {
        let sec = |v: i32| (v as i64).div_euclid(16) as i32;
        let (x0, x1) = (sec(min[0]), sec(max[0]));
        let (y0, y1) = (sec(min[1]), sec(max[1]));
        let (z0, z1) = (sec(min[2]), sec(max[2]));
        let dedans = |x: i32, y: i32, z: i32| {
            (x0..=x1).contains(&x) && (y0..=y1).contains(&y) && (z0..=z1).contains(&z)
        };
        let mut out = Vec::new();
        for cz in z0..=z1 {
            for cx in x0..=x1 {
                for cy in y0..=y1 {
                    let Ok(y) = i8::try_from(cy) else {
                        continue;
                    };
                    out.push((cx, cz, y));
                    // Seules les faces qui donnent HORS de la boîte comptent :
                    // l'intérieur est remaillé de toute façon.
                    let bords = self.bords_opaques((cx, cz, y), f);
                    for face in FACES {
                        if bords & face.bit() == 0 {
                            continue;
                        }
                        let n = face.pas();
                        let (nx, ny, nz) = (cx + n[0], cy + n[1], cz + n[2]);
                        if dedans(nx, ny, nz) {
                            continue;
                        }
                        // Une voisine ABSENTE n'a pas de maillage à refaire :
                        // hors de la boîte, ce changement ne la fait pas
                        // naître.
                        if let Ok(ny) = i8::try_from(ny) {
                            if self.sections.contains_key(&(nx, nz, ny)) {
                                out.push((nx, nz, ny));
                            }
                        }
                    }
                }
            }
        }
        out.extend(self.voisines_fluides(min, max, f));
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Maille SEULEMENT ces adresses.
    ///
    /// Le voisinage est lu dans la grille ENTIÈRE — c'est ce qui rend le
    /// résultat identique à celui d'un maillage complet, et c'est la seule
    /// propriété qui compte : un remaillage partiel qui ne donnerait pas les
    /// mêmes quads serait une optimisation qui abîme l'image.
    pub fn mailler_ces<F: Formes + ?Sized>(&self, f: &F, adresses: &[Adresse]) -> Chantier {
        let mut out = Chantier::default();
        let mut v = Voisinage::new();
        for &a in adresses {
            match self.mailler_section(a, f, &mut v) {
                Some(lot) => out.lots.push(lot),
                None => out.sautees += 1,
            }
        }
        out
    }

    /// Maille tout ce que la grille porte, en séquence.
    pub fn mailler<F: Formes + ?Sized>(&self, f: &F) -> Chantier {
        self.mailler_ces(f, &self.adresses())
    }
}

/// Le maillage d'UNE section, avec son adresse.
///
/// Les quads sont en coordonnées locales à la section. Les fondre tous dans une
/// même liste perdrait la seule information dont le rendu a besoin : quelle
/// section les porte. C'est elle qui se cull, qui se remaille quand on pose un
/// bloc, et qui occupe une tranche de l'arène GPU.
#[derive(Debug)]
pub struct Lot {
    pub adresse: Adresse,
    pub quads: Maillage,
    pub poses: Instances,
    /// Les faces d'eau et de lave (`fluides`), déjà fusionnées.
    pub fluides: Vec<FaceFluide>,
}

impl Lot {
    pub fn vide(adresse: Adresse) -> Self {
        Lot {
            adresse,
            quads: Maillage::new(),
            poses: Instances::new(),
            fluides: Vec::new(),
        }
    }

    /// Coin de plus petites coordonnées de la section, en blocs MONDE.
    pub fn origine(&self) -> [i32; 3] {
        let (cx, cz, sy) = self.adresse;
        [cx * 16, sy as i32 * 16, cz * 16]
    }

    pub fn est_vide(&self) -> bool {
        self.quads.is_empty() && self.poses.is_empty() && self.fluides.is_empty()
    }

    /// Ce que ce lot pèsera sur le **GPU** : 16 octets par quad — la forme
    /// packée, pas la structure — 12 par pose, et 20 par face de fluide.
    ///
    /// C'est la brique de `Chantier::octets`, et c'est voulu : une somme
    /// écrite deux fois finirait par ne plus dire la même chose que ses
    /// termes, et le budget de résidence en dépend.
    pub fn octets(&self) -> usize {
        self.quads.len() * 16
            + self.poses.octets()
            + self.fluides.len() * crate::maillage::OCTETS_FACE_FLUIDE
    }

    /// Ce que ce lot coûte en mémoire **vive** — un autre nombre, et un autre
    /// nom, parce que c'est une autre règle.
    ///
    /// Un `Quad` fait 32 octets en mémoire contre 16 une fois packé : le
    /// confondre avec `octets` sous-compterait le maillage d'un facteur deux,
    /// et la fenêtre de résidence est plafonnée en OCTETS. Une pose, elle,
    /// est déjà sa propre forme GPU — d'où le même terme des deux côtés.
    pub fn octets_vive(&self) -> usize {
        self.quads.len() * std::mem::size_of::<crate::maillage::Quad>()
            + self.poses.len() * std::mem::size_of::<crate::maillage::Instance>()
            + self.fluides.len() * std::mem::size_of::<FaceFluide>()
    }
}

/// Ce qu'un chantier a produit.
#[derive(Debug, Default)]
pub struct Chantier {
    pub lots: Vec<Lot>,
    /// Sections sautées faute de contenu.
    pub sautees: usize,
}

/// **Le maillage d'une scène, section par section — tenu, pas refait.**
///
/// Un [`Chantier`] est ce qu'un maillage PRODUIT : une liste de lots. La
/// scène, elle, en garde un par section et le remplace à chaque remaillage
/// partiel. Tenu dans une liste triée, chaque remplacement filtrait la scène
/// entière, la retriait, et les totaux se resommaient ; la pesée, elle, la
/// parcourait pour trouver trois lots. Mesuré en vol, rayon 16 : de 0,2 à
/// 0,9 ms par image entre 30 et 264 Mo résidents, et ça grandissait avec
/// elle — plusieurs millisecondes au budget déclaré de 1,5 Go.
///
/// Ici un remplacement coûte ce qu'il remplace : O(visées × log scène), et
/// les totaux se TIENNENT à chaque retrait et chaque ajout.
#[derive(Debug, Default)]
pub struct Maillages {
    lots: BTreeMap<Adresse, Lot>,
    quads: usize,
    poses: usize,
    fluides: usize,
    octets: usize,
    octets_vive: usize,
    sautees: usize,
}

impl Maillages {
    /// Range un chantier complet.
    pub fn depuis(c: Chantier) -> Maillages {
        let mut m = Maillages {
            sautees: c.sautees,
            ..Maillages::default()
        };
        for l in c.lots {
            m.ajouter(l);
        }
        m
    }

    /// **Remplace les lots des adresses VISÉES par ceux d'un remaillage
    /// partiel** — même contrat que [`Chantier::remplacer`] : une visée sans
    /// lot neuf est une section qui n'a plus rien à dessiner, et son ancien
    /// maillage part avec elle.
    pub fn remplacer(&mut self, visees: &[Adresse], neufs: Chantier) {
        for a in visees {
            if let Some(l) = self.lots.remove(a) {
                self.soustraire(&l);
            }
        }
        for l in neufs.lots {
            self.ajouter(l);
        }
        self.sautees = neufs.sautees;
    }

    fn ajouter(&mut self, l: Lot) {
        self.quads += l.quads.len();
        self.poses += l.poses.len();
        self.fluides += l.fluides.len();
        self.octets += l.octets();
        self.octets_vive += l.octets_vive();
        if let Some(ancien) = self.lots.insert(l.adresse, l) {
            // Deux lots pour une adresse : le dernier gagne, et l'ancien ne
            // compte plus.
            self.soustraire(&ancien);
        }
    }

    fn soustraire(&mut self, l: &Lot) {
        self.quads -= l.quads.len();
        self.poses -= l.poses.len();
        self.fluides -= l.fluides.len();
        self.octets -= l.octets();
        self.octets_vive -= l.octets_vive();
    }

    /// Le lot d'une section, s'il y en a un.
    pub fn lot(&self, a: &Adresse) -> Option<&Lot> {
        self.lots.get(a)
    }

    /// Les lots, triés par adresse.
    pub fn lots(&self) -> impl Iterator<Item = &Lot> + '_ {
        self.lots.values()
    }

    /// Sections qui ont un maillage.
    pub fn maillees(&self) -> usize {
        self.lots.len()
    }

    pub fn quads(&self) -> usize {
        self.quads
    }

    pub fn poses(&self) -> usize {
        self.poses
    }

    /// Les faces de fluide de la scène — tenues, pas resommées.
    pub fn fluides(&self) -> usize {
        self.fluides
    }

    /// Ce que la scène pèse sur le GPU — tenu, pas resommé.
    pub fn octets(&self) -> usize {
        self.octets
    }

    /// Ce qu'elle coûte en mémoire vive — tenu de même.
    pub fn octets_vive(&self) -> usize {
        self.octets_vive
    }

    /// Sections sautées faute de contenu au DERNIER remaillage.
    pub fn sautees(&self) -> usize {
        self.sautees
    }
}

impl Chantier {
    /// **Remplace les lots des adresses VISÉES par ceux d'un remaillage
    /// partiel.**
    ///
    /// Elle remplace `fusionner`, qui concaténait deux chantiers et ne servait
    /// nulle part : concaténer aurait laissé deux lots pour la même adresse,
    /// donc la section dessinée deux fois.
    ///
    /// Les visées d'abord, les neuves ensuite, et c'est l'ordre qui compte :
    /// *un chunk qui se VIDE ne figure plus dans la liste des chunks*. Si on
    /// se contentait d'insérer ce que le remaillage a produit, le maillage
    /// d'une section qu'on vient d'effacer resterait à l'écran et les blocs
    /// supprimés resteraient visibles. Piège payé dans `ExeWorldEdit`, et il
    /// ne se voit que sur un effacement.
    ///
    /// L'ordre final reste trié par adresse : le chantier est déterministe, et
    /// deux séances qui produiraient deux ordres donneraient deux images
    /// comparables à rien.
    pub fn remplacer(&mut self, visees: &[Adresse], neufs: Chantier) {
        let vise: std::collections::HashSet<Adresse> = visees.iter().copied().collect();
        self.lots.retain(|l| !vise.contains(&l.adresse));
        self.lots.extend(neufs.lots);
        self.lots.sort_by_key(|l| l.adresse);
        // `sautees` compte ce qu'on n'a pas eu à mailler : il ne s'additionne
        // pas d'un remaillage à l'autre, il se REMPLACE — un compteur cumulé
        // dirait n'importe quoi après dix opérations.
        self.sautees = neufs.sautees;
    }

    pub fn maillees(&self) -> usize {
        self.lots.len()
    }

    pub fn quads(&self) -> usize {
        self.lots.iter().map(|l| l.quads.len()).sum()
    }

    pub fn poses(&self) -> usize {
        self.lots.iter().map(|l| l.poses.len()).sum()
    }

    pub fn fluides(&self) -> usize {
        self.lots.iter().map(|l| l.fluides.len()).sum()
    }

    /// Ce que le chantier pèsera sur le **GPU**, lot par lot.
    pub fn octets(&self) -> usize {
        self.lots.iter().map(Lot::octets).sum()
    }

    /// Ce que le chantier coûte en mémoire **vive**, lot par lot.
    pub fn octets_vive(&self) -> usize {
        self.lots.iter().map(Lot::octets_vive).sum()
    }

    /// Les lots dans un ordre stable, quel que soit celui de production.
    ///
    /// Un chantier parallèle rend ses lots dans l'ordre où les fils finissent.
    /// Comparer deux chantiers sans trier comparerait l'ordonnancement.
    pub fn trier(&mut self) {
        self.lots.sort_by_key(|l| l.adresse);
    }
}

#[cfg(feature = "parallele")]
mod parallele {
    use super::*;
    use rayon::prelude::*;

    impl Grille {
        /// Le même chantier, sur tous les cœurs.
        ///
        /// Une section est une unité de travail parfaite : elle ne lit que la
        /// grille, qui ne change pas, et elle n'écrit que son propre lot. Il
        /// n'y a rien à fusionner — contrairement au chargement, où les
        /// palettes des fils doivent être réunifiées.
        ///
        /// Le `Voisinage` fait 23 Ko et se réutilise par FIL, pas par section :
        /// l'allouer à chaque section rendrait le parallélisme à l'allocateur.
        pub fn mailler_parallele<F>(&self, f: &F) -> Chantier
        where
            F: Formes + Sync + ?Sized,
        {
            self.mailler_ces_parallele(f, &self.adresses())
        }

        /// **Les sections VISÉES, sur tous les cœurs** — le remaillage d'une
        /// édition ou d'une cellule qui arrive.
        ///
        /// Le même code que le chantier complet, sur une liste : écrit deux
        /// fois, le partage du travail finirait par ne plus rendre les mêmes
        /// lots. L'ordre de sortie est celui de l'entrée — `par_chunks` puis
        /// `collect` le gardent — donc le résultat ne dépend pas du nombre de
        /// cœurs, et un test le croise avec `mailler_ces`.
        ///
        /// Mesuré en vol sur du bâti : le remaillage séquentiel de deux
        /// cellules et de leur marge coûtait **12,5 ms** par image, le poste
        /// dominant une fois les arènes réglées.
        pub fn mailler_ces_parallele<F>(&self, f: &F, adresses: &[Adresse]) -> Chantier
        where
            F: Formes + Sync + ?Sized,
        {
            let (lots, sautees): (Vec<Vec<Lot>>, Vec<usize>) = adresses
                .par_chunks(16)
                .map(|paquet| {
                    let mut v = Voisinage::new();
                    let mut lots = Vec::with_capacity(paquet.len());
                    let mut sautees = 0usize;
                    for &a in paquet {
                        match self.mailler_section(a, f, &mut v) {
                            Some(lot) => lots.push(lot),
                            None => sautees += 1,
                        }
                    }
                    (lots, sautees)
                })
                .unzip();
            Chantier {
                lots: lots.into_iter().flatten().collect(),
                sautees: sautees.into_iter().sum(),
            }
        }
    }
}
