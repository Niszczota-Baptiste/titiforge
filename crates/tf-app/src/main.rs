//! **titiforge — la coque.**
//!
//! **Sous Windows, la version publiée n'ouvre pas de console** : un double
//! clic donne la fenêtre et rien d'autre. Lancée depuis un terminal, elle
//! s'accroche à SA console (`plateforme::preparer`), donc `--capture` et les
//! messages restent lisibles ; et une erreur qui arrête tout s'affiche dans
//! une boîte de dialogue quand aucune console n'est là pour la montrer
//! (`fatal`) — sinon un double clic sans Minecraft installé ne montrait
//! RIEN, et rien ne disait pourquoi.
//!
//! ```text
//! titiforge                                   (un double clic suffit)
//! titiforge [<assets>] [--monde <dossier>] [--zone "cx0,cz0,cx1,cz1"]
//! titiforge [<assets>] --capture sortie.png [--taille 1400x900] [--curseur 700,450]
//! ```
//!
//! **Tout est facultatif.** Sans assets, on prend l'installation de Minecraft
//! trouvée sur la machine ; sans monde, la fenêtre s'ouvre sur l'ACCUEIL — les
//! saves des installations, les mondes récents, un chemin à coller, ou un
//! dossier à glisser. Un monde s'ouvre là où l'on joue (`level.dat`), pas au
//! bloc (0, 0).
//!
//! **`--capture` n'est pas un mode dégradé.** La coque sait se dessiner dans
//! une TEXTURE, exactement comme le rendu : c'est ce qui permet de la vérifier
//! au pixel, et de montrer à quoi elle ressemble depuis une machine qui n'a
//! pas d'écran. Un morceau d'interface qui n'existe que derrière un serveur
//! graphique ne se teste pas.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use tf_app::etat::Etat;
use tf_app::{interface, scene};
use tf_render::{Appareil, AtlasGpu, Cible, Scene};

fn main() {
    plateforme::preparer();
    // Le crochet AVANT tout le reste : une panique pendant l'ouverture du
    // monde doit laisser son rapport comme une panique en plein vol.
    tf_app::plantage::installer(tf_app::plantage::dossier_par_defaut());
    // **Une panique de la fenêtre se DIT.** Le fil moteur rattrape les
    // siennes et continue ; celle-ci arrête tout, donc c'est la dernière
    // chose que l'utilisateur verra — et sans console, il ne verrait rien.
    if std::panic::catch_unwind(lancer).is_err() {
        let p = tf_app::plantage::derniere();
        fatal(101, &tf_app::plantage::texte_d_arret(p.as_ref()));
    }
}

/// **Une erreur qui arrête tout**, dite là où quelqu'un la verra : sur la
/// sortie d'erreur toujours, et dans une boîte de dialogue quand il n'y a
/// pas de console (`plateforme::alerter`).
fn fatal(code: i32, texte: &str) -> ! {
    eprintln!("{texte}");
    plateforme::alerter(texte);
    std::process::exit(code);
}

fn lancer() {
    let mut args = std::env::args().skip(1).peekable();
    // **Les assets sont facultatifs.** Sans eux, on prend l'installation de
    // Minecraft qu'on trouve sur la machine — c'est ce qui permet d'ouvrir
    // titiforge d'un double clic, sans rien savoir de nos formats.
    let designes: Option<String> = match args.peek() {
        Some(a) if !a.starts_with("--") => args.next(),
        _ => None,
    };
    let mut monde: Option<String> = None;
    let mut zone: Option<[i32; 4]> = None;
    let mut capture: Option<String> = None;
    let mut montrer_accueil = false;
    let mut bloc_tape: Option<String> = None;
    // La capture montre la fiche de cette OPÉRATION (identifiant ou nom
    // WorldEdit), avec ces paramètres de bloc tapés.
    let mut operation: Option<String> = None;
    let mut params_tapes: Vec<(String, String)> = Vec::new();
    // Une capture n'a pas de souris : son curseur est au CENTRE, sauf si on
    // le pose — en pixels, comptés depuis le haut à gauche, comme une souris.
    let mut curseur: Option<[f32; 2]> = None;
    let mut sans_selection = false;
    let mut outil: Option<tf_app::etat::Outil> = None;
    let mut a_importer: Option<String> = None;
    let mut mode = tf_render::controles::Mode::Edition;
    let mut theme = tf_app::habit::Theme::default();
    let (mut larg, mut haut) = (1400u32, 900u32);
    // **La distance d'affichage, en CHUNKS.** Un disque de rayon 8 porte 201
    // cellules ; sur du bâti, à 182 ko résidents par chunk, ça fait 37 Mo —
    // très loin du plafond de résidence, donc c'est la vitesse de chargement
    // qui décide et non la mémoire. `--zone` reste ce qu'on montre à
    // l'ouverture ; le rayon, ce que la caméra fait venir ensuite.
    let mut rayon = 8u32;
    // La VUE de la capture : le vol (défaut), le plan (`--vue plan`), le vol
    // coupé au niveau (`--vue coupe`), ou l'élévation (`--vue elevation`),
    // sa coupe poussée de N blocs dans ce qu'elle regarde (`--vue
    // "elevation 12"`).
    let mut vue = VueDeCapture::Vol;
    // Une MESURE du mètre, figée : `--mesure "0,64,0 9,64,0"` — deux cases,
    // séparées de virgules ou d'espaces (PowerShell recolle les unes en les
    // autres, les deux se lisent).
    let mut mesure: Option<tf_app::gestes::Mesure> = None;
    // La SYMÉTRIE réglée : `--symetrie "0.5,-10,0 x z 4"` — le nœud en blocs
    // (demi-blocs compris), puis miroirs et rotation. L'outil est pris avec,
    // sauf si un autre est demandé.
    let mut symetrie: Option<tf_app::gestes::ReglageSymetrie> = None;
    // Des VUES enregistrées, pour voir leurs onglets : `--vues "Tour;Pont*"`
    // — des noms séparés de points-virgules, `*` au bout pour une vue
    // épinglée. Elles naissent là où la capture regarde ; la dernière est
    // l'active.
    let mut vues: Vec<(String, bool)> = Vec::new();
    // Des NOTES posées, pour voir leurs étiquettes : `--notes "0,-10,0 haut
    // Porte du donjon;8,-10,3 nord À finir"` — la case, la face, le texte.
    // L'outil Note est pris avec, sauf si un autre est demandé.
    let mut notes: Option<tf_app::notes::Notes> = None;
    // Des NIVEAUX nommés, pour voir leurs lignes dans l'élévation :
    // `--niveaux "Sol:-10;Étage 1:-5*"` — un nom et sa hauteur par niveau,
    // `*` au bout de celui où l'on bâtit (il allume le plan).
    let mut niveaux: Option<(tf_app::gestes::Niveaux, Option<usize>)> = None;
    // La FORME de l'outil Forme, et sa taille liée : `--forme "dome 15"` —
    // le nom se tape sans accent ; l'outil est pris avec.
    let mut forme: Option<(tf_app::gestes::GenreDeForme, Option<u32>)> = None;
    // La BIBLIOTHÈQUE dépliée (`--plans`), et le rangement ouvert sur un nom
    // (`--ranger "tours/donjon"`, après `--importer`).
    let mut plans = false;
    // Les favoris, les palettes nommées, les fenêtres mises devant, et les
    // vues de plus — ce que la nouvelle disposition sait montrer.
    let mut favoris: Vec<String> = Vec::new();
    let mut palettes_tapees: Vec<(String, Vec<String>)> = Vec::new();
    let mut fenetres: Vec<tf_app::disposition::Fenetre> = Vec::new();
    let mut vues_de_plus: Vec<String> = Vec::new();
    // Le CATALOGUE : ce qu'on y cherche (`--catalogue "chaise"`) et son rayon
    // (`--rayon-catalogue minefield`, `--rayon-catalogue decoration` — sans
    // accent ; `--rayon` est celui du chargement).
    let mut recherche_catalogue: Option<String> = None;
    let mut rayon_tape: Option<String> = None;
    // Le NAVIGATEUR DE PROJET déplié (`--projet`), et sa recherche si un
    // texte suit (`--projet "etage"`).
    let mut projet: Option<String> = None;
    // La NOMENCLATURE de ce qui est ouvert (`--nomenclature`) : la sélection
    // couvre tout le contenu, et la section montre ce qu'il demande.
    let mut nomenclature = false;
    // L'ÉLÉMENT CHOISI et des champs qui attendent : `--choisir "3 x=4
    // base=70"` — son numéro, puis `type=`, `base=` (le dessus d'une dalle),
    // `x=`, `z=` (un décalage), `case=` (la place d'une ouverture).
    let mut choisir: Option<String> = None;
    let mut ranger: Option<String> = None;
    let mut texte: Option<String> = None;
    // L'outil CHEMIN et ses nœuds : `--chemin "chainette 0,64,0 30,64,0"` —
    // la courbe d'abord, facultative, puis une case par nœud.
    let mut chemin: Option<(
        Option<tf_app::chemin::Courbe>,
        Vec<tf_world::coords::BlockPos>,
    )> = None;
    // Le peintre en DÉGRADÉ et ses deux points : `--degrade "sphere doux
    // 0,64,0 30,64,0"` — forme et passage facultatifs, sans accent, puis le
    // départ et l'arrivée, qui est TENUE.
    let mut degrade: Option<DegradeTape> = None;
    // Le peintre à BRUIT : `--bruit "cellules doux 24 3"` — le genre, le
    // passage, l'échelle puis le numéro de motif, chacun facultatif et dans
    // n'importe quel ordre, sans accent ; le premier nombre est l'échelle.
    let mut bruit: Option<BruitTape> = None;
    // L'outil PENTE et ses deux points : `--pente "cone 0,64,0 30,70,0"` —
    // forme et sens facultatifs, sans accent, puis le départ et l'arrivée,
    // qui est TENUE.
    let mut pente: Option<PenteTape> = None;
    // Le POT DE PEINTURE : `--pot "sous le depart 12 51,11,43 est"` —
    // l'étendue (sans accent, en autant de mots qu'elle en a), la portée,
    // puis une FUITE à marquer : sa case et le côté par où elle sort. Chacun
    // facultatif, dans n'importe quel ordre ; un côté suit toujours sa case.
    let mut pot: Option<PotTape> = None;
    // Le TAMPON : `--tampon "tourner retourner 3; plans/arbre.schem;
    // plans/rocher.schem"` — avant le premier « ; », ce qu'il tire au hasard
    // (`tourner`, `retourner`), `air`, et le numéro du tirage ; après, un plan
    // par morceau, chemins à espaces compris. Sans plan, il pose le
    // presse-papiers (`--importer`).
    let mut tampon: Option<TamponTape> = None;
    // L'ASSISTANT DE DÉGRADÉ : `--gamme "12 deepslate calcite"` — un nombre
    // de cases facultatif, puis les blocs à épingler, répartis du premier au
    // dernier. Sans peintre en main, le dégradé est pris : l'assistant ne se
    // montre qu'avec lui ou avec le bruit.
    let mut gamme: Option<tf_app::gamme::Gamme> = None;
    // Le VOLUME : `--volume "haut 65 0,0 20,0 20,12 0,12 8"` — la face (sans
    // accent : haut, bas, nord, sud, est, ouest), sa frontière, les points
    // de la face dans son plan (`u,v`), puis, facultatives, les couches du
    // pousser-tirer : la face est alors FERMÉE, tirée (positif) ou poussée.
    // Le mode de la figure (sans accent : rectangle, ellipse, cercle,
    // polygone, arc), `cotes=N` et `angle=N` peuvent précéder les points :
    // les deux premiers sont alors le premier point et le second — la souris
    // d'un clic. Un arc y prend sa part de tarte : une face est fermée. En
    // « courbe », les points sont ceux que la courbe FERMÉE relie.
    let mut volume: Option<VolumeTape> = None;
    // Le TRACÉ en cours d'un mur, d'une dalle ou d'un toit (`--outil`, le
    // mur sinon) : `--trace "cercle 0,0"` — le mode (sans accent), `cotes=N`
    // pour un polygone, `angle=N` pour un arc, puis les points posés. Le
    // point suivant est sous `--curseur`, comme à la souris.
    let mut trace: Option<(Vec<[i32; 2]>, TraceTape)> = None;
    while let Some(o) = args.next() {
        match o.as_str() {
            "--monde" => monde = args.next(),
            "--mode" => {
                if let Some(m) = args.next() {
                    mode = match m.as_str() {
                        "dessin" | "d" | "sketchup" | "conception" | "c" => {
                            tf_render::controles::Mode::Conception
                        }
                        _ => tf_render::controles::Mode::Edition,
                    };
                }
            }
            "--capture" => capture = args.next(),
            "--vue" => {
                let v = args.next().unwrap_or_default();
                let mut mots = v.split_whitespace();
                vue = match (mots.next().unwrap_or(""), mots.next(), mots.next()) {
                    ("plan", None, _) => VueDeCapture::Plan,
                    ("coupe", None, _) => VueDeCapture::Coupe,
                    ("vol" | "3d", None, _) => VueDeCapture::Vol,
                    ("elevation" | "élévation", n, None) => {
                        match n.map_or(Ok(0.0), str::parse::<f32>) {
                            Ok(n) if n.is_finite() => VueDeCapture::Elevation(n),
                            _ => {
                                eprintln!("--vue : « {v} » — l'élévation prend un nombre de blocs");
                                VueDeCapture::Elevation(0.0)
                            }
                        }
                    }
                    // L'orbite autour du point sous --curseur, tournée de
                    // tant de degrés autour de lui, puis approchée de tant
                    // de crans de molette (facultatif).
                    ("orbite", n, m) => match (
                        n.map_or(Ok(0.0), str::parse::<f32>),
                        m.map_or(Ok(0.0), str::parse::<f32>),
                    ) {
                        (Ok(n), Ok(m)) if n.is_finite() && m.is_finite() => {
                            VueDeCapture::Orbite(n, m)
                        }
                        _ => {
                            eprintln!(
                                "--vue : « {v} » — l'orbite prend un angle en degrés, puis \
                                 des crans d'approche"
                            );
                            VueDeCapture::Orbite(0.0, 0.0)
                        }
                    },
                    // La couche montée (ou descendue) de tant de blocs, comme
                    // autant de Page ↑ : le plan, et la vue 3D coupée.
                    ("couche", Some(n), None) => match n.parse::<i32>() {
                        Ok(n) => VueDeCapture::Couche(n),
                        Err(_) => {
                            eprintln!("--vue : « {v} » — la couche prend un nombre entier");
                            VueDeCapture::Vol
                        }
                    },
                    _ => {
                        eprintln!(
                            "vue inconnue : « {v} » — « vol », « plan », « coupe », \
                             « elevation [blocs] », « orbite [degrés] » ou « couche N »"
                        );
                        VueDeCapture::Vol
                    }
                };
            }
            // Le thème de l'interface : « graphite » (Apple, par défaut) ou
            // « nuit » (le site). Un mot inconnu se DIT et garde le défaut.
            "--theme" => {
                let t = args.next().unwrap_or_default();
                match tf_app::habit::Theme::depuis_nom(&t) {
                    Some(choisi) => theme = choisi,
                    None => eprintln!(
                        "thème inconnu : « {t} » — « graphite » ou « nuit » ; je garde {}",
                        theme.nom()
                    ),
                }
            }
            // La capture montre l'ACCUEIL par-dessus la scène : c'est ce qui
            // permet de le regarder depuis une machine sans écran.
            "--accueil" => montrer_accueil = true,
            // La capture montre le SÉLECTEUR DE BLOCS ouvert sur ce texte,
            // dans le champ du bloc en main.
            "--bloc" => bloc_tape = args.next(),
            "--operation" => operation = args.next(),
            // `--param de=grass_block` : tapé dans le champ, comme au clavier.
            "--param" => match args.next().as_deref().and_then(|t| t.split_once('=')) {
                Some((k, v)) => params_tapes.push((k.trim().to_string(), v.trim().to_string())),
                None => eprintln!("--param attend nom=valeur"),
            },
            // La capture montre la fiche de cet OUTIL de Conception.
            "--outil" => {
                // Le nom entier, ou son début : « porte » pour « Porte ou
                // fenêtre » — un nom à espaces se tape mal dans un shell.
                let nom = args.next().unwrap_or_default();
                let n = sans_accent(&nom);
                outil = tf_app::etat::Outil::TOUS
                    .into_iter()
                    .find(|o| sans_accent(o.nom()) == n)
                    .or_else(|| {
                        let mut v = tf_app::etat::Outil::TOUS
                            .into_iter()
                            .filter(|o| !n.is_empty() && sans_accent(o.nom()).starts_with(&n));
                        let premier = v.next();
                        premier.filter(|_| v.next().is_none())
                    });
                if outil.is_none() {
                    eprintln!("outil inconnu : « {nom} »");
                }
            }
            // La capture montre ce fichier dans le PRESSE-PAPIERS, l'outil
            // Coller en main et son contour d'arrivée.
            "--importer" => a_importer = args.next(),
            "--plans" => plans = true,
            // `--favoris "stone;dirt;oak_planks"` : des étoiles posées.
            "--favoris" => {
                favoris.extend(
                    args.next()
                        .unwrap_or_default()
                        .split(';')
                        .filter_map(|t| tf_ops::catalogue::cle_de_bloc(t).ok()),
                );
            }
            // `--palette "Sable:sand,sandstone,smooth_sandstone"` : une palette
            // nommée, autant de fois qu'on veut.
            "--palette" => {
                let t = args.next().unwrap_or_default();
                match t.split_once(':') {
                    Some((nom, blocs)) => palettes_tapees.push((
                        nom.trim().to_string(),
                        blocs
                            .split(',')
                            .filter_map(|b| tf_ops::catalogue::cle_de_bloc(b).ok())
                            .collect(),
                    )),
                    None => eprintln!("palette : « nom:bloc,bloc » attendu, reçu « {t} »"),
                }
            }
            // `--fenetre catalogue` : la fenêtre mise devant les autres
            // onglets de sa feuille — son nom de fichier (`bloc-actif`…).
            "--fenetre" => {
                let t = args.next().unwrap_or_default();
                match serde_json::from_str::<tf_app::disposition::Fenetre>(&format!("\"{t}\"")) {
                    Ok(f) => fenetres.push(f),
                    Err(_) => eprintln!("fenêtre inconnue : « {t} »"),
                }
            }
            // `--vue-de-plus plan` : une vue de plus à côté de la principale,
            // en plan, en élévation ou en 3D.
            "--vue-de-plus" => vues_de_plus.push(args.next().unwrap_or_default()),
            "--catalogue" => recherche_catalogue = args.next(),
            "--rayon-catalogue" => rayon_tape = args.next(),
            "--choisir" => choisir = args.next(),
            "--nomenclature" => nomenclature = true,
            "--projet" => {
                let recherche = match args.peek() {
                    Some(a) if !a.starts_with("--") => args.next(),
                    _ => None,
                };
                projet = Some(recherche.unwrap_or_default());
            }
            // L'outil TEXTE et son texte — « \n » y commence une ligne, ce
            // que PowerShell ne sait pas taper autrement.
            "--texte" => texte = args.next(),
            "--chemin" => {
                let texte = args.next().unwrap_or_default();
                let mut courbe = None;
                let mut v: Vec<i32> = Vec::new();
                for mot in texte
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|m| !m.is_empty())
                {
                    match mot.parse::<i32>() {
                        Ok(n) => v.push(n),
                        Err(_) => match tf_app::chemin::Courbe::depuis_nom(mot) {
                            Some(c) => courbe = Some(c),
                            None => eprintln!(
                                "--chemin : « {mot} » n'est ni une courbe (droite, catmull-rom, \
                                 bezier, chainette) ni une coordonnée"
                            ),
                        },
                    }
                }
                if v.len() < 6 || !v.len().is_multiple_of(3) {
                    eprintln!("--chemin attend au moins deux cases : [courbe] x,y,z x,y,z …");
                } else {
                    let noeuds = v
                        .chunks(3)
                        .map(|c| tf_world::coords::BlockPos::new(c[0], c[1], c[2]))
                        .collect();
                    chemin = Some((courbe, noeuds));
                }
            }
            "--volume" => {
                let texte = args.next().unwrap_or_default();
                let mut mots = texte.split_whitespace();
                let face = mots
                    .next()
                    .and_then(|m| tf_world::selection::Direction::depuis_nom(&sans_accent(m)));
                let frontiere = mots.next().and_then(|m| m.parse::<i32>().ok());
                let mut points = Vec::new();
                let mut couches = None;
                let mut lisible = true;
                let mut figure = TraceTape::default();
                for mot in mots {
                    if figure.lire(mot) {
                        continue;
                    }
                    match mot.split_once(',') {
                        Some((u, v)) => match (u.trim().parse(), v.trim().parse()) {
                            (Ok(u), Ok(v)) => points.push([u, v]),
                            _ => lisible = false,
                        },
                        None => match mot.parse::<i32>() {
                            Ok(n) => couches = Some(n),
                            Err(_) => lisible = false,
                        },
                    }
                }
                match (face, frontiere) {
                    (Some(face), Some(frontiere)) if lisible && !points.is_empty() => {
                        let plan = tf_app::volume::PlanDeVolume { face, frontiere };
                        volume = Some((plan, points, couches, figure));
                    }
                    _ => eprintln!(
                        "--volume attend : face frontière [figure] u,v u,v … [couches] — par \
                         exemple « haut 65 0,0 20,0 20,12 0,12 8 » ou « haut 65 cercle 0,0 9,0 8 »"
                    ),
                }
            }
            "--trace" => {
                let texte = args.next().unwrap_or_default();
                let mut t = TraceTape::default();
                let mut points = Vec::new();
                for mot in texte.split_whitespace() {
                    if t.lire(mot) {
                        continue;
                    }
                    match mot
                        .split_once(',')
                        .and_then(|(x, z)| Some([x.trim().parse().ok()?, z.trim().parse().ok()?]))
                    {
                        Some(p) => points.push(p),
                        None => eprintln!(
                            "--trace : « {mot} » n'est ni un mode (polyligne, courbe, rectangle, \
                             ellipse, cercle, polygone, arc), ni cotes=N, ni angle=N, ni une \
                             colonne x,z"
                        ),
                    }
                }
                trace = Some((points, t));
            }
            "--degrade" => {
                let texte = args.next().unwrap_or_default();
                let mut d = DegradeTape::default();
                let mut v: Vec<i32> = Vec::new();
                for mot in texte
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|m| !m.is_empty())
                {
                    if let Ok(n) = mot.parse::<i32>() {
                        v.push(n);
                    } else if let Ok(f) =
                        tf_ops::catalogue::choix(&tf_ops::catalogue::FORMES_DE_DEGRADE, mot)
                    {
                        d.forme = Some(f);
                    } else if let Ok(p) =
                        tf_ops::catalogue::choix(&tf_ops::catalogue::PASSAGES, mot)
                    {
                        d.passage = Some(p);
                    } else {
                        eprintln!(
                            "--degrade : « {mot} » n'est ni une forme (plan, sphere), ni un \
                             passage (net, lineaire, doux), ni une coordonnée"
                        );
                    }
                }
                match v[..] {
                    [ax, ay, az, bx, by, bz] => {
                        d.points = [
                            tf_world::coords::BlockPos::new(ax, ay, az),
                            tf_world::coords::BlockPos::new(bx, by, bz),
                        ];
                        degrade = Some(d);
                    }
                    _ => eprintln!("--degrade attend deux cases : [forme] [passage] x,y,z x,y,z"),
                }
            }
            "--pot" => {
                let texte = args.next().unwrap_or_default();
                let mut t = PotTape::default();
                let mut phrase: Vec<&str> = Vec::new();
                let mut mots = texte.split_whitespace();
                while let Some(mot) = mots.next() {
                    if let Ok(n) = mot.parse::<u32>() {
                        t.portee = Some(n);
                    } else if let Some(case) = point(mot) {
                        let cote = mots.next().unwrap_or_default();
                        match tf_world::selection::Direction::depuis_nom(&sans_accent(cote)) {
                            Some(direction) => {
                                t.fuite = Some(tf_ops::remplissage::Sortie { case, direction })
                            }
                            None => eprintln!(
                                "--pot : après la case d'une fuite, son côté — est, ouest, \
                                 nord, sud, haut ou bas —, pas « {cote} »"
                            ),
                        }
                    } else {
                        phrase.push(mot);
                    }
                }
                if !phrase.is_empty() {
                    let phrase = phrase.join(" ");
                    match tf_ops::catalogue::choix(&tf_ops::catalogue::ETENDUES, &phrase) {
                        Ok(nom) => t.etendue = tf_ops::remplissage::Etendue::depuis_nom(nom),
                        Err(_) => eprintln!(
                            "--pot : « {phrase} » n'est pas une étendue (volume, a plat, \
                             sous le depart, bassin)"
                        ),
                    }
                }
                pot = Some(t);
            }
            "--tampon" => {
                let texte = args.next().unwrap_or_default();
                let mut morceaux = texte.split(';');
                let mut t = TamponTape::default();
                for mot in morceaux.next().unwrap_or_default().split_whitespace() {
                    match sans_accent(mot).as_str() {
                        "tourner" => t.tourner = true,
                        "retourner" => t.retourner = true,
                        "air" => t.avec_air = true,
                        autre => match autre.parse::<u32>() {
                            Ok(n) => t.tirage = n,
                            Err(_) => eprintln!(
                                "--tampon : « {mot} » n'est ni « tourner », ni « retourner », \
                                 ni « air », ni un numéro de tirage"
                            ),
                        },
                    }
                }
                t.plans = morceaux
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(|c| {
                        let chemin = std::path::PathBuf::from(c);
                        let taille = std::fs::read(&chemin)
                            .map_err(|e| e.to_string())
                            .and_then(|o| {
                                tf_formats::lire(&o, &mut tf_anvil::Interner::new())
                                    .map(|lu| lu.presse.taille)
                                    .map_err(|e| e.to_string())
                            })
                            .map_err(|e| format!("« {c} » : {e}"));
                        println!("tampon : {c} · {taille:?}");
                        (chemin, taille)
                    })
                    .collect();
                tampon = Some(t);
            }
            "--pente" => {
                let texte = args.next().unwrap_or_default();
                let mut d = PenteTape::default();
                let mut v: Vec<i32> = Vec::new();
                for mot in texte
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|m| !m.is_empty())
                {
                    if let Ok(n) = mot.parse::<i32>() {
                        v.push(n);
                    } else if let Ok(f) =
                        tf_ops::catalogue::choix(&tf_ops::catalogue::FORMES_DE_PENTE, mot)
                    {
                        d.forme = Some(f);
                    } else if let Ok(s) =
                        tf_ops::catalogue::choix(&tf_ops::catalogue::SENS_DU_RELIEF, mot)
                    {
                        d.sens = Some(s);
                    } else {
                        eprintln!(
                            "--pente : « {mot} » n'est ni une forme (plan, cone), ni un sens \
                             (niveler, remblayer, araser), ni une coordonnée"
                        );
                    }
                }
                match v[..] {
                    [ax, ay, az, bx, by, bz] => {
                        d.points = [
                            tf_world::coords::BlockPos::new(ax, ay, az),
                            tf_world::coords::BlockPos::new(bx, by, bz),
                        ];
                        pente = Some(d);
                    }
                    _ => eprintln!("--pente attend deux cases : [forme] [sens] x,y,z x,y,z"),
                }
            }
            "--gamme" => {
                match tf_app::gamme::Gamme::depuis_texte(&args.next().unwrap_or_default()) {
                    Ok(g) => gamme = Some(g),
                    Err(e) => eprintln!("--gamme : {e}"),
                }
            }
            "--bruit" => {
                let texte = args.next().unwrap_or_default();
                let mut b = BruitTape::default();
                let mut nombres: Vec<i64> = Vec::new();
                for mot in texte.split_whitespace() {
                    if let Ok(n) = mot.parse::<i64>() {
                        nombres.push(n);
                    } else if let Ok(g) =
                        tf_ops::catalogue::choix(&tf_ops::catalogue::GENRES_DE_BRUIT, mot)
                    {
                        b.genre = Some(g);
                    } else if let Ok(p) =
                        tf_ops::catalogue::choix(&tf_ops::catalogue::PASSAGES, mot)
                    {
                        b.passage = Some(p);
                    } else {
                        eprintln!(
                            "--bruit : « {mot} » n'est ni un genre (perlin, veines, cellules, \
                             fissures, blanc), ni un passage (net, lineaire, doux), ni un nombre"
                        );
                    }
                }
                b.echelle = nombres.first().copied();
                b.variante = nombres.get(1).copied();
                bruit = Some(b);
            }
            "--ranger" => ranger = args.next(),
            "--zone" => {
                let v: Vec<i32> = args
                    .next()
                    .unwrap_or_default()
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                if v.len() == 4 {
                    zone = Some([
                        v[0].min(v[2]),
                        v[1].min(v[3]),
                        v[0].max(v[2]),
                        v[1].max(v[3]),
                    ]);
                }
            }
            "--rayon" => {
                if let Some(r) = args.next().and_then(|r| r.parse::<u32>().ok()) {
                    rayon = r.min(tf_world::RAYON_MAX);
                }
            }
            "--vues" => {
                vues = args
                    .next()
                    .unwrap_or_default()
                    .split(';')
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(|n| match n.strip_suffix('*') {
                        Some(n) => (n.trim().to_string(), true),
                        None => (n.to_string(), false),
                    })
                    .collect();
            }
            "--notes" => match tf_app::notes::depuis_texte(&args.next().unwrap_or_default()) {
                Ok(n) => notes = Some(n),
                Err(m) => eprintln!("--notes : {m}"),
            },
            "--niveaux" => {
                match tf_app::gestes::Niveaux::depuis_texte(&args.next().unwrap_or_default()) {
                    Ok(n) => niveaux = Some(n),
                    Err(e) => eprintln!("--niveaux : {e}"),
                }
            }
            "--symetrie" => {
                match tf_app::gestes::ReglageSymetrie::depuis_texte(
                    &args.next().unwrap_or_default(),
                ) {
                    Ok(r) => symetrie = Some(r),
                    Err(e) => eprintln!("--symetrie : {e}"),
                }
            }
            "--mesure" => {
                let v: Vec<i32> = args
                    .next()
                    .unwrap_or_default()
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                match v[..] {
                    [ax, ay, az, bx, by, bz] => {
                        mesure = Some(tf_app::gestes::Mesure {
                            a: tf_world::coords::BlockPos::new(ax, ay, az),
                            b: tf_world::coords::BlockPos::new(bx, by, bz),
                            fige: true,
                        })
                    }
                    _ => eprintln!("--mesure attend deux cases : x,y,z x,y,z"),
                }
            }
            "--forme" => {
                let texte = args.next().unwrap_or_default();
                let mut mots = texte.split(|c: char| c == ',' || c.is_whitespace());
                let nom = sans_accent(mots.next().unwrap_or_default());
                let taille = mots.find_map(|m| m.trim().parse::<u32>().ok());
                match tf_app::gestes::GenreDeForme::TOUS
                    .into_iter()
                    .find(|g| sans_accent(g.nom()) == nom)
                {
                    Some(g) => forme = Some((g, taille)),
                    None => eprintln!(
                        "forme inconnue : « {texte} » (sphere, dome, cube, cylindre, cone, \
                         pyramide, tore)"
                    ),
                }
            }
            // Une capture de TERRAIN : ni la sélection de démonstration, ni
            // le quadrillage des chunks par-dessus ce qu'on veut regarder.
            "--sans-selection" => sans_selection = true,
            "--curseur" => {
                let v: Vec<f32> = args
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|s| s.trim().parse().ok())
                    .collect();
                if v.len() == 2 {
                    curseur = Some([v[0], v[1]]);
                }
            }
            "--taille" => {
                if let Some(t) = args.next() {
                    let v: Vec<u32> = t.split('x').filter_map(|s| s.parse().ok()).collect();
                    if v.len() == 2 {
                        larg = v[0].max(64);
                        haut = v[1].max(64);
                    }
                }
            }
            autre => eprintln!("option inconnue ignorée : {autre}"),
        }
    }

    let installations = tf_assets::installations_sous(&tf_assets::dossiers_ou_chercher());
    let racine = match designes.clone().or_else(|| {
        tf_app::accueil::assets_par_defaut(
            &installations,
            monde.as_deref().map(std::path::Path::new),
        )
        .map(|p| p.display().to_string())
    }) {
        Some(r) => r,
        None => fatal(
            2,
            "aucune installation de Minecraft trouvée sur cette machine.\n\n\
             titiforge lit les textures du jeu INSTALLÉ — il ne les embarque pas. \
             Lancer le jeu une fois depuis son launcher (pour Minefield : le \
             dossier %APPDATA%\\.minefield_1_18), puis relancer titiforge ; ou lui \
             désigner des assets : titiforge <dossier ou .zip>.\n\n\
             usage : titiforge [<assets>] [--monde <dossier>] [--zone \"cx0,cz0,cx1,cz1\"]\n\
             \x20       [--rayon <cellules>]\n\
             \x20       titiforge [<assets>] --capture sortie.png [--taille 1400x900]\n\
             \x20                 [--curseur x,y] [--accueil] [--bloc <texte>] [--mode dessin] [--theme graphite]\n\
             \x20                 [--outil composant] [--importer <fichier>] [--plans] [--projet [recherche]]\n\
             \x20                 [--nomenclature]\n\
             \x20                 [--choisir \"<n°> [type=<n°>] [base=<y>] [x=<dx>] [z=<dz>] [case=<n>]\"]\n\
             \x20                 [--ranger <nom>] [--texte <texte>] [--chemin \"[courbe] x,y,z x,y,z …\"]\n\
             \x20                 [--degrade \"[forme] [passage] x,y,z x,y,z\"]\n\
             \x20                 [--bruit \"[genre] [passage] [echelle] [motif]\"]\n\
             \x20                 [--pente \"[forme] [sens] x,y,z x,y,z\"]\n\
             \x20                 [--pot \"[etendue] [portee] [x,y,z cote]\"]\n\
             \x20                 [--tampon \"[tourner] [retourner] [air] [n°]; [plan]; …\"]\n\
             \x20                 [--volume \"<face> <frontiere> [figure] u,v u,v … [couches]\"]\n\
             \x20                 [--trace \"[figure] [cotes=N] [angle=N] x,z …\"]\n\n\
             <assets> : un codex extrait, un pack, ou une INSTALLATION de launcher.\n\
             Le genre se reconnaît au CONTENU — demander de le choisir serait\n\
             demander de connaître nos formats.",
        ),
    };
    // Ce que `level.dat` dit du monde : où l'on joue, et s'il est vide.
    let niveau = monde
        .as_deref()
        .and_then(|m| tf_world::niveau::lire_fichier(std::path::Path::new(m)));
    // **Où ouvrir** : la zone demandée, sinon là où l'on joue.
    let zone = zone.unwrap_or_else(|| tf_app::accueil::zone_d_ouverture(niveau.as_ref()));

    // **La séance** : la copie de travail et l'annulation, rangées à un endroit
    // STABLE pour survivre à la fermeture. Pas pour une capture, qui n'édite
    // rien — et qui ne doit pas prendre le verrou d'une fenêtre ouverte.
    let seance = match (&monde, &capture) {
        (Some(dir), None) => Some(ouvrir_seance(dir)),
        _ => None,
    };
    let ouvert = match (&seance, &monde) {
        (Some((s, _, _)), Some(dir)) => scene::Ouvert::sur_staging(&racine, s.staging(), dir, zone),
        _ => scene::Ouvert::ouvrir(&racine, monde.as_deref(), zone),
    };
    let ouvert = match ouvert {
        Ok(o) => o,
        Err(e) => {
            // La séance vient de s'ouvrir sur un monde qu'on ne montrera pas :
            // la refermer, sinon son dossier reste — vide, mais là.
            if let Some((s, _, _)) = seance {
                let _ = s.fermer();
            }
            fatal(1, &e.to_string());
        }
    };
    println!(
        "scène : {} · {} quads, {} poses, {} faces de fluide{}",
        ouvert.monde.quoi,
        ouvert.monde.quads,
        ouvert.monde.poses,
        ouvert.monde.faces_fluides,
        if ouvert.editable() {
            " · éditable (copie de travail)"
        } else {
            " · fixture, non éditable"
        }
    );

    let message = seance.as_ref().and_then(|(_, _, r)| r.texte());
    if let Some(t) = &message {
        println!("{t}");
    }
    match capture {
        Some(png) => {
            let accueil = montrer_accueil.then(|| {
                let seances = tf_world::session::racine_par_defaut();
                let recents = seances
                    .as_deref()
                    .and_then(tf_app::accueil::fichier_recents)
                    .map(|f| tf_app::accueil::lire_recents(&f))
                    .unwrap_or_default();
                tf_app::accueil::Accueil::explorer(&installations, seances.as_deref(), &recents)
            });
            let mut nuancier = tf_app::nuancier::Nuancier::new(ouvert.assets.noms());
            nuancier.decrire(tf_app::minefield::fiches());
            nuancier.suivre_monde(
                ouvert.rechargements,
                ouvert.monde.etats(),
                ouvert.monde.nb_etats(),
            );
            // Les composants du monde, tels que le fil les publierait.
            let composants = match ouvert.staging.as_deref() {
                Some(st) => match tf_ops::composant::Projet::lire(st) {
                    Ok((_, p)) => tf_app::moteur::Composants {
                        projet: std::sync::Arc::new(p),
                        erreur: None,
                        version: 1,
                    },
                    Err(e) => tf_app::moteur::Composants {
                        erreur: Some(e.to_string()),
                        version: 1,
                        ..Default::default()
                    },
                },
                None => tf_app::moteur::Composants::default(),
            };
            // Les murs et dalles typés, de même.
            let elements = match ouvert.staging.as_deref() {
                Some(st) => match tf_ops::elements::Document::lire(st) {
                    Ok((_, d)) => tf_app::moteur::Elements {
                        doc: std::sync::Arc::new(d),
                        erreur: None,
                        version: 1,
                    },
                    Err(e) => tf_app::moteur::Elements {
                        erreur: Some(e.to_string()),
                        version: 1,
                        ..Default::default()
                    },
                },
                None => tf_app::moteur::Elements::default(),
            };
            // La nomenclature de ce qui est ouvert, par la fonction même que
            // le fil appelle : la capture montre ce que le moteur rendrait.
            let nomenclature = nomenclature.then(|| {
                let Some(st) = ouvert.staging.as_deref() else {
                    fatal(
                        2,
                        "--nomenclature : il faut un monde (--monde) — la fixture n'a pas de \
                         save derrière elle",
                    );
                };
                let (a, b) = ouvert
                    .monde
                    .bornes_d_ouverture()
                    .unwrap_or((ouvert.monde.min, ouvert.monde.max));
                let sel = tf_world::BBox::new(
                    tf_world::coords::BlockPos::new(
                        a[0].floor() as i32,
                        a[1].floor() as i32,
                        a[2].floor() as i32,
                    ),
                    tf_world::coords::BlockPos::new(
                        b[0].ceil() as i32 - 1,
                        b[1].ceil() as i32 - 1,
                        b[2].ceil() as i32 - 1,
                    ),
                );
                let mut interner = tf_anvil::Interner::new();
                match tf_ops::recensement::recenser(
                    st,
                    &tf_world::Dimension::Overworld,
                    &sel,
                    &tf_ops::Forme::Boite,
                    &mut interner,
                ) {
                    Ok(r) => (
                        sel,
                        tf_app::moteur::Releve::depuis("la sélection".into(), r, None),
                    ),
                    Err(e) => fatal(1, &format!("--nomenclature : {e}")),
                }
            });
            capturer(
                &ouvert.monde,
                &png,
                (larg, haut),
                mode,
                ouvert.editable(),
                AMontrer {
                    accueil,
                    nuancier,
                    familles: ouvert.assets.familles(),
                    regles: ouvert.assets.regles_en_fond(),
                    couleurs: ouvert.assets.couleurs(),
                    vignettes: ouvert.assets.vignettes(),
                    proprietes: ouvert.assets.proprietes(),
                    favoris,
                    palettes: palettes_tapees,
                    fenetres,
                    vues_de_plus,
                    recherche_catalogue,
                    rayon: rayon_tape,
                    bloc: bloc_tape,
                    operation,
                    params: params_tapes,
                    outil,
                    composants,
                    elements,
                    presse: a_importer.map(|f| presse_de(&f)),
                    curseur,
                    sans_selection,
                    niveau,
                    theme,
                    vue,
                    mesure,
                    symetrie,
                    vues,
                    notes,
                    niveaux,
                    forme,
                    plans,
                    projet,
                    nomenclature,
                    choisir,
                    ranger,
                    texte,
                    chemin,
                    volume,
                    trace,
                    degrade,
                    pente,
                    pot,
                    tampon,
                    bruit,
                    gamme,
                },
            )
        }
        None => {
            let depart = tf_app::accueil::Depart {
                assets: racine.clone(),
                assets_designes: designes.is_some(),
                installations,
                seances: tf_world::session::racine_par_defaut(),
                message,
                // Aucun monde demandé : la fenêtre s'ouvre sur l'accueil.
                accueil: monde.is_none(),
            };
            fenetre(
                ouvert,
                seance.map(|(s, j, _)| (s, j)),
                depart,
                larg,
                haut,
                rayon,
            )
        }
    }
}

/// Ouvre la séance d'une save, ou dit pourquoi on ne peut pas — deux fenêtres
/// sur le même monde, une save introuvable.
fn ouvrir_seance(dir: &str) -> (tf_world::Seance, tf_world::Journal, tf_world::Reprise) {
    let Some(racine) = tf_world::session::racine_par_defaut() else {
        fatal(
            1,
            "aucun dossier où ranger la séance (ni LOCALAPPDATA, ni HOME) — définir \
             TITIFORGE_SEANCES",
        );
    };
    match tf_world::Seance::ouvrir(&racine, std::path::Path::new(dir)) {
        Ok(s) => s,
        Err(e) => fatal(1, &e.to_string()),
    }
}

/// Ce que la capture montre en plus de la scène : l'accueil, le sélecteur de
/// blocs ouvert sur un texte, la fiche d'un outil, les composants du monde,
/// un fichier dans le presse-papiers.
struct AMontrer {
    accueil: Option<tf_app::accueil::Accueil>,
    nuancier: tf_app::nuancier::Nuancier,
    familles: tf_app::etat::Familles,
    /// Les règles du pack, dérivées en fond — la fiche d'une opération qui
    /// a besoin du pack les ATTEND, comme le moteur les attendrait.
    regles: tf_app::regles::Regles,
    /// La couleur des blocs du pack — l'assistant de dégradé la lit.
    couleurs: std::sync::Arc<tf_assets::couleur::Couleurs>,
    /// L'icône des blocs du pack — la barre de blocs et le sélecteur.
    vignettes: tf_app::vignettes::Vignettes,
    /// Les propriétés d'état que le pack déclare — la fenêtre « Bloc actif ».
    proprietes: std::sync::Arc<tf_app::palettes::Proprietes>,
    /// Des favoris posés, des palettes nommées.
    favoris: Vec<String>,
    palettes: Vec<(String, Vec<String>)>,
    /// Des fenêtres à mettre devant les autres onglets de leur feuille.
    fenetres: Vec<tf_app::disposition::Fenetre>,
    /// Des vues de plus, et ce qu'elles montrent (`plan`, `elevation`, `3d`).
    vues_de_plus: Vec<String>,
    /// Ce qu'on cherche dans le catalogue, et son rayon tapé.
    recherche_catalogue: Option<String>,
    rayon: Option<String>,
    bloc: Option<String>,
    /// L'opération dont la fiche s'affiche, et ce qu'on a tapé dans ses
    /// champs de bloc.
    operation: Option<String>,
    params: Vec<(String, String)>,
    outil: Option<tf_app::etat::Outil>,
    composants: tf_app::moteur::Composants,
    elements: tf_app::moteur::Elements,
    presse: Option<tf_app::moteur::PressePapiers>,
    /// Le curseur, en pixels ; `None` = le centre de l'image.
    curseur: Option<[f32; 2]>,
    /// Ni sélection de démonstration, ni quadrillage.
    sans_selection: bool,
    /// Ce que `level.dat` dit du monde : un monde vide allume le plan de
    /// référence, comme dans la fenêtre.
    niveau: Option<tf_world::niveau::Niveau>,
    /// Le thème de l'interface.
    theme: tf_app::habit::Theme,
    /// Le vol, le plan, ou le vol coupé au niveau.
    vue: VueDeCapture,
    /// Une mesure du mètre, figée.
    mesure: Option<tf_app::gestes::Mesure>,
    /// La symétrie réglée.
    symetrie: Option<tf_app::gestes::ReglageSymetrie>,
    /// Des vues enregistrées en plus de la principale : nom, épinglée.
    vues: Vec<(String, bool)>,
    /// Des notes posées dans le monde.
    notes: Option<tf_app::notes::Notes>,
    /// Des niveaux nommés, et celui où l'on bâtit s'il est désigné.
    niveaux: Option<(tf_app::gestes::Niveaux, Option<usize>)>,
    /// La forme de l'outil Forme, et sa taille liée.
    forme: Option<(tf_app::gestes::GenreDeForme, Option<u32>)>,
    /// La bibliothèque dépliée.
    plans: bool,
    /// Le navigateur de projet déplié, sur cette recherche.
    projet: Option<String>,
    /// La nomenclature reçue, et la sélection qu'elle recense.
    nomenclature: Option<(tf_world::BBox, tf_app::moteur::Releve)>,
    /// L'élément choisi, et ses champs en attente (`--choisir`).
    choisir: Option<String>,
    /// Le rangement ouvert (Ctrl+P), sur ce nom.
    ranger: Option<String>,
    /// L'outil Texte en main, sur ce texte.
    texte: Option<String>,
    /// L'outil Chemin en main : sa courbe, s'il en a une, et ses nœuds.
    chemin: Option<(
        Option<tf_app::chemin::Courbe>,
        Vec<tf_world::coords::BlockPos>,
    )>,
    /// Le volume en main : sa face, ses points, et ses couches s'il est
    /// fermé — tracé par une figure, s'il en nomme une.
    volume: Option<VolumeTape>,
    /// Le tracé en cours d'un mur, d'une dalle ou d'un toit : ses points
    /// posés, son mode et ses côtés.
    trace: Option<(Vec<[i32; 2]>, TraceTape)>,
    /// Le peintre en dégradé en main, sur ces deux points.
    degrade: Option<DegradeTape>,
    pente: Option<PenteTape>,
    /// Le pot de peinture en main, et la fuite qu'il montre.
    pot: Option<PotTape>,
    /// Le tampon en main, ainsi réglé.
    tampon: Option<TamponTape>,
    /// Le peintre à bruit en main, ainsi réglé.
    bruit: Option<BruitTape>,
    /// La rangée de l'assistant de dégradé.
    gamme: Option<tf_app::gamme::Gamme>,
}

/// Un dégradé tel qu'on le TAPE après `--degrade` : les mots sont déjà
/// ceux du catalogue (`catalogue::choix`), accents compris.
/// Le volume tapé en capture : sa face, ses points, ses couches, sa figure.
type VolumeTape = (
    tf_app::volume::PlanDeVolume,
    Vec<[i32; 2]>,
    Option<i32>,
    TraceTape,
);

/// Le mode d'une figure tapé en capture, ses côtés et son angle :
/// `cercle`, `polygone cotes=6`, `arc angle=90`…
#[derive(Default)]
struct TraceTape {
    mode: Option<tf_app::gestes::ModeDeTrace>,
    cotes: Option<u32>,
    angle: Option<u32>,
}

impl TraceTape {
    /// Lit un mot s'il est à elle : un mode (sans accent), `cotes=N` ou
    /// `angle=N`.
    fn lire(&mut self, mot: &str) -> bool {
        if let Some(n) = mot.strip_prefix("cotes=").and_then(|n| n.parse().ok()) {
            self.cotes = Some(n);
            return true;
        }
        if let Some(n) = mot.strip_prefix("angle=").and_then(|n| n.parse().ok()) {
            self.angle = Some(n);
            return true;
        }
        let m = tf_app::gestes::ModeDeTrace::TOUS
            .into_iter()
            .find(|m| sans_accent(m.nom()) == sans_accent(mot));
        self.mode = m.or(self.mode);
        m.is_some()
    }

    fn appliquer(&self, etat: &mut tf_app::etat::Etat) {
        if let Some(m) = self.mode {
            etat.mode_de_trace = m;
        }
        if let Some(n) = self.cotes {
            etat.cotes_du_polygone = n;
        }
        if let Some(n) = self.angle {
            etat.angle_de_l_arc = n;
        }
    }
}

#[derive(Default)]
struct DegradeTape {
    forme: Option<&'static str>,
    passage: Option<&'static str>,
    points: [tf_world::coords::BlockPos; 2],
}

/// Une pente telle qu'on la TAPE après `--pente` : les mots sont déjà ceux
/// du catalogue (`catalogue::choix`), accents compris.
#[derive(Default)]
struct PenteTape {
    forme: Option<&'static str>,
    sens: Option<&'static str>,
    points: [tf_world::coords::BlockPos; 2],
}

/// Un pot tel qu'on le TAPE après `--pot` : l'étendue déjà lue par le mot du
/// catalogue, la portée telle quelle — la fiche la serre comme une saisie.
#[derive(Default)]
struct PotTape {
    etendue: Option<tf_ops::remplissage::Etendue>,
    portee: Option<u32>,
    fuite: Option<tf_ops::remplissage::Sortie>,
}

/// Un tampon tel qu'on le TAPE après `--tampon` : ses réglages, et ses plans
/// déjà lus — leur taille, ou ce qui l'empêche, que la fiche montrera.
#[derive(Default)]
struct TamponTape {
    tourner: bool,
    retourner: bool,
    avec_air: bool,
    tirage: u32,
    plans: Vec<tf_app::moteur::PlanLu>,
}

/// Une case tapée d'un seul mot, « x,y,z ». `None` pour tout autre mot.
fn point(mot: &str) -> Option<tf_world::coords::BlockPos> {
    let v: Vec<i32> = mot
        .split(',')
        .map(|s| s.trim().parse().ok())
        .collect::<Option<_>>()?;
    match v[..] {
        [x, y, z] => Some(tf_world::coords::BlockPos::new(x, y, z)),
        _ => None,
    }
}

/// Un bruit tel qu'on le TAPE après `--bruit` : les mots sont déjà ceux du
/// catalogue ; les nombres passent tels quels, et le normaliseur du
/// catalogue les ramènera dans les bornes, comme n'importe quelle saisie.
#[derive(Default)]
struct BruitTape {
    genre: Option<&'static str>,
    passage: Option<&'static str>,
    echelle: Option<i64>,
    variante: Option<i64>,
}

/// Un nom d'outil tel qu'on le TAPE : en minuscules et sans accent —
/// « metre » pour « Mètre », « detacher » pour « Détacher ». Un shell tape
/// mal un accent, et un clavier étranger pas du tout.
fn sans_accent(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            autre => autre,
        })
        .collect()
}

/// Ce que la capture regarde.
#[derive(Debug, Clone, Copy, PartialEq)]
enum VueDeCapture {
    Vol,
    Plan,
    Coupe,
    /// L'élévation, sa coupe poussée de tant de blocs.
    Elevation(f32),
    /// L'orbite autour du point visé, tournée de tant de degrés, approchée
    /// de tant de crans.
    Orbite(f32, f32),
    /// La couche montée de tant de blocs (négatif : descendue).
    Couche(i32),
}

/// Le presse-papiers qu'un fichier donnerait — lu par le MÊME lecteur que le
/// moteur, pour que la capture montre ce que la fenêtre montrerait.
/// **`--choisir`** : l'élément n° … devient le choisi, son outil en main, et
/// les champs tapés ATTENDENT — la capture montre la fiche « modifié » et la
/// boîte d'arrivée en ambre. Ce qui ne se lit pas est refusé en le nommant.
fn choisir_pour_la_capture(etat: &mut tf_app::etat::Etat, texte: &str) -> Result<(), String> {
    let mut mots = texte.split_whitespace();
    let id: u64 = mots
        .next()
        .ok_or("il faut le numéro de l'élément")?
        .parse()
        .map_err(|_| "le premier mot est le numéro de l'élément")?;
    if !etat.choisir_element(id) {
        return Err(etat.message.clone());
    }
    let c = etat
        .element_choisi
        .as_ref()
        .map(|ch| ch.categorie())
        .ok_or("rien de choisi")?;
    etat.choisir_outil(tf_app::etat::Etat::outil_de(c));
    let mut decalage = [0, 0];
    for m in mots {
        let (cle, v) = m
            .split_once('=')
            .ok_or_else(|| format!("« {m} » : il faut cle=valeur"))?;
        let n: i64 = v
            .parse()
            .map_err(|_| format!("« {m} » : « {v} » n'est pas un nombre"))?;
        let ch = etat.element_choisi.as_mut().ok_or("rien de choisi")?;
        let i32_ = |n: i64| i32::try_from(n).map_err(|_| format!("« {m} » : hors des bornes"));
        match cle {
            "type" => ch.type_id = n as u64,
            "base" | "dessus" if ch.hauteur().is_none() => {
                return Err(format!(
                    "« {m} » : une ouverture n'a pas de hauteur à elle — son mur la porte"
                ))
            }
            "base" | "dessus" => ch.regler_hauteur(i32_(n)?),
            "x" => decalage[0] = i32_(n)?,
            "z" => decalage[1] = i32_(n)?,
            "case" => match &mut ch.implantation {
                tf_ops::elements::Implantation::Ouverture { debut, .. } => {
                    *debut = u32::try_from(n).map_err(|_| format!("« {m} » : hors des bornes"))?
                }
                _ => return Err(format!("« {m} » : seule une ouverture a une case")),
            },
            _ => return Err(format!("« {cle} » : type, base, x, z ou case")),
        }
    }
    if decalage != [0, 0] {
        let ch = etat.element_choisi.as_mut().ok_or("rien de choisi")?;
        ch.decaler(decalage)?;
    }
    Ok(())
}

fn presse_de(fichier: &str) -> tf_app::moteur::PressePapiers {
    let octets = std::fs::read(fichier).unwrap_or_else(|e| fatal(1, &format!("{fichier} : {e}")));
    let lu = tf_formats::lire(&octets, &mut tf_anvil::Interner::new())
        .unwrap_or_else(|e| fatal(1, &format!("{fichier} : {e}")));
    println!("presse-papiers : {} · {:?}", lu.lecture, lu.presse.taille);
    tf_app::moteur::PressePapiers {
        taille: Some(lu.presse.taille),
        ancre: lu.presse.ancre,
        source: std::path::Path::new(fichier)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        data_version: lu.data_version,
        remarques: lu.remarques.iter().map(|r| r.to_string()).collect(),
        version: 1,
    }
}

/// Une image de l'interface, sans écran.
fn capturer(
    m: &scene::Monde,
    sortie: &str,
    (larg, haut): (u32, u32),
    mode: tf_render::controles::Mode,
    editable: bool,
    montrer: AMontrer,
) {
    let AMontrer {
        accueil,
        nuancier,
        familles,
        regles,
        bloc,
        operation,
        params,
        outil,
        composants,
        elements,
        presse,
        curseur,
        sans_selection,
        niveau,
        theme,
        vue,
        mesure,
        symetrie,
        vues,
        notes,
        niveaux,
        forme,
        plans,
        projet,
        nomenclature,
        choisir,
        ranger,
        texte,
        chemin,
        volume,
        trace,
        degrade,
        pente,
        pot,
        tampon,
        bruit,
        gamme,
        couleurs,
        vignettes,
        proprietes,
        favoris,
        palettes,
        fenetres,
        vues_de_plus,
        recherche_catalogue,
        rayon,
    } = montrer;
    let app = match Appareil::ouvrir() {
        Ok(a) => a,
        Err(e) => fatal(1, &format!("pas d'adaptateur graphique : {e}")),
    };
    println!("adaptateur : {}", app.decrire());
    let aspect = larg as f32 / haut as f32;
    let mut etat = Etat::cadre(m.min, m.max, aspect);
    // La capture montre la coque telle que WINDOWS la donne — la cible —,
    // boutons « Parcourir… » compris, sur quelque machine qu'on la prenne.
    etat.dialogues_natifs = true;
    // La bibliothèque de la machine — `TITIFORGE_PLANS` la déplace, ce qui
    // permet de capturer une bibliothèque de démonstration.
    etat.plans.racine = tf_app::bibliotheque::racine_par_defaut();
    etat.relire_plans();
    // Le plan de référence d'un monde vide, et le cadrage de ce plan quand il
    // n'y a rien d'autre à cadrer — ce que la fenêtre fait en ouvrant.
    etat.regler_pour_le_monde(niveau.as_ref());
    etat.habit = theme;
    // Le nom que la barre du haut montre, comme la fenêtre le tient de
    // `situer_echanges`.
    etat.nom_du_monde = niveau.as_ref().and_then(|n| n.nom.clone());
    let cadre = tf_app::etat::cadre_du_vide(
        m.bornes_d_ouverture(),
        etat.plan.hauteur(),
        niveau.as_ref().and_then(|n| n.ou_regarder()),
    );
    let (min, max) = cadre.unwrap_or((m.min, m.max));
    // La capture dit la VÉRITÉ de ce qui est ouvert : une image qui montrerait
    // des boutons actifs sur une fixture non éditable serait une image fausse.
    etat.editable = editable;
    etat.choisir_mode(mode);
    // **Les fenêtres se rangent d'abord** — deux passes : la vue n'a pas le
    // rapport d'image de la capture entière, et c'est le SIEN qui cadre, qui
    // vise et qui rend. Le même contexte sert jusqu'à la dernière passe :
    // l'arbre des fenêtres et ses tailles s'y souviennent d'une passe à
    // l'autre, comme dans la fenêtre.
    let ctx = contexte_de_capture(&etat);
    let mut sorties = vec![
        passe_d_interface(&ctx, &mut etat, larg, haut),
        passe_d_interface(&ctx, &mut etat, larg, haut),
    ];
    let zone = zone_de_la_vue(&etat, larg, haut);
    let aspect = zone.largeur as f32 / zone.hauteur.max(1) as f32;
    println!(
        "vue : {} × {} à ({}, {})",
        zone.largeur, zone.hauteur, zone.x, zone.y
    );
    etat.cadrer(min, max, aspect);
    // Une sélection de démonstration : l'interface n'a rien à montrer sans
    // elle, et un panneau vide ne dit pas ce qu'il saurait dire. Posée en
    // SAILLIE au-dessus du build, parce qu'un contour noyé dans trois cents
    // segments de quadrillage ne se distingue pas — ce qui est un défaut de
    // la démonstration, pas du calque.
    //
    // Les coordonnées se DÉRIVENT des bornes réelles, jamais devinées : la
    // première écriture posait la sélection à y = 64 alors que la fixture vit
    // autour de y = −10. Les douze segments étaient bien émis, et hors champ —
    // une absence qui ne se voit pas, une fois de plus.
    let demo = tf_world::coords::BlockPos::new;
    let c = |k: usize| ((min[k] + max[k]) * 0.5) as i32;
    let quart = |k: usize| (((max[k] - min[k]) * 0.25) as i32).max(1);
    etat.selection.poser_coin1(demo(
        c(0) - quart(0),
        max[1] as i32 - 2 * quart(1),
        c(2) - quart(2),
    ));
    etat.selection.poser_coin2(demo(
        c(0) + quart(0),
        max[1] as i32 + quart(1),
        c(2) + quart(2),
    ));
    etat.quadrillage.chunks = Some(1);
    etat.quadrillage.mca = Some(0);
    if sans_selection {
        etat.selection = tf_world::selection::Selection::nouvelle();
        etat.quadrillage.chunks = None;
        etat.quadrillage.mca = None;
    }
    if let Some(a) = accueil {
        etat.accueil = a;
        etat.accueil.ouvert = true;
    }
    etat.nuancier = nuancier;
    etat.familles = familles;
    etat.regles = regles;
    etat.poser_couleurs(couleurs);
    // Une capture montre ce que la fenêtre montrera une fois les icônes
    // dessinées : elle les ATTEND, la fenêtre non.
    vignettes.attendre();
    etat.vignettes = vignettes;
    etat.proprietes = proprietes;
    for f in &favoris {
        etat.palettes.basculer_favori(f);
    }
    for (nom, blocs) in &palettes {
        match etat.palettes.nouvelle(nom) {
            Ok(i) => {
                for b in blocs {
                    etat.palettes.ajouter(i, b);
                }
            }
            Err(m) => eprintln!("palette « {nom} » : {m}"),
        }
    }
    if let Some(op) = operation {
        if etat.atelier.choisir(&op) {
            // Une capture montre la fiche telle qu'elle sera une fois le
            // pack lu : elle attend les règles, la fenêtre non.
            if etat.atelier.descripteur().cout.pack {
                let _ = etat.regles.table();
            }
            for (k, v) in &params {
                use tf_ops::catalogue::Saisie;
                use tf_ops::catalogue::Valeur;
                match etat.atelier.descripteur().param(k).map(|p| p.saisie) {
                    Some(Saisie::Bloc | Saisie::Biome | Saisie::Choix(_)) => {
                        etat.atelier.params.poser(k, Valeur::texte(v));
                    }
                    // Serré aux bornes du descripteur, comme le champ le
                    // serrerait.
                    Some(Saisie::Entier { min, max }) => match v.parse::<i64>() {
                        Ok(n) => {
                            etat.atelier
                                .params
                                .poser(k, Valeur::Entier(n.clamp(min, max)));
                        }
                        Err(_) => eprintln!("--param {k} : un nombre entier"),
                    },
                    // « x,y,z » : la virgule OU l'espace, comme `--mesure`.
                    Some(Saisie::Point | Saisie::Vecteur) => {
                        let n: Vec<i32> = v
                            .split(|c: char| c == ',' || c.is_whitespace())
                            .filter_map(|s| s.trim().parse().ok())
                            .collect();
                        match n[..] {
                            [x, y, z] => {
                                etat.atelier.params.poser(k, Valeur::Vecteur([x, y, z]));
                            }
                            _ => eprintln!("--param {k} : trois nombres, x,y,z"),
                        }
                    }
                    // Un mélange, comme la ligne de commande l'écrit :
                    // « 3:stone,1:diorite » — par le lecteur du MOTEUR.
                    Some(Saisie::Melange | Saisie::Bandes) => {
                        match tf_ops::catalogue::lire_melange(v) {
                            Ok(m) => {
                                etat.atelier.params.poser(k, Valeur::Melange(m));
                            }
                            Err(e) => eprintln!("--param {k} : {e}"),
                        }
                    }
                    // Un tracé, comme il s'affiche : « 0,0 20,0 fermé »…
                    Some(Saisie::Directrice) => match tf_ops::suivre::Directrice::lire(v) {
                        Ok(d) => {
                            etat.atelier.params.poser(k, Valeur::Directrice(d));
                        }
                        Err(e) => eprintln!("--param {k} : {e}"),
                    },
                    _ => eprintln!(
                        "--param {k} : seuls les blocs, biomes, choix, nombres, points, \
                         mélanges et tracés se tapent ici"
                    ),
                }
            }
        } else {
            eprintln!("opération inconnue : « {op} »");
        }
    }
    let outil_demande = outil.is_some();
    if let Some(o) = outil {
        etat.choisir_outil(o);
    }
    etat.metre = mesure;
    if let Some((n, actif)) = niveaux {
        etat.niveaux = n;
        if let Some(i) = actif {
            etat.activer_niveau(i);
        }
    }
    for (nom, epinglee) in vues {
        etat.nouvelle_vue();
        let i = etat.vues.active();
        if let Err(m) = etat.vues.renommer(i, &nom) {
            eprintln!("--vues : {m}");
        }
        if epinglee {
            etat.epingler_vue(i);
        }
    }
    if let Some(n) = notes {
        etat.notes = n;
        if !outil_demande {
            etat.choisir_outil(tf_app::etat::Outil::Note);
        }
    }
    if let Some(r) = symetrie {
        etat.symetrie = r;
        if !outil_demande {
            etat.choisir_outil(tf_app::etat::Outil::Symetrie);
        }
    }
    if let Some(t) = texte {
        etat.choisir_outil(tf_app::etat::Outil::Texte);
        etat.reglage_texte.texte = t.replace("\\n", "\n");
    }
    if let Some((plan, points, couches, figure_du_volume)) = volume {
        etat.choisir_outil(tf_app::etat::Outil::Volume);
        etat.volume_en_main.plan = Some(plan);
        figure_du_volume.appliquer(&mut etat);
        let figure = !etat.mode_de_trace.par_points();
        match (figure, &points[..]) {
            // Une figure : son premier point, puis le second par le chemin
            // du CLIC — celui qui la ferme à la main.
            (true, &[a, b, ..]) => {
                etat.polyligne.points = vec![a];
                etat.vise.pour_le_volume = Some((b, plan));
                etat.cliquer_volume();
            }
            _ => {
                etat.polyligne.points = points;
                // Fermée par le chemin d'Entrée, comme à la main.
                if couches.is_some() {
                    etat.agir(tf_app::gestes::Action::Finir);
                }
            }
        }
        // Puis tirée.
        if let (Some(n), Some(x)) = (couches, &mut etat.volume_en_main.poussee) {
            x.couches = n;
            etat.message = etat.texte_du_volume().unwrap_or_default();
        }
    }
    if let Some((points, t)) = trace {
        let o = outil
            .filter(|o| o.trace())
            .unwrap_or(tf_app::etat::Outil::Mur);
        etat.choisir_outil(o);
        t.appliquer(&mut etat);
        etat.polyligne.points = points;
    }
    if let Some((courbe, noeuds)) = chemin {
        etat.choisir_outil(tf_app::etat::Outil::Chemin);
        if let Some(c) = courbe {
            etat.reglage_chemin.courbe = c;
        }
        etat.noeuds_chemin = noeuds;
    }
    if let Some(d) = degrade {
        use tf_ops::catalogue::Valeur;
        etat.choisir_outil(tf_app::etat::Outil::Degrade);
        if let Some(f) = d.forme {
            etat.degrade.params.poser("forme", Valeur::texte(f));
        }
        if let Some(p) = d.passage {
            etat.degrade.params.poser("passage", Valeur::texte(p));
        }
        let [a, b] = d.points;
        etat.degrade.depart = Some(a);
        etat.degrade.arrivee = Some(b);
        etat.degrade.tenue = true;
    }
    if let Some(d) = pente {
        use tf_ops::catalogue::Valeur;
        etat.choisir_outil(tf_app::etat::Outil::Pente);
        if let Some(f) = d.forme {
            etat.pente.params.poser("forme", Valeur::texte(f));
        }
        if let Some(s) = d.sens {
            etat.pente.params.poser("sens", Valeur::texte(s));
        }
        let [a, b] = d.points;
        etat.pente.depart = Some(a);
        etat.pente.arrivee = Some(b);
        etat.pente.tenue = true;
    }
    if let Some(p) = pot {
        etat.choisir_outil(tf_app::etat::Outil::PotDePeinture);
        if let Some(x) = p.etendue {
            etat.reglage_remplissage.etendue = x;
        }
        if let Some(n) = p.portee {
            etat.reglage_remplissage.portee = n.clamp(1, tf_app::gestes::PORTEE_POT_MAX);
        }
        etat.fuite = p.fuite;
    }
    if let Some(b) = bruit {
        use tf_ops::catalogue::Valeur;
        etat.choisir_outil(tf_app::etat::Outil::Bruit);
        if let Some(g) = b.genre {
            etat.bruit.params.poser("genre", Valeur::texte(g));
        }
        if let Some(p) = b.passage {
            etat.bruit.params.poser("passage", Valeur::texte(p));
        }
        if let Some(e) = b.echelle {
            etat.bruit.params.poser("echelle", Valeur::Entier(e));
        }
        if let Some(v) = b.variante {
            etat.bruit.params.poser("variante", Valeur::Entier(v));
        }
    }
    if let Some(g) = gamme {
        use tf_app::etat::Outil;
        if !matches!(etat.outil_en_main(), Some(Outil::Degrade | Outil::Bruit)) {
            etat.choisir_outil(Outil::Degrade);
        }
        etat.gamme = g;
        etat.montrer_gamme = true;
        // La première case LIBRE est choisie : la capture montre ce qu'on
        // règle d'une case, ses boutons compris.
        let libre = etat
            .gamme
            .cases
            .iter()
            .position(|c| matches!(c, tf_app::gamme::Case::Libre { .. }));
        if let Some(i) = libre {
            etat.choisir_case_de_gamme(i);
        }
    }
    if let Some((g, taille)) = forme {
        etat.choisir_outil(tf_app::etat::Outil::Forme);
        etat.choisir_genre_de_forme(g);
        if let Some(d) = taille {
            etat.reglage_forme.taille = tf_app::gestes::taille_liee(g, d);
        }
    }
    // Le premier composant du monde est choisi : ses instances s'éclairent.
    etat.composant_choisi = composants.projet.definitions.first().map(|d| d.id);
    etat.suivre_composants(composants);
    // Le premier type de mur du monde est en main, comme une coque qui
    // viendrait d'en tracer un.
    let premier = elements.doc.types.first().map(|t| t.id);
    etat.suivre_elements(elements);
    if let Some(id) = premier {
        etat.choisir_type(id);
    }
    if let Some(p) = presse {
        etat.suivre_presse(p);
    }
    // Après le presse-papiers : le tampon en main le prend pour source, et ses
    // plans tapés doivent avoir le dernier mot.
    if let Some(t) = tampon {
        etat.choisir_outil(tf_app::etat::Outil::Tampon);
        let r = &mut etat.reglage_tampon;
        r.tourner = t.tourner;
        r.retourner = t.retourner;
        r.avec_air = t.avec_air;
        r.tirage = t.tirage;
        for (chemin, _) in &t.plans {
            let nom = chemin
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Err(m) = r.ajouter(chemin.clone(), nom) {
                eprintln!("--tampon : {} : {m}", chemin.display());
            }
        }
        if !t.plans.is_empty() {
            r.source = tf_app::tampon::Source::Plans;
        }
        etat.recevoir_plans(t.plans);
    }
    if plans {
        etat.montrer_la_bibliotheque();
    }
    if let Some(r) = projet {
        etat.montrer_le_projet();
        etat.recherche_du_projet = r;
    }
    // La nomenclature arrive comme du fil : demandée pour la sélection,
    // reçue sous le numéro de la demande.
    if let Some((sel, releve)) = nomenclature {
        etat.selection.poser_coin1(sel.min);
        etat.selection.poser_coin2(sel.max);
        if etat.demande_nomenclature_de_la_selection().is_some() {
            let numero = etat.nomenclature.numero;
            etat.recevoir_nomenclature(numero, Ok(releve));
        }
    }
    if let Some(texte) = choisir {
        if let Err(m) = choisir_pour_la_capture(&mut etat, &texte) {
            fatal(2, &format!("--choisir « {texte} » : {m}"));
        }
    }
    if let Some(nom) = ranger {
        etat.agir(tf_app::gestes::Action::RangerPlan);
        if etat.plans.a_ranger.is_some() {
            etat.plans.a_ranger = Some(nom);
        }
    }
    let focus = bloc.map(|t| {
        etat.choisir_outil(tf_app::etat::Outil::Poser);
        etat.bloc_tirage = t;
        egui::Id::new(interface::ID_BLOC_EN_MAIN)
    });

    let cible = Cible::nouvelle(&app, larg, haut);
    let atlas = AtlasGpu::avec_mips(
        &app,
        m.atlas.cote,
        m.atlas.len() as u32,
        &m.atlas.pyramide(),
    );
    let mut sc = Scene::pour(
        &app,
        &m.arene,
        &m.modeles,
        &m.fluides,
        &atlas,
        tf_render::scene::FORMAT,
    );

    // Le plan et l'élévation se cadrent sur ce que le VOL regardait et
    // désignait, comme F5 et F6 dans la fenêtre : c'est la même fonction,
    // pas une copie — et, comme dans la fenêtre, après une visée de vol.
    // Le curseur se lit dans le cadre de la VUE, comme la souris de la
    // fenêtre ; sans `--curseur`, au centre de la vue.
    let ndc = curseur.map_or([0.0, 0.0], |p| {
        tf_render::ndc_du_pixel(
            [p[0] - zone.x as f32, p[1] - zone.y as f32],
            [zone.largeur.max(1), zone.hauteur.max(1)],
        )
    });
    let vol = etat.camera(&modele_camera(m));
    etat.relever_vise(&vol, aspect, Some(ndc), 256.0, &m.solide());
    match vue {
        VueDeCapture::Vol => {}
        VueDeCapture::Plan => etat.basculer_plan(),
        VueDeCapture::Coupe => etat.coupe_3d = true,
        VueDeCapture::Elevation(n) => {
            etat.basculer_elevation();
            etat.pousser_coupe(n);
        }
        VueDeCapture::Orbite(degres, crans) => {
            etat.basculer_orbite();
            etat.tourner_vue(degres.to_radians(), 0.0);
            etat.molette(crans, 1.0, None, larg as f32 / haut.max(1) as f32);
            println!("  {}", etat.message);
        }
        VueDeCapture::Couche(n) => {
            for _ in 0..n.unsigned_abs() {
                etat.changer_couche(n.signum());
            }
            println!("  {}", etat.message);
        }
    }
    // Les vues de plus partent de ce que la principale montre, puis
    // basculent ; la principale redevient l'active — c'est elle qui vise.
    for quoi in &vues_de_plus {
        let Some(id) = etat.ouvrir_une_vue(false) else {
            break;
        };
        etat.activer_vue(id);
        match sans_accent(quoi).as_str() {
            "plan" => etat.basculer_plan(),
            "elevation" => etat.basculer_elevation(),
            _ => {}
        }
        etat.activer_vue(tf_app::disposition::VUE_PRINCIPALE);
    }
    for f in &fenetres {
        let mode = etat.mode;
        etat.disposition.montrer(mode, *f);
    }
    if recherche_catalogue.is_some() || rayon.is_some() {
        let mode = etat.mode;
        etat.disposition
            .montrer(mode, tf_app::disposition::Fenetre::Catalogue);
        etat.recherche_catalogue = recherche_catalogue.unwrap_or_default();
    }
    if let Some(r) = rayon {
        use tf_app::nuancier::Rayon;
        let voulu = sans_accent(&r);
        let trouve = etat
            .nuancier
            .rayons()
            .into_iter()
            .map(|(r, _)| r)
            .find(|x| match x {
                Rayon::Tout => voulu == "tout" || voulu == "tous",
                Rayon::Minecraft => voulu == "minecraft",
                Rayon::Minefield => voulu == "minefield",
                Rayon::Categorie(c) => sans_accent(c) == voulu,
            });
        match trouve {
            Some(x) => etat.rayon_catalogue = x,
            None => eprintln!("rayon inconnu : « {r} »"),
        }
    }
    if !vues_de_plus.is_empty() {
        // La vue principale vient de céder la moitié de sa place : son cadre
        // change, et la visée se lit dans le nouveau.
        sorties.push(passe_d_interface(&ctx, &mut etat, larg, haut));
        sorties.push(passe_d_interface(&ctx, &mut etat, larg, haut));
    }
    let zone = zone_de_la_vue(&etat, larg, haut);
    let aspect = zone.largeur as f32 / zone.hauteur.max(1) as f32;
    let ndc = curseur.map_or([0.0, 0.0], |p| {
        tf_render::ndc_du_pixel(
            [p[0] - zone.x as f32, p[1] - zone.y as f32],
            [zone.largeur.max(1), zone.hauteur.max(1)],
        )
    });
    let camera = etat.camera(&modele_camera(m));
    etat.relever_vise(&camera, aspect, Some(ndc), 256.0, &m.solide());
    etat.nommer_vise(|c| m.etat_en(c.x, c.y, c.z));
    etat.relever_face(m.version(), |c, d, r| m.face(c, d, r.critere, r.limite));

    // **Le même calque que la fenêtre**, par la même fonction : une liste
    // recopiée ici finissait par dessiner autre chose que ce que l'on voit.
    let calque = scene::calque(&etat, &camera, m);
    let couches: Vec<String> = calque
        .couches
        .iter()
        .map(|(nom, n)| format!("{n} {nom}"))
        .collect();
    println!("calque (segments) : {}", couches.join(", "));
    if let Some(c) = etat.vise.case {
        println!("  sous le curseur : {}, {}, {}", c.x, c.y, c.z);
    }
    if let Some(m) = etat.metre {
        println!("  mètre : {} (repère {:?})", m.texte(), etat.repere_metre);
    }
    if etat.outil == tf_app::etat::Outil::Forme {
        if let Some((b, haut)) = etat.placement_de_forme(false) {
            println!(
                "  forme : {} {:?} → {:?} (hauteur le long de {haut:?})",
                etat.reglage_forme.genre.nom(),
                b.min,
                b.max
            );
        }
    }
    if etat.outil == tf_app::etat::Outil::Texte {
        match (etat.raster_texte(), etat.placement_de_texte(false)) {
            (Ok(t), Some(p)) => println!(
                "  texte : {} × {} cases depuis {:?}, droite {:?}, haut {:?}",
                t.raster.largeur, t.raster.hauteur, p.origine, p.droite, p.haut
            ),
            (Err(m), _) => println!("  texte : {m}"),
            (Ok(_), None) => println!("  texte : rien sous le curseur"),
        }
    }
    if etat.outil == tf_app::etat::Outil::Chemin {
        match etat.courbe_du_chemin().as_ref() {
            Ok(c) => println!(
                "  chemin : {} nœud(s) posé(s), {} point(s) d'aperçu, ≈ {:.0} blocs",
                etat.noeuds_chemin.len(),
                c.points.len(),
                c.longueur()
            ),
            Err(m) => println!("  chemin : {m}"),
        }
    }
    if etat.outil == tf_app::etat::Outil::Volume {
        match (etat.volume_en_main.plan, etat.texte_du_volume()) {
            (Some(p), Some(t)) => println!("  volume : face {} · {t}", p.face.nom()),
            (Some(p), None) => println!(
                "  volume : face {}, {} point(s) — ouverte",
                p.face.nom(),
                etat.polyligne.points.len()
            ),
            (None, _) => println!("  volume : aucune face"),
        }
    }
    if let Some(b) = etat.contour_d_arrivee() {
        println!("  arrivée : {:?} → {:?}", b.min, b.max);
    }
    if let Some(v) = calque.premier_sommet("sélection") {
        println!("  premier sommet de sélection : {v:?}");
        println!("  oeil : {:?} · cible : {:?}", camera.oeil, camera.cible);
    }
    sc.poser_lignes(&calque.lignes);

    // ── l'interface : ses dernières passes — un DÉFILEMENT demandé ne se voit
    // qu'à la troisième, parce qu'une zone défilante place son contenu AVANT
    // de lire où on lui a demandé d'aller. Capturer plus tôt donne une image
    // que l'utilisateur ne voit jamais.
    if let Some(id) = focus {
        ctx.memory_mut(|mm| mm.request_focus(id));
    }
    for _ in 0..3 {
        sorties.push(passe_d_interface(&ctx, &mut etat, larg, haut));
    }
    // ── la scène, vue par vue, dans les cadres de la DERNIÈRE passe
    let modele = modele_camera(m);
    let vues: Vec<(tf_render::Zone, tf_render::Camera)> = etat
        .cadres_des_vues
        .iter()
        .filter_map(|(id, c)| Some((zone_de(*c), etat.camera_de(*id, &modele)?)))
        .collect();
    let (pixels, compte) = sc.rendre_zones(&cible, &vues);
    println!(
        "viewport : {} vue(s), {} appels de dessin, {} instances",
        vues.len(),
        compte.appels_de_dessin,
        compte.instances
    );
    // Le CADRE de chaque vue, en points : ce que la disposition laisse à la
    // scène — la mesure que cite la documentation, rejouable.
    for (id, c) in &etat.cadres_des_vues {
        println!(
            "  vue {} « {} » : {:.0} × {:.0} points à ({:.0}, {:.0})",
            id,
            etat.nom_de_vue(*id),
            c[2],
            c[3],
            c[0],
            c[1]
        );
    }

    // ── l'interface par-dessus, dans la MÊME texture
    let pixels = composer_interface(&app, &ctx, sorties, larg, haut, pixels);

    ecrire_png(sortie, larg, haut, &pixels);
    println!("→ {sortie}");
}

/// Le modèle de caméra : champ de vision et plans. Le pilotage ne les connaît
/// pas — il ne décide que d'où l'on est et où l'on regarde.
fn modele_camera(m: &scene::Monde) -> tf_render::Camera {
    let d = (0..3)
        .map(|k| (m.max[k] - m.min[k]).abs())
        .fold(1.0f32, f32::max);
    tf_render::Camera {
        oeil: [0.0; 3],
        cible: [0.0, 0.0, 1.0],
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: d * 16.0 + 512.0,
        ..Default::default()
    }
}

/// Un cadre de l'état en zone de pixels — la capture est à l'échelle 1, et
/// la règle est celle de la fenêtre (`interface::zone_de`).
fn zone_de(c: [f32; 4]) -> tf_render::Zone {
    interface::zone_de(c, 1.0)
}

/// La zone de la vue active, ou l'image entière si aucune passe ne l'a
/// placée.
fn zone_de_la_vue(etat: &Etat, larg: u32, haut: u32) -> tf_render::Zone {
    etat.cadre_de_l_active()
        .map_or(tf_render::Zone::entiere(larg, haut), zone_de)
}

/// **Le contexte egui de la capture** — le MÊME habit que la fenêtre, par la
/// même fonction : une capture habillée autrement serait une image fausse
/// de ce qu'on livre.
fn contexte_de_capture(etat: &Etat) -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(1.0);
    tf_app::habit::installer(&ctx, etat.habit);
    // Aucune animation : la capture ne dessine que quelques images, et tout
    // ce qui apparaît en fondu — une fenêtre, une liste de propositions — y
    // sortait à moitié transparent. Le défilement non plus : une fenêtre qui
    // descend jusqu'à l'assistant de dégradé s'arrêterait à mi-chemin.
    ctx.style_mut(|s| {
        s.animation_time = 0.0;
        s.scroll_animation = egui::style::ScrollAnimation::none();
    });
    ctx
}

/// Une passe de l'interface, à la taille de la capture.
fn passe_d_interface(
    ctx: &egui::Context,
    etat: &mut Etat,
    larg: u32,
    haut: u32,
) -> egui::FullOutput {
    let entree = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(larg as f32, haut as f32),
        )),
        ..Default::default()
    };
    ctx.run(entree, |ctx| interface::dessiner(ctx, etat))
}

/// **Compose egui sur l'image du viewport.** egui rend dans SA propre cible
/// puis on mélange : deux passes dans la même texture demanderaient de
/// partager un format et une profondeur, et le viewport a déjà les siens.
/// Composer en mémoire est plus simple et exactement aussi vérifiable.
fn composer_interface(
    app: &Appareil,
    ctx: &egui::Context,
    sorties: Vec<egui::FullOutput>,
    larg: u32,
    haut: u32,
    fond: Vec<u8>,
) -> Vec<u8> {
    let mut peintre =
        egui_wgpu::Renderer::new(&app.device, tf_render::scene::FORMAT, None, 1, false);
    let mut enc = app
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("egui"),
        });
    // **Les deltas de TOUTES les passes.** L'atlas de polices est créé à la
    // PREMIÈRE image et n'apparaît que dans son delta ; jeter celui-là laisse
    // toutes les images suivantes référencer une texture qui n'a jamais été
    // montée. egui-wgpu ne s'en plaint pas — il ne dessine simplement rien, et
    // l'image reste parfaitement plausible.
    for sortie in &sorties {
        for (id, delta) in &sortie.textures_delta.set {
            peintre.update_texture(&app.device, &app.queue, *id, delta);
        }
    }
    let Some(derniere) = sorties.into_iter().last() else {
        return fond;
    };
    let primitives = ctx.tessellate(derniere.shapes, 1.0);
    let desc = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [larg, haut],
        pixels_per_point: 1.0,
    };
    peintre.update_buffers(&app.device, &app.queue, &mut enc, &primitives, &desc);

    let cible = Cible::nouvelle(app, larg, haut);
    {
        let mut passe = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &cible.couleur,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // TRANSPARENT : ce qui n'est pas de l'interface laisse
                        // voir le viewport dessous.
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            })
            .forget_lifetime();
        peintre.render(&mut passe, &primitives, &desc);
    }
    cible.copier(&mut enc);
    app.queue.submit([enc.finish()]);
    let calque = cible.relire(&app.device);

    // Composition « source par-dessus », en prémultiplié : egui rend déjà ses
    // couleurs prémultipliées par l'alpha, donc `dst = src + dst × (1 − a)`.
    // Le refaire en non prémultiplié borderait chaque texte d'un halo.
    let mut out = fond;
    for (o, c) in out.chunks_exact_mut(4).zip(calque.chunks_exact(4)) {
        let a = c[3] as u32;
        for k in 0..3 {
            o[k] = (c[k] as u32 + (o[k] as u32 * (255 - a)) / 255).min(255) as u8;
        }
        o[3] = 255;
    }
    out
}

fn ecrire_png(chemin: &str, larg: u32, haut: u32, pixels: &[u8]) {
    let f = std::fs::File::create(chemin).expect("le PNG doit pouvoir s'écrire");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), larg, haut);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(pixels).unwrap();
}

/// Ce qui survit à la fermeture : la séance et son journal relu.
type EnSeance = Option<(tf_world::Seance, tf_world::Journal)>;

#[cfg(not(feature = "fenetre"))]
fn fenetre(
    _m: scene::Ouvert,
    _s: EnSeance,
    _d: tf_app::accueil::Depart,
    _l: u32,
    _h: u32,
    _r: u32,
) {
    fatal(2, "compilé sans la fenêtre — utiliser --capture");
}

#[cfg(feature = "fenetre")]
fn fenetre(
    o: scene::Ouvert,
    seance: EnSeance,
    depart: tf_app::accueil::Depart,
    larg: u32,
    haut: u32,
    rayon: u32,
) {
    if let Err(e) = crate::coque::lancer(o, seance, depart, larg, haut, rayon) {
        fatal(1, &e);
    }
}

#[cfg(feature = "fenetre")]
mod coque;

/// **Ce que Windows demande, et rien ailleurs.** Deux appels système, déclarés
/// ici plutôt que tirés d'une dépendance : c'est tout ce qu'il en faut, et la
/// bibliothèque reste `forbid(unsafe_code)`.
mod plateforme {
    #[cfg(windows)]
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Vrai quand rien ne lit la sortie d'erreur : lancée d'un double clic,
    /// la version publiée n'a ni console ni sortie redirigée.
    #[cfg(windows)]
    static SANS_CONSOLE: AtomicBool = AtomicBool::new(false);

    /// **S'accroche à la console du terminal qui lance**, s'il y en a un et
    /// si la sortie n'est pas déjà redirigée. Sans ça, `titiforge --capture`
    /// tapé dans PowerShell n'écrirait rien du tout.
    #[cfg(windows)]
    pub fn preparer() {
        if !win::sortie_d_erreur_valide() && !win::attacher_console() {
            SANS_CONSOLE.store(true, Ordering::Relaxed);
        }
    }

    #[cfg(not(windows))]
    pub fn preparer() {}

    /// **Montre une erreur qui arrête tout** — dans une boîte de dialogue,
    /// et seulement quand personne ne lirait la sortie d'erreur.
    #[cfg(windows)]
    pub fn alerter(texte: &str) {
        if SANS_CONSOLE.load(Ordering::Relaxed) {
            win::boite_d_erreur(texte);
        }
    }

    #[cfg(not(windows))]
    pub fn alerter(_texte: &str) {}

    #[cfg(windows)]
    mod win {
        use std::ffi::c_void;

        /// `(DWORD)-1` : la console du processus PARENT.
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        /// `(DWORD)-12`.
        const STD_ERROR_HANDLE: u32 = (-12i32) as u32;
        const MB_ICONERROR: u32 = 0x0000_0010;
        const MB_SETFOREGROUND: u32 = 0x0001_0000;

        #[allow(non_snake_case)]
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(processus: u32) -> i32;
            fn GetStdHandle(quelle: u32) -> *mut c_void;
        }

        #[allow(non_snake_case)]
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(
                parent: *mut c_void,
                texte: *const u16,
                titre: *const u16,
                genre: u32,
            ) -> i32;
        }

        /// La sortie d'erreur mène-t-elle quelque part ? Une sortie redirigée
        /// vers un fichier est valide sans console — et s'accrocher à celle du
        /// parent ne doit pas la lui voler.
        pub fn sortie_d_erreur_valide() -> bool {
            // SAFETY : `GetStdHandle` n'a pas de précondition ; sans sortie,
            // il rend NULL ou INVALID_HANDLE_VALUE (−1).
            let h = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
            !h.is_null() && h as isize != -1
        }

        pub fn attacher_console() -> bool {
            // SAFETY : `AttachConsole` n'a pas de précondition ; il échoue
            // proprement quand le parent n'a pas de console (un double clic).
            unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
        }

        pub fn boite_d_erreur(texte: &str) {
            let large = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
            let (texte, titre) = (large(texte), large("titiforge"));
            // SAFETY : deux chaînes UTF-16 terminées par un zéro, vivantes
            // pendant tout l'appel ; aucune fenêtre parente.
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    texte.as_ptr(),
                    titre.as_ptr(),
                    MB_ICONERROR | MB_SETFOREGROUND,
                );
            }
        }
    }
}
