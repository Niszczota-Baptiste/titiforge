//! La fenêtre : `winit` + `egui`, et le même rendu que la capture.
//!
//! **La répartition des boutons est fixe** (`tf_render::controles`) : molette
//! enfoncée pour tourner, + Maj pour le panoramique, molette roulée pour
//! avancer. Gauche et droit restent aux outils — donner la caméra au clic
//! droit coûterait l'un des deux coins de WorldEdit.
//!
//! Le piège d'`ExeWorldEdit` — *un outil qui coupe la caméra entière enferme
//! l'utilisateur* — ne peut pas se produire : la caméra a un bouton à elle,
//! qu'aucun outil ne prend.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

use tf_app::accueil::Depart;
use tf_app::etat::{Etat, Outil, Parcourir, Reaction};
use tf_app::gestes::{But, Combinaison, OutilSelection, Touche};
use tf_app::moteur::Moteur;
use tf_app::pilote::{Pilote, CELLULES_PAR_IMAGE};
use tf_app::{interface, scene};
// Un cadre en pixels entiers : la règle de l'interface, partagée avec la
// capture.
use tf_app::interface::zone_de;
use tf_render::{Appareil, AtlasGpu, Scene};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

/// Radians par pixel de souris. Réglé comme Minecraft à sensibilité moyenne :
/// une habitude de jeu ne se rééduque pas, elle se sert.
const SENSIBILITE: f32 = 0.0035;
/// Blocs par cran de molette, en FACTEUR de la distance au regard — un pas
/// fixe est trop lent pour traverser un build et traverse l'objet d'un cran
/// quand on est contre.
const PAS_AVANT: f32 = 2.0;

/// Les bornes de hauteur du monde, telles que la scène les lit.
const HAUTEUR: (i32, i32) = (-64, 319);

/// **Ouvre la fenêtre et la fait vivre**, jusqu'à ce qu'on la ferme.
///
/// Une erreur qui l'empêche de vivre — pas de serveur graphique, pas de
/// carte, une fenêtre refusée — REMONTE au lieu d'être imprimée ici : sous
/// Windows la version publiée n'a pas de console, et c'est `main` qui sait
/// la dire dans une boîte de dialogue. Elle remonte APRÈS la boucle, donc
/// après l'arrêt du fil moteur : la séance est rangée avant qu'on parle.
pub fn lancer(
    ouvert: scene::Ouvert,
    seance: Option<(tf_world::Seance, tf_world::journal::Journal)>,
    depart: Depart,
    larg: u32,
    haut: u32,
    rayon: u32,
) -> Result<(), String> {
    let boucle = match EventLoop::new() {
        Ok(b) => b,
        Err(e) => {
            return Err(format!(
                "pas de serveur graphique ({e}) — utiliser --capture pour une image"
            ));
        }
    };
    boucle.set_control_flow(ControlFlow::Poll);
    // **Le fil moteur démarre AVANT la fenêtre.** S'il ne démarre pas, autant
    // le savoir tout de suite : une coque qui ouvre une fenêtre et découvre
    // ensuite qu'elle ne peut rien éditer aurait menti par omission.
    let chemin = std::path::PathBuf::from(&ouvert.nom);
    let moteur = ouvert.staging.clone().map(|st| match seance {
        // La séance part dans le fil : c'est lui qui écrit, donc lui qui
        // range le journal — et qui la ferme, après sa dernière écriture.
        Some((s, journal)) => Moteur::lancer_en_seance(
            st,
            tf_world::Dimension::Overworld,
            journal,
            Some(chemin),
            Box::new(s),
        ),
        None => Moteur::lancer(
            st,
            tf_world::Dimension::Overworld,
            tf_world::journal::Journal::new(),
            Some(chemin),
        ),
    });
    let pilote = Pilote::pour(
        &ouvert,
        tf_world::Dimension::Overworld,
        tf_world::Niveau::Chunk,
        rayon,
        HAUTEUR,
    );
    // **Les règles de rotation, dérivées dans un fil à elles** pendant que la
    // fenêtre s'ouvre : 629 ms sur le codex, qu'aucune image ne paie. Le
    // moteur ne les attend que le jour où l'on tourne un extrait.
    let regles = ouvert.assets.regles_en_fond();
    if let Some(m) = &moteur {
        m.poser_regles(regles.clone());
    }
    let mut app = Coque {
        ouvert,
        regles,
        moteur,
        depart,
        accueil_vu: false,
        a_ouvrir: None,
        remailler: Vec::new(),
        pilote,
        taille: (larg, haut),
        fenetre: None,
        gpu: None,
        fatale: None,
        dialogue: None,
        vues: None,
        notes: None,
        disposition: None,
        disposition_ecrite: String::new(),
        disposition_vue: std::time::Instant::now(),
        palettes: None,
    };
    if let Err(e) = boucle.run_app(&mut app) {
        return Err(format!("boucle interrompue : {e}"));
    }
    match app.fatale.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

struct Gpu {
    appareil: Appareil,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scene: Scene,
    egui: egui::Context,
    etat_egui: egui_winit::State,
    peintre: egui_wgpu::Renderer,
    profondeur: wgpu::TextureView,
    etat: Etat,
    /// Touches maintenues, pour le vol.
    avance: [bool; 6],
    /// La molette est-elle ENFONCÉE ? C'est elle qui tourne la caméra.
    tourne: bool,
    maj: bool,
    /// Ctrl est-il tenu ? Regardé, jamais supposé : sans lui, « Z » répondrait
    /// aussi à Ctrl+Z.
    ctrl: bool,
    /// Alt est-il tenu ? Alt + clic gauche est la pipette, dans les deux modes.
    alt: bool,
    /// La souris, en pixels de la fenêtre `souris_ici` — celle qui a vu le
    /// dernier mouvement.
    souris: Option<(f64, f64)>,
    souris_ici: Ou,
    /// Gauche et droit enfoncés : tant qu'un bouton l'est, la vue active ne
    /// change pas — un geste commencé dans une vue se finit dans la même.
    enfonces: [bool; 2],
    /// Les vues ouvertes dans une fenêtre du SYSTÈME — un autre écran.
    vitres: Vec<Vitre>,
    /// Les pressions de la molette, pour reconnaître le DOUBLE-CLIC — celui
    /// qui choisit le point autour duquel tourner —, et l'horloge qui les
    /// date.
    double_molette: tf_app::gestes::DoubleClic,
    horloge: std::time::Instant,
    /// L'atlas que la scène a monté : `(rechargements, couches, côté)`.
    /// L'atlas ne change que de trois façons — un rechargement le refait, un
    /// état jamais vu l'ALLONGE, une texture plus grande l'AGRANDIT — et la
    /// clé change avec chacune. Le remonter à chaque arrivée renvoyait toutes
    /// ses couches et ses mips pour trois sections qui n'amenaient aucune
    /// texture.
    atlas_monte: (u32, usize, u32),
}

/// **De quelle fenêtre vient ce qu'on reçoit** : celle de l'application, ou
/// la `k`-ième fenêtre de vue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ou {
    Principale,
    Vitre(usize),
}

/// **Une vue dans une fenêtre du système** : sa fenêtre, sa surface, son
/// egui à elle (une barre à son nom) — le GPU, la scène et l'état sont ceux
/// de l'application.
struct Vitre {
    fenetre: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    profondeur: wgpu::TextureView,
    egui: egui::Context,
    etat_egui: egui_winit::State,
    peintre: egui_wgpu::Renderer,
    /// La vue qu'elle montre.
    vue: u32,
    /// Où la scène s'y voit, en pixels : sous sa barre.
    cadre: [f32; 4],
}

struct Coque {
    ouvert: scene::Ouvert,
    /// Les règles de rotation des assets en service. Rederivées seulement
    /// quand un monde d'une autre installation change les assets.
    regles: tf_app::regles::Regles,
    /// `None` pour la fixture : elle n'a pas de save derrière elle.
    ///
    /// **Déclaré APRÈS `ouvert`, et c'est voulu** : les champs tombent dans
    /// l'ordre, et l'arrêt du moteur ferme la séance — qui relit la copie de
    /// travail pour savoir si elle doit survivre. Le fil doit donc s'arrêter
    /// en dernier.
    moteur: Option<Moteur>,
    depart: Depart,
    /// L'accueil était-il ouvert à l'image d'avant ? S'il vient de s'ouvrir,
    /// on regarde de nouveau la machine : une partie jouée depuis a pu créer
    /// une save.
    accueil_vu: bool,
    /// Le monde que l'accueil vient de choisir, ouvert quand la boucle rend
    /// la main — pas au milieu d'une image qui tient la fenêtre.
    a_ouvrir: Option<std::path::PathBuf>,
    /// Ce qui a changé, en coordonnées MONDE, chunk par chunk. Vide = rien à
    /// remailler.
    ///
    /// Des ZONES et non un drapeau : c'est ce qui rend le remaillage
    /// incrémental. Et des zones plutôt que leur union : deux éditions
    /// éloignées arrivées dans la même image, ou les deux bouts d'un
    /// `//move`, feraient remailler tout ce qui est entre elles. Plusieurs
    /// réponses s'ACCUMULENT, et on remaille une fois.
    remailler: Vec<tf_world::BBox>,
    /// Caméra → demande → fil → scène. Vit dans la bibliothèque, pour qu'un
    /// test puisse faire voler une caméra sans serveur graphique.
    pilote: Pilote,
    taille: (u32, u32),
    fenetre: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    /// Ce qui a empêché la fenêtre de vivre — dit par `main`, après la
    /// boucle, jamais imprimé ici (`lancer`).
    fatale: Option<String>,
    /// La boîte de dialogue ouverte, UNE à la fois : elle vit dans son fil,
    /// et sa réponse arrive ici.
    dialogue: Option<Receiver<(Parcourir, Option<std::path::PathBuf>)>>,
    /// Le fichier des vues enregistrées du monde ouvert (`vues::fichier_de`) ;
    /// `None` pour la fixture, qui n'a pas de save — ses vues vivent le temps
    /// de la fenêtre.
    vues: Option<std::path::PathBuf>,
    /// Le fichier des notes du monde ouvert (`notes::fichier_de`), sous les
    /// mêmes règles : `None` pour la fixture, ou s'il n'a pas pu se lire.
    notes: Option<std::path::PathBuf>,
    /// Le fichier de la disposition des fenêtres — `None` s'il n'a pas pu se
    /// lire : on n'écrit pas par-dessus ce qu'on n'a pas lu.
    disposition: Option<std::path::PathBuf>,
    /// Ce qu'on y a écrit en dernier, et quand on a regardé : la disposition
    /// se compare une fois par seconde, jamais à chaque image.
    disposition_ecrite: String,
    disposition_vue: std::time::Instant,
    /// Le fichier des favoris et des palettes, sous les mêmes règles.
    palettes: Option<std::path::PathBuf>,
}

impl ApplicationHandler for Coque {
    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        // Ici et pas dans l'image : ouvrir un monde remplace la scène, le
        // pilote et le moteur, ce qu'on ne fait pas pendant qu'on les tient.
        if let Some(c) = self.a_ouvrir.take() {
            self.ouvrir_monde(c);
        }
    }

    fn resumed(&mut self, evb: &ActiveEventLoop) {
        if self.fenetre.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("titiforge")
            .with_inner_size(winit::dpi::LogicalSize::new(self.taille.0, self.taille.1));
        let f = match evb.create_window(attrs) {
            Ok(f) => Arc::new(f),
            Err(e) => {
                self.fatale = Some(format!("fenêtre impossible : {e}"));
                evb.exit();
                return;
            }
        };
        match preparer(&f, &mut self.ouvert) {
            Ok(mut g) => {
                if let Some(m) = self.depart.message.take() {
                    g.etat.message = m;
                }
                g.etat.nuancier = tf_app::nuancier::Nuancier::new(self.ouvert.assets.noms());
                g.etat.nuancier.decrire(tf_app::minefield::fiches());
                g.etat.familles = self.ouvert.assets.familles();
                g.etat.poser_couleurs(self.ouvert.assets.couleurs());
                g.etat.vignettes = self.ouvert.assets.vignettes();
                g.etat.proprietes = self.ouvert.assets.proprietes();
                // Les MÊMES règles que le fil moteur : la fiche de « Lisser en
                // formes » y lit la famille qu'il posera.
                g.etat.regles = self.regles.clone();
                g.etat.dialogues_natifs = cfg!(windows);
                g.etat.plans.racine = tf_app::bibliotheque::racine_par_defaut();
                g.etat.relire_plans();
                if let Some(t) = self
                    .depart
                    .seances
                    .as_deref()
                    .and_then(tf_app::nuancier::fichier_blocs)
                    .and_then(|f| std::fs::read_to_string(f).ok())
                {
                    g.etat.nuancier.relire_recents(&t);
                }
                g.etat.accueil = self.explorer();
                g.etat.accueil.ouvert = self.depart.accueil;
                // La disposition des fenêtres et les palettes de la dernière
                // fois — un fichier qui ne se relit pas est mis de côté, et
                // l'on repart de la disposition par défaut.
                if let Some(s) = self.depart.seances.as_deref() {
                    self.disposition = reprendre_disposition(&mut g.etat, s);
                    self.disposition_ecrite = g.etat.disposition.encoder(&g.etat.noms_des_vues());
                    self.palettes = reprendre_palettes(&mut g.etat, s);
                }
                // Le monde du lancement a, lui aussi, ses dossiers d'échange.
                if self.ouvert.editable() {
                    let chemin = std::path::PathBuf::from(&self.ouvert.nom);
                    let niveau = tf_world::niveau::lire_fichier(&chemin);
                    regler_pour_le_monde(&mut g, &self.ouvert.monde, niveau.as_ref());
                    let fichier = self
                        .depart
                        .seances
                        .as_deref()
                        .and_then(|s| tf_app::vues::fichier_de(s, &chemin));
                    self.vues = reprendre_vues(&mut g.etat, fichier);
                    let fichier = self
                        .depart
                        .seances
                        .as_deref()
                        .and_then(|s| tf_app::notes::fichier_de(s, &chemin));
                    self.notes = reprendre_notes(&mut g.etat, fichier);
                    g.etat.situer_echanges(
                        tf_app::accueil::installation_de(&chemin),
                        Some(chemin),
                        niveau.as_ref().and_then(|n| n.data_version),
                        niveau.as_ref().and_then(|n| n.nom.as_deref()),
                    );
                }
                self.accueil_vu = self.depart.accueil;
                f.set_title(&titre(&self.ouvert));
                self.gpu = Some(g);
                self.fenetre = Some(f);
            }
            Err(e) => {
                self.fatale = Some(format!(
                    "{e} — titiforge a besoin d'une carte graphique et de son \
                     pilote (DirectX 12, Vulkan ou OpenGL) ; mettre le pilote à jour \
                     suffit souvent"
                ));
                evb.exit();
            }
        }
    }

    fn window_event(&mut self, evb: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        // Une fenêtre de VUE a ses propres événements ; ce qu'elle reçoit de
        // la souris et du clavier passe par la même entrée que la fenêtre de
        // l'application.
        if !self.fenetre.as_ref().is_some_and(|f| f.id() == id) {
            self.evenement_de_vitre(evb, id, ev);
            return;
        }
        let pris = {
            let (Some(f), Some(g)) = (self.fenetre.as_ref(), self.gpu.as_mut()) else {
                return;
            };
            // egui voit l'événement EN PREMIER : s'il l'a consommé (un curseur
            // sur un panneau), la caméra ne doit pas bouger derrière.
            let pris = g.etat_egui.on_window_event(f, &ev).consumed;
            liberer_sur_les_vues(g, &ev, pris)
        };
        if matches!(
            ev,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::CursorLeft { .. }
                | WindowEvent::MouseWheel { .. }
        ) {
            self.entree(Ou::Principale, pris, ev);
            if let Some(f) = &self.fenetre {
                f.request_redraw();
            }
            return;
        }
        let (Some(f), Some(g)) = (self.fenetre.as_ref(), self.gpu.as_mut()) else {
            return;
        };

        match ev {
            WindowEvent::CloseRequested => {
                garder_vues(&mut g.etat, self.vues.as_deref(), true);
                garder_notes(&mut g.etat, self.notes.as_deref());
                garder_disposition(
                    &g.etat,
                    self.disposition.as_deref(),
                    &mut self.disposition_ecrite,
                );
                garder_palettes(&mut g.etat, self.palettes.as_deref());
                evb.exit()
            }
            // **Glisser le dossier d'une save sur la fenêtre l'ouvre** ; un
            // FICHIER est un fichier d'échange à importer — c'est sa lecture,
            // par ses octets, qui dira s'il en est un. Ce qui n'est ni l'un ni
            // l'autre ouvre l'accueil, pour que l'erreur se lise.
            WindowEvent::DroppedFile(p) => {
                if p.is_file() && self.moteur.is_some() {
                    g.etat.demande = Some(g.etat.demande_importer(&p));
                } else {
                    g.etat.accueil.choisir(p);
                    if g.etat.accueil.demande.is_none() {
                        g.etat.accueil.ouvert = true;
                    }
                }
            }
            WindowEvent::Resized(t) => {
                g.config.width = t.width.max(1);
                g.config.height = t.height.max(1);
                g.surface.configure(&g.appareil.device, &g.config);
                // La profondeur se recrée : restée à l'ancienne taille, elle
                // fait silencieusement échouer la passe.
                g.profondeur =
                    tf_render::scene::profondeur(&g.appareil, g.config.width, g.config.height);
            }
            WindowEvent::RedrawRequested => {
                voler(g);
                // **Ramasser AVANT de dessiner.** Une réponse arrivée pendant
                // l'image précédente doit être à l'écran maintenant, pas dans
                // une image de plus : « le bouton met du temps à répondre » et
                // « le bouton ne répond pas » se ressemblent trop.
                // **Les bornes voyagent jusqu'ici.** C'est ce que l'opération
                // a VRAIMENT écrit, et c'est ce qui rend le remaillage
                // incrémental : sans elles, on relit toute la zone pour trois
                // blocs.
                self.remailler
                    .extend(ramasser(&mut self.moteur, &mut g.etat));
                // Le document des composants, tel que le fil l'a publié —
                // recopié seulement quand sa version a bougé.
                if let Some(m) = &self.moteur {
                    g.etat.suivre_composants(m.composants());
                    g.etat.suivre_elements(m.elements());
                    g.etat.suivre_presse(m.presse_papiers());
                    g.etat.suivre_historique(m.historique());
                }
                g.etat.occupe = self.moteur.as_ref().is_some_and(|m| m.occupe());
                g.etat.editable = self.ouvert.editable();
                // La table d'états de la scène ne fait que grandir entre deux
                // rechargements : le sélecteur ne lit que la suite, et rien du
                // tout quand elle n'a pas bougé.
                let o = &self.ouvert;
                g.etat
                    .nuancier
                    .suivre_monde(o.rechargements, o.monde.etats(), o.monde.nb_etats());
                if let Err(e) = dessiner(f, g, &self.ouvert.monde) {
                    eprintln!("image perdue : {e}");
                }
                // Fichier › Quitter. La copie de travail et l'annulation
                // restent sur le disque : la séance se reprend au lancement
                // suivant, comme après la croix de la fenêtre.
                if g.etat.quitter {
                    garder_vues(&mut g.etat, self.vues.as_deref(), true);
                    garder_notes(&mut g.etat, self.notes.as_deref());
                    garder_disposition(
                        &g.etat,
                        self.disposition.as_deref(),
                        &mut self.disposition_ecrite,
                    );
                    garder_palettes(&mut g.etat, self.palettes.as_deref());
                    evb.exit();
                    return;
                }
                garder_vues(&mut g.etat, self.vues.as_deref(), false);
                garder_notes(&mut g.etat, self.notes.as_deref());
                garder_palettes(&mut g.etat, self.palettes.as_deref());
                // La disposition se compare une fois par seconde : la
                // sérialiser à chaque image pour un séparateur qu'on glisse
                // ne gagnerait rien.
                if self.disposition_vue.elapsed() >= std::time::Duration::from_secs(1) {
                    self.disposition_vue = std::time::Instant::now();
                    garder_disposition(
                        &g.etat,
                        self.disposition.as_deref(),
                        &mut self.disposition_ecrite,
                    );
                }
                // Les fenêtres de vue suivent l'état, et se redessinent au
                // rythme de celle-ci.
                gerer_les_vitres(evb, g);
                // « Parcourir… » : la boîte s'ouvre dans SON fil — la fenêtre
                // continue de se dessiner derrière —, et le chemin rendu
                // passe par l'état, comme un chemin tapé.
                if let Some(q) = g.etat.parcourir.take() {
                    if self.dialogue.is_none() {
                        self.dialogue = Some(ouvrir_dialogue(q));
                    }
                }
                // « Ouvrir le dossier » de la bibliothèque : l'explorateur du
                // système, détaché — on ne l'attend pas, et son échec ne
                // concerne que lui.
                if let Some(d) = g.etat.ouvrir_dossier.take() {
                    g.etat.message = match montrer_dossier(&d) {
                        Ok(()) => format!("dossier ouvert : {}", d.display()),
                        Err(e) => format!("dossier impossible à ouvrir : {} — {e}", d.display()),
                    };
                }
                if let Some(rx) = &self.dialogue {
                    match rx.try_recv() {
                        Ok((q, Some(chemin))) => {
                            g.etat.recevoir_chemin(&q, chemin);
                            self.dialogue = None;
                        }
                        Ok((_, None)) | Err(TryRecvError::Disconnected) => self.dialogue = None,
                        Err(TryRecvError::Empty) => {}
                    }
                }
                // Ce que l'interface a décidé pendant le dessin part
                // maintenant : le fil travaillera pendant l'image suivante.
                envoyer(
                    &mut self.moteur,
                    &mut g.etat,
                    self.depart.seances.as_deref(),
                );
                // L'accueil vient de s'ouvrir : la machine a pu changer.
                if g.etat.accueil.ouvert && !self.accueil_vu {
                    let neuf = explorer(&self.depart);
                    g.etat.accueil.installations = neuf.installations;
                    g.etat.accueil.recents = neuf.recents;
                }
                self.accueil_vu = g.etat.accueil.ouvert;
                if let Some(c) = g.etat.accueil.demande.take() {
                    self.a_ouvrir = Some(c);
                }
                if !self.remailler.is_empty() {
                    let zones = std::mem::take(&mut self.remailler);
                    if let Err(e) = self.ouvert.remailler_zones(&zones) {
                        g.etat.message = format!("remaillage : {e}");
                    } else {
                        regarnir(g, &mut self.ouvert);
                    }
                }
                // **Le streaming vient en DERNIER dans l'image.** Ce qu'il
                // pose ne sera vu qu'à l'image suivante, et c'est le bon
                // ordre : une édition que l'utilisateur vient de faire passe
                // avant des chunks qu'il n'a pas demandés.
                let (cam, _) = vue_courante(g);
                let (oeil, regard) = ou_regarde(&cam);
                match self
                    .pilote
                    .image(&mut self.ouvert, oeil, regard, CELLULES_PAR_IMAGE)
                {
                    Err(e) => g.etat.message = format!("chargement : {e}"),
                    Ok(f) if f.a_change() => regarnir(g, &mut self.ouvert),
                    Ok(_) => {}
                }
            }
            _ => {}
        }
        f.request_redraw();
    }
}

impl Coque {
    /// **Ce que la souris et le clavier font** — dans la fenêtre de
    /// l'application comme dans celle d'une vue : la vue ACTIVE reçoit tout,
    /// et la souris qui la survole vient de la rendre active. `pris` : egui a
    /// pris l'événement pour lui.
    fn entree(&mut self, ou: Ou, pris: bool, ev: WindowEvent) {
        let Some(g) = self.gpu.as_mut() else {
            return;
        };
        match ev {
            WindowEvent::KeyboardInput { event, .. } => {
                let bas = event.state == ElementState::Pressed;
                let code = match event.physical_key {
                    PhysicalKey::Code(c) => Some(c),
                    PhysicalKey::Unidentified(_) => None,
                };
                // Les modificateurs se suivent TOUJOURS : ce ne sont pas des
                // gestes, et un Ctrl relâché dans un champ de texte resterait
                // sinon « tenu » au-dehors.
                match code {
                    Some(KeyCode::ControlLeft | KeyCode::ControlRight) => g.ctrl = bas,
                    Some(KeyCode::AltLeft | KeyCode::AltRight) => g.alt = bas,
                    Some(KeyCode::ShiftLeft | KeyCode::ShiftRight) => g.maj = bas,
                    _ => {}
                }
                // **Les gestes : LA table des raccourcis, par l'état.** Une
                // lettre tapée dans un champ n'en est pas un — sans cette
                // garde, chercher « dirt » faisait filer la caméra et Échap
                // dans un champ QUITTAIT l'application.
                let mut prise = false;
                if bas && !pris {
                    if let Some(t) = touche_de(&event) {
                        match g.etat.touche(t, g.ctrl, event.repeat) {
                            Reaction::Prise => prise = true,
                            Reaction::Rien => {}
                        }
                    }
                }
                // **Le vol, par la POSITION** : ZQSD sur un AZERTY et WASD sur
                // un QWERTY tombent sous les mêmes doigts. Un appui pris par
                // un champ ou un raccourci ne vole pas — sinon Ctrl+Z sur un
                // AZERTY, dont le Z est à la place du W, avançait au lieu
                // d'annuler. Un relâchement passe toujours, sinon une touche
                // enfoncée avant resterait tenue.
                if !(bas && (pris || prise)) {
                    match code {
                        Some(KeyCode::KeyW | KeyCode::KeyZ) => g.avance[0] = bas,
                        Some(KeyCode::KeyS) => g.avance[1] = bas,
                        Some(KeyCode::KeyA | KeyCode::KeyQ) => g.avance[2] = bas,
                        Some(KeyCode::KeyD) => g.avance[3] = bas,
                        Some(KeyCode::Space) => g.avance[4] = bas,
                        Some(KeyCode::ShiftLeft) => g.avance[5] = bas,
                        _ => {}
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let bas = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => g.enfonces[0] = bas,
                    MouseButton::Right => g.enfonces[1] = bas,
                    _ => {}
                }
                // **La molette ENFONCÉE, et elle seule, pour la caméra.**
                // Gauche et droit restent aux outils — c'est le partage fixe,
                // et c'est ce qui empêche le piège d'`ExeWorldEdit` : un outil
                // qui coupe la caméra entière enferme l'utilisateur.
                if button == MouseButton::Middle {
                    g.tourne = state == ElementState::Pressed;
                    // **Le double-clic de molette** choisit le point autour
                    // duquel tourner — le geste de SketchUp. Au-dessus d'un
                    // panneau, il n'est pas pour la vue.
                    if let (ElementState::Pressed, false, Some(p)) = (state, pris, g.souris) {
                        let t = g.horloge.elapsed().as_millis() as u64;
                        if g.double_molette.presser(t, [p.0 as f32, p.1 as f32]) {
                            g.etat.orbiter_autour_du_vise();
                        }
                    }
                } else if state == ElementState::Pressed
                    && !pris
                    && button == MouseButton::Left
                    && g.etat.clic_de_pipette(g.alt)
                {
                    // **La pipette**, dans les deux modes : le bloc visé
                    // devient le bloc en main — par Alt + clic, ou au clic
                    // qui suit son bouton. Alt est un modificateur, donc aucun
                    // outil n'y perd son bouton.
                } else if state == ElementState::Pressed && !pris {
                    match (g.etat.outil_en_main(), button) {
                        // **Un outil de SÉLECTION en main** (au Monde) : il
                        // décide. La boîte garde la convention de WorldEdit —
                        // gauche = coin 1, droit = coin 2 — que la main de
                        // tout constructeur connaît ; la baguette, le pinceau
                        // et le lasso sont d'Axiom.
                        (None, b @ (MouseButton::Left | MouseButton::Right)) => {
                            let droit = b == MouseButton::Right;
                            match g.etat.outil_selection {
                                OutilSelection::Boite => {
                                    g.etat.poser_coin(!droit);
                                }
                                OutilSelection::Baguette => {
                                    let c = Combinaison::depuis(g.ctrl, droit);
                                    g.etat.demande = g.etat.demande_baguette(c);
                                }
                                OutilSelection::Pinceau => {
                                    let c = g.etat.combinaison_du_pinceau(g.ctrl, droit);
                                    g.etat.commencer_trait(But::Selection(c), droit);
                                }
                                // Le lasso part de la SOURIS, en pixels
                                // physiques : c'est un contour d'écran, pas
                                // une case visée.
                                OutilSelection::Lasso => {
                                    if let Some(p) = g.souris {
                                        let c = Combinaison::depuis(g.ctrl, droit);
                                        let o = origine_de_la_vue(g);
                                        g.etat.commencer_lasso(
                                            [p.0 as f32 - o[0], p.1 as f32 - o[1]],
                                            c,
                                        );
                                    }
                                }
                            }
                        }
                        // **Un OUTIL en main** — un pinceau au Monde, un mur
                        // au Dessin : il décide. Le mode dit ce qu'on
                        // manipule, l'outil dit avec quoi.
                        (Some(outil), b) => {
                            let (cam, aspect) = vue_courante(g);
                            match (outil, b) {
                                // Déplacer attrape comme Tirer — une face
                                // de la sélection — et c'est l'état qui sait
                                // que la sélection glissera au lieu de grandir.
                                (Outil::Tirer | Outil::Deplacer, MouseButton::Left) => {
                                    if let Some(ndc) = ndc_de_la_souris(g) {
                                        g.etat.demande = g.etat.cliquer_tirer(&cam, aspect, ndc);
                                    }
                                }
                                (Outil::Tirer | Outil::Deplacer, MouseButton::Right) => {
                                    g.etat.abandonner();
                                }
                                // Extruder attrape ce qui est BÂTI : la face
                                // survolée, relevée à chaque image sur la
                                // scène. Le droit fait le geste rapide —
                                // une couche de plus, Ctrl : de moins.
                                (Outil::Extruder, MouseButton::Left) => {
                                    if let Some(ndc) = ndc_de_la_souris(g) {
                                        g.etat.demande = g.etat.cliquer_extruder(&cam, aspect, ndc);
                                    }
                                }
                                (Outil::Extruder, MouseButton::Right) => {
                                    g.etat.demande = g.etat.clic_droit_extruder(g.ctrl);
                                }
                                // Le volume : des points SUR la face visée,
                                // puis la face fermée se tire ou se pousse —
                                // l'ÉTAT sait dans quelle phase on est. Le
                                // droit retire un point, ou rouvre la face.
                                (Outil::Volume, MouseButton::Left) => {
                                    g.etat.demande = g.etat.cliquer_volume();
                                }
                                (Outil::Volume, MouseButton::Right) => {
                                    g.etat.retirer_point();
                                }
                                // Suivre se trace comme un mur, sur le
                                // niveau : le clic qui le finit l'envoie.
                                (Outil::Suivre, MouseButton::Left) => {
                                    g.etat.demande = g.etat.cliquer_trace();
                                }
                                (Outil::Suivre, MouseButton::Right) => {
                                    g.etat.retirer_point();
                                }
                                (Outil::Poser, MouseButton::Left)
                                | (Outil::Casser, MouseButton::Right) => {
                                    g.etat.demande = g.etat.poser_un_bloc();
                                }
                                (Outil::Poser, MouseButton::Right)
                                | (Outil::Casser, MouseButton::Left) => {
                                    g.etat.demande = g.etat.casser_un_bloc();
                                }
                                (Outil::Composant, MouseButton::Left) => {
                                    g.etat.demande = g.etat.poser_un_composant();
                                }
                                (Outil::Composant, MouseButton::Right)
                                | (Outil::Coller, MouseButton::Right) => {
                                    g.etat.tourner_le_composant();
                                }
                                (Outil::Coller, MouseButton::Left) => {
                                    g.etat.demande = g.etat.coller_ici();
                                }
                                // Le tampon pose ce que l'aperçu montre et
                                // reste en main ; le droit tire autre chose
                                // — Ctrl : revient au tirage d'avant.
                                (Outil::Tampon, MouseButton::Left) => {
                                    g.etat.demande = g.etat.tamponner_ici();
                                }
                                (Outil::Tampon, MouseButton::Right) => {
                                    g.etat.autre_tirage(g.ctrl);
                                }
                                // Peindre ce qui est bâti ; le droit peint de
                                // l'AIR, c'est-à-dire efface — le masque de
                                // l'opération laisse l'air où il est.
                                (Outil::Peindre, MouseButton::Left) => {
                                    let bloc = g.etat.bloc_tirage.clone();
                                    g.etat.commencer_trait(But::Peinture { bloc }, false);
                                }
                                (Outil::Peindre, MouseButton::Right) => {
                                    let bloc = "minecraft:air".to_string();
                                    g.etat.commencer_trait(But::Peinture { bloc }, true);
                                }
                                // Le dégradé : l'ÉTAT décide — départ,
                                // arrivée et trait, ou points oubliés.
                                (Outil::Degrade, MouseButton::Left | MouseButton::Right) => {
                                    let droit = b == MouseButton::Right;
                                    g.etat.cliquer_degrade(g.ctrl, droit);
                                }
                                // Le bruit : gauche peint, droit tire le motif
                                // suivant — l'ÉTAT décide.
                                (Outil::Bruit, MouseButton::Left | MouseButton::Right) => {
                                    g.etat.cliquer_bruit(b == MouseButton::Right);
                                }
                                // Le pot : gauche remplit le vide devant la
                                // face, droit remplace le bloc visé — l'ÉTAT
                                // décide d'où il part.
                                (Outil::PotDePeinture, MouseButton::Left | MouseButton::Right) => {
                                    let droit = b == MouseButton::Right;
                                    g.etat.demande = g.etat.remplir_ici(droit);
                                }
                                // Sculpter : l'ÉTAT choisit le geste — droit
                                // creuse, Ctrl + gauche lisse, gauche ajoute.
                                (Outil::Sculpter, MouseButton::Left | MouseButton::Right) => {
                                    let droit = b == MouseButton::Right;
                                    g.etat.commencer_sculpture(g.ctrl, droit);
                                }
                                // Le relief : gauche élève, droit abaisse,
                                // Ctrl + gauche aplanit à la hauteur pressée.
                                (Outil::Relief, MouseButton::Left | MouseButton::Right) => {
                                    let droit = b == MouseButton::Right;
                                    g.etat.commencer_relief(g.ctrl, droit);
                                }
                                // La pente : les gestes du dégradé — l'ÉTAT
                                // décide entre départ, arrivée et trait.
                                (Outil::Pente, MouseButton::Left | MouseButton::Right) => {
                                    let droit = b == MouseButton::Right;
                                    g.etat.cliquer_pente(g.ctrl, droit);
                                }
                                // Ctrl + gauche CHOISIT l'élément visé, avec
                                // chacun des outils qui en posent : sa fiche
                                // s'ouvre dans l'inspecteur — la palette
                                // « Propriétés » de Revit.
                                (
                                    Outil::Mur | Outil::Dalle | Outil::Toit | Outil::Ouverture,
                                    MouseButton::Left,
                                ) if g.ctrl => {
                                    g.etat.choisir_element_vise();
                                }
                                (Outil::Mur | Outil::Dalle | Outil::Toit, MouseButton::Left) => {
                                    g.etat.demande = g.etat.cliquer_trace();
                                }
                                (Outil::Mur | Outil::Dalle | Outil::Toit, MouseButton::Right) => {
                                    g.etat.retirer_point();
                                }
                                (Outil::Ouverture, MouseButton::Left) => {
                                    g.etat.demande = g.etat.demande_ouverture();
                                }
                                (Outil::Ouverture, MouseButton::Right) => {
                                    g.etat.retourner_ouverture();
                                }
                                (Outil::Forme, MouseButton::Left) => {
                                    g.etat.demande = g.etat.poser_forme(false);
                                }
                                (Outil::Forme, MouseButton::Right) => {
                                    g.etat.demande = g.etat.poser_forme(true);
                                }
                                (Outil::Texte, MouseButton::Left) => {
                                    g.etat.demande = g.etat.poser_texte(false);
                                }
                                (Outil::Texte, MouseButton::Right) => {
                                    g.etat.demande = g.etat.poser_texte(true);
                                }
                                // Le chemin ne demande rien au moteur avant
                                // Entrée : un clic est un NŒUD.
                                (Outil::Chemin, MouseButton::Left) => {
                                    g.etat.cliquer_chemin();
                                }
                                (Outil::Chemin, MouseButton::Right) => {
                                    g.etat.retirer_noeud();
                                }
                                // Le mètre ne demande rien au moteur : il
                                // LIT ce qu'on vise, et le dit.
                                (Outil::Metre, MouseButton::Left) => {
                                    g.etat.cliquer_metre();
                                }
                                (Outil::Metre, MouseButton::Right) => {
                                    g.etat.effacer_metre();
                                }
                                // Une note non plus : elle vit hors de la
                                // save, dans le fichier des notes du monde.
                                (Outil::Note, MouseButton::Left) => {
                                    g.etat.poser_note();
                                }
                                (Outil::Note, MouseButton::Right) => {
                                    g.etat.retirer_notes_visees();
                                }
                                // La symétrie non plus : elle RÈGLE ce que
                                // les gestes suivants feront.
                                (Outil::Symetrie, MouseButton::Left) => {
                                    g.etat.cliquer_symetrie();
                                }
                                (Outil::Symetrie, MouseButton::Right) => {
                                    g.etat.retirer_noeud_symetrie();
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                } else if state == ElementState::Released
                    && button == MouseButton::Left
                    && g.etat.tirage.is_some()
                {
                    // Le trait part au moteur au RELÂCHEMENT, pas à chaque
                    // image : sinon une poignée tirée de vingt blocs
                    // produirait vingt entrées de journal, et vingt Ctrl+Z
                    // pour les défaire. Un tirage qui n'a pas bougé reste en
                    // main : le clic-déplacer-clic de SketchUp.
                    g.etat.demande = g.etat.relacher_tirage();
                } else if state == ElementState::Released
                    && button == MouseButton::Left
                    && g.etat.extrusion.is_some()
                {
                    // La même règle que le tirage : une face qui n'a pas
                    // bougé reste en main.
                    g.etat.demande = g.etat.relacher_extrusion();
                } else if state == ElementState::Released
                    && button == MouseButton::Left
                    && g.etat.volume_en_main.poussee.is_some()
                {
                    // Encore la même : la face fermée qui n'a pas bougé
                    // reste en main ; tirée bouton enfoncé, elle part.
                    g.etat.demande = g.etat.relacher_volume();
                } else if state == ElementState::Released && g.etat.lasso.is_some() {
                    // **Le lasso se referme au relâchement**, et son relevé
                    // se fait ICI, dans le fil de l'interface : il ne lit que
                    // la scène déjà en mémoire — pas un octet de save —, et
                    // ses budgets le bornent à quelques dizaines de ms.
                    let (cam, _) = vue_courante(g);
                    let taille = taille_de_la_vue(g);
                    let plein = self.ouvert.monde.plein(g.etat.reglage_lasso.non_solides);
                    let emprise = self.ouvert.monde.emprise_pleine();
                    g.etat.finir_lasso(&cam, taille, &plein, emprise);
                } else if state == ElementState::Released && g.etat.trait_en_cours.is_some() {
                    // Même règle pour un trait de pinceau : UNE opération au
                    // relâchement du bouton qui l'a commencé — même lâché
                    // au-dessus d'un panneau.
                    if let Some(d) = g.etat.finir_trait(button == MouseButton::Right) {
                        g.etat.demande = Some(d);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = (position.x, position.y);
                // **La vue sous la souris devient l'ACTIVE** — jamais un bouton
                // enfoncé ni un geste en cours : un geste commencé dans une
                // vue se finit dans la même.
                if !g.tourne && !g.enfonces.iter().any(|b| *b) && g.etat.peut_changer_de_vue() {
                    if let Some(v) = vue_sous_la_souris(g, ou, p) {
                        g.etat.activer_vue(v);
                    }
                }
                // Un tirage en cours suit la souris : c'est une POIGNÉE qu'on
                // déplace, par le même rayon que celui qui l'a attrapée.
                if g.etat.tirage.is_some() && !pris {
                    let (cam, aspect) = vue_courante(g);
                    if let Some(ndc) = ndc_du_point(g, ou, p) {
                        g.etat.tirer(&cam, aspect, ndc);
                    }
                }
                if g.etat.extrusion.is_some() && !pris {
                    let (cam, aspect) = vue_courante(g);
                    if let Some(ndc) = ndc_du_point(g, ou, p) {
                        g.etat.tirer_extrusion(&cam, aspect, ndc);
                    }
                }
                if g.etat.volume_en_main.poussee.is_some() && !pris {
                    let (cam, aspect) = vue_courante(g);
                    if let Some(ndc) = ndc_du_point(g, ou, p) {
                        g.etat.tirer_volume(&cam, aspect, ndc);
                    }
                }
                // Le lasso suit la souris MÊME au-dessus d'un panneau : un
                // contour qui déborde de la vue reste un contour, et le
                // relevé ne prend que ce que la vue montre.
                let o = origine_de_la_vue(g);
                g.etat
                    .prolonger_lasso([p.0 as f32 - o[0], p.1 as f32 - o[1]]);
                // Un mouvement venu d'une AUTRE fenêtre n'est pas un glisser :
                // l'écart serait celui de deux écrans.
                let avant = g.souris.filter(|_| g.souris_ici == ou);
                if let (Some(a), true) = (avant, g.tourne && !pris) {
                    let (dx, dy) = ((p.0 - a.0) as f32, (p.1 - a.1) as f32);
                    if g.maj {
                        // Panoramique : le PLAN de l'écran — en plan, le sol
                        // suit la main au pixel près.
                        g.etat.glisser_vue(dx, dy, taille_de_la_vue(g)[1] as f32);
                    } else {
                        // Tourner : le regard pivote, l'œil ne bouge pas. En
                        // plan, seul le cap tourne.
                        g.etat.tourner_vue(dx * SENSIBILITE, -dy * SENSIBILITE);
                    }
                }
                g.souris = Some(p);
                g.souris_ici = ou;
            }
            // La souris sort de la fenêtre : il n'y a plus de curseur sur la
            // scène. La visée se fige là où elle était (`relever_vise`).
            WindowEvent::CursorLeft { .. } => {
                if g.souris_ici == ou {
                    g.souris = None;
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !pris => {
                let n = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                // Avancer en vol ; en plan et en élévation, zoomer VERS le
                // curseur. Ctrl en élévation : pousser la coupe d'une couche
                // par cran — rouler vers l'avant l'enfonce.
                if g.ctrl && g.etat.en_elevation.is_some() {
                    g.etat.pousser_coupe(n);
                } else {
                    let ndc = ndc_de_la_souris(g);
                    let (_, aspect) = vue_courante(g);
                    g.etat.molette(n, PAS_AVANT, ndc, aspect);
                }
            }
            _ => {}
        }
    }

    /// **Un événement d'une fenêtre de VUE** : sa fermeture ferme la vue, sa
    /// taille se suit, elle se dessine ; souris et clavier passent par
    /// `entree`, comme ceux de la fenêtre de l'application.
    fn evenement_de_vitre(&mut self, evb: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        let _ = evb;
        let Some(g) = self.gpu.as_mut() else {
            return;
        };
        let Some(k) = g.vitres.iter().position(|v| v.fenetre.id() == id) else {
            return;
        };
        let pris = {
            let v = &mut g.vitres[k];
            v.etat_egui.on_window_event(&v.fenetre, &ev).consumed
        };
        match &ev {
            WindowEvent::CloseRequested => {
                let vue = g.vitres[k].vue;
                g.etat.fermer_vue(vue);
                g.vitres.remove(k);
                return;
            }
            WindowEvent::Resized(t) => {
                let v = &mut g.vitres[k];
                v.config.width = t.width.max(1);
                v.config.height = t.height.max(1);
                v.surface.configure(&g.appareil.device, &v.config);
                v.profondeur =
                    tf_render::scene::profondeur(&g.appareil, v.config.width, v.config.height);
                return;
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = dessiner_vitre(g, k) {
                    eprintln!("image de vue perdue : {e}");
                }
                return;
            }
            WindowEvent::KeyboardInput { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::MouseWheel { .. } => {}
            _ => return,
        }
        self.entree(Ou::Vitre(k), pris, ev);
    }

    fn explorer(&self) -> tf_app::accueil::Accueil {
        explorer(&self.depart)
    }

    /// **Ouvre un autre monde dans la même fenêtre.**
    ///
    /// L'ordre est ce qui rend l'échec sans dommage : la séance du monde
    /// NEUF d'abord — si elle ne s'ouvre pas, rien n'a bougé — puis sa scène,
    /// chargée avant que l'ancienne ne parte ; et seulement alors l'ancien
    /// moteur s'arrête, ce qui ferme SA séance après sa dernière action.
    fn ouvrir_monde(&mut self, chemin: std::path::PathBuf) {
        let meme = |a: &std::path::Path, b: &std::path::Path| {
            std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
        };
        if self.ouvert.editable() && meme(std::path::Path::new(&self.ouvert.nom), &chemin) {
            self.dire("ce monde est déjà ouvert".into(), false);
            if let Some(g) = self.gpu.as_mut() {
                g.etat.accueil.ouvert = false;
            }
            return;
        }
        let Some(racine) = self.depart.seances.clone() else {
            self.dire(
                "aucun dossier où ranger la séance (ni LOCALAPPDATA, ni HOME) — \
                 définir TITIFORGE_SEANCES"
                    .into(),
                true,
            );
            return;
        };
        let (seance, journal, reprise) = match tf_world::Seance::ouvrir(&racine, &chemin) {
            Ok(x) => x,
            Err(e) => return self.dire(e.to_string(), true),
        };
        // Les textures du monde : celles de SON installation, sauf si
        // l'utilisateur en a désigné d'autres.
        let assets = match tf_app::accueil::installation_de(&chemin) {
            Some(i)
                if !self.depart.assets_designes
                    && i.display().to_string() != self.depart.assets =>
            {
                match scene::Assets::charger(&i.display().to_string()) {
                    Ok(a) => Some((i.display().to_string(), a)),
                    Err(e) => return self.dire(e, true),
                }
            }
            _ => None,
        };
        let niveau = tf_world::niveau::lire_fichier(&chemin);
        let zone = tf_app::accueil::zone_d_ouverture(niveau.as_ref());
        let nom = chemin.display().to_string();
        let (racine_assets, assets) = match assets {
            Some((r, a)) => (Some(r), Some(a)),
            None => (None, None),
        };
        if let Err(e) = self
            .ouvert
            .changer_de_monde(seance.staging(), &nom, zone, assets)
        {
            return self.dire(format!("{nom} : {e}"), true);
        }
        if let Some(r) = racine_assets {
            self.depart.assets = r;
            // D'autres assets, d'autres blocs : d'autres règles.
            self.regles = self.ouvert.assets.regles_en_fond();
        }
        // L'ancien s'arrête MAINTENANT — sa séance se ferme dans son fil.
        if let Some(mut m) = self.moteur.take() {
            m.arreter();
        }
        let rayon = self.pilote.rayon();
        self.pilote = Pilote::pour(
            &self.ouvert,
            tf_world::Dimension::Overworld,
            tf_world::Niveau::Chunk,
            rayon,
            HAUTEUR,
        );
        let st = seance.staging();
        let moteur = Moteur::lancer_en_seance(
            st,
            tf_world::Dimension::Overworld,
            journal,
            Some(chemin.clone()),
            Box::new(seance),
        );
        moteur.poser_regles(self.regles.clone());
        self.moteur = Some(moteur);
        self.remailler.clear();
        if let Some(f) = self
            .depart
            .seances
            .as_deref()
            .and_then(tf_app::accueil::fichier_recents)
        {
            let _ = tf_app::accueil::noter_recent(&f, &chemin);
        }
        if let Some(f) = &self.fenetre {
            f.set_title(&titre(&self.ouvert));
        }
        let mut vues = tf_app::vues::fichier_de(&racine, &chemin);
        let mut notes = tf_app::notes::fichier_de(&racine, &chemin);
        if let Some(g) = self.gpu.as_mut() {
            // Les vues de l'ANCIEN monde d'abord : la caméra est encore la
            // sienne, et la vue active doit retenir où l'on était. Ses notes
            // aussi : `recadrer` les oublie.
            garder_vues(&mut g.etat, self.vues.as_deref(), true);
            garder_notes(&mut g.etat, self.notes.as_deref());
            let aspect = g.config.width as f32 / g.config.height.max(1) as f32;
            let m = &self.ouvert.monde;
            g.etat.recadrer(m.min, m.max, aspect);
            regler_pour_le_monde(g, m, niveau.as_ref());
            // Le pack a pu changer avec l'installation ; les récents restent.
            g.etat.nuancier.repartir(self.ouvert.assets.noms());
            g.etat.familles = self.ouvert.assets.familles();
            g.etat.poser_couleurs(self.ouvert.assets.couleurs());
            g.etat.vignettes = self.ouvert.assets.vignettes();
            g.etat.proprietes = self.ouvert.assets.proprietes();
            g.etat.regles = self.regles.clone();
            let nom_du_jeu = niveau.as_ref().and_then(|n| n.nom.clone());
            g.etat.message = reprise.texte().unwrap_or_else(|| {
                format!(
                    "monde ouvert : {}",
                    nom_du_jeu.clone().unwrap_or_else(|| nom.clone())
                )
            });
            // APRÈS le message : un fichier de vues illisible doit se lire.
            vues = reprendre_vues(&mut g.etat, vues);
            notes = reprendre_notes(&mut g.etat, notes);
            g.etat.accueil.ouvert = false;
            g.etat.accueil.erreur = None;
            g.etat.situer_echanges(
                tf_app::accueil::installation_de(&chemin),
                Some(chemin.clone()),
                niveau.as_ref().and_then(|n| n.data_version),
                nom_du_jeu.as_deref(),
            );
            regarnir(g, &mut self.ouvert);
        }
        self.vues = vues;
        self.notes = notes;
    }

    /// Dit quelque chose — dans l'accueil aussi quand c'est lui qui a demandé,
    /// sinon l'erreur se lirait derrière une fenêtre qui la cache.
    fn dire(&mut self, m: String, erreur: bool) {
        if let Some(g) = self.gpu.as_mut() {
            if erreur {
                g.etat.accueil.erreur = Some(m.clone());
            }
            g.etat.message = m;
        } else {
            eprintln!("{m}");
        }
    }
}

/// **Les vues enregistrées du monde qu'on ouvre**, relues de leur fichier
/// (la fixture n'en a pas), et rend le fichier où les garder — `None` s'il
/// n'a pas pu se lire : on n'écrit jamais par-dessus ce qu'on n'a pas lu.
fn reprendre_vues(e: &mut Etat, fichier: Option<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    let lu = fichier
        .as_deref()
        .map_or(tf_app::vues::Lecture::Absent, tf_app::vues::lire);
    let garder = lu.laisse_ecrire();
    e.reprendre_vues(lu);
    fichier.filter(|_| garder)
}

/// **Écrit les vues si elles ont changé** — ou, `en_partant`, toujours, la
/// vue active retenant d'abord où l'on est. Un échec se DIT : des vues qu'on
/// croit gardées et qui ne le sont pas ne se découvriraient qu'au lancement
/// suivant.
fn garder_vues(e: &mut Etat, fichier: Option<&std::path::Path>, en_partant: bool) {
    let texte = if en_partant {
        Some(e.vues_en_partant())
    } else {
        e.vues_a_garder()
    };
    if let (Some(f), Some(t)) = (fichier, texte) {
        if let Err(err) = tf_app::vues::ecrire(f, &t) {
            e.message = format!("vues : {} — {err}", f.display());
        }
    }
}

/// **Les notes du monde qu'on ouvre**, relues de leur fichier, et le
/// fichier où les garder — `None` s'il n'a pas pu se lire, comme les vues.
fn reprendre_notes(
    e: &mut Etat,
    fichier: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    let lu = fichier.as_deref().map_or(
        tf_app::fichier_de_monde::Lecture::Absent,
        tf_app::notes::lire,
    );
    let garder = lu.laisse_ecrire();
    e.reprendre_notes(lu);
    fichier.filter(|_| garder)
}

/// **Écrit les notes si elles ont changé.** Un échec se DIT, comme pour les
/// vues.
fn garder_notes(e: &mut Etat, fichier: Option<&std::path::Path>) {
    if let (Some(f), Some(t)) = (fichier, e.notes_a_garder()) {
        if let Err(err) = tf_app::notes::ecrire(f, &t) {
            e.message = format!("notes : {} — {err}", f.display());
        }
    }
}

/// **La disposition des fenêtres de la dernière fois**, et son fichier —
/// `None` s'il n'a pas pu se LIRE : on n'écrit jamais par-dessus ce qu'on
/// n'a pas lu. Illisible, il part de côté et le message le dit.
fn reprendre_disposition(e: &mut Etat, seances: &std::path::Path) -> Option<std::path::PathBuf> {
    use tf_app::fichier_de_monde::{lire, Lecture};
    let f = tf_app::disposition::fichier(seances)?;
    match lire(&f, tf_app::disposition::Disposition::decoder) {
        Lecture::Lues((d, noms)) => e.reprendre_disposition(d, noms),
        Lecture::Absent => {}
        Lecture::Illisible(p) => {
            e.message = format!(
                "disposition des fenêtres illisible, mise de côté ({}) — disposition par défaut",
                p.display()
            );
        }
        Lecture::Inaccessible(m) => {
            e.message = format!("disposition des fenêtres : {m} — elle ne sera pas gardée");
            return None;
        }
    }
    Some(f)
}

/// Écrit la disposition si elle a changé depuis la dernière écriture. Un
/// échec se DIT, et ne se répète pas à chaque seconde : ce qui a échoué est
/// retenu comme écrit.
fn garder_disposition(e: &Etat, fichier: Option<&std::path::Path>, ecrite: &mut String) {
    let Some(f) = fichier else { return };
    let t = e.disposition.encoder(&e.noms_des_vues());
    if t != *ecrite {
        if let Err(err) = tf_app::fichier_de_monde::ecrire(f, &t) {
            eprintln!("disposition : {} — {err}", f.display());
        }
        *ecrite = t;
    }
}

/// **Les favoris et les palettes de la dernière fois**, et leur fichier,
/// sous les mêmes règles que la disposition.
fn reprendre_palettes(e: &mut Etat, seances: &std::path::Path) -> Option<std::path::PathBuf> {
    use tf_app::fichier_de_monde::{lire, Lecture};
    let f = tf_app::palettes::fichier(seances)?;
    match lire(&f, tf_app::palettes::Palettes::decoder) {
        Lecture::Lues(p) => e.palettes = p,
        Lecture::Absent => {}
        Lecture::Illisible(p) => {
            e.message = format!("palettes illisibles, mises de côté ({})", p.display());
        }
        Lecture::Inaccessible(m) => {
            e.message = format!("palettes : {m} — elles ne seront pas gardées");
            return None;
        }
    }
    Some(f)
}

/// Écrit les palettes si elles ont changé. Un échec se DIT.
fn garder_palettes(e: &mut Etat, fichier: Option<&std::path::Path>) {
    if !std::mem::take(&mut e.palettes_a_ecrire) {
        return;
    }
    let Some(f) = fichier else { return };
    if let Err(err) = tf_app::fichier_de_monde::ecrire(f, &e.palettes.encoder()) {
        e.message = format!("palettes : {} — {err}", f.display());
    }
}

/// Ce que l'accueil propose : les saves des installations, et les récents.
fn explorer(d: &Depart) -> tf_app::accueil::Accueil {
    let recents = d
        .seances
        .as_deref()
        .and_then(tf_app::accueil::fichier_recents)
        .map(|f| tf_app::accueil::lire_recents(&f))
        .unwrap_or_default();
    tf_app::accueil::Accueil::explorer(&d.installations, d.seances.as_deref(), &recents)
}

/// Le titre de la fenêtre dit ce qui est ouvert : deux fenêtres sur deux
/// mondes se confondent sinon dans la barre des tâches.
fn titre(o: &scene::Ouvert) -> String {
    if o.editable() {
        let nom = std::path::Path::new(&o.nom)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| o.nom.clone());
        format!("titiforge — {nom}")
    } else {
        "titiforge".into()
    }
}

/// **Une touche de winit, telle que les gestes la comprennent.**
///
/// Les CHIFFRES par leur position physique : la rangée du haut d'un AZERTY
/// donne « & é " » sans Maj, et la barre se lit pourtant à la position, comme
/// dans le jeu. Les LETTRES par ce qu'elles écrivent (`logical_key`, que Ctrl
/// ne change pas) : Ctrl+Z doit annuler sur un AZERTY, où la touche Z est à
/// la place du W — lue par sa position, elle FAISAIT AVANCER la caméra.
fn touche_de(ev: &winit::event::KeyEvent) -> Option<Touche> {
    if let PhysicalKey::Code(c) = ev.physical_key {
        let chiffre = match c {
            KeyCode::Digit0 | KeyCode::Numpad0 => Some(0),
            KeyCode::Digit1 | KeyCode::Numpad1 => Some(1),
            KeyCode::Digit2 | KeyCode::Numpad2 => Some(2),
            KeyCode::Digit3 | KeyCode::Numpad3 => Some(3),
            KeyCode::Digit4 | KeyCode::Numpad4 => Some(4),
            KeyCode::Digit5 | KeyCode::Numpad5 => Some(5),
            KeyCode::Digit6 | KeyCode::Numpad6 => Some(6),
            KeyCode::Digit7 | KeyCode::Numpad7 => Some(7),
            KeyCode::Digit8 | KeyCode::Numpad8 => Some(8),
            KeyCode::Digit9 | KeyCode::Numpad9 => Some(9),
            _ => None,
        };
        if let Some(n) = chiffre {
            return Some(Touche::Chiffre(n));
        }
        match c {
            KeyCode::Enter | KeyCode::NumpadEnter => return Some(Touche::Entree),
            KeyCode::Backspace => return Some(Touche::Retour),
            KeyCode::Delete => return Some(Touche::Suppr),
            KeyCode::Escape => return Some(Touche::Echap),
            KeyCode::NumpadComma | KeyCode::NumpadDecimal => return Some(Touche::Virgule),
            KeyCode::F1 => return Some(Touche::Fonction(1)),
            KeyCode::F2 => return Some(Touche::Fonction(2)),
            KeyCode::F3 => return Some(Touche::Fonction(3)),
            KeyCode::F4 => return Some(Touche::Fonction(4)),
            KeyCode::F5 => return Some(Touche::Fonction(5)),
            KeyCode::F6 => return Some(Touche::Fonction(6)),
            KeyCode::F7 => return Some(Touche::Fonction(7)),
            KeyCode::F8 => return Some(Touche::Fonction(8)),
            KeyCode::F9 => return Some(Touche::Fonction(9)),
            KeyCode::F10 => return Some(Touche::Fonction(10)),
            KeyCode::F11 => return Some(Touche::Fonction(11)),
            KeyCode::F12 => return Some(Touche::Fonction(12)),
            KeyCode::PageUp => return Some(Touche::PageHaut),
            KeyCode::PageDown => return Some(Touche::PageBas),
            _ => {}
        }
    }
    match &ev.logical_key {
        Key::Named(NamedKey::Enter) => Some(Touche::Entree),
        Key::Named(NamedKey::Backspace) => Some(Touche::Retour),
        Key::Named(NamedKey::Delete) => Some(Touche::Suppr),
        Key::Named(NamedKey::Escape) => Some(Touche::Echap),
        Key::Character(s) => {
            let mut it = s.chars();
            match (it.next(), it.next()) {
                // Le point-virgule est à la place de la virgule sur un
                // AZERTY : les deux séparent les dimensions d'un rectangle.
                (Some(',' | ';'), None) => Some(Touche::Virgule),
                (Some(c), None) if c.is_alphabetic() => {
                    Some(Touche::Lettre(c.to_lowercase().next().unwrap_or(c)))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Le modèle de caméra : le champ de vision et les plans du vol. Une seule
/// fonction : deux copies finiraient par donner deux champs de vision.
fn modele_de_camera() -> tf_render::Camera {
    tf_render::Camera {
        fov: 50f32.to_radians(),
        proche: 0.1,
        loin: 4096.0,
        ..Default::default()
    }
}

/// **Où la vue ACTIVE se dessine** : dans quelle fenêtre, et sa zone en
/// pixels — là où la dernière image l'a posée. `None` tant qu'aucune image ne
/// l'a placée.
fn cadre_actif(g: &Gpu) -> Option<(Ou, tf_render::Zone)> {
    let id = g.etat.vue_active;
    if let Some(k) = g.vitres.iter().position(|v| v.vue == id) {
        return Some((Ou::Vitre(k), zone_de(g.vitres[k].cadre, 1.0)));
    }
    let c = g.etat.cadre_de_l_active()?;
    Some((Ou::Principale, zone_de(c, g.egui.pixels_per_point())))
}

/// La zone de la vue active, ou toute la fenêtre de l'application si aucune
/// image ne l'a encore placée.
fn zone_active(g: &Gpu) -> tf_render::Zone {
    cadre_actif(g).map_or(
        tf_render::Zone::entiere(g.config.width, g.config.height),
        |(_, z)| z,
    )
}

fn origine_de_la_vue(g: &Gpu) -> [f32; 2] {
    let z = zone_active(g);
    [z.x as f32, z.y as f32]
}

fn taille_de_la_vue(g: &Gpu) -> [u32; 2] {
    let z = zone_active(g);
    [z.largeur.max(1), z.hauteur.max(1)]
}

/// **Un point de la fenêtre `ou`, en coordonnées normalisées de la vue
/// active** — `None` si la vue active est dans une autre fenêtre. Hors de
/// son cadre il rend des valeurs au-delà de ±1 : un geste tenu suit la
/// souris même quand elle déborde.
fn ndc_du_point(g: &Gpu, ou: Ou, p: (f64, f64)) -> Option<[f32; 2]> {
    let (ici, z) = cadre_actif(g).unwrap_or((Ou::Principale, zone_active(g)));
    (ici == ou).then(|| {
        tf_render::ndc_du_pixel(
            [p.0 as f32 - z.x as f32, p.1 as f32 - z.y as f32],
            [z.largeur.max(1), z.hauteur.max(1)],
        )
    })
}

/// **La souris, en coordonnées normalisées de la vue active** — `None` si
/// elle n'est pas dans sa fenêtre.
fn ndc_de_la_souris(g: &Gpu) -> Option<[f32; 2]> {
    ndc_du_point(g, g.souris_ici, g.souris?)
}

/// **Le curseur SUR LA SCÈNE de la vue active** : `None` quand la souris est
/// hors de son cadre, ou que quelque chose d'egui la couvre — une fenêtre
/// flottante, un menu, une bulle, un repère. La visée ne suit que ce qui
/// montre le monde.
fn curseur_sur_scene(g: &Gpu) -> Option<[f32; 2]> {
    let p = g.souris?;
    let (ici, z) = cadre_actif(g)?;
    if ici != g.souris_ici {
        return None;
    }
    let dedans = p.0 >= z.x as f64
        && p.0 < (z.x + z.largeur) as f64
        && p.1 >= z.y as f64
        && p.1 < (z.y + z.hauteur) as f64;
    let libre = match ici {
        Ou::Principale => {
            let k = g.egui.pixels_per_point();
            interface::sur_le_fond(&g.egui, egui::pos2(p.0 as f32 / k, p.1 as f32 / k))
        }
        Ou::Vitre(k) => !g.vitres[k].egui.is_pointer_over_area(),
    };
    if !(dedans && libre) {
        return None;
    }
    ndc_du_point(g, ici, p)
}

/// **La vue sous la souris**, dans la fenêtre `ou` : une fenêtre de vue n'en
/// montre qu'une ; dans celle de l'application, celle dont la scène est sous
/// le point — pas une fenêtre d'outils qui la couvrirait.
fn vue_sous_la_souris(g: &Gpu, ou: Ou, p: (f64, f64)) -> Option<u32> {
    match ou {
        Ou::Vitre(k) => g.vitres.get(k).map(|v| v.vue),
        Ou::Principale => {
            let k = g.egui.pixels_per_point();
            let pos = egui::pos2(p.0 as f32 / k, p.1 as f32 / k);
            interface::vue_sous_la_souris(&g.egui, &g.etat, pos)
        }
    }
}

/// **Au-dessus de la scène d'une vue, egui n'a rien à prendre.** La zone des
/// fenêtres couvre toute la fenêtre de l'application, et egui-winit déclare
/// « consommé » tout ce qui la survole : sans ce trou, aucun outil ne
/// recevrait plus un clic. Un glisser qu'egui a commencé (un séparateur, un
/// curseur) reste à lui.
fn liberer_sur_les_vues(g: &Gpu, ev: &WindowEvent, pris: bool) -> bool {
    if !pris || g.egui.is_using_pointer() {
        return pris;
    }
    let p = match ev {
        WindowEvent::CursorMoved { position, .. } => (position.x, position.y),
        WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } => {
            match g.souris.filter(|_| g.souris_ici == Ou::Principale) {
                Some(p) => p,
                None => return pris,
            }
        }
        _ => return pris,
    };
    vue_sous_la_souris(g, Ou::Principale, p).is_none()
}

/// La caméra de la vue active et le rapport d'image de SA zone. Deux
/// endroits en avaient besoin, et les recopier aurait fini par donner deux
/// champs de vision différents selon le geste.
fn vue_courante(g: &Gpu) -> (tf_render::Camera, f32) {
    let z = zone_active(g);
    let aspect = z.largeur.max(1) as f32 / z.hauteur.max(1) as f32;
    // Le vol ou le plan : c'est l'état qui le sait. Le modèle ne porte que
    // le champ de vision et les plans du vol.
    (g.etat.camera(&modele_de_camera()), aspect)
}

/// Ramasse ce que le fil a rendu, et le met à l'écran.
///
/// **Ne bloque jamais** : c'est toute la raison d'être du fil. Une réponse qui
/// n'est pas encore là ne coûte rien, et l'image suivante la trouvera.
fn ramasser(m: &mut Option<Moteur>, e: &mut Etat) -> Vec<tf_world::BBox> {
    let Some(moteur) = m.as_mut() else {
        return Vec::new();
    };
    let mut bouge = Vec::new();
    for r in moteur.recevoir() {
        // Une SÉLECTION rendue par le fil — la baguette — se combine à celle
        // qui existe : c'est l'état qui le fait, et qui le dit.
        if let tf_app::moteur::Reponse::Selection {
            cases,
            texte,
            combinaison,
        } = r
        {
            e.recevoir_selection(cases, combinaison, &texte);
            continue;
        }
        // Les plans du tampon, lus : leurs tailles servent à l'aperçu.
        if let tf_app::moteur::Reponse::Plans(plans) = r {
            e.recevoir_plans(plans);
            continue;
        }
        // Une nomenclature : la dernière demandée se montre, et le dit.
        if let tf_app::moteur::Reponse::Nomenclature { numero, releve } = r {
            e.recevoir_nomenclature(numero, releve.map(|r| *r));
            continue;
        }
        // Une fuite se MONTRE ; une écriture efface la marque d'avant — et
        // rend périmée la nomenclature de la sélection.
        e.suivre_fuite(&r);
        e.suivre_nomenclature(&r);
        e.message = r.texte();
        // Un export vient peut-être d'écrire dans un dossier que la liste
        // d'import montre, un rangement dans la bibliothèque : elles se
        // relisent, pour qu'il y soit.
        if matches!(r, tf_app::moteur::Reponse::Note(_)) {
            e.chercher_fichiers();
            e.relire_plans();
        }
        // **Des zones, donc des blocs ont changé.** C'est le seul critère :
        // une opération qui n'a rien écrit n'en rend pas, et remailler pour
        // rien coûterait la zone entière à chaque clic.
        bouge.extend_from_slice(r.zones());
    }
    bouge
}

/// D'où l'on regarde, et vers où — les deux seules choses que le pilote a
/// besoin de savoir de la caméra.
///
/// Le pilote ne connaît pas `tf_render` : lui passer une `Camera` lui ferait
/// connaître le rendu pour deux vecteurs, et le rendrait intestable sans lui.
fn ou_regarde(cam: &tf_render::Camera) -> (tf_world::coords::BlockPos, [f32; 3]) {
    let oeil = tf_world::coords::BlockPos::new(
        cam.oeil[0].floor() as i32,
        cam.oeil[1].floor() as i32,
        cam.oeil[2].floor() as i32,
    );
    let regard = [
        cam.cible[0] - cam.oeil[0],
        cam.cible[1] - cam.oeil[1],
        cam.cible[2] - cam.oeil[2],
    ];
    (oeil, regard)
}

/// Envoie ce que l'interface a demandé pendant l'image — et note les blocs
/// qu'elle pose ou vise : ce sont les récents du sélecteur, gardés d'un
/// lancement à l'autre à côté des séances.
fn envoyer(m: &mut Option<Moteur>, e: &mut Etat, seances: Option<&std::path::Path>) {
    let Some(demande) = e.demande.take() else {
        return;
    };
    if let tf_app::moteur::Commande::Appliquer { op, params, .. } = &demande {
        let noue = tf_ops::catalogue::descripteur(op)
            .is_some_and(|d| e.nuancier.utiliser_params(d, params));
        if noue {
            noter_blocs(e, seances);
        }
    }
    let Some(moteur) = m else {
        e.message = "la fixture n'a pas de save derrière elle — « Ouvrir un \
                     monde… », en haut à gauche"
            .into();
        return;
    };
    if !moteur.envoyer(demande) {
        e.message = "le moteur s'est arrêté".into();
    }
}

/// Écrit les blocs récents. Un échec n'arrête rien — perdre la liste des
/// récents ne vaut pas une opération refusée — mais il se DIT.
fn noter_blocs(e: &mut Etat, seances: Option<&std::path::Path>) {
    let Some(f) = seances.and_then(tf_app::nuancier::fichier_blocs) else {
        return;
    };
    let ecrit = f
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&f, e.nuancier.recents_en_texte()));
    if let Err(err) = ecrit {
        e.message = format!("blocs récents non gardés ({}) : {err}", f.display());
    }
}

/// **Ce que le GPU dessine rattrape le monde** — sans le refaire.
///
/// Les arènes n'envoient que ce qu'elles ont réécrit (`synchroniser`) ; un
/// rechargement leur donne des arènes neuves, sales de bout en bout, et tout
/// repart sans qu'on ait à le dire. L'atlas, lui, ne remonte que s'il a
/// changé : un bloc qui apparaît pour la première fois amène sa texture, et
/// garder l'ancien afficherait la mauvaise tuile.
///
/// Reconstruire la scène ici, comme avant, renvoyait tout le monde au GPU,
/// recompilait les deux pipelines et remontait l'atlas avec ses mips — à
/// chaque image où une cellule arrivait.
fn regarnir(g: &mut Gpu, o: &mut scene::Ouvert) {
    let cle = cle_atlas(o);
    if cle != g.atlas_monte {
        g.scene
            .changer_atlas(&monter_atlas(&g.appareil, &o.monde.atlas));
        g.atlas_monte = cle;
    }
    let t = std::time::Instant::now();
    let m = &mut o.monde;
    g.scene
        .synchroniser(&mut m.arene, &mut m.modeles, &mut m.fluides);
    tf_app::scene::phase("gpu", t);
}

/// Ce qui dit si l'atlas monté est encore le bon — voir `Gpu::atlas_monte`.
fn cle_atlas(o: &scene::Ouvert) -> (u32, usize, u32) {
    (o.rechargements, o.monde.atlas.len(), o.monde.atlas.cote)
}

fn monter_atlas(app: &Appareil, a: &tf_assets::Atlas) -> AtlasGpu {
    AtlasGpu::avec_mips(app, a.cote, a.len() as u32, &a.pyramide())
}
/// **Le vol au clavier.** Maj descend, comme dans le jeu — sauf pendant que
/// la molette est enfoncée : Maj y fait le PANORAMIQUE, et la vue plongeait
/// en même temps qu'elle glissait.
fn voler(g: &mut Gpu) {
    let v = 0.6;
    let a = (g.avance[0] as i32 - g.avance[1] as i32) as f32;
    let c = (g.avance[3] as i32 - g.avance[2] as i32) as f32;
    let descend = g.avance[5] && !g.tourne;
    let h = (g.avance[4] as i32 - descend as i32) as f32;
    if a != 0.0 || c != 0.0 || h != 0.0 {
        g.etat.voler(a * v, c * v, h * v);
    }
}

/// **Ce que le monde ouvert change à la visée et au cadrage** : le plan de
/// référence d'un monde vide, et, s'il n'y a rien à cadrer, un carré de ce
/// plan autour de là où l'on joue. Une fonction pour les deux chemins
/// d'ouverture — le lancement et l'accueil —, sinon l'un finirait par cadrer
/// le vide et l'autre un cube à l'origine.
fn regler_pour_le_monde(g: &mut Gpu, m: &scene::Monde, niveau: Option<&tf_world::niveau::Niveau>) {
    g.etat.regler_pour_le_monde(niveau);
    if let Some((a, b)) = tf_app::etat::cadre_du_vide(
        m.bornes_d_ouverture(),
        g.etat.plan.hauteur(),
        niveau.and_then(|n| n.ou_regarder()),
    ) {
        let aspect = g.config.width as f32 / g.config.height.max(1) as f32;
        g.etat.cadrer(a, b, aspect);
    }
}

fn preparer(f: &Arc<Window>, o: &mut scene::Ouvert) -> Result<Gpu, String> {
    let appareil = Appareil::ouvrir().map_err(|e| format!("pas d'adaptateur : {e}"))?;
    let surface = appareil
        .instance
        .create_surface(f.clone())
        .map_err(|e| format!("surface : {e}"))?;
    let config = configurer_surface(&appareil, &surface, f.inner_size())?;

    // **Une scène VIDE, rattrapée par la synchronisation** : c'est le même
    // chemin que toutes les images suivantes, et rien ne part deux fois — une
    // scène remplie d'un coup laisserait les arènes sales, et la première
    // arrivée renverrait le monde entier.
    let mut scene = Scene::vide(
        &appareil,
        &monter_atlas(&appareil, &o.monde.atlas),
        config.format,
    );
    scene.synchroniser(
        &mut o.monde.arene,
        &mut o.monde.modeles,
        &mut o.monde.fluides,
    );
    let atlas_monte = cle_atlas(o);
    let m = &o.monde;
    let egui = egui::Context::default();
    // L'habit AVANT la première image : posé à la première, il ferait
    // clignoter les polices d'egui le temps d'une image.
    tf_app::habit::installer(&egui, tf_app::habit::Theme::default());
    let etat_egui = egui_winit::State::new(
        egui.clone(),
        egui::ViewportId::ROOT,
        f.as_ref(),
        None,
        None,
        None,
    );
    let peintre = egui_wgpu::Renderer::new(&appareil.device, config.format, None, 1, false);
    let aspect = config.width as f32 / config.height as f32;
    let profondeur = tf_render::scene::profondeur(&appareil, config.width, config.height);
    Ok(Gpu {
        profondeur,
        etat: Etat::cadre(m.min, m.max, aspect),
        appareil,
        surface,
        config,
        scene,
        egui,
        etat_egui,
        peintre,
        avance: [false; 6],
        tourne: false,
        maj: false,
        ctrl: false,
        alt: false,
        souris: None,
        souris_ici: Ou::Principale,
        enfonces: [false; 2],
        vitres: Vec::new(),
        double_molette: tf_app::gestes::DoubleClic::default(),
        horloge: std::time::Instant::now(),
        atlas_monte,
    })
}

fn dessiner(f: &Arc<Window>, g: &mut Gpu, m: &scene::Monde) -> Result<(), String> {
    let image = g
        .surface
        .get_current_texture()
        .map_err(|e| format!("surface : {e}"))?;
    let vue = image
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    // La visée, avec la caméra de la vue ACTIVE et la souris lue dans SON
    // cadre — celui que la dernière image lui a donné, où qu'il soit.
    let (camera, aspect) = vue_courante(g);
    let curseur = curseur_sur_scene(g);
    g.etat
        .relever_vise(&camera, aspect, curseur, 256.0, &m.solide());
    g.etat.nommer_vise(|c| m.etat_en(c.x, c.y, c.z));
    // La face que l'Extruder survole : relue seulement quand la scène ou la
    // case visée la rendent fausse.
    g.etat
        .relever_face(m.version(), |c, d, r| m.face(c, d, r.critere, r.limite));
    // Un trait de pinceau suit la visée de CETTE image : il relie la case
    // d'avant à celle-ci, donc un geste rapide reste un trait continu.
    g.etat.prolonger_trait();
    let calque = scene::calque(&g.etat, &camera, m);
    g.scene.poser_lignes(&calque.lignes);

    // **L'interface d'abord** : c'est elle qui range les fenêtres, donc qui
    // dit où chaque vue se dessine À CETTE IMAGE.
    let entree = g.etat_egui.take_egui_input(f.as_ref());
    let sortie = g
        .egui
        .run(entree, |ctx| interface::dessiner(ctx, &mut g.etat));
    g.etat_egui
        .handle_platform_output(f.as_ref(), sortie.platform_output.clone());

    // **La scène, vue par vue**, chacune dans son cadre et avec sa caméra ;
    // la première efface, les suivantes gardent ce que les autres ont
    // dessiné. Le calque de lignes est le même pour toutes : chacune le
    // découpe à son champ.
    let taille = (g.config.width, g.config.height);
    let k = sortie.pixels_per_point;
    let modele = modele_de_camera();
    let mut effacer = true;
    for (id, c) in g.etat.cadres_des_vues.clone() {
        let z = zone_de(c, k);
        let (Some(cam), Some(_)) = (g.etat.camera_de(id, &modele), z.dans(taille.0, taille.1))
        else {
            continue;
        };
        g.scene
            .dessiner_zone(&vue, &g.profondeur, taille, z, &cam, effacer);
        effacer = false;
    }
    peindre_egui(
        &g.appareil,
        &g.egui,
        &mut g.peintre,
        &vue,
        taille,
        sortie,
        effacer,
    );
    image.present();
    Ok(())
}

/// **Peint egui par-dessus ce que la scène a laissé** — ou sur le fond si
/// aucune vue ne s'est dessinée (`effacer`).
fn peindre_egui(
    appareil: &Appareil,
    egui: &egui::Context,
    peintre: &mut egui_wgpu::Renderer,
    vue: &wgpu::TextureView,
    (largeur, hauteur): (u32, u32),
    sortie: egui::FullOutput,
    effacer: bool,
) {
    let primitives = egui.tessellate(sortie.shapes, sortie.pixels_per_point);
    let desc = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [largeur, hauteur],
        pixels_per_point: sortie.pixels_per_point,
    };
    let mut enc = appareil
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("egui"),
        });
    // Les deltas de CETTE image : l'atlas de polices arrive dans le premier,
    // et un delta sauté laisse toutes les images suivantes référencer une
    // texture jamais montée — sans erreur, et sans rien dessiner.
    for (id, delta) in &sortie.textures_delta.set {
        peintre.update_texture(&appareil.device, &appareil.queue, *id, delta);
    }
    peintre.update_buffers(
        &appareil.device,
        &appareil.queue,
        &mut enc,
        &primitives,
        &desc,
    );
    {
        let load = if effacer {
            wgpu::LoadOp::Clear(tf_render::scene::FOND)
        } else {
            wgpu::LoadOp::Load
        };
        let mut passe = enc
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: vue,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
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
    appareil.queue.submit([enc.finish()]);
    for id in &sortie.textures_delta.free {
        peintre.free_texture(id);
    }
}

/// **Dessine une fenêtre de vue** : sa barre, puis la scène sous elle avec la
/// caméra de sa vue. La visée de l'active se relève dans l'image de la
/// fenêtre de l'application, avec la souris lue ici : une seule visée.
fn dessiner_vitre(g: &mut Gpu, k: usize) -> Result<(), String> {
    let Gpu {
        appareil,
        scene,
        etat,
        vitres,
        ..
    } = g;
    let v = &mut vitres[k];
    let image = v
        .surface
        .get_current_texture()
        .map_err(|e| format!("surface : {e}"))?;
    let vue = image
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let id = v.vue;
    let entree = v.etat_egui.take_egui_input(v.fenetre.as_ref());
    let mut cadre = egui::Rect::NOTHING;
    let sortie = v.egui.run(entree, |ctx| {
        cadre = interface::dessiner_fenetre_de_vue(ctx, etat, id);
    });
    v.etat_egui
        .handle_platform_output(v.fenetre.as_ref(), sortie.platform_output.clone());
    let kk = sortie.pixels_per_point;
    v.cadre = [
        cadre.left() * kk,
        cadre.top() * kk,
        cadre.width() * kk,
        cadre.height() * kk,
    ];
    let taille = (v.config.width, v.config.height);
    let z = zone_de(v.cadre, 1.0);
    let mut effacer = true;
    if let (Some(cam), Some(_)) = (
        etat.camera_de(id, &modele_de_camera()),
        z.dans(taille.0, taille.1),
    ) {
        scene.dessiner_zone(&vue, &v.profondeur, taille, z, &cam, true);
        effacer = false;
    }
    peindre_egui(
        appareil,
        &v.egui,
        &mut v.peintre,
        &vue,
        taille,
        sortie,
        effacer,
    );
    image.present();
    Ok(())
}

/// **Les fenêtres de vue suivent l'état** : une vue rattachée ou fermée perd
/// la sienne, une vue détachée en reçoit une. Appelé à chaque image de la
/// fenêtre de l'application, qui fait aussi redessiner les autres.
fn gerer_les_vitres(evb: &ActiveEventLoop, g: &mut Gpu) {
    let detachees = g.etat.vues_detachees();
    g.vitres.retain(|v| detachees.contains(&v.vue));
    for id in std::mem::take(&mut g.etat.a_detacher) {
        if g.vitres.iter().any(|v| v.vue == id) || !detachees.contains(&id) {
            continue;
        }
        match ouvrir_vitre(evb, g, id) {
            Ok(v) => g.vitres.push(v),
            Err(m) => {
                g.etat.message = m;
                g.etat.detacher_vue(id, false);
            }
        }
    }
    for v in &g.vitres {
        v.fenetre.request_redraw();
    }
}

/// **Ouvre la fenêtre d'une vue** — sa surface sur le MÊME appareil, au même
/// format que la fenêtre de l'application : la scène n'a qu'un jeu de
/// pipelines, compilés pour ce format.
fn ouvrir_vitre(evb: &ActiveEventLoop, g: &Gpu, id: u32) -> Result<Vitre, String> {
    let attrs = Window::default_attributes()
        .with_title(format!("titiforge — {}", g.etat.nom_de_vue(id)))
        .with_inner_size(winit::dpi::LogicalSize::new(960.0, 640.0));
    let f = Arc::new(
        evb.create_window(attrs)
            .map_err(|e| format!("fenêtre de vue impossible : {e}"))?,
    );
    let surface = g
        .appareil
        .instance
        .create_surface(f.clone())
        .map_err(|e| format!("surface de la vue : {e}"))?;
    let config = configurer_surface(&g.appareil, &surface, f.inner_size())?;
    if config.format != g.config.format {
        return Err(format!(
            "cet écran veut un autre format d'image ({:?}, la fenêtre {:?}) — la vue reste \
             parmi les fenêtres",
            config.format, g.config.format
        ));
    }
    let profondeur = tf_render::scene::profondeur(&g.appareil, config.width, config.height);
    let egui = egui::Context::default();
    tf_app::habit::installer(&egui, g.etat.habit);
    let etat_egui = egui_winit::State::new(
        egui.clone(),
        egui::ViewportId::ROOT,
        f.as_ref(),
        None,
        None,
        None,
    );
    let peintre = egui_wgpu::Renderer::new(&g.appareil.device, config.format, None, 1, false);
    let cadre = [0.0, 0.0, config.width as f32, config.height as f32];
    Ok(Vitre {
        fenetre: f,
        surface,
        config,
        profondeur,
        egui,
        etat_egui,
        peintre,
        vue: id,
        cadre,
    })
}

/// **Configure une surface** : sa taille, et un format sRGB NÉGOCIÉ.
fn configurer_surface(
    appareil: &Appareil,
    surface: &wgpu::Surface<'static>,
    t: winit::dpi::PhysicalSize<u32>,
) -> Result<wgpu::SurfaceConfiguration, String> {
    let mut config = surface
        .get_default_config(&appareil.adaptateur, t.width.max(1), t.height.max(1))
        .ok_or("format de surface non supporté")?;
    // **Le format se NÉGOCIE, il ne se force pas.** Sur X11 avec le pilote
    // logiciel, la surface ne propose que `Bgra8UnormSrgb` : lui imposer le
    // format du hors-écran fait paniquer wgpu à la configuration. Trouvé par
    // un simple essai sous Xvfb — aucun test de rendu ne pouvait le voir,
    // puisqu'ils dessinent tous dans une texture qu'on choisit.
    //
    // Ce qui ne se négocie PAS est le sRGB : un format linéaire ferait sortir
    // toutes les couleurs autrement, sans la moindre erreur.
    let formats = surface.get_capabilities(&appareil.adaptateur).formats;
    config.format = *formats
        .iter()
        .find(|f| f.is_srgb())
        .ok_or("aucun format sRGB proposé par la surface")?;
    config.view_formats = vec![config.format];
    surface.configure(&appareil.device, &config);
    Ok(config)
}

/// **Montre un dossier dans l'explorateur du système** — il naît d'abord
/// s'il n'existe pas encore : une bibliothèque vide est un dossier qui
/// n'a pas encore servi. La fenêtre ne l'attend pas : un fil à part le
/// RÉCOLTE quand il finit — sous Unix, un processus fils jamais attendu
/// reste dans la table des processus jusqu'à ce que l'éditeur se ferme, un
/// par clic.
fn montrer_dossier(d: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(d)?;
    let programme = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(programme)
        .arg(d)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|mut fils| {
            std::thread::spawn(move || {
                let _ = fils.wait();
            });
        })
}

/// **Ouvre une boîte de dialogue du système**, dans un fil à elle : la
/// fenêtre continue de se dessiner pendant qu'on choisit, et la réponse —
/// `None` si l'on a annulé — revient par le canal.
#[cfg(windows)]
fn ouvrir_dialogue(q: Parcourir) -> Receiver<(Parcourir, Option<std::path::PathBuf>)> {
    let (tx, rx) = channel();
    let lance = std::thread::Builder::new()
        .name("dialogue".into())
        .spawn(move || {
            let depuis = match &q {
                Parcourir::Monde { depuis }
                | Parcourir::Importer { depuis }
                | Parcourir::DossierDExport { depuis } => depuis.clone(),
            };
            let mut d = rfd::FileDialog::new();
            if let Some(p) = depuis.filter(|p| p.is_dir()) {
                d = d.set_directory(p);
            }
            let choisi = match &q {
                Parcourir::Monde { .. } => d
                    .set_title("Ouvrir un monde — le dossier qui contient level.dat")
                    .pick_folder(),
                Parcourir::Importer { .. } => {
                    let mut ext: Vec<&str> = tf_formats::Format::TOUS
                        .iter()
                        .map(|f| f.extension())
                        .collect();
                    ext.sort_unstable();
                    ext.dedup();
                    d.set_title("Importer un fichier d'échange")
                        .add_filter("Fichiers d'échange", &ext)
                        .add_filter("Tous les fichiers", &["*"])
                        .pick_file()
                }
                Parcourir::DossierDExport { .. } => {
                    d.set_title("Exporter dans le dossier…").pick_folder()
                }
            };
            let _ = tx.send((q, choisi));
        });
    if lance.is_err() {
        // Pas de fil, pas de dialogue : le canal se ferme, et la coque oublie
        // la demande au lieu d'attendre une réponse qui ne viendra pas.
        let (_, rx) = channel();
        return rx;
    }
    rx
}

/// Ailleurs que sous Windows, il n'y a pas de dialogue — et pas de bouton
/// (`Etat::dialogues_natifs`). Si une demande arrive quand même, elle
/// revient annulée.
#[cfg(not(windows))]
fn ouvrir_dialogue(q: Parcourir) -> Receiver<(Parcourir, Option<std::path::PathBuf>)> {
    let (tx, rx) = channel();
    let _ = tx.send((q, None));
    rx
}
