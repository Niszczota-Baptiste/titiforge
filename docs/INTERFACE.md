# L'interface de titiforge — la cible, et ce qui est fait

## La consigne

Donnée par l'utilisateur, à la reprise : une interface **moderne, aux couleurs
sobres, type Apple ou comme son site** ; l'application **sur le modèle
d'Axiom**, « juste avec un meilleur moteur » ; la partie **dessin sur le modèle
de Revit ou de SketchUp**. Puis, en 2027 : « fais bien la séparation entre le
mode Axiom et le mode dessin SketchUp », « prends en base le visuel d'Axiom »,
et deux vidéos de générateurs (sentiers, routes, terrains) « pour ajouter des
choses et améliorer le visuel ».

Ce document dit ce que ces trois phrases veulent dire ici, ce qui est fait, et
dans quel ordre vient le reste. Il ne décide rien du moteur : tout ce qui suit
est de la coque (`crates/tf-app`).

## 1. L'habit — fait

Tout vit dans `src/habit.rs`, installé par les DEUX hôtes (la fenêtre et la
capture) par la même fonction : une capture habillée autrement que la fenêtre
serait une image fausse de ce qu'on livre.

- **Trois thèmes**, choisis dans *Affichage › Thème* — et **l'Ardoise par
  défaut** depuis que la consigne a tranché : « prends en base le visuel
  d'Axiom ».
  - **Ardoise — comme Axiom** : un éditeur de monde — gris neutres presque
    opaques, contrôles DENSES (21 points, des coins de 4), titres de section
    en BANDEAU sur toute la largeur, qu'on replie d'un clic, comme les
    en-têtes des fenêtres d'outil d'Axiom. Nos polices, nos icônes, notre
    palette : c'est la disposition et la densité qu'on reprend, pas son
    dessin.
  - **Graphite — comme Apple** : le mode sombre de macOS — gris neutres, bleu
    système — avec l'ALLURE de ses applications pro (Final Cut, Logic,
    Xcode) : l'inspecteur à plat, une section sous un filet, des titres en
    demi-gras et en casse de phrase, un chevron qui replie, des contrôles de
    22 points et des coins de 6. La place va à la scène. Sans dominante : la
    couleur des blocs se juge sans qu'un cadre violet la tire.
  - **Nuit — comme le site** : les jetons de `titisite/src/site/app.css` repris
    tels quels — noir violet, lignes lavande, accent `#C9A8E8` — et son allure :
    des cartes, des étiquettes en petites capitales Space Mono. Les fonds sont
    un peu plus opaques que sur le site : ici ils se posent sur une scène 3D
    claire, pas sur un fond de nuit.
- **Un thème, deux tables** : sa `Palette` (les couleurs, par ce qu'elles
  veulent dire) et son `Allure` (tout ce qui n'est pas une couleur — forme des
  sections, manière d'écrire un titre, coins, densité). L'interface lit l'une
  et l'autre, elle ne compare jamais deux thèmes. Les règles de l'allure se
  testent : un contrôle n'est jamais plus rond que ce qui le contient, et le
  texte TIENT dans son contrôle — mesuré avec nos polices.
- **L'accent est réservé à ce qui est CHOISI** : l'outil du rail, la case de
  la barre de blocs, l'opération, le mode. Un titre de section, une icône
  d'en-tête, la barre de titre d'une fenêtre restent neutres — sinon l'accent
  ne désigne plus rien.
- **Chaque MODE a son accent**, dans chaque thème (`Theme::palette_du_mode`) :
  bleu au Monde, violet au Dessin — menthe sur le site, dont l'accent est déjà
  lavande. Tout ce qui est choisi le prend, le segment du commutateur aussi :
  on voit d'un coup d'œil dans quel mode on est. Seuls l'accent, l'accent
  plein et ce qui s'écrit dessus changent ; ce qu'une couleur VEUT DIRE (ok,
  attention, erreur) non — un test l'exige, et chaque accent tient 4,5:1 dans
  chaque thème.
- **Polices** : Pretendard (dessinée pour se lire comme la police système
  d'Apple, sa partie latine vient d'Inter — la police de texte du site — et
  elle couvre le hangeul), Space Mono pour les étiquettes de section et les
  nombres (la signature du site), icônes Phosphor. Provenance et licences :
  `crates/tf-app/polices/LISEZMOI.md`.
- **Le contraste se MESURE** : chaque texte de chaque thème tient 4,5:1 (la
  règle WCAG du texte courant) sur le fond qu'on VOIT — un panneau translucide
  posé devant une scène blanche comme devant une scène noire, une carte dans ce
  panneau, un élément choisi (`tests/habit.rs`). C'est ce qui a fait éclaircir
  le gris discret et le rouge du thème Graphite : ceux d'Apple tombaient à 4,4
  et 4,3:1 devant un ciel clair. Et la couleur qu'un élément choisi porte
  VRAIMENT se lit dans l'image faite (`tests/interface.rs`) : la case active
  de la barre de blocs écrivait l'accent sur le voile d'accent, 3,0:1.

## 1 bis. Deux modes, nettement séparés — fait

**Le MONDE** (`Mode::Edition`) s'édite comme dans Axiom : sélectionner — gauche
et droit posent les deux coins, la baguette, le pinceau, le lasso —, poser et
casser, peindre, sculpter, générer, coller, et les opérations de masse de
WorldEdit. **Le DESSIN** (`Mode::Conception`) construit comme SketchUp et
Revit : pousser-tirer, volumes, Suivre, murs, dalles, ouvertures, toits,
composants, cotes et notes, sur des niveaux.

- **Un outil n'est que dans un mode** (`Outil::mode`, exhaustif) : le prendre
  — au rail, par sa lettre, dans un menu — fait passer dans son mode. Le
  commutateur, en haut, dit les deux noms et porte l'accent de chacun.
- **Chaque mode retrouve ce qu'il avait en main** : revenir au Dessin rend le
  mur qu'on traçait, SES POINTS COMPRIS ; revenir au Monde rend le pinceau ou
  l'outil de sélection. Basculer ne lâche que ce que la main TENAIT (un
  tirage, ce qui était tapé) ; seul un autre outil du MÊME mode lâche les
  points de celui qu'il remplace. Les points qui attendent l'autre mode
  n'agissent pas : ni Entrée, ni Retour arrière, ni les chiffres.
- **Une seule question décide d'un clic, d'un aperçu, d'une fiche** :
  `Etat::outil_en_main` — l'outil, ou `None` quand c'est un outil de
  sélection. Elle a remplacé vingt-cinq `mode == Conception && outil == X`.
- **Les fenêtres suivent le mode** : au Monde les opérations de WorldEdit et
  la bibliothèque de plans ; au Dessin les niveaux et le navigateur de
  projet ; la sélection, l'historique, les échanges et la nomenclature dans
  les deux — chaque mode a sa disposition (« 1 quater »). Demander une
  fenêtre de l'autre mode y fait passer (`montrer_le_projet`,
  `montrer_la_bibliotheque`).

## 1 ter. Ce que les vidéos ont apporté — fait

- **Une icône pour chaque bloc** (`tf-assets/src/vignette.rs`) : le dessus et
  deux côtés en isométrie, texture par texture par la règle des uv du jeu,
  cuboïde par cuboïde du plus loin au plus proche — un escalier, une dalle,
  une chaise `minefield:*` se reconnaissent —, à plat pour une plante en
  croix. 2 447 icônes du pack du serveur en 270 ms, dessinées dans un fil à
  elles au chargement. La barre de blocs, le sélecteur, chaque champ de bloc
  et « Sous le curseur » les montrent.
- **La palette d'un mélange**, celle d'un générateur de sentiers : une grille
  d'icônes, chacune son poids ; la molette en met plus ou moins (Ctrl : dix),
  sans faire défiler l'inspecteur ; un clic retire ; une barre montre les
  PARTS, chaque bloc de sa couleur ; la recherche ajoute, « Assortir » ajoute
  le bloc du pack dont la couleur va le mieux avec le mélange (le plus proche
  en OKLab de sa moyenne, jamais un tirage : le même mélange propose le même
  bloc).
- **Des interrupteurs** à la place des cases à cocher (`Interrupteur`) : une
  glissière qui se remplit de l'accent du mode.
- **Pas encore** : les styles de sentier (route royale, chemin de campagne),
  leurs bords naturels, les lanternes le long du tracé, les ponts
  automatiques, et le compte de blocs avant de construire un chemin.

## 1 quater. Des fenêtres qu'on range, plusieurs vues, des favoris — fait

La consigne : « base-toi un peu plus sur le HUD d'Axiom », « l'utilisateur
peut personnaliser les bandeaux », « plusieurs vues sur plusieurs fenêtres de
son PC », « mettre des blocs en favoris ».

- **Tout est une FENÊTRE** (`disposition.rs`), comme les *windows* d'Axiom :
  un onglet à son nom, l'actif plein d'accent. On la déplace par son onglet,
  on la regroupe avec d'autres (dépôt au centre d'une feuille), on la pose à
  côté (dépôt sur un bord), on la fait FLOTTER au-dessus de la vue (clic
  droit › Faire flotter), on la ferme d'une croix et on la rouvre par le
  menu **Fenêtre** — là où on la cherche : près de ses voisines par défaut.
  *Fenêtre › Réinitialiser la disposition* rend celle du premier lancement.
- **Chaque mode a SA disposition.** Celle d'Axiom au Monde : les outils en
  grille et leurs options à gauche, la vue au milieu, à droite « Sous le
  curseur | Presse-papiers », « Palette | Catalogue », « Bloc actif »,
  « Historique | Sélection | Bibliothèque | Échanges | Nomenclature ». Au
  Dessin, « Élément », « Niveaux | Projet » prennent leur place. Une fenêtre
  qui n'a pas de sens dans un mode (les opérations au Dessin) n'y entre pas.
- **Gardée d'une séance à l'autre**, par utilisateur et pas par monde
  (`disposition.json`, à côté des blocs récents) ; un fichier qu'on ne sait
  pas relire part de côté, et l'on repart de la disposition par défaut.
- **Outils en grille** : autant de colonnes que la fenêtre en tient — étroite
  c'est le rail d'avant, large une grille. Ce qu'on allume dans la vue (plan,
  élévation, orbite, plan de référence, coupe, quadrillages) est posé SUR la
  vue active, en colonne à son bord droit.
- **Plusieurs vues** : *Fenêtre › Nouvelle vue* en ouvre une à côté de la
  principale — chacune son regard : perspective, plan, élévation, orbite. **La
  souris sur une vue la rend active** (jamais un bouton enfoncé : un geste se
  finit dans la vue où il a commencé) ; les gestes de caméra, la visée et les
  outils ne connaissent que l'active. Le plan de travail est PARTAGÉ : une vue
  en plan coupe au niveau où l'on bâtit, comme dans SketchUp.
- **Sur un autre écran** : *Fenêtre › Nouvelle vue dans une fenêtre*, ou le
  clic droit sur l'onglet d'une vue › *Dans une fenêtre du système* : elle
  devient une fenêtre à elle, qu'on glisse sur un autre moniteur ; sa barre
  dit son nom et porte « Rattacher ». Fermer cette fenêtre ferme la vue.
- **La Palette** : les blocs RÉCENTS, les FAVORIS — l'étoile d'un bloc, d'où
  qu'on le voie : le bloc actif, le catalogue, une case de la barre (clic
  droit), ce qui est sous le curseur — et des PALETTES NOMMÉES : « Nouvelle
  palette », remplie au clic droit d'un bloc (« Dans une palette »), vidée
  dans la barre d'un clic, renommée d'un double-clic. Gardées dans
  `palettes.txt`, relues au bit près.
- **Le Catalogue** (*Inventory*) : tous les blocs du pack en icônes,
  cherchés par leur nom ; un défilement qui ne dessine que les rangées à
  l'écran. Les **1 678 blocs du serveur y sont toujours**, avec leur nom
  français et leurs propriétés, embarqués depuis le codex du site
  (`minefield.rs`) — même quand le pack du serveur n'est pas là, et alors
  une tuile montre les initiales du bloc. La recherche lit aussi le nom
  français (« chaise »), et des **rayons** rangent comme le sélecteur du
  site : tous, Minecraft, Minefield, chaque catégorie.
- **Le Bloc actif** (*Active Block*) : l'icône, le nom, l'identifiant,
  l'étoile, la pipette, et les PROPRIÉTÉS d'état que le pack déclare —
  `facing`, `half`, `snowy`… — réglables d'un clic ; « — » laisse le jeu
  choisir.
- **Le Presse-papiers** (*Clipboard*) : ce qu'il tient, d'où, comment il se
  pose, et Copier, Couper, Coller, Ranger.
- **L'Opération** : la palette des opérations (« //smooth » en propose
  deux : *Lisser* et *Lisser en formes*) et la fiche de celle qu'on choisit,
  engendrée depuis son descripteur. Un choix « non / oui » s'y dessine en
  INTERRUPTEUR. La fiche de *Lisser en formes* dit aussi sa FAMILLE — le bloc
  plein, ses dalles, ses escaliers, ses quarts de bloc, chacun avec son icône
  et son nom, lus dans le pack par la règle du moteur — et ce qui manque ; une
  matière qui ne remplit pas sa case grise « Appliquer », avec la phrase du
  moteur.
- **Les formes partout**, un interrupteur dans la fiche de chaque outil qui
  pose ou travaille la matière, éteint par défaut : *Sculpter* « En formes »
  (Ctrl + gauche lisse en dalles, escaliers et quarts), *Peindre* et les
  fiches du mélange, du dégradé et du bruit « Garder les formes » (un
  escalier repeint reste un escalier), *Relief* et *Pente* « En formes » (la
  famille, ses genres et sa carte n'apparaissent qu'allumé), *Chemin* et
  *Forme* « Habiller en formes » — au huitième près, dessus, flancs et
  dessous —, *Texte* « Lettres au demi-bloc » (deux fois plus fines, en
  dalles et escaliers verticaux sur un mur), dans la famille du bloc EN
  MAIN ; le *Toit* « en formes » dans sa fiche de type : la matière, ses
  genres, la PENTE en demi-blocs par bloc, la carte de la famille figée
  dans le type. Chaque carte de famille est lue dans le pack par la même
  règle que le moteur.

**Écarts assumés.** Une vue ne flotte pas au-dessus des autres fenêtres : la
scène se rend SOUS l'interface, et une fenêtre flottante passerait sous les
panneaux qu'elle survole — pour une vue à part, la fenêtre du système. Les
vues ajoutées rouvrent sur ce que la principale montre : leur regard était
celui d'un monde que le fichier de disposition ne connaît pas. La résidence
(ce que le moteur charge) suit la vue ACTIVE. Pas de fenêtres *World
Properties* ni *Tool Masks* : le moteur n'a pas encore ce qu'elles règlent.

## 2. La disposition d'Axiom — faite pour la charpente

Lu dans la documentation d'Axiom (`axiomdocs.moulberry.com`, à jour du
31/07/2025) : une barre de menus en haut, la fenêtre des OUTILS, celle de leurs
OPTIONS, une barre basse qui dit ce que font les touches, et des fenêtres
d'appoint (historique, palette, presse-papiers, vues…).

| Axiom | titiforge | État |
|---|---|---|
| *Main Menu Bar* (File, Edit, Select, View, Operations, Windows) | **Fichier**, **Édition**, **Affichage**, **Fenêtre**, **Aide** | ✅ cinq menus — *Fenêtre* ouvre et ferme chaque fenêtre du mode, ouvre une vue de plus (ici, ou dans une fenêtre du système) et réinitialise la disposition ; *Sélection* et *Opérations* viendront avec ce qu'ils contiendront |
| Fenêtre *Tools* | la fenêtre **Outils**, une grille d'icônes par mode — autant de colonnes que sa largeur en tient | ✅ — au Monde : Boîte, Baguette, Pinceau de sélection, Lasso, puis les groupes Blocs, Modifier (déplacer, extruder), Peinture, Terrain (sculpter, relief, pente), Générer, Placer (coller, tampon), Symétrie. Au Dessin : Façonner (tirer, volume, suivre), Construire (mur, dalle, ouverture, toit, composant), Annoter (le mètre et la note). Un mode ne montre que SES outils (`GroupeOutils::du_mode`), et la bulle d'un outil nomme son groupe. La grille a remplacé le rail et ses groupes repliés : à sept colonnes, tout le Monde tient en quatre rangées, un portable de 1 366 × 768 compris. Les lettres et les raccourcis prennent toujours chaque outil directement |
| *Tool Options* | la fenêtre **Options de l'outil** : le nom et les deux boutons de ce qu'on tient, sa fiche, l'assistant de dégradé et le type d'élément sous elle | ✅ |
| *Lower bar* : aides de touches, sélection, vitesse de vol | la **barre d'état** : ce que font les DEUX boutons de l'outil en main, le message de la dernière action, la case visée, la longueur tapée, le trait en cours, l'état du moteur | ✅ — la vitesse de vol reste à mettre |
| *Style Editor* (thèmes) | *Affichage › Thème* | ✅ deux thèmes, Graphite par défaut |
| *History* : la liste des opérations, un clic pour revenir à un point | la section **Historique** : chaque entrée du journal, les défaites en retrait, un clic remonte JUSQU'À elle | ✅ — chaque pas est un vrai Ctrl+Z (`Commande::Remonter`), donc la même séance et le même retour en arrière sur erreur. Le nombre de blocs par entrée reste à afficher |
| *Palette* : les derniers blocs, des palettes nommées | la fenêtre **Palette** — récents, favoris, palettes nommées — et la **barre de blocs** en bas de la vue principale, neuf cases, 1 … 9 | ✅ — la case active RETIENT le bloc en main, d'où qu'il vienne (pipette, champ, proposition) ; une palette se vide dans la barre d'un clic. Voir « 1 quater » |
| *Inventory*, *Active Block*, *Clipboard* | les fenêtres **Catalogue**, **Bloc actif** (propriétés d'état réglables), **Presse-papiers** | ✅ — voir « 1 quater » |
| Des fenêtres qu'on déplace, regroupe, ferme | toutes les fenêtres, une disposition par mode, gardée d'une séance à l'autre | ✅ — voir « 1 quater » |
| [*Saved Views*](https://axiomdocs.moulberry.com/editor/windows/views.html) : des onglets ; une vue retient où on la quitte, épinglée elle ramène toujours au même endroit ; « + » à côté de *Main* | les **vues enregistrées** : des onglets au coin haut-gauche de la vue, « Principale » d'abord ; Ctrl+T (ou « + ») en enregistre une là où l'on est, Ctrl+1 … 9 ou un clic y ramène ; clic droit pour épingler, renommer (ou double-clic), déplacer, retirer ; elles sont aussi dans *Affichage* | ✅ — une vue retient ce dont l'IMAGE dépend : le vol, le plan s'il est actif, le plan de référence (le niveau actif suit) et la coupe — la règle de Revit, où chaque vue a son plan de travail. Un fichier par monde, à côté des séances, relu au bit près ; illisible il part de côté, inaccessible il n'est jamais écrasé |
| Sélection *Magic* | la **baguette magique** : ce qui est RELIÉ au bloc cliqué — même bloc, même état exact, ou tout sauf l'air ; par les faces ou aussi les arêtes ; portée et limite réglables | ✅ — calculée par le fil moteur, tronquée ou coupée elle le DIT |
| Sélection *Freehand* | le **pinceau de sélection** (rayon, pointe) | ✅ |
| Combiner les sélections | gauche remplace, **Ctrl** ajoute, droit retire | ✅ — Ctrl et pas Maj : Maj fait DESCENDRE la caméra, comme dans le jeu |
| Ctrl+F remplir, Suppr, Ctrl+C/V, Entrée | Ctrl+F, Suppr, Ctrl+C, Ctrl+V (qui prend l'outil Coller), Ctrl+P (ranger le presse-papiers), Ctrl+D, Ctrl+Z/Y, Échap, Entrée, 1 … 9 | ✅ — une seule table (`gestes::RACCOURCIS`), que les menus, les bulles du rail et *Aide › Raccourcis* lisent aussi |
| Sélections *Box*, *Lasso* ; le *gizmo* qui déplace ; Ctrl+R, Ctrl+X, Ctrl+J | la boîte à deux coins, le pousser-tirer, le **lasso** (ce qui est plein ET VU dans le contour, sur une profondeur réglable ; en plan comme en élévation, les colonnes depuis la coupe), l'outil **Déplacer** (une face attrapée fait glisser la sélection ET sa forme), **Ctrl+X** (copier puis vider, un seul Ctrl+Z) | ✅ lasso, déplacer, couper, tourner sur place (Ctrl+R), retourner (Ctrl+M), dupliquer (Ctrl+J) — le déplacement glisse le long d'UN axe à la fois, celui de la face attrapée, plutôt qu'un gizmo à trois flèches |
| Pinceau *Paint* | l'outil **Peindre** de la Conception : repeint ce qui est bâti, jamais l'air ; un trait = UNE opération | ✅ |
| Pinceaux *Sculpt*, *Smooth* | l'outil **Sculpter** (K) de la Conception : gauche AJOUTE le bloc en main devant la surface, droit CREUSE, Ctrl + gauche LISSE ; un trait = UNE opération, journalisée sous le nom de son geste | ✅ ajouter, creuser, lisser — le trait se voit par son contour, pas encore par son RÉSULTAT |
| Les outils de hauteur : *Elevation*, *Flatten*, *Slope* | l'outil **Relief** (Ctrl+K) de la Conception : gauche ÉLÈVE le terrain sous le pinceau de la hauteur de la fiche, droit l'ABAISSE d'autant, Ctrl + gauche l'APLANIT à la hauteur de la case pressée ; « Élever », « Abaisser », « Aplanir la sélection » sans pinceau. Et l'outil **Pente** (Ctrl+H), aux gestes du Dégradé : gauche pose le DÉPART, puis met en pente depuis l'ARRIVÉE, posée là où le trait commence ; Ctrl + droit la tient ; rampe ou cône ; l'aperçu joint le dessus des deux cases | ✅ — chaque colonne bouge d'autant plus qu'elle est loin du BORD de la forme (atténuation, profil linéaire, doux ou rond), la surface monte avec sa PEAU (une fleur ne devient pas une tour), et niveler, remblayer ou araser. Un trait = UNE opération, qui ne lit que la boîte que ses hauteurs demandent. La documentation d'Axiom ne se lit plus en ligne : ses réglages exacts n'ont pas pu être comparés, et l'écart n'est pas mesuré |
| Les modificateurs (*Modify*) : répéter autour d'un axe, faire tourner un profil, tordre | trois opérations de la fiche, qu'on trouve aussi en tapant //array, //revolve (ou //lathe), //twist : **Copies en réseau** — un axe vertical, le nombre d'exemplaires (l'original compris), l'angle couvert, le sens ; **Révolution** — la sélection est le PROFIL, une tranche dessinée de côté, balayée autour de l'axe ; **Torsion** — la couche du haut tourne de l'angle, celle du bas reste. Un champ de position se remplit d'un clic : « Case visée » (figée quand la souris vient sur l'inspecteur) ou « Centre de la sélection ». La vue montre l'axe et ce que l'opération ferait : la boîte de chaque copie, les arcs que balaie le profil, la couche du haut tordue et l'hélice de ses coins | ✅ — un angle LIBRE, au degré près, sur une grille : chaque case d'arrivée prend le bloc le plus proche de son image, les états tournent du quart de tour le plus proche, et les coffres suivent sans se dédoubler ni se perdre. Le même monde sur toutes les machines : la trigonométrie est la nôtre, figée au bit près. UNE entrée de journal. Pas encore : un axe qui ne soit pas vertical, les entités (un cadre ne sait regarder que dans quatre directions : elles restent, et c'est dit), un aperçu des blocs eux-mêmes, et déplacer l'axe à la souris. La documentation d'Axiom ne se lit plus en ligne : ses réglages exacts n'ont pas pu être comparés, et l'écart n'est pas mesuré |
| Le remplissage (*Floodfill*), le `//fill` et le `//fillr` de WorldEdit | l'outil **Pot de peinture** (Ctrl+G) de la Conception : gauche remplit le VIDE devant la face visée, droit remplace le bloc visé et ce qui lui est relié, du bloc en main ; la fiche choisit l'étendue — **volume** (les six faces), **à plat** (le plan de la face visée : un sol sans les murs), **sous le départ** (rien au-dessus de lui, le `//fillr`), **bassin** (comme l'eau, jusqu'au bord le plus bas) —, ce qui continue la région (même bloc ou même état ; depuis l'air, les trois airs), et une PORTÉE autour du départ, montrée pâle avant le clic. Une région qui sort de la portée est refusée, et la case par où elle sort se marque en ROUGE, avec le sens de la sortie, jusqu'à Échap ou la prochaine écriture. L'opération « Remplir par diffusion » fait la même chose dans une sélection dessinée, dont le bord fait mur | ✅ — une lecture, une diffusion pure croisée à une diffusion lente, puis une pose dans la forme qu'est la région : l'étage palette là où elle couvre des sections entières, UNE entrée de journal. Le pot se répète en symétrie. Pas encore : la région elle-même dans la vue avant le clic (la vue montre la portée, pas les cases), un mélange de blocs, une diffusion par les arêtes. La documentation d'Axiom ne se lit plus en ligne : ses réglages exacts n'ont pas pu être comparés |
| Le tampon (*Stamp*) : poser un plan d'un clic, encore et encore, tourné au hasard | l'outil **Tampon** (Ctrl+U) de la Conception : gauche pose ce que l'aperçu montre CONTRE la face visée, centré sur elle ; droit tire autre chose, Ctrl + droit revient au tirage d'avant. La fiche choisit la source — le presse-papiers, ou des plans pris dans la bibliothèque, chacun avec son poids (× 1 à × 9) —, « tourner au hasard » et « retourner au hasard » (sans eux, l'orientation de Ctrl+R et Ctrl+M), « poser aussi l'air », et dit le PROCHAIN tirage : le plan, son orientation, sa taille. La vue montre sa boîte d'arrivée et un repère en L — où va le coin du plan, et dans quel sens | ✅ — le tirage est un NUMÉRO, pas un état : haché sur la graine du projet et ce numéro, il ne bouge pas avec la souris, donc l'aperçu EST le clic, et chaque pose passe au suivant. Un presse-papiers neuf garde le tampon en main : ce qu'on vient de copier, c'est pour le semer. Les plans se lisent dans le fil moteur, une fois, et se relisent quand leur taille ou leur date change. Une pose est UNE entrée de journal (« Tamponner « chene.schem » »). Pas encore : la symétrie, un décalage tiré au hasard, poser au pinceau le long d'un trait — une forêt d'un geste. La documentation d'Axiom ne se lit plus en ligne : ses réglages exacts n'ont pas pu être comparés |
| [*Extrude*](https://axiomdocs.moulberry.com/tools/manipulation/extrude.html) | l'outil **Extruder** (X) de la Conception : la FACE sous le curseur — les blocs reliés qui regardent du même côté, même bloc, même état ou tout sauf l'air — s'éclaire ; gauche l'attrape, on la tire à la souris ou on tape le nombre de couches, Entrée ou le relâcher l'écrit ; droit ajoute une couche, Ctrl + droit en retire une. Chaque colonne prolonge SON bloc, état compris, et s'arrête sur ce qui est bâti | ✅ — c'est aussi le pousser-tirer de SketchUp sur une face quelconque, et pas seulement sur celle d'une sélection |
| [*Ruler*](https://axiomdocs.moulberry.com/tools/utility/ruler.html) | l'outil **Mètre** (J) de la Conception : gauche pose le premier point, puis fige le second (un troisième recommence), droit efface ; la mesure s'écrit DANS la vue, au milieu du trait, et en entier dans la fiche — chaque axe nommé, les deux points, la distance de centre à centre | ✅ — en blocs BORNES COMPRISES, comme `//size` : un mur de x = 0 à x = 9 fait dix blocs. Le trait prend la couleur de son axe quand il n'en suit qu'un ; figée, la mesure reste d'un outil à l'autre, et Échap l'efface |
| [*Shape*](https://axiomdocs.moulberry.com/tools/drawing/shape.html) | l'outil **Forme** (F) de la Conception : sphère, dôme, cube, cylindre, cône, pyramide ou tore, du bloc en main ; une taille liée (*Diameter*) ou trois séparées (*Separate XYZ*), un creux en blocs (*Hollow*), « garder ce qui est bâti » (*Keep Existing*), et le pivot (*Pivot*) — sur la face visée ou centrée sur le bloc. Gauche POSE, droit CREUSE ; l'aperçu filaire montre les deux avant le clic | ✅ — sur la face, la HAUTEUR suit la normale : un cône sous un plafond pend, une pyramide sur un mur en sort comme une pique, un dôme y fait une abside ; creusée, la forme entre dans la matière (un dôme devient une cuvette). L'opération reçoit les CASES de la forme, donc ne paie qu'elles. Pas encore : l'octaèdre, les polyèdres, le *Metaball*, la rotation libre — une grille de blocs n'a que quatre quarts de tour, que Ctrl+R donne déjà |
| [*Blueprints*](https://axiomdocs.moulberry.com/editor/windows/blueprints.html) : Ctrl+P crée un plan depuis le presse-papiers, le *Blueprint Browser* le retrouve par son nom, et un clic le charge dans le presse-papiers | la section **Bibliothèque** de l'inspecteur : **Ctrl+P** (ou *Édition › Ranger dans la bibliothèque…*) range le presse-papiers sous un nom — « tours/donjon » le range dans un sous-dossier —, la recherche lit CHAQUE mot dans le chemin, sans casse ni accent, et un clic met le plan au presse-papiers avec l'outil Coller en main | ✅ — un DOSSIER, rien d'autre : `plans/` dans le dossier de l'application (`TITIFORGE_PLANS` le déplace), avec ses sous-dossiers ; un `.schem`, un `.litematic` ou un `.nbt` qu'on y dépose à la main s'y montre, et le bouton du dossier l'ouvre dans l'explorateur. Un plan rangé est un `.schem` (Sponge v3), que WorldEdit relit, et n'en écrase jamais un autre. Pas encore : les vignettes, les auteurs, les étiquettes ; et un plan rangé depuis un lasso porte l'air de sa boîte, comme un export |
| [*Text*](https://axiomdocs.moulberry.com/tools/drawing/text.html) | l'outil **Texte** (Y) de la Conception : un texte sur plusieurs lignes, une police — Pretendard (latin et hangeul), son demi-gras, Space Mono —, la hauteur des CAPITALES en blocs, l'épaisseur, l'alignement, des lettres creuses, « garder ce qui est bâti ». Gauche ÉCRIT le texte du bloc en main sur la face visée, droit le GRAVE dans la matière ; l'aperçu montre le bord des lettres avant le clic, et la fiche ce qui partira — la taille du texte en blocs et le nombre de blocs posés | ✅ — sur un mur le texte se tient debout, sur un sol il se couche le long du haut de l'image (loin de soi), au plafond vers soi : il se lit à l'endroit depuis où l'on regarde, sur les six faces, vérifié par la projection de la caméra. Un caractère que la police n'a pas est NOMMÉ, jamais rendu en rectangle vide. Pas encore : une police du disque (`.ttf`, le *Use Builtin Font* éteint), les dalles et escaliers qui lissent les bords chez Axiom (que son *Use Full Blocks* retire : nos lettres sont toujours en blocs pleins), une rotation libre sur la face |
| [*Path*](https://axiomdocs.moulberry.com/tools/drawing/path.html) : des nœuds posés au clic, une courbe qui les relie (*Line*, *Catmull-Rom Spline*, *Bezier Curve*, *Catenary* avec son *Slack* et son *Inverted*), un rayon, *Looped*, *Keep Existing* | l'outil **Chemin** (Ctrl+L) de la Conception : gauche pose un nœud sur la face visée — ou DANS la matière pour creuser —, droit retire le dernier, Entrée pose le chemin du bloc en main, Échap l'abandonne. La fiche choisit la courbe (droite, Catmull-Rom, Bézier, chaînette avec son mou et « en arche »), le rayon (0 : un trait d'un bloc), la coupe (ronde : un tube ; à plat : un ruban d'UN bloc par colonne, une route), « bouclé », « garder ce qui est bâti », « creuser » ; elle dit la longueur avant Entrée, et la courbe suit la souris avant le clic | ✅ — la droite est celle de Bresenham, case pour case ; la Catmull-Rom (centripète) passe EXACTEMENT par chaque nœud, la Bézier n'atteint que ses bouts, la chaînette pend de sa longueur — croisée à sa flèche analytique. Le tube rond est la capsule exacte, le ruban à plat un plan discret, d'un tenant sur une pente raide. Un chemin est UNE opération (un Ctrl+Z), ses cases se rangent dans le fil, et « Reprendre le dernier » rend ses nœuds. Pas encore : *Extend to Ground*, les escaliers et dalles (*Use Stairs and Slabs*), le bloc et le rayon PAR NŒUD, la forme du presse-papiers, et déplacer un nœud au gizmo |
| [*Gradient Painter*](https://axiomdocs.moulberry.com/tools/painting/gradientpainter.html) : pos1 au clic, puis on peint en partant de pos2 ; plan ou sphère ; *Nearest*, *Linear*, *Bezier* ; *Clamp to edge* ; les blocs pleins seulement par défaut | l'outil **Dégradé** (Ctrl+I) de la Conception : gauche pose le DÉPART, puis peint depuis l'ARRIVÉE, posée là où le trait commence ; Ctrl + gauche déplace le départ, Ctrl + droit pose l'arrivée et la TIENT, droit ou Échap oublient les deux. La fiche règle les blocs DANS L'ORDRE avec leur largeur (des flèches pour réordonner), la forme (plan, sphère), le passage (net, linéaire, doux), les bouts (prolonger, rien) et la cible (bâti, tout), et « Appliquer à la sélection » peint toute la sélection d'un coup | ✅ — un bloc est une BANDE de sa largeur ; arithmétique entière et exacte, tramage haché sur la position, donc rejouable. La vue trace le trait du départ à l'arrivée (au curseur tant qu'elle n'est pas posée) et GRADUE chaque relais — croisé au choix du moteur ; en sphère, la sphère d'arrivée. Un trait est UNE opération. Les blocs, l'*Assistant de dégradé* les choisit par leur couleur (ligne suivante). Pas encore : l'aperçu des blocs eux-mêmes |
| [*Noise Painter*](https://axiomdocs.moulberry.com/tools/painting/noisepainter.html) : un bruit procédural décide quel bloc va où — *Simplex*, *Worley*, *Voronoi Edges*, *Metaball*, *White Noise*, *Splatter* ; *Scale*, *Anisotropic*, *3D* ; *Octaves*, puis *Lacunarity* et *Gain* au-delà d'une octave ; *Jitter* pour les bruits cellulaires ; chaque bloc un SEUIL ou un POURCENTAGE ; un aperçu en gris ; les blocs pleins seulement par défaut | l'outil **Bruit** (Ctrl+B) de la Conception : gauche peint le bruit sur ce qui est bâti, droit tire le motif SUIVANT — même champ, mêmes parts — sans toucher à la graine du projet. La fiche règle les blocs dans l'ordre avec leur part, le genre (perlin, veines, cellules, fissures, blanc), l'échelle, l'étirement vertical (0 = en colonnes), les octaves — finesse et force n'apparaissent qu'au-delà d'une —, le désordre des germes pour les genres qui en ont, le numéro de motif, le passage et la cible ; « Appliquer à la sélection » peint toute la sélection | ✅ — chaque bloc couvre SA PART des cases quel que soit le champ : il est ÉGALISÉ par sa répartition mesurée, puis découpé en bandes comme un dégradé, tramage compris. L'aperçu est une tranche vue d'en haut, une teinte par bloc et sa part en légende, croisée point pour point au tirage du moteur. Un trait est UNE opération. Pas encore : *Metaball*, *Splatter*, le mode SEUIL, les poids W1/W2/W3 de Worley, l'étirement par axe, et les courbes de répartition |
| [*Gradient Helper*](https://axiomdocs.moulberry.com/builder/gradienthelper.html) : deux blocs ou plus, un dégradé tiré de leur couleur moyenne, interpolé en OKLab ; filtres *Full Cube*, *Opaque*, *Same Texture*, *Solid* ; le bloc suivant, le précédent ; *Copy to Hotbar*, *Export to Gradient/Noise Painter* | l'**Assistant de dégradé**, une section sous la fiche du Dégradé et du Bruit — « Choisir par la couleur… » y amène : une RANGÉE de 2 à 32 cases. On ÉPINGLE des blocs (tapés dans le champ de la case, le bloc en main, ou ceux du peintre repris d'un clic) ; chaque case libre prend le bloc dont la couleur est la plus proche de celle qui l'attend entre ses voisines épinglées. Clic droit ou ◀ ▶ : le suivant, le précédent ; « Épingler » fige ce qu'une case montre ; filtres cubes pleins, opaques, une seule texture ; « Vers le dégradé », « Vers le bruit » (une bande par suite de cases au même bloc, aussi large que la suite), « Vers la barre » (neuf au plus, répartis du premier au dernier) | ✅ — la couleur d'un bloc est la moyenne LINÉAIRE de ses faces visibles, chacune pesée par son aire et par ce que sa texture COUVRE, la teinte sur les seules faces qui la demandent ; comparée en OKLab, le plus proche départagé par le nom. 2 447 couleurs du pack du serveur en 7,5 ms, une rangée en 0,05 ms. Écarts assumés : pas de *Solid* — le pack ne dit pas ce qui arrête un joueur —, et la teinte est celle des plaines |
| Une lettre par outil (B, M, N, L…) | C, B, U, L en Édition ; P, V, X, O, E, I, K, F, Y, M, N, H, T, G, J en Conception, et Ctrl+L, Ctrl+I, Ctrl+B, Ctrl+K, Ctrl+H, Ctrl+G, Ctrl+U, Ctrl+O pour le chemin, le dégradé, le bruit, le relief, la pente, le pot de peinture, le tampon et le volume — les lettres seules sont toutes prises ; R bascule le tracé polyligne / rectangle | ✅ — une lettre prend l'outil ET passe dans son mode. Aucune lettre de vol sans Ctrl (ZQSD et WASD, lues par leur position physique) : une touche prise par un raccourci ne vole plus, et un test l'exige |

**Ce que les sélections d'Axiom deviennent dans le moteur.** Une sélection
que la baguette ou le pinceau dessinent n'est pas une boîte : c'est un
`Ensemble` de cases rangé par sections (`tf-ops/src/ensemble.rs`), passé aux
opérations comme `Forme::Cases`. Sa couverture se LIT section par section, donc
une section pleine garde l'étage palette ; son contour se dessine en arêtes
fusionnées, plafonnées (au-delà, la boîte seule le montre, et la section le dit).
`//move` prend la forme — un lasso déplace ce qu'il a entouré, pas sa boîte —,
comme la copie et la coupe. Celles qui ne la prennent pas — `//stack` —
travaillent sur la boîte englobante, et le verdict l'annonce en donnant les
DEUX nombres.

**« Un meilleur moteur »** : Axiom vit dans le jeu et écrit bloc par bloc ;
titiforge travaille hors du jeu, sur des milliards de blocs, à l'étage palette
quand c'est possible, avec une annulation qui survit à la fermeture et une
écriture qui sauvegarde d'abord. Rien de l'interface n'y touche.

**Une différence assumée, et une question ouverte : la caméra.** Dans Axiom,
le clic gauche fait tourner la vue et le droit sert l'outil. titiforge garde la
molette pour la caméra et laisse gauche et droit aux outils : c'est ce qui rend
les deux coins de WorldEdit possibles (`CLAUDE.md`, « Deux MODES, et un
bouton »). Passer au schéma d'Axiom est une décision de l'utilisateur, pas de
l'interface.

## 3. La Conception, à la Revit et à la SketchUp — commencée

SketchUp a donné le pousser-tirer, l'inférence qui DIT à quoi elle accroche, et
les composants (définition + instances) : ils existent. Revit apporte ce qui
manque pour CONCEVOIR un bâtiment plutôt que de le sculpter — des éléments
TYPÉS, posés sur des NIVEAUX. Dans l'ordre :

1. **Les niveaux** (Revit) — ✅. Des plans nommés, « Niveau 0, y = 64 »,
   « Niveau 1, y = 69 », dans la section **Niveaux** : en choisir un y porte le
   plan de référence, « Niveau au-dessus » en ajoute un d'une hauteur d'étage
   plus haut. Le plan reste la SEULE hauteur en service — un niveau en est un
   repère nommé, et le niveau qui porte le plan l'emmène quand on le règle :
   deux hauteurs pour la même chose finiraient par diverger.
2. **La saisie chiffrée** (la boîte « Mesures » de SketchUp) — ✅ pendant un
   tracé : taper « 12 » puis Entrée pose le point suivant à douze blocs, bouts
   compris, dans la direction que montre la souris. Retour arrière efface la
   saisie, puis les points. ✅ aussi pendant un TIRAGE : une face attrapée et
   relâchée sans bouger reste en main, et « 7 » puis Entrée — ou un second
   clic — la pousse d'exactement sept blocs, dans le sens du geste.
3. **Les murs et les dalles** (Revit) — ✅ tracés ET TYPÉS. Le mur se trace en
   polyligne sur le plan (un clic sur le premier point le ferme, sur le
   dernier il part) et monte depuis le plan ; la dalle pend SOUS le plan,
   contour compris, donc un mur et une dalle tracés sur les mêmes points se
   rejoignent sans fente. Un segment se couche sur l'axe en deçà de 22,5°. Le
   coût se dit AVANT de construire : un tracé refusé garde ses points.
   Ce qu'il dessine est à son **TYPE**, dans la section « Type de mur » /
   « Type de dalle » : un remplissage, un CADRE (poteaux aux angles, aux bouts
   et tous les *n* blocs, lisses en bas et en haut — les rondins d'un
   colombage) ou une BORDURE, une épaisseur, une hauteur. Le sélecteur liste
   les types du monde (avec leur nombre d'éléments) puis des modèles ; le
   premier tracé d'un modèle le crée. Changer les champs ne fait RIEN partir :
   « Mettre à jour · 2 murs » redessine TOUS les éléments du type — dans
   toutes les dimensions, en un seul Ctrl+Z, sans toucher à une fenêtre percée
   à la main —, « Annuler » jette, « Dupliquer » en fait un type neuf (pour
   changer quelques murs sans changer les autres). Tant que des modifications
   attendent, le tracé est refusé : un mur partirait avec un type que le
   document ne connaît pas encore. L'élément sous le curseur se nomme, se
   retire, et donne son type d'un clic (« Prendre son type »). Moteur :
   `tf-ops/src/elements.rs` — le document `elements` du monde, chaque élément
   gardant ses paramètres, ce que la couture `params` du journal a été posée
   pour permettre.
4. **Lignes et rectangles** (SketchUp) sur le niveau — ✅ le RECTANGLE pour
   les murs et les dalles : R bascule le tracé, deux coins opposés le posent
   (fermé), ou « 5,3 » puis Entrée depuis le premier coin, vers la souris.
   ✅ le VOLUME (Ctrl+O), la face que le pousser-tirer transforme en volume :
   elle se trace sur n'importe quelle face visée — un sol, un mur, un toit
   —, ou sur le plan de référence dans le vide ; le premier point en fixe le
   plan, et les suivants s'y visent même derrière ce qui le cache. Polyligne
   ou rectangle (R), longueurs tapées ; reprendre le premier ou le dernier
   point la FERME, et la fiche dit aussitôt combien de cases elle porte.
   Puis la souris la tire — un volume du bloc en main — ou la pousse — elle
   creuse —, ou l'on tape le nombre de couches puis Entrée, dans le sens du
   geste ; relâchée bouton enfoncé, elle part, sinon au clic suivant. Le
   clic droit la rouvre, puis retire ses points ; Échap l'abandonne. La vue
   borde les cases qu'elle occupera, à la face et à l'arrivée, en ambre
   pour tirer et en rouge pour creuser. Une face déjà BÂTIE se pousse et
   se tire avec « Extruder ». ✅ les FIGURES pour tracer la face (point
   28), et le double-clic de SketchUp (point 29) : une face qui n'a pas
   encore bougé refait la DERNIÈRE distance d'un clic sans bouger, ou
   d'Entrée ; et l'ARC (point 28), dont une face prend la part de tarte.
5. **Propriétés de TYPE et d'INSTANCE**, et un **navigateur de projet** (les
   niveaux, les vues, les composants — les *familles* de Revit) — ✅ le
   NAVIGATEUR : la section « Projet » de l'inspecteur (*Affichage ›
   Navigateur de projet* la déplie et y fait défiler) range ce que le monde
   porte — niveaux, vues, un rameau par catégorie de types avec leurs
   éléments, composants et leurs instances, notes —, la ligne en service
   marquée, une recherche qui lit chaque mot dans la ligne ET ce qui
   l'englobe. Un clic y mène : un niveau ouvre son plan, une vue y ramène,
   un type ou un composant passe en main avec son outil, un élément, une
   instance ou une note se MONTRE — cadré entier dans l'image, en vol, en
   plan (au niveau qui le porte, sinon un plan posé à sa base) ou en
   élévation (une note de face, de son côté). ✅ Les propriétés
   d'INSTANCE : Ctrl + gauche sur un élément typé (ou un clic dans le
   navigateur, ou « Choisir » sous le curseur) le CHOISIT, et sa fiche
   « Élément » s'ouvre sous « Sous le curseur » — dans les deux modes. Son
   type (dans sa catégorie : un mur ne devient pas une dalle), sa base ou
   son dessus, « Sur le niveau », un déplacement en x et z ; pour une
   ouverture, sa case le long du pan — bornée par ce que la pose accepte —
   et, pour une porte, ses deux sens ; pour un toit orienté, son sens. Les
   champs ne partent qu'à « Appliquer », comme ceux d'un type ; la vue
   montre l'élément en bleu et, en ambre, où il irait. Ce que le moteur
   refuserait se dit AVANT d'envoyer, par SA règle
   (`Document::verifier_modification`) : un test croise la fiche et le
   moteur à travers le fil. Un mur déplacé emporte ses portes et fenêtres
   dans la même entrée de journal, et garde son rang dans le composite.
6. **Ouvertures** — ✅ portes, fenêtres et passages posés DANS un mur typé,
   qui le percent : l'outil « Porte ou fenêtre » (H) vise un mur, CENTRE la
   baie sur le curseur entre les jambages, et le clic droit tourne la porte
   vers l'autre côté. La section « Type d'ouverture » est celle des murs —
   sélecteur, « Mettre à jour », « Dupliquer » — avec le genre, le bloc qui
   bouche (décoché : un passage), « relier aux voisins » pour une vitre, la
   largeur, la hauteur et l'allège. Le PACK dit ce qui est une porte et ce
   qui se relie ; la fiche refuse une porte de pierre en le disant. Une
   ouverture suit son mur : changer le type du mur la redessine, le retirer
   l'emporte, et un Ctrl+Z rend les deux.
   **Toits** — ✅ depuis une EMPRISE tracée comme une dalle (T, en
   polyligne ou en rectangle) : à deux pans, à croupe ou en appentis. Les
   marches du contour se posent SUR le plan — sur le haut des murs —, et le
   débord descend d'une marche par rangée, tout autour. La section « Type de
   toit » choisit la forme, les escaliers, le bloc du faîtage, les pignons
   (cochés : les triangles des bouts sont bouchés) et le débord ; « Sens »
   oriente le faîtage, est-ouest ou nord-sud, ou laisse l'emprise décider —
   le faîtage court dans la longueur. Pendant le tracé en rectangle, la vue
   montre le toit DEBOUT : égouts, faîtage, arêtiers ou pignons, à la
   hauteur où il montera. Chaque marche porte déjà la forme que le jeu lui
   recalculerait — un arêtier en marches extérieures, une noue en marches
   intérieures —, et le PACK refuse des « escaliers » qui n'en sont pas.
7. **La vue en plan** — ✅ F5 (la touche qui change de vue dans le jeu), le
   bouton plan du rail, ou Affichage › Vue en plan. Une projection
   ORTHOGONALE vue de dessus, le nord en haut et l'est à droite, COUPÉE un
   bloc et demi au-dessus du niveau : ce que la coupe tranche se remplit d'un
   aplat hachuré (le poché d'un plan d'architecte) : un mur se lit par sa
   coupe, ce qui est plus bas que la coupe se voit tel quel, et les toits
   disparaissent. On y entre centré sur ce qu'on
   regardait, au zoom qui montrait la même chose ; on en sort exactement où
   l'on était : le plan a son propre cadrage. Les gestes de la caméra gardent
   leur sens : molette roulée = zoomer VERS le curseur, enfoncée = pivoter le
   plan, + Maj = glisser (le sol suit la main au pixel près), ZQSD/WASD =
   glisser dans le sens de l'écran. Tout ce qui vise vise sous le curseur, et
   jamais ce que la coupe a ôté : tracer un mur en plan est le geste de Revit.
   Sans niveau, c'est une vue de dessus sans coupe, et elle le dit.
   **Couper la vue 3D au niveau** (Affichage) applique la même coupe au vol :
   regarder dans un bâtiment sans lui ôter son toit.
8. **L'élévation** — ✅ F6, le bouton de vue du rail (l'immeuble), ou
   *Affichage › Élévation, coupée verticalement*. Une projection ORTHOGONALE
   de face, vers le point cardinal le plus proche du regard, le haut du monde
   en haut de l'image. Elle se nomme comme chez Revit, par la façade qu'elle
   MONTRE : regarder vers le nord, c'est l'élévation sud. Elle se cadre sur
   ce que la SOURIS désigne — un mur au centre de l'image, un sol au quart
   bas pour montrer ce qui est bâti dessus —, et à défaut sur le niveau sous
   le regard. Chaque niveau nommé y tire sa LIGNE, comme sur une coupe de
   Revit : un trait à sa hauteur, sa tête au bout droit (le nom et la
   hauteur) ; celui où l'on bâtit en trait plein, les autres en tirets. Un
   clic sur une tête y bâtit, la glisser change la hauteur du niveau. Elle est COUPÉE
   verticalement, au milieu d'une couche de blocs, d'abord à l'œil : ce qui
   est entre l'œil et la coupe disparaît, et ce qu'elle tranche se remplit du
   même poché qu'en plan, hachuré dans SON plan. Z et S (W et S en QWERTY) —
   ou Ctrl + molette, une couche par cran — la poussent dans le bâtiment : on passe de la façade
   à la coupe sans changer de vue. La molette enfoncée tourne d'un QUART de
   tour autour du centre de l'image (la coupe perpendiculaire à la
   précédente) ; + Maj glisse la façade sous la main ; rouler zoome vers le
   curseur. F5 depuis une élévation montre le plan qui la porte, sa ligne de
   coupe au milieu de l'image ; F6 depuis un plan ouvre la coupe par le
   centre du plan, vers son haut — les deux vues de Revit qui se répondent.
   On en sort exactement où l'on volait, et une vue enregistrée la retient.
   La souris y vise ce que l'image montre, et le lasso aussi, couche
   tranchée comprise : il la prend par COLONNES depuis la coupe, comme en
   plan. Dupliquer et retourner y lisent la DROITE de l'image — le regard
   traverse l'écran, et une copie posée derrière l'original serait cachée
   par lui.
9. **Les annotations** (les *notes de texte* de Revit, avec leur ligne de
   repère) — ✅ l'outil **Note** (Ctrl+N), dans le groupe *Annoter* avec le
   mètre. On tape le texte dans la fiche — une ligne, 80 caractères, refusée
   AVANT le clic si elle ne tient pas —, et un clic gauche le pose sur la
   face visée : sa flèche pointe le MILIEU de la face, son étiquette se pose
   à côté. L'étiquette se glisse où l'on veut ; un clic la choisit, et son
   texte se change dans la fiche ; le clic droit sur elle propose de la
   modifier ou de la retirer, et le clic droit de l'outil retire les notes de
   la case visée. La vue la garde à sa place quand on vole, en plan comme en
   élévation ; la coupe ôte celles qu'elle ôte, et une note que quelque chose
   CACHE reste à l'écran — elle dit où est la note —, pâlie, sa flèche en
   tirets : un trait plein désignerait une face qu'on ne voit pas d'ici.
   *Affichage › Notes* les cache toutes. Elles se gardent par monde, à côté
   des séances, et ne vont jamais dans la save : ce sont des notes de
   travail, pas des blocs. Écarts assumés avec Revit : pas de texte sur
   plusieurs lignes, et une note pointe une FACE, jamais un point libre.

## 4. L'ordre proposé pour la suite

1. ~~**Murs et dalles TYPÉS**, rejouables depuis leurs paramètres.~~ ✅
2. ~~**La saisie chiffrée pendant un tirage**, et les lettres d'outil.~~ ✅
   (avec le tracé en rectangle)
3. ~~**Lasso et gizmo de déplacement** (Axiom).~~ ✅ — le lasso, l'outil
   Déplacer (le long de l'axe de la face attrapée), Couper.
4. ~~**Pinceaux de sculpture**~~ ✅ — ajouter, creuser, lisser, sous un
   seul outil dont les boutons choisissent le geste. L'aperçu LOCAL du
   résultat, avant d'écrire, reste à faire.
5. ~~**Toits, ouvertures, vues en plan**~~ ✅ — les ouvertures (une porte
   posée DANS un mur typé, qui le perce et le suit quand son type change),
   les toits (deux pans, croupe, appentis, depuis une emprise), la vue en
   plan coupée au niveau.
6. ~~**Extruder**~~ ✅ — une face quelconque, poussée ou tirée à la souris
   ou au clavier, en une entrée de journal.
7. ~~**Placer**~~ ✅ — tourner sur place (Ctrl+R), retourner (Ctrl+M),
   dupliquer (Ctrl+J), comme les [raccourcis d'Axiom](https://axiomdocs.moulberry.com/editor/windows/keybinds.html).
   Tourner pivote autour du CENTRE de la sélection, en une entrée de journal,
   états de blocs, coffres et entités compris ; retourner suit l'axe du
   regard, comme `//flip` ; dupliquer pose la copie juste à côté, vers où
   l'on regarde, et la sélection la suit — Ctrl+J répété aligne une rangée.
   Avec Coller ou Composant en main, Ctrl+R et Ctrl+M tournent la POSE. La
   section Sélection a les mêmes gestes en boutons, plus le sens antihoraire
   et le miroir d'un axe choisi.
8. ~~**Mesurer**~~ ✅ ([*Ruler*](https://axiomdocs.moulberry.com/tools/utility/ruler.html),
   le mètre de SketchUp) — l'outil Mètre (J) : deux clics, et ce qui sépare
   les deux cases, en blocs BORNES COMPRISES (`//size`) et de centre à
   centre. La mesure s'écrit DANS la vue, au milieu de son trait ; le trait
   prend la couleur de son axe (rouge x, vert y, bleu z) quand il n'en suit
   qu'un. Figée, elle reste d'un outil à l'autre — on mesure, puis on
   construit à cette distance.
9. ~~**Poser une forme** au clic~~ ✅ ([*Shape*](https://axiomdocs.moulberry.com/tools/drawing/shape.html))
   — l'outil Forme (F) : sept formes, taille liée ou par axe, creux, pivot.
   Gauche pose la forme ASSISE sur la face visée, droit la creuse dans la
   matière ; sa hauteur suit la face, donc elle pend d'un plafond et sort
   d'un mur. L'aperçu filaire est analytique — une centaine de segments
   quelle que soit la taille — et croisé aux cases qu'un clic écrirait.
10. ~~La **bibliothèque de plans**~~ ✅ ([*Blueprints*](https://axiomdocs.moulberry.com/editor/windows/blueprints.html))
   — Ctrl+P range le presse-papiers sous un nom, la section Bibliothèque le
   retrouve, un clic le remet en main. C'est le pendant, côté fichiers, des
   composants : un composant vit DANS le monde et se met à jour partout, un
   plan vit à CÔTÉ des mondes et sert d'un monde à l'autre.
11. ~~Le **texte en blocs**~~ ✅ ([*Text*](https://axiomdocs.moulberry.com/tools/drawing/text.html))
   — l'outil Texte (Y) : la police rastérisée par ses contours, une
   hauteur de capitale EXACTE en blocs, plusieurs lignes, l'alignement, des
   lettres creuses. Gauche écrit sur la face visée, droit grave dans la
   matière ; le texte se lit à l'endroit depuis où l'on regarde, sur les six
   faces. Les cases se rangent dans le fil moteur, comme pour la Forme.
12. ~~Le **chemin**~~ ✅ ([*Path*](https://axiomdocs.moulberry.com/tools/drawing/path.html))
   — l'outil Chemin (Ctrl+L) : des nœuds au clic, une courbe qui les relie
   — droite, Catmull-Rom, Bézier, chaînette —, un rayon et une coupe ronde
   ou à plat. Entrée pose le chemin entier en UNE opération ; la courbe suit
   la souris avant le clic, et la fiche dit sa longueur. Prochain cran :
   déplacer un nœud déjà posé (le gizmo d'Axiom), et *Extend to Ground*.
13. ~~Le **dégradé**~~ ✅ ([*Gradient Painter*](https://axiomdocs.moulberry.com/tools/painting/gradientpainter.html))
   — l'outil Dégradé (Ctrl+I) : des blocs dans l'ordre, du départ à
   l'arrivée, en plan ou en sphère, net, linéaire ou doux ; un trait de
   pinceau, ou toute la sélection d'un coup. La vue gradue chaque relais.
   Ses blocs se choisissent par leur couleur : point 19.
14. ~~Le **bruit**~~ ✅ ([*Noise Painter*](https://axiomdocs.moulberry.com/tools/painting/noisepainter.html))
   — l'outil Bruit (Ctrl+B) : des blocs tirés par un champ — perlin,
   veines, cellules, fissures, blanc —, chacun SA part des cases ; le clic
   droit tire un autre motif. Un trait, ou toute la sélection ; l'aperçu
   montre la tranche que le moteur peindrait. Prochain cran : les seuils
   et les *metaballs*.
15. ~~La **symétrie**~~ ✅ ([*Setup Symmetry*](https://axiomdocs.moulberry.com/builder/buildertools/setupsymmetry.html))
   — l'outil Symétrie (Ctrl+E) : un clic pose le NŒUD au milieu de la face
   visée, d'une de ses arêtes ou sur un coin ; Ctrl+M change les miroirs,
   Ctrl+R la rotation (demi-tour, quart de tour), le clic droit retire le
   nœud. Ensuite chaque geste d'outil — poser, casser, extruder, peindre,
   dégradé, bruit, pot de peinture, sculpter, relief, pente, forme, texte,
   chemin — se répète sur ses images, escaliers et portes réfléchis par la règle du pack, en UNE
   annulation. La vue montre le nœud (jaune allumé, gris éteint), les plans
   des miroirs, l'axe de rotation, et le geste en cours sur chaque image.
   Écarts assumés avec Axiom : pas de miroir haut-bas (aucune règle ne sait
   renverser un escalier) ; « Appliquer à la sélection » ne se répète pas —
   c'est une opération sur une zone, pas un geste ; et le nœud ne s'efface
   pas tout seul au-delà de 256 blocs, il se retire d'un clic droit.
16. ~~Les **vues enregistrées**~~ ✅ ([*Saved Views*](https://axiomdocs.moulberry.com/editor/windows/views.html))
   — des onglets au coin de la vue : Ctrl+T enregistre l'endroit où l'on
   est, Ctrl+1 … 9 (ou un clic) y ramène. Une vue RETIENT où on la quitte ;
   épinglée, elle ramène toujours au même endroit, et recliquer son onglet
   y ramène encore. Elle garde l'IMAGE entière — vol, plan, plan de
   référence et coupe —, donc une vue « Étage » en plan coupe à l'étage.
   Clic droit : épingler, renommer, déplacer, retirer. Les vues d'un monde
   se gardent d'une séance à l'autre, même après « Écrire dans la save ».
17. ~~L'**élévation**~~ ✅ — la coupe verticale de Revit (§ 3, point 8) :
   F6, la coupe poussée au clavier ou à Ctrl + molette, les quarts de tour,
   et le passage F5 ↔ F6 entre le plan et la coupe qui le traverse. Le
   bouton de plus dans le rail a demandé les GROUPES d'outils repliables :
   vingt-six boutons ne tenaient plus à 600 points de haut sans défiler.
18. ~~Les **lignes de niveau** dans l'élévation~~ ✅ — un trait nommé par
   niveau, comme les niveaux de Revit sur une coupe ; sa tête se clique
   (bâtir sur ce niveau) et se glisse (changer sa hauteur).
19. ~~L'**assistant de dégradé**~~ ✅ ([*Gradient Helper*](https://axiomdocs.moulberry.com/builder/gradienthelper.html))
   — une rangée de cases sous la fiche du Dégradé et du Bruit : on épingle
   deux blocs ou plus, chaque case libre prend le bloc du pack dont la
   couleur est la plus proche de celle qui l'attend, mêlée en OKLab entre ses
   voisines épinglées. Le clic droit donne le suivant ; la rangée part au
   dégradé, au bruit ou dans la barre de blocs. La couleur d'un bloc se
   calcule une fois à l'ouverture du pack, depuis ses textures et sa forme.
20. ~~Les **annotations**~~ ✅ — les notes de Revit (§ 3, point 9) : un
   texte et sa flèche posés sur une face, que la vue garde à leur place, qui
   pâlissent derrière un mur et se gardent d'une séance à l'autre.
21. ~~Le **navigateur de projet**~~ ✅ (§ 3, point 5) : les niveaux, les
   types, les éléments, les composants, les vues et les notes d'un monde dans
   un arbre, et un clic qui y amène — l'élément montré entier, rien devant
   lui : au plan du niveau qui le porte, en élévation devant la coupe.
22. ~~Le **relief**~~ ✅ — les outils de hauteur d'Axiom : Relief (Ctrl+K)
   élève, abaisse ou aplanit le terrain sous le pinceau, Pente (Ctrl+H) le
   met en rampe ou en cône entre deux points ; la surface bouge avec sa
   peau, et un trait est UNE opération.
23. ~~Les **modificateurs**~~ ✅ — copies en réseau, révolution d'un profil,
   torsion, autour d'un axe vertical et d'un angle libre. Un champ de
   position se remplit d'un clic (la case visée, le centre de la
   sélection), et la vue montre ce que l'opération ferait avant qu'on
   l'applique.
24. ~~Le **remplissage**~~ ✅ (*Floodfill*) — le pot de peinture (Ctrl+G) et
   l'opération « Remplir par diffusion » : ce qui est relié au départ et lui
   ressemble, en volume, à plat, sous le départ ou en bassin ; une région qui
   fuit est refusée, et son trou marqué en rouge dans la vue.
25. ~~Le **tampon**~~ ✅ (*Stamp*) — l'outil Tampon (Ctrl+U) : le
   presse-papiers, ou un plan tiré parmi plusieurs selon leurs poids, posé
   d'un clic contre la face visée, tourné et retourné au hasard ; le tirage
   est un numéro, donc l'aperçu est le clic, et le clic droit tire autre
   chose.
26. ~~La **nomenclature**~~ ✅ (les *nomenclatures* de Revit, la liste de
   matériaux de Litematica) — ce que la sélection, sous sa forme, ou le
   presse-papiers demande de RÉUNIR, objet par objet — une porte compte une
   fois, une dalle double deux, une torche murale une torche —, en boîtes de
   shulker et en piles, copiable vers un tableur ; périmée quand ce qu'elle
   recense change, et relevée par section, sans copier la sélection.
27. ~~Le **volume**~~ ✅ (le *Push/Pull* de SketchUp sur une face tracée) —
   l'outil Volume (Ctrl+O) : une face tracée sur n'importe quelle surface,
   fermée, puis tirée en volume ou poussée pour creuser, à la souris ou au
   clavier, en une entrée de journal ; la fiche compte ses cases, la vue
   borde exactement celles qu'elle occupera, et ce que le générateur
   refuserait se refuse avant d'envoyer.
28. ~~Les **figures**~~ ✅ (le cercle, l'arc… de SketchUp, les esquisses de
   Revit) — R fait le tour de six modes de tracé pour le mur, la dalle, le
   toit et le volume : par points, en rectangle, en ellipse (deux coins de
   sa boîte), en cercle (le centre, puis un point de l'anneau), en polygone
   régulier de 3 à 64 côtés (le centre, puis un sommet, tourné vers la
   souris) et en ARC de 1 à 359° (le centre, puis le milieu de l'arc, tourné
   vers l'axe ou la diagonale la plus proche — les seules directions où il
   est symétrique). Un mur en arc suit la courbe, OUVERT : une abside, un
   rempart qui tourne ; une dalle, un toit ou une face de volume en prennent
   la part de tarte. Un nombre tapé est un rayon, ou les deux côtés d'une
   boîte ; la fiche mesure la figure et dit son refus avant le clic, la
   barre d'état dit ses deux clics. Ce qui part est le contour exact des
   cases de la figure : un mur en cercle est une tour ronde, une dalle en
   ellipse le sol d'une arène. Le cran suivant : un mur à ossature qui suive
   une courbe (aujourd'hui, un poteau à chaque marche).
29. ~~La **dernière distance**~~ ✅ (le double-clic du *Push/Pull* de
   SketchUp) — une face de volume fermée qui n'a pas encore bougé : un clic
   sans bouger, ou Entrée, la tire ou la pousse de la distance envoyée
   juste avant, dans son sens, le long de sa propre normale. La fiche le
   dit avant le clic, et son bouton devient « Refaire la dernière
   distance ». Un refus ne devient pas la dernière ; une distance tapée la
   remplace.
30. ~~**Suivre**~~ ✅ (le *Suivez-moi* de SketchUp) — l'outil Suivre
   (Ctrl+S, avec Tirer, Déplacer, Extruder et Volume) : la sélection est un
   PROFIL, une tranche en travers du chemin, et le tracé qu'on clique sur
   le plan — par points, ou en figure par R : rectangle, cercle, ellipse,
   polygone, arc — la balaie : une muraille et son chemin de ronde, les
   gradins d'une arène, un fossé autour d'un château. Chaque colonne prend
   la case du profil à SA distance du tracé ; un coin d'au plus 120° reste
   carré, plus serré il s'arrondit. Pendant le tracé, la vue borde en bleu
   la bande que le profil balaiera, par la règle du moteur, et la fiche dit
   de combien elle s'écarte du tracé de chaque côté, et le tracé tel qu'il
   partira. Un profil que le tracé ne longe pas se refuse AVANT d'envoyer,
   et le tracé reste, pour qu'on le prolonge. Un polygone se suit par ses
   SOMMETS — une tour octogonale a huit pans, pas un escalier —, un cercle,
   une ellipse et un arc par leur courbe exacte. ✅ Le tracé MONTE : Page ↑
   ou Page ↓ entre deux clics fait une rampe — chaque point garde la hauteur
   du plan à son clic —, et la fiche fait s'enrouler un cercle (un escalier
   en colimaçon, tant de blocs par tour, sur des tours, dans un sens, depuis
   le point de l'anneau cliqué) ou un arc (d'un bout à l'autre). La vue
   relève les bords de la bande à la hauteur que le moteur leur donnera.
31. ~~L'**orbite**~~ ✅ (la caméra de la CAO, à la souris seule) — F7, le
   bouton du rail ou un double-clic de molette : le point sous la souris
   devient le point fixe, sans que le regard tourne ; la molette enfoncée
   tourne autour, avec Maj elle glisse, roulée elle approche ; le clavier
   ne vole plus. Un double-clic prend un autre point, F7 rend le vol là où
   l'orbite a mené l'œil. Une croix blanche marque le pivot ; une vue
   enregistrée le retient.
32. ~~La **couche**~~ ✅ (celle de Litematica) — Page ↑ et Page ↓ montent et
   descendent le plan de référence d'un bloc, touche tenue comprise, et la
   vue 3D se coupe au-dessus ; F8 coupe ou découvre la vue. Deux boutons du
   rail : l'orbite et la coupe.
33. ~~La **courbe**~~ ✅ (la *spline* des esquisses de Revit, la courbe de
   SketchUp) — R passe de la polyligne à la courbe, qui se clique pareil :
   un point par clic, le premier la ferme, le dernier ou Entrée la finit.
   Ce qui part est la courbe lisse qui passe par CHAQUE point — la
   Catmull-Rom centripète de l'outil Chemin, sans boucle ni rebroussement
   —, pour le mur, la dalle, le toit, la face d'un volume et Suivre : un
   rempart qui serpente, un bassin, une allée de jardin, une rampe qui
   tourne en montant. La vue montre la courbe qui partira, souris
   comprise ; la fiche compte ses sommets.

Les phases du rendu (`docs/ROADMAP.md`, phase 8) continuent à côté : elles ne
touchent pas à la coque.

## 5. Ce qui ne change pas

- Les formulaires d'opération se GÉNÈRENT depuis les descripteurs du moteur :
  l'habit change leur allure, pas leur origine.
- `etat.rs` décide, `interface.rs` dessine : un rail, une section ou une barre
  n'ont aucune logique à elles.
- Les GESTES purs — combinaisons, polyligne, niveaux, saisie, raccourcis —
  vivent dans `gestes.rs`, sans fenêtre ni monde, et se testent seuls
  (`tests/gestes.rs`) ; ce que l'état en fait se teste dans `tests/outils.rs`.
- La capture reste la vérification : `--theme nuit` la prend dans l'autre
  thème.
