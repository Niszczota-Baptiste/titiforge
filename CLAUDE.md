# CLAUDE.md — contexte pour Claude Code

Lu automatiquement au démarrage. À garder court : ce qui change à chaque commit
appartient au code ou à `docs/`.

## Ce qu'est ce dépôt

**titiforge** — éditeur de mondes Minecraft Java pour des sélections de
plusieurs **milliards** de blocs. Cœur Rust, rendu wgpu, coque `winit + egui`.

Successeur d'`ExeWorldEdit` (Electron + JS), qui **reste en service** et n'est
pas modifié par ce dépôt. Il sert de référence d'écriture : sa table d'états de
blocs, son packing Litematica et ses 44 pièges sont du savoir payé cher.

Cible : **le serveur Minefield d'abord**, Minecraft vanilla ensuite. Ce n'est
pas « du vanilla plus quelques blocs custom » — c'est l'inverse, et les chiffres
le disent (mesurés sur le codex de `titisite`) :

| | |
|---|---|
| Blocs `minefield:*` | **1 678** — contre 882 vanilla, presque le double |
| Formes non-cubes | **73,7 %** (1 236 blocs) ; cubes pleins : 25,1 % (422) |
| Cuboïdes d'un bloc-modèle | **3,52** en moyenne, médiane 1, pire cas 82 |
| Textures citées par les blocs | **2 207**, dont 139 animées et 913 trouées |
| Blocs portant un état | **54 %** (910), à transformer sous rotation |
| Variantes avec rotation | **22 627** déclarées dans `blockstates.json` |
| Le plus complexe | `red_pumpkin_treat_bag` : **82 cuboïdes** dans une case |

Trois conséquences qui ne sont pas négociables :

1. **Le greedy meshing ne couvre qu'un tiers du CATALOGUE Minefield**, et la
   passe de modèles porte près de la moitié de la géométrie d'un build. Les deux
   chiffres sont différents et il faut les deux : 73,7 % des blocs du catalogue
   sont des modèles, mais dans un bâtiment ils ne sont que 9 % des blocs POSÉS —
   un mur est fait de cubes, le décor est semé. Sauf qu'un bloc-modèle vaut 3,58
   cuboïdes : sur une région bâtie, 2,87 M de blocs-modèles portent **9,46 M de
   cuboïdes** contre 28,7 M de cubes pleins qui se fondent en quads. La passe de
   modèles n'est donc pas un repli pour quelques escaliers, et la phase 2 se
   dimensionne sur ce chiffre-là — mesuré sur `Build` (`docs/fixtures.md`), pas
   déduit de la part du catalogue.
2. **Une table de rotation écrite à la main est impossible.** 910 blocs à état,
   avec quatre propriétés que le vanilla n'a pas — `vertical` (16 920
   occurrences), `offset`, `model`, `position`. Les règles DÉRIVÉES des
   `blockstates` ne sont pas un confort, c'est la seule option praticable.
   Mesuré (`tf-blocks`) : **99,3 % des rotations et 97,0 % des miroirs
   Minefield**, zéro faute aux lois du groupe sur 33 844 états, et ce qui
   manque est NOMMÉ. Détail et limites : `docs/RESULTATS.md`.
3. **Un `minefield:*` n'est JAMAIS remappé vanilla.** Sa géométrie et ses états
   se transforment ; son namespace, jamais. Invariant hérité d'`ExeWorldEdit`,
   et il devient central quand les deux tiers du catalogue sont custom.

Le codex extrait vit dans `titisite/public/codex/` : `codex.json` (2 034
entrées avec noms français et catégories), `blockstates.json` (2 560 entrées,
minefield ET vanilla), plus les modèles et textures. C'est la source de vérité
du catalogue — `ExeWorldEdit` le réextrayait par `npm run codex`.

## Où va ce projet

Pas « un MCEdit moderne » : **WorldEdit + MCEdit + SketchUp réunis**, et les
fondations d'un écosystème de création de contenu Minecraft. WorldEdit donne
les opérations de masse, MCEdit l'éditeur de monde, **SketchUp la
CONSTRUCTION** — pousser-tirer, inférence, et des composants qu'on modifie une
fois pour les mettre à jour partout. Les deux premiers transforment ce qui
existe ; le troisième permet de concevoir, et il n'existe nulle part sur
Minecraft.

**Conséquence directe sur tout ce qui s'écrit dès maintenant :** un composant
suppose qu'une opération soit REJOUABLE depuis ses paramètres, pas seulement
annulable depuis ses octets. La couture est POSÉE : `Genre::Operation` porte
un `params: Vec<u8>` opaque au journal, et `RapportRegion::journaliser` est la
seule jonction entre une opération et le journal. Une opération nouvelle qui
veut être rejouable y sérialise son `Plan` ; celle qui ne le veut pas passe
`Vec::new()` et s'annule comme avant. Détail dans `docs/ROADMAP.md`, « La
couture à poser avant la coque ». PNJ, quêtes, routes, outils
cinématiques, génération procédurale, rendu shaders viendront par **greffons**,
jamais dans le cœur.

Priorités, dans cet ordre et sans ambiguïté : **performances à grande échelle,
stabilité, maintenabilité, extensibilité.** Et la règle qui tranche tout le
reste : *aucune évolution future ne doit dégrader le cœur*.

Les six contraintes techniques que ça impose sont dans **`docs/VISION.md`**. Les
deux qui se cassent le plus facilement par inadvertance :

- **Le greffon DÉCRIT, le cœur exécute.** Une API qui laisserait un greffon
  appeler `set_block(x, y, z)` ferait retomber toute opération de greffon à
  l'étage bloc — × 95 perdus, mesuré. Masques, motifs et formes sont des
  DONNÉES que le cœur compile en plan d'exécution.
- **Le journal d'annulation n'est pas un journal de blocs.** Un PNJ posé par un
  greffon doit s'annuler avec le même Ctrl+Z qu'un `//set`. Le journal est une
  suite d'entrées réversibles TYPÉES ; l'instantané de section n'en est qu'une.

**Deux MODES, et un bouton.** Éditer un monde et concevoir un bâtiment ne se
pilotent pas pareil : au **Monde** (`Mode::Edition`, à la Axiom) gauche et
droit posent les deux coins d'un VOLUME, comme WorldEdit, et la main tient
pinceaux, peintres, terrain, formes ; au **Dessin** (`Mode::Conception`, à la
SketchUp et à la Revit) ils désignent des ENTITÉS — face, arête, composant,
mur, dalle. **Un outil n'est que dans UN mode** (`Outil::mode`) et le prendre
y fait passer ; chaque mode garde son outil en main, et ses points en
attente ; l'écran prend l'ACCENT du mode. Ce qui décide d'un clic est une
seule question : `Etat::outil_en_main`.

**Par défaut, le point fixe de la caméra est le JOUEUR, jamais le build**, et
dans les deux modes : tourner fait pivoter le regard autour de l'œil, qui ne
bouge pas. C'est ce que fait Minecraft, donc ce que la main de quiconque
construit sait déjà faire. **L'ORBITE est l'autre pilotage, et elle se
CHOISIT** (F7, ou un double-clic de molette) : le point que la souris désigne
devient le point fixe, et la souris seule tourne autour, glisse et approche —
la caméra de la CAO. Personne ne devine le pivot : c'est la main qui le
désigne, et revenir au vol laisse l'œil là où l'orbite l'a mené. **La caméra
ne dépend pas du mode** — seuls les boutons changent de sens.

La répartition, et elle est FIXE : **molette ENFONCÉE** = tourner, molette +
Maj = panoramique, molette roulée = avancer (en orbite : approcher) ; **gauche
et droit restent aux outils**, en vol comme en orbite. C'est la caméra de SketchUp et la sélection de WorldEdit réunies
sans se marcher dessus — donner la caméra au clic droit coûterait l'un des
deux coins, et c'est le geste que tout utilisateur de WorldEdit connaît par
cœur. Le piège d'`ExeWorldEdit` — *un outil qui coupe la caméra entière
enferme l'utilisateur* — ne peut pas se produire : la caméra a un bouton à
elle, qu'aucun outil ne prend.

Conséquence pour le cœur : *le moteur n'a pas de mode* — une sélection de
Conception se résout en volumes avant d'atteindre `tf-ops`. Le pilotage est
posé et testé sans écran (`tf-render/src/controles.rs`), le reste est de la
phase 4.

Ce qui se pose aujourd'hui, ce sont les **coutures** — registres plutôt
qu'`enum` figés, journal typé, format de projet versionné. Le runtime de
greffons ne se construit pas avant que le cœur soit fini.

### Portée de la 1.0, tranchée

- **Ni PNJ ni quêtes** : greffon de 2.0. Aucun magasin de documents à écrire
  aujourd'hui — seulement la couture pour qu'activer le greffon n'oblige pas à
  migrer les projets de 1.0.
- **Solo**, échange de fichiers exportés. Journal **linéaire**, staging par
  copie locale. Un log d'opérations synchronisé aurait changé le staging,
  l'annulation et le stockage : la question est tranchée, on ne la rouvre pas
  sans raison.
- **Annulation persistante avec points de reprise nommés.** Le journal vit sur
  disque, à format figé et versionné.

## L'idée centrale

Une section Anvil porte **une palette et 4 096 indices**. Presque toutes les
opérations WorldEdit s'expriment sur la palette seule. Le chemin rapide n'est
donc pas « itérer plus vite », c'est **ne pas itérer** :

| Étage | Quand | Coût |
|---|---|---|
| **Palette** | section entièrement couverte, correspondance valeur → valeur | O(palette) |
| **Section** | section entièrement couverte, résultat uniforme | O(1) |
| **Complément** | section que la SÉLECTION couvre au moins à moitié, correspondance valeur → valeur | O(cases hors sélection) |
| **Bloc** | le reste des bordures, ou opération qui lit vraiment chaque case | O(blocs), parallèle |

Mesuré sur 100 663 296 blocs : 0,26 ms par palette contre 26,8 ms par bloc
contre 11 718 ms pour le moteur JS. Voir `docs/RESULTATS.md`. Une sélection
décalée d'un bloc — ce que dessine un utilisateur, qui ne tombe presque jamais
sur un multiple de seize — passe par le complément : **7,7 ms au lieu de
26,0**, et sur la chaîne complète elle coûte ce que coûte l'alignée.

## Invariants à ne jamais casser

1. **On ne touche jamais au fichier source.** Toute opération travaille sur une
   copie de staging et commence par un instantané des sections qu'elle va
   toucher.
2. **Le round-trip Anvil est lossless.** Un chunk non modifié est réémis
   **octet pour octet** — on garde sa charge compressée brute, on ne la
   reconstruit pas. Vérifié en relisant le fichier produit avec un décodeur
   **indépendant**, à garder GELÉ : s'il partageait du code avec `tf-anvil`, le
   test ne prouverait plus rien.
3. **Un bloc n'est JAMAIS un objet.** C'est un `u32` interné dans une palette,
   et la section reste **packée**. C'est le mur qui a tué `we-engine` (154
   o/bloc) et MCEdit2 avant lui.
4. **L'étage palette ne dédoublonne pas** — et donc : *tout ce qui cherche un
   état dans une palette cherche TOUTES les occurrences, jamais la première.*
   Voir les pièges.
5. **Toute génération aléatoire prend une seed**, et un tirage PAR BLOC se
   hache sur la **position** (`hash3(x, y, z, seed)`), jamais sur un état. Un
   générateur à état n'est rejouable que si la boucle visite les cases dans le
   même ordre — contrainte invisible qu'une parallélisation casserait sans
   bruit. C'est ce qui rend `rayon` utilisable sans condition.
6. **Aucune écriture dans une save sans sauvegarde préalable**, et dans cet
   ordre : refuser si Minecraft tient le monde, sauvegarder en zip horodaté,
   puis écrire. Une sauvegarde prise après la première écriture ne sauvegarde
   plus rien.
7. **Il n'existe aucun état « le monde est chargé ».** Une région pleine, c'est
   déjà 100 millions de blocs ; un monde Minefield en fait 80 milliards. Il n'y
   a qu'une fenêtre de résidence plafonnée en **octets**, pilotée par la caméra
   et la sélection, avec éviction LRU.
8. **Une opération ne paie que sa PORTÉE.** Ses bornes décrivent ce qu'elle a
   vraiment écrit — l'instantané d'annulation et le remaillage incrémental s'y
   fient.

## Conventions

- Repère Minecraft partout : **+X = Est, +Z = Sud, +Y = Haut**. Index d'un bloc
  dans une section : `i = y*256 + z*16 + x` (ordre **YZX**).
- Toute traduction monde → région/chunk passe par une division **PLANCHER**.
  Le bloc −1 est dans la région −1, pas la région 0.
- Clé d'identité d'un bloc : le nom seul s'il n'a pas d'état, sinon
  `nom|k=v,k=v` **trié**. Une seule règle dans tout le dépôt — deux règles
  différentes dédoubleraient les palettes.
- **On n'écrit jamais un état par défaut.** `grass_block`, pas
  `grass_block[snowy=false]` : la palette se dédoublerait et un `//replace`
  visant un état exact en raterait la moitié.
- Chaque fonction arrive **avec ses tests**, déterministes.
- **Pas de fixture binaire dans le dépôt** : les tests et les benchs
  construisent leurs régions à la volée depuis une graine. Un `.mca` commité
  est opaque en revue et impossible à faire évoluer. Il y en a **deux**, et les
  confondre fausse tout : `Terrain` (du sous-sol) mesure Anvil, `Build` (un
  bâtiment) mesure le rendu. Voir `docs/fixtures.md`.
- **Un réglage de fixture qu'on n'a pas mesuré se NOMME comme un réglage.** La
  densité de décor d'un build dépend de qui l'a construit ; la présenter comme
  un fait mesuré serait l'erreur que tout ce dépôt s'interdit. Les benchs la
  balaient.
- Un écart de performance ne s'annonce qu'au-delà de **25 %**, sur une
  **médiane de N**. Mesuré dans `we-engine` : `mirror-rotate` a bougé de 18 % à
  code identique.
- Messages de commit en **français**.

## Commandes

```bash
cargo test            # tous les crates (2744 tests aujourd’hui)
cargo clippy --all-targets
cargo fmt

# croisement avec un producteur TIERS (le moteur JS d'ExeWorldEdit) :
node proto/fixtures/gen.mjs
TF_MCA_TIERS=./r.0.1.mca cargo test -p tf-anvil --test croisement -- --nocapture

# mesure continue — fixtures construites en Rust, aucune dépendance extérieure
cargo bench -p tf-bench
cargo run --release -p tf-bench --example profil_build     # ce que la fixture de BUILD produit
cargo run --release -p tf-bench --example poids_editions   # ce qu'une opération fait réécrire
cargo bench -p tf-mesh                                     # le maillage, passe par passe
cargo bench -p tf-ops                                      # les étages, avec leurs COMPTES
cargo run --release -p tf-ops --example compression        # ce que coûte chaque niveau
# le parallèle et le séquentiel doivent rendre le MÊME octet :
cargo run --release -p tf-ops --example empreinte
cargo run --release -p tf-ops --example empreinte --no-default-features
cargo run --release -p tf-mesh --example mailler_build     # la chaîne complète, quads contre instances
# ce qu'une IMAGE DE VOL coûte, cadencée à 60 i/s, par le chemin de la coque —
# arènes seules, puis avec la scène GPU refaite, puis synchronisée
cargo run --release -p tf-app --example vol
cargo run --release -p tf-app --example vol -- --gpu synchro
# ce qu'une RÉGION coûte à rendre résidente — le budget de la phase 5
cargo run --release -p tf-app --example residence
# ce qu'un LASSO coûte, avec et sans l'emprise — et qu'ils rendent les MÊMES cases
cargo run --release -p tf-app --example lasso
# ce que le relevé des NOTES coûte à chaque image, du cas courant au pire —
# et les cases qu'il lit, qui disent pourquoi
cargo run --release -p tf-app --example notes
# ce que juger les cases d'une FORME coûte, de 9 à 256 blocs — d'où le fil moteur
cargo run --release -p tf-app --example forme
# ce que ranger les cases d'un CHEMIN coûte, du trait d'un bloc au tube le
# plus lourd permis — et le COMPTE de cases, qui doit rester le même
cargo run --release -p tf-app --example chemin
# ce que DÉCIDER coûte : le croisement demande × résidence, à l'échelle
cargo run --release -p tf-world --example demande

# Les outils acceptent les TROIS formes d'assets, reconnues au contenu :
#   un codex extrait (un seul blockstates.json), un pack (assets/<ns>/...,
#   en dossier ou en .zip), ou une INSTALLATION de launcher (versions/ +
#   resourcepacks/ + server-resource-packs/ — c'est là que vivent les vraies
#   textures minefield:*). Exemple :
#   capture.exe %APPDATA%\.minefield_1_18 vue.png 1600 --monde D:\monde

# le pack RÉEL du serveur (rien n'est copié dans le dépôt)
cargo run --release -p tf-assets --example recenser     -- ../titisite/public/codex
# la COULEUR des biomes : il faut une INSTALLATION, un pack seul n'a pas `data/`
cargo run --release -p tf-assets --example biomes       -- %APPDATA%\.minefield_1_18
cargo run --release -p tf-assets --example mailler_reel -- ../titisite/public/codex
# la table de tf-bench est ENGENDRÉE par le même code que l'application :
cargo run --release -p tf-assets --example engendrer_catalogue -- ../titisite/public/codex \
    > crates/tf-bench/src/catalogue.rs
TF_PACK=../titisite/public/codex cargo test -p tf-assets --test codex_reel -- --nocapture

# ce que les règles de transformation couvrent, sur le pack RÉEL
cargo run --release -p tf-blocks --example deriver -- ../titisite/public/codex

# UN VRAI MONDE, croisé avec un VRAI pack — ce qu'aucune fixture ne peut dire.
# --zone restreint à un rectangle de CHUNKS (sur un monde plat, 99 % d'air
# dilue tout), --mailler maille pour de vrai ce qui a été relevé.
cargo run --release -p tf-assets --example recenser_monde -- D:\monde ../titisite/public/codex
cargo run --release -p tf-assets --example recenser_monde -- D:\monde ../titisite/public/codex --zone "4,7,10,12" --mailler
# les ENTITÉS d'un vrai monde, et ce que le moteur en ferait (rotation + miroir)
cargo run --release -p tf-ops --example recenser_entites -- D:\monde
cargo run --release -p tf-ops --example recenser_entites -- D:\monde --zone "4,7,10,12"
# les deux invariants porteurs, sur des fichiers que MINECRAFT a écrits
cargo run --release -p tf-ops --example verite_terrain -- D:\monde minecraft:dirt

# UNE OPÉRATION SUR UN VRAI MONDE — le premier bout qu'on peut lancer soi-même.
# Sans --ecrire, tout vit dans une copie de travail et la save n'est pas touchée.
# UNE COMMANDE PAR LIGNE : PowerShell ne connaît pas la continuation d'un shell Unix.
cargo run --release -p tf-ops --example semer  -- D:\monde-essai
cargo run --release -p tf-ops --example editer -- D:\monde-essai
cargo run --release -p tf-ops --example editer -- D:\monde-essai --remplacer minecraft:stone minecraft:dirt --sel "0,-64,0,511,320,511" --compter
# copier / tourner / coller. Sans --pack, les cases bougent mais les états ne
# sont PAS réécrits — l'outil le dit plutôt que de le laisser découvrir en jeu.
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,31,90,31" --copier-vers "64,0,64" --tourner 90 --pack %APPDATA%\.minefield_1_18
# //move et //stack : composées, mais UNE seule entrée de journal
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,31,90,31" --deplacer "64,0,0"
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,31,90,31" --empiler 5 est
# les formes : centrées sur la sélection, et l'opération ne paie QUE la forme
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-40,0,63,20,63" --poser minecraft:stone --sphere 20
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-40,0,63,20,63" --poser minecraft:stone --sphere 20 --creux 2
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-40,0,31,-21,31" --poser minecraft:stone --murs 1
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,255,60,255" --naturaliser
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,63,63" --biome minecraft:desert
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-60,0,63,-20,63" --lisser 4 --passes 3
# … EN FORMES : la matière (le bloc plein), et la famille que le pack lui
# donne — dalles, escaliers, droits ou verticaux, quarts de bloc ; chaque
# genre s'éteint par --choix (quarts=non, dalles_verticales=non…)
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "4,-64,4,108,-10,108" --lisser-formes minecraft:stone --entier rayon=3 --pack ../titisite/public/codex
# PEINDRE EN GARDANT LA FORME : un escalier repeint reste un escalier, une
# dalle verticale une dalle verticale — pinceau, mélange, dégradé, bruit
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "4,-64,4,108,-10,108" --peindre minecraft:andesite --choix formes=oui --pack ../titisite/public/codex
# le RELIEF EN FORMES : la surface visée garde sa fraction — une rampe douce
# en dalles, à 45° en escaliers ; la matière par --choix matiere=…
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,40,63" --pente "8,-41,32" "16,-33,32" --choix en_formes=oui --entier attenuation=0 --pack ../titisite/public/codex
# le DÉGRADÉ : des blocs dans l'ordre, du départ à l'arrivée ; --choix règle
# forme, passage, bouts et cible, les mots tapés sans accent
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-60,0,31,-20,31" --degrade "1:deepslate,1:stone,1:diorite,1:calcite" "0,-60,0" "0,-20,0" --choix passage=doux
# le BRUIT : des blocs tirés par un champ, chacun SA part des cases ;
# --choix règle genre, passage et cible, --entier échelle, octaves, motif…
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-60,0,63,-20,63" --bruit "3:stone,1:diorite" --choix genre=cellules --entier echelle=12
# ce que coûte une case de bruit, genre par genre : le champ, le rang, le bloc
cargo run --release -p tf-ops --example couts_bruit
# le RELIEF : élever de N blocs (négatif : descendre), aplanir à une hauteur,
# mettre en pente entre deux points ; dans une forme s'il y en a une ;
# l'atténuation par --entier, profil, sens et forme par --choix (sans accent)
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,40,63" --elever 6 --sphere 20 --choix profil=rond
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,40,63" --aplanir -20 --choix sens=araser
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-64,0,63,40,63" --pente "0,-30,0" "63,0,0" --choix forme=cone
# AUTOUR D'UN AXE vertical, dont seule la colonne compte : un RÉSEAU de n
# exemplaires (l'original compris ; --entier angle=90 pour moins d'un tour),
# la RÉVOLUTION du profil qu'est la sélection, une TORSION — le sens par
# --choix sens=antihoraire
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "40,-60,8,55,-40,11" --reseau "48,0,32" 6
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "20,-60,30,22,-30,30" --revolution "16,0,30" 360
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "10,-60,10,18,-20,14" --torsion 90 --choix sens=antihoraire
# SUIVRE : le PROFIL qu'est la sélection, balayé le long d'un tracé
# horizontal ENTRE GUILLEMETS — des points (« ferme » au bout le boucle),
# « cercle 16,30 12 », « arc 16,30 12 120 sud », « ellipse 0,0 40,24 »
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "30,-60,7,30,-40,13" --suivre "10,10 50,10 50,50 10,50 ferme"
# … qui MONTE : une rampe par la hauteur de ses points (« @h », gardée par
# les suivants), un cercle ou un arc qui s'enroule (« monte N [tours T]
# [depuis direction] [antihoraire] »)
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "30,-60,7,30,-58,9" --suivre "10,8 40,8@12 40,40@20"
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "26,-60,30,28,-60,30" --suivre "cercle 20,30 6 monte 8 tours 3 depuis est"
# ce qu'il coûte autour d'une VILLE — muraille carrée, en diagonale, tour
# ronde, colimaçon, rampe : temps, mémoire de pointe, chunks décodés et écrits
cargo run --release -p tf-ops --example suivre
# le REMPLISSAGE (//fill, //fillr) : ce qui est relié au départ et lui
# ressemble, dans la sélection, qui le BORNE ; --choix etendue=bassin (ou
# « a plat », « sous le depart »), critere, et bord=refuser pour refuser une
# région qui touche le bord — la case par où elle sort est nommée
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "36,6,36,50,18,50" --remplissage minecraft:glass "42,11,42" --choix bord=refuser
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "36,6,36,50,18,50" --remplissage minecraft:glass "42,10,42" --choix etendue=bassin
# la NOMENCLATURE : ce que la sélection, sous sa forme, demande d'OBJETS —
# en boîtes de shulker et en piles. Lue : rien n'est écrit
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,60,0,31,90,31" --nomenclature
# ce qu'elle coûte, alignée, décalée d'un bloc, en sphère — croisée à la copie
cargo run --release -p tf-ops --example recensement
# //hollow : TOPOLOGIQUE. Ce qu'aucun chemin de vide ne relie au dehors s'en va.
# C'est la seule opération qui matérialise toute la sélection — elle l'annonce.
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-40,0,20,-20,20" --creuser
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "0,-40,0,20,-20,20" --creuser --epaisseur 3
# Les GESTES de sélection, dans l'ordre tapé, avant l'opération.
# //expand pousse UNE face ; //chunk et --sections sont les DEUX moitiés de ce
# qui donne l'étage palette — l'outil COMPTE les sections entièrement couvertes
# plutôt que d'annoncer « alignée », qui est vrai et ne prouve rien.
cargo run --release -p tf-ops --example editer -- D:\monde-essai --sel "3,-40,5,20,-20,40" --pousser est 5 --chunk --sections --poser minecraft:stone

# le .exe WINDOWS, depuis Linux — pour donner l'outil à quelqu'un qui n'a pas Rust
# (apt install mingw-w64 ; rustup target add x86_64-pc-windows-gnu)
cargo build --release --target x86_64-pc-windows-gnu -p tf-ops --example editer --example semer
# l'APPLICATION et la mesure de vol : `--bin` ET `--example` dans la même
# invocation, sinon le binaire resterait celui d'avant (piège ci-dessous)
cargo build --release --target x86_64-pc-windows-gnu -p tf-app --bin titiforge --example vol

# une image, SANS écran (lavapipe suffit : apt install mesa-vulkan-drivers)
cargo run --release -p tf-render --example adaptateur
cargo run --release -p tf-render --example capture -- ../titisite/public/codex vue.png 1000
# le même, sur une VRAIE save — --zone borne au chunk près, parce qu'il
# n'existe aucun état « le monde est chargé »
cargo run --release -p tf-render --example capture -- ../titisite/public/codex vue.png 1400 --monde D:\monde --zone "4,7,10,12" 
# LE DÉCOUPAGE, vu : les chunks comme F3+G, et les .mca que le jeu ne montre
# PAS. Les chunks se teintent par la parité de LEUR .mca : la couleur change à
# la frontière de fichier, donc on voit à quel .mca appartient ce qu'on regarde.
# Le rayon est en CELLULES — 0 = la sienne seulement.
cargo run --release -p tf-render --example capture -- ../titisite/public/codex vue.png 900 --chunks 3 --mca 1
TF_PRES=1 cargo run --release -p tf-render --example capture -- ../titisite/public/codex pres.png

# LA COQUE. Une fenêtre, un vol à la Minecraft (molette ENFONCÉE pour tourner,
# +Maj panoramique, molette roulée pour avancer ; gauche et droit restent aux
# outils) ou une ORBITE autour du point visé (F7, double-clic de molette), la
# visée SOUS LA SOURIS, la sélection à deux coins, l'accrochage.
# SANS ARGUMENT : l'installation de Minecraft trouvée sur la machine, et
# l'ACCUEIL — les saves, les récents, un chemin, un dossier à glisser.
cargo run --release -p tf-app
cargo run --release -p tf-app -- ../titisite/public/codex --capture accueil.png --accueil
cargo run --release -p tf-app -- ../titisite/public/codex
cargo run --release -p tf-app -- ../titisite/public/codex --monde D:\monde --zone "4,7,10,12"
# Elle se dessine aussi dans une TEXTURE — interface comprise — donc elle se
# regarde depuis une machine sans écran, et elle se vérifiera au pixel.
cargo run --release -p tf-app -- ../titisite/public/codex --capture ecran.png --taille 1400x900
cargo run --release -p tf-app -- ../titisite/public/codex --capture dessin.png --mode dessin
# une VUE DE PLUS à côté de la principale — en plan, en élévation ou en 3D ;
# une FENÊTRE mise devant son onglet (son nom de fichier : catalogue,
# bloc-actif, presse-papiers…) ; des FAVORIS et des PALETTES nommées
cargo run --release -p tf-app -- ../titisite/public/codex --capture vues.png --vue-de-plus plan --curseur 500,420
cargo run --release -p tf-app -- ../titisite/public/codex --capture blocs.png --fenetre catalogue --fenetre bloc-actif --favoris "stone;glass" --palette "Sable:sand,sandstone" --bloc "oak_stairs[facing=east]"
# le CATALOGUE : une recherche (le nom français compte) et un rayon (tout,
# minecraft, minefield, ou une catégorie du codex, sans accent)
cargo run --release -p tf-app -- ../titisite/public/codex --capture chaises.png --catalogue "chaise" --rayon-catalogue decoration
# la liste des blocs du SERVEUR embarquée, réengendrée depuis le codex du site
# — écrite par Rust, jamais par `>` (PowerShell écrirait de l'UTF-16) —, puis
# croisée au codex
cargo run --release -p tf-app --example engendrer_minefield -- ../titisite/public/codex crates/tf-app/src/minefield.txt
TF_PACK=../titisite/public/codex cargo test -p tf-app --test minefield
# les formes de la pierre du serveur — dalle et escalier verticaux, quart de
# bloc — telles que le lissage en formes les lit, croisées au pack des tests
TF_PACK=../titisite/public/codex cargo test -p tf-ops --test lissage_formes
# la fiche de « Lisser en formes » : ses interrupteurs et la FAMILLE lue dans
# le pack (une fenêtre haute : la fiche est longue)
cargo run --release -p tf-app -- ../titisite/public/codex --capture fiche.png --taille 1400x1700 --operation lisser-formes --fenetre operation
# une MESURE du mètre, figée, et son étiquette dans la vue (deux cases ; le
# nom d'outil se tape sans accent)
cargo run --release -p tf-app -- ../titisite/public/codex --capture metre.png --outil metre --mesure "0,-10,63 62,-10,63"
# l'outil FORME, sa forme et sa taille liée (sans accent) ; l'aperçu tombe sur
# la face visée par --curseur
cargo run --release -p tf-app -- ../titisite/public/codex --capture forme.png --forme "dome 21" --curseur 720,250
# l'outil TEXTE, son texte (« \n » pour une ligne de plus) et son aperçu sur
# la face visée par --curseur
cargo run --release -p tf-app -- ../titisite/public/codex --capture texte.png --texte "Minefield" --curseur 720,250
# l'outil CHEMIN : sa courbe (facultative, sans accent) puis un nœud par
# case ; la courbe file jusqu'au curseur, comme le prochain nœud
cargo run --release -p tf-app -- ../titisite/public/codex --capture chemin.png --chemin "chainette 0,-10,0 40,-10,0 40,-10,40" --curseur 720,250
# le peintre en DÉGRADÉ : forme et passage facultatifs (sans accent), puis
# le départ et l'arrivée, qui est TENUE ; la vue gradue chaque relais
cargo run --release -p tf-app -- ../titisite/public/codex --capture degrade.png --degrade "sphere doux 0,-10,0 40,-10,0" --curseur 720,250
# le peintre à BRUIT : genre, passage, échelle puis numéro de motif, chacun
# facultatif (sans accent) ; la fiche montre la tranche que le moteur peindrait
cargo run --release -p tf-app -- ../titisite/public/codex --capture bruit.png --bruit "cellules doux 12" --curseur 720,250
# l'ASSISTANT DE DÉGRADÉ : le nombre de cases (facultatif) puis les blocs
# épinglés ; il s'ouvre sous la fiche du peintre en main, le dégradé sinon
cargo run --release -p tf-app -- ../titisite/public/codex --capture gamme.png --gamme "10 deepslate calcite" --degrade "0,-10,0 40,-10,0"
# ce que la table des couleurs coûte sur le pack, et ce qu'une rangée choisit
cargo run --release -p tf-app --example gamme -- ../titisite/public/codex "10 deepslate calcite"
# la PENTE : sa forme et son sens (facultatifs, sans accent), puis le départ
# et l'arrivée, qui est TENUE ; le RELIEF n'a que son outil
cargo run --release -p tf-app -- ../titisite/public/codex --capture pente.png --pente "cone remblayer 0,-10,0 40,-10,0" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture relief.png --outil relief --curseur 720,250
# RÉSEAU, RÉVOLUTION, TORSION : la fiche, ses champs tapés — `--param` prend
# aussi les nombres et les points, « x,y,z » — et l'aperçu dans la vue
cargo run --release -p tf-app -- ../titisite/public/codex --capture reseau.png --operation reseau --param axe=4,0,32 --param nombre=6
cargo run --release -p tf-app -- ../titisite/public/codex --capture torsion.png --operation torsion --param angle=120
# le POT DE PEINTURE : l'étendue (sans accent), la portée, puis une FUITE à
# marquer — sa case et son côté ; la portée se montre autour du curseur
cargo run --release -p tf-app -- ../titisite/public/codex --capture pot.png --pot "bassin 6" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture fuite.png --pot "volume 6 40,1,29 est" --curseur 720,250
# le TAMPON : ses réglages (tourner, retourner, air, un numéro de tirage ;
# sans accent), puis ses plans après des « ; » — sans plan, le presse-papiers
cargo run --release -p tf-app -- ../titisite/public/codex --capture tampon.png --importer porte.litematic --tampon "tourner 3" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture tampon.png --tampon "tourner retourner; plans\arbres\chene.schem; plans\arbres\bouleau.schem" --curseur 720,250
# la NOMENCLATURE de ce qui est ouvert, reçue et dépliée (il faut un monde)
cargo run --release -p tf-app -- ../titisite/public/codex --capture nomenclature.png --monde D:\monde-essai --nomenclature
# le VOLUME : la face (sans accent : haut, bas, nord, sud, est, ouest), sa
# frontière, ses points dans son plan, puis ses couches — sans elles, la face
# reste ouverte ; positives elle est tirée, négatives poussée
cargo run --release -p tf-app -- ../titisite/public/codex --capture volume.png --volume "haut -9 0,0 20,0 20,12 0,12 8"
# … ou tracé par une FIGURE (rectangle, ellipse, cercle, polygone, arc, sans
# accent ; `cotes=N`, `angle=N`) : son premier point, puis le second, comme
# deux clics — en arc, la face est le SECTEUR
cargo run --release -p tf-app -- ../titisite/public/codex --capture tour.png --volume "haut -9 polygone cotes=6 0,0 9,0 12"
# une FIGURE en cours de tracé — le mur, ou l'outil de `--outil` (dalle,
# toit) : le mode, `cotes=N`, `angle=N`, puis le point posé ; le second suit
# --curseur. Le mur en arc reste OUVERT, la dalle en prend le secteur
cargo run --release -p tf-app -- ../titisite/public/codex --capture cercle.png --trace "cercle 0,0" --curseur 720,250
cargo run --release -p tf-app -- ../titisite/public/codex --capture arc.png --trace "arc angle=120 0,0" --curseur 720,250
# une COURBE : ses points posés, la souris en est le suivant
cargo run --release -p tf-app -- ../titisite/public/codex --capture courbe.png --trace "courbe 0,0 12,9 24,0" --curseur 720,250
# la SYMÉTRIE : le nœud en blocs (demi-blocs compris), puis ses miroirs (x, z)
# et sa rotation (2, 4) ; avec un autre outil, ses aperçus se dédoublent
cargo run --release -p tf-app -- ../titisite/public/codex --capture sym.png --symetrie "0.5,-10,0.5 x z" --forme "sphere 9" --curseur 720,250
# l'ÉLÉVATION, sa coupe poussée de 100 blocs, et des NIVEAUX nommés (un nom
# et sa hauteur ; l'étoile sur celui où l'on bâtit) : leurs lignes s'y tracent
cargo run --release -p tf-app -- ../titisite/public/codex --capture niveaux.png --vue "elevation 100" --niveaux "Sol:-20;Étage 1:-10*;Toit:12"
# l'ORBITE autour du bloc sous --curseur, tournée de tant de degrés ; la
# COUCHE montée (ou descendue) de tant de blocs, comme autant de Page ↑
cargo run --release -p tf-app -- ../titisite/public/codex --capture orbite.png --vue "orbite 60" --curseur 720,250
# … approchée de 14 crans de molette, sans la sélection de démonstration ni
# le quadrillage : une capture de TERRAIN, de près
cargo run --release -p tf-app -- ../titisite/public/codex --capture pres.png --monde D:\monde --zone "0,0,6,6" --vue "orbite 25 14" --curseur 860,400 --sans-selection
cargo run --release -p tf-app -- ../titisite/public/codex --capture couche.png --vue "couche -6"
# les VUES enregistrées, en onglets : des noms séparés par « ; », une étoile
# à la fin épingle la vue
cargo run --release -p tf-app -- ../titisite/public/codex --capture vues.png --vues "Tour nord;Pont*;Cour"
# des NOTES, séparées par « ; » : la case, la face (sans accent), le texte ;
# l'outil Note en main, sauf --outil
cargo run --release -p tf-app -- ../titisite/public/codex --capture notes.png --notes "0,-10,0 haut Porte du donjon;8,-10,3 nord À finir"
# le NAVIGATEUR DE PROJET déplié, et sa recherche si un texte suit (sans
# accent) ; les rameaux d'une recherche s'ouvrent d'eux-mêmes
cargo run --release -p tf-app -- ../titisite/public/codex --capture projet.png --niveaux "Sol:-20*;Étage 1:-10;Toit:12" --vues "Tour nord;Pont*" --notes "0,-10,0 haut Porte du donjon" --projet
cargo run --release -p tf-app -- ../titisite/public/codex --capture projet.png --monde D:\monde-essai --projet "colombage"
# l'ÉLÉMENT CHOISI et des champs qui attendent : son numéro, puis type=,
# base= (le dessus d'une dalle), x=, z= (un décalage), case= (une
# ouverture) ; la fiche dit « modifié », la vue montre en ambre où il irait
cargo run --release -p tf-app -- ../titisite/public/codex --capture element.png --monde D:\monde-essai --choisir "2 base=67 x=4"
# la FICHE d'une opération, champs de bloc tapés comme au clavier
cargo run --release -p tf-app -- ../titisite/public/codex --capture rempl.png --operation remplacer --param de=grass_block --param vers=dirt
# l'autre THÈME : « ardoise » (Axiom, par défaut), « graphite » (Apple) ou
# « nuit » (le site)
cargo run --release -p tf-app -- ../titisite/public/codex --capture site.png --theme nuit
# les ICÔNES de tous les blocs d'un pack : ce qu'elles coûtent, et une planche
cargo run --release -p tf-assets --example vignettes -- ../titisite/public/codex planche.png
# une capture n'a pas de souris : son curseur est au centre, sauf --curseur (en
# pixels, depuis le haut à gauche) — le contour du bloc visé doit tomber dessous
cargo run --release -p tf-app -- ../titisite/public/codex --capture vise.png --curseur 640,640
# un fichier d'échange dans le presse-papiers : l'outil Coller et son contour
# d'arrivée. Le format se reconnaît au CONTENU, jamais à l'extension
cargo run --release -p tf-app -- ../titisite/public/codex --capture coller.png --importer porte.litematic
# la BIBLIOTHÈQUE de plans dépliée, et le rangement ouvert sur un nom comme
# après Ctrl+P — TITIFORGE_PLANS désigne un autre dossier que `plans/`
cargo run --release -p tf-app -- ../titisite/public/codex --capture plans.png --plans
cargo run --release -p tf-app -- ../titisite/public/codex --capture ranger.png --importer porte.litematic --ranger "tours/porte"
cargo run --release -p tf-formats --example lire -- porte.litematic
cargo run --release -p tf-formats --example formats
cargo bench -p tf-bench -- --save-baseline v0   # figer la référence
cargo bench -p tf-bench -- --baseline v0        # comparer

# le prototype de mesure (gelé, cité dans docs/RESULTATS.md)
cargo run --release -p tf-proto -- ./r.0.1.mca
```

Un écart ne compte **qu'au-delà de 25 %**, sur une médiane : mesuré dans
`we-engine`, un scénario a bougé de 18 % à code identique.

Le profil de test active `overflow-checks` : tout ce dépôt est de
l'arithmétique d'indices, et un débordement silencieux y produit une corruption
de save, pas un plantage.

`docs/ETAT.md` est la page d'état : tests, mesures, trous, et **la commande qui
rejoue chaque chiffre**. C'est là qu'on regarde avant de dire « c'est rapide ».

## Structure visée

```
crates/
  tf-nbt/      lecteur zéro-copie CIBLÉ, écrivain  ✅ phase 0
  tf-anvil/    .mca lecture/écriture, splice lossless, 1.13→1.21, .mcc ✅
               block entities ✅ · entités (`entities/`) ✅ · biomes 1.18+ ✅
  tf-blocks/   règles de transformation DÉRIVÉES du pack ✅ · internement à venir
  tf-world/    adressage ✅ · résidence ✅ · source ✅ · staging ✅ · journal ✅
               (typé, ajout seul, avec paramètres de REJEU) · découpage ✅
               (cellules de chunk et de .mca, `//chunk` et les sections)
               LECTURE D'UNE PORTION sur tous les cœurs ✅ (`sections_de_si`) :
               par lots de chunks, chaque fil dans SA table d'états, puis
               une fusion dans l'ordre des chunks — mêmes sections, mêmes
               numéros d'état que la lecture séquentielle
               SÉANCE ✅ (`session.rs`) : copie de travail et annulation qui
               survivent à la fermeture ; la copie connaît la BASE de chaque
               région et refuse d'écrire par-dessus ce que le jeu a changé
               sélection ✅ : deux coins, `//expand`, la FACE qu'on attrape,
               et le POUSSER-TIRER (combien de blocs, et quelle TRANCHE)
               inférence ✅ : accrocher à ce qui est BÂTI, et DIRE à quoi
  tf-ops/      4 étages ✅ · masques ✅ · motifs ✅ · staging+journal ✅
               COMPLÉMENT ✅ (`Section::changer_dans`) : une section que la
               sélection couvre au moins à moitié change par sa PALETTE, et
               seules les cases du DEHORS qui portaient une entrée changée
               sont repointées, sur place, vers un doublon qui garde l'ancien
               état — ni dépack ni repack ; le compte vient des mots packés,
               seize cases à la fois. Sa règle est UNE fonction de la section
               (`complement_possible`), que le verdict lit sans rien dépacker
               et que l'exécution relit
               CATALOGUE ✅ : ce que les opérations disent d'elles-mêmes —
               noms, paramètres, bornes, coût. Un hôte ne réécrit plus rien
               EXÉCUTEUR ✅ : un seul aiguillage, et le REJEU d'une entrée de
               journal sur la copie de travail (annuler / refaire)
               jonction rapport → entrée de journal ✅
               presse-papiers ✅ · rotation/miroir ✅ · block entities ✅
               ENTITÉS ✅ : cadres, tableaux, bêtes suivent copie, rotation,
               déplacement ; nouveaux UUID pour une copie, les mêmes pour un
               déplacement ; ce qui ne se transforme pas est NOMMÉ
               //move ✅ · //stack ✅ · formes ✅ · portée `Colonne` ✅
               //naturalize ✅ · //setbiome ✅ · //smooth ✅ · //hollow ✅
               LISSER EN FORMES ✅ (`lissage_formes.rs`, `//smooth`) : la
               surface gardée FRACTIONNAIRE (virgule fixe, division
               euclidienne), puis chaque case du bord habillée de la forme
               d'une FAMILLE qui l'épouse le mieux en huitièmes — dalles,
               escaliers, droits ou verticaux, quarts de bloc, tirés du pack
               depuis le nom du bloc plein (`famille`) ; l'occupation vient
               du pack (`Noms::formes`), jamais d'une table. Ni surplomb ni
               forme tournante ; les escaliers prennent la forme que le jeu
               leur recalculerait parmi ceux qu'on pose, chunk voisin
               compris ; jamais une grotte comblée, la surface relue en
               comptant les formes pour ce qu'elles remplissent
               PEINDRE EN GARDANT LA FORME ✅ (`garde_forme.rs`, « Garder
               les formes » de peindre, mélange, dégradé, bruit) : le
               peintre choisit la matière par case comme avant, puis chaque
               escalier, dalle, quart de bloc devient CELUI de la matière —
               propriétés par la règle de « Remplacer en gardant l'état »,
               et la forme MESURÉE en huitièmes : un arrivant qui ne
               remplirait pas les mêmes (une dalle du jeu sans `vertical`)
               n'est pas la même forme, elle reste et se NOMME. Une section
               d'un seul bloc garde l'étage palette
               RELIEF EN FORMES ✅ (« En formes » d'élever, aplanir, pente) :
               la carte visée du relief calculée en 4 096ᵉ de bloc
               (`Terrassement::visee_en`, la même règle qu'au bloc près,
               `un = 1`), puis habillée par l'écrivain du lissage en formes
               (`Pret::ecrivain`) ; ne décode que les colonnes qui changent
               (`cases_des_changements`). Une rampe douce se pose en dalles,
               une rampe à 45° en escaliers
               POSER EN FORMES ✅ (`poser-formes`) : la forme posée du bloc
               plein d'une famille, puis son DESSUS — moyenné le long d'elle
               seule, jamais du terrain d'à côté — habillé dans la case du
               dessus et celle d'au-dessus. Une forme AU HUITIÈME PRÈS
               (`Forme::Huitiemes`, `huitiemes.rs` : des cases, et le masque
               des cases du bord ; la symétrie en permute les bits, l'union
               les réunit) s'habille dans TOUTES les orientations — dalles
               du haut, escaliers retournés, dalles et escaliers verticaux,
               quarts de bloc (`famille_toutes`)
               L'HABILLEUR ✅ (`lissage_formes::Habilleur`) : la forme la plus
               proche, la règle du jeu pour les escaliers, puis chaque case
               qui laisserait un huitième dehors monte d'un CRAN — la plus
               proche qui couvre à égalité, puis le plein — jusqu'à ce
               qu'aucune n'en perde : ÉTANCHE, un toit, une coque, un tube
               n'ont pas de trou. Le même sert au monde (`HabitEnHuitiemes`)
               et aux éléments typés (`habit_en_cles`)
               COMPOSANTS ✅ (`composant.rs`) : une définition, N instances,
               la mise à jour PARTOUT (toutes les dimensions) en une entrée
               de journal ; n'écrit que ce qui CHANGE entre deux définitions,
               rogné ; tout ou rien (`defaire_rapport`)
               ENSEMBLES DE CASES ✅ (`ensemble.rs`, `Forme::Cases`) : une
               sélection qu'aucune formule ne décrit, rangée par SECTIONS —
               sa couverture se LIT, donc le cœur garde l'étage palette ;
               son contour se calcule en arêtes fusionnées, plafonnées ;
               il se DÉCALE (`Ensemble::decale`) par renommage de sections
               quand le pas est multiple de seize
               FORMES LIBRES dans le presse-papiers et le //move ✅
               (`copier_dans`, `deplacer_dans`, `Presse::restreindre`) : ce
               qui est hors de la forme n'est ni copié, ni effacé, ni écrit
               à l'arrivée — l'air hors forme porte un marqueur (`HORS_FORME`)
               que la pose saute —, et coffres comme entités ne suivent que
               si leur case est dans la forme
               BAGUETTE ✅ (`baguette.rs`) : une lecture, puis une diffusion
               pure ; tronquée ou coupée, elle le DIT
               PINCEAU, MUR, DALLE ✅ (`trace.rs`) : remplis par RANGÉES, et
               leur coût se dit AVANT de construire (`Refus`)
               ÉLÉMENTS TYPÉS ✅ (`elements.rs`) : un TYPE de mur ou de dalle
               (remplissage, cadre ou bordure, épaisseur, hauteur) et ses N
               éléments, qui gardent leur tracé ; changer le type les
               redessine TOUS en une entrée de journal, n'écrit que ce qui
               change — une fenêtre percée à la main survit — et le document
               `titiforge-elements` du monde suit les blocs
               OUVERTURES ✅ : portes, fenêtres, passages HÉBERGÉS dans un
               mur typé — ils percent son rendu, le suivent quand son type
               change et partent avec lui ; `facing`/`hinge` par la règle
               du jeu ; jamais sur un jambage (document en version 2)
               TOITS ✅ (`toit.rs`) : à deux pans, à croupe, en appentis,
               depuis une EMPRISE tracée comme une dalle ; débord, pignons,
               faîtage ; chaque marche porte la forme que le jeu lui
               recalculerait — croisé à une transcription indépendante de
               `getStairsShape` (document en version 3). EN FORMES
               (`HabitToit`, document en version 4) : au huitième près, à une
               PENTE libre en demi-blocs par bloc (`Toit::huitiemes` : les
               rangs du toit d'escaliers sur une grille deux fois plus fine,
               chaque demi-colonne descendant jusqu'au fond de sa case et
               au-dessus de sa voisine d'aval), habillé par l'habilleur dans
               une famille FIGÉE dans le type (`FamilleFigee`) — le rendu
               reste pur, se rejoue sans le pack, et ne change pas quand le
               pack change ; pignons sous la plus basse case du contour
               MODIFIER UN ÉLÉMENT ✅ (`elements::modifier`) : son type —
               dans sa catégorie — et son implantation ; il garde son
               numéro, donc son RANG dans le composite, et ses ouvertures
               le suivent, en une entrée de journal ; n'écrit que ce qui
               change. Ce qui se juge sans le monde est une fonction PURE
               du document (`verifier_modification`), que la coque appelle
               aussi : la fiche et le moteur ne peuvent pas se contredire
               RENOMMER ✅ (`renommer.rs`) : remplacer par NOM en gardant
               l'état — un bloc (`//replace ^`) ou une ESSENCE lue dans un
               exemple (chêne → sapin, dans tous les noms, `minefield:*`
               compris) ; l'étage palette réécrit des ENTRÉES, une bordure
               ses cases ; le pack dit ce qui EXISTE, ce qui manque est
               NOMMÉ, et les block entities restent
               SCULPTURE ✅ : « ajouter » (l'AIR seul — le contraire exact
               de « peindre », les trois airs compris) et « lisser » dans
               une FORME — la carte se lit sur toute la sélection élargie,
               la forme ne borne que l'ÉCRITURE
               EXTRUSION ✅ (`extrusion.rs`, `//extrude`) : une FACE — les
               cases reliées qui regardent du même côté, exposées —, et
               des COLONNES qui prolongent chacune son bloc (état compris)
               jusqu'à ce qui est bâti, ou reculent jusqu'au vide ; une
               lecture bornée aux colonnes, une passe par état, tout ou
               rien
               PIVOT ✅ (`pivot.rs`, `//rotate`, `//flip`) : tourner ou
               retourner SUR PLACE, autour du centre de la sélection —
               division TRONQUÉE, donc un geste et son inverse rendent la
               boîte exacte ; états, coffres et entités (UUID gardés)
               suivent ; une forme libre tourne pour ce qu'elle est ; la
               garde du terrain passe AVANT la première écriture, puis
               effacer, reposer, faire suivre — une entrée de journal.
               `copier-vers` accepte maintenant une FORME
               DÉGRADÉ ✅ (`degrade.rs`, le *Gradient Painter*) : des blocs
               DANS L'ORDRE, chacun une bande de sa largeur, du départ à
               l'arrivée — en plan ou en sphère ; net, linéaire ou doux ;
               prolongé ou borné. Arithmétique ENTIÈRE et exacte (demi-
               unités, `r²` sur 128 bits), tramage haché sur la position
               avec un sel figé ; ce que les types ne tiendraient pas est
               REFUSÉ et nommé. L'étage bloc, par le chemin du mélange
               (`Tireur`, monomorphisé) — sauf une section qui tient
               entière dans une bande PURE, ni passage ni bout borné :
               elle prend l'étage section, palette ou complément, et le
               verdict le lit sur sa GÉOMÉTRIE sans rien dépacker
               (`TirageDegrade::bande_de_la_boite`, `Plan::uniforme_sur`).
               Un passage est centré
               sur le BORD de deux bandes, sur la moitié de la plus
               étroite : chaque bloc garde sa PART, largeurs inégales
               comprises
               BRUIT ✅ (`bruit.rs`, le *Noise Painter*) : perlin, veines,
               cellules, fissures, blanc ; échelle, étirement vertical,
               octaves, désordre des germes, numéro de MOTIF. Le champ est
               ÉGALISÉ par sa répartition MESURÉE, puis découpé comme un
               dégradé — chaque bloc couvre SA PART des cases, quel que
               soit le champ ; un plateau se départage par hachage. Le
               rang se lit par un index de seaux EXACT (croisé à la
               dichotomie) ; sels FIGÉS, empreintes au bit près
               SYMÉTRIE ✅ (`symetrie.rs`, le *Setup Symmetry*) : un NŒUD
               en DEMI-blocs — milieu d'un bloc, d'une face, d'une arête,
               ou un coin —, deux miroirs, une rotation ; le GROUPE se
               calcule (deux miroirs font le demi-tour, un miroir et le
               quart les huit) et le quart de tour refuse le seul nœud où
               il sortirait de la grille. Les paramètres suivent selon ce
               qu'ils SONT : un `Saisie::Point` comme une case, un vecteur
               par sa partie linéaire, une direction, une transformation
               conjuguée, un bloc par la règle du pack. Les images aux
               mêmes paramètres font UNE passe sur l'union de leurs formes,
               et toutes les passes UNE entrée de journal, tout ou rien
               (`CompteRendu::absorber`). Pas de miroir haut-bas : aucune
               règle ne sait renverser un escalier
               RELIEF ✅ (`terrassement.rs`, l'*Elevation*, le *Flatten* et
               le *Slope* d'Axiom) : élever, aplanir, mettre en pente — en
               rampe ou en cône —, sur la découpe du lissage : une passe de
               LECTURE (la surface), un calcul PUR (la carte VISÉE), une
               écriture à portée `Colonne`. La forme ne dit que QUELLES
               colonnes bougent ; chacune bouge d'autant plus qu'elle est
               loin du BORD (distance euclidienne EXACTE, pas au centre :
               le long d'un trait, un centre ferait une file de bosses),
               l'atténuation dit sur quelle part, le profil comment. La
               surface bouge avec sa PEAU — dessus, dessous, remplissage,
               lus dans le monde : une fleur ne devient pas une tour, une
               dune reste en sable. Niveler, remblayer ou araser ; une
               colonne dont le sol dépasse la sélection n'est pas à nous.
               La rampe est exacte en entiers
               RÉSEAU, RÉVOLUTION, TORSION ✅ (`axe.rs`, le *Modify*
               d'Axiom) : des copies autour d'un AXE vertical, l'original
               compris ; un PROFIL balayé autour de l'axe, chaque colonne
               prenant le bloc du profil à SA distance ; des couches
               tordues, le bas immobile. Un angle LIBRE, donc une
               trigonométrie qu'aucune bibliothèque ne fournit pareille
               partout : l'angle est un rationnel de degrés réduit AVANT
               tout flottant, sinus et cosinus une série de Taylor sur
               [0, 45°] passée en virgule fixe (2³⁰), empreinte FIGÉE.
               Chaque case d'arrivée TIRE la case de départ qui contient
               l'image réciproque de son centre (`Axe::rangee` : deux
               additions par colonne), les états tournent du quart LE
               PLUS PROCHE ; la boîte d'arrivée est la préimage EXACTE de
               la sélection (rationnels sur 128 bits), jamais une marge.
               Les coffres, eux, se POUSSENT : chacun va où arrive le
               centre de sa case, la plus proche case libre s'il y a
               collision, anneau par anneau ; un coffre posé sur l'air
               n'a pas de bloc qui le porte, il est sauté et pas compté.
               Tout ce qui peut arriver se vérifie AVANT de lire, puis UNE
               entrée de journal ; une passe qui échoue défait les autres
               REMPLISSAGE ✅ (`remplissage.rs`, le *Floodfill* d'Axiom,
               `//fill` et `//fillr`) : ce qui est RELIÉ au départ et lui
               RESSEMBLE prend le bloc — en volume, à plat dans le plan
               d'une face, sous le départ, ou en BASSIN, qui monte comme
               l'eau d'une couche tant qu'elle ne fuit pas. Les trois airs
               ne font qu'un vide ; ailleurs, même bloc ou même état. Une
               lecture (la sélection ET une case autour), une diffusion
               PURE — croisée à une diffusion lente, recalculée autrement,
               sur trois mille extraits —, puis une pose dans la forme
               libre qu'est la région : l'étage palette là où elle couvre
               des sections, UNE entrée de journal. La sélection borne :
               son bord fait mur (« rogner », le défaut), ou une région qui
               le touche est REFUSÉE et la case par où elle sort NOMMÉE
               (`Erreur::Fuite`) — c'est là qu'est le trou
               RECENSEMENT ✅ (`recensement.rs`) : ce que la sélection PORTE,
               sous sa forme, compté par SECTION — d'un seul bloc en O(1),
               entière par son histogramme, la bordure seule case par case ;
               ce qui n'existe pas (région, chunk jamais généré) compté à
               part, une charge illisible en ERREUR, rien d'écrit. Croisé à
               la copie : mêmes états, au bloc près, 3 à 7 × plus vite et
               une section en mémoire au lieu de toute la sélection
               NOMENCLATURE ✅ (`nomenclature.rs`) : des CASES aux OBJETS,
               pur — une porte compte une fois, une dalle double deux, une
               torche murale une torche, trois bougies trois, un pot fleuri
               le pot ET la plante ; les règles se lisent sur les PROPRIÉTÉS
               (`half`, `part`, `type`) quand le jeu les y met, donc valent
               pour `minefield:*`, qui est son propre objet ; ce qu'aucun
               objet ne pose (feu, portail) compté à part et NOMMÉ ; rangé
               en boîtes de shulker et en piles (`taille_de_pile`)
               PRISME ✅ (`trace.rs`, `prisme`) : une face TRACÉE dans l'un
               des trois plans — la règle de la dalle, intérieur exact plus
               contour — étirée sur des couches le long de sa normale ;
               rognée à la hauteur du monde quel que soit l'axe, et son
               coût dit AVANT de construire (`Refus`), comme le mur
               FIGURES ✅ (`figure.rs`) : cercle, ellipse, polygone
               régulier, rendus en POLYGONE RECTILIGNE — le contour exact
               de leurs cases, marche par marche : la dalle en redonne
               exactement les cases, l'anneau fermé du mur exactement le
               bord en 8-voisinage. Le cercle est celui de WorldEdit
               (d² ≤ r² + r), l'ellipse celle de sa boîte, le polygone
               tourne par pas de 90/n degrés avec la trigonométrie FIGÉE
               d'`axe.rs` et se coupe en rationnels exacts ; plus de 1 001
               blocs de large, la figure est REFUSÉE et nommée
               (`Refus::FigureTropGrande`). L'ARC est la seule figure
               OUVERTE : l'anneau du cercle dans l'angle, en polyligne
               qu'un mur d'une case couvre exactement, tourné vers l'un
               des huit axes et diagonales — les seules directions où il
               est symétrique ; son SECTEUR le ferme par le centre, exact
               sur un axe, ses deux rayons départagés vers l'INTÉRIEUR sur
               une diagonale. La direction la plus proche de la souris se
               choisit sans un sinus (`huitieme_le_plus_proche`)
               SUIVRE ✅ (`suivre.rs`, le *Suivez-moi* de SketchUp) : le
               PROFIL qu'est la sélection, balayé le long d'une DIRECTRICE
               horizontale — polyligne (coins en ONGLET jusqu'à 120° de
               virage, ARRONDIS au-delà, bouts francs), cercle, arc,
               ellipse. Chaque colonne prend la case du profil à SA
               distance signée du tracé — à droite du sens de parcours, au
               dehors d'une courbe —, arrondie au bloc en ENTIERS, et le
               plus proche se choisit à la distance EXACTE (`Distance`) ;
               les états tournent du quart entre les deux normales, les
               coffres se répètent. La BANDE, jamais sa boîte : ses
               colonnes se comptent rangée par rangée et se refusent
               au-delà du plafond AVANT d'être regardées (`Champ::tuiles`),
               puis se posent une RÉGION à la fois (`Champ::bande_dans`),
               chacune en un collage qui ne décode que ses chunks
               (`plan::Visee`) ; un profil que le tracé ne longe pas est
               REFUSÉ (`HORS_DU_TRACE`). Le tracé peut MONTER
               (`Directrice::Montante`) : une RAMPE par la hauteur de ses
               points — un rationnel au pied de la perpendiculaire, arrondi
               au bloc, un coin à celle de son sommet —, ou une HÉLICE
               autour d'un cercle ou le long d'un arc, une marche par
               seuil, des angles rationnels tournés par la table figée
               d'`axe.rs` et départagés par produits vectoriels ; chaque
               tour repose le profil un pas plus haut, l'air d'un tour ne
               mange pas le bloc d'un autre, deux coffres ne partagent pas
               une case
  tf-formats/  .schem (Sponge v1–v3) ✅ · .litematic (v4–v7) ✅ · .nbt de
               structure ✅ — entre un fichier et le presse-papiers ; le
               .schematic d'avant 1.13 est refusé et NOMMÉ
  tf-assets/   packs ✅ · modèles ✅ · textures ✅ · atlas ✅ · .jar + launcher ✅
               couleurs de biome DÉRIVÉES du jeu ✅ · FLUIDES ✅ (lus dans
               l'ÉTAT : `level`, `waterlogged`, le varech — le pack n'en dit rien)
               · SENS des textures ✅ (`uv.rs` : la règle du jeu, `uvlock`
               compris) · COULEUR des blocs ✅ (`couleur.rs` : la moyenne
               LINÉAIRE de ce qu'on en voit — aire, couverture, teinte —,
               comparée en OKLab) · VIGNETTES ✅ (`vignette.rs` : l'icône
               d'un bloc, dessus et deux côtés en isométrie, par la règle
               des uv du jeu, cuboïde par cuboïde du plus loin au plus
               proche, cadrée sur ce qu'elle dessine ; à plat ce qui est
               penché) · OCCUPATION ✅ (`occupation.rs` : les huitièmes
               de case qu'un état remplit — cuboïdes tournés, la moitié d'un
               huitième suffit —, pour chaque état déclaré, dans l'ordre du
               pack ; la table des règles la porte) · éléments penchés à venir
  tf-mesh/     glouton ✅ · modèles ✅ · instances ✅ · teinte par BIOME ✅
               (gloutonne ET modèles) · FLUIDES ✅ (la passe du jeu, croisée à
               une référence indépendante ; le remaillage lit en DIAGONALE)
               · voisinage par BANDES (`Voisinage::remplir_depuis`), carte
               d'opacité sans branche, gloutonne qui ne visite que les bits
               POSÉS, passe de modèles sautée sur une palette qui n'en porte
               pas — chacun croisé à sa version d'avant
               · AO, LOD à venir
  tf-render/   wgpu : arène ✅ · hors écran ✅ · modèles ✅ · teinte ✅
               · fluides ✅ (lave opaque, eau translucide après le reste)
               · indirect, HZB
               pilotage ✅ : le JOUEUR est le point fixe (pur, sans écran)
               ORBITE ✅ (`Orbite`) : un point CHOISI le devient — la vue
               en est la conséquence (`Orbite::vue`), l'œil derrière le
               pivot à sa distance ; tourner tourne le regard comme le vol,
               approcher par un FACTEUR, glisser au pixel près
               viser ✅ : quel bloc, quelle FACE sous le curseur
               quadrillage ✅ : un calque de lignes, chunks et .mca,
               DÉCOUPÉ au champ de la caméra avant de partir au GPU
               projection ORTHOGONALE et COUPE ✅ : ce que la coupe
               tranche se remplit d'un aplat hachuré (les faces vues de
               DOS), sans un octet de plus dans le maillage ; une base
               (`Camera::base`) pour la matrice et le rayon d'un pixel,
               et son inverse (`Camera::projeter`)
  tf-app/      coque winit + egui ✅ (fenêtre, vol, visée, sélection,
               accrochage, quadrillage) · formulaires ENGENDRÉS depuis les
               descripteurs ✅ · FIL MOTEUR ✅ (l'interface ne bloque jamais)
               · SÉLECTION À LA SOURIS ✅ (gauche = coin 1, droit = coin 2),
                 SOUS LE CURSEUR et pas au centre de l'écran ; le bloc visé
                 a son contour, et la visée se fige sur une fenêtre
               · POUSSER-TIRER ✅ en mode Conception, qui S'ACCROCHE
                 à ce qui est bâti et DIT à quoi il tient
               · APPLIQUER / ANNULER / REFAIRE ✅ sur une copie de travail
               · ÉCRIRE DANS LA SAVE ✅ (refus, sauvegarde, écriture)
               · OUTILS de Conception ✅ (tirer / poser / casser)
               · FORMES, comptage et graine réglables ✅
               · REMAILLAGE INCRÉMENTAL ✅ (× 7 sur 64 chunks), et aucune
                 édition ne recharge la zone — un COMPTEUR le tient ; par
                 ZONES (une par chunk écrit), jamais leur union
               · FIL DE CHARGEMENT ✅ (`chargeur.rs`) : une lecture par
                 RÉGION, une réponse par CELLULE, la plus urgente d'abord
               · INTÉGRATION ✅ (`Ouvert::integrer`) : par LOT, tables d'états
                 fusionnées, et la scène streamée est identique à celle qu'un
                 chargement d'un bloc donne
               · MÉMOIRE BORNÉE ✅ (`Ouvert::peser`) : la résidence sert de
                 COMPTABLE, pas de magasin — une cellule pèse ses sections,
                 son `Vec<Quad>` et sa copie packée, et ce que la fenêtre
                 compte est ce que la scène porte, à l'octet près
               · CAMÉRA QUI PILOTE ✅ (`pilote.rs`, `--rayon`) : demande,
                 charge, pose et lâche à chaque image. Dans la bibliothèque
                 et non dans la fenêtre, pour qu'un test fasse VOLER une
                 caméra sans serveur graphique
               · ACCUEIL ✅ (`accueil.rs`) : sans argument, l'installation
                 trouvée sur la machine ; les saves sous le nom du jeu, les
                 récents, un chemin collé ou un dossier glissé ; le travail
                 pas encore écrit SIGNALÉ ; un monde s'ouvre là où l'on joue
                 (`level.dat`) et se change dans la même fenêtre
               · RÈGLES DE ROTATION ✅ (`regles.rs`) : dérivées du pack en
                 fond, données au fil moteur, attendues seulement par ce
                 qui tourne un état
               · SÉLECTEUR DE BLOCS ✅ (`nuancier.rs`) : chaque champ de
                 bloc propose le visé, les récents, ce que le monde porte
                 sous l'état EXACT, puis le pack ; pipette (Alt + clic)
               · BLOCS DU SERVEUR EMBARQUÉS ✅ (`minefield.rs`,
                 `minefield.txt`) : les 1 678 `minefield:*` du codex du site,
                 avec nom français, catégorie et propriétés — dans la liste
                 des blocs même sans le pack du serveur. Le fichier est du
                 TEXTE engendré (`examples/engendrer_minefield.rs`), relu au
                 moindre doute, croisé au codex quand `TF_PACK` le désigne.
                 La recherche lit le nom français (« chaise » trouve les
                 `chair`), le catalogue se range en RAYONS (`Rayon` : tout,
                 Minecraft, Minefield, chaque catégorie), un bloc sans icône
                 montre ses initiales (`gestes::monogramme`)
               · LISSER EN FORMES ✅ : la fiche a cinq INTERRUPTEURS (un
                 `Choix` « non / oui » se dessine ainsi) et la FAMILLE lue
                 dans les règles du pack par la règle du moteur
                 (`Etat::famille_de_lissage`, sans attendre la dérivation) —
                 icône et nom de chaque genre, ce qui manque ; une matière
                 refusée grise « Appliquer » avec la phrase du moteur
               · LES FORMES PARTOUT ✅ : Sculpter, « En formes » allumé, fait
                 de Ctrl + gauche un lissage EN FORMES sous le pinceau ; le
                 pinceau de peinture (et la fiche du mélange, du dégradé, du
                 bruit) « Garde les formes » ; le Relief et la Pente ont
                 « En formes », la famille et sa carte n'apparaissant
                 qu'allumé ; la Forme et le Chemin rond s'habillent au
                 HUITIÈME près (`ReglageForme::huitiemes_dans`,
                 `chemin::huitiemes` : les huitièmes dont le centre est dans
                 la forme continue, pour les seules cases du bord), une route
                 à plat par son dessus ; le Texte passe AU DEMI-BLOC (un
                 raster deux fois plus fin, `PlacementTexte::huitiemes` :
                 chaque demi-case est un quart de la face du bloc, du bon
                 côté de chaque axe) — tous dans la famille du bloc EN MAIN
                 (`Etat::params_de_pose`).
                 Chaque carte de famille est lue par la même règle
                 (`Etat::famille_depuis`)
               · COMPOSANTS ✅ : l'outil « Composant » (poser, tourner,
                 mettre à jour, détacher), leurs contours dans la vue, et le
                 document PUBLIÉ par le fil — l'interface ne décode rien
               · ÉCHANGES ✅ : exporter la sélection là où l'outil qui la
                 lit la cherche, sans jamais écraser ; importer (dossiers
                 habituels, chemin, glisser-déposer) ; l'outil « Coller » et
                 le contour de ce qu'il va poser
               · HABIT ✅ (`habit.rs`) : les thèmes Ardoise (Axiom, par
                 défaut), Graphite (Apple) et Nuit (le site), chacun une
                 PALETTE et une ALLURE — bandeaux et contrôles denses de 21
                 points sur l'ardoise, filets et titres demi-gras chez Apple,
                 cartes et petites capitales sur le site —, un ACCENT PAR
                 MODE (`Theme::palette_du_mode` : bleu au Monde, violet au
                 Dessin), Pretendard + Space Mono + icônes Phosphor
                 embarquées, et un contraste MESURÉ (4,5:1 sur fond composé,
                 dans chaque thème et chaque mode)
               · DEUX MODES SÉPARÉS ✅ : le MONDE (Axiom) et le DESSIN
                 (SketchUp, Revit), chacun SES outils (`Outil::mode`), sa
                 grille, sa disposition de fenêtres ; chaque mode retrouve ce
                 qu'il avait en main, points en attente compris
                 (`choisir_mode`) ; un clic, un aperçu, une fiche se décident
                 sur `outil_en_main` ; le commutateur nomme les deux
                 (`nom_du_mode`) et l'aide des raccourcis les en DÉRIVE
                 (`Raccourci::libelle`)
               · ICÔNES DE BLOCS ✅ (`vignettes.rs`, dessinées par
                 `tf_assets::vignette`) : dans un fil à elles au chargement,
                 l'atlas complet part avec lui ; la barre de blocs, le
                 sélecteur, les champs de bloc et « Sous le curseur » les
                 montrent
               · PALETTE DE MÉLANGE ✅ (`melange.rs`, pur) : une grille
                 d'icônes et leurs poids — la molette, un clic pour retirer,
                 la barre des parts, « Assortir » par la couleur (OKLab) — ;
                 des INTERRUPTEURS à la place des cases à cocher
               · DISPOSITION D'AXIOM ✅ : menus, fenêtres, barre d'état — la
                 cible et l'ordre de la suite sont dans `docs/INTERFACE.md`
               · FENÊTRES ✅ (`disposition.rs`, par `egui_dock`) : tout est
                 une fenêtre à onglet — outils en grille, options de l'outil,
                 sous le curseur, palette, catalogue, bloc actif,
                 presse-papiers, historique… — qu'on déplace, regroupe, fait
                 flotter, ferme et rouvre (menu Fenêtre, « là où on la
                 cherche ») ; UNE disposition par mode, celle d'Axiom par
                 défaut, gardée dans `disposition.json` et relue au moindre
                 doute comme absente. Une demande (Ctrl+P, un élément choisi,
                 le navigateur, un relevé reçu) met SA fenêtre devant
               · PLUSIEURS VUES ✅ (`Regard`, `VueOuverte`) : chacune sa
                 caméra, rendue dans SA zone (`Scene::dessiner_zone`, au
                 pixel près la vue seule), un seul plan de travail ; la
                 souris rend active la vue qu'elle survole — jamais pendant
                 un geste —, et l'état ne connaît que l'active
                 (`activer_vue` échange les regards). Une vue passe dans une
                 fenêtre du SYSTÈME (un autre écran) et en revient
               · FAVORIS ET PALETTES ✅ (`palettes.rs`, pur) : l'étoile d'un
                 bloc d'où qu'on le voie, des palettes nommées vidées dans la
                 barre d'un clic, `palettes.txt` relu au bit près ; le BLOC
                 ACTIF règle les propriétés d'état que le pack déclare
               · GROUPES D'OUTILS ✅ (`GroupeOutils`, le ruban de Revit) :
                 ils rangent la grille des outils, et la bulle d'un outil
                 nomme le sien
               · OUTILS D'AXIOM ✅ (`gestes.rs`, purs) : baguette magique et
                 pinceau de sélection — gauche remplace, CTRL ajoute, droit
                 retire —, pinceau de peinture (un trait = une opération),
                 section Historique qui remonte d'un clic, barre de blocs
                 1 … 9, et UNE table de raccourcis que menus et aide lisent
               · OUTILS DE REVIT ✅ : niveaux nommés qui portent le plan,
                 mur et dalle tracés en polyligne ou en RECTANGLE (R : deux
                 coins, ou « 5,3 » puis Entrée) sur le plan, saisie
                 chiffrée pendant un tracé ET pendant un tirage, une
                 LETTRE par outil qui passe dans son mode
               · FIGURES ✅ (R, `ModeDeTrace`) : mur, dalle, toit et volume
                 se tracent aussi en ELLIPSE (deux coins de sa boîte, ou
                 « 21,15 »), en CERCLE (le centre puis un point de
                 l'anneau, ou un rayon tapé), en POLYGONE régulier (le
                 centre puis un sommet, 3 à 64 côtés, tourné vers la souris
                 parmi ses orientations symétriques — sans elle, un côté
                 face au nord) et en ARC (le centre puis le milieu de
                 l'arc, 1 à 359°, tourné vers l'axe ou la diagonale la
                 plus proche — au nord sans souris) : un mur le suit
                 OUVERT (`ModeDeTrace::fermee`), une surface en prend la
                 part de tarte. Ce qui part est le polygone du générateur
                 (`gestes::figure`) : un mur en cercle est une tour ronde,
                 une dalle en ellipse le sol d'une arène. La fiche mesure
                 (`gestes::mesure_de_figure`) et dit le refus AVANT le clic
                 (`Etat::figure_en_cours`) ; Entrée vaut le clic ; une face
                 de volume rouverte revient à son PREMIER point, pas à des
                 sommets qu'on n'a pas cliqués
               · COURBE ✅ (R, `ModeDeTrace::Courbe`) : un point par clic,
                 comme la polyligne — le premier la ferme, le dernier ou
                 Entrée la finit, et passer de l'une à l'autre garde les
                 points —, et ce qui part est la courbe qui passe par
                 CHACUN (`gestes::courbe`) : la Catmull-Rom centripète de
                 l'outil Chemin, simplifiée tronçon par tronçon à 0,3 bloc
                 (`TOLERANCE_COURBE`), chaque point cliqué restant un
                 sommet exact. Les générateurs la reçoivent comme une
                 polyligne : le mur la trace relié par les faces, donc
                 étanche ; une dalle, un toit, une face de volume la
                 prennent toujours FERMÉE ; Suivre la longe, et elle MONTE
                 avec ses points, chaque sommet au prorata de la longueur
                 de courbe. Une seule méthode de l'état la calcule pour
                 partir (`Etat::lisser`), et les points en main restent
                 ceux qu'on a CLIQUÉS — une face rouverte les rend. L'aperçu
                 est la courbe qui partira, souris comprise, gardée tant
                 que la souris ne change pas de case
                 (`Etat::courbe_en_cours`, comptée)
               · TYPE DE MUR ✅ : la fiche « Type de mur » / « Type de dalle »
                 — un type EN MAIN (`TypeEnMain` : du monde, ou un modèle que
                 le premier tracé crée), des champs qui ne partent qu'à
                 « Mettre à jour », « Dupliquer » pour un type neuf, et
                 l'élément sous le curseur qui se retire ou donne son type
               · OUVERTURES ✅ : l'outil « Porte ou fenêtre » (H) vise un mur
                 typé et CENTRE la baie entre les jambages, le clic droit la
                 tourne ; le PACK dit ce qui est une porte et ce qui se relie
                 (`Familles`, depuis `Blockstate::valeurs`)
               · TOITS ✅ : l'outil « Toit » (T) trace une emprise ; la fiche
                 choisit forme, escaliers, faîtage, pignons, débord et sens ;
                 le FILAIRE montre le toit debout pendant le tracé, et le
                 pack dit ce qui est un escalier à cinq formes. « En formes »
                 : la matière (proposée d'après les escaliers de la
                 couverture), ses genres, la PENTE en demi-blocs et la carte
                 de la famille, figée dans le type à chaque image
                 (`Etat::figer_famille_du_toit`) et avant chaque tracé ; le
                 filaire suit la pente
               · VUE EN PLAN ✅ (F5) : orthogonale, nord en haut, COUPÉE un
                 bloc et demi au-dessus du niveau ; on y entre sur ce qu'on
                 regardait, on en sort où l'on était ; les gestes gardent
                 leur sens (rouler = zoomer vers le curseur, molette
                 enfoncée = pivoter, + Maj = glisser), et viser vise SOUS
                 la coupe. La même coupe s'applique au vol sur demande
               · ÉLÉVATION ✅ (F6) : orthogonale, de face, vers le point
                 cardinal le plus proche du regard, nommée par la façade
                 qu'elle MONTRE, cadrée sur ce que la SOURIS désigne ;
                 COUPÉE verticalement au milieu d'une
                 couche (`Coupe::verticale`), d'abord à l'œil — Z/W, S et
                 Ctrl + molette la poussent, la molette enfoncée tourne
                 d'un QUART ; F5 ↔ F6 passe du plan à la coupe qui le
                 traverse, et l'on en sort où l'on volait. Chaque niveau
                 nommé y tire sa LIGNE (`Etat::lignes_de_niveau`), sa tête
                 au bout droit : un clic y bâtit, la glisser le déplace. Visée, lasso
                 et gestes de placement (la DROITE de l'image) y lisent la
                 même caméra, rien d'autre
               · LASSO ✅ (`lasso.rs`, L) : ce qui est PLEIN et VU dans le
                 contour, sur une profondeur réglable ; des rayons SEMÉS sur
                 une grille puis une diffusion qui vérifie qu'une face voit
                 l'œil ; en orthogonale alignée (plan, élévation), les
                 colonnes depuis la coupe. Borné par
                 l'EMPRISE de ce qui est plein (`Monde::emprise_pleine`) —
                 mêmes cases, vingt fois moins de lectures
               · DÉPLACER ✅ (V) : une face attrapée fait glisser la
                 sélection et sa FORME, le départ en filigrane ; COUPER ✅
                 (Ctrl+X) : copier puis vider, un seul Ctrl+Z
               · SCULPTER ✅ (K) : les pinceaux de sculpture d'Axiom sous un
                 seul outil — gauche AJOUTE le bloc en main devant la
                 surface (seul geste qui naît sur le plan), droit CREUSE,
                 Ctrl + gauche LISSE ; un trait = UNE opération, journalisée
                 sous le nom de son geste
               · EXTRUDER ✅ (X) : la face sous le curseur s'éclaire, lue
                 sur la SCÈNE et relue seulement quand elle peut avoir
                 changé (`Monde::version`) ; gauche l'attrape, la souris ou
                 un nombre tapé la pousse ou la tire, droit ± une couche ;
                 son contour d'arrivée en ambre (avancer) ou rouge (reculer)
               · TOURNER / RETOURNER / DUPLIQUER ✅ (Ctrl+R, Ctrl+M, Ctrl+J) :
                 la sélection SUIT tout de suite, forme libre comprise ;
                 retourner et dupliquer lisent le REGARD (le haut de l'image
                 en plan) ; Ctrl+J répété aligne une rangée ; avec Coller ou
                 Composant en main, Ctrl+R et Ctrl+M tournent la POSE
               · MÈTRE ✅ (J) : deux cases et ce qui les sépare, en blocs
                 BORNES COMPRISES et de centre à centre ; écrit DANS la vue,
                 au milieu du trait (`Etat::repere_metre`, relevé avec la
                 caméra) ; le trait prend la couleur de son axe ; figée, la
                 mesure reste d'un outil à l'autre
               · FORME ✅ (F) : le *Shape* d'Axiom — sphère, dôme, cube,
                 cylindre, cône, pyramide, tore ; taille liée ou par axe,
                 creux (ouvert sur sa base ou non), garder ce qui est bâti,
                 pivot. Gauche POSE assise sur la face visée, droit CREUSE
                 dans la matière ; la HAUTEUR suit la face (`axes_de_forme`).
                 Les cases se jugent dans le FIL (`moteur::Trace`) : 80 ms
                 pour une sphère creuse de 256, cinq images si l'interface
                 s'en chargeait ; l'aperçu est un filaire analytique, couché
                 par la même règle
               · BIBLIOTHÈQUE DE PLANS ✅ (`bibliotheque.rs`, Ctrl+P) : le
                 *Blueprint Browser* d'Axiom — un DOSSIER et rien d'autre
                 (`plans/` à côté des séances, `TITIFORGE_PLANS`), sous-
                 dossiers compris ; Ctrl+P range le presse-papiers en
                 `.schem` (Sponge v3), jamais écrasé ; la recherche lit
                 chaque mot dans le chemin, sans casse ni accent ; un clic
                 remet le plan en main, outil Coller compris
               · TEXTE ✅ (`texte.rs`, Y) : le *Text* d'Axiom — la police
                 rastérisée par ses CONTOURS (`ab_glyph`, celui d'egui), une
                 hauteur de CAPITALE exacte en blocs, plusieurs lignes,
                 l'alignement, des lettres creuses, l'épaisseur. Gauche
                 ÉCRIT sur la face visée, droit GRAVE dans la matière ; il
                 se lit à l'endroit depuis où l'on regarde, sur les six
                 faces — croisé à `Camera::projeter`, pas à une table. Un
                 caractère absent de la police est NOMMÉ. Le raster se
                 garde tant que le DESSIN ne change pas (`Memo`, compté) ;
                 les cases se rangent dans le fil (`Trace::Texte`)
               · CHEMIN ✅ (`chemin.rs`, Ctrl+L) : le *Path* d'Axiom — des
                 NŒUDS au clic (devant la face visée, ou DANS la matière
                 pour creuser), une courbe qui les relie : droite (case pour
                 case, Bresenham), Catmull-Rom centripète (passe EXACTEMENT
                 par chaque nœud), Bézier (ses bouts seuls), chaînette (pend
                 de sa longueur, croisée à sa flèche analytique, ou se
                 dresse en arche) ; un rayon, une coupe RONDE (la capsule
                 exacte) ou À PLAT (un plan discret : un bloc par colonne
                 sur une pente douce, d'un tenant sur une raide). Entrée
                 pose le chemin en UNE opération, cases rangées dans le fil
                 (`Trace::Chemin`) ; la courbe de l'aperçu suit la souris et
                 ne se refait que si un nœud ou la fiche change
                 (`Etat::courbe_du_chemin`, compté)
               · DÉGRADÉ ✅ (Ctrl+I) : le *Gradient Painter* d'Axiom — gauche
                 pose le DÉPART, puis peint depuis l'ARRIVÉE, posée là où le
                 trait commence ; Ctrl + droit la TIENT ; droit ou Échap
                 oublient ; « Appliquer à la sélection » sans pinceau. Les
                 blocs se RÉORDONNENT dans la fiche (`Saisie::Bandes`). Une
                 seule lecture des paramètres (`catalogue::degrade_de`) pour
                 l'opération, l'aperçu et la fiche : les graduations de la
                 vue sont croisées au choix du moteur
               · BRUIT ✅ (Ctrl+B) : le *Noise Painter* d'Axiom — gauche
                 peint sur ce qui est bâti, droit tire le motif SUIVANT
                 (même champ, mêmes parts, la graine du projet intacte) ;
                 les paramètres sont FIGÉS à la pression. La fiche cache ce
                 qui ne changerait rien (finesse et force à une octave, le
                 désordre sans germes) et montre la TRANCHE que le moteur
                 peindrait, croisée point pour point à son tirage ; gardée
                 sur deux étages — la répartition se remesure si les
                 paramètres changent, la tranche si la sélection ou la
                 graine bouge (`Etat::calculs_du_bruit`, compté)
               · SYMÉTRIE ✅ (Ctrl+E) : le *Setup Symmetry* d'Axiom — gauche
                 pose le nœud là où la souris le désigne sur la face visée
                 (son milieu, celui d'une arête, un coin), droit le retire ;
                 l'outil en main, Ctrl+M change les miroirs et Ctrl+R la
                 rotation. Le réglage survit aux changements d'outil, et un
                 réglage qui ne tiendrait pas n'est jamais pris. Les gestes
                 d'outil (poser, casser, extruder, peindre, dégradé, bruit,
                 pot de peinture, sculpter, relief, pente, forme, texte,
                 chemin, volume) partent enveloppés
                 (`Commande::Symetrique`) : le fil les répète, UNE entrée de
                 journal. Jamais « Appliquer à la sélection » ni les éléments
                 typés. La vue dessine le nœud (jaune, gris éteint), les
                 plans et l'axe, et les IMAGES des aperçus, dérivées des
                 coins du moteur (`scene::image_affine`)
               · VUES ENREGISTRÉES ✅ (`vues.rs`, Ctrl+T, Ctrl+1 … 9) : les
                 *Saved Views* d'Axiom, en onglets au coin de la vue — une
                 vue RETIENT où on la quitte et y ramène ; épinglée, elle
                 ramène toujours au même endroit. Elle garde ce dont l'IMAGE
                 dépend : vol, plan, plan de référence (le niveau suit) et
                 coupe. Clic droit : épingler, renommer (ou double-clic),
                 déplacer, retirer. Un fichier par monde À CÔTÉ des séances
                 — une séance sans travail s'efface en se fermant —, relu au
                 bit près ; au moindre doute il part de côté, et un fichier
                 qu'on n'a pas pu LIRE ne s'écrase jamais
               · ASSISTANT DE DÉGRADÉ ✅ (`gamme.rs`) : le *Gradient Helper*
                 d'Axiom — une rangée de cases sous la fiche du Dégradé et du
                 Bruit ; on ÉPINGLE des blocs, chaque case libre prend le
                 bloc dont la couleur est la plus proche de celle qui
                 l'attend, mêlée en OKLab entre ses voisines épinglées, et
                 le clic droit donne le suivant. Filtres cube, opaque, une
                 texture ; la rangée part au dégradé, au bruit ou dans la
                 barre. Pur, testé sans écran ; résolue une fois tant que ni
                 la rangée ni la table ne changent (`calculs_de_gamme`)
               · NOTES ✅ (`notes.rs`, Ctrl+N) : les notes de texte de Revit
                 — un texte d'une ligne posé sur la FACE visée, sa flèche au
                 milieu de la face, son étiquette à un décalage en points
                 qu'on glisse ; un clic la choisit (son texte se change dans
                 la fiche), le clic droit la retire. Relevées avec la caméra
                 (`Etat::reperes_de_notes`) : la coupe ôte ce qu'elle ôte, et
                 une note que quelque chose CACHE pâlit, sa flèche en tirets
                 — le rayon de son pixel, lu par la règle de la visée
                 (`pointe_cachee`, `rencontre`), ne lit que les cases d'avant
                 la pointe, compté. Un fichier par monde à côté des séances
                 (`fichier_de_monde`, partagé avec les vues), jamais la save
               · NAVIGATEUR DE PROJET ✅ (`navigateur.rs`) : le *Project
                 Browser* de Revit — la fenêtre « Projet » du Dessin
                 (*Affichage › Navigateur de projet*) range niveaux, vues,
                 types et leurs éléments, composants et leurs instances,
                 notes ; la ligne EN SERVICE marquée, une recherche qui lit
                 chaque mot dans la ligne ET ce qui l'englobe. Un clic y
                 mène par les chemins qui existaient (F5, l'onglet, l'outil
                 et son type) ; un élément se MONTRE entier, rien devant :
                 cadré en vol, au plan du niveau qui le PORTE (sinon un plan
                 posé à sa base), devant la coupe en élévation. Pur, l'arbre
                 et le clic se décident dans l'état
               · PROPRIÉTÉS D'INSTANCE ✅ (`ElementChoisi`) : Ctrl + gauche
                 avec un outil d'élément, le navigateur ou « Choisir » sous
                 le curseur CHOISIT un élément typé ; sa fiche « Élément »
                 règle son type — dans sa catégorie —, sa base ou son
                 dessus (« Sur le niveau » : la règle du tracé,
                 `hauteur_sur_le_plan`), un déplacement, la case d'une
                 ouverture le long de son pan (bornée par
                 `debuts_possibles`) et les sens d'une porte, le sens d'un
                 toit. Les champs attendent « Appliquer » et suivent le
                 document sauf modification en attente ; la vue montre
                 l'élément en bleu et, en ambre, où il irait. Le refus se
                 dit AVANT d'envoyer, par la règle du moteur — croisé au
                 fil, phrase comprise ; Échap le lâche après le geste en
                 cours
               · RELIEF ✅ (Ctrl+K) : l'*Elevation* d'Axiom — gauche ÉLÈVE le
                 terrain sous le pinceau de la hauteur de la fiche, droit
                 l'ABAISSE d'autant, Ctrl + gauche l'APLANIT à la hauteur de
                 la case PRESSÉE ; un trait = UNE opération, qui lit la boîte
                 que ses hauteurs demandent (`GesteRelief::boite` : ses
                 colonnes, la peau comprise — jamais le toit d'au-dessus).
                 Hauteur et niveau se lisent par le NORMALISEUR, comme le
                 moteur les lira. « Élever, Abaisser, Aplanir la sélection » : la
                 sélection pour boîte, sa forme libre comprise. Le trait
                 prend la couleur du pinceau de sculpture qui fait la même
                 chose (ajouter, creuser, lisser)
               · PENTE ✅ (Ctrl+H) : le *Slope* d'Axiom, aux gestes du
                 dégradé — gauche pose le DÉPART, puis met en pente depuis
                 l'ARRIVÉE, posée là où le trait commence, sur le TERRAIN ;
                 Ctrl + gauche déplace le départ, Ctrl + droit TIENT
                 l'arrivée ; droit ou Échap oublient. Rampe ou
                 cône ; ce que le moteur refuserait (les deux points sur une
                 colonne) se refuse AVANT le trait, avec SES mots
                 (`ReglagePente::verifier` passe par `construire`). L'aperçu
                 joint le DESSUS des deux cases — la hauteur que la pente y
                 donne —, pâle tant qu'il suit le curseur ; un trait en
                 travers à chaque bout d'une rampe, le cercle d'un cône
               · AUTOUR D'UN AXE ✅ : un champ de POSITION se remplit d'un
                 clic — la case visée, figée quand la souris vient sur
                 une fenêtre, ou le centre de la sélection au bloc près
                 (`Etat::points_proposes`) — et la vue montre ce que réseau,
                 révolution ou torsion feraient (`scene::apercu_autour_d_un_axe`) :
                 l'axe, la boîte de chaque copie, les arcs que balaie le
                 profil, la couche du haut tordue et l'hélice de ses coins.
                 Lu par le CATALOGUE (`Etat::apercu_axe`), dessiné avec les
                 coins du MOTEUR (`Axe::coins`) : un quart de tour y tombe
                 juste sur les cases, et une torsion que le moteur refuserait
                 ne se montre pas
               · POT DE PEINTURE ✅ (Ctrl+G) : le *Floodfill* d'Axiom d'un
                 clic — gauche remplit le VIDE devant la face visée, droit
                 remplace le bloc visé et ce qui lui est relié ; la face
                 donne le plan d'« à plat ». Une PORTÉE autour du départ (32
                 blocs, jusqu'à 128 : 226 Mo lus), montrée pâle avant le
                 clic. Elle REFUSE par défaut une région qui en sort, à
                 l'inverse de la fiche : cette boîte, personne ne l'a
                 dessinée, et un seau qui fuit par une porte poserait un
                 cube de verre dans la plaine. La case par où elle sort se
                 MARQUE en rouge avec le sens de la sortie
                 (`scene::portee_et_fuite`), jusqu'à Échap, un autre
                 remplissage ou la prochaine écriture (`Etat::suivre_fuite`)
               · TAMPON ✅ (`tampon.rs`, Ctrl+U) : le *Stamp* d'Axiom —
                 gauche pose ce que l'aperçu montre CONTRE la face visée,
                 centré sur elle (`tampon::boite`) ; droit tire autre
                 chose, Ctrl + droit revient. La source : le presse-papiers,
                 ou des plans de la bibliothèque, chacun son POIDS ;
                 « tourner » et « retourner au hasard » tirent
                 l'orientation, sans eux Ctrl+R et Ctrl+M la choisissent.
                 Le tirage est un NUMÉRO, pas un état (`tampon::tirer`,
                 haché sur la graine et ce numéro, sels FIGÉS) : la souris
                 qui bouge n'y change rien, donc l'aperçu EST le clic, et
                 chaque pose passe au suivant. Les plans se lisent dans le
                 FIL (`Commande::ChargerPlans`, `Chantier::garder_plan`),
                 gardés tant que leur taille et leur date ne changent pas ;
                 une pose est UNE entrée de journal, qui porte le plan et
                 l'orientation tirés — le journal ne retire rien au sort.
                 Le repère en L de la vue (`scene::repere_du_tampon`) dit
                 où tombe la case (0, 0) du plan et dans quel sens courent
                 ses deux axes — rouge son x, bleu son z, comme les axes
                 d'un composant SketchUp. Pas encore en symétrie
               · NOMENCLATURE ✅ : les *nomenclatures* de Revit — la fenêtre
                 « Nomenclature » (*Affichage › Nomenclature
                 de la sélection*) dit ce que la sélection, sous sa forme, ou
                 le presse-papiers demande de RÉUNIR, objet par objet, en
                 boîtes et en piles ; « Copier » la donne à un tableur. Relevée
                 dans le fil (`Commande::Recenser`) et NUMÉROTÉE — seule la
                 dernière demandée se montre ; ratée, elle revient SOUS SON
                 NUMÉRO et le dit, la liste d'avant reste —, « relevé en
                 cours… » tant qu'elle court, marquée PÉRIMÉE quand ce
                 qu'elle recense change, oubliée avec le monde. Reçue, elle
                 revient à l'écran, et la demande tient jusqu'à ce que sa
                 place n'ait plus bougé de deux images (`amener_jusqu_ici`)
               · VOLUME ✅ (`volume.rs`, Ctrl+O) : le pousser-tirer de
                 SketchUp sur une face TRACÉE — sur n'importe quelle face
                 visée, ou le plan de référence. Le premier point FIXE le
                 plan (`PlanDeVolume`) et les suivants s'y visent, même
                 derrière ce qui le cache (`viser_frontiere`) ; polyligne ou
                 figure (R), longueurs tapées. Reprendre le premier ou le
                 dernier point FERME la face, que la fiche compte aussitôt
                 par la règle du générateur. La souris la TIRE (un volume du
                 bloc en main, « garder ce qui est bâti » ne remplit que
                 l'air) ou la POUSSE (creuser) ; des couches tapées gardent
                 le SENS du geste. Relâchée bouton enfoncé elle part, sinon
                 au clic suivant ou à Entrée ; le droit la rouvre, puis
                 retire ses points. Une face qui n'a pas BOUGÉ refait la
                 DERNIÈRE distance d'un clic ou d'Entrée — le double-clic
                 de SketchUp (`Volume::derniere`, retenue quand une
                 commande PART : un refus ne la change pas) —, jamais au
                 relâchement du clic qui la ferme ; le bouton de la fiche
                 le dit (`Etat::bouton_de_pose`). L'aperçu borde l'UNION
                 des cases (`volume::contour`, croisé à un bord recalculé
                 case par case), pas le polygone cliqué ; ce qui sortirait
                 du monde ou passerait le plafond se refuse AVANT
                 d'envoyer, avec les mots du générateur. Une seule
                 opération, rangée dans le fil (`Trace::Prisme`), et
                 répétée en symétrie
               · SUIVRE ✅ (Ctrl+S) : le *Suivez-moi* de SketchUp — la
                 sélection est le PROFIL, le tracé se clique sur le plan,
                 par points ou en figure (R) ; reprendre le dernier point
                 ou Entrée le finit OUVERT, le premier le FERME. Pendant le
                 tracé, la vue borde la BANDE que le profil balaiera, par
                 la règle du moteur (`scene::bords_de_bande`, croisé au
                 champ), et la fiche dit son écart de chaque côté et le
                 tracé tel qu'il partira (`Etat::bande_de`, gardée tant que
                 ni le tracé ni la sélection ne changent, plafonnée à
                 `ECARTS_APERCU` distances). Un profil que le tracé ne longe
                 pas se refuse AVANT d'envoyer, et le tracé reste. Un
                 polygone part par ses SOMMETS
                 (`figure::sommets_du_polygone`) — une tour octogonale a huit
                 pans, pas des marches —, cercle, arc et ellipse par leur
                 courbe exacte (`gestes::directrice`). Une seule opération,
                 répétée en symétrie. Le tracé MONTE : changer de couche
                 entre deux clics (Page ↑ / Page ↓) donne une rampe — chaque
                 point garde la hauteur du plan à son clic
                 (`Polyligne::hauteurs`) —, et la fiche fait s'enrouler un
                 cercle ou un arc (`MonteeDeSuivre`, `gestes::enrouler`),
                 depuis le point de l'anneau cliqué ; la vue RELÈVE les bords
                 de la bande par le champ du moteur (`scene::bords_releves`),
                 l'hélice d'un seul tenant
               · ORBITE ✅ (F7, double-clic de molette) : la caméra de la CAO,
                 CHOISIE — le point sous la souris devient le pivot
                 (`Etat::orbiter_autour_du_vise`), sans que le regard tourne ;
                 la molette enfoncée tourne autour, +Maj glisse au pixel près,
                 rouler approche, et le clavier ne vole plus. Revenir au vol
                 laisse l'œil où l'orbite l'a mené ; le plan et l'élévation la
                 laissent intacte ; une vue enregistrée la retient (format 3) ;
                 un cadrage — l'ouverture, le navigateur — tourne autour de ce
                 qu'il cadre (`Etat::regarder`). Une croix blanche marque le
                 pivot (`scene::pivot_de_l_orbite`)
               · LA COUCHE ✅ (Page ↑ / Page ↓, F8) : la couche de Litematica —
                 le plan de référence monte ou descend d'un bloc, touche tenue
                 comprise, et la vue 3D se coupe au-dessus (`changer_couche`) ;
                 F8 coupe ou découvre la vue 3D (`basculer_coupe_3d`). Un
                 niveau qui porte la nouvelle hauteur redevient l'actif
               · ÉCHAP N'EST JAMAIS « QUITTER » ✅ : il abandonne le geste en
                 cours ; sur rien, il DIT où l'on ferme (Fichier › Quitter,
                 Alt+F4). Aucune touche ne ferme la fenêtre
               · UNE PANIQUE NE TUE PLUS LE MOTEUR ✅ (`plantage.rs`) : chaque
                 commande sous `catch_unwind` ; la commande rend un échec qui
                 nomme l'opération et cite le rapport écrit à côté des
                 séances, et le fil continue
               · WINDOWS ✅ : pas de console derrière la fenêtre ; une erreur
                 qui empêche de démarrer s'affiche en boîte de dialogue, ou
                 dans le terminal d'où l'on a lancé (`fatal`, `main.rs`) ;
                 « Parcourir… » ouvre les dialogues du système dans leur
                 fil, et le chemin rendu suit celui d'un chemin TAPÉ
               Elle sait se dessiner dans une TEXTURE (`--capture`) : ce
               n'est pas un mode dégradé, c'est ce qui la rend vérifiable
  tf-bench/    criterion + générateurs de fixtures  ✅ phase 0
```

`proto/` est le prototype de performance. Il ne fait pas partie du produit :
il ne prouve que des chiffres, et disparaîtra quand `tf-anvil` et `tf-ops`
couvriront le même terrain.

## Où ajouter quoi

| Ajouter… | …dans |
|---|---|
| **Une opération** | son entrée dans `OPS` (`tf-ops/src/catalogue.rs`) — nom, noms WorldEdit, paramètres, bornes, coût — son bras dans `construire`, son bras dans `executer` (`executer.rs`), puis le calcul. **Aucune ligne d'interface** : le formulaire se génère depuis le descripteur, et trois tests l'exigent (chaque descripteur se construit ; chaque paramètre se dessine ; chaque opération s'EXÉCUTE vraiment sur un monde) |
| Un PARAMÈTRE à une opération | le `Param` dans son descripteur, et sa lecture dans le bras de `construire`. Le normaliseur n'a rien à savoir : il recopie ce que le descripteur déclare. C'est le piège `seed` d'`ExeWorldEdit`, fermé par construction |
| Un GENRE de paramètre | une variante de `Saisie`, son rang dans `Saisie::rang` (exhaustif, donc le compilateur l'exige), son entrée dans `TOUTES`, et son bras dans `interface::champ`. Un test exige un champ pour chaque variante — sans quoi le paramètre retombe muet, comme `blocklist` dans `ExeWorldEdit` |
| Un état de bloc à transformer | rien : les règles sont DÉRIVÉES du pack (`tf-blocks`). Ce qu'elles ne savent pas faire est NOMMÉ, jamais deviné |
| Un plafond réglable | les bornes du `Param`, jamais une constante dans l'interface. Le champ se génère depuis elles et le serrage s'y réfère |
| Le nom d'une direction | `Direction::nom` (`tf-world/src/selection.rs`) — une seule table, et c'est sur Z que la seconde se tromperait |
| Une capacité de la coque | `etat.rs` si ça DÉCIDE (pur, testable sans écran), `interface.rs` si ça dessine. L'interface ne décide rien |
| Une COULEUR, une police, un thème de l'interface | `habit.rs` : un champ de `Palette`, nommé par ce qu'il VEUT DIRE (`attention`, pas `orange`), sa valeur dans CHAQUE thème — et `tests/habit.rs` le mesure à 4,5:1 sur le fond composé, dans chaque MODE. L'accent d'un mode est dans `Theme::palette_du_mode`, et l'interface lit `e.palette()` ou `pal(ui)`, jamais `habit.palette()`, qui donnerait au Dessin l'accent du Monde. Jamais un `Color32` écrit dans `interface.rs`, sauf la légende du quadrillage, qui doit rester celle des lignes 3D. Une police : son fichier et sa licence dans `polices/`, sa ligne dans `LISEZMOI.md` |
| Une FORME de l'interface (coins, densité, sections, manière d'écrire un titre) | un champ d'`Allure` (`habit.rs`), sa valeur dans CHAQUE thème ; `tests/habit.rs` en tient les règles — un contrôle jamais plus rond que ce qui le contient, un texte qui TIENT dans son contrôle, mesuré avec nos polices. L'interface lit `allure(ui)`, jamais `if theme == …`. Un titre de section ou une étiquette s'écrit en casse de PHRASE à l'appel : les capitales du site sont une manière de l'afficher (`Titres::Capitales`) |
| Une FENÊTRE de l'interface | sa variante de `Fenetre` (`disposition.rs`) avec son nom de fichier écrit À LA MAIN (`rename`), sa place dans `PANNEAUX`, son `nom`, ses modes dans `permise`, sa place dans `defaut` (la disposition d'Axiom) si elle s'ouvre d'entrée, son icône dans `interface::icone_de_fenetre` et son contenu dans `Visionneuse::ui` — les `match` exhaustifs l'exigent, et `tests/disposition.rs` exige qu'elle soit dans la liste. Ce qui la DEMANDE pose un drapeau que `interface::demandes_de_fenetres` sert par `Disposition::montrer` (rouverte à sa place si fermée, mise devant) ; une demande de l'autre mode passe par une méthode de l'état qui change de mode d'abord (`montrer_le_projet`). Jamais `e.disposition` du mode courant modifiée PENDANT le dessin des fenêtres : l'arbre est ôté le temps du dessin, et ce qu'on y changerait serait écrasé |
| Une section DANS une fenêtre (un sous-ensemble repliable) | `interface::section` — sa clé (stable : elle ne suit pas le titre), son icône, son titre, ouverte ou non d'abord. Elle se replie d'un clic sur toute la rangée du titre, et prend la forme du thème : bandeau sur l'ardoise, carte sur le site, filet chez Apple |
| Un réglage OUI / NON dans l'interface | `Interrupteur::new(&mut b, "libellé")` (`interface.rs`), jamais `ui.checkbox` : même réponse (`changed`), l'habit de l'application |
| Une chose qui MONTRE un bloc (une liste, une case, un champ) | `icone_de_bloc` ou `dessiner_vignette` (`interface.rs`), qui lisent `e.vignettes` par le NOM du bloc (`vignettes::nom_du_bloc`, état et espace de noms compris) — rien tant qu'elles se dessinent. La règle de dessin est dans `tf_assets::vignette`, croisée à un pack écrit à la main (`tests/vignette.rs`) |
| Un geste sur un MÉLANGE pondéré (une palette) | une fonction pure de `melange.rs`, qui réécrit la valeur du catalogue (`Valeur::Melange`) — puis son bouton dans `interface::editeur_de_melange`, qui ne décide rien. Ce qui ressemble à un tirage (« Assortir ») se calcule : le même mélange propose le même bloc |
| Un outil dans la GRILLE des outils | `Outil` (`etat.rs`) comme avant, son MODE dans `Outil::mode` (exhaustif), sa place dans `Outil::TOUS` parmi ceux de son mode, son icône dans `interface::icone_outil` — le `match` exhaustif l'exige —, et sa place dans un `GroupeOutils` de SON mode : `GroupeOutils::outils` et `de` (exhaustif, lui aussi), et `les_groupes_d_outils_redonnent_la_grille` exige que les groupes rendent chaque outil UNE fois, dans l'ordre, et qu'un groupe n'ait qu'un mode. Rien à mesurer : la grille prend autant de colonnes que sa fenêtre en tient (`colonnes_d_outils`), et `la_grille_des_outils_montre_chaque_outil_une_fois` la vérifie du portable au grand écran, tout visible dès 1 366 × 768 |
| Un bouton de VUE (une coupe, un calque) | `BoutonDeVue` (`interface.rs`) : sa variante, sa place dans `TOUS`, son `icone`, son `nom`, et ses bras dans `allume`, `aide` et `basculer` — qui passe par `Etat::agir` dès qu'une ACTION existe. Il se montre dans la colonne posée sur la vue active (`colonne_de_vue`) |
| Une VUE de plus, ou ce qu'une vue retient | ce qu'elle MONTRE est un champ de `Regard` (`etat.rs`) — jamais le plan de référence, PARTAGÉ —, lu par `regard`, posé par `prendre_regard`, et lu par `camera_du_regard` : la même fonction pour l'active et les autres. Ce qui s'ouvre, se ferme, se détache, passe par `ouvrir_une_vue`, `fermer_vue`, `detacher_vue` ; la disposition s'accorde seule (`accorder_vues`). Un geste qui suit la souris par la caméra de SA vue s'ajoute à `peut_changer_de_vue`, avec son test |
| Un RACCOURCI clavier | `RACCOURCIS` (`tf-app/src/gestes.rs`) — sa `Touche`, Ctrl ou non, son `Action` — et le bras de l'action dans `Etat::agir`, que les menus appellent AUSSI : un menu qui referait l'action à sa façon finirait par ne pas faire la même chose. `tests/gestes.rs` refuse deux actions sur une touche et une action sans touche (son `match` exhaustif l'exige). Une action qui doit se rejouer touche tenue : `Action::se_repete`. Une LETTRE sans Ctrl ne peut pas être une lettre de vol (`LETTRES_DE_VOL`) : le vol lit la position physique, les raccourcis la lettre, et une touche prise par un raccourci ne vole plus — un test l'exige. Tab est inutilisable : egui-winit le consomme toujours |
| Un GESTE pur (combiner des sélections, coucher un segment, compter une saisie) | `tf-app/src/gestes.rs`, testé seul dans `tests/gestes.rs` ; ce que l'état en FAIT se teste dans `tests/outils.rs` |
| Un outil de SÉLECTION (Monde) | `OutilSelection` (`gestes.rs`) : sa variante, son `nom`, sa `legende` (les DEUX boutons), son icône dans `interface::icone_selection`, et son cas dans le clic que `coque.rs` donne quand `outil_en_main` est `None` |
| Un calque de LIGNES dans la vue (un contour, l'aperçu d'un geste) | une couche nommée de `scene::calque` : la fenêtre ET la capture le lisent, donc la capture montre ce que la fenêtre montre, et `Calque::premier_sommet` lui fait dire où il tombe |
| Une FORME (sphère, cylindre…) | `Volume` (`tf-ops/src/forme.rs`) — sa variante, son rang dans `rang` (exhaustif), son entrée dans `TOUS`, son cas dans `forme()`, puis son bras dans `interface::volume`. Les deux hôtes la voient aussitôt |
| Un OUTIL (du Monde ou du Dessin) | `Outil` (`tf-app/src/etat.rs`) : sa variante, son `nom`, sa `legende`, son `mode`, son cas dans le `match` du clic (`coque.rs`, sur `outil_en_main`), et son `GroupeOutils` (voir « Un outil dans la GRILLE des outils »). Ce qu'il montre, ce que ses touches font, se garde par `e.tient(Outil::X)` — jamais `mode == … && outil == …` : l'outil d'un mode reste dans le champ quand on passe dans l'autre. Ce qu'il a EN ATTENTE (des points, des nœuds) se lâche dans `lacher_l_outil`, par outil : un changement de mode ne le lâche pas. Un test exige que chaque outil dise ce que font les DEUX boutons |
| Un tampon que la scène GPU TIENT | un `Tampon` dans `Scene` (`tf-render/src/scene.rs`), rempli par `Scene::envoyer` depuis les plages sales de l'arène — jamais une reconstruction. Un tampon lu par `arrayLength` se lie à sa taille EXACTE, et sa liaison se refait quand son nombre change, pas seulement quand il grandit |
| Une chose que la scène TIENT en mémoire | son terme dans `Ouvert::peser` (`tf-app/src/scene.rs`) ET dans `octets_residents`, jamais dans l'un seul : c'est leur ÉGALITÉ qu'un test vérifie à l'octet près, et une comptabilité qui ne se compare à rien est une comptabilité qu'on peut tenir en se trompant |
| Un PRÉDICAT de cases sur la scène (viser, entourer, juger une face) | une méthode de `Monde` (`tf-app/src/scene.rs`) qui lit par `lecteur` — la mémoire d'UNE section, comme `solide` et `plein` —, jamais par `grille.bloc` dans une boucle : un rayon traverse des dizaines de cases dans la même section, et la table de hachage consultée à chaque case coûtait 4,2 ms d'image aux notes (`examples/notes.rs`). Une adresse de section se calcule par `adresse_de` (`tf-mesh`), la seule qui refuse ce qu'un `i8` ne tient pas. Ce qu'une mémoire ne doit pas changer se croise case par case à une fermeture NEUVE, dans un ordre mélangé (`la_memoire_d_une_section_ne_change_rien_a_ce_qu_on_lit`) |
| Une case dont une ENTITÉ se souvient (lit, ruche, laisse…) | les tables de `tf-anvil/src/mobiles.rs` (`TRIPLETS`, `COMPOUNDS_CASE`, `TABLEAUX_CASE`) — par son NOM et sa forme exacte, jamais devinée sur l'allure d'un `{X, Y, Z}` — et un cas dans `tf-ops/tests/mobiles.rs`. Elle ne suivra que si le bloc qu'elle désigne suit |
| Un type d'entité ORIENTÉ (`Facing` qu'on sait lire) | `genre` dans `tf-ops/src/mobiles.rs`. Sans ça, son orientation reste telle quelle et elle est annoncée APPROCHÉE — jamais devinée |
| Une métadonnée de la copie de travail | `encoder_etat` / `decoder_etat` (`tf-world/src/staging.rs`, format `TFC1`) — le décodeur rend `None` AU MOINDRE DOUTE : une table à moitié comprise donnerait des bases fausses, pire que pas de base du tout |
| Un fichier du MONDE qui n'est pas une région (le document des composants) | `Staging::lire_fichier` / `ecrire_fichier` avec son nom, et rien d'autre : l'écriture dans la save, la séance et le journal (`Correction::Fichier`) le prennent en charge. Jamais `couche`, qui est la métadonnée interne |
| Un GENRE de correction de journal | sa variante de `Correction`, écrite ENVELOPPÉE (code, puis un seul blob — ce qu'une version antérieure sait sauter), sa lecture dans `lire_correction`, et son bras dans `rejouer` : sans lui, l'entrée est refusée entière (`Erreur::Incomprise`) |
| Un fichier dans le dossier d'une SÉANCE | une constante de `session.rs`, ET sa ligne dans `mettre_de_cote` — sinon une séance mise de côté part sans lui |
| Ce que la reprise d'une séance doit DIRE | `Reprise::texte` : la coque l'affiche à la première image, la ligne de commande l'imprime |
| Un endroit où chercher des installations | `dossiers_ou_chercher` (`tf-assets/src/jeu.rs`) — le critère reste `versions/`, et `assets_par_defaut` (`tf-app/src/accueil.rs`) écarte ce qui n'a aucune version téléchargée |
| Ce que `level.dat` doit dire de plus | `tf-world/src/niveau.rs` — un champ lu, jamais écrit : le jeu y garde l'inventaire du joueur en solo |
| Un endroit où l'on tape un BLOC | `interface::champ_de_bloc` — jamais un `TextEdit` nu : c'est lui qui propose (`Nuancier`) et qui dit tout de suite ce qui ne se lit pas. Côté moteur rien à faire : un paramètre `Saisie::Bloc` passe par `cle_de_bloc` dans le normaliseur |
| Une source de propositions de blocs | une `Origine` dans `nuancier.rs` — son RANG dans l'enum est sa préférence à correspondance égale — et sa place dans la chaîne de `chercher` |
| Ce qu'un bloc du SERVEUR porte de plus dans la liste (une icône, des mots-clés) | un champ de `BlocMinefield` (`tf-app/src/minefield.rs`), son encodage dans `encoder` — un champ de plus à la ligne, AVANT le nom qui la finit, l'en-tête passant en version 2 —, sa lecture dans `decoder`, qui refuse ce qu'il ne sait pas tenir, et son remplissage dans `depuis_le_codex` ; puis `engendrer_minefield` et le croisement `TF_PACK=… cargo test -p tf-app --test minefield`. Jamais une retouche à la main de `minefield.txt` : un test exige qu'il soit ce que l'encodeur écrit. Ce que la coque en LIT passe par le nuancier (`decrire`, `nom_francais`, `categorie`, `titre`, `bulle`), pur |
| Un RAYON du catalogue (une autre façon de ranger) | `Rayon` (`nuancier.rs`) : sa variante, son `nom`, son bras dans `dans_le_rayon` et sa place dans `rayons`, qui ne propose jamais un rayon vide ; la coque le lit par `Nuancier::catalogue`, rien à écrire dans l'interface |
| Une opération à PLUSIEURS passes (ou une passe de plus à une opération) | chaque passe après la première se branche par `match … Err(e) => return Err(echouer(staging, &total, e))` (`edition.rs`) — jamais un `?` nu : ce que les passes d'avant ont écrit resterait hors de tout journal. Un test la fait échouer À CETTE PASSE (`MemorySource::tomber_en_panne`, avec son dossier) |
| Une ACTION sur les composants | sa fonction dans `tf-ops/src/composant.rs`, qui rend une `Action` sans rien pousser au journal — c'est `composant::faire` qui lit le document, l'appelle et en fait UNE entrée. Si elle écrit en plusieurs fois, une erreur en route passe par `abandonner` ; si elle écrit sous une instance, le terrain se vérifie AVANT la première écriture. Côté coque : sa variante d'`ActionComposant` et son bras dans `Chantier::composant` (`moteur.rs`), sa `demande_*` dans `Etat`, son bouton dans la fiche (`interface::composants`) |
| Un champ au document des composants | `Projet::encoder` / `lire_definition` / `lire_instance`, À LA FIN du blob de la définition ou de l'instance — c'est ce que l'enveloppe permet. Un champ qui change le SENS du document demande une version de plus : `decoder` refuse ce qui est plus récent que lui |
| Un champ de GABARIT (un mur ou une dalle typés) | son champ dans `GabaritMur` / `GabaritDalle` (`tf-ops/src/elements.rs`), sa règle dans `Gabarit::normaliser` — qui REFUSE ce qu'il ne sait pas tenir, en le nommant —, son encodage À LA FIN du blob du type (même règle que les composants), son effet dans `rendre`, et ses valeurs dans `modeles`. Côté coque, son champ dans la fiche (`interface::type_d_element`) et rien d'autre : `etat_du_type` compare des gabarits NORMALISÉS, il le verra sans une ligne |
| Une CATÉGORIE d'élément typé (poteau, escalier…) | `Categorie` — sa variante, son `code` écrit À LA MAIN, `depuis_code`, `TOUTES`, `nom` et `article` —, son `Gabarit` et son `Implantation`, son rendu dans `rendre` et `contient` (croisés l'un à l'autre dans `tests/elements.rs`). Une catégorie HÉBERGÉE (comme `Ouverture`) ne se rend pas seule : son hôte la rend, donc on passe par `Document::rendu`, `emprise` et `contient`, jamais `rendre` sur l'élément ; et le décodeur vérifie que l'hôte existe, est posé AVANT elle, dans la même dimension. Un document qui la porte monte de version (`VERSION_OUVERTURES`, `VERSION_TOITS`) — sans elle, il s'écrit dans l'ancienne. Ce qui doit valoir pour CHAQUE catégorie — oublier les numéros à un changement de monde, suivre le document — se boucle sur `Categorie::TOUTES`, jamais sur une liste recopiée. Côté coque : son outil (`Etat::outil_de`), et son `TypeEnMain` dans `Etat` (`type_en_main`) |
| Une FORME de l'outil Forme (octaèdre, arche…) | `GenreDeForme` (`tf-app/src/gestes.rs`) : sa variante, `nom`, `avec_article`, sa place dans `TOUS`, son cas dans `dedans` — en coordonnées NORMALISÉES de −1 à 1, au centre de la case, et sans rien qui ne soit symétrique en largeur et en profondeur (un test l'exige) —, ses proportions dans `taille_liee`, `a_une_base` si sa coque peut rester ouverte, son filaire dans `scene::filaire_de_forme` (croisé aux cases par `l_apercu_couvre_les_cases_posees`) et son icône dans `interface::icone_forme` |
| Un GESTE de sculpture (aplatir, gonfler…) | `Sculpture` (`tf-app/src/gestes.rs`) — sa variante, son `nom`, son `op` : une opération du CATALOGUE qui accepte une forme (un test l'exige ; sans elle, le trait s'écrirait dans sa BOÎTE) —, sa place dans `TOUTES`, son bouton dans `Etat::commencer_sculpture`, ses paramètres dans `finir_trait`, la case qu'il suit dans `case_du_trait` (`pose` s'il fait avancer la matière, `case` s'il travaille ce qui est bâti — et alors il ne commence pas sur le plan), et la couleur de son trait dans `scene::geste_en_cours`. Le journal le nomme par `libelle_sculpture`, rien à écrire |
| Un GESTE de relief (gonfler, creuser une tranchée…) | `GesteRelief` (`tf-app/src/gestes.rs`) — sa variante, son `op` (une opération du catalogue qui accepte une forme), ses `libelle` et `libelle_selection`, et sa hauteur dans `boite` : ce que la surface doit pouvoir ATTEINDRE, peau comprise — `la_boite_du_relief_couvre_ce_que_la_surface_atteint` recalcule l'union à la main, hauteur de départ par hauteur de départ. Puis son bouton dans `Etat::commencer_relief` (ou un clic à lui, comme `cliquer_pente`), ses paramètres dans `params_du_relief`, son bouton de sélection dans `interface::fiche_relief` et la couleur de son trait dans `scene::geste_en_cours` — celle du pinceau de sculpture qui fait la même chose, croisée par `la_couleur_du_trait_de_relief_dit_ce_qu_il_fera` |
| Une CIBLE, un PROFIL ou un SENS de relief | `Cible`, `Profil`, `Sens` (`tf-ops/src/terrassement.rs`) : la variante, son `nom` — le mot du catalogue, dont `PROFILS` / `SENS_DU_RELIEF` / `FORMES_DE_PENTE` DÉRIVENT —, sa place dans `TOUS`, son effet dans `hauteur_visee`, `poids` ou `permet`, en restant PUR. `tests/terrassement.rs` boucle sur les variantes ; la fiche dessine le `Choix` depuis le descripteur |
| Un paramètre de bloc qui devient un MASQUE d'état exact | sa ligne dans `MASQUES_EXACTS` (`tf-ops/src/catalogue.rs`), avec l'opération qui vise le même bloc par son NOM et prend les mêmes clés. Un test la relie, dans les deux sens, au masque que `construire` fabrique ; la coque en tire le conseil « tapé sans état » et son bouton (`Etat::conseil_d_etat`) sans une ligne de plus |
| Une opération qui décide sur le NOM d'un état (« tout ce qui est en chêne ») | `Operation::appliquer_nommee` : elle reçoit l'interner de TRAVAIL du fil, le seul où vivent les états que ce chunk fait découvrir — ce qu'elle y interne ne sort pas du fil, et n'a pas à en sortir, le fichier porte des noms. Si elle doit savoir quels blocs EXISTENT, `Cout::pack` dans son descripteur : l'hôte attend alors les règles et les passe en `Options::noms` (`tf-app/src/moteur.rs`). Si une block entity doit survivre à la réécriture de sa case, `garde_entites` — la jonction ne l'orphelinera plus. Croisée case par case à sa règle pure, comme `tests/renommer.rs` |
| Une ACTION sur les éléments typés | sa fonction dans `elements.rs`, qui rend une `Action` sans rien pousser au journal — `elements::faire` en fait UNE entrée —, puis sa variante d'`ActionElement` et son bras dans `Chantier::element` (`moteur.rs`), son libellé dans `label_element` et son compte rendu dans `resume_element`, sa `demande_*` dans `Etat` (c'est l'état qui CONSTRUIT la commande, jamais un bouton), et son bouton dans `interface::type_d_element` (un type) ou `interface::fiche_element` (un élément) |
| Un CHAMP de la fiche d'un ÉLÉMENT (propriétés d'instance) | un accesseur d'`ElementChoisi` (`etat.rs`) qui lit et règle les CHAMPS — jamais le document : ils ne partent qu'à « Appliquer » —, son contrôle dans `interface::fiche_element`, qui ne décide rien (un message passe par une méthode d'`Etat`, comme `decaler_element`). Si la règle qu'il doit respecter se juge sans le monde, sa ligne dans `Document::verifier_modification` (`elements.rs`) : le moteur ET la fiche la lisent, et `la_fiche_de_l_element_et_le_moteur_ne_se_contredisent_pas` (`tests/moteur.rs`) les croise à travers le fil, candidat par candidat, phrase comprise |
| Une ENTRÉE de dessin à la scène (une cible autre que la fenêtre et la capture) | elle passe par `Scene::dessiner` (`tf-render/src/scene.rs`) : c'est lui qui écrit la caméra et DÉCOUPE les lignes pour elle. Une entrée qui appellerait `passe` directement enverrait au rastériseur des lignes qui sortent de l'écran — et seule la capture est vérifiée au pixel |
| Un format d'échange | son module dans `tf-formats/src/` (lire + écrire), sa variante de `Format`, et sa détection dans `lire` (`lib.rs`) — par le CONTENU, jamais l'extension. Ses tests : un aller-retour (`aller_retour.rs`), un fichier tel que l'OUTIL D'ORIGINE l'écrit, construit par l'écrivain d'arbre indépendant (`outils.rs`), et la troncature à chaque longueur (`robustesse.rs`). Un lecteur ne réserve jamais une grille que le fichier ne remplit pas. Côté coque, son dossier dans `dossier_par_defaut` (`tf-app/src/etat.rs`, le compilateur l'exige) : là où l'outil qui le lit le CHERCHE. Son extension, l'export et la liste d'import la tirent de `Format::extension` |
| Une règle de TEXTURE (uv par défaut, sens d'une face, `uvlock`) | `tf-assets/src/uv.rs`, dans l'ordre du jeu — jamais une correction dans un shader. Ses propriétés dans `tf-assets/tests/uv.rs` (ce que la règle doit VOULOIR DIRE : projection, texture qui suit la géométrie, alignement sur le monde), et la jonction au pixel dans `tf-render/tests/orientation.rs`. Le rendu ne reçoit que les uv de deux coins et l'échange des axes |
| Un statut de génération INACHEVÉE (une version du jeu en ajoute une étape) | `STATUTS_INCOMPLETS` (`tf-anvil/src/chunk.rs`) — et rien ailleurs : l'affichage, l'écriture, la copie, la garde du `//move` et les entités le lisent tous par `ChunkScan::incomplet`. Une fixture de chunk inachevé : `tf_bench::avec_statut` |
| Un monde où l'on peut CRÉER des chunks (un autre préréglage vide, une autre dimension, un format d'avant 1.18) | `Niveau::monde_vide` (`tf-world/src/niveau.rs`) décide si le monde est vide, `Staging::monde_vide` pour quelle dimension, et `peut_creer` (`tf-ops/src/edition.rs`) est la SEULE règle que les opérations consultent — garde du `//move` comprise. Le chunk vient de `tf_anvil::chunk_vide`, relu par le décodeur gelé. Jamais un chunk créé ailleurs : dans un monde qui a du terrain, un chunk vide est un puits jusqu'au fond du monde |
| Une VUE de plus (une coupe penchée, une axonométrie) | `Etat::camera` (`tf-app/src/etat.rs`), la SEULE qui fabrique la caméra : fenêtre, capture, visée et lasso la lisent, donc une vue neuve vise juste sans rien d'autre. Un rayon de pixel passe par `Camera::rayon`, jamais par l'œil — en orthogonale il ne part pas de l'œil. Sa coupe est une `Coupe` (`tf-render/src/camera.rs`) : les shaders ôtent `n · p > d`, la souris et le lasso lisent `Coupe::laisse_voir` — la même règle —, et une emprise se rogne par `Coupe::resserrer`, croisé à `laisse_voir` dans `tf-render/tests/coupe.rs`. Une vue EXCLUSIVE d'une autre (plan, élévation) : chacune vide l'autre en entrant, et `jamais_en_plan_et_en_elevation` le tient |
| Un geste qui DÉPLACE la vue (clavier, souris) | `Etat::voler`, `glisser_vue`, `tourner_vue`, `molette`, `pousser_coupe` — chacun a son bras pour le vol, l'ORBITE, le plan et l'élévation, et la coque ne fait que les appeler. Son SENS se croise à la base de la caméra (`tests/plan.rs`, `tests/elevation.rs`, `tests/orbite.rs`, `tf-render/tests/controles.rs`), jamais à une constante. En orbite, un geste passe par `Orbite` (`tf-render/src/controles.rs`), qui RECALCULE la vue depuis le pivot (`Orbite::vue`) : une vue qui dériverait du pivot ferait sauter le premier geste suivant, et une vue enregistrée l'exige au bit près |
| Une chose qui CADRE la vue 3D (ouvrir un monde, montrer un élément) | `Etat::cadrer` ou `Etat::regarder` — jamais `etat.vue = …` : en orbite, la cible devient le pivot, sinon on tournerait autour de ce qu'on regardait avant le cadrage |
| Ce que vise un rayon qui ne touche AUCUN bloc | `PlanDeReference` (`tf-app/src/etat.rs`) et `viser_plan` (`tf-render/src/viser.rs`). Un REPLI : un bloc gagne toujours. La touche a la forme d'une touche de bloc (`case`, `avant`, `face`), donc tout ce qui vise s'en sert sans le savoir ; ce qui ne doit pas agir sur le plan (casser, nommer) lit `SousLeCurseur::sur_le_plan` |
| Un bloc plein d'eau SANS propriété qui le dise | `TOUJOURS_INONDES` (`tf-assets/src/fluides.rs`). Un bloc qui porte `waterlogged` — `minefield:*` compris — n'a rien à y faire : l'état le dit |
| Une chose que la surface d'un fluide LIT (une case de plus, un voisin de plus) | d'abord la référence indépendante (`tf-mesh/tests/fluides.rs`, qui transcrit le jeu), puis la passe (`fluides.rs`) : c'est leur croisement qui tranche. Si elle lit à plus d'UN bloc, `voisines_fluides` (`chantier.rs`) doit s'élargir d'autant — les deux tests de remaillage avec de l'eau rougiront sinon |
| Une erreur qui empêche de DÉMARRER | `fatal` (`tf-app/src/main.rs`) : elle s'imprime ET s'affiche en boîte de dialogue quand personne n'a de console — sous Windows, en release, il n'y en a jamais. Jamais un `eprintln!` suivi d'un `exit` : personne ne le lirait, et l'application « ne s'ouvre pas ». Depuis la fenêtre : `Coque::fatale` puis `evb.exit()`, et `coque::lancer` la rend à `main` |
| Une boîte de dialogue du SYSTÈME (un fichier, un dossier) | une variante de `Parcourir` (`etat.rs`), sa demande `parcourir_*` — l'ÉTAT décide d'où partir —, son arrivée dans `recevoir_chemin`, qui l'envoie là où irait un chemin TAPÉ, et son ouverture dans `ouvrir_dialogue` (`coque.rs`), dans un fil à elle. Le bouton ne s'affiche que si `dialogues_natifs` : un bouton qui ne fait rien est pire qu'un bouton absent |
| Ce qu'un RAPPORT de plantage dit | `plantage::rapport` — version, système, fil, lieu dans le CODE, message, pile. Le rapport n'AJOUTE rien de ce que l'utilisateur a ouvert ; le message d'une panique peut en citer, et c'est pour ça que c'est un fichier TEXTE, qu'on relit avant de l'envoyer. Le plafond par processus (`RAPPORTS_PAR_PROCESSUS`) tient une panique qui se répéterait à chaque image |
| Une POLICE de l'outil Texte | son fichier et sa licence dans `polices/` (sa ligne dans `LISEZMOI.md`), sa constante dans `habit.rs`, puis sa variante de `texte::Police` — `nom`, `octets`, sa place dans `TOUTES`. Le choix dans la fiche et les tests du raster la voient sans une ligne de plus : `un_h_fait_exactement_sa_hauteur` boucle sur `TOUTES`. Jamais une police modifiée ni sous-ensemblée : Pretendard a un nom réservé |
| Un RÉGLAGE de l'outil Texte | son champ dans `ReglageTexte`, sa ligne dans `cle_du_raster` s'il change le DESSIN — sinon le raster gardé ne se referait pas, et l'aperçu mentirait —, son effet dans `rasteriser` ou `placer_texte`, son champ dans `interface::fiche_texte` |
| Une COURBE du chemin (B-spline, arc de cercle…) | `Courbe` (`tf-app/src/chemin.rs`) : sa variante, `nom`, `aide`, `depuis_nom` (ses noms tapés sans accent), sa place dans `TOUTES`, `passe_par_les_noeuds` si elle n'atteint pas chaque nœud, et son bras dans `morceaux` — des morceaux paramétrés de 0 à 1 qui déclarent leurs bouts EXACTS (`debut`, `fin` : l'échantillonnage pose le dernier point par `fin`, jamais par `f(1)`, qu'un arrondi décalerait). Ses tests dans `tests/chemin.rs` disent ce qu'elle doit VOULOIR DIRE — passer par les nœuds, rester dans leur enveloppe, avoir sa longueur —, jamais une liste de cases recopiée |
| Un RÉGLAGE du chemin | son champ dans `ReglageChemin` — `Copy + PartialEq`, et c'est la CLÉ du mémo de l'aperçu : un champ qui change le dessin le refait sans une ligne de plus —, son effet dans `morceaux` ou `cases_plafonnees`, son champ dans `interface::fiche_chemin`. Un plafond est une constante de `chemin.rs` (`RAYON_MAX`, `MOU_MAX`…) que le curseur de la fiche lit ; s'il ne peut pas être atteint avec les constantes du jour, il se PARAMÈTRE pour se tester (`cases_plafonnees`) |
| Une FORME ou un PASSAGE de dégradé | `FormeDegrade` / `Passage` (`tf-ops/src/degrade.rs`) : la variante, son `nom` — le mot du catalogue, dont `FORMES_DE_DEGRADE` / `PASSAGES` DÉRIVENT —, sa place dans `TOUTES` / `TOUS`, son effet dans `position` ou `fraction`, en ENTIERS ; ce que les types ne tiendraient pas se refuse dans `Degrade::nouveau`, en nommant le champ. `tests/degrade.rs` boucle sur les variantes, et `chaque_forme_et_chaque_passage_ont_leur_mot` exige le mot. La coque n'a rien à écrire : la fiche dessine le `Choix` depuis le descripteur |
| Un GENRE de bruit (simplex, *metaballs*…) | `GenreBruit` (`tf-ops/src/bruit.rs`) : sa variante, son `nom` — le mot du catalogue, dont `GENRES_DE_BRUIT` DÉRIVE —, sa place dans `TOUS`, `premier_bloc` (ce que tient son premier bloc, que la fiche affiche), `a_des_germes` si le désordre le concerne, et son champ dans `ChampCompile::valeur`, en f64, avec son propre sel FIGÉ. Puis ses deux empreintes dans `les_bruits_sont_figes`. Ses parts, sa graine, son motif et ses plafonds sont déjà tenus : `tests/bruit.rs` boucle sur `TOUS`. La coque n'a rien à écrire : la fiche dessine le `Choix` depuis le descripteur |
| Un RÉGLAGE du champ de bruit | son champ dans `Champ` (`bruit.rs`) — avec un défaut qui ne change RIEN, sinon chaque bruit déjà journalisé changerait au rejeu —, sa borne dans `verifier` (qui nomme le champ), son effet dans `ChampCompile`, son `Param` dans le descripteur « bruit » et sa lecture dans `lire_bruit` (`catalogue.rs`). La fiche le dessine seule ; s'il ne veut rien dire pour certains genres, sa règle de MUET dans `interface::fiche_bruit` |
| Une capacité de la BIBLIOTHÈQUE de plans (vignettes, étiquettes, auteurs) | `tf-app/src/bibliotheque.rs` (pur, testé sur un dossier temporaire dans `tests/bibliotheque.rs`) et la section `interface::plans`. Le DOSSIER est la vérité : jamais d'index à côté des fichiers — il se désaccorderait au premier plan copié à la main. Ce qui doit voyager AVEC un plan va dans le fichier (`tf_formats::Meta`), ce qui se recalcule (une vignette) va dans un cache qu'on peut effacer sans rien perdre |
| Un paramètre de POSITION (un point du monde) | `Saisie::Point`, jamais `Saisie::Vecteur` : la symétrie réfléchit un point comme une CASE, un vecteur par sa seule partie linéaire. Confondus, le dégradé d'une image partirait de l'autre côté de l'origine du monde. Le champ de la fiche est le même, à deux boutons près : la case visée et le centre de la sélection (`Etat::points_proposes`), qu'un déplacement n'a pas |
| Une opération qui TOURNE d'un angle libre (une spirale, une hélice) | `tf-ops/src/axe.rs` : l'angle en `Angle` (des degrés RATIONNELS) et sa `Rotation` — jamais un `f64::sin` dans le moteur, deux machines rendraient deux mondes ; `la_table_des_sinus_est_figee` tient la série au bit près. Les blocs se TIRENT (`Axe::rangee`), la boîte d'arrivée est la préimage exacte (`Axe::enveloppe`) et se vérifie avant de lire ; les coffres se POUSSENT (`placer_coffres`) — tirés, un sur six se perdrait à 45°. Son aperçu : un bras de `scene::apercu_autour_d_un_axe`, avec les coins du moteur (`Axe::coins`) |
| Une opération qui SAIT dans quels chunks elle écrit (un collage, une bande le long d'un tracé, un mur typé) | `plan::Visee` : elle l'enveloppe et PROMET à la jonction ses seuls chunks — hors de l'ensemble, un chunk n'est ni lu, ni créé, ni compté, et une région qui n'en porte aucun n'est pas ouverte. Une promesse, pas un conseil : l'opération ne doit rien avoir à écrire ailleurs, entités comprises. `Visee` transmet tout le reste méthode par méthode — une méthode ajoutée au trait `Operation` s'y ajoute — et `la_visee_ne_change_que_ce_qu_on_decode` (`tests/edition.rs`) croise le monde écrit avec et sans elle |
| Un GENRE de tracé pour Suivre (une spline, un tracé qui monte) | `Directrice` (`tf-ops/src/suivre.rs`) : sa variante, sa lecture (`lire`) et son écriture (`Display`), qui se relisent l'une l'autre, ses bornes dans `normaliser`, son reflet dans `image` (la symétrie), puis son genre dans `champ` : sa distance SIGNÉE au bloc, en entiers, et ses RANGÉES pour `tuiles` et `bande_dans` — une bande se compte rangée par rangée et se refuse au-delà de `COLONNES_MAX` AVANT d'être regardée, jamais par sa boîte. Si deux de ses sources peuvent répondre à une case, la plus PROCHE à la distance exacte, jamais à l'arrondi (voir les pièges). `la_bande_est_exactement_la_recherche_directe` la croise case par case. Côté coque : son bras dans `gestes::directrice` (ce que deux clics envoient) et dans `scene::bords_de_bande`, croisé au champ du moteur (`les_bords_de_la_bande_sont_ceux_du_champ_du_moteur`) |
| Une MONTÉE de Suivre (une hauteur par bout d'arc, une hélice elliptique) | `Montee` (`tf-ops/src/suivre.rs`) : sa variante, sa lecture (`lire`, `spirale`) et son écriture, ses bornes dans `normaliser_montante`, son reflet dans `image` — un miroir RETOURNE le sens d'une hélice —, puis sa hauteur dans l'`Ecart` que rend le champ (`Ecart::y`, en blocs au-dessus du profil), ses bornes dans `Champ::hauteurs` (l'arrivée s'y mesure AVANT d'écrire) et ses répétitions dans `Champ::repetitions`. Une hauteur se calcule en ENTIERS, jamais par un angle flottant : une hélice tourne ses seuils par la table figée d'`axe.rs`. Croisée à des flottants (`la_hauteur_d_une_rampe_est_celle_des_flottants`, `un_colimacon_monte_d_une_marche_par_seuil`) et ses cas exacts à part (`sur_un_seuil_la_marche_commence`). Côté coque : sa saisie (`Polyligne::hauteurs`, `MonteeDeSuivre`) et ses bords relevés (`scene::bords_releves`) |
| Une ÉTENDUE de remplissage (une ressemblance, un bord) | `Etendue`, `Ressemblance` ou `Bord` (`tf-ops/src/remplissage.rs`) : la variante, son `nom` — le mot du catalogue, dont `ETENDUES`, `CRITERES_DE_REMPLISSAGE` et `BORDS` DÉRIVENT —, sa place dans `TOUTES` / `TOUS`, et son effet dans `region` (les pas, le plafond), en restant PUR. Puis son cas dans la diffusion LENTE de `tests/remplissage.rs` (`attendue`), qui la recalcule AUTREMENT : c'est leur croisement sur trois mille extraits qui tranche. Côté coque, la fiche du pot boucle sur `TOUTES` ; seule sa phrase s'écrit, dans `interface::aide_etendue`, que le compilateur exige |
| Un réglage ou une source du TAMPON (un dossier entier, un décalage tiré) | `ReglageTampon` / `Source` (`tf-app/src/tampon.rs`, pur) et son champ dans `interface::fiche_tampon`. Ce qui change le TIRAGE passe par `tirer`, qui reste une fonction de (graine, numéro) — jamais un état qui avance, sinon l'aperçu et le clic se sépareraient — avec un SEL à lui, figé ; ce que le fil doit LIRE passe par `Commande::ChargerPlans` (`Chantier::garder_plan`), jamais par l'interface. `tests/tampon.rs` tient les parts du tirage, `ce_que_l_apercu_du_tampon_montre_est_ce_que_le_clic_envoie` (`tests/outils.rs`) le raccord |
| Un geste qui doit se RÉPÉTER en symétrie | sa commande passe par `Etat::symetriser` là où l'état la CONSTRUIT — jamais dans un bouton —, son outil dans `Outil::repete_en_symetrie` (l'aperçu des images et la pastille le lisent), et si c'est une variante de `Commande` neuve, son bras dans `Chantier::symetrique` (`moteur.rs`) : sans lui, il part UNE fois. Ses images dans la vue : rien à écrire, `scene::images_de_symetrie` les tire de ses aperçus |
| Un GÉNÉRATEUR de symétrie (un miroir diagonal, haut-bas) | `Image` et `Symetrie::nouvelle` (`tf-ops/src/symetrie.rs`) — le groupe se ferme tout seul ; un miroir haut-bas demande d'abord une règle d'état qui sache renverser (`half=top`), sinon il poserait des escaliers à l'envers. Côté coque : un champ de `ReglageSymetrie` et sa case dans `interface::fiche_symetrie` |
| Un fichier PAR MONDE qui doit survivre aux séances (vues, notes, réglages d'un monde) | `fichier_de_monde.rs`, et rien d'autre : `chemin` le range à côté des séances, sous la clé de `tf_world::session::dossier_de` — jamais DANS le dossier de séance, que `Seance::fermer` efface quand rien n'attend d'être écrit —, `ecrire` l'écrit d'un coup (un voisin, puis renommé), `lire` le relit par SON décodeur, qui rend `None` au moindre doute, et met de côté ce qui ne se relit pas ; un fichier qu'on n'a pas pu LIRE ne s'écrase jamais (`Lecture::laisse_ecrire`). Le module n'a que le décodeur à fournir : `vues.rs` et `notes.rs` en sont deux exemples |
| Ce qu'une NOTE retient de plus (une couleur, un lien) | un champ de `notes::Note`, posé par `Notes::ajouter` ; son encodage AVANT le texte, qui prend le reste de la ligne, avec une version d'en-tête de plus ; sa lecture dans `note_de_ligne`, qui REFUSE ce qu'elle ne sait pas tenir. `le_fichier_rend_les_memes_notes_au_bit_pres` et `au_moindre_doute_le_fichier_ne_se_relit_pas` le tiennent |
| Ce qu'une VUE enregistrée retient de plus | un champ de `vues::Cadrage`, rempli par `Etat::cadrage` et rendu par `prendre_cadrage` ; son encodage juste AVANT le nom, qui prend le reste de la ligne, avec une version d'en-tête de plus ; sa lecture dans `vue_de_ligne`, qui REFUSE ce qu'elle ne sait pas tenir. `le_fichier_rend_les_memes_vues_au_bit_pres` le tient |
| Un REPÈRE par-dessus la vue (une étiquette, une ligne de niveau, une cote) | son relevé dans `Etat::relever_vise`, AVEC la caméra — comme `repere_metre`, `lignes_de_niveau` et `reperes_de_notes` : l'interface ne sait pas fabriquer une caméra ; s'il doit savoir ce qui le CACHE, `pointe_cachee`, qui lit le monde par la règle de la visée (`rencontre`, `portee_de`) —, puis son dessin dans `interface::surcouches`, qui reçoit le CADRE de la vue active — ses NDC se lisent dans ce cadre, jamais dans l'écran : les fenêtres l'entourent, et dans une fenêtre du système la même fonction reçoit l'autre cadre. Ce qui répond à la main est une zone d'egui (`egui::Area`) : le clic ne part alors pas aux outils (`vue_sous_la_souris` la voit comme un voile). Un glisser se mesure depuis la PRESSION (`press_origin`) |
| Une RUBRIQUE du navigateur de projet (les vues en plan, les biomes…) | `Rubrique` (`tf-app/src/navigateur.rs`) — sa variante, sa place dans `toutes`, son `titre` —, ses lignes dans `entrees_de` (une `Entree` : texte, détail, `courante` quand elle est EN SERVICE, et ses enfants), sa `Destination` et son bras dans `aller_a`, qui passe par le chemin qui existe déjà — jamais une copie — et dit quand l'objet n'existe plus ; son icône dans `interface::icone_de_rubrique`. Ce qui se MONTRE passe par `montrer` (une boîte, et la face d'où la regarder) : vol, plan et élévation y sont tenus, et `tests/navigateur.rs` croise chaque cas à la caméra |
| Un FILTRE de l'assistant de dégradé (*Solid*, une famille de blocs…) | son drapeau dans `CouleurDeBloc` (`tf-assets/src/couleur.rs`), calculé dans `couleur_du_modele` depuis ce que le pack DIT — jamais une liste de noms —, son champ dans `Filtres` et son terme dans `Filtres::admet` (`tf-app/src/gamme.rs`), sa case dans `interface::assistant_de_degrade`. Un test qui croise le drapeau à ce qu'il veut dire (`tests/couleur.rs`), un qui le voit trier (`les_filtres_ne_trient_que_ce_qui_est_propose`) |
| Ce que pèse la COULEUR d'un bloc (une face, une teinte, un autre espace de comparaison) | `couleur_du_modele` (`tf-assets/src/couleur.rs`) : en LINÉAIRE, chaque face pesée par son aire et ce que sa texture couvre — jamais une moyenne d'octets sRGB. Un espace de comparaison se croise à une voie INDÉPENDANTE (`la_voie_par_xyz_rend_la_table_d_ottosson`), jamais à ses propres constantes recopiées |
| Un bloc dont l'OBJET n'est pas lui-même (une graine, un seau, un support mural) | `demande` (`tf-ops/src/nomenclature.rs`), pur : une règle sur les PROPRIÉTÉS si le jeu les y met (`half`, `part`, `type`, `candles`…) — elle vaudra pour `minefield:*` —, sinon une ligne des tables `minecraft:` (`AUTRE_OBJET`, `SANS_OBJET`…) ; un `minefield:*` reste son propre objet. La taille d'une pile : `taille_de_pile`. Ses cas dans `tests/nomenclature.rs`, qui disent ce qu'un JOUEUR réunirait |
| Une section qu'il faut AMENER à l'écran DANS sa fenêtre (l'assistant de dégradé) | sa demande passe par `amener_jusqu_ici` (elle TIENT jusqu'à deux images immobiles) ou `place_depuis` (d'un coup), et le `scroll_to_rect` se fait à la FIN de la fenêtre (`interface::options`) — jamais sur place : egui donne la demande à la première aire défilante qui se FERME, et une liste dessinée plus bas la volerait. Son test attend la demande SERVIE (une boucle bornée), jamais un nombre d'images. Une fenêtre entière, elle, se MONTRE (`Disposition::montrer`) : rien à faire défiler |
| Un favori, une palette, ce qu'elle retient de plus | `palettes.rs`, pur : une méthode de `Palettes` qui tient les règles (pas de doublon, noms distincts à la casse près, plafonds), son encodage dans `encoder` — un mot en tête de ligne, la clé sans espace, un nom au bout — et sa lecture dans `decoder`, qui REFUSE ce qu'il ne sait pas tenir. Le geste passe par l'état (`basculer_favori`, `palette_dans_la_barre`), qui lève `palettes_a_ecrire` seulement quand quelque chose a changé |
| Un tracé PAR POINTS (une B-spline, une main levée) | sa variante de `ModeDeTrace`, `par_points` qui le dit — c'est lui que l'état, la vue et la fiche lisent pour cliquer point par point, jamais `== Polyligne` —, sa place dans `TOUS` à côté de la polyligne, et son calcul dans `Etat::lisser`, la SEULE jonction entre les points cliqués et ce qui part (mur, dalle, toit, volume, Suivre) : les points en main restent ceux qu'on a cliqués. Son calcul pur dans `gestes.rs`, croisé à une formulation INDÉPENDANTE (`hermite_centripete`, `tests/gestes.rs`), et son aperçu par un mémo compté, comme `courbe_en_cours` |
| Une FIGURE de tracé (une étoile, une spirale…) | son générateur dans `tf-ops/src/figure.rs` : des RANGÉES exactes, puis `polygone_des_rangees`, qui en fait le contour que la dalle et le mur relisent — jamais des sommets posés sur la courbe (voir les pièges). `verifier` (`tests/figure.rs`) exige la face exacte, l'anneau égal au bord en 8-voisinage et au plus quatre sommets par rangée ; un plafond de largeur qui tienne dans `POINTS_MAX`. Une figure OUVERTE (l'arc d'un mur) est une polyligne qu'un mur d'une case couvre EXACTEMENT, chaque case une fois (`verifier_arc`), et elle le dit dans `ModeDeTrace::fermee` : l'état n'envoie alors pas de mur fermé, et l'aperçu ne trace pas de corde. Puis sa variante de `ModeDeTrace` (`tf-app/src/gestes.rs`) : sa place dans `TOUS` — l'ordre de R —, `nom`, `depuis_le_centre`, `grandeur`, ses bras dans `figure` et `mesure_de_figure` (et `figure_de_rayon` si elle part d'un centre) ; son aide dans `interface::bascule_de_trace` et son conseil dans `interface::conseil_de_saisie`, que le compilateur exige. Un réglage qui ne se CLIQUE pas (des côtés, un angle) est un champ de `ReglageFigure`, rempli par `Etat::reglage_de_figure`, et son champ dans `bascule_de_trace`. L'état, l'aperçu et le volume n'ont rien d'autre à écrire |
| Un outil qui TRACE sur une face quelconque (pas seulement sur le niveau) | `PlanDeVolume` (`tf-app/src/volume.rs`) : `dans_le_plan`, `coin` et `noms` prennent le repère de `tf_ops::trace::du_plan` — celui du générateur, sur les trois axes ; une seconde convention enverrait l'aperçu dans le mur d'à côté, et `le_repere_du_dessin_est_celui_du_generateur` les croise. La case visée vient de `SousLeCurseur::pour_le_volume` (`viser_frontiere` sur un plan fixé), et `Etat::vise_du_trace` la donne au tracé, longueurs tapées comprises |
| Un ÉTAGE d'exécution (une autre façon de ne pas itérer) | sa variante d'`Etage` (`tf-ops/src/plan.rs`) À LA FIN, son rang dans `rang_etage` (`edition.rs`) et une case de plus à `RapportRegion::etages` — les premiers gardent leur rang, les hôtes les lisent par position —, son verdict dans `etage_et_couverture`, qui ne DÉPACKE rien et doit annoncer l'étage que `appliquer` prendra, puis son bras dans `appliquer`. Si sa règle porte sur la section, UNE fonction de `Section` que le verdict et l'exécution lisent tous les deux (`complement_possible`) : deux copies d'une règle divergent, et l'exécution refuserait ce que le verdict a promis. Son croisement au chemin lent, case par case et compte compris, sur des sections tirées au hasard (`le_complement_rend_le_monde_du_chemin_lent`), un bout en bout qui relit le fichier (`tests/edition.rs`), et son compte dans le bench (`compte_etages`) |
| Un MOTIF qui peut être UNIFORME sur une section (un bruit à seuil, un dégradé borné qui la rate entière) | son bras dans `Plan::uniforme_sur` (`tf-ops/src/plan.rs`) : c'est lui que le verdict ET les étages section, palette et complément lisent, donc un motif qui y répond prend les trois étages rapides sans une ligne de plus. Sa règle est une question sur la GÉOMÉTRIE de la section, jamais sur ses cases — le verdict ne dépacke rien —, écrite comme la règle case par case du motif (`TirageDegrade::bande_de_la_boite` reprend la boucle de `choisir` sur les bornes de la position dans la boîte). Son croisement au chemin lent sur des sections posées un peu partout, qui EXIGE que chaque étage serve (`une_section_dans_une_bande_pure_rend_le_chemin_lent`) : un raccourci qui ne se prend jamais passe tous les tests |
| Un GENRE de forme pour le lissage en formes (des murets, des marches plates) | une ligne de `genres` dans `lissage_formes::famille` — son nom, le suffixe où le chercher (`candidats`), ses deux interrupteurs —, son paramètre `Choix(&OUI_NON)` dans le descripteur « lisser-formes » et sa lecture dans `construire`, et ses états dans le pack des tests (`tf-ops/tests/lissage_formes.rs`), MESURÉS sur le serveur : `le_pack_des_tests_est_celui_du_serveur` les croise au codex quand `TF_PACK` le désigne. Rien pour l'occupation — elle se dérive du pack —, rien dans la fiche : `Etat::famille_de_lissage` appelle la même fonction |
| Un PEINTRE qui doit pouvoir garder les formes | `GARDER_LES_FORMES` dans les paramètres de son descripteur, et `peintre(id, plan, &p)` dans son bras de `construire` : allumé, le même masque et le même motif partent par `Composee::GarderFormes` (`garde_forme.rs`). `chaque_peintre_garde_les_formes_sur_demande` boucle sur les peintres ; la fiche le dessine seule |
| Une FORME de plus que la peinture sait garder (un suffixe de bloc) | `SUFFIXES_DE_FORME` (`tf-ops/src/garde_forme.rs`), le plus LONG d'abord quand l'un finit l'autre (`_flat_stairs` avant `_stairs`) — un test l'exige. La famille se cherche par `lissage_formes::candidats`, la forme se vérifie par l'occupation : rien d'autre à écrire |
| Une opération qui HABILLE une surface de formes (un relief, un tracé) | la surface VOULUE en `UN`-ièmes de bloc (`lissage_formes::Surface`, le haut de ce qui est rempli), la famille par `famille` puis `preparer`, et l'écrivain `Pret::ecrivain` sur les cases de `cases_des_changements` — jamais un second écrivain. Ses paramètres : `EN_FORMES` et `PARAMS_DE_FAMILLE` (`catalogue.rs`), que `besoin_du_pack` lit pour que l'hôte attende le pack ; côté coque, `interface::en_formes` (un relief) ou `pose_en_formes` (un outil qui pose), et `Etat::famille_depuis` pour la carte |
| Un outil qui pose une forme AU HUITIÈME PRÈS (une forme, un tube, un texte) | ses cases et les huitièmes de son bord dans un `Huitiemes` (`tf-ops/src/huitiemes.rs`) — pour une forme continue, `gestes::habiller_le_bord`, qui ne juge que les cases du bord et leurs voisines —, puis `Forme::Huitiemes` dans sa `Trace` (`moteur.rs`) et l'opération « poser-formes » avec `Etat::params_de_pose`. L'habillage est celui de l'`Habilleur`, rien à écrire : il est étanche par construction, et `un_toit_en_formes_ne_perd_aucun_huitieme` le tient |
| Un TYPE d'élément EN FORMES (un mur, une dalle) | comme `HabitToit` : la matière, les genres, et une `FamilleFigee` dans le gabarit — remplie par la coque depuis le pack (`FamilleFigee::depuis`), jamais lue au rendu dans le pack —, son encodage à la fin du blob avec une version de document de plus, son refus dans `normaliser` (la famille doit se re-dériver), et son rendu par `habit_en_cles` ; `bornes`, `contient` et l'emprise la suivent (croisés au rendu) |
| Ce qu'une opération doit savoir des FORMES des blocs (leur occupation) | `Noms::formes` (`tf-ops/src/renommer.rs`), que la table des règles remplit (`Table::formes`, `tf_assets::occupation`) ; l'opération le déclare par `Cout::pack`, et l'hôte passe la table. Jamais une table de formes écrite à la main : la moitié des formes du serveur n'existent pas en vanilla |
| Un piège rencontré | ici, en disant ce qu'il a COÛTÉ et comment on l'a mesuré |

## Pièges déjà rencontrés

Les pièges hérités d'`ExeWorldEdit` sont dans son propre `CLAUDE.md` — 44
entrées, à relire avant d'écrire l'équivalent Rust d'un module. Ceux-ci sont
propres à ce dépôt.

- **Dédoublonner une palette annule tout le gain de l'étage palette.** Sur du
  vrai terrain, une section qui contient de la pierre contient presque toujours
  de la terre : `//replace stone dirt` fusionne deux entrées, ce qui oblige à
  remapper les 4 096 indices. Mesuré : **9 216 sections sur 9 216** ont pris le
  chemin lent, et l'étage palette retombait au niveau de l'étage bloc (23,3 ms
  contre 26,8). Or Anvil **n'interdit pas** deux entrées identiques : le jeu lit
  `palette[indice]` et obtient un état valide dans les deux cas. En laissant le
  doublon, la longueur de la palette ne bouge pas, donc `bits` non plus, donc
  aucun indice n'est touché — **0,26 ms**. Le compactage se fait à l'écriture,
  jamais dans la boucle chaude.
  **Corollaire, et c'est la partie dangereuse :** chercher un état dans une
  palette avec un `position()` au lieu d'un filtre ferait rater la moitié d'un
  `//replace` suivant, sans la moindre erreur.
- **Un long NBT est BIG-endian.** Le lire en natif inverse silencieusement
  chaque indice de palette de la section : le build sort en bouillie et rien ne
  le signale.
- **Un parseur NBT généraliste est le goulot, pas la décompression.** Mesuré
  dans `we-engine` une fois le dépack de sections corrigé : NBT 35 %, dépack
  25 %, inflate 9 %. D'où un lecteur **ciblé** qui ne descend que dans
  `sections[].block_states` et enjambe le reste sans le matérialiser.
- **Un fil par chunk ne gagne rien — en JS.** La note d'`ExeWorldEdit` est
  exacte, mais sa cause est le `structuredClone` de l'arbre NBT, pas le calcul.
  En mémoire partagée la section redevient l'unité de travail naturelle.
- **Ré-encoder un chunk pour changer trois blocs détruit ce qu'on n'a pas
  compris.** `we-engine` garde la charge compressée d'un chunk NON modifié, donc
  son round-trip est lossless — mais dès qu'un chunk est modifié, il ré-émet
  tout son arbre NBT, et tout ce que `prismarine-nbt` a mal interprété est
  perdu. Ici un chunk modifié n'est pas ré-encodé : on note la PLAGE d'octets de
  chaque `block_states` (`tf_nbt::Span`) et on remplace uniquement celles qu'on
  a touchées. Heightmaps, structures, `neoforge:attachments` : le lecteur n'y
  touche pas, **donc il ne peut pas les abîmer**. Un test le prouve sur 256
  octets de données de mod et une chaîne en hangeul.
- **Une longueur NBT est un `i32` SIGNÉ.** La convertir en `usize` sans la
  borner transforme `-1` en 18 exaoctets, et la réservation tue le processus.
  Même chose dans l'autre sens : `i32::MAX` longs annoncés dans un fichier de
  quatre octets. On vérifie la place AVANT de réserver, jamais après.
- **Un débordement de pile n'est pas rattrapable en Rust.** Un `.mca` forgé
  avec 100 000 compounds imbriqués fait récurser le lecteur jusqu'à la mort du
  processus, sans message. D'où un plafond de profondeur explicite.
- **Le packing est une propriété du CHUNK, pas de la section.** Une section
  homogène n'a aucun tableau d'indices, donc rien à mesurer. Lui donner le
  packing moderne par défaut écrirait du 1.16+ dans un fichier 1.15 le jour où
  elle cesse d'être homogène — et c'est le seul cas que personne ne pense à
  tester. Les sections muettes héritent du packing qu'une section voisine a
  permis de mesurer ; quand aucune ne le permet, et seulement là, le
  `DataVersion` départage.
- **Le bit 0x80 de l'octet de compression n'est pas une compression.** Il
  signale une charge déportée en `c.X.Z.mcc`. Sans le masquer, `2 | 0x80` = 130
  se lit comme une compression inconnue et le chunk devient illisible.
- **Une palette ne peut pas dépasser 4096 entrées.** Une section n'a que 4096
  blocs, donc au plus 4096 états distincts y sont référencés — et le jeu ne lit
  pas au-delà de 12 bits par indice. Sans plafond, `bits_for(5000)` rendait
  13 bits et un fichier qu'aucun Minecraft ne relit ; au-delà de 16 bits, les
  indices sortaient tronqués à 65535 dans le `u16` du dépack. `repack` compacte
  quand il le faut, et **seulement** quand il le faut : compacter à chaque fois
  coûterait 103 ms par région pour rien.
- **`local_index` déborde sur l'axe voisin.** `local_index(16, 0, 0)` vaut 16,
  c'est-à-dire `(0, 0, 1)` : sans borne, `get` rendait le bloc de la case d'à
  côté. Un résultat parfaitement plausible, et faux. Toute lecture de bloc
  borne ses coordonnées.
- **Un tri sur une seule clé rend un résultat dépendant de l'ordre d'entrée.**
  `splice` triait sur le seul début de plage : une insertion en `p` et un
  remplacement commençant en `p` passaient ou rendaient `Overlap` selon lequel
  arrivait en premier dans le vecteur. Le tri porte sur `(début, longueur)`,
  donc les insertions passent avant — et deux appels au même ensemble
  d'éditions font la même chose.
- **Une recherche linéaire par BLOC est une boucle quadratique.** `count_of`
  faisait `hits.contains(v)` sur chaque bloc : O(palette × 4096), mesuré à
  340 µs pour une section à grosse palette. Une table indexée sur la palette,
  construite une fois, ramène ça à O(palette + 4096). Même famille que le
  `findIndex` de `we-engine`, sous une autre forme.
- **Une couture qu'on ne pose pas au départ devient une refonte.** Le journal
  d'annulation a failli être conçu comme « des instantanés de section
  compressés ». Correct pour les blocs, et impossible à étendre à ce qu'un
  greffon pose — donc une refonte de toute la pile d'undo, et de tout ce qui
  l'utilise. Coût de la version typée dès le départ : quelques heures.
- **Ce qui est ancré dans le monde doit suivre les blocs qui le portent.** Un
  PNJ posé à (120, 64, −300) bouge si l'utilisateur translate la région. C'est
  le même piège que `we-engine` a payé sur les block entities — « un build
  pivoté abandonne ses coffres » — et il reviendra à chaque nouveau type de
  donnée ancrée.
- **Une optimisation non vérifiée est une corruption silencieuse.** Ici elle
  tombe sur la sauvegarde d'un utilisateur. Toute stratégie rapide se compare
  au résultat de la stratégie lente sur le même monde, et le compte doit être
  exact au bloc près — pas « du même ordre ».
- **Une plage de réécriture trop large coûte autant que le journal.**
  `block_states` (1.18+) était relevé comme UN bloc : changer un nom de palette
  traînait les 4 096 indices derrière lui. Mesuré sur une région pleine,
  30 799 872 octets réécrits pour un `//replace` qui ne touche que des noms.
  Les plages sont séparées, et chaque édition est RESSERRÉE sur ce qui diffère
  vraiment (`trim_edit`) : **175 104 octets**, × 176. Le suffixe commun se
  compare depuis la FIN des deux tampons, donc il tient même quand le nouveau
  nom est plus court et décale tout ce qui suit. L'enjeu n'est pas le splice,
  qui recopie de toute façon : c'est l'annulation, qui stocke les octets des
  deux sens.
- **Un drapeau de propreté finit par mentir ; des octets, non.** `section_edits`
  compare ce qu'il va écrire à ce qui est DÉJÀ là. Une opération qui ne change
  rien ne salit donc aucun chunk — et ne remplit pas le journal d'entrées
  vides.
- **Une section 1.18+ qui redevient homogène doit PERDRE son `data`.** Le jeu
  n'en écrit pas pour une palette d'une entrée, et en laisser un de la mauvaise
  longueur casse le chargement du chunk. C'est pour ça que la plage relevée est
  celle du CHAMP entier et pas de sa seule charge.
- **Le sens « refaire » ne se déduit pas du sens « annuler ».** Le reconstruire
  après coup demanderait les octets d'après, qui ont justement disparu. Le
  journal stocke les deux — ce qui n'est bon marché que parce que les éditions
  sont resserrées.
- **Un journal réécrit à chaque action perd tout à la première coupure.** Le
  fichier est en AJOUT SEUL : annuler, refaire, abandonner une branche
  n'écrivent que quelques octets à la fin. Un enregistrement coupé en plein vol
  est repéré par sa longueur et son empreinte, et la lecture s'arrête là —
  perdre la dernière action vaut mieux que perdre l'historique.
- **Une fixture fausse dans le sens prudent reste fausse.** Le premier
  échantillon du catalogue forçait les blocs les plus lourds en tête : 7,58
  cuboïdes en moyenne contre 3,58 dans le codex. Un bench deux fois plus
  pessimiste que la cible ne protège de rien — il fait rejeter une optimisation
  qui suffisait. Et le pire cas (82 cuboïdes, un sur 1 121) mérite sa propre
  mesure au lieu de peser sur toutes les autres.
- **Sauter les `multipart` fausse le recensement d'un pack.** Un tiers des
  blocs Minefield déclarent leurs modèles en `multipart`, et le nom du modèle
  n'est pas celui du bloc (`ladder_dark_oak` pour `dark_oak_ladder`). En
  n'ouvrant que `models/` sur les seules `variants`, 353 blocs sur 1 678
  restaient non résolus — et la part de blocs-modèles sortait à 50 % au lieu de
  66,8 %. Un recensement qui laisse 21 % de trous ne dit rien.
- **Un mailleur qui paie le VOLUME au lieu de la SORTIE.** La passe gloutonne
  examinait ses 24 576 cases de masque par section quel que soit le contenu :
  mesuré au banc, une section **entièrement pleine** — six quads en sortie —
  coûtait 94 µs, et sur une salle décorée la gloutonne prenait 68 % du temps en
  produisant 10 % des quads. Même famille que le `warmup(extent)`
  d'`ExeWorldEdit`. L'opacité tient par RANGÉES de dix-huit cases dans un
  `u32`, « opaque et voisin transparent » est `rangee & !(rangee << 1)`, et on
  ne visite que les bits posés. × 1,8 sur la chaîne complète.
- **Une rangée qui TRAVERSE les tranches ne se recalcule pas par tranche.** Sur
  l'axe X, une rangée court le long de la profondeur : la recalculer dans la
  boucle des tranches la refaisait seize fois, et annulait tout le gain sur
  deux faces sur six.
- **Un masque reblanchi par tranche coûte ce qu'on vient d'économiser.** La
  fusion remet à zéro chaque case qu'elle consomme, et elle les consomme
  toutes : le masque ressort propre. Le nettoyer quand même, c'était 24 576
  écritures par section. Un `debug_assert` fige la propriété — une marque
  oubliée produirait un quad fantôme à la mauvaise profondeur.
- **La passe de modèles ne doit pas produire de géométrie.** 349 k
  blocs-modèles produisaient 5,8 M de quads, neuf dixièmes du maillage — alors
  que ces quads sont la MÊME géométrie répétée : deux dalles de chêne côte à
  côte n'ont pas deux modèles, elles ont deux positions. Une POSE fait huit
  octets, le modèle vit une fois dans un tampon indexé par l'état. Mesuré :
  93 Mo de quads remplacés par 2,8 Mo de poses. Contrepartie : le masquage des
  faces se déplace dans le shader, puisqu'il n'y a plus de faces à supprimer
  ici.
- **Un cuboïde en seizièmes ENTIERS re-quantifie le pack.** Mesuré sur les
  125 382 coordonnées de modèle du serveur : **17,2 % ne sont pas entières** —
  surtout des demis, mais aussi des dixièmes (`.6`, `.2`, `.4`) qu'aucune
  fraction binaire ne représente. Les arrondir déplacerait un cinquième de la
  géométrie, et une chaise sortirait de travers. Les cuboïdes et les quads sont
  en flottants ; ceux de la passe gloutonne tombent sur des multiples de 16,
  donc exacts et comparables sans tolérance.
- **`uv` absent n'est pas `[0,0,0,0]`, et ce n'est pas un cas limite.** Mesuré :
  **26 à 32 % des faces** du pack n'en déclarent pas. Les uv se DÉDUISENT des
  bornes du cuboïde — c'est ce qui fait qu'une dalle montre la moitié basse de
  sa texture au lieu de la texture entière écrasée sur huit seizièmes.
- **`cull` ne porte que les faces qui déclarent `cullface`**, pas toutes celles
  qui sont à ras. Une dalle a son dessus à ras et sans `cullface` : un bloc
  posé dessus ne doit pas le faire disparaître.
- **Une variable de texture renvoie souvent à une autre.** `#top` → `#all` →
  `block/stone`. Sans suivre la chaîne, la face porte le nom d'une variable et
  aucune texture n'est trouvée. Et une variable qu'on ne résout pas RESTE
  nommée : la remplacer par du vide ferait dire « texture absente : » sans
  nommer la fautive.
- **Un modèle nomme son parent, et un pack vient du disque d'un utilisateur.**
  `../../../etc/passwd` est un nom de parent bien formé, et `a` parent de `b`
  parent de `a` boucle jusqu'à la mort du processus. Les deux sont refusés.
- **Un atlas est un TABLEAU de textures, pas une planche.** Le maillage est
  glouton : un quad couvre plusieurs blocs et sa texture doit se répéter. Sur
  une planche, `fract` sort de la tuile et mord sur la voisine — la frange
  classique de la mauvaise texture au bord des faces. Une couche par tuile et
  la répétition ne peut pas en sortir. Rien à border, rien à rogner.
- **Un pack n'est pas uniformément en 16 × 16.** Mesuré : 92,7 % le sont, et
  il y a du 32 × 32 dans le même pack. Un tableau n'a qu'une taille de couche :
  on prend la PLUS GRANDE et on agrandit les petites au plus proche voisin —
  réduire perdrait la moitié des pixels, et une interpolation ferait baver
  chaque bord de bloc. Avec un plafond : un pack HD en 512 donnerait 3,7 Go.
- **242 textures du pack sont des bandes d'animation**, jusqu'à 32 images
  empilées. Les prendre pour une image unique écraserait trente-deux vues du
  feu sur une face. Le codex ne contient aucun `.mcmeta` : le nombre d'images
  se déduit de la géométrie (`hauteur / largeur`), ce que fait aussi le jeu
  quand le mcmeta ne dit rien.
- **Cinq types de PNG cohabitent dans un pack** — RGBA, palette, RGB, gris, et
  du 4 bits. Ne lire que le RGBA laisserait 1 010 textures sur 3 556 au bord de
  la route.
- **« Une texture transparente quelque part » ne rend pas un bloc translucide.**
  Ça classait 864 blocs sur 2 560, dont `grass_block` — sa couche d'herbe est
  transparente sur les côtés, et tout le terrain serait devenu non opaque.
  C'est le piège de `grass_block` repris sous une autre forme. Seules comptent
  les faces du cuboïde qui REMPLIT la case, et seulement celles à ras du bord :
  116 blocs, ce qui est le bon ordre (feuilles, verre teinté, cactus, glace).
- **Deux implémentations d'une même règle divergent — troisième fois.** La
  table de `tf-bench` était produite par un script Python qui rejouait le
  classement de son côté : **16 désaccords sur 220 blocs**. Elle est maintenant
  ENGENDRÉE par `tf-assets`, le même code que l'application.
- **Un pixel totalement transparent n'a pas de couleur.** L'inclure dans la
  moyenne d'une tuile la tirerait vers le noir d'un fond qu'on ne voit jamais,
  et le facteur de teinte serait faux pour toutes les plantes.
- **Sans mipmaps, tout build vu de loin est du BRUIT.** Une texture de 16 × 16
  écrasée dans dix pixels d'écran échantillonne un pixel sur deux : à la
  première capture, un mur de pierre ressemblait à de la neige. Et la moyenne
  d'un mip se pondère par l'ALPHA — une feuille a des pixels transparents de
  couleur arbitraire, en général noire, et les moyenner à poids égal borde
  chaque feuille de noir à mesure qu'on s'éloigne.
- **Un tableau de textures est plafonné à 2 048 couches**, sur la carte comme
  sur le pilote logiciel. Le pack du serveur en cite 2 207 : charger tout le
  catalogue dépasse la limite ET paie des textures qu'aucun bloc de la scène
  n'emploie. On ne monte que celles des blocs PRÉSENTS.
- **Ne pas trier les faces par orientation.** Le mailleur n'émet que des faces
  visibles et ne garantit pas leur sens de rotation : activer le culling par
  orientation en ferait disparaître la moitié, et c'est le genre de défaut
  qu'on met des heures à voir.
- **Une copie GPU exige des lignes alignées sur 256 octets.** L'ignorer rend
  une image décalée d'un peu plus à chaque ligne — une image en escalier,
  parfaitement plausible et fausse.
- **La profondeur de wgpu va de 0 à 1, pas de −1 à 1.** Se tromper de
  convention met TOUT derrière le plan proche : image noire, aucune erreur.
- **Une section d'air coûte 17 µs au mailleur, et il ne peut rien y faire.**
  De l'air et des plantes sont indiscernables du point de vue de l'opacité.
  C'est l'APPELANT qui le sait gratuitement — sa palette a une entrée, et c'est
  de l'air. Sur un monde plein de ciel, c'est le poste principal.
- **Le discriminant d'un `enum` n'est pas un format de fichier.** Insérer une
  variante décalerait tout ce qui est déjà sur le disque d'un utilisateur, et
  ses annulations viseraient le mauvais dossier. `Folder::code()` est la
  correspondance stable, écrite à la main.
- **Une règle de rotation est une permutation d'ÉTATS, pas de propriétés.**
  C'est la mesure qui l'a imposé, et le contre-exemple n'est pas exotique :
  sur les escaliers du serveur, `shape=outer` (un ajout Minefield, une seule
  écriture par coin) exige `facing: east → south` sous miroir est-ouest,
  pendant que l'escalier DROIT exige `east → west`. Les deux sont
  géométriquement JUSTES ; aucune permutation de `facing` ne fait les deux.
  393 blocs concernés, toute la famille des escaliers. La forme par propriété
  reste — comme REPLI pour un état que le pack ne déclare pas — et elle DIT ce
  qu'elle ne peut pas porter (`Manque::NonDecomposable`) au lieu de se taire.
- **Deux modèles qui décrivent le même solide ne le découpent pas pareil.**
  `oak_stairs_inner` réfléchi est exactement `oak_stairs_inner` tourné — même
  solide, boîtes différentes. Comparer les listes de cuboïdes répondait
  « formes différentes », la route géométrique ne trouvait RIEN pour les
  escaliers en coin, et le miroir retombait sur la route des angles, qui rend
  l'escalier TOURNÉ. On découpe sur la grille induite, on refusionne dans un
  ordre fixe, et la comparaison porte sur le SOLIDE. Corollaire : les boîtes
  PLATES (une fleur en croix) n'occupent aucune cellule — sans mise à part,
  elles disparaîtraient.
- **Une preuve qui envoie un état sur lui-même ne prouve rien.** Une forme
  symétrique réfléchie se ressemble, et n'a donc rien à dire sur un `facing`
  qui veut dire plus que le dessin : `minecraft:bell` en
  `attachment=double_wall` est symétrique est-ouest, concluait « east → east »,
  et contredisait le « east → west » des trois autres attaches. L'immobilité
  n'est pas jetée, elle est RELÉGUÉE — et ne se juge qu'après les
  déplacements, sinon une trappe fermée (immobile sous toute rotation)
  contredit le `facing` que la trappe ouverte vient de donner.
- **Partager un angle ne rend pas l'angle faux.** J'avais gardé « la source
  doit être seule sur sa géométrie », pour écarter la trappe fermée. Mais sur
  le pack du serveur une trappe OUVERTE partage son (modèle, angle) entre
  `half=bottom` et `half=top`, un escalier entre trois états : la garde coupait
  donc la route des angles — la seule exacte — sur tous les escaliers, trappes,
  portes et portillons. 35 blocs Minefield retombaient sur une règle IDENTITÉ
  **silencieuse**, comptée comme une réussite. Partager un angle veut seulement
  dire que plusieurs états ont cette orientation ; c'est au départage de
  choisir lequel.
- **L'identité n'est pas toujours un aveu d'ignorance.** Une bougie a `candles`
  et `lit`, pas un champ qui oriente : aucune rotation de sa forme n'est
  déclarée nulle part, et pourtant refuser rendrait `//rotate` inutilisable sur
  tout un mur décoré. L'identité est la seule fonction TOTALE sur cet espace
  d'états, et c'est ce que fait le jeu. **Mais** dès qu'un modèle est déclaré à
  DEUX angles, `y` porte du sens et l'angle manquant est un vrai trou —
  `minecraft:snow` n'a de formes qu'au nord et au sud. La différence entre les
  deux est le seul contrôle qui sache dire « cette rotation n'existe pas » :
  les angles déclarés doivent être CLOS par la transformation.
- **L'injectivité se construit, elle ne se vérifie pas.** Tous les candidats
  d'un état rendent le MÊME solide — ils sont sa classe d'arrivée, et le pack
  ne dit rien de plus. N'importe quelle bijection entre les deux classes est
  donc visuellement juste : on honore les preuves, puis on complète sur ce qui
  reste LIBRE. Vérifier après coup laissait deux escaliers en coin tomber sur
  le même état, et la moitié du mur disparaissait à l'annulation.
- **Les deux miroirs ne sont pas indépendants.** `z → −z` est `x → −x` suivi
  d'un demi-tour. Dérivés séparément, ils divergeaient là où le pack est
  asymétrique : mesuré, 97,0 % contre 84,5 % sur exactement les mêmes blocs. On
  en dérive UN et on compose l'autre — même principe que `rot180`/`rot270`,
  construites à partir de `rot90`.
- **Un manque réparé par composition n'est pas un manque.** Les manques
  s'accumulent par bloc et ne sont publiés qu'à la fin, quand on sait ce que la
  composition a rattrapé. Annoncer un trou qui n'existe plus est aussi trompeur
  que d'en taire un vrai — et noie les 78 vrais dans 471 lignes.
- **Les lois du groupe ne savent pas voir une règle FAUSSE.** Elles disent
  qu'une règle est cohérente avec elle-même : une règle qui tournerait tout
  d'un quart de trop les passerait toutes, et zéro faute sur 33 844 états ne
  prouvait donc rien. Le contrôle qui décide compare le SOLIDE de l'état
  d'arrivée à celui de la source transformée — il a trouvé **3 431 couples
  faux sur 132 380** pendant que les lois du groupe étaient au vert. Toute
  règle dérivée a besoin d'un contrôle qui ne relit pas le raisonnement qui
  l'a produite.
- **La géométrie ARBITRE, les angles départagent.** L'arithmétique d'angles
  suppose que la transformation du monde se ramène à un décalage de `y` :
  vrai pour une rotation, vrai d'un miroir seulement si le modèle est
  lui-même symétrique. Sur un escalier en coin elle désigne l'escalier TOURNÉ
  au lieu du réfléchi — et comme la géométrie d'un coin est ambiguë (deux
  écritures pour le même dessin), le repli sur les angles avait le dernier
  mot. C'étaient tous les escaliers en coin et toutes les portes ouvertes du
  pack. On ne garde des angles que ce qui a la bonne forme ; quand le pack ne
  déclare la forme transformée NULLE PART, les angles redeviennent seuls
  juges — et le résultat est annoncé comme approché.
- **« Approché » et « faux » ne sont pas la même chose, et doivent se
  distinguer.** Une bougie n'a aucun champ qui oriente : elle ne tournera pas,
  et c'est une limite du bloc. Un escalier qui rend sa version tournée au lieu
  de la réfléchie, c'est un bug. Les deux se lisent pareil sur une capture
  d'écran. `Manque::FormeApprochee` nomme le premier, un `debug_assert` refuse
  le second — et un test exige que le compte annoncé soit EXACTEMENT celui que
  le contrôle indépendant trouve, ni plus ni moins.
- **Dépacker APRÈS avoir pris la palette écrase la section entière.** `unpack`
  consulte la palette pour savoir si la section est homogène. Lui retirer la
  palette d'abord la faisait répondre « homogène », donc rendre 4 096 zéros,
  donc réécrire toute la section avec sa première entrée. Un mur entier changé
  de bloc, sans la moindre erreur — attrapé dès la première exécution par le
  croisement avec le chemin lent, et par rien d'autre. C'est très exactement
  l'invariant « toute stratégie rapide se compare au résultat de la stratégie
  lente », et il a payé son écriture le jour même.
- **Compter les blocs modifiés coûte 31 × l'opération.** À l'étage palette,
  c'est le parcours qu'on vient d'éviter : 1,35 ms sans, 50,1 ms avec, sur une
  région pleine. Le comptage exact est donc une OPTION, jamais un service rendu
  d'office — et un rapport qui rend `None` est plus honnête qu'un chiffre qui a
  coûté trente fois le travail.
- **Une sélection bordée d'un bloc coûtait × 21.** Décalée d'un seul bloc, elle
  faisait tomber 2 892 sections sur 24 576 à l'étage bloc : 1,35 ms devenaient
  28,9. Et une sélection d'utilisateur ne s'aligne presque jamais sur 16.
  Réglé en deux temps, mesurés chacun (`cargo bench -p tf-ops --bench
  etages`) : le pack par largeur (voir plus bas), 26,0 → 18,2 ms ; puis
  l'étage COMPLÉMENT, **7,7 ms** — 1 196 sections y passent, aucune ne
  reste à l'étage bloc. Sur la chaîne complète (`--bench edition`), la
  sélection bordée coûte 95,4 ms et l'alignée 95,3 : la différence a
  disparu dans la compression.
- **Un tirage par bloc se fait dévorer par sa plomberie.** 18,6 ns par bloc
  contre 2,4 pour la même boucle sans tirage. La somme des poids se recalculait
  à CHAQUE bloc et le modulo était une division 64 bits, qui ne se pipeline
  pas ; et hacher chaque axe avec une avalanche complète coûtait trois fois ce
  qu'il fallait. Tirage compilé hors boucle, `(h × total) >> 64` au lieu du
  modulo, une seule avalanche : **−35 %**.
- **Un hachage bon marché se vérifie par PLAN, pas par moyenne.** Une
  proportion globale juste à 50 % ne prouve rien : le défaut qui se voit à
  l'écran est une tranche entière à 0 % ou 100 %, et une corrélation entre
  cases voisines. On vérifie donc chaque tranche de chaque axe, les quatre
  décalages de voisinage, et les bits BAS autant que les hauts — le tirage
  prend les hauts, un test naïf prendrait les bas, et l'un passerait pendant
  que l'autre montre un damier.
- **Un `StateId` n'a de sens que relativement à SON interner.** Deux lectures
  indépendantes du même monde numérotent dans l'ordre où elles rencontrent les
  états : si un seul chunk diffère, TOUTE la numérotation des chunks suivants
  se décale. Comparer les identifiants de deux lectures, c'est comparer deux
  systèmes de coordonnées — mesuré, toutes les valeurs décalées de 1, et une
  heure perdue à chercher un bug qui n'existait pas. Ce qui traverse deux
  lectures se compare par NOM, ou passe par une table partagée.
- **La jonction est l'endroit le plus dangereux, et elle se teste à part.**
  Le plan, le splice, le journal et la copie de travail sont justes chacun de
  son côté ; ça ne dit rien de leur raccord. `tf-ops/tests/edition.rs` vérifie
  ce que personne d'autre ne peut : la source reste intacte, un chunk hors
  sélection n'est pas touché, annuler rend le monde d'avant et refaire celui
  d'après — sur le CONTENU, pas sur un compte.
- **Filtrer APRÈS avoir itéré rend quadratique.** `appliquer_region` parcourait
  tous les chunks de la SÉLECTION puis jetait ceux des autres régions : une
  sélection de dix régions sur dix en contient 102 400, filtrés cent fois, soit
  dix millions d'itérations pour cent mille chunks utiles. Sur un monde
  Minefield une sélection peut faire des milliers de régions. Ça ne se voit sur
  aucune fixture — toutes tiennent dans une région — et ça rend l'outil
  inutilisable chez l'utilisateur. On COUPE la plage avant d'itérer.
- **Un indice hors palette tue le processus.** `bits` se DÉDUIT de la longueur
  de palette : deux entrées se lisent sur quatre bits, donc seize valeurs sont
  représentables pour deux valides. Un `.mca` corrompu, tronqué ou forgé en
  porte, et `palette[indice]` panique — sur la sauvegarde de quelqu'un.
  Trouvé à TROIS endroits : l'étage bloc des opérations, le compactage de
  palette, et le mailleur (celui-là tuait l'application à l'AFFICHAGE, avant
  même que l'utilisateur ait touché à quoi que ce soit). La règle : on ne
  touche pas à ce qu'on ne comprend pas — la case reste telle quelle et
  ressort à l'identique, ou vaut de l'air pour le mailleur. Coût mesuré de la
  vérification : +3,4 % sur le seul chemin qui la fait par bloc.
- **Le piège n° 1 s'est presque refermé une deuxième fois.** J'allais
  paralléliser le CALCUL d'une opération — les trois étages, 1,35 ms sur une
  région pleine. Découpée phase par phase, la chaîne complète dit : 541 ms de
  RECOMPRESSION sur 800, 89 de décompression, 65 d'application, 37 de décodage,
  5 de recollement. Le calcul qu'on avait soigneusement optimisé pèse **0,17 %**.
  Découper une chaîne AVANT de choisir quoi accélérer n'est pas une précaution,
  c'est la seule façon de ne pas travailler pour rien.
- **Le niveau de compression est un réglage, pas une constante par défaut.**
  Mesuré sur une région pleine : niveau 6 (le défaut de `flate2`) 550 ms pour
  5,0 Mo, niveau 2 **230 ms pour 5,6 Mo**, niveau 9 **4 371 ms** pour 4,7 Mo —
  huit fois plus lent pour 6 % de gain. La copie de travail se réécrit à chaque
  opération pendant que l'utilisateur attend ; elle s'optimise pour le TEMPS,
  comme le cache d'aperçu d'`ExeWorldEdit`. La contrepartie est réelle et tient
  dans une constante, `NIVEAU_STAGING` — passée au niveau 1 après l'audit de
  2027, par choix de l'utilisateur : la recompression deux fois plus rapide,
  pour des chunks réécrits 36 % plus lourds que niveau 2.
- **Un résultat qui dépend du nombre de cœurs est un bug silencieux.** Deux
  utilisateurs obtiendraient deux mondes différents de la même opération, et un
  journal qui ne défait pas ce qu'il croit défaire. Ce qui rend la propriété
  vraie n'est pas la chance : le tirage se hache sur la POSITION, et le
  `collect()` de rayon garde l'ordre d'entrée. Les deux chemins sont croisés
  sur l'EMPREINTE du fichier produit — un test seul ne peut pas le faire, le
  choix se fait à la compilation.
- **Un pack ne décrit pas seize escaliers : il en décrit UN et le TOURNE.** La
  rotation vit sur la VARIANTE (`"x": 90, "y": 270`), pas sur le modèle, et
  elle n'était appliquée nulle part au rendu : tous les escaliers d'un build
  sortaient tournés vers l'est, toutes les échelles plaquées au nord. Aucune
  erreur à l'écran — ça se lit « le rendu est bizarre » et ça ne désigne pas la
  cause. Pire, la règle vivait en DOUBLE (ici pour le rendu, dans `tf-blocks`
  pour la dérivation) et les deux copies avaient divergé sur le sens de X :
  quatrième fois que ce piège se referme. Corollaire : **le sens d'une rotation
  s'ANCRE, il ne se lit pas dans un commentaire.** `mushroom_stem` déclare six
  rotations et NOMME la face visée par chacune — six rotations, six faces
  distinctes, le sens est forcé.
- **Un seul monde réel ne tranche rien non plus.** Le premier relevé donnait
  1,54 cuboïde par bloc-modèle contre 3,58 attendus, sur 42 chunks — trop peu
  pour corriger quoi que ce soit, et le dire était la seule réponse honnête. Il
  a fallu un SECOND monde, sans rien de commun avec le premier (vanilla contre
  Minefield, une ville dense contre un plot plat, 5 120 chunks contre 42) pour
  que **1,75** confirme **1,54**. Deux mesures qui se ressemblent en disent plus
  que l'une des deux, et une seule mesure n'est qu'une anecdote mieux habillée.
  Corollaire : la fixture n'a PAS été recalibrée pour autant — lui inventer une
  distribution de placement qu'on n'a mesurée que sur du vanilla la rendrait
  fausse sans qu'on sache dans quel sens. Le dimensionnement absolu vient des
  vrais mondes ; le bench reste un instrument de COMPARAISON, où un pessimisme
  uniforme ne trompe sur rien.
- **Une fixture ne peut trouver que ce qu'on savait déjà.** Tout ce que le dépôt
  affirmait venait de fixtures qu'on avait écrites soi-même : le décodeur et
  l'encodeur ne s'étaient jamais mesurés qu'à eux-mêmes. Le premier relevé d'une
  VRAIE save a sorti la rotation manquante en une ligne — `mushroom_stem`, un
  bloc plein du jeu, en tête d'un classement de blocs-MODÈLES. Et il a corrigé
  le chiffre qui dimensionne la passe de modèles : **1,54 cuboïde par
  bloc-modèle posé contre 3,58 attendus**, parce que l'échantillon est stratifié
  sur ce qu'un pack CONTIENT alors qu'un constructeur pose des dalles et des
  escaliers, jamais le sac de friandises à 82 cuboïdes. *La distribution de ce
  qui existe n'est pas celle de ce qu'on pose* — même erreur que le premier
  tirage du catalogue, survivant au niveau suivant (`docs/fixtures.md`).
- **Un `vec3<f32>` s'aligne sur SEIZE octets en WGSL, pas sur quatre.** Une
  structure Rust en `[f32; 3]` mise en face décale tout ce qui suit d'un champ
  sur deux, et le shader lit des bornes prises au hasard dans la table voisine.
  Mesuré : des traînées qui filent à l'infini depuis le build, et **aucune
  erreur de validation** — les deux côtés sont valides séparément, c'est leur
  RACCORD qui est faux. Tout ce qui traverse la frontière est en `vec4`, ce qui
  rend la correspondance LISIBLE au lieu de la faire reposer sur des règles de
  bourrage ; un test fige les tailles et les décalages.
- **Une teinte de bloc se rate de deux façons, et il faut éviter les deux.**
  Les textures teintées du jeu sont GRISES (`grass_block_top.png` vaut 147) :
  c'est le jeu qui les multiplie par une couleur de biome, ce que la face
  signale avec `tintindex`. En l'ignorant, tout le sol sort blanchâtre.
  Ensuite : **(a)** compenser le gris de la tuile pour retrouver la couleur de
  biome pleine fait monter le canal vert à 1,286, donc écrêter à 1 — une teinte
  ne peut qu'assombrir — pendant que le rouge passe à 0,987 sans être touché :
  le vert perd son avance et le sol sort OLIVE, (145, 147, 89). Un écrêtage par
  canal ne conserve pas une teinte, il la déplace. **(b)** une couleur de biome
  est en sRGB et le mélange se fait en LINÉAIRE (`Rgba8UnormSrgb` des deux
  bouts) : passée telle quelle elle délave, (113, 128, 90). Les deux ont du
  vert en tête ; seul le rapport au ROUGE les sépare. La règle est celle du
  jeu, `texel × teinte`, la teinte convertie en linéaire — mesuré (82, 109, 48)
  contre (84, 109, 51) dans le jeu.
- **Une absence ne se voit pas.** Les blocs-modèles étaient maillés, comptés,
  affichés dans le rapport — et jamais dessinés. Sur la première capture d'une
  vraie save, 3 957 blocs manquaient sans que rien ne le dise : une image
  incomplète reste une image plausible. C'est le pendant visuel de
  « déclaré, branché, testé — et inatteignable », et ça demande le même
  remède : un test qui exige la présence, pas un coup d'œil.
- **Optimiser la passe qu'on vient d'optimiser.** La pose a ramené les
  blocs-modèles de 1 552 Mo à 39 sur une région bâtie — et la mesure suivante a
  désigné la passe GLOUTONNE, restée à 132 Mo, soit trois fois plus. Un quad
  tombe toujours sur un bord de bloc et tient dans sa section : cinq bits par
  axe, quatre par dimension, trois pour la face — 26 bits, et l'instance passe
  de 32 octets à 16. On ne devine pas où est le poids, même juste après l'avoir
  déplacé soi-même. Corollaire : un empaquetage se vérifie par l'IMAGE — la
  capture d'un vrai build doit être identique octet pour octet, parce qu'une
  troncature d'un bloc ne plante rien, elle déplace un mur.
- **Une fonction de chemin qui ignore ce qu'on lui demande.** `Catalogue`
  passait au résolveur de modèles une fonction rendant TOUJOURS le chemin de la
  racine, quel que soit le maillon de la chaîne. Chercher le parent à l'adresse
  de l'enfant relit le même fichier : la chaîne se referme sur elle-même et
  tout se solde en `Boucle`. Résultat, **zéro modèle résolu sur un vrai
  `.jar`** — où chaque bloc vanilla descend de `block/cube_all` puis
  `block/cube`. Invisible sur le codex, dont les modèles sont APLATIS, donc
  invisible sur TOUT ce que le dépôt mesurait : il a fallu monter une fausse
  installation de launcher pour le voir. Deuxième fois de la séance qu'un
  format réel sort un défaut qu'aucune fixture ne pouvait montrer.
- **Un lecteur de ZIP se fie au répertoire CENTRAL, pas aux en-têtes locaux.**
  Un en-tête local peut annoncer des tailles nulles et renvoyer à un
  descripteur placé APRÈS les données, qu'on ne saurait pas trouver. Mais il
  porte ses PROPRES longueurs de nom et de champ supplémentaire, qui peuvent
  différer de celles du répertoire : prendre celles du répertoire décale la
  lecture de quelques octets, ce qui donne une charge illisible et aucune
  explication. Les deux tables servent, chacune à ce qu'elle décrit.
- **Toucher une section qu'on n'a pas changée la fait RÉÉCRIRE.** Annoncer
  l'étage bloc la fait passer par `section_edits`, qui la ré-encode pour la
  comparer — et le ré-encodage ne reproduit pas toujours les octets d'origine :
  une propriété d'état que le jeu écrit dans un autre ordre ressort
  normalisée. Mesuré sur un vrai monde 1.20, reposer un extrait à sa propre
  place produisait **six correctifs de journal pour zéro changement**, et le
  collage prenait 19 ms au lieu de 5. Une opération qui n'écrit rien doit
  rendre `Etage::Rien`, pas « bloc, zéro case ». Aucune fixture ne pouvait le
  montrer : elle écrit ses propriétés dans l'ordre où le décodeur les relit.
- **Le contenu d'un coffre n'est pas dans la grille de blocs.** C'est une liste
  à part du chunk, dont chaque entrée porte ses propres coordonnées MONDE. Rien
  ne la fait suivre les blocs toute seule et le format ne signale aucune
  incohérence : un build pivoté sort vide, et on l'apprend en ouvrant un
  coffre. L'entrée voyage donc par ses OCTETS, et on ne réécrit que les douze
  qui portent `x`, `y` et `z` — à une position que le balayage a relevée. Rien
  n'est ré-encodé, donc les données d'un mod dans un coffre ne peuvent pas être
  abîmées : c'est la propriété du splice, appliquée un cran plus bas.
- **Le RETRAIT d'une entité se déduit de sa CASE, jamais de la boîte de
  l'opération.** `Rapport::bornes` est une borne SUPÉRIEURE honnête : s'en
  servir pour décider quel coffre effacer détruirait celui qu'un `//replace` a
  seulement survolé. Le critère exact est « la case a-t-elle changé d'état ? »,
  et il ne coûte rien — on relève l'état des cases habitées avant l'opération,
  on le recompare après, et un chunk sans coffre ne paie pas un octet. Il vaut
  aussi pour toute opération future, ce qu'une règle écrite dans chaque
  opération ne ferait pas : c'est la JONCTION qui le fait, une fois.
- **Une entité posée doit prendre la place EXACTE de celle qu'elle remplace.**
  Ajoutée à la fin, elle réordonne la liste : mêmes entrées, autres octets,
  donc un correctif de journal pour zéro changement. Troisième forme du même
  piège, après le `position()` sur une palette dédoublonnée et l'étage bloc
  annoncé pour rien.
- **Une fixture dont deux ordres coïncident ne prouve pas qu'ils sont
  distincts.** Les coffres de la fixture avaient des `y` CROISSANTS : l'ordre
  du fichier était donc déjà l'ordre YZX, et la faute ci-dessus ne faisait
  rougir aucun test. Trouvée par MUTATION — casser la pièce et exiger qu'un
  test tombe — pas par relecture. Un test vert ne dit rien tant qu'on n'a pas
  vu ce qui le fait rougir. Les `y` décroissent maintenant, et c'est écrit à
  côté de la constante.
- **Une forme n'est pas un masque, et le confondre coûterait tout.** Un masque
  est un prédicat sur l'ÉTAT, donc il s'évalue une fois par ENTRÉE de palette ;
  une forme est un prédicat sur la POSITION, donc elle s'évaluerait 4 096 fois
  par section. Mettre une sphère dans `Masque` ferait retomber `//replace` à
  l'étage bloc. Une forme a son propre chemin rapide, sur l'autre axe : elle
  répond par SECTION (`Dedans` / `Dehors` / `Partielle`) avant de répondre par
  case, et le cœur d'une sphère garde donc l'étage palette.
- **Un verdict par section se croise aux 4 096 cases, jamais relu.** Un
  « Dedans » faux écrit hors de la forme, un « Dehors » faux y laisse un trou,
  et ni l'un ni l'autre ne se voit sur une capture d'écran. Mesuré par
  mutation : juger l'appartenance d'un ellipsoïde sur le point le plus PROCHE
  au lieu du plus LOIN passe tous les tests de `contient` et corrompt le
  résultat.
- **« La section est dans la forme pleine » n'implique pas « elle est dans le
  trou ».** Première écriture du test de coque : j'affirmais que toute section
  entièrement dans la sphère extérieure devait être écartée par la coque.
  Faux — une telle section peut chevaucher la paroi, et `Partielle` y est la
  bonne réponse. La propriété juste se dit avec le TROU, reconstruit
  indépendamment par les constructeurs publics : si la règle de
  rétrécissement change d'un côté seulement, le test le dit.
- **Un rayon nul divise par zéro, et `NaN` est faux dans les DEUX sens.**
  `0 / 0` propagé dans `<= 1.0` rend `false`, et dans `> 1.0` aussi : la forme
  serait à la fois vide et pleine selon le chemin. Un rayon nul n'accepte que
  le centre exact, et c'est écrit explicitement.
- **Une clé de fusion porte la VALEUR, jamais l'index qui la désigne.** Pour
  que la teinte de biome soit exacte, le biome entre dans la clé du mailleur
  glouton : deux cases de biomes différents ne fusionnent plus. J'y ai d'abord
  mis la CELLULE (le rang 0..63 qui porte le biome) — elle change à la même
  frontière, donc elle paraît équivalente. Elle est fausse : deux cellules
  VOISINES du même biome ont deux rangs différents, donc deux clés, donc plus
  aucune fusion au-delà de quatre blocs. Mesuré en écrivant la faute : une
  face de section pleine sortait en **64 quads de 4 × 4 au lieu d'un seul**,
  sur un terrain d'un seul biome. Le rendu en était juste ; le maillage,
  seize fois trop cher — et rien à l'écran ne l'aurait dit.
- **Le biome ne rejoint la clé que pour les états TEINTÉS.** L'y mettre
  partout couperait les quads d'une muraille de pierre à chaque frontière,
  pour une couleur que la pierre ne prend pas. C'est `Formes::teinte_biome`,
  et c'est faux par défaut.
- **La couleur d'un biome vit dans DEUX moitiés du jeu, pas une.** La table
  `assets/minecraft/textures/colormap/grass.png` donne une couleur par couple
  (température, humidité) ; les températures, elles, sont dans
  `data/<ns>/worldgen/biome/*.json`. Ressources d'un côté, DONNÉES de l'autre :
  un resource pack seul ne suffit pas, il faut une installation ou un
  datapack. C'est la seconde fois que lire l'installation de l'utilisateur
  paie — la première étant les textures `minefield:*`.
- **La formule de couleur du jeu se copie à la LETTRE, troncature comprise.**
  `(int)((1 − t) × 255)` sur `t = 0,8f` rend **50**, pas 51 : `0,8` vaut
  0,800000011920929 en flottant, le produit fait 50,99999…, et Java tronque.
  Arrondir « proprement » décalerait la table d'un pixel sur la moitié des
  biomes. Et l'humidité se multiplie par la température AVANT d'être inversée.
  Trois mutations, trois tests rouges — dont l'interversion des deux axes, qui
  donne un désert vert et une jungle jaune, deux images parfaitement
  plausibles.
- **Un biome n'est pas un bloc, et copier le code des blocs le casse de trois
  façons.** Sa palette est une liste de CHAÎNES (pas de compounds `{Name,
  Properties}`) ; il n'y a que 64 cellules par section, une pour 4 × 4 × 4
  blocs ; et surtout **il n'y a pas de plancher à quatre bits**. Cinq biomes
  se lisent sur trois bits : reprendre `bits_for` des blocs écrirait un
  tableau quatre fois trop long, valide pour personne, et le chunk ne se
  charge plus — sans que rien ne le signale à l'écriture.
- **La grille d'un biome se voit, et il faut le DIRE.** Une sélection d'un
  seul bloc en peint quatre par axe, parce que c'est l'unité du format. Taire
  le débordement ferait passer une propriété d'Anvil pour un bug de l'outil ;
  le rapport l'annonce à chaque `//setbiome`.
- **Ce qui ne tient dans aucune portée se fait en DEUX PASSES.** Lisser
  moyenne la hauteur d'une colonne avec celle de ses voisines, qui sont
  parfois dans un autre chunk. Élargir la vue coûterait cher à tenir juste —
  c'est le piège `cold_read`. La sortie est une passe de LECTURE, qui n'écrit
  rien et n'a donc aucune portée à respecter, un calcul PUR sur la carte de
  hauteurs, puis une écriture à portée `Colonne` qui applique une carte déjà
  calculée. Une carte de mille blocs de côté fait quatre mégaoctets : elle
  tient, et chaque chunk la lit en entier sans rien lui coûter.
  **La lecture déborde de la sélection du rayon du noyau** — sans cette marge,
  le bord se moyennerait contre des colonnes qu'on n'a pas lues, donc contre
  du vide, et s'effondrerait.
- **Une hauteur négative se moyenne en division PLANCHER.** Le monde descend à
  −64 depuis 1.18. Une division qui tronque vers zéro remonte le relief d'un
  bloc sous y = 0 et pas au-dessus : une marche d'un bloc à l'altitude zéro,
  exactement là où personne ne la cherche. Et `SANS_SOL` n'est pas une hauteur
  basse : le compter comme zéro creuse une fosse au bord de chaque sélection.
- **Une opération qui lit HORS de sa section ne peut pas être une opération de
  section.** « Où est la surface » est une propriété de la COLONNE : décidée
  section par section, la naturalisation poserait une bande d'herbe tous les
  seize blocs, au milieu de chaque falaise — régulièrement, donc visiblement,
  et sans que rien ne dise pourquoi. D'où `Portee` : l'opération DÉCLARE ce
  qu'elle lit, `edition.rs` lui donne la vue correspondante. Trop petite, elle
  lit de l'air ; trop grande, elle décode un chunk entier pour trois blocs —
  c'est `PORTEE` d'`ExeWorldEdit`, avec la même raison d'être.
- **« Pas de section ici » n'est pas « c'est de l'air », troisième fois.**
  `Colonnes::get` rend `None` là où le chunk ne porte rien. Rendre l'air
  ferait écrire de la pierre dans le vide, et le piège `cold_read` a déjà été
  payé deux fois sous d'autres formes.
- **Un `[usize; 3]` invite à échanger des unités.** Le témoin de coffre du
  chemin par colonne porte x et z LOCAUX et y MONDE ; écrits dans un tableau
  de trois nombres du même type, ils se sont échangés à la première écriture.
  Le compilateur l'a attrapé cette fois — un `struct` aux champs nommés fait
  qu'il n'y avait rien à attraper.
- **La documentation et le code peuvent se contredire sans qu'un test s'en
  aperçoive.** Le commentaire de `Naturaliser` disait « tout sauf l'air » et
  le constructeur posait `Masque::Tout`, ce qui aurait rempli le CIEL de
  pierre. Aucun test ne les départageait : ils comptaient tous des cases sans
  regarder LESQUELLES. Le test qui manquait tient en une ligne — le ciel doit
  rester du ciel.
- **L'idempotence ne prouve pas l'invariant n° 4.** Reposer une opération deux
  fois ne montre rien sur une palette dédoublonnée : à la seconde passe,
  toutes les cases pointent déjà sur la première occurrence. C'est la PREMIÈRE
  qu'il faut regarder — et comme elle écrit légitimement par ailleurs, la
  propriété se dit sur le COMPTE : ce que l'opération annonce doit être la
  différence mesurée case par case. Mesuré par mutation : 16 640 annoncés
  contre 1 848 réels.
- **Un branchement par bloc coûte, même parfaitement prédit.** Le test de
  forme dans la boucle de l'étage bloc était un booléen INVARIANT — le
  processeur le prédit à coup sûr — et il coûtait quand même **5,9 %** sur
  cent millions de cases. Passé en paramètre de COMPILATION
  (`etage_bloc::<BORDE>`), la boucle sans forme ne porte plus une instruction
  de plus qu'avant que les formes existent : **−2,2 %**, c'est-à-dire la
  parité au bruit près. Corollaire : une fonction appelée une fois par SECTION
  se mesure aussi — `Forme::couverture` laissée hors ligne coûtait 11,9 % à
  `//set`, dont l'étage entier est en O(1).
- **Un A/B qui `git stash` entre deux exécutions mesure aussi le
  rebuild.** Et il laisse l'arbre à moitié rangé si on l'interrompt. Deux
  binaires construits UNE fois — l'un depuis un `git worktree` sur le commit
  d'avant — puis alternés, c'est le même protocole en plus sûr et en plus
  rapide. C'est comme ça que le +11,9 % a été vu, puis corrigé, puis vérifié.
- **Les correctifs d'une entrée de journal s'annulent À L'ENVERS.** Chacun est
  gardé par l'empreinte de l'état qu'il attend. Tant qu'une opération ne
  touchait chaque chunk qu'une fois, l'ordre n'avait aucune importance et le
  test de jonction les rejouait dans le sens d'enregistrement — juste par
  accident. `//move` repasse sur les chunks que source et destination ont en
  commun : le second correctif échoue alors sur `Divergence`. Le sens vit
  maintenant dans `Entree::a_annuler` / `a_refaire` et nulle part ailleurs,
  parce qu'un appelant qui écrirait `corrections.iter()` à la main aurait
  raison jusqu'au jour où il aurait tort, sans prévenir. Une opération
  composée rend ses correctifs bout à bout (`RapportRegion::absorber`) : un
  seul `Ctrl+Z` doit défaire le déplacement entier, pas son dernier tiers.
- **`--quick` de criterion n'est pas une mesure.** L'A/B du suivi des block
  entities annonçait **−25 %** sur le balayage, un gain qu'aucune ligne du
  changement ne pouvait expliquer. Repris en runs complets, alternés, médiane
  de trois : 6,04 ms contre 6,07, soit rien. Un chiffre qu'on ne sait pas
  expliquer est un chiffre à re-mesurer, pas à publier.
- **Une ligne de commande écrite pour bash ne marche pas chez la cible.** Deux
  fois de suite, sur la même séance : la continuation `\` en fin de ligne, que
  PowerShell ne connaît pas, et les virgules de `--sel 0,-64,0,511` que
  PowerShell lit comme un TABLEAU et recolle avec des espaces avant de passer
  l'argument. Dans les deux cas l'erreur ne parle pas du programme, et
  l'utilisateur a tapé exactement ce que la documentation disait. Le
  `CLAUDE.md` le dit depuis le début — **Windows est la cible** — et ça vaut
  pour les EXEMPLES autant que pour les scripts. Corollaire : un outil accepte
  le rendu naturel de son propre shell (la virgule ET l'espace), sinon un
  oubli de guillemets devient un bug à déboguer.

- **Une entité POSÉE gagne sur le verdict d'orphelinage, et c'est voulu.** La
  jonction retire les block entities dont la case a changé d'état ; mais
  `liste_voulue` consulte d'ABORD les entités que l'opération pose, sinon
  reposer un extrait à sa propre place perdrait ses coffres. Conséquence pour
  `//hollow`, qui repose un extrait dont il vient de vider le cœur : un coffre
  resté dans cet extrait serait reposé DANS LE VIDE, par-dessus le verdict qui
  venait justement de le condamner. C'est `extrait_creuse` qui le retire, au
  moment où il vide la case — pas la jonction, qui a raison de faire l'inverse.
  Mesuré par mutation : sans ce retrait, `entites_posees` vaut 1 là où il doit
  valoir 0, et on l'apprendrait en ouvrant un coffre qui n'existe plus.
- **Creuser est TOPOLOGIQUE, pas géométrique — et les deux se ressemblent sur
  une capture d'écran.** « Enlever l'intérieur de la boîte » vide une salle
  déjà ouverte par une porte, et laisse pleine une sphère qui n'est pas une
  boîte. Le critère est « aucun chemin de VIDE ne le relie au dehors », donc
  une diffusion. Elle ne se découpe ni par section ni par colonne (un couloir
  traverse la sélection de part en part), donc `//hollow` est la seule
  opération qui matérialise tout le volume : c'est assumé, c'est borné, et
  c'est ANNONCÉ avant de commencer. Et la pile est explicite — une récursion
  sur une sélection de cent blocs de côté déborde, et un débordement de pile
  n'est pas rattrapable en Rust.
- **Le bord de la sélection EST le dehors.** Première écriture : seules les
  cases non solides du bord étaient semées, ce qui est juste, mais le bord
  solide n'était pas gardé — un cube entièrement plein n'avait donc aucune
  graine, aucun dehors, et partait EN ENTIER. La sélection s'arrête là ; ce
  qu'il y a au-delà ne nous regarde pas, donc sa peau touche l'extérieur par
  définition.

- **Une jonction que personne n'écrit est une jonction que chaque hôte
  réécrira.** Le journal savait annuler, les opérations savaient produire des
  correctifs, et RIEN ne reliait les deux : les tests recomposaient l'entrée à
  la main sous le commentaire « comme l'application le tiendra ». Trois
  occasions de se tromper par hôte — les correctifs, le nom, les bornes — dont
  une que ce dépôt a déjà payée : l'ordre des correctifs ne se voit que sur une
  opération qui repasse deux fois sur un chunk. Même famille que « déclaré,
  branché, testé — et inatteignable », et c'est la forme la plus coûteuse :
  celle où chaque appelant a l'air d'avoir raison.
- **Un champ ajouté au MILIEU d'un format décale tout ce qui est déjà sur le
  disque.** Les paramètres de rejeu s'écrivent en dernier dans le corps d'une
  entrée, et le lecteur traite « plus d'octets » comme « pas de paramètres ».
  Glissés entre `op` et `bounds`, ils auraient rendu illisible la première
  entrée d'un journal existant — et la lecture s'arrête à la première entrée
  incomprise, donc c'est tout l'historique qui serait parti, pas une ligne.
- **Un outil de CONTRÔLE qui accuse à tort coûte plus cher qu'un silence.**
  `verite_terrain` remplace la cible par `minecraft:stone` ; appelé avec
  `minecraft:stone`, il n'écrivait rien — ce qui est JUSTE — et annonçait une
  FAUTE du moteur. On part alors chercher un bug qui n'existe pas. Un argument
  dégénéré se refuse à l'entrée, en disant lequel.
- **La teinte d'un bloc-MODÈLE ne tient pas dans sa pose, et n'a pas à y
  tenir.** J'avais listé trois pistes, toutes coûteuses : des bits libres dans
  `Pose::local`, une table par section, un second tampon. Les trois passaient à
  côté du fait que la table de géométrie est déjà MÉMOÏSÉE — il suffit de la
  mémoïser sur `(état, biome)`. La pose reste à seize octets, le shader ne
  bouge pas d'une ligne, et il n'y a ni nouvel empaquetage ni nouveau tampon à
  tenir juste : aucun des trois endroits où ça se serait cassé en silence. Ce
  qui borne le coût est le ZÉRO que le mailleur écrit pour un état non teinté,
  la même règle que la clé de fusion gloutonne — sans lui, la géométrie d'un
  escalier se copierait autant de fois qu'il y a de biomes dans la scène.

- **`vec![]` n'échoue pas gentiment : une allocation refusée ABANDONNE le
  processus.** Presque tout le moteur travaille sur des sections packées et ne
  paie que sa portée ; trois opérations font exception et demandent une case
  par bloc en mémoire — `//copy`, `//paste`, `//hollow`. `copier` n'avait
  aucun plafond : « tout sélectionner » sur un monde Minefield demandait des
  dizaines de gigaoctets et faisait disparaître l'éditeur avec le travail en
  cours, sans un mot. C'est le piège des longueurs NBT (« on vérifie la place
  AVANT de réserver ») avec un nombre qui vient de la SOURIS au lieu d'un
  fichier — la conséquence est identique. Le plafond est en OCTETS et non en
  cases, comme la fenêtre de résidence : `//copy` coûte 4 octets par case,
  `//hollow` en coûte 12, et un plafond en cases mentirait à l'un des deux.
- **Une sélection est une BOÎTE, un monde est un SEMIS.** `appliquer`
  parcourait `sel.regions()`, c'est-à-dire la boîte englobante : sur une
  sélection de tout le monde, 13,7 MILLIARDS de régions pour la poignée qui
  existe. Ça ne plante pas, ça ne dit rien, ça ne finit pas — le pire des
  trois, et attrapé par un test que j'écrivais pour autre chose. Au-delà de
  1 024 régions dans la boîte, on demande à la source lesquelles existent.
  L'équivalence est EXACTE — une région absente rend `RapportRegion::default()`,
  et `absorber` d'un rapport par défaut n'ajoute rien — et elle est croisée
  contre le chemin lent sur les OCTETS produits, pas sur un compte. Corollaire :
  la couche de staging compte autant que la source, sinon une opération
  sauterait la région qu'une opération précédente vient de créer.

- **Le point fixe d'une caméra d'éditeur Minecraft est le JOUEUR, pas le
  build.** J'avais écrit l'orbite de la CAO : un pivot posé sur ce qu'on
  construit, l'œil qui tourne autour. C'est juste pour SketchUp et faux ici —
  la main de quiconque construit vient de Minecraft, et une habitude de jeu ne
  se rééduque pas, elle se sert. Tout le morceau difficile est parti avec
  l'orbite : il fallait DÉCIDER d'un pivot à chaque bascule de mode, le
  projeter sur le rayon du regard (posé tel quel à quarante blocs de l'axe, il
  faisait sauter l'œil d'autant), et garantir qu'un aller-retour ne dérive pas.
  Avec le joueur comme point fixe, il n'y a plus rien à convertir. **Une
  correction qui SUPPRIME la partie qu'on avait eu le plus de mal à rendre
  juste est le signe qu'on résolvait le mauvais problème.**
- **`cible` est un POINT SUR le rayon, pas le rayon.** Un vol pose sa cible à
  une unité devant le nez, une orbite la pose sur son pivot à soixante blocs :
  deux points différents, la même direction, donc la même image — la matrice
  de vue ne garde que la direction normalisée. Mon test comparait les POINTS
  et rougissait sur du code juste, ce qui envoie chercher un bug là où il n'y
  en a pas. « La même image » se dit avec l'œil et la DIRECTION.
- **Une pente de caméra se borne, elle ne s'enroule pas.** À la verticale
  pile, le regard est colinéaire au haut du monde, leur produit vectoriel
  s'annule et la base de la vue devient dégénérée : l'image bascule d'un
  quart de tour sans prévenir. Un demi-degré de marge coûte ce qu'on ne voit
  pas et évite ce qu'on ne comprend pas. Même famille : un rayon d'orbite qui
  atteint zéro donne une direction nulle, donc des `NaN` — et `NaN` ne plante
  pas, il affiche du NOIR.
- **Un zoom à pas FIXE est inutilisable aux deux bouts.** Trop lent pour
  traverser un build, et il traverse l'objet d'un cran quand on est contre.
  Un facteur rend le geste identique à toutes les échelles — ce qu'exige un
  outil qui sert du bloc à la ville.

- **Poser et casser ne visent pas la même case — et le rendre à l'appelant
  serait le faire refaire à chacun.** Un rayon touche une FACE, donc un plan
  ENTRE deux cases : `case` est celle qu'on casse, `avant` celle où l'on
  pose, et `avant` est la voisine par la face traversée. Laisser chaque outil
  refaire le pas de son côté donne un outil qui pose un bloc DANS le mur une
  fois sur deux. Piège hérité d'`ExeWorldEdit`, fermé d'un cran plus bas :
  `viser` rend les deux. Corollaire : la face traversée est celle du côté
  d'où l'on VIENT — en avançant vers +X on entre par −X. L'inverser fait
  poser de l'autre côté du mur, ce qui se lit « l'outil vise à côté ».
- **Un test qui ne mesure que le RÉSULTAT laisse passer une garde entière.**
  La mutation « retirer la garde contre une direction dégénérée » passait
  tous mes tests : sans elle, `INFINITY > portee` finit par couper, ou le
  garde-fou de pas. Le résultat était `None` des deux côtés. Ce que la garde
  achète n'est pas le résultat, c'est le COÛT — `arrete` est une lecture du
  monde, qui décode des chunks, et une origine `NaN` la fait appeler seize
  mille fois PAR IMAGE sans qu'aucune comparaison ne soit jamais vraie. Le
  test qui manquait COMPTE les appels. Quand une mutation survit, c'est
  souvent que le test mesure la mauvaise chose, pas qu'il en manque un.
- **Une marche de voxels a besoin d'un garde-fou en NOMBRE DE PAS, pas
  seulement d'une portée.** Une direction minuscule fait des pas
  infinitésimaux : la portée seule n'arrête la boucle qu'après des millions
  d'itérations. Et une boucle qui ne finit pas fige la fenêtre sans message —
  personne ne sait dire pourquoi, et il n'y a rien à lire dans un journal.

- **L'espace de la CAMÉRA est en blocs, les tables de géométrie en
  seizièmes.** Les deux shaders divisent par seize juste avant la matrice de
  vue. En branchant le quadrillage j'ai converti par symétrie avec les tables
  — il sortait SEIZE FOIS trop grand, et l'image restait parfaitement
  plausible : un quadrillage large est exactement ce à quoi ressemble un
  quadrillage. Chaque moitié était juste, c'est leur jonction qui ne l'était
  pas — le piège `toHeights` / `applyHeightmap`, sous une autre forme. Le
  test qui tranche TRAVERSE : le contour d'une section doit encadrer les
  pixels de cette section, aux mêmes pixels près.
- **Trouvé par une mutation qui visait autre chose.** Je cassais le test de
  profondeur du calque ; il ne changeait rien, parce que le calque n'était pas
  là où je croyais. Une mutation qui survit sans raison est un indice sur le
  CODE, pas seulement sur le test.
- **Un seuil choisi à la main ne prouve pas une occultation.** « Plus de vingt
  pixels verts » était vert dans les deux sens : mesuré, un test de profondeur
  actif laisse quand même passer 49 pixels sur 111 — les arêtes que la
  silhouette ne couvre pas. La propriété juste est une ÉGALITÉ contre un
  TÉMOIN : le même calque sans rien devant. Un nombre seuil est une opinion ;
  un témoin est une mesure.
- **Le fond d'une image se MESURE, il ne se recopie pas.** La couleur
  d'effacement est donnée en linéaire et la cible est en sRGB : les octets
  relus ne sont pas ceux de la constante, ils sont son encodage. Recopiée à la
  main, elle donne un prédicat « pas le fond » qui accepte tout, donc une
  emprise qui couvre l'image — et un test qui échoue en accusant la mauvaise
  moitié.
- **L'épaisseur d'un trait n'est pas réglable, la couleur si.** wgpu ne
  garantit pas de ligne plus large qu'un pixel, sur aucune plateforme. Ce qui
  sépare le quadrillage de chunk de celui des `.mca` est donc la couleur —
  s'appuyer sur l'épaisseur donnerait un rendu juste sur une carte et plat sur
  une autre, sans erreur nulle part. Corollaire utile : teinter les chunks
  par la parité de LEUR région fait voir la frontière de fichier sans
  dessiner un second quadrillage par-dessus le premier.

- **« Alignée sur les chunks » est vrai et ne prouve rien.** `//chunk`
  n'aligne que x et z — c'est la convention de WorldEdit, et étendre la
  hauteur sans le dire remplirait de la pierre du sol au ciel. Mais une
  sélection de y = −40 à −20 ne couvre AUCUNE section entière : les sections
  vont de −48 à −33 puis de −32 à −17. Mesuré sur un vrai monde, douze
  sections passaient encore par l'étage bloc pendant que l'outil annonçait
  « alignée ». Les deux moitiés sont nécessaires et ce sont deux gestes
  distincts (`--chunk` et `--sections`). Corollaire, et c'est la vraie leçon :
  **ce qui décide l'étage se COMPTE** (`sections_entieres`), il ne se déduit
  pas d'une propriété qui a l'air suffisante. L'outil annonce « 12 / 12 »,
  pas « alignée ».
- **Deux `enum` de directions dans deux crates qui ne peuvent pas se voir.**
  `tf_mesh::forme::Face` sert au mailleur, `tf_world::Direction` à la
  sélection ; ni l'un ni l'autre crate ne dépend de son voisin, et les faire
  dépendre mettrait le mailleur sous l'éditeur ou l'inverse. Ce dépôt a payé
  QUATRE fois le piège des tables qui divergent. La parade n'est pas
  d'espérer : un test de `tf-render` — le seul crate qui voie les deux — les
  croise par ce qu'elles VEULENT DIRE (`pas()`, `axe()`, `opposee()`), jamais
  par leur rang, qui serait une coïncidence d'écriture. `viser` rend une
  `Face` et `agrandir` prend une `Direction` : un désaccord ferait tirer la
  paroi opposée à celle qu'on a visée.
- **Les bornes d'une `BBox` sont INCLUSES, le solide qu'elle décrit ne l'est
  pas.** Un bloc occupe une case d'une unité : le solide va de `min` à
  `max + 1`. Confondre les deux rend la dernière rangée de blocs impossible à
  attraper — le rayon passe juste derrière la paroi — ce qui se lit « le bord
  de la sélection ne répond pas » et ne désigne pas la cause. La conversion se
  fait une fois, dans `BBox::coins` ; recopiée sur place, elle est oubliée une
  fois sur deux.
- **Une face de sélection ne traverse jamais la face opposée.** `//contract`
  au-delà laisserait une boîte retournée que `BBox::new` normaliserait SANS
  RIEN DIRE : la sélection couvrirait brusquement l'autre côté, et
  l'opération suivante écrirait là-bas. On s'arrête à un bloc d'épaisseur,
  comme WorldEdit. Même famille : un `//expand` près de `i32::MAX` ramène la
  face à l'autre bout du monde si l'addition n'est pas faite en `i64`.

- **Sur une grille de blocs, accrocher à la GRILLE ne vaut rien.** C'est la
  moitié du travail en CAO ; ici tout y est déjà. Ce qui manque est
  d'accrocher à ce qui est BÂTI — le nu d'un mur, le coin d'une tour, la
  hauteur de la fenêtre d'à côté. Et les trois accroches de SketchUp sortent
  d'un seul mécanisme si l'on accroche AXE PAR AXE : un axe donne un plan,
  deux une droite, trois le point. Trois implémentations séparées auraient
  divergé, et la « ligne droite depuis le dernier point » n'est qu'un cas de
  la règle générale.
- **Une inférence qui accroche en SILENCE est une inférence qu'on combat.**
  Ce qui rend celle de SketchUp utilisable n'est pas sa précision, c'est
  qu'elle DIT ce qu'elle a attrapé. Sans ça la position saute et on ne sait
  pas si l'on a mal visé ou si l'outil a décidé. `Accroche` rend une raison
  PAR AXE, avec sa référence entière — c'est le trait pointillé, et sans lui
  on ne voit pas à quoi on tient.
- **Un départage à deux critères fait CLIGNOTER l'accrochage.** Deux coins
  symétriques d'une même boîte sont à égale distance et de même genre : sans
  troisième critère, celui qui gagne dépend de l'ordre de la liste, donc
  change d'une image à l'autre. Un clignotement se lit « l'outil est
  instable » et ne désigne rien. L'ordre est (écart, genre, coordonnée), et
  le dernier est TOTAL.
- **L'axe de la face contre laquelle on POSE ne doit pas accrocher.** On vise
  la face Est d'une paroi, on pose donc à `x + 1` — mais la paroi est à un
  bloc, donc dans la tolérance, et l'accrochage ramène le bloc neuf DANS le
  mur qu'on visait. L'accroche était juste, la pose aussi : c'est leur
  COMPOSITION qui ne l'était pas, et seule la jonction pouvait le montrer.
  `Direction::verrou` dit la règle une fois — l'axe de pose est décidé par la
  pose, les deux autres restent libres, et ce sont eux qui portent tout
  l'intérêt puisque c'est dans le PLAN de la face qu'on s'aligne.
- **Le milieu d'une arête porte sur le SOLIDE, pas sur les indices.** Une
  section va de 0 à 15 inclus, donc de 0 à 16 en géométrie : son milieu est
  8, pas 7. Et le milieu d'une arête PAIRE n'existe pas — on prend toujours
  le plus bas, par division plancher. Alterner selon la parité ferait sauter
  l'accroche d'un bloc quand on redimensionne, ce qui se lit « le milieu
  bouge tout seul ».
- **Une face ne s'accroche pas à son PROPRE point de départ.** La position de
  départ est toujours dans la tolérance au premier bloc tiré : sans filtre, la
  face revient se coller là d'où elle part, et un petit déplacement devient
  impossible. Ce n'est pas un alignement, c'est un non-mouvement. Troisième
  forme du même piège après le verrou d'axe de la pose : l'accroche est juste,
  le geste est juste, c'est leur COMPOSITION qui décide.
- **Du code défensif qui ne peut pas se tromper ne dit rien.** J'avais
  verrouillé les deux axes perpendiculaires à la face tirée, « parce qu'une
  face ne bouge que le long de sa normale ». Vrai, et sans effet : on ne relit
  que l'axe de la face, et `accrocher` choisit sa référence axe par axe. La
  mutation qui retirait les verrous n'a fait rougir aucun test — et elle avait
  raison. Quand une mutation survit, la première question est « qu'est-ce que
  cette ligne achète ? », pas « quel test manque ? ».
- **Un pousser-tirer ne se mesure pas en pixels.** Multiplier un glissement
  d'écran par une sensibilité donne un geste qui dérive selon la distance et
  l'angle — personne ne sait corriger ça à l'œil. On projette le rayon de
  souris sur la DROITE de l'axe, et on compte des blocs entiers. Corollaire :
  quand le rayon devient colinéaire à l'axe, la projection part à l'infini et
  un pixel vaut des dizaines de blocs. On refuse BIEN avant zéro — à un degré
  près, c'est déjà ingouvernable — et refuser veut dire ne pas bouger, pas
  bouger n'importe comment.
- **Un geste qui cumule s'emballe.** Le tirage repart de la sélection de
  DÉPART à chaque image, jamais de la courante : additionner les tirages fait
  accélérer la face à mesure qu'on la tire, ce qui se lit « la poignée
  s'emballe » et ne désigne rien.
- **Un tirage n'écrit que sa TRANCHE.** Tirer une face de trois blocs sur un
  bâtiment de cent mille ne doit pas réécrire le bâtiment — c'est l'invariant
  n° 8 appliqué au geste. Et la tranche commence à `ancien_max + 1`, parce que
  les bornes d'une `BBox` sont INCLUSES : un bloc d'écart et la dernière rangée
  de l'ancien volume est écrasée.
- **Une mesure sert aussi à NE PAS écrire du code.** Un état que l'atlas ne
  connaît pas force un rechargement complet de la zone, et j'allais rendre
  l'atlas extensible — une vraie pièce, avec une vraie surface de bug. Mesuré
  d'abord : 31 ms pour une zone de 64 chunks, une fois par type de bloc et par
  séance. Ça ne vaut pas la peine aujourd'hui ; ça la vaudra quand la résidence
  sera pilotée par la caméra. Le chiffre ne dit pas seulement combien, il dit
  QUAND.
- **J'ai optimisé le maillage pendant que la relecture coûtait cent fois
  plus.** Le remaillage incrémental écrit, mesuré : **× 1,1**. La découpe par
  phases a dit pourquoi — 18 ms sur 18,3 dans la RELECTURE, 0,2 dans le
  maillage. `sections_de` inflatait chaque chunk AVANT de filtrer (256 chunks
  décompressés pour en lire quatre) et ignorait la HAUTEUR de la sélection
  (vingt-quatre sections décodées pour une). Corrigé : × 87 sur la lecture
  d'une section, × 7 sur le remaillage complet — et le chargement en profite
  autant. C'est le piège n° 1 du dépôt, payé une troisième fois : **découper
  une chaîne AVANT de choisir quoi accélérer n'est pas une précaution.**
- **Un témoin qui ne voit pas le même monde accuse le mauvais coupable.** Pour
  croiser le remaillage incrémental et le rechargement complet, j'avais ouvert
  un SECOND `Ouvert` sur la même save. Il a sa propre copie de travail, donc il
  lisait le monde d'AVANT l'opération : le test annonçait 4 722 quads contre
  4 840 et accusait le chemin rapide d'une différence qui venait du témoin. Un
  témoin se construit en changeant UNE chose, et rien d'autre.
- **« Déclaré, branché, testé — et inatteignable » ne se referme pas une fois
  pour toutes.** Un audit de fin de phase a trouvé QUATRE trous du même genre,
  tous creusés par le même hôte neuf : la coque câblait `Forme::Boite`,
  `compter: true` et `seed: 0` en dur dans un bouton — donc cinq formes
  perdues, un invariant violé (le comptage coûte × 31, il ne se rend jamais
  d'office) et tous les mélanges identiques d'un projet à l'autre — et
  `point_de_pose`, l'accrochage à la pose, n'était appelé que par ses propres
  tests. Le piège se rouvre à chaque hôte qui n'expose pas ce que le moteur
  offre. Remède : construire la commande dans l'ÉTAT (testable), jamais au
  milieu d'un bouton que personne ne teste.
- **`cargo build -p A -p B --example X` ne construit que l'exemple.** Le
  `--example` s'applique à l'invocation entière : le binaire de `A` reste
  celui d'avant, cargo dit « Finished » en cinq secondes, et la capture montre
  l'interface de la version précédente. J'ai cherché pourquoi un panneau
  n'apparaissait pas dans du code qui le dessinait bien. Une commande qui
  réussit en ne faisant pas ce qu'on croit est pire qu'une qui échoue.
- **Un coin de sélection ne s'accroche PAS.** L'inférence sert à poser un bloc
  au nu d'un mur ; appliquée à un coin, elle sélectionnerait autre chose que ce
  qu'on a visé — et le bord d'une paroi, qui est justement ce qu'on vise le
  plus souvent, deviendrait inattrapable. Même famille que le verrou d'axe :
  l'accroche est juste, la pose est juste, c'est leur COMPOSITION qui décide.
  Corollaire : un coin se pose sur la case VISÉE, jamais sur celle d'avant —
  confondre les deux décale toute sélection d'un bloc vers l'observateur.
- **Remailler depuis la SOURCE au lieu de la copie de travail.** C'est la faute
  qui se lit « le bouton ne fait rien » : l'opération réussit, le journal la
  garde, et l'écran montre le monde d'avant. La coque relit donc le `Staging`,
  jamais ce qu'il recouvre. Vérifié par mutation — remplacer la copie de
  travail par sa source fait rougir le test de jonction, et rien d'autre.
- **Deux mondes ouverts partageaient la même copie de travail.** Le dossier
  temporaire portait le seul identifiant de PROCESSUS : deux `Ouvert` dans le
  même programme écrivaient donc dans la même couche, et le second passait par
  -dessus les régions du premier. Trouvé par deux tests qui tournaient en
  parallèle ; un utilisateur qui ouvre deux fenêtres l'aurait trouvé autrement,
  et beaucoup plus tard. Un nom « unique » qui ne l'est qu'à l'échelle du
  processus n'est pas unique.
- **Un fil qui écrit et un fil qui lit n'ont pas besoin d'un verrou** quand un
  seul écrit. `Staging` prend `&self` partout : un `Arc` suffit, et donner la
  possession exclusive au moteur aurait obligé à faire revenir les octets par
  le canal — c'est-à-dire à recopier une région entière à chaque coup de
  pinceau.
- **Un test qui PEND ne dit pas ce qui ne va pas.** En cassant `recevoir` pour
  qu'il bloque — la faute même que le fil moteur existe pour empêcher — la
  suite ne rendait plus la main du tout : ni rouge, ni vert, rien à lire. Une
  propriété qui se formule « ça ne doit pas attendre » se vérifie donc dans un
  fil TÉMOIN, avec une attente bornée, sinon le seul symptôme est l'absence de
  symptôme.
- **Un texte d'aide faux se lit exactement comme un texte d'aide juste.**
  `editer` listait ses dix opérations à la main ; la liste avait déjà vieilli,
  et rien ne pouvait le dire — ce n'est pas du code, donc aucun compilateur, et
  ce n'est pas une sortie vérifiée, donc aucun test. Elle vient maintenant du
  catalogue, bornes et défauts compris : c'est la même donnée que le formulaire
  de la coque, donc les deux ne peuvent plus se contredire.
- **Un `{:?}` dans un texte destiné à un humain montre du Rust.** L'aide
  engendrée affichait `Texte("minecraft:stone")` et `Direction(PlusX)` à
  quelqu'un qui tape une commande. `Display` sur `Valeur` est la seule table, et
  un test refuse tout défaut du catalogue qui s'afficherait avec une parenthèse
  ou un guillemet.
- **Une jonction que personne n'écrit, deuxième fois — et je l'ai vue écrite
  DANS UN TEST.** Rejouer une entrée de journal sur la copie de travail
  n'existait nulle part : le test d'édition le refaisait à la main, sous le
  commentaire « c'est exactement ce que l'application fera ». C'est la
  définition du piège, et cette fois avec un aveu écrit à côté. Chaque hôte
  l'aurait réinventé, avec la faute que ce dépôt a déjà payée — les correctifs
  s'annulent À L'ENVERS. `edition::rejouer` le fait une fois.
- **Une mutation peut survivre parce que la FIXTURE ne sépare pas les deux
  cas.** Rejouer une annulation dans le sens d'enregistrement passait tous les
  tests : tant qu'une opération ne touche chaque chunk qu'une fois, `a_annuler`
  et `a_refaire` rendent le MÊME ensemble et seul l'ordre change. Il a fallu un
  `//move` dont la source et la destination se chevauchent. Même leçon que les
  coffres aux `y` croissants, un cran plus haut : quand une mutation survit,
  c'est souvent que le motif de test ne distingue pas ce qu'on croit tester.
- **Un identifiant DÉDUIT de la forme de l'objet n'est pas un identifiant.**
  `Travail::id()` devait se lire dans le plan — masque `Tout` et motif
  `Melange` pour un mélange, et ainsi de suite. Ça paraissait plus sûr que de
  recopier une chaîne, puisque rien ne pouvait diverger. C'est faux :
  `Motif::melange` d'une liste VIDE rend `Garder` et d'une seule entrée rend
  `Bloc` — deux simplifications justes et voulues — donc un « mélange » se
  relisait « remplir » selon ce que l'utilisateur avait tapé dans le
  formulaire. Un identifiant qui change avec le contenu d'un champ ne peut pas
  servir de clé de journal. Il voyage donc AVEC le travail, et ce qu'un test
  regarde pour les opérations directes, c'est le masque et le motif — là où la
  faute serait vraiment.
- **Un nom WorldEdit n'est pas une clé.** `//set` désigne aussi bien « remplir »
  que « mélange » : dans le jeu c'est une seule commande à un motif près. Une
  recherche en UNE passe (`d.id == nom || d.we.contains(nom)`) ferait dépendre
  la réponse de l'ordre du tableau, et un identifiant finirait par tomber sur
  le nom WorldEdit d'une autre opération. L'identifiant d'abord, TOUJOURS ; les
  noms WorldEdit servent à CHERCHER, et la palette rend tous les candidats
  plutôt que d'en choisir un à la place de l'utilisateur.
- **Le coût d'une sélection n'appartient pas à la sélection.** Le compte de
  sections entières était affiché dans le panneau SÉLECTION *et* dans celui de
  l'opération : le même chiffre deux fois, donc deux chiffres différents le
  jour où ils divergent. Et ils divergent déjà — une opération à portée
  `Colonne` ne verra jamais l'étage palette, quelle que soit la sélection.
  L'alignement est une propriété de la sélection ; ce qu'il COÛTERA est une
  propriété de l'opération.
- **Un test qui cherche un mot dans une phrase trouve aussi sa négation.**
  J'exigeais que le verdict d'une opération par colonne ne contienne pas
  « palette » — or il dit « ni étage palette », qui le contient. Le test
  rougissait sur du code juste, ce qui envoie chercher un bug là où il n'y en a
  pas. Une assertion sur un texte porte sur ce que la phrase AFFIRME, pas sur
  ses lettres : ici « le compte de sections ne doit pas apparaître ».
- **Une assertion toujours vraie par le TYPE ne prouve rien**, et clippy le
  dit. `r.point.x >= i32::MIN` ne peut pas échouer ; ce qui pouvait déborder
  était le MILIEU du domaine entier, où `MIN + MAX + 1` s'enroule en `i32`.
  Un test qui borne ce que le type borne déjà donne un vert gratuit.

- **Le format d'une surface se NÉGOCIE, il ne se choisit pas.** Le rendu hors
  écran fabrique sa cible, donc il impose son format ; une fenêtre reçoit le
  sien du pilote. En forçant `Rgba8UnormSrgb` — celui de toutes les captures du
  dépôt — la première ouverture est morte sur
  « *not in list of supported formats: [Bgra8UnormSrgb, Bgra8Unorm]* ». Le
  format traverse donc la `Scene` jusqu'aux pipelines, et on prend le premier
  qui soit **sRGB** : la conversion que les shaders attendent est une propriété
  de la cible, pas une préférence. Corollaire : la passe de rendu est écrite
  UNE fois et sert les deux chemins (`rendre` et `dessiner_sur`), sinon la
  fenêtre et la capture divergeraient — et seule la capture est testée.
- **Les couleurs SATURÉES sont des points fixes de la conversion sRGB.** Le
  calque de lignes envoyait ses couleurs telles quelles à une cible sRGB, qui
  les réencode : elles passaient deux fois dans la courbe et sortaient
  délavées. Le test de couleur existant ne l'a pas vu parce qu'il n'employait
  que du rouge et du vert PURS — 0 et 255 se transforment en eux-mêmes, dans
  les deux sens et dans les deux espaces. Mesuré sur une demi-teinte :
  (120, 220, 140) ressortait en (184, 240, 196), qui se lit « blanc ». Un test
  de couleur qui n'emploie que des primaires ne teste pas la couleur. Même
  famille que les couleurs de sommet d'`ExeWorldEdit`, et la troisième fois que
  l'espace de couleur se venge dans ce dépôt.
- **egui met sa fonte dans le PREMIER `textures_delta`, et nulle part
  ailleurs.** La capture fait tourner l'interface deux fois — une pour que les
  panneaux se mesurent, une pour dessiner — et je n'appliquais que les deltas
  de la seconde. Résultat : une interface complète, correctement disposée, et
  **pas un seul caractère**. Aucune erreur, aucune validation en défaut : la
  texture manquante est simplement vide. Les deltas de toutes les passes
  s'enchaînent.
- **Le même défaut avait un ÉTAGE de plus.** L'atlas réparé, j'ai remesuré : une
  édition de trois blocs coûtait encore **80 ms** sur une région bâtie de 256
  chunks, dont **52 dans l'arène des quads** et 19 dans la passe de modèles —
  toutes deux rebâties en entier à chaque coup de pinceau. Du O(scène) pour un
  geste en O(édition), la troisième forme du `warmup(extent)` dans la même
  séance. `Arene::remplacer` refait les tranches visées et RECOPIE les autres :
  80 → 39 ms. Puis la passe de MODÈLES est devenue le poste dominant à son
  tour (23 à 29 ms des 35), et elle a un champ de plus à tenir juste :
  `debut_face` est une somme PRÉFIXE sur tout le flot, que le shader
  dichotomise, donc une tranche qui change de longueur décale toutes les
  suivantes. Retrouver le nombre de faces d'une pose recopiée demande la mémo
  `(état, biome) → géométrie`, qui vit maintenant DANS l'arène plutôt que dans
  une locale — sans elle, refaire une tranche rappellerait `modele` et ferait
  grossir la table de faces d'une copie à chaque édition, sans fin.
  **80 → 27 ms en tout.** Ce qui reste est de la bande passante : recopier
  276 k instances et 178 k poses. Pour descendre sous les 8 ms il faudra des
  tampons GPU par SECTION au lieu d'un tableau à plat — c'est la marche
  suivante, et c'est celle dont la résidence a besoin de toute façon.
  **Corollaire : réparer le poste dominant ne clôt pas le sujet, il DÉSIGNE le
  suivant.** Quatre fois de suite dans ce dépôt.
- **Découper une fonction en deux et appeler quand même l'ancienne.** Premier
  jet du remplacement d'arène : gain **zéro**, parce que le chemin incrémental
  appelait toujours `arenes()` pour en tirer la passe de modèles — donc
  rebâtissait l'arène des quads pour la jeter aussitôt. Le chiffre l'a dit
  avant que je l'annonce, et c'est tout l'intérêt de mesurer APRÈS comme
  avant : une optimisation qui ne gagne rien se lit exactement comme une
  optimisation qui gagne, tant qu'on n'a pas relu le chronomètre.
- **Un numéro de couche d'atlas est un système de coordonnées.** Le croisement
  « l'arène remplacée est-elle celle qu'un rechargement donnerait ? » a échoué
  sur 276 328 instances sur 276 328, et uniquement sur le champ `couche`.
  Aucun bug : un atlas ÉTENDU ajoute ses couches à la fin, un atlas REBÂTI les
  range par nom. Les deux sont justes, chacun avec le sien. C'est le piège du
  `StateId` relatif à SON interner, sous une troisième forme — et le remède est
  le même : *ce qui traverse les deux se compare par NOM*. Un test qui compare
  des octets entre deux mondes indexés différemment accuse toujours le mauvais
  coupable. Le piège s'est refermé QUATRE fois sur le même test avant qu'il
  soit juste : `InstanceQuad::couche`, puis `FaceModele::couche`, puis
  `Pose::debut_modele` — qui indexe une table de faces dont l'ordre de
  remplissage diffère — et enfin le nombre de faces d'une pose, qui ne se
  devine pas mais se DÉDUIT de la somme préfixe. Chaque fois, le test
  rougissait sur du code juste.
- **Une prémisse de test qui ne tient pas rend le test muet.** Deux mutations
  du remplacement d'arène survivaient — l'indice de lot non corrigé à la copie,
  les origines non refaites. J'ai écrit le test qui manquait côté application :
  sa prémisse (« un lot doit apparaître ») était FAUSSE, parce que le monde
  porte déjà toutes ses sections et que notre écrivain n'en supprime jamais.
  Le cas ne peut donc pas se produire dans la coque aujourd'hui — il se
  produira à chaque pas de caméra dès que la résidence sera pilotée — et il se
  teste au niveau où il existe (`tf-render/tests/arene.rs`), pas au niveau où
  on aimerait qu'il existe.
- **Une assertion de performance écrite en TEMPS tombe quand la suite tourne.**
  « Une édition ne paie pas la zone » était un rapport de durées entre deux
  tailles de zone, seuil 3. Seul, le test passait (rapport 2,5) ; dans la suite
  complète, en parallèle, il tombait — les temps absolus dérivent avec la
  charge, ce que ce dépôt a mesuré à un facteur **2,4 à code identique**. Un
  test rouge une fois sur trois fait douter du CODE au lieu du test, ce qui est
  pire que pas de test du tout. La propriété se COMPTE : `sections_remaillees`
  vaut **1 sur une zone de 16 chunks comme sur une de 256**, contre 384 et 6 144
  au rechargement. Exact, machine-indépendant, et ça dit la chose même qu'on
  veut. Troisième compteur de la séance après `rechargements` et les lectures
  du chargeur — à ce stade c'est une règle : *ce qui doit rester vrai se
  compte.*
- **Le grain d'intégration est décidé par le COÛT FIXE, pas par l'API.**
  `Ouvert::integrer` prend un LOT de cellules, pas une. Le remplacement de
  tranches recopie les deux arènes, donc son coût est en O(scène) QUEL QUE SOIT
  le nombre de cellules intégrées : une par une, on paie cette recopie N fois.
  Mesuré en streamant 197 cellules sur du bâti (805 k quads) : **4 577 ms une
  par une contre 826 par lot, × 5,5** — et pire, le coût unitaire EMPIRE à
  mesure que la scène grandit (médiane 23 ms, pire 84). C'est la même leçon que
  l'unité de LECTURE du chargeur, à l'autre bout de la chaîne. Ce qui reste
  sous-jacent est toujours la recopie O(scène), que seuls des tampons GPU par
  SECTION élimineront.
- **Une source qui COMPTE ses lectures dit ce qu'un chronomètre ne sait pas.**
  « Un `.mca` n'est lu qu'une fois par lot » est la conclusion qui a décidé
  l'unité de lecture du chargeur (× 10 entre un chunk seul et un chunk amorti,
  soit 4,4 s gaspillées par région). Mesurée au temps, elle dépendrait de la
  charge de la machine ; comptée, elle est exacte et la mutation « une lecture
  par cellule » meurt en une ligne. Un compteur est une preuve, un seuil de
  temps une opinion — même leçon que `Ouvert::rechargements`.
- **L'emprise d'un lot est un RECTANGLE, la demande un DISQUE.** Le chargeur
  lit chaque `.mca` une fois, sur la boîte qui couvre les cellules voulues de
  cette région — mais un lot au bord de l'horizon n'occupe qu'un coin de son
  rectangle. Mesuré (`tf-world --example demande`) : **31 % de chunks décodés
  en trop à rayon 8, 12 % à rayon 64** — la part baisse quand le disque
  grandit, parce que les régions centrales y sont entièrement dedans. C'est
  réel, c'est borné, et ce n'est pas le prochain combat : ces chunks-là sont à
  une cellule de l'horizon, donc le premier pas de caméra les réclame. Écrit
  ici pour que personne n'ait à le redécouvrir en le soupçonnant.
- **Un rechargement de ZONE derrière le geste le plus banal de l'éditeur.**
  Le remaillage est incrémental, mais il gardait une porte vers le chemin
  complet : un état de bloc que l'atlas ne connaît pas. Or prendre un bloc dans
  la palette et le poser est exactement ce qu'un éditeur sert à faire, donc
  cette porte s'ouvrait en permanence. Mesuré sur une zone de 64 chunks : poser
  un bloc connu coûte 0,7 ms, poser un bloc NEUF en coûtait **22,3** — × 33. Et
  le coût est en O(ZONE) : 6,6 ms sur 16 chunks contre **85,7 sur 256**, donc
  867 ms sur une région bâtie. C'est le `warmup(extent)` d'`ExeWorldEdit` sous
  un autre nom — 5,2 s pour une sphère de 62 blocs, dont 47 % à décoder des
  chunks jamais lus. L'atlas s'ÉTEND maintenant (`Atlas::etendre`), et la table
  comme l'habillage se prolongent : les indices déjà attribués ne bougent pas,
  donc rien de ce qui est maillé ne change de sens. 22,3 ms → 0,6. La défense
  durable n'est pas le correctif mais le COMPTEUR : `Ouvert::rechargements` se
  lit dans un test, là où un seuil de temps n'aurait été qu'une opinion.
- **Un test qui ne tourne pas ne dit rien.** Neuf tests de la coque — ceux qui
  tiennent la JONCTION entre la coque, le moteur et le rendu — étaient gated
  sur un vrai pack (`TF_PACK`), donc ne tournaient jamais ailleurs que sur la
  machine qui a le serveur. Le codex du site se reconnaît à UN fichier
  (`blockstates.json` à la racine) : on en écrit donc un à la volée, modèles et
  PNG compris, comme les régions et pour la même raison — pas de fixture
  binaire dans le dépôt. Corollaire qui a mordu tout de suite : une fixture qui
  ne couvre pas ce que l'AUTRE fixture écrit est un test vert qui ne mesure
  rien. Le premier codex ne déclarait que des `minecraft:*` alors que `Build`
  pose 221 `minefield:*` : une région bâtie de 256 chunks se chargeait en
  **six quads**, et la mesure prise dessus annonçait 0,1 ms là où la vraie
  valeur est 85.
- **Une fonction publique ne doit pas dépendre en silence de l'ordre de son
  entrée.** `par_region` groupe une demande en lectures de région ; son tri des
  lots ne décidait rien, parce que `voulues` rend déjà une liste triée et
  qu'aucun test ne lui donnait autre chose. La mutation qui le retirait
  survivait donc. En écrivant le test qui manquait — une demande à l'envers —
  il a échoué sur le code INTACT : `Lot::urgence` lisait la PREMIÈRE cellule du
  lot, ce qui n'est la plus urgente que si l'entrée était triée, donc les lots
  se triaient sur une clé fausse. Deux leçons, et la seconde vaut la première :
  une mutation qui survit dit parfois qu'il manque un test, et ce test-là
  trouve alors un vrai bug ailleurs. La fonction est maintenant TOTALE — les
  cellules d'un lot sont triées, donc `first` est exact par construction — et
  trier une tranche déjà triée ne coûte presque rien, le tri détectant les
  suites ordonnées.
- **L'APPARTENANCE et l'URGENCE ne se mesurent pas de la même façon.** La
  demande de la caméra découpe un disque de cellules autour de l'œil et les
  classe par urgence. J'avais fait les deux avec la même mesure — la distance
  de l'œil au centre de la cellule — et le premier test l'a démolie : avec un
  rayon de 0 et un œil près d'un coin, la cellule où l'on SE TIENT est à 0,707
  de son centre, donc jetée de sa propre demande. Et la conséquence générale
  est pire que le cas limite : découper sur la position EXACTE fait glisser
  l'ensemble demandé pendant qu'on marche à l'intérieur d'une cellule, donc on
  charge et on jette en continu — exactement le va-et-vient que le disque
  existe pour empêcher. L'appartenance se décide sur la grille de cellules
  (elle ne change qu'en franchissant une frontière), l'urgence sur la position
  réelle. Corollaire mesuré : un disque au lieu d'un carré, c'est 30 % de
  cellules en moins À HORIZON ÉGAL, et surtout un ensemble invariant par
  rotation — tourner sur place ne fait plus rien entrer ni sortir.
- **Un tri STABLE rend un départage inopérant, donc invérifiable.** Le
  comparateur de la demande départage les ex æquo sur `(z, x)`. La mutation qui
  retirait cette ligne survivait : sur une trentaine d'éléments le tri retombe
  sur une insertion, qui est stable, et les ex æquo gardaient l'ordre
  d'émission de `cellules_autour` — lequel est justement `(z, x)`. La ligne ne
  décidait donc rien, et l'ordre « garanti » reposait en fait sur un détail
  d'un AUTRE module, du genre qui se casse le jour où ce module change sans que
  rien ne le dise. Deux corrections, et il fallait les deux : tri INSTABLE pour
  que le comparateur décide seul, et le test porté à quelques milliers de
  cellules pour sortir du tri par insertion. Avant ça, « l'ordre est total »
  était une opinion.
- **Filtrer APRÈS avoir itéré rend quadratique — troisième fois.** `planifier`
  croisait la demande et la résidence avec un `contains` sur deux tranches.
  Mesuré : 0,04 ms à rayon 8, et **11,4 ms à rayon 40**, c'est-à-dire tout le
  budget d'image dépassé pour décider quatre-vingts chargements — et 40 chunks
  est une distance d'affichage ordinaire, pas un cas limite. Par ensembles :
  0,60 ms, × 19. Les ensembles ne servent QUE à l'appartenance ; l'ordre des
  deux listes vient des tranches d'entrée, sinon le hasard d'un `HashSet`
  donnerait deux chargements différents de la même scène.
- **La date d'un DOSSIER ne bouge pas quand on réécrit ce qu'il contient.**
  Une copie de travail qu'un `kill` laisse derrière ne se voit pas — elle vit
  dans le dossier temporaire — et elle pèse ce que pèsent les régions éditées :
  mesuré après une séance, dix-sept mégaoctets en dix-sept dossiers. Le
  balayage se fie donc à l'ÂGE, faute de savoir détecter un processus vivant de
  façon portable (la limite de `session.lock`, déjà payée). Sauf que j'avais
  écrit, dans le commentaire qui justifiait le seuil de 24 h, qu'« une édition
  réécrit des régions dans la couche, donc rafraîchit sa date ». Mesuré, c'est
  FAUX dans les deux sens : réécrire `region/r.0.0.mca` ne change ni la date de
  la racine, ni celle de `region/` — un dossier ne voit passer que les
  créations et les suppressions d'ENTRÉES. Une séance ouverte depuis plus d'un
  jour et toujours en train d'éditer se serait donc fait effacer sa copie de
  travail par n'importe quelle autre instance, c'est-à-dire toutes ses
  opérations non écrites, le seul endroit du programme où elles existent.
  L'âge se mesure sur le fichier le plus RÉCENT de l'arborescence. Corollaire
  sur les tests : la fixture ne datait que le dossier, donc elle verrouillait
  le critère cassé — deux mutations (la date de la racine, la date la plus
  ancienne) passaient au vert. **Un raisonnement écrit dans un commentaire n'a
  pas été mesuré** : celui-ci était faux le jour où je l'ai écrit.
- **Un disque plein sort par le compilateur, pas par le programme.**
  `LLVM ERROR: IO failure on output stream: No space left on device` en plein
  `cargo build`. La cause n'était ni le code ni la machine : `target/debug`
  pesait 26 Go, dont **8,4 pour le seul `incremental`**, qui est un cache pur et
  se régénère à la demande. Un `target/` qu'on ne vide jamais finit par coûter
  la séance ; l'effacer est gratuit, et la première chose à faire avant de
  chercher plus loin.
- **Des coordonnées de démonstration écrites en dur mentent poliment.** Le
  contour de sélection de la capture était cadré à y = 64..97, une hauteur de
  surface vanilla ; la fixture de BUILD vit autour de y = −10. Le contour était
  donc HORS CHAMP, et l'image restait une image parfaitement plausible — c'est
  « une absence ne se voit pas », appliqué à ce qui sert à montrer que ça
  marche. Ce qu'une capture met en scène se DÉRIVE des bornes de ce qu'elle
  vient de charger.
- **Un budget qu'on estime AVANT de mesurer invente un facteur.** Le poids
  d'une cellule résidente, c'est ses sections plus son maillage — et le
  rapport entre les deux vaut 0,022 sur du terrain contre 1,18 sur du bâti,
  soit un facteur **54** entre les deux fixtures (`--example residence`).
  L'estimer à la pose, avant le maillage, aurait donc voulu dire choisir une
  des deux et se tromper d'un ordre de grandeur sur l'autre — c'est-à-dire sur
  Minefield, qui est du bâti. La pesée a lieu APRÈS le maillage, et l'éviction
  qu'elle déclenche est reportée à l'appel suivant : la payer tout de suite
  demanderait un second remaillage, donc une seconde recopie d'arène en
  O(scène), à chaque image d'un vol.
- **Une cellule MAIGRIT quand sa voisine arrive.** Ses faces de bord, jusque-là
  exposées à du vide, se retrouvent masquées. Ne repeser que les arrivées
  laisse donc chaque cellule inscrite au poids qu'elle avait SEULE — un
  surcompte durable, et une fenêtre qui tient une fraction de ce qu'elle croit
  tenir. Rien ne le dit de soi-même : la scène reste juste, la mémoire reste
  bornée, seul le chiffre ment. C'est l'égalité « ce que la fenêtre compte est
  ce que la scène porte, à l'octet près » qui l'attrape, et c'est pour ça
  qu'elle est écrite comme une égalité et pas comme un ordre de grandeur.
- **Corriger un poids n'est pas un accès.** La correction ci-dessus passe par
  `Residency::update`, qui ne touche ni à la récence ni à l'état. `insert`
  ferait remonter en tête une cellule que personne n'a regardée : dans un vol
  en ligne droite, chaque cellule est réchauffée par l'arrivée de la suivante,
  donc la traînée n'est jamais rendue et le LRU garde exactement ce qu'il
  faudrait lâcher. `edit` la marquerait modifiée, donc inévinçable pour
  toujours. Mesuré par mutation : remplacer `update` par `insert` passait les
  cinq autres tests — la comptabilité reste exacte, la scène reste juste,
  seul CE QUI est lâché change.
- **La zone d'OUVERTURE doit s'inscrire comme le reste.** Sinon elle n'est
  jamais évinçable : on ouvre un monde, on vole cinq mille blocs plus loin, et
  les chunks du départ restent en mémoire pour toujours — la fuite même que la
  fenêtre existe pour empêcher. Invisible tant qu'on ne regarde que ce qui
  ARRIVE, et c'est le défaut qu'on ne trouve qu'en se demandant ce qui entre
  dans la scène SANS passer par la porte qu'on vient d'écrire.
- **Un filtre juste à un niveau est faux d'un facteur mille à l'autre.** Pour
  retrouver ce qu'une cellule portait, la scène balayait la grille sur
  `adresse.0 == cellule.x`. Vrai au niveau CHUNK ; une cellule de RÉGION en
  couvre 32 × 32, donc 1 023 colonnes sur 1 024 seraient restées dans la
  grille pour toujours — et sans rien qui se voie, puisque l'affichage, lui,
  aurait été juste. Les adresses se déduisent de la GÉOMÉTRIE de la cellule,
  ce qui supprime au passage un balayage en O(scène × cellules) : la cellule
  sait ce qu'elle couvre, la grille n'a pas à le chercher.
- **Une boucle écrite dans un gestionnaire d'image n'est jamais vérifiée.** La
  jonction caméra → demande → fil → scène aurait naturellement vécu dans le
  `RedrawRequested` de la fenêtre : derrière un serveur graphique, donc jamais
  en intégration continue. Mise dans la bibliothèque (`tf-app/src/pilote.rs`),
  elle prend un œil et un regard — pas une caméra — et un test peut donc faire
  VOLER une caméra. Elle a trouvé trois défauts le jour même, tous silencieux,
  et qu'aucune des trois pièces ne pouvait voir seule (ci-dessous).
- **Redemander à chaque image annule le chargement en cours.** Le fil remplace
  sa file à chaque demande — c'est voulu, une demande neuve chasse la périmée —
  donc soixante demandes par seconde annulent soixante fois la région qu'il
  lit. Le monde ne se charge jamais, et le symptôme est le PIRE possible : la
  fenêtre répond et la machine a l'air occupée. La règle est dans `Suivi`
  (pur) : on ne redemande qu'en FRANCHISSANT une frontière de cellule, ou
  quand le fil est au repos. Mesuré par un COMPTEUR de lectures de `.mca` —
  une seule pour 326 images — et pas par un chronomètre.
- **Un budget plus petit que le champ de vision fait tourner la machine à
  vide.** Le LRU évince une cellule que la caméra REGARDE encore, la demande
  la redemande aussitôt, elle arrive, elle en évince une autre du champ.
  Mesuré : 180 évictions en 100 images sur une scène qui n'avance pas d'un
  bloc, sans fin. Ce que la caméra regarde est donc épinglé — le LRU ne prend
  que dans la traînée — et si le champ seul ne tient pas, on DÉPASSE le
  budget en le disant (`Ouvert::deborde`) plutôt que de tourner en rond : « le
  plafond est une CIBLE, pas une limite dure ». Corollaire attrapé par
  mutation : le champ épinglé se recalcule à CHAQUE image et pas seulement
  quand une demande part, sinon voler au-dessus d'un terrain déjà chargé ne
  l'actualise jamais et la mémoire ne redescend plus — un symptôme qui se lit
  « elle ne rend rien quand je ne charge pas », c'est-à-dire l'inverse de ce à
  quoi on pense.
- **Un canal de travail sans borne est une fuite de mémoire.** Le fil lit une
  région d'un coup et émet ses mille cellules ; l'hôte n'en intègre que deux
  par image, parce que la recopie d'arène est en O(scène). Mesuré sur un vol
  de soixante chunks : l'hôte recevait encore des cellules 300 images après
  s'être ARRÊTÉ, et les sections décodées s'empilaient dans le canal — hors de
  tout budget, puisque la fenêtre de résidence ne compte que ce qui est POSÉ.
  Le canal est borné (`sync_channel`) : le fil attend quand l'hôte est en
  retard, ce qui est exactement ce qu'on veut — ce qu'il aurait décodé en
  avance serait périmé au premier mouvement de caméra. Corollaire : un canal
  borné rend l'arrêt délicat, le fil pouvant être bloqué dans un `send`. On
  LÂCHE le récepteur avant de joindre, ce qui fait échouer son envoi ; sonder
  avec un délai aurait marché « presque toujours ».
- **Une mesure qui ne mesure rien a l'air excellente.** Le premier essai de
  `--example vol` rendait 0,01 ms par image : quatre cents images enchaînées
  sans attendre durent 4 ms en tout, et le fil n'avait pas eu le temps de
  lire une seule région. ZÉRO cellule posée, et le meilleur chiffre de tout le
  dépôt. Une vraie fenêtre attend la synchronisation verticale entre deux
  images — c'est pendant ce temps-là que le fil travaille. La mesure est
  cadencée à 60 images par seconde, et elle REFUSE de rendre un chiffre si
  moins de cent cellules sont arrivées : une prémisse se vérifie, elle ne
  s'espère pas. Une fois juste, elle a dit ce que personne n'avait mesuré :
  35 ms par image sur du bâti, 396 images sur 400 au-delà du budget.
- **Une recopie « seulement de ce qui n'a pas changé » reste une recopie de
  la scène.** Les arènes remplaçaient leurs tranches en recopiant les autres :
  juste, et en O(scène) — 35 ms par image de vol sur du bâti, qui
  grandissaient avec elle. La cause était un indice : le champ `section`
  d'une instance était le RANG de son lot, donc une section qui apparaissait
  décalait toutes les suivantes. Un emplacement STABLE par section a supprimé
  la raison de recopier ; les places libérées deviennent des trous que le
  shader rend dégénérés, et l'arène garde un seul appel de dessin. 35 → 2 ms.
- **Une somme préfixe dichotomisée tient avec des trous, à trois conditions.**
  La passe de modèles attribue chaque face à la DERNIÈRE pose dont le début la
  précède. Il faut donc (1) des débuts croissants sur tout le tableau, (2) des
  trous faits de poses vides, (3) un TERMINAL vide au bout de chaque place —
  sans lui, les faces en trop d'une fenêtre tomberaient sur la dernière vraie
  pose et dessineraient le modèle suivant de la table, un bout de chaise collé
  à un escalier. Avec les trois, recoller deux trous ne réécrit rien, et en
  couper un ne réécrit que le préfixe où la croissance casserait.
- **Recoller un trou à son voisin d'AVANT laisse l'ancienne entrée derrière.**
  Une place libérée était encore rangée sous sa première pose ; recollée au
  trou qui la précède, le résultat se rangeait sous la clé du trou, et la place
  morte survivait par-dessus. Tous les cas simples passaient — il fallait que
  le voisin d'avant soit libre. Attrapé par un VÉRIFICATEUR de pavage appelé à
  chaque pas d'une suite tirée d'une graine, qui dit quelle règle casse et où,
  là où la comparaison d'images ne disait que « index hors bornes ».
- **Un emplacement jamais rendu dessine juste et fuit.** Une section partie
  qui garde son emplacement ne change pas un pixel — plus rien ne le désigne —
  mais la table grandit d'une entrée par section JAMAIS vue, soit des millions
  sur un vol de huit cents régions. La mutation passait tous les tests de
  dessin ; celui qui la tue COMPTE : un emplacement par lot, et pas un de plus.
- **Un trou qui dessine se cache derrière le build.** Retirer la garde du
  shader des quads ne changeait aucun pixel : un trou y retombe sur la branche
  par défaut de `coin`, donc un vrai quad d'un bloc au coin de l'emplacement
  0 — posé sur la face d'un cube, puis au FOND de la scène vue de la caméra
  par défaut. Le test compare maintenant les images vues des deux côtés, sur
  une case laissée vide exprès. Deux angles morts de suite dans le même test :
  une image ne prouve que ce qu'elle MONTRE.
- **Un test aléatoire qui dure sept minutes ne vérifie rien de plus.** Des
  sections pleines faisaient des millions de faces par pas, chacune comparée
  dans un `Vec<u8>` alloué. La dynamique vérifiée — trous, découpes,
  recollements, réemplois — ne dépend pas du volume : des sections creuses et
  une clé sans allocation, 446 s → 8 s, et les six mutations meurent pareil.
- **Une marge « d'une case » élargie sur les trois axes remaille les
  diagonales pour rien.** Le mailleur ne lit que les six voisins par face ;
  une colonne qui arrive ne change donc que ses quatre voisines par face, et
  la boîte élargie en remaillait neuf. `sections_touchees` rend la CROIX :
  5 colonnes au lieu de 9, et 214 → 68 images sur 400 au-delà du budget. Les
  lectures de peau d'arête et de coin existent (`Opacite::vide`, `bouchee`),
  mais ce sont des sorties anticipées qui ne changent pas le résultat. **Le
  contrat est celui du mailleur d'aujourd'hui** : l'occlusion ambiante lira
  les diagonales, et le test qui croise la croix avec un remaillage complet —
  éditions tirées aux arêtes et aux coins, là seulement où croix et boîte
  diffèrent — rougira ce jour-là. Le remède sera `sections_autour`, pas un
  test qu'on fait taire.
- **L'O(1) amorti d'un `Vec` est un pic en O(scène).** Chaque pic de plus de
  quatre millisecondes des deux arènes était un doublement de capacité — 16 ms
  pour recopier 2,4 millions d'instances — et aucun n'était le tassement qu'on
  soupçonnait. Mesuré en instrumentant l'agrandissement, pas deviné. Une scène
  qui remplit son budget aurait figé l'image plus d'un dixième de seconde au
  doublement suivant. Les arènes sont rangées par PAGES (`tf_render::Pages`) :
  grandir ajoute une page, rien ne bouge, et le GPU se remplit page par page
  sans recoller un tableau contigu — ce qui referait exactement la recopie.
- **Un test sauté faute de donnée cachait une course.** Les tests de
  `chantier.rs` exigeaient `TF_PACK` et ne tournaient donc jamais ; branchés
  sur le codex écrit à la volée, deux à quatre sur neuf tombaient au hasard.
  Le fichier avait SON `Jetable`, nommé par le seul numéro de processus et
  l'étiquette : deux tests qui demandaient « codex » partageaient le dossier,
  et le premier qui finissait effaçait le pack de l'autre. Troisième fois du
  même piège — un nom unique à l'échelle du processus ne l'est pas. Il n'y a
  plus qu'un `Jetable`, celui de `commun`, et il porte un compteur.
- **Refaire la scène GPU à chaque arrivée, c'est renvoyer le monde.**
  `regarnir` reconstruisait tout — tampons remplis de la scène entière,
  pipelines recompilés, atlas remonté avec ses mips — à chaque image où une
  cellule arrivait. Invisible sur un rastériseur logiciel, et c'est pour ça
  que personne ne l'avait mesuré : `--example vol -- --gpu refaire` l'a
  chiffré à 18 ms par image en médiane sur du bâti, 56 au pire, et QUINZE
  gigaoctets envoyés pour un vol de 400 images. Les arènes savaient déjà ce
  qui avait changé ; `Scene::synchroniser` s'en sert : 0,4 ms, 196 Mo.
- **`write_buffer` passe AVANT les commandes de sa soumission.** Un tampon
  qui grandit recopie l'ancien dans le neuf par une copie GPU ; si cette
  copie part avec le dessin, les écritures de l'image — exécutées au début
  de la même soumission — sont écrasées par l'ancien contenu. La copie est
  donc soumise SEULE, avant toute écriture. Un test fait grandir et réécrire
  en place dans la même synchronisation, et c'est la mutation qu'il tue.
- **Un tampon plus grand que son contenu ment à `arrayLength`.** La passe de
  modèles dichotomise ses poses jusqu'à `arrayLength(&poses)` ; un tampon
  qui a grandi d'avance porte au-delà des zéros, que la recherche prend pour
  des poses. Liées à leur taille EXACTE, et reliées quand leur NOMBRE change
  — pas seulement quand le tampon grandit. Les deux mutations passaient tous
  les tests tant que les tampons grandissaient pile à la taille demandée :
  il a fallu une petite croissance, qui laisse de la marge, puis des poses
  DANS la marge. Et, encore, une case (0, 0, 0) vide : c'est là qu'une pose
  de zéros dessine.
- **Un repli qui recharge la zone boucle dès qu'on streame.** Une texture
  plus grande que l'atlas le faisait « rebâtir » — c'est-à-dire recharger la
  ZONE. Sous le streaming, la zone rechargée ne contient pas la cellule qui
  avait amené la texture : l'atlas renaît au même côté, la caméra redemande
  la cellule, et tout recommence. Cinquante-trois rechargements en trente
  secondes sur le vrai codex, dont les crânes d'oiseau sont en 32 × 32 —
  attrapé en ouvrant la FENÊTRE, aucun test ne volait avec une texture plus
  grande. Le refus protégeait de « réécrire tous les pixels de l'atlas »,
  soit quelques mégaoctets ; il coûtait la zone, 867 ms sur du bâti, en
  boucle. L'atlas grandit maintenant sur place, et une arrivée ne peut plus
  recharger (`debug_assert` dans `integrer`). Le prix d'un repli se chiffre
  AVANT de le choisir.
- **L'identifiant 0 n'est pas l'air.** Le mailleur remplissait ce qui manque
  — section absente, chunk non chargé, indice corrompu — avec `0`, en le
  croyant l'air. Or `Interner::new()` part VIDE : 0 est le premier état
  décodé, `minecraft:deepslate` sur un monde 1.18. Un chunk non chargé
  devenait un mur de deepslate INVISIBLE : ses voisines perdaient leurs
  faces de bord, une save qui omet ses sections vides aurait perdu le dessus
  de ses builds, et le réticule s'arrêtait dans le vide au bord de ce qui est
  chargé. Aucun test ne le voyait : toutes leurs tables posent l'air en 0.
  Ce qui manque vaut maintenant `tf_mesh::ABSENT` (`StateId::MAX`), hors de
  toute table donc lu comme de l'air ; un test maille avec une table où 0
  est un bloc PLEIN. Deux tests en dépendaient sans le savoir — un trou au
  milieu du terrain devait faire BAISSER le nombre de quads, un petit disque
  devait peser sa part du grand — et ils avaient raison pour une mauvaise
  raison : une paroi qui manque allège la scène.
- **Une règle de lecture d'avant le streaming le trouait.** `remailler`
  retirait toutes les sections visées par une édition, puis ne relisait que
  celles de la ZONE d'ouverture — quand la zone était toute la scène, c'était
  juste. Sous le streaming, éditer là où l'on avait volé effaçait la cellule
  de la scène, et comme elle restait inscrite à la fenêtre de résidence,
  personne ne la redemandait : un trou définitif au premier geste d'édition
  loin du départ. On relit maintenant les visées dont la cellule est
  RÉSIDENTE, seulement elles — relire le reste ferait naître des sections
  qu'aucune éviction ne lâcherait — et on repèse ce qu'on vient d'éditer.
  Attrapé en cherchant pourquoi une mutation survivait : lire un morceau de
  code pour une raison fait trouver ce qu'il fait pour une autre.
- **Une voisine ne lit d'une section que l'opacité de la couche qui la
  touche.** La croix remaillait les quatre colonnes voisines de chaque
  cellule arrivée ou partie, quoi qu'elle porte à leur contact.
  `touchees_par_le_contenu` ne garde que les voisines dont la couche bordière
  a quelque chose d'opaque, relevé AVANT et APRÈS le changement — et après
  que la table a accueilli les états neufs, sinon un état jamais vu se lit
  « pas opaque » et la voisine garde sa face. Mesuré sur `Build` : 23 % de
  sections remaillées en moins, 9 % de maillage — modeste, parce que ce bâti
  touche ses bords partout ; un build entouré d'air, lui, n'en remaille plus
  une seule. Le test qui croise ce remaillage avec un maillage complet
  rougira le jour de l'occlusion ambiante, comme celui de la croix.
- **Une phase qui MONTE au fil d'un vol est un parcours de la scène.** Le vol
  par défaut ne remplit que 178 Mo : les phases `chantier` et `peser` y
  valaient 0,1 ms, donc rien. Au rayon 16, découpées par tranches de cent
  images, elles montaient de 0,1 à 0,5 et 0,4 ms à mesure que la scène
  grandissait — une liste de lots filtrée et retriée à chaque remplacement,
  et une pesée qui visitait tous les lots pour en trouver quelques dizaines.
  Au budget déclaré de 1,5 Go, plusieurs millisecondes par image. Une mesure
  prise à UNE taille de scène ne voit pas une pente ; une mesure découpée
  dans le temps, si. `tf_mesh::Maillages` tient le maillage par section :
  plat, 0,2 ms pour les deux.
- **Une région corrompue se lisait comme une région vide.** `tf_anvil::read`
  laisse vide un emplacement illisible pour sauver les 1023 autres — c'est
  voulu — mais sans le compter : un `.mca` abîmé s'affichait comme du vide,
  sans un mot. Il est compté (`Region::illisibles`), le bilan de lecture
  l'additionne, et le fil le DIT une fois par lecture. Vérifié au passage,
  parce que c'était la crainte : une région illisible n'est PAS relue en
  boucle — ses cellules reviennent vides et sont inscrites, deux lectures
  pour six cents images immobiles. Corollaire trouvé en écrivant le message :
  le compteur d'en-vol décomptait toute réponse, donc un message d'échec
  aurait fait croire le fil libre une cellule trop tôt, et la demande serait
  repartie chercher celle qui était encore en route.
- **Un maillage hors du fil s'applique dans l'ordre de DÉPART.** Chaque
  travail emporte un extrait de la grille telle qu'elle était à son départ ;
  appliqués dans l'ordre de retour, un vieux maillage revenu tard repasserait
  par-dessus un neuf — une cellule vidée se redessinerait pleine. Même
  raison, deux corollaires : une édition VIDE l'atelier avant de se mailler
  sur place, et un rechargement OUBLIE ce qui était en route. Aucun vol ne
  le vérifie sinon par chance : `retarder_le_prochain_maillage` force le
  retour tardif, `maillage_juste` compare la scène à un maillage complet de
  sa grille.
- **Une édition enfouie ne prouve rien.** La mutation « l'édition ne vide pas
  l'atelier » passait : le test posait de l'émeraude à y = −40, dans la
  pierre, et un bloc caché ne change aucune face visible — le vieux maillage
  posé par-dessus était identique au neuf. En plein ciel, elle meurt. Un test
  de maillage doit changer ce qui SE VOIT.
- **La réserve globale de `rayon` prend tous les cœurs.** Le maillage parti
  hors du fil principal y tournait sur quatre fils, plus le fil de
  chargement, plus le fil qui dessine : six pour quatre cœurs, et le fil
  principal perdait la main au hasard, au milieu de n'importe quelle phase —
  une synchronisation GPU de 0,4 ms en prenait 5,6 sans rien envoyer de plus.
  Mesuré avant d'écrire : `RAYON_NUM_THREADS=3` ramenait la médiane de 3,3 à
  2,7 ms et le p95 de ~9 à 5,4, pour le même nombre de cellules. La réserve
  du maillage (`reserve_de_maillage`) garde un cœur libre.
- **Réécrire les blocs sans l'éclairage, c'est laisser la lumière d'avant.**
  Le splice ne remplaçait que les champs de blocs : `SkyLight`, `BlockLight`
  et les `Heightmaps` décrivaient toujours l'ancien contenu. En jeu, une salle
  creusée sortait noire, un mur neuf ne portait pas d'ombre, la pluie
  traversait un toit posé — tant que le joueur ne modifiait pas un bloc à
  côté. Rien ne le signalait, et aucun test ne regardait ces champs : ils
  étaient « ce que le lecteur ne touche pas, donc ne peut pas abîmer ». On ne
  recalcule rien soi-même — ce serait réécrire le moteur d'éclairage du jeu
  pour se tromper là où lui ne se trompe pas : on lui DEMANDE de le faire,
  par ses propres mécanismes de chargement (`isLightOn` à 0, `Heightmaps`
  retiré), sur les seuls chunks dont les BLOCS changent. Le journal enregistre
  ces éditions avec les autres : annuler rend aussi l'éclairage d'origine.
- **Une copie qui garde l'`UUID` de l'original en perd UN des deux.** Le jeu
  jette au chargement toute entité dont l'`UUID` existe déjà, avec un simple
  avertissement dans son journal — donc l'original OU la copie, selon celui
  des deux chunks qui se charge en second. Une copie reçoit un `UUID` neuf,
  haché sur l'ancien et la position d'arrivée (rejouable, et deux collages
  identiques rendent les mêmes, que la pose remplace) ; un déplacement garde
  le sien, c'est la même entité.
- **Une entité accrochée suit le bloc qui la PORTE, pas la case où elle
  flotte.** Un cadre sur la face extérieure d'un mur occupe la case d'à côté,
  hors du bâtiment — parfois dans le chunk d'à côté. Choisir par la position
  laissait tous les cadres de façade derrière un mur déplacé ; d'où aussi une
  lecture qui déborde d'un bloc. Même règle, un cran plus loin, pour ce dont
  une entité se SOUVIENT : un lit suit s'il est dans la sélection, un poste de
  travail resté dans l'atelier d'en face non.
- **Le jeu n'écrit pas de chunk d'entités VIDE : il le supprime.** Poser la
  première entité d'un chunk, c'est en CRÉER un — et l'annuler doit le faire
  disparaître, pas laisser une coquille. Le journal ne savait parler que de
  chunks existants ; un chunk absent se lit maintenant comme un tampon vide,
  dans les deux sens.
- **Le rejeu était le seul chemin d'écriture qui ignorait les `.mcc`.**
  Trouvé en lui apprenant à créer des chunks : il ne résolvait pas le talon
  d'une charge déportée (l'annulation d'un chunk de plus d'un mégaoctet
  échouait) et n'écrivait pas le `.mcc` d'un chunk qui repassait au-delà (un
  talon vers un fichier absent : le chunk perdu). Chaque chemin qui écrit une
  région doit porter les deux moitiés ; un chemin de plus est un endroit de
  plus où l'oublier.
- **Une table indexée par la clé qui devrait être unique avale le doublon
  qu'on cherche.** Le test du déplacement relisait les entités dans une table
  par `UUID` : un déplacement qui aurait oublié de retirer l'original passait,
  la copie écrasant l'original DANS LA TABLE. Trouvé par mutation. On compte
  les vues, puis les clés, et on exige l'égalité des deux.
- **Une opération qui EFFACE puis colle doit savoir d'avance que tout peut
  arriver.** `//move` efface la source, puis colle ; un collage n'engendre pas
  de chunk. Vers du terrain jamais généré, le build disparaissait — mesuré sur
  le monde d'essai, « 2 coffres retirés, 0 posé » — sans erreur, parce que
  chaque passe avait raison séparément. La garde se décide sur l'extrait déjà
  en mémoire, AVANT la première écriture, et ne compte que les colonnes qui
  écrivent autre chose que de l'air : un extrait bordé de vide doit pouvoir
  déborder au bord d'un monde. Un chunk à charge vide compte comme absent,
  puisque le collage le saute.
- **Un lit déplacé restait inconnu du jeu.** `poi/` dit, section par
  section, où sont les lits, postes de travail, cloches et ruches — et à
  `Valid` = 1 le jeu lui fait CONFIANCE sans relire les blocs : un villageois
  se couchait là où le lit n'était plus. Même remède que l'éclairage : on met
  `Valid` à 0 sur les chunks dont les BLOCS changent, et le jeu refait la
  table au chargement en gardant les tickets des enregistrements encore
  justes. D'où `RapportRegion::chunks_blocs` — un biome ou une entité ne
  déplacent aucun lit. Corollaire trouvé par mutation : le test « un biome ne
  fait rien relire » tournait sur une fixture SANS biomes, donc son
  `//setbiome` n'écrivait rien et la prémisse n'était jamais en jeu. Il exige
  maintenant qu'un biome ait changé.
- **Écrire TOUT ce que la copie a un jour touché, c'est réécrire la partie
  d'avant.** `commit` recopiait chaque région que la couche portait, écrite
  ou non depuis. Écrire, aller voir en jeu, revenir éditer ailleurs, écrire
  encore : la seconde écriture remettait les régions de la première telles
  qu'avant la partie — perte silencieuse, dans le va-et-vient le plus
  COURANT. L'écriture n'écrit plus que ce qui attend, et une région que la
  save porte telle quelle QUITTE la copie (`rafraichir_regions`) : gardée sans
  travail, elle deviendrait un conflit le jour où le joueur y remet les pieds.
- **« À jour » se juge au CONTENU, pas aux octets.** Une annulation rend un
  chunk identique mais RECOMPRESSÉ : jugée aux octets, une séance « éditer
  puis tout annuler » survivait à la fermeture, et le jeu touchant ensuite la
  région fabriquait un conflit avec… rien. `meme_contenu` compare chunk par
  chunk, décompressé, et s'arrête au premier qui diffère — une région qui
  porte du travail coûte deux chunks. Le journal n'en souffre pas : ses
  empreintes portent déjà sur le contenu décompressé.
- **Des octets quelconques se lisent comme une région VIDE.** Les fixtures
  de `staging` étaient `vec![0; n]` marqué au premier octet : l'en-tête d'une
  région y dit « aucun chunk ». Dès que « à jour » s'est jugé au contenu,
  toutes les fixtures sont devenues identiques et neuf tests sont tombés — à
  raison. `commun::region_marquee` écrit une vraie région à charge
  INCOMPRESSIBLE, pour que les tailles comparées comparent encore quelque
  chose. Même chose pour une charge déportée : orpheline, elle ne compte pas
  dans le contenu, et un test qui n'en a que d'orphelines ne teste rien
  (`commun::region_deportee`).
- **Un enregistrement tronqué au bout d'un fichier en AJOUT SEUL empoisonne
  la suite.** La lecture s'arrête dessus, sans échouer — c'est voulu. Mais
  tout ce qu'on ajoutait DERRIÈRE lui ne se relisait jamais : la séance
  suivante perdait tout ce que celle-ci aurait fait. Il se coupe à la reprise
  (`lire_journal`), avant d'ajouter.
- **Une annulation qui échoue à mi-chemin doit n'avoir RIEN fait.** Écrite
  région par région, une annulation qui divergeait dans la deuxième avait
  déjà défait la première ; et le curseur du journal avançait même quand
  `rejouer` échouait, si bien que « refaire » réappliquait l'entrée par-dessus
  elle-même. `rejouer` calcule tout en mémoire avant d'écrire, et le moteur
  rend le curseur sur un échec. Le cas n'a rien d'exotique : une région relue
  depuis la save à la reprise diverge par construction.
- **Une dimension découverte par son dossier `region/` rate une couche qui
  n'a écrit que des entités.** `FsSource::dimensions` ne regarde que
  `region/` ; la reprise d'une telle couche la perdait, et la première
  lecture retombait sur la save. `dimensions_de` ajoute les trois vanilla
  d'office.
- **Une variable d'environnement VIDE n'est pas un chemin.** `XDG_DATA_HOME=`
  prise au mot rangeait les séances dans `titiforge/seances` RELATIF —
  c'est-à-dire dans le dossier d'où l'on avait lancé l'application, une
  séance différente à chaque raccourci. La règle XDG dit « vide = absente »,
  et c'est la seule sûre pour toutes les variables qu'on lit. Trouvé en
  lançant la vraie fenêtre sous Xvfb avec un `HOME` de test : aucun test ne
  touche aux variables du processus, que les tests partagent — d'où
  `racine_selon`, qui prend l'environnement en paramètre.
- **`versions/` dit qu'un launcher est passé par là, pas que le jeu y est
  installé.** Un launcher dont aucune version n'est téléchargée n'a aucune
  texture à donner ; choisi comme source d'assets, il faisait échouer
  l'ouverture — en laissant un dossier de séance vide, ouvert juste avant.
  `assets_par_defaut` écarte ce qui n'a pas de `.jar`, et un échec après
  l'ouverture de la séance la REFERME.
- **L'animation d'apparition d'egui rend une capture illisible.** La capture
  ne dessine que trois images ; une fenêtre egui y sort à mi-fondu,
  transparente sur la scène. `fade_in(false)` pour ce qu'on veut pouvoir
  regarder sans écran — et, dans la capture, `animation_time = 0` : une liste
  de propositions n'a pas de `fade_in` à régler, egui fabrique sa zone.
- **Un bloc TAPÉ était interné tel quel.** `minecraft:oak_stairs[facing=east]`
  — la syntaxe du jeu et de WorldEdit, celle que tout le monde tape — devenait
  un nom de bloc crochets compris, que l'écriture recopiait dans la save : un
  bloc que le jeu ne connaît pas, donc de l'air. Aucun test ne tapait autre
  chose que `minecraft:stone`. La règle « une seule clé dans tout le dépôt »
  valait pour ce que le DÉCODEUR produit ; rien ne l'imposait à ce qu'un
  humain écrit. `cle_de_bloc`, dans le normaliseur que personne ne peut
  sauter, et un refus qui nomme l'opération et le paramètre.
- **Une touche tapée dans un champ pilotait aussi la caméra.** Le gestionnaire
  de clavier de la coque ignorait ce qu'egui avait consommé : chercher
  « dirt » faisait filer la caméra à droite, Ctrl+Z dans un champ annulait
  l'OPÉRATION précédente, et Échap dans un champ QUITTAIT l'application.
  Invisible tant qu'aucun champ ne servait vraiment ; le sélecteur de blocs
  l'aurait rendu quotidien. Les appuis s'ignorent quand egui tient le
  clavier ; les relâchements passent toujours — sinon une touche de vol
  enfoncée avant le focus resterait tenue — et les modificateurs se suivent
  dans tous les cas.
- **La coque tournait les cases sans tourner les états.** Elle passait
  `regle: None` au moteur : un « Copier vers » tourné dans la fenêtre laissait
  chaque escalier dans son orientation d'origine, sans un mot — pendant que la
  ligne de commande, elle, le disait. Le moteur et la ligne de commande étaient
  testés ; la jonction de la COQUE non. Quatrième forme de « déclaré, branché,
  testé — et inatteignable » : les règles existaient, dérivées et vérifiées, et
  l'hôte qui compte ne les donnait pas.
- **Un test qui pend, deuxième fois — et dans un `Drop`.** Un moteur qui
  attend des règles qui ne viendront pas ne rend pas d'erreur : il attend. Le
  test ne rougissait pas, il pendait, au plus tard quand le `Drop` du moteur
  joignait son fil. Tout scénario où un fil peut attendre tourne dans un fil
  TÉMOIN à attente bornée — et une livraison abandonnée vaut « aucune règle »
  (`Livraison::drop`), pour que la faute ne soit jamais un blocage.
- **La pierre était « un état qu'on ne sait pas tourner ».** La table de
  rotation ne connaît que les blocs DÉRIVÉS, donc rendait `None` pour tout
  état sans propriété — pierre, terre, air. Le compte rendu de n'importe quelle
  rotation d'un vrai build (ligne de commande comme coque) annonçait donc des
  dizaines d'états « laissés tels quels », et noyait sous eux le seul qui
  comptait. Un état sans propriété est le même dans toutes les orientations :
  sa transformation est connue sans rien dériver. Aucun test ne le voyait — ils
  tournaient tous un seul bloc orienté, jamais un build avec de l'air autour.
- **Rejouer sautait en silence ce qu'il ne comprenait pas.** `rejouer`
  filtrait les correctifs de chunk et ignorait le reste : une entrée portant
  une correction d'un genre inconnu — écrite par une version plus récente, ou
  par un greffon absent — se défaisait À MOITIÉ, sans un mot, pendant que le
  journal affirmait depuis le début qu'on « refuse de l'annuler ». Trouvé en
  lui apprenant un genre de plus. Un `_ => None` dans un filtre est une
  décision : il faut qu'elle soit celle qu'on croit avoir prise.
- **`gained_focus` ne voit pas un focus donné avant l'image.** egui compare au
  focus de l'image PRÉCÉDENTE : un focus posé d'avance (la capture, un
  raccourci) ne « s'acquiert » jamais, et la liste de propositions ne
  s'ouvrait qu'à la première lettre. Elle s'ouvre tant que le champ a le
  focus.
- **Réestamper en entier vidait les coffres des joueurs.** La première mise à
  jour d'un composant réécrivait TOUTE la matière de la nouvelle définition
  sous chaque instance — le même monde à l'écran, et pourtant un coffre
  rempli dans l'une des vingt maisons revenait au contenu de la définition à
  chaque retouche de n'importe quel bloc. Une mise à jour n'écrit que ce qui
  CHANGE entre l'ancienne définition et la nouvelle, ancienne et nouvelle
  tournées par la MÊME règle — comparée non tournée, chaque escalier
  paraîtrait changé.
- **Deux copies du même coffre ne sont pas égales en octets.** Une block
  entity garde dans ses octets les coordonnées MONDE d'où on l'a prise, et
  l'ordre du ramassage suit le découpage en chunks. Comparer deux extraits
  pris à deux endroits disait « changé » pour une maison intacte, et la mise
  à jour réécrivait ses vingt instances. Ce qu'on compare se met d'abord sous
  forme CANONIQUE : coordonnées locales, entités triées.
- **Une action écrit au fil de l'eau ; son erreur ne défait rien toute
  seule.** Vingt instances s'écrivent l'une après l'autre : un échec à la
  douzième laissait les onze premières dans la copie de travail, sans entrée
  de journal — hors de portée de tout Ctrl+Z, et de quoi faire diverger celui
  des actions précédentes. Et ce n'était pas propre aux composants : un
  `//move` dont la copie refusait gardait sa source EFFACÉE, un `//set` sur
  deux régions sa première. `defaire_rapport` rejoue le rapport partiel à
  l'envers, par le chemin du Ctrl+Z ; ce qui peut être vérifié d'avance (le
  terrain sous chaque instance) l'est avant la première écriture. Un chemin
  d'erreur qu'aucun test ne prend n'existe pas : la panne se PROVOQUE.
- **Deux plafonds pour la même chose, l'un plus large que l'autre.** La
  copie accepte cinq cents millions de cases, le décodeur du document seize :
  un composant plus grand s'écrivait très bien, et la lecture SUIVANTE
  refusait le document — tous les composants du monde devenaient
  inaccessibles d'un coup. Ce qui s'écrit doit se relire : le plafond du
  lecteur s'applique à l'écriture.
- **Remailler l'UNION de ce qui a changé, c'est remailler ce qui est entre.**
  La réponse du moteur portait une boîte : exacte pour trois blocs posés,
  mais pour les deux bouts d'un `//move` de deux cents blocs, 196 sections
  remaillées et 225 chunks décompressés pour en garder onze — et le carré de
  la distance au-delà. Le rechargement de zone qu'on traquait était entré
  par la porte des BORNES, pas par celle du rechargement. Ce qui change se
  décrit en ZONES (une par chunk écrit, tirées des correctifs du journal),
  et une union ne sert qu'à borner chacune d'elles.
- **Une ligne qui passe derrière la caméra, le GPU la découpe — et le
  rastériseur ne s'en remet pas.** Le découpage au plan proche est exact,
  mais à 0,1 bloc de l'œil l'extrémité découpée d'une arête de `.mca` tombe
  des centaines de largeurs d'écran plus loin, et llvmpipe s'y perd de deux
  façons, mesurées sur la même arête en ne tournant que le regard : un
  escalier de marches de 64 pixels (14 842 pixels pour une ligne qui en fait
  288 — l'aplat rouge au bord d'une capture), ou RIEN (0 pixel pour 399). Le
  premier se voyait ; le second non, et la même capture avait perdu ses
  arêtes de `.mca` sans que personne le remarque — une ligne absente ressemble
  à rien du tout. Les lignes se découpent maintenant aux six plans, au
  processeur, en coordonnées homogènes (`Lignes::dans_le_champ`), à chaque
  dessin et pour les deux entrées de la scène : plus rien de ce qui part au
  GPU ne sort de l'écran. Et le plan lointain ne se vérifie pas en profondeur
  NORMALISÉE — hyperbolique, elle loge tout l'au-delà dans un millième : le
  test mesure la profondeur dans le monde.
- **Deux outils lisent le même `.schem` v2 de deux façons.** WorldEdit y
  écrit la position des entités dans le repère du monde copié, Litematica la
  lit relative au coin : un fichier « correct » pour l'un pose les entités de
  l'autre à mille blocs de là. On écrit le coin à l'ORIGINE, où les deux
  lectures coïncident. Une spécification ne dit pas ce que font les outils :
  les lecteurs et les écrivains de `tf-formats` suivent leur CODE, lu ligne à
  ligne.
- **Litematica réécrit la position d'un cadre, pas sa case.** `TileX/Y/Z`
  restent dans le repère du monde d'origine, et c'est la case qui décide où
  le jeu repose le cadre : lue telle quelle, elle l'envoie à des milliers de
  blocs de son mur. La case se RETROUVE depuis la position — la formule du jeu
  à l'envers, et la parité d'un tableau se lit dans la position elle-même.
- **Quelques octets peuvent annoncer une boîte de deux gigaoctets.** Une
  taille est un nombre dans un fichier ; la grille qu'elle fait réserver est
  de la mémoire. Un lecteur ne réserve qu'une fois que le fichier a montré de
  quoi la remplir — un varint par case pour Sponge, des régions qui
  remplissent leur boîte englobante pour Litematica.
- **Un `.nbt` de structure est une LISTE.** Mesuré : 6,9 s et 32,6 Mo pour
  12,6 millions de cases, contre 0,3 s et 1 Mo en `.schem`. Le format n'a pas
  été fait pour un build entier, et son plafond (128³) le dit au lieu de
  laisser l'utilisateur attendre.
- **Un masque appliqué AVANT un décalage mange la peau.** La passe de fluides
  tient ses cases par rangées de dix-huit bits, peau comprise ; décaler une
  rangée déjà réduite à ses cases INTÉRIEURES faisait lire du vide au voisin
  de bord, et toutes les faces ±X au bord d'une section sortaient fausses. Le
  masque s'applique au résultat, jamais à ce qu'on décale. Trouvé par le
  croisement avec une référence qui transcrit le jeu case par case et ne
  partage rien avec la passe — 252 616 faces sur soixante mondes. Un cas écrit
  à la main ne l'aurait pas vu : il tombe au milieu d'une section.
- **La règle par PALETTE ramenait le rechargement de zone.** Une section
  voisine « porte de l'eau quelque part » : gratuit à savoir, et sur `Terrain`
  vrai de toutes. La règle remaillait donc les vingt-six voisines de chaque
  édition — **60 sections au lieu de 11** pour les deux bouts d'un
  déplacement, le défaut même que ce dépôt traque, revenu par la porte des
  fluides. La surface ne lit qu'à UN bloc : on regarde la BANDE de la voisine
  qui tombe dans la boîte élargie d'un bloc, case par case, et seulement si
  sa palette porte un fluide. Un raccourci gratuit mais faux d'un facteur six
  n'est pas un raccourci.
- **Une section noyée rend un lot VIDE, pas `None`.** Rien qu'un fluide, et
  le même sur ses six faces : elle ne peut rien produire, et la sauter en
  O(1) évite trois passes pour rien. Mais la PRÉSENCE d'un lot ne dépendait
  jusque-là que de la palette de SA section ; la noyade, elle, dépend de
  celles des voisines — qu'une édition loin de leur frontière change sans
  faire remailler celle-ci. Rendre `None` aurait laissé la scène sans lot là
  où un rechargement complet en aurait mis un vide. Un raccourci doit rendre
  EXACTEMENT ce que le chemin lent rend, forme comprise ; et puisque le
  résultat est le même avec ou sans lui, c'est ce qu'il n'a pas LU qui prouve
  qu'il est pris — le test compte les lectures d'opacité.
- **Le codex des tests déclarait l'eau comme un CUBE.** Tous les tests de la
  coque tournaient donc avec une eau opaque : la passe de fluides n'y voyait
  que de l'eau contre de l'air, et `Terrain` — qui en sème dans chaque
  section — ne découvrait jamais la roche autour. Déclarée comme le jeu la
  livre, sans élément, elle a fait passer `Terrain` de 23 à 59,8 Mo résidents
  au vol : ses cases d'eau isolées découvrent chacune six faces de pierre.
  C'est le piège du pack de démonstration d'`ExeWorldEdit` — il doit
  reproduire le cas DIFFICILE — et c'est aussi un rappel que `Terrain` ne
  mesure pas le rendu.
- **La commande documentée faisait SAUTER le test qu'elle devait lancer.**
  `TF_PACK=../titisite/public/codex cargo test -p tf-assets --test codex_reel`
  : cargo lance un test depuis le dossier de SON crate, où ce chemin relatif
  ne désigne rien. Le test se disait « TF_PACK non défini » — il l'était — et
  passait au vert sans avoir rien lu, depuis toujours. Un chemin donné mais
  illisible fait maintenant échouer le test en le nommant, et un chemin
  relatif se lit aussi depuis la racine du dépôt, comme la documentation
  l'écrit. Un test qui ne tourne pas ne dit rien ; un test qui dit qu'il ne
  PEUT pas tourner alors qu'on le lui a demandé ment.
- **Un quart de chaque face n'a jamais été dessiné — depuis la première
  image.** Les deux shaders lisaient le numéro de sommet comme un coin, sous
  un commentaire qui parlait d'indices « 0, 1, 2, 2, 1, 3 » qu'aucun tampon ne
  fournissait : le second triangle recouvrait le premier, et le triangle
  entre les coins (0, 1), (1, 1) et le centre restait vide. Sur une face unie
  vue de loin, derrière le trou il y a une autre face de même couleur ; sur
  la première vraie capture, c'était un motif régulier de dents de scie
  sombres sur un socle de béton — que j'ai pris pour un DÉCOR. Aucun test ne
  mesurait la couverture d'une face : ils comptaient des pixels, comparaient
  deux rendus qui avaient le même trou, ou regardaient la couleur au milieu.
  Trouvé par un test écrit pour autre chose — le sens des textures —, parce
  qu'il posait une tuile à QUATRE quadrants et vérifiait seize points par
  face. **Un motif régulier sur une capture est un indice, pas un décor.**
- **Une texture unie ne dit rien de son SENS.** Le rendu posait `u` le long
  du premier axe du plan et `v` le long du second, sur toutes les faces :
  73 points faux sur 96 sur un cube non tourné — le nord d'un demi-tour, le
  sud et le dessous retournés, l'est et l'ouest couchés. Tous les tests
  employaient des tuiles unies, et la pierre, les planches, le béton sont
  presque symétriques. La règle du jeu attache chaque coin d'uv à un SOMMET
  (`FaceInfo`, `BlockFaceUV`), et elle se transcrit — elle ne se devine pas
  face par face dans un shader.
- **`uvlock`, dans 72 % des variantes tournées du pack, n'était lu nulle
  part.** Parsé depuis la phase 1, jamais passé au rendu : chaque escalier
  tourné montrait ses planches de travers. Transcrit de `recomputeUVs`, et
  vérifié par ce qu'il VEUT DIRE — une face aux uv par défaut reste alignée
  sur le monde — pas en relisant la transcription. Le jeu y retourne l'angle
  d'une face tournée même sans rotation de variante ; c'est gardé, et nommé :
  une propriété « l'identité ne change rien » était MON hypothèse, pas la
  règle du jeu, et le test qui la posait avait tort.
- **Un réticule au centre, dans un éditeur où la souris est libre.** J'avais
  repris la visée du jeu — le bloc au milieu de l'écran — alors qu'ici la
  caméra tourne à la molette enfoncée : la souris ne pilote pas le regard,
  elle MONTRE. Le premier essai sous Windows l'a relevé avant tout le reste,
  « la sélection se fait au centre de la caméra et non sur le curseur ». Un
  défaut s'y cachait : on attrapait une face au centre et on la tirait sous
  la souris — l'ancre et le glissement ne partaient pas du même rayon, et la
  face sautait de tout l'écart au premier mouvement. Aucun test ne pouvait le
  voir : tous visaient au centre, là où le rayon et la matrice du shader
  s'accordent PAR CONSTRUCTION. La mutation « tangente du champ entier au lieu
  de la moitié » passait ; seul un test qui projette un point par la matrice
  du shader et exige que le rayon lancé vers ce pixel repasse par lui la tue.
  Deux corollaires, qui viennent de ce que la souris QUITTE la scène pour
  atteindre l'interface : sur l'inspecteur, la visée se fige au lieu de
  s'effacer — le sélecteur de blocs propose le bloc visé en tête —, et le
  bouton « pipette » ARME la pipette au lieu de la déclencher, sinon il
  prendrait le bloc du bord de la scène.
- **Une opération qui SAUTE ce qui n'existe pas doit le dire.** Un chunk que
  le jeu n'a jamais généré ne s'écrit pas — on ne sait pas générer le
  terrain —, et `appliquer_region` le sautait sans un mot. Sur un monde neuf,
  un « Remplir » qui débordait de la carte s'arrêtait net au bord du terrain :
  1 220 856 blocs sur 3 719 352, et l'utilisateur a cherché une « limite de
  blocs sur le visuel ». Le compte (`chunks_absents`) se DÉDUIT de ce qui
  existe — chaque chunk de l'emprise est dans une seule région, et toute
  région présente est visitée —, donc il reste exact sur une sélection
  démesurée dont on ne visite que les régions présentes. Le cas TOTAL a
  attendu plus longtemps : une sélection tout entière hors de la carte
  n'écrit rien, donc passait par `Reponse::Rien` — « Remplir — rien n'a
  changé », qui se lit « c'était déjà ça ». Trouvé en écrivant l'essai du
  plafond d'un monde vide ; la raison y est maintenant aussi.
- **Une règle écrite pour le BORD de la carte vaut pour TOUT un monde vide.**
  « Un chunk absent se saute », « une région absente est le cas normal »,
  « un rayon qui ne touche rien ne vise rien » : trois règles justes au bord
  d'un monde de terrain, et qui rendaient le préréglage « The Void »
  inutilisable — rien ne s'y écrivait, rien ne s'y visait. On ne l'a pas
  traité en contournant chacune : `peut_creer` et le plan de référence sont
  les deux seuls endroits qui savent qu'un monde est vide. Et l'annulation
  d'une création rend l'ABSENCE, pas le chunk vide imaginé en route — sinon
  la région créée ne pourrait plus quitter la copie de travail.
- **Un glyphe que la police n'a pas s'affiche en CARRÉ — sans erreur.** Les
  flèches « → » de l'inspecteur, le « ▲ » de chaque avertissement de l'atelier
  et le « ✎ » de l'accueil se dessinaient « □ » depuis leur arrivée, sur
  toutes les captures : un carré se lit comme une puce, et personne ne l'a
  relevé. Vu en regardant de près une capture d'un monde vide. La police est
  celle d'egui par défaut ; `tests/glyphes.rs` lit les sources et lui demande
  chaque caractère non ASCII écrit entre guillemets. Remplaçants qu'elle a :
  « ➡ », « ↔ », « ⚠ », « ✏ », « ✔ », « ✖ », « ▶ », « • ».
- **Un chunk que le jeu n'a pas fini de générer n'est pas un chunk.** Au
  bord de toute zone explorée, le jeu laisse une couronne de chunks à
  mi-génération (`Status` = `noise`, `liquid_carvers`, `features`…) et
  REPREND leur génération quand un joueur approche : le bruit remplit ce qui
  est solide, les règles de surface changent en herbe la pierre qui voit le
  ciel, les grottes creusent, minerais et arbres se posent. On les affichait
  et on y écrivait comme dans les autres : un mur posé au bord d'un monde neuf
  serait ressorti en jeu couvert d'herbe et semé de minerai — sans rien de
  faux dans nos fichiers, ce qui l'aurait rendu introuvable. Trouvé en lisant
  le code qui saute les chunks ABSENTS, pas par un test : aucune fixture
  n'écrivait autre chose que `minecraft:full`. Pour le jeu ils n'existent
  pas ; ici non plus — ni affichés, ni écrits, ni copiés, et la garde du
  `//move` comme les entités d'un collage passent par UNE règle
  (`chunk_genere`). La liste nomme ce qu'on SAIT incomplet ; un statut
  inconnu reste fini, parce que le deviner incomplet cacherait le monde de
  quelqu'un.
- **Deux chemins de lecture, un seul savait lire un `.mcc`.** Les opérations
  résolvaient les charges déportées ; la lecture d'AFFICHAGE
  (`sections_de_si`) inflatait le talon vide et comptait le chunk
  « illisible ». Un bâtiment de plus d'un mégaoctet compressé — des coffres
  pleins, des centaines d'entités — disparaissait de l'écran en restant
  éditable. Et « illisible » recouvrait cinq causes sans en nommer aucune :
  le bilan dit maintenant POURQUOI (`Bilan::raisons`), chunk et cause, parce
  qu'un message sans raison ne laisse rien à vérifier chez l'utilisateur.
- **`egui::menu::bar` prend TOUTE la largeur de sa barre.** Posée au milieu de
  la barre du haut, elle a poussé dehors le commutateur de mode, le nom du
  monde et les boutons de droite — sans erreur, une absence de plus. Les menus
  gardent leur style dans une portée (`ui.scope`), sans la barre.
- **Deux polices se partagent la zone privée d'Unicode.** Pretendard y a 382
  glyphes, dont 145 aux codes mêmes des icônes Phosphor : « annuler » et
  « refaire » se dessinaient « ǒ ő ». Mettre Phosphor devant ne marche pas non
  plus, elle porte l'espace et les lettres de ses ligatures. Elle est RETAILLÉE
  à la zone privée (sa licence, MIT, le permet), et passe en tête de chaque
  famille sans prendre la place d'une lettre. Pretendard, elle, ne se retaille
  pas : sa licence réserve son nom.
- **Un contexte egui sans nos polices panique sur une famille nommée.** Les
  tests dessinent l'interface sur un contexte neuf : « FontFamily::Name("titre")
  is not bound to any fonts ». Une interface ne doit jamais tomber faute d'une
  police : `habit::suivre` pose les polices qui manquent, et les titres restent
  dans la famille du texte jusqu'à l'image suivante, où elles sont actives.
- **Les couleurs d'Apple ne tiennent pas 4,5:1 sur un panneau translucide.**
  Mesuré devant un ciel clair : le gris discret `#8E8E93` 4,4:1, le rouge
  `#FF453A` 4,3:1, le blanc sur le bleu système 3,7:1. D'où un gris un cran
  plus clair, le rouge à contraste renforcé, et DEUX bleus — celui qui se lit
  sur le fond, celui qu'on remplit — comme l'encre et le plein du site
  (`--accent-ink`, `--accent-fill`). Une couleur juste sur un fond opaque ne
  l'est plus sur la scène : le test mesure le fond COMPOSÉ.
- **Un littéral `1.0` passé à `Stroke::new` retombe sur `f32` par défaut**, et
  le compilateur (1.97) annonce que ce sera une erreur. `habit::TRAIT` est une
  constante typée.
- **Un tirage aléatoire n'approche jamais un cas limite.** Les tests de
  couverture des ensembles semaient trois mille cases sur des dizaines de
  sections : aucune section n'était jamais PRESQUE pleine. Deux mutations
  survivaient donc — « plus de 4 000 cases » pris pour « pleine », une boîte
  couverte « à une case près » prise pour couverte — et toutes deux font
  écrire la case qui manque, sans rien qui se voie. Même chose pour le plafond
  du pinceau : le test le réglait PILE sur le pire cas d'une empreinte, donc
  une vérification trop lâche (une section au lieu du pire cas) refusait au
  même instant que la bonne. Une section pleine moins une case, écrite à la
  main, et un plafond qui n'est pas un multiple du pire cas les ont tuées.
  Une fixture où deux règles coïncident ne les départage pas — troisième fois
  dans ce dépôt, après les coffres aux `y` croissants et le `//move` sans
  chevauchement.
- **Un chiffre de documentation se CALCULE, il ne s'estime pas.** L'en-tête
  de `trace.rs` annonçait qu'une sphère de pinceau de rayon 8 fait « 2 109
  cases mais 289 rangées » : faux des deux côtés, c'est 2 553 et 225. Un test
  relit maintenant les chiffres de la documentation dans le code.
- **Ce qu'une forme TIENT ne se recalcule pas par case.** Une sphère calculée
  case par case et la même sphère tenue en ensemble passent par les mêmes
  étages — 2 610 sections à l'étage palette, 1 026 à l'étage bloc — mais
  l'ensemble lit un bit au lieu d'une formule : 32,8 ms contre 60,7 (× 1,85,
  médiane de trois, `cargo bench -p tf-ops --bench etages -- _sphere_`). Et la
  lecture des bits n'a rien coûté aux formes calculées : 56,4 ms contre 55,8
  avant, A/B de deux binaires alternés.
- **Une touche se lit par sa LETTRE, un déplacement par sa PLACE.** Le vol se
  lit sur les codes physiques (ZQSD et WASD au même endroit) ; tout lu de la
  même façon, Ctrl + la touche marquée Z d'un clavier AZERTY est `KeyW` : la
  caméra AVANÇAIT au lieu d'annuler. Les lettres d'un raccourci se lisent donc
  sur la touche LOGIQUE, les chiffres sur la PHYSIQUE — sur AZERTY, la rangée
  du haut donne `&é"'` sans Maj. Et une touche prise par un raccourci ne part
  pas au vol ; son relâchement, si, sinon la caméra continuerait d'avancer.
- **Maj + clic pour ajouter à une sélection fait plonger la caméra.** C'est la
  règle de Photoshop, et ici Maj fait DESCENDRE, comme dans le jeu : la case
  visée filait sous le curseur avant le clic. Ctrl ajoute — la règle de Revit
  et de SketchUp. Le même conflit était déjà là sans que personne l'ait vu :
  molette + Maj faisait le panoramique ET descendait. Maj ne descend plus
  pendant que la molette est tenue.
- **Une touche tenue se répète, et un raccourci répété est une rafale.** winit
  renvoie l'appui à la cadence du clavier : Ctrl+F tenu aurait rempli la
  sélection en boucle, une entrée de journal par répétition. Seuls Annuler,
  Refaire et Retirer un point se rejouent (`Action::se_repete`) ; les autres
  sont PRIS sans être rejoués — sinon la répétition retomberait sur le vol.
- **Un champ qui porte deux nombres finit affiché pour l'autre.**
  `ResumeSelection::volume` valait le nombre de CASES d'une forme libre et le
  volume de la BOÎTE sinon. Chaque usage était juste dans son cas, et la carte
  affichait « 3 cases · boîte de 3 blocs » pendant que le verdict d'un
  `//move` annonçait « la boîte englobante (3 blocs) » pour une boîte de
  quatre. Deux nombres, deux champs : `volume` est toujours la boîte, `cases`
  le compte.
- **Un refus qu'on écrase par un compte se lit comme une réussite.** Combiner
  une boîte trop grande à des cases est refusé en l'expliquant — et la réponse
  de la baguette écrasait aussitôt l'explication par « n case(s)
  sélectionnée(s) ». `combiner` rend faux sur un refus et l'appelant s'arrête
  là ; deux mutants (ignorer le refus, prétendre réussir) le tiennent.
- **Un titre écrit en CAPITALES à la source ne redevient pas « Échanges ».**
  Les titres du site sont en petites capitales ; ceux d'une application
  d'Apple, en casse de phrase. Écrits « ÉCHANGES » à l'appel, le thème Apple
  aurait dû les défaire — sans dictionnaire, « SÉLECTION » ne redonne pas
  « Sélection » à coup sûr. Ils s'écrivent donc en casse de phrase, et c'est
  l'affichage du site qui capitalise (`Titres::Capitales`). Deux mutants
  tiennent la section : sans `to_uppercase`, le titre du site sort en casse de phrase ;
  sans le clic sur la rangée, une section ne se replie plus.
- **Un test de contraste qui mesure une paire que le code ne dessine pas ne
  prouve rien.** `tests/habit.rs` mesurait « texte sur élément choisi » à
  10,1:1 ; la case active de la barre de blocs et l'outil choisi du rail
  écrivaient l'ACCENT sur le voile d'accent — **3,0:1** en Graphite, une paire
  que rien ne mesurait. Vu sur une capture, pas par un test. Le test qui
  manquait lit la couleur dans l'image FAITE (`tests/interface.rs`) et la
  mesure sur le fond composé ; remettre l'accent le fait rougir avec le
  chiffre exact.
- **Une comparaison CANONIQUE ne voit pas ce que l'utilisateur LIT.** La
  fiche du type de mur décide « modifié ou pas » sur des gabarits NORMALISÉS
  — c'est juste, « oak_log » et « minecraft:oak_log » sont le même bloc. Les
  tests comparaient de la même façon, et trois mutations ont survécu : ne
  plus sauter une publication qui ne change pas le type, ne plus adopter la
  mise à jour revenue, un cadre décoché qui revenait au DÉFAUT au lieu du
  bloc choisi. La première réécrivait sous les doigts ce que l'utilisateur
  avait tapé, la deuxième laissait le champ dire autre chose que le
  document ; aucune ne changeait un VERDICT, donc aucune comparaison
  canonique ne pouvait les voir. Les tests qui les tuent lisent le TEXTE du
  champ. Ce qu'on décide se compare sous sa forme canonique ; ce qu'on
  affiche, tel qu'il s'affiche.
- **Un nom TAPÉ n'est pas une clé, même pour une simple recherche.** La fiche
  d'ouverture demande au pack si le bloc choisi se relie à ses voisins. Elle
  cherchait le texte du champ tel quel : « glass_pane », tapé sans espace de
  noms comme tout le monde le tape, n'était pas trouvé dans une table rangée
  sous `minecraft:glass_pane`, et la vitre se serait posée en POTEAU. Le
  moteur normalise par `cle_de_bloc` — la règle unique du dépôt — et c'était
  la recherche d'à côté qui ne le faisait pas. Attrapé par le premier test qui
  tapait le nom comme un utilisateur. Toute question posée au pack à propos
  d'un champ passe d'abord par `cle_de_bloc`.
- **Serrer au PAN n'est pas serrer au MUR.** Une ouverture déjà posée dont le
  type s'élargit se serre à ce que le mur offre — j'avais écrit « au pan »,
  ses deux bouts compris. Or les bouts d'un pan sont le carré d'un COIN,
  partagé avec le mur d'à côté : la fenêtre élargie aurait percé le voisin.
  C'est une mutation qui l'a montré — « ne pas serrer du tout » passait tous
  les tests, aucun ne faisant jamais déborder une ouverture. La pose refusait
  déjà de mordre sur un jambage ; le rendu suit maintenant la même borne, et
  les vitres aussi : la boîte seule ne le prouvait pas, il a fallu regarder
  les BLOCS du jambage.
- **Une liste de catégories recopiée à la main oublie la dernière venue.**
  Changer de monde faisait oublier au type de MUR et de DALLE en main leur
  numéro dans l'ancien document — et pas au type d'OUVERTURE, ajouté après :
  dans le nouveau monde, il désignait toujours le type n° 3 de l'ancien,
  c'est-à-dire n'importe quoi. Trouvé en ajoutant les toits, en cherchant
  tous les endroits qui énuméraient les catégories. La boucle porte
  maintenant sur `Categorie::TOUTES`, et un test vérifie que les QUATRE
  types en main oublient leur numéro.
- **Une branche qu'aucune donnée ne peut atteindre fait survivre sa
  mutation, et c'est la mutation qui a raison.** Le `facing` d'un toit
  départageait « plusieurs amonts » en cherchant celui dont l'opposé
  descend. Aucun test ne le voyait — parce que ça n'arrive JAMAIS : une
  distance de Tchebychev ne croît pas des deux côtés d'une case (son dehors
  le plus proche serait à la fois à l'est et à l'ouest), et une distance le
  long d'un axe monte puis redescend, sans creux. La logique est partie, la
  branche reste TOTALE — un repli, pas une panique. Même leçon que les
  verrous d'axe du pousser-tirer : la première question est « qu'est-ce que
  cette ligne achète ? ».
- **Une ligne de texte coupée par `\` dans un script Python perd sa barre.**
  J'écris les modifications de code par des scripts ; dans une chaîne Python
  ordinaire, `\` en fin de ligne est une continuation de PYTHON, consommée
  avant d'atteindre le fichier Rust. Le message d'avertissement des toits est
  sorti avec dix-huit espaces au milieu d'une phrase, sans erreur nulle part
  — le compilateur n'avait aucune raison de se plaindre d'une chaîne valide.
  Trouvé en relisant le texte affiché ; une recherche de longues suites
  d'espaces dans les littéraux n'en a pas trouvé d'autre. Une chaîne Rust
  écrite depuis Python passe par une chaîne BRUTE (`r'''…'''`) ou double sa
  barre.
- **Un geste dont on vérifie la FORME et pas le SENS.** Le pas de côté du vol
  était le côté GAUCHE depuis le premier jour : `D` allait à gauche, et le
  panoramique tirait le monde à l'inverse de la main. Le test disait « un pas
  de côté reste horizontal », ce qui était vrai. La faute est sortie en
  écrivant la vue en plan, par un test qui exigeait que le panoramique suive
  la main dans les DEUX vues. Un sens se croise à ce que l'écran montre — la
  base de la caméra —, jamais à une constante recopiée : `cote_droit` est la
  seule définition, et le test boucle sur quatre caps et quatre pentes.
- **Une coupe n'a pas besoin de géométrie : la surface du mailleur est
  FERMÉE.** La réponse attendue — calculer un couvercle pour chaque solide
  tranché — est une passe de plus, par section, à tenir juste à chaque
  remaillage et à chaque hauteur de coupe. Or sans coupe une
  face vue de dos ne gagne jamais le test de profondeur ; avec, elle ne se
  voit que là où la coupe a ouvert un solide. Peindre ces fragments-là donne
  le poché exact, au pixel près (mesuré sur un pilier : seize pixels, pas un
  de plus), pour quatre lignes de shader. Deux exceptions qui demandent leur
  ligne : un bloc PLAT, qui n'a pas d'intérieur, et l'eau, qui n'est pas un
  mur.
- **Vérifier une occultation depuis le CENTRE d'une case la fait cacher par
  ses voisines.** Le lasso décide qu'une case est vue si un rayon d'elle à
  l'œil ne heurte rien. Parti du centre, ce rayon traverse la case d'à côté
  dès que le sol est vu à plus de 45° : tout un sol pris en biais sortait en
  POINTILLÉS, une case sur deux, et l'image restait plausible — un lasso qui
  prend « une partie » ne désigne rien. La vérification part d'une FACE
  exposée, la plus franchement tournée vers l'œil d'abord, et c'est le test
  écrit pour le cas en biais qui l'a montré.
- **Un rayon de vérification qui dépasse l'ŒIL trouve le mur du DOS.** Dans
  une pièce, la marche prolongée au-delà de la caméra heurtait le mur qu'on a
  derrière soi : rien n'était jamais « vu », et le lasso ne prenait rien. La
  portée s'arrête à la distance de l'œil — en orthogonale, au plan de l'œil.
- **Un rayon qui ne touche rien coûte toute sa portée.** Un lasso sur un
  écran entier en biais prenait **3,1 s** : chaque rayon qui file dans le
  ciel marchait 2 000 blocs en lisant le monde à chaque pas. L'emprise de ce
  qui est plein (la boîte des sections qui portent autre chose que de l'air,
  1 à 2 ms) borne chaque rayon d'un bloc avant à un bloc après : **192 ms**,
  et les MÊMES cases, croisées sur quatre scènes. Corollaire : un plafond qui
  sert d'optimisation ne remplace pas le prédicat — l'emprise rognée à la
  coupe laissait passer une case au-dessus d'elle, et une mutation qui
  retirait la coupe du prédicat survivait derrière elle.
- **Des cases qui remplissent leur boîte REDEVIENNENT une boîte.** C'est
  voulu (`poser_cases`) : une sélection en boîte garde tous les gestes d'une
  boîte. Mais un test qui lit `e.cases` après un lasso RECTANGULAIRE sur un
  sol plat lit `None` et rougit sur du code juste. On compte une sélection
  par ce qu'elle COUVRE, jamais par la forme qui la porte.
- **Un filtre redondant par accident survit à sa mutation.** `restreindre`
  retire du presse-papiers les coffres hors de la forme ; le `//move` d'une
  forme ne les posait de toute façon pas — leur case est de l'air, que la
  pose saute —, donc le test du déplacement passait avec ou sans. Le filtre
  sert à la COPIE et à l'EXPORT : sans lui, un `.schem` annonce un coffre
  sur une case d'air, et le presse-papiers compte un coffre qu'il ne collera
  jamais. Une mutation qui survit dit parfois quel chemin la ligne protège.
- **L'air d'une forme n'est pas l'air de sa BOÎTE.** Un lasso copié porte de
  l'air hors de la forme — c'est ce que le résumé, une rotation et un export
  doivent voir. Mais « coller aussi l'air » l'écrivait : la statue entourée
  arrivait, et tout ce qui l'entourait à l'arrivée disparaissait dans un
  pavé d'air de la taille de sa boîte. Le presse-papiers du fil garde donc
  les cases hors forme (`Extrait::hors_forme`) ; coller avec l'air les rend
  TRANSPARENTES et ne saute qu'elles — la ruse du `//move`, et la même règle
  que le `structure_void` du jeu. Mon propre test affirmait l'ancien
  comportement (« la diagonale, et de l'air autour ») : un test écrit pour
  décrire ce que fait le code ne dit pas si c'est ce qu'il DOIT faire.
- **Un nom de bloc CALCULÉ peut ne pas exister.** L'essence `oak → spruce`
  appliquée à `dark_oak_planks` donne `dark_spruce_planks`, que personne n'a
  jamais dessiné — et le jeu remplace un identifiant de bloc inconnu par de
  l'air au chargement. L'écrire ferait disparaître tout le chêne noir de la
  sélection, sans un mot ni dans l'éditeur ni dans le jeu. Ce n'est pas un
  cas limite : c'est le PREMIER bloc qu'un exemple « chêne » rencontre, parce
  que `oak` est un mot de `dark_oak`. L'essence n'écrit donc que ce que le
  pack connaît, NOMME le reste, et refuse sans pack. Un bloc TAPÉ par
  l'utilisateur, lui, s'écrit comme il l'a tapé : c'est la règle de
  `//replace`, et deviner à sa place serait pire.
- **« La case a changé d'état » est le bon critère d'orphelinage pour un
  `//set`, et le mauvais pour un renommage.** Un panneau de chêne devenu
  sapin change d'état : la jonction retirait son texte, comme elle retire le
  coffre qu'un `//set` écrase. La règle reste à la jonction — c'est là qu'elle
  vaut pour toute opération —, et une opération qui ne change que le NOM d'un
  bloc le déclare (`garde_entites`). Le témoin est un `//replace` sur la même
  case, qui l'écrase ; la mutation qui rend `false` meurt sur lui. Garder une
  block entity n'est jamais destructif (le jeu jette celle d'un bloc qui n'en
  a pas) ; la retirer l'est toujours.
- **Une portée resserrée peut CACHER le cas qu'on teste.** La mutation
  « étage palette malgré une forme partielle » survivait : la sélection est
  resserrée sur la boîte de la forme avant de partir, donc une forme d'une
  tranche ne couvre jamais une section entière, et la branche fautive ne
  s'atteint pas. Il a fallu une forme dont la boîte EST une section — un
  damier — pour que la portée la couvre et qu'une case sur deux soit quand
  même dehors. Même famille que l'emprise du lasso qui masquait la coupe :
  une optimisation en amont rend une garde en aval invérifiable, et il faut
  un test qui passe À TRAVERS elle.
- **Une documentation qui annonce une garde ne prouve pas qu'elle existe.**
  L'en-tête de `moteur.rs` disait que chaque commande s'exécutait sous
  `catch_unwind`. Il n'y en avait aucun : la première panique d'une opération
  tuait le fil, et l'éditeur devenait inerte jusqu'au redémarrage —
  Appliquer, Annuler et Écrire répondaient « le moteur s'est arrêté ». Aucun
  test ne pouvait le voir, parce qu'aucun ne faisait PANIQUER une opération :
  la panne de la source en mémoire savait faire ÉCHOUER une écriture, pas la
  faire paniquer. Il a fallu lui ajouter ce mode (`Panne::paniquer`) pour que
  le test existe, et la mutation qui retire la garde meurt dessus. Un
  commentaire qui décrit une protection se lit exactement comme une
  protection.
- **Échap fermait l'éditeur.** C'est la touche qu'on presse par réflexe pour
  abandonner un geste, souvent deux fois : la seconde, sur rien, fermait la
  fenêtre. Rien n'était perdu — la séance garde la copie de travail —, mais on
  perdait sa vue, son outil et le fil de ce qu'on faisait. Aucune touche ne
  ferme plus ; Échap sur rien DIT où l'on ferme. Pas de Ctrl+Q : Q est une
  touche de vol au clavier AZERTY, et la cible est un clavier français.
- **Retirer la console de Windows rend MUETTE toute erreur de démarrage.**
  `windows_subsystem = "windows"` fait partir la fenêtre noire derrière
  l'application — et avec elle `eprintln!`, dont Rust jette les écritures
  sur un handle invalide sans rien dire. « Aucune installation trouvée »,
  « pas de pilote graphique » : l'application ne s'ouvrirait simplement
  pas, ce qui se lit « le .exe est cassé ». Les messages passent donc par
  `fatal`, qui ouvre une boîte de dialogue quand personne n'a de console et
  s'attache à celle du terminal d'où l'on a lancé (`AttachConsole`) — Rust
  relit le handle à chaque écriture, donc s'attacher APRÈS le démarrage
  suffit. Compilé et passé à clippy pour la cible Windows ; pas encore
  exécuté sur Windows.
- **Un masque d'état exact tapé SANS état ne vise rien, et réussit.** Le jeu
  écrit toujours `grass_block[snowy=false]` et les quatre propriétés d'un
  escalier ; nous, on n'écrit jamais un état par défaut. « Remplacer
  grass_block par dirt » — la première commande qu'un habitué de WorldEdit
  tape — partait donc au moteur, rendait « 0 bloc », et rien ne disait
  pourquoi. Pire quand le monde porte LES DEUX : des escaliers posés nus par
  titiforge et d'autres écrits par le jeu ; l'opération change les premiers,
  laisse les seconds, et a l'air de marcher. La fiche compte maintenant les
  états que le monde porte sous le nom tapé (`Nuancier::etats_sous_le_nom`),
  le dit avant l'application, et passe d'un clic à « Remplacer en gardant
  l'état », la même saisie gardée. Trouvé en relisant une ligne de
  `docs/ETAT.md` devenue fausse, pas par un test : une page d'état se relit
  comme du code.
- **Une panne qui frappe aussi le SECOURS ne teste pas le secours.** Pour
  faire échouer la seconde passe de l'extrusion, j'avais épuisé le BUDGET
  d'écriture de la source de test : la passe tombait bien, mais l'annulation
  de la première passe — qui écrit, elle aussi — tombait avec elle. Le test
  voyait la première passe restée en place et accusait `echouer` d'un défaut
  qu'il n'avait pas. La panne vise maintenant une RÉGION que la première
  passe n'a pas touchée : la seconde tombe, le secours passe, et c'est lui
  qu'on regarde. Une injection de faute se choisit pour ce qu'elle ÉPARGNE
  autant que pour ce qu'elle casse.
- **Un second filtre à l'écriture qui redit la lecture ne coûte que du
  code.** L'extrusion masquait ses écritures (« l'air seulement ») alors que
  ses colonnes venaient de lire de l'air dans la même copie, un instant plus
  tôt. La mutation « masque TOUT » survivait — à raison : rien ne pouvait
  avoir changé entre les deux. Le masque est parti, et le commentaire dit
  pourquoi, pour que personne ne le remette « par prudence ».
- **Un champ qui prend la main SOUS LE PLI de l'écran.** Ctrl+P ouvrait le
  rangement et donnait la main au champ du nom — dans une section que
  l'inspecteur montrait quatre cents points sous son bord, après l'historique
  et la fiche d'une opération. Le nom se tapait à l'aveugle et rien ne le
  disait ; tous les tests étaient verts, parce qu'un écran de test egui fait
  dix mille points de haut. Seule la CAPTURE l'a montré. L'inspecteur défile
  maintenant jusqu'à la section, et le test se fait sur un écran de 700
  points avec son TÉMOIN — le même écran sans Ctrl+P, où la bibliothèque doit
  être invisible ; sans lui, un écran trop grand ferait passer le test sans
  rien prouver. Corollaire egui : une zone défilante place son contenu AVANT
  de lire où on lui demande d'aller, donc un défilement demandé à l'image N
  ne se voit qu'à N + 2 — la capture fait trois passes depuis.
- **Les bornes d'un contour `ab_glyph` sont déjà RETOURNÉES pour l'écran.**
  `Outline::bounds.min.y` porte le HAUT du glyphe (le `y_max` de la police)
  et `max.y` son pied : la hauteur de capitale est `min.y − max.y`, et
  l'écriture « naturelle » la rendait négative. La garde `> 0` l'a
  transformée en refus bruyant — les seize tests du raster sont tombés d'un
  coup sur « n'a pas de « H » pour se mesurer » — au lieu d'un texte
  retourné ou d'une échelle négative qui aurait eu l'air d'un bug de
  placement. Une garde sur le SIGNE d'une grandeur qui ne peut pas être
  négative coûte une ligne et désigne la cause au premier essai.
- **Un seuil se teste sur la LARGEUR d'un trait, pas sur sa présence.**
  « Une case est pleine à la moitié » : ramené au quart, il passait tous les
  tests du texte — un « H » fait toujours sa hauteur, puisque ses bords
  hauts tombent PILE sur une rangée. Il a fallu une barre droite (le « I »
  de Pretendard, quatre côtés relevés dans le fichier) : une barre de w
  blocs couvre ⌊w⌋ ou ⌈w⌉ colonnes, et sur cent hauteurs elle tombe
  forcément là où un mauvais seuil en ajoute une et demie. Même famille que
  le centrage arrondi du mauvais côté, invisible tant que les lignes testées
  avaient toutes une largeur PAIRE : un cas de test qui n'exerce qu'une
  parité, qu'un seul côté de l'arrondi, ne tranche rien.
- **Un disque promené sur une pente n'est pas une route.** La coupe « à
  plat » s'écrivait naturellement comme un disque HORIZONTAL promené le long
  de la courbe. Calculé avant d'écrire la moindre ligne : au-dessus d'une
  colonne, toutes les positions du disque à moins de R contribuent, donc sur
  une pente de ½ un rayon de 2,5 balaie 2,5 blocs de dénivelé — trois blocs
  empilés là où une route en veut UN, et un remblai à la place d'une rampe.
  La coupe à plat est un PLAN discret : la normale du ruban, une épaisseur
  demi-ouverte égale à sa plus grande composante (un bloc par colonne tant
  que la pente reste sous 45°, un par rangée au-delà, donc d'un tenant), puis
  un stade dans ce plan. Et chaque case se juge contre le segment ENTIER :
  découpé en morceaux pour borner les boîtes à parcourir, le point le plus
  proche pris par morceau ajoutait des cases à chaque jointure.
- **Un plafond qu'aucune entrée ne peut atteindre ne se teste pas — il se
  paramètre.** « Chemin trop lourd » protège la mémoire : un tube de rayon 16
  sur 16 384 blocs fait π × 16,5² × 16 400 ≈ 14 M de cases, sous le plafond
  de 16,8 M. Le refus ne pouvait donc JAMAIS se déclencher avec les
  constantes du jour, et un test n'avait aucun moyen de le faire tomber : il
  aurait survécu à toute mutation, et le jour où une constante bouge, il
  serait faux sans que rien rougisse. `cases_plafonnees` reçoit le plafond ;
  `cases` lui passe la constante. Même famille que les longueurs NBT : un
  trait d'un bloc entre deux nœuds aux bouts du domaine aurait rangé des
  MILLIARDS de cases avant le moindre contrôle — la longueur se juge d'abord,
  de centre à centre, avant qu'une seule case existe.
- **Une borne qui dépend du réglage se teste AU réglage.** Le premier test
  des plafonds posait la même longueur limite à toutes les courbes ; la
  chaînette la refusait, et avait raison : à 20 % de mou, son câble atteint
  16 384 blocs dès une corde de 13 653. Puis, à 13 500 blocs de corde, elle
  pendait de près de quatre mille blocs — hors du monde, donc presque toutes
  ses cases rognées, et le compte attendu tombait. Deux échecs, deux fois le
  code juste et la prémisse fausse. La limite se calcule pour CHAQUE courbe,
  et un test de compte se place dans un monde assez haut pour ne rien
  rogner.
- **Une sonde dont les entrées sont des CONSTANTES mesure un autre
  programme.** Pour trouver où partaient les 4,8 s du plus lourd des tubes,
  j'ai recopié sa boucle dans un exemple, les deux bouts du segment écrits
  en dur : 0,8 s. La vraie fonction, sur le même segment et dans le même
  binaire : 2,8 s — et six fois plus lente à plat. L'optimiseur précalculait
  dans la sonde ce que la vraie fonction refaisait à CHAQUE case : deux
  racines et une division qui ne dépendent que du segment. Les sortir de la
  boucle était un pari sur l'optimiseur, et il était perdu ; la coupe se
  calcule maintenant une fois par segment (`Coupe`), avec une boucle par
  genre de coupe. Sous ce défaut il y en avait un autre, que le résultat ne
  pouvait pas montrer : les boîtes de deux morceaux voisins se chevauchent,
  donc chaque case s'insérait TROIS fois, et l'ensemble absorbait les
  doublons sans rien dire. Elle appartient au morceau où tombe sa
  projection, et un COMPTE d'insertions le tient (`insertions_du_tube`) —
  sans lui, retirer la règle ne rougissait aucun test. 4 790 → 642 ms,
  mêmes cases au bloc près, croisées au balayage case par case. Corollaire :
  la règle d'appartenance ARRONDIE au lieu du plancher ne perd une case
  qu'au grand rayon et sous un angle précis ; la géométrie qui la fait
  tomber a été CHERCHÉE par le calcul, pas devinée — deux essais à la main
  n'y étaient pas tombés, ni cinq des sept segments que le calcul a
  essayés.
- **Un repli qui se déclenche trop tôt se lit comme un repli juste.** Le
  dix-septième outil faisait passer le bas du rail SOUS les boutons de vue
  d'un écran de portable — vu sur une capture, invisible aux tests, dont
  l'écran fait dix mille points. Le rail se mesure maintenant avant de se
  dessiner (`MesureRail`), et la première règle défilait dès qu'un bouton
  touchait son plancher. Or en défilement l'écart tombe à son minimum : à
  760 points, le rail « défilait » en montrant TOUT, pendant qu'à 700 il
  cachait la pipette alors que serrer les écarts aurait suffi. Ce sont trois
  mutations du plancher, SURVIVANTES, qui l'ont dit — un défilement qui ne
  cache rien ne fait tomber aucun test. La règle : le bouton ne descend
  jamais sous le plancher, c'est l'écart qui cède, et l'on ne défile que
  quand plancher et écart minimal ne tiennent plus ; un test fige ce seuil
  À ÉGALITÉ (`defiler == !tient`), pas par un « assez haut ». Même famille :
  les marges d'un bouton de TEXTE du site (cinq points) ne veulent rien dire
  sur un bouton d'icône de taille fixe, et elles faisaient défiler le rail
  à 700 points.
- **Un carré de distance ne tient pas dans un `i64` aux bouts du monde.**
  Entre deux `i32` extrêmes, `x − départ` vaut jusqu'à 2³², son carré 2⁶⁴,
  et la somme de trois carrés 3 · 2⁶⁴ : le `r²` de la sphère du dégradé
  débordait — une panique en test, un dégradé faux en release, sans rien
  qui le dise. Trouvé à la RELECTURE, pas par un test : aucune fixture ne
  pose un départ à `i32::MIN`. Le test aux plafonds le fait maintenant, et
  la mutation « `r²` en `i64` » meurt. Une distance entre coordonnées MONDE
  se calcule dans un type qui tient son CARRÉ.
- **Un mélange et un dégradé ont la même valeur, pas le même sens.** Les
  deux sont une liste de `(poids, bloc)` ; dans un mélange l'ordre ne veut
  rien dire, dans un dégradé il est TOUT. Reprendre `Saisie::Melange`
  donnait un champ sans moyen de réordonner — une liste qu'on ne peut pas
  trier est une liste qu'on retape en entier pour déplacer un bloc.
  `Saisie::Bandes` porte la même `Valeur` et dessine des flèches : c'est le
  GENRE de saisie qui dit le sens, la valeur n'en donne que la forme.
- **Un serrage que les invariants rendent mort se montre par MUTATION, et
  se retire.** Quatre mutants du dégradé survivaient : borner la position
  au segment, `n == 1 ||`, un `.min(u32::MAX)` et un `saturating_sub`.
  Aucun test ne manquait — une position hors bornes passe déjà le premier
  ou le dernier seuil, et le reste découlait de `début ≤ u < fin`. Le code
  mort est parti, l'invariant est écrit à sa place, et les trente-neuf
  mutations suivantes sont toutes tuées. Un garde-fou qui ne garde rien
  laisse croire qu'un cas existe.
- **Un test à poids ÉGAUX ne peut pas voir une faute de PARTS.** Le
  passage du dégradé allait d'un centre de bande à l'autre : à largeurs
  égales, c'est la même chose qu'un passage centré sur le bord, et les
  vingt tests étaient verts. Le bruit, qui découpe par parts, l'a montré
  à la première bande étroite : « 1 de mousse pour 9 de pierre » donnait
  **30 %** de mousse en linéaire au lieu de 10, parce que le passage
  mordait autant sur la bande étroite que sur la large. Corrigé dans le
  dégradé lui-même — le bruit en hérite —, et tenu par un test à
  largeurs `[1, 9]` et `[1, 3, 2]`. Un test qui ne prend que des valeurs
  symétriques ne teste pas ce qui les distingue.
- **Un champ continu prend des valeurs ÉGALES.** Le perlin à l'échelle 1
  ne vaut que 17 valeurs distinctes, un bruit blanc une par case du
  réseau. Égalisé par rang, un plateau qui chevauche un seuil tombait TOUT
  ENTIER d'un côté : la part d'un bloc dépendait de l'échelle. Le plateau
  s'étale sur son intervalle de rangs par un hachage de la position, à sel
  figé — et la répartition reste rejouable.
- **`4 + 0,999 − 0,999` ne vaut pas 4.** Le test du bruit blanc visait le
  bord d'une case du réseau en écrivant `c + 0.999 - d` : évalué de gauche
  à droite, `(4 + 0,999) − 0,999` donne 3,9999999999999996, la case
  VOISINE, et le test accusait un champ juste. `c + (0.999 - d)` garde
  l'entier exact. Une expression flottante se parenthèse pour ce qu'elle
  doit tenir, pas pour l'œil.
- **Une dichotomie est une chaîne de chargements DÉPENDANTS.** Le rang
  dans 1 025 quantiles coûtait 24 ns par case — plus que le champ perlin
  qu'il départage —, parce que chaque comparaison attend la précédente :
  rien ne se recouvre. Un index de 4 096 seaux dit d'où partir, deux
  marches locales finissent, et le résultat est EXACTEMENT celui de
  `partition_point`, croisé sur six répartitions dont les pires (un point
  isolé loin des autres, des valeurs au ras des seaux). −21 % sur le
  perlin, −33 % sur le blanc. Une recherche dans une table FIGÉE se paie
  une fois, à la construction.
- **Une option qui ne traverse pas une PASSE ne se voit sur aucun monde de
  test.** La symétrie reconstruit les options de chaque passe ; perdre
  `compter` ou `seed` en route ne faisait rougir AUCUN des seize tests —
  ils posaient de la pierre, un bloc que nulle graine ne tire, et ne
  lisaient pas le compte. Trouvé par mutation (5 survivantes sur 61) : un
  mélange sous deux graines doit rendre deux mondes, la même graine celui
  d'une exécution directe, et le compte demandé doit revenir. Même famille
  que le normaliseur qui jette ce qu'il ne nomme pas : chaque recopie d'une
  structure est un endroit où un champ peut tomber.
- **Une phrase coupée en deux lignes de source peut garder le TROU.** Un `\`
  en fin de ligne, dans une chaîne Rust, mange le saut ET l'indentation qui
  suit. Passée par un outil d'édition qui l'a interprété pour lui, la
  coupure n'a laissé que l'indentation : cinq phrases de l'interface
  portaient une vingtaine d'espaces en leur milieu — trois dans la fiche du
  Dégradé, LIVRÉES, dont une bulle d'aide qu'aucun rendu sans survol ne
  montre, et deux dans la fiche neuve de la Symétrie. Ni le compilateur, ni
  rustfmt, ni aucun test ne regardait l'INTÉRIEUR d'une chaîne. Trouvé en
  écrivant le test de la fiche ; tenu par un test qui lit la source de
  toute la coque (`aucune_phrase_de_la_coque_n_a_de_trou`), fichiers de
  demain compris — vérifié en lui donnant un fichier troué à lire.
- **Un fichier rangé DANS la séance meurt avec elle.** Les vues d'un monde
  allaient vivre dans le dossier de sa séance, à côté de la copie de
  travail. Or `Seance::fermer` EFFACE ce dossier quand rien n'attend d'être
  écrit — c'est-à-dire juste après chaque « Écrire dans la save », au
  moment où l'on vient de finir un travail. Les vues seraient parties à
  chaque fois, sans un mot, et seulement chez qui écrit dans sa save :
  jamais pendant un essai. Vu en lisant `fermer` avant d'écrire la première
  ligne. Ce qui décrit un ENDROIT vit tant que le monde existe ; ce qui
  décrit un TRAVAIL vit avec la séance. Un test ferme une séance vide et
  relit les vues.
- **Un fichier qu'on n'a pas pu lire n'est pas un fichier abîmé.** La
  première version de `vues::lire` traitait toute erreur de lecture comme
  un contenu fautif : mis de côté, puis remplacé en partant par la seule vue
  principale. Sous Windows, un antivirus ou l'indexeur qui tient le fichier
  une fraction de seconde suffit, et des vues parfaitement bonnes
  disparaissaient. Un accès refusé n'est pas un contenu refusé :
  `Lecture::Inaccessible` laisse le fichier où il est, et la coque n'écrit
  plus rien par-dessus de toute la séance.
- **Une `egui::Area` neuve ne se montre pas à sa première image** : elle
  s'y MESURE, sans rien dessiner. Le test des onglets de vues cherchait
  leurs noms dans la première image, n'en trouvait aucun, et accusait
  l'interface d'un défaut qu'elle n'avait pas. Un test qui lit ce qu'une
  `Area` dessine passe d'abord une image d'échauffement.
- **Le texte et Échap dans la même image ne testent rien.** egui ôte le
  clavier au champ focalisé AU DÉBUT de l'image où arrive Échap
  (`Focus::begin_frame`) : le texte de cette image n'entre jamais, le champ
  garde l'ancien nom — et un Échap qui VALIDERAIT validerait l'ancien nom.
  La mutation « Échap valide le renommage » passait. Les touches arrivent
  dans des images distinctes, comme sous des doigts, et le test vérifie que
  le champ a PRIS le texte avant de presser la touche de fin.
- **`0.1 + 0.2` n'est un flottant difficile qu'en f64.** En f32 il vaut
  0,3 tout rond : la fixture censée exiger l'écriture qui se relit au bit
  près se relisait aussi bien à trois décimales, et la mutation passait.
  Dans la même fixture, la vue qui portait la borne haute du plan de
  référence la perdait en route — ajouter une vue fait retenir à l'active
  où l'on est. Une fixture construite par l'API qu'elle teste VÉRIFIE ce
  qu'elle porte : sinon elle s'érode sans que rien ne rougisse.
- **Une règle d'UN axe, étendue aux six sens, se trompe du côté NÉGATIF.**
  Le rognage de l'emprise du lasso était écrit pour la coupe de plan —
  « rien au-dessus de `y` », donc `max = ⌈y⌉` — et c'était exact. Étendu à
  toute coupe d'axe pour l'élévation, le côté négatif a pris
  `min = ⌊−d⌋ − 1` : une couche de trop, une fois sur deux (le regard vers
  l'est ou le sud). Aucun test de RÉSULTAT ne pouvait le voir — le
  prédicat de visibilité refiltre derrière, l'emprise n'en est qu'une
  économie, donc les cases rendues étaient justes et seul le coût mentait.
  Le test qui tranche est une ÉGALITÉ : une case est gardée si et
  seulement si `laisse_voir` la montre, pour les six normales, des
  distances entières et demi-entières, et des emprises déjà vides
  (`tf-render/tests/coupe.rs`).
- **Deux constantes indépendantes divergent — cinquième fois.** La mesure
  du rail réservait `BOUTONS_DE_VUE = 4` cases aux boutons de vue ; le
  bouton de l'élévation en a fait cinq, et rien ne reliait les deux. En
  Graphite, en Édition, à 480 points de haut, le dernier outil passait SOUS
  le premier bouton de vue — attrapé par `le_rail_ne_se_chevauche_jamais`,
  pas par l'œil. La constante dérive maintenant de `BoutonDeVue::TOUS`, et
  le test refuse aussi une icône qu'il n'attend pas : un bouton ajouté sans
  être compté est un échec, pas un chevauchement à la bonne hauteur.
- **Un test à un rayon par bloc ne voit pas ce que la diffusion rate.** Le
  test du lasso en élévation entourait cent blocs d'un pixel chacun : chaque
  bloc avait SON rayon semé, la diffusion n'avait rien à combler, et la
  mutation « les colonnes en plan seulement » — le lasso d'élévation par les
  rayons semés — passait. La couche que la coupe tranche n'est invisible à
  la diffusion que si les rayons sont plus LÂCHES que les blocs : un contour
  plus grand que le budget de rayons, ou une vue lointaine. Mesuré sur
  500 × 500 blocs d'un pixel : semée, la couche tranchée sort à
  **160 000 cases** — un par rayon, pas une de plus — contre 250 000 par
  colonnes, pendant que la façade, elle, sort entière par les deux chemins.
  Un chemin de repli se teste là où il SERT, pas là où il coïncide avec
  l'autre.
- **Le cas de test qui coïncide avec la faute ne la voit pas.** Une série de
  mutations sur l'élévation : treize survivantes sur soixante-seize, aucune
  n'étant un défaut du code — chacune un test qui ne prouvait rien sur sa
  propre règle. F5 depuis une élévation tournée vers le NORD et centrée sur
  une demi-couche : un plan qui forçait le nord en haut, ou se centrait sur
  l'image au lieu de la coupe, rendait exactement la même chose. « Quatre
  quarts d'un coup ne changent rien » passait avec `% 5` — quatre quarts
  sont l'identité pour les deux. L'annonce n'était testée que sur « nord »,
  qui ne s'élide pas : « le est » passait. Et le témoin d'épaisseur du poché
  ne voyait pas les blocs-modèles, dont la face de dos est toujours la
  leur. Le remède n'est pas un test de plus par règle, c'est un cas qui
  SÉPARE la règle de sa faute : une élévation tournée et poussée hors de sa
  couche, cinq quarts, l'est, la scène décalée d'un bloc.
- **Deux gardes pour une même borne : celle du dedans est morte.**
  `basculer_elevation` serrait le zoom avant d'appeler `VueElevation::vers`,
  qui le serrait aussi. Le second serrage ne pouvait jamais servir, donc
  aucun test ne pouvait le voir, et la mutation qui le retirait passait —
  le jour où un autre appelant aurait oublié le premier, plus rien ne
  bornait. La borne vit maintenant à UN endroit, celui que tout le monde
  traverse, et un test d'entrée de tout près l'exige. Refermé une seconde
  fois le jour même : `hauteur_au_pixel` bornait ce que `regler_niveau`
  borne déjà, et c'est encore une mutation survivante qui l'a dit.
- **Un cadrage qui ignore ce que la souris désigne cadre le VIDE.** F6
  depuis le vol se centrait là où le regard coupe le niveau — et, sans
  niveau, trente-deux blocs devant l'œil. Tous les tests passaient : chacun
  avait un niveau, ou un mur à moins de trente-deux blocs. La PREMIÈRE
  capture de l'élévation, la fixture vue à soixante-dix blocs sans niveau
  actif, est sortie VIDE — « rien, le rayon ne touche pas » — avec le
  bâtiment sous la souris. Le premier recours est maintenant le bloc que la
  coque vise déjà à chaque image ; le niveau et les trente-deux blocs ne sont
  plus que des replis. Corollaire : la capture vise AVANT de basculer, comme
  la fenêtre, sinon elle ne cadrerait pas ce que la fenêtre cadre. Un
  repli se teste là où il SERT, et l'image se regarde : c'est elle qui l'a
  trouvé, pas les dix-sept tests.
- **Un glisser se mesure depuis la PRESSION, pas depuis le glisser.** egui
  ne reconnaît un glisser qu'après quelques points de mouvement ; l'écart
  entre la souris et la ligne de niveau, pris à `drag_started`, perdait ces
  points — la ligne restait en arrière de la main. Pris à zéro, elle sautait
  SOUS la souris : de vingt blocs, de loin. Mesuré par le test de l'interface,
  une tête attrapée douze points sous sa ligne et tirée de quatre-vingt-dix :
  57 juste, 56 sans écart, 59 avec l'écart du début du glisser — les trois
  mutations se distinguent parce que la prise est à plus d'un DEMI-BLOC de
  la ligne. À sept points, les trois arrondissaient à 57.
- **Un texte se mesure à ses glyphes, pas à sa place.** La tête d'un niveau
  centrée sur sa ligne sortait 4,25 points trop bas au test : la boîte d'un
  texte d'egui est celle de ses GLYPHES, et le jambage de « y » la tire vers
  le bas. Ce qui se pose se mesure à la boîte qui le porte
  (`AreaState::rect`) ; le texte n'y sert qu'à dire qu'il est DEDANS.
- **Une image d'egui peut se jouer DEUX fois, et la première passe est
  jetée.** Une grille neuve fait rejouer l'image (`request_discard("new
  Grid")`) : mesuré, 31 passes pour 30 images. « Choisir par la couleur… »
  prenait sa demande de défilement par `mem::take` — consommée dans la passe
  JETÉE, sur une mise en page 42 points plus basse que celle qu'on voit, et
  l'assistant finissait 33 points AU-DESSUS du bord du panneau. Le test de
  l'interface l'a vu en listant la hauteur de chaque texte. Une demande qui
  dépend de la mise en page TIENT jusqu'à ce que son effet se voie ; un
  drapeau consommé dans le dessin peut l'être pour rien. La bibliothèque
  (Ctrl+P) a la même écriture et ne le montre pas : sous elle, rien ne
  laisse le défilement dépasser. **Le navigateur de projet a refait le
  chemin à l'envers** : sa garde survivait à la mutation qui la retirait,
  parce qu'aucun test ne jouait d'image JETÉE — en Édition, sous la Forme,
  sous le Dégradé, il n'y en a pas. Sous le Mètre, sa mesure posée, la
  grille est neuve : servie d'office, la demande laissait le titre hors de
  la vue, il ne se peignait même plus. Un test qui dépend d'une passe jetée
  EXIGE qu'elle ait eu lieu (`cumulative_pass_nr`), sinon il cesse de
  couvrir le cas sans le dire.
- **Réécrire `!(x > 0.0)` en `x <= 0.0` change ce que fait NaN.** Clippy le
  demande (`neg_cmp_op_on_partial_ord`), et NaN est faux dans les DEUX
  comparaisons : la mesure de couleur écartait une face d'aire indéfinie
  sans le dire, la forme « propre » l'aurait comptée, et une seule face NaN
  fait de la moyenne un NaN — un bloc qui ne se compare plus à rien, donc
  jamais proposé, sans un mot. Or le pack ne borne pas ses coordonnées : 1e39
  se lit en f32 comme l'infini. La garde dit ce qu'elle veut
  (`!w.is_finite()`), et un test lui donne une face NaN et une face infinie.
- **Trois copies d'un calcul d'adresse, et une seule sans garde.** Une
  hauteur de section se range sur un `i8`. Le lecteur de la scène et le
  prédicat du lasso refusaient ce qui dépasse ±2 048 blocs, `Grille::bloc`
  non : la case y = 4 100 se lisait dans la section de y = 4, et la visée
  comme la pipette relisaient un mur 4 096 blocs plus haut. Personne ne vole
  si haut, donc rien ne l'avait montré — c'est une question de VITESSE qui
  l'a sorti : les notes lancent jusqu'à deux cents rayons par image, la
  visée consultait la table de hachage de la grille à chaque case, et le
  pire cas coûtait 4,2 ms. Branchée sur le lecteur à mémoire d'une section
  (`Monde::solide`), 1,1 ms pour les mêmes 71 506 cases lues. Le calcul vit
  maintenant à un seul endroit (`adresse_de`, `tf-mesh`) : cinquième forme
  de « deux implémentations d'une même règle divergent », et cette fois les
  copies avaient divergé AVANT qu'on les regarde.
- **Un test qui s'arrête à un COMPTE de réponses mesure la vitesse du
  fil.** `une_demande_neuve_remplace_la_precedente` attendait autant de
  réponses que de cellules voulues, puis vérifiait que c'étaient les
  bonnes. Mais le chargeur achève la région qu'il lisait quand la demande
  change : ses cellules périmées entraient dans le compte, et la boucle
  s'arrêtait avant la dernière cellule courante. Rouge une fois sur la
  suite complète, jamais seul ; une pause de 5 ms entre les deux demandes
  le rendait rouge trois fois sur trois. Le test attend maintenant les
  CELLULES voulues, trente secondes au plus — ce qu'il veut dire, et non
  ce qu'il compte.
- **Une règle recopiée pour « dire avant d'envoyer » diverge le jour même.**
  La première fiche d'élément refaisait de son côté les refus du moteur —
  la catégorie, la baie d'une ouverture — pour éteindre « Appliquer » à
  temps. Elle avait oublié le seul refus qui n'existe pas à la POSE : une
  ouverture ne change pas de mur. Rien ne l'aurait montré à l'écran — la
  fiche n'a pas de champ pour l'hôte —, mais l'état aurait dit « modifié »
  pour une commande que le moteur refuse. C'est en dressant la liste des
  candidats du croisement, chacun joué par la fiche PUIS par le fil, que
  l'écart est sorti : sixième forme de « deux implémentations d'une même
  règle divergent », attrapée avant d'être commitée. Le refus vit dans UNE
  fonction pure du document (`verifier_modification`), que les deux
  appellent ; ce qui demande le monde (le terrain) ou un rendu entier reste
  au moteur, et le test l'ÉCRIT au lieu de le laisser découvrir.
- **Tirer les cases est juste pour les blocs et perd les coffres.** Une
  rotation libre se rééchantillonne en TIRANT : chaque case d'arrivée prend
  la case de départ qui contient l'image réciproque de son centre — aucune
  case d'arrivée n'est oubliée, donc aucun trou. Mais une case de départ
  peut n'être tirée par personne : mesuré à part, en flottants, sur 160 ×
  160 cases, **17 % à 45°, 13 % à 30°, 2,5 % à 10°**. Un bloc perdu laisse
  la place à son voisin et ne se voit pas ; un coffre perdu emporte son
  contenu, et dans une torsion, qui efface avant de reposer, sans un mot.
  Tiré deux fois, il le DÉDOUBLE. Les coffres se POUSSENT donc, eux seuls :
  là où arrive le centre de leur case, une fois, la plus proche case libre
  s'il y a collision. Les deux règles cohabitent dans la même opération
  parce qu'elles ne protègent pas la même chose.
- **Une marge de ±1 colonne autour de l'image des coins ne tient que près
  du monde.** La boîte d'arrivée se prenait sur l'image DIRECTE des coins
  de la sélection, élargie d'une colonne. Mais cosinus et sinus sont
  arrondis, `c² + s²` n'est pas `UN²`, et l'aller-retour du tirage
  s'écarte de l'axe d'un milliardième de la distance : un dixième de bloc à
  la bordure du monde, quatre colonnes au bout des entiers — là, des cases
  tirées tombaient HORS de la boîte vérifiée. Une marge qui tient « en
  pratique » est un pari sur l'endroit où l'utilisateur construit. La boîte
  est maintenant la préimage EXACTE par la réciproque du tirage, en
  rationnels sur 128 bits (`Axe::enveloppe`), et un test la croise case par
  case à ce que la rangée tire vraiment.
- **Un test qui lit une section sans la faire venir passe tant qu'elle tient
  à l'écran.** Celui du navigateur de projet lisait la section « Projet » là
  où elle était. Le remplissage a ajouté une opération au catalogue, donc une
  ligne à l'inspecteur, et la section — la dernière — est passée sous le
  pli : le test est tombé sans que rien ne soit cassé dans l'application. Il
  la ramène maintenant comme le menu la ramène (`montrer_projet`), et rend
  TRENTE images : le défilement d'egui est ANIMÉ, un dixième de seconde au
  moins, et une image sans horloge n'en vaut qu'un soixantième — une seule
  la laisserait à mi-chemin.
- **Un chiffre écrit dans une phrase se RECALCULE dans un test.** La fiche du
  pot annonçait « 220 Mo » pour sa portée la plus grande ; la garde du moteur
  en compte 226 (259³ cases de 13 octets — la marge d'une case comprise).
  Faux de 3 %, sans conséquence aujourd'hui, et rien ne l'aurait dit le jour
  où le plafond change. `la_plus_grande_portee_du_pot_passe_la_garde_du_moteur`
  calcule le chiffre par le descripteur du moteur et exige celui que la
  fiche écrit.
- **Un terme de série qu'aucun arrondi ne voit est un terme qu'on peut
  écrire faux.** La série du sinus allait plus loin que x¹³. À 45°, le
  premier terme omis vaut 2·10⁻¹⁴, moins d'un millième d'unité de la
  virgule fixe : la mutation de ses coefficients survivait à tout, et pour
  cause, elle ne changeait rien. Tronquée là où le dernier terme compte
  encore, la table rend la MÊME empreinte au bit près
  (`la_table_des_sinus_est_figee`) — c'est la preuve qu'on n'a rien retiré
  d'utile — et un test encadre l'écart au sinus de la bibliothèque par les
  deux premiers termes omis : un coefficient faux, un terme perdu ou de trop
  en sortent.
- **Un repère dont les deux bras se ressemblent ne distingue pas une rotation
  d'un miroir.** Le L du tampon montrait la case (0, 0) du plan, puis le bout
  de sa première rangée et celui de sa première colonne, à longueurs égales.
  Sur un plan carré de 2 × 2, le quart de tour et le miroir est-ouest
  envoient le coin au même endroit et ÉCHANGENT ses deux bras : deux poses
  différentes, le même dessin. `le_repere_distingue_ce_qui_bouge_les_cases`
  croise toutes les paires d'orientations — mêmes cases d'arrivée si et
  seulement si même repère —, et il est tombé dès sa première exécution. Le
  bras court ne fait plus qu'un demi-pas. Puis la première CAPTURE ne
  montrait pas le repère du tout : dans l'ambre du contour qu'il orne, vu de
  biais, il se confondait avec les arêtes du dessus — une vingtaine de
  tests verts, et rien à l'écran. Il porte maintenant les couleurs d'axe de
  SketchUp, rouge le x du plan et bleu son z, comme SketchUp dessine les
  axes d'un composant ; le test exige les couleurs, segment par segment.
- **« Rien n'a changé » a deux causes, et le message n'en connaissait
  qu'une.** Un collage qui n'écrivait rien disait « aucun terrain généré sous
  l'extrait ? » — vrai quand l'extrait tombe hors de la carte, faux quand le
  monde porte DÉJÀ ce qu'on pose. Avec un collage à la main, le second cas
  était rare ; avec le tampon, cliquer deux fois au même endroit est un geste
  normal, et le message accusait le terrain. Trouvé par un test qui tamponnait
  un plan identique à sa destination. Le compte rendu sait trancher
  (`RapportRegion::chunks_absents`) : il suffisait de le lire.
- **Une aire défilante imbriquée se TASSE quand l'inspecteur défile.** egui
  ne lui laisse que ce qui reste de la vue au-dessus d'elle — dans un
  inspecteur plus haut que l'écran, rien — et elle tombe à son plancher de
  64 points. La première capture de la nomenclature montrait DEUX lignes sur
  neuf ; l'historique avait le même défaut depuis toujours, et personne ne
  l'avait vu parce qu'on le regardait inspecteur en haut. Plancher et
  plafond égaux (`min_scrolled_height` = `max_height`), et un test qui
  compte les lignes à l'écran, l'inspecteur défilé jusqu'à chaque liste.
- **Une demande de défilement va à la première aire qui se FERME après
  elle.** egui la donne à la première `ScrollArea` qui se termine, « pour
  qu'elle ne fuie pas vers une autre ». L'assistant de dégradé, demandé
  au-dessus de l'historique, faisait défiler la LISTE de l'historique, et
  l'inspecteur ne bougeait pas ; la fiche d'un élément et le navigateur de
  projet, pareil — un défaut latent depuis leur écriture, invisible tant que
  l'historique était vide. L'inspecteur ne demande plus qu'à la FIN
  (`amener`), quand plus rien ne peut se fermer avant lui.
- **egui défile une image EN RETARD.** La cible demandée à la fin d'une image
  se pose au début de la suivante, APRÈS que son contenu a été placé : cette
  image-là montre encore l'ancienne place. « La place n'a pas bougé depuis
  l'image d'avant » se croyait donc servi juste avant que la liste arrive —
  mesuré : la demande retombait, et la section n'apparaissait qu'à l'image
  d'après, sauvée par la cible qu'egui gardait encore. Servie = DEUX images
  immobiles. Et une passe REJOUÉE (une grille qui se mesure) n'est pas une
  image : elle se compare à ce que l'image d'avant a laissé, jamais à la
  passe jetée — un test rejoue chaque image exprès.
- **La molette a de l'ÉLAN, et l'élan annule les demandes.** Un cran de souris
  (8 points ou plus) s'étale sur une vingtaine d'images, et tant qu'il roule,
  egui annule toute cible de défilement. Il roule même en BUTÉE : l'inspecteur
  ne bouge plus, l'élan continue — le test qui attendait « la position ne
  bouge plus » repartait trop tôt, et l'élan restant emportait la demande
  suivante dès que le contenu grandissait. La demande tient tant que sa place
  bouge, et le test GARDE l'élan au lieu de l'attendre : c'est ce que fait une
  main qui roule puis clique.
- **Une souris téléportée dans l'image du clic fait GLISSER ce qui est
  dessous.** egui donne le clic au bouton et le glisser à l'aire défilante
  sous lui ; arrivée de loin dans l'image même de la pression, la souris
  fait lire son saut comme un glisser : l'inspecteur défilait de 302,5
  points — exactement le saut —, et le test suivant cherchait ses lignes
  ailleurs. Une vraie souris ARRIVE, puis presse, puis relâche
  (`cliquer_a_la_souris`).
- **Un texte dessiné n'est pas un texte à l'écran.** Une liste défilante et
  le bas de l'inspecteur ROGNENT : egui émet encore la forme de la ligne
  coupée, et « la ligne est dans la sortie » passait pour une ligne que
  personne ne voyait. `textes_visibles` ne garde que ce qui tient ENTIER
  dans son rognage.
- **Une demande NUMÉROTÉE qui échoue doit répondre à SON numéro.** Une
  nomenclature ratée — presse-papiers vide, chunk illisible — revenait en
  `Reponse::Echec` anonyme : sans indicateur, rien ne se voyait. Le jour où
  la section a dit « relevé en cours… », la demande serait restée pendante
  pour toujours, et l'indicateur aurait menti. Le relevé rend un `Result`
  sous son numéro ; l'indicateur exige AUSSI le fil au travail, parce
  qu'une panique, elle, revient anonyme (`plantage`), et que la fixture n'a
  pas de fil du tout.
- **Une absence se vérifie là où une présence se VERRAIT.** Le test
  « l'invite disparaît quand la liste arrive » passait sous une mutation qui
  la laissait à l'écran : la ligne ajoutée au-dessus l'avait poussée sous la
  ligne de flottaison, et `vu` ne voit que ce qui est entièrement visible.
  L'assertion était vraie et ne prouvait rien. Avant d'affirmer qu'un texte
  n'est PAS là, on amène son emplacement à l'écran — c'est la mutation qui
  l'a montré, pas la relecture.
- **Un bouton éteint se teste à ce qu'il ne DIT pas.** « La sélection »
  devait être grisé sans sélection ; la mutation qui l'allumait survivait,
  parce que l'état refusait de lui-même la demande. Le clic ne changeait
  rien de visible — sauf le message, qui disait le refus. Le test pose un
  message témoin avant de cliquer et exige qu'il reste : un bouton éteint ne
  fait rien, et ne dit rien non plus.
- **Un pli qui s'ouvre SANS défilement sert la demande trop tôt.** Une
  section dépliée en bas d'un écran assez haut ne fait pas défiler : son
  TITRE ne bouge pas pendant les cinq images de l'animation, donc « deux
  images immobiles » était acquis au milieu du dépliement, et la fin de la
  liste restait sous le bord. La place suivie est la SECTION ENTIÈRE, dont
  le bas bouge tant qu'elle s'ouvre — et le test ne compte pas des images,
  il attend la demande servie.
- **Un cercle n'est pas un polygone posé sur sa courbe.** Soixante-quatre
  sommets arrondis sur l'anneau, rendus par la règle de la dalle, ne donnent
  pas le disque de WorldEdit : mesuré sur un portage des générateurs, de
  r = 2 à 48, **1 360 cases** d'écart sur les faces (12 sur 349 à r = 10, 84
  à r = 46), et le double sur l'anneau du mur — des cases en trop d'un côté
  de la courbe, des trous de l'autre : une tour ronde qui ne l'est nulle
  part. La figure se calcule en RANGÉES exactes, puis devient le polygone
  RECTILIGNE de son contour, marche par marche (`polygone_des_rangees`) :
  la dalle en redonne exactement les cases, le mur fermé exactement le
  bord, et `verifier` (`tests/figure.rs`) le tient à chaque rayon. Le prix
  est de quatre sommets au plus par rangée, d'où le plafond de 1 001 blocs
  de large — `POINTS_MAX` les tient tous.
- **Une opération qui écrit une bande paie sa BOÎTE si personne ne dit où
  elle écrit.** Une muraille autour d'une ville n'écrit que son tour, mais
  la jonction décompressait chaque chunk de la sélection pour y chercher ce
  qu'elle aurait à poser. Mesuré (`examples/suivre.rs`), une muraille
  carrée de 1 800 blocs de côté : **12 769 chunks décodés pour 448
  écrits**, 475 ms et 228 Mo de pointe. Ses colonnes se comptent
  maintenant rangée par rangée sur le seul tracé (`Champ::tuiles`), se
  posent une région à la fois (`bande_dans`), et chaque collage PROMET ses
  chunks à la jonction (`plan::Visee`) : 448 décodés, **176 ms, 96 Mo** —
  et la mémoire ne suit plus la longueur du tracé, elle tient une région.
- **Départager sur l'ARRONDI met des cases de l'autre côté du mur.** La
  distance d'une colonne au tracé s'arrondit au bloc, et deux tronçons y
  tombent souvent ensemble, un de chaque côté. Le premier gagnait : au coin
  du tracé `0,0 14,0 4,10`, la case (14, 1) est à 1,00 bloc du premier
  tronçon (à droite) et à 0,71 du second (à gauche) — elle prenait la
  colonne +1 du profil, celle d'EN FACE, à 2,41 blocs du bord que la vue
  dessine. Mesuré (`cargo test -p tf-ops --test suivre -- departager
  --nocapture`) : **21 858 cases sur 909 298 changeaient de côté, sur 155
  polylignes tirées au hasard de 200**. Les tests du moteur passaient — leur
  référence départageait de la même façon ; c'est le croisement avec
  l'APERÇU, calculé autrement, qui l'a montré. Le plus proche se choisit à
  la distance EXACTE (`Distance::avant` : parties entières des carrés, puis
  restes en produits croisés, 106 bits), et l'arrondi n'est plus qu'une
  garde de coût — il est monotone, donc un bloc de moins est toujours plus
  près. Corollaire, côté vue : dans un coin de moins de 90°, une case de la
  couche peut être à plus d'un bloc de sa ligne décalée, et l'aperçu ne
  promet de COUVRIR une couche que du côté où chaque coin s'ouvre d'au
  moins 90°.
- **Une division par une largeur connue seulement à l'EXÉCUTION coûtait au
  pack trois fois le dépack.** `pack` plaçait chaque indice par `n /
  par_long` et `n % par_long`, une division par indice : 7,6 µs par section
  de 5 bits, et c'était lui — pas la boucle de l'étage bloc — qui faisait
  l'essentiel d'une sélection bordée. Long par long, la largeur en paramètre
  de COMPILATION (seize instanciations, `format::sans_chevauchement`), les
  décalages d'un long ne dépendent plus les uns des autres : mesuré sur
  `cargo bench -p tf-ops --bench etages`, la sélection bordée 26,0 → 18,2 ms
  à elle seule, le mélange pondéré −10 %, le comptage −39 % (44,6 →
  27,2 ms). Croisé à toutes les largeurs au producteur indépendant de la
  fixture, troncature comprise.
- **Compter les entrées que le masque ACCEPTE, au lieu de celles qui
  CHANGENT.** L'étage palette comptait toutes les cases des entrées
  acceptées, y compris celles qui valaient DÉJÀ la cible :
  `//replace pierre,terre pierre` annonçait la pierre comme changée. Le
  monde était juste, le compte faux — et rien ne le voyait, parce qu'aucun
  test n'avait de cible déjà dans la palette. C'est le croisement au hasard
  du complément qui l'a trouvé, sur une autre opération que celle qu'il
  testait : **873 cases annoncées pour 813**. La table du masque devient
  celle des entrées qui changent, sans une allocation de plus.
- **Une largeur PLAFONNÉE cache sa propre frontière.** `bits_for` plafonne à
  12 bits, donc `bits_for(4097)` vaut encore 12. La première règle du
  complément — « la largeur déduite ne change pas avec un doublon par
  entrée » — acceptait donc une palette pleine de 4 096 entrées : le doublon
  avait l'indice 4 096, qui ne tient pas dans 12 bits et débordait sur la
  case voisine. Trouvé par un mutant SURVIVANT : la borne `4..=12` semblait
  redondante, et chercher pourquoi elle l'était a montré le trou qu'elle ne
  bouchait pas non plus. La règle compte des ENTRÉES (`palette + doublons ≤
  2^bits`), et elle exige aussi une largeur de départ JUSTE : sinon une
  section déjà fausse le restait sous une autre longueur — trouvé, celui-là,
  par le croisement de la règle à l'exécution à chaque largeur.
- **Un verdict qui annonce un étage que l'exécution quitte aussitôt.** Une
  sélection qui MANQUE la section — toutes les sections d'un chunk au-dessus
  et au-dessous d'elle — passait le verdict comme « étage bloc », puis
  `appliquer` rendait `Rien` sans rien lire. Personne n'en payait le prix,
  mais le bench comptait 1 696 sections « bloc » qui ne coûtaient rien, et
  un compte d'étages faux est exactement ce que le bench existe pour éviter.
  Le verdict dit maintenant `Rien`, et le croisement au hasard exige que le
  verdict SOIT l'étage pris.
- **Lire une case par `Section::get`, c'est payer deux divisions.** La peau
  d'un voisinage — 1 736 cases chez vingt-six voisines — passait par `get`,
  qui divise l'indice par une largeur connue seulement à l'exécution :
  mesuré, les deux tiers des 23,9 µs du remplissage, plus que toute la passe
  gloutonne d'un terrain. `Section::etats_des_cases` instancie la largeur
  comme le dépack, et la peau se lit bande par bande : 9,6 µs.
- **Soixante-quatre écritures dans le MÊME mot s'attendent.** La carte
  d'opacité faisait `bits[i >> 6] |= …` pour chaque case opaque : sur du
  sous-sol tout l'est, et chaque écriture attendait la précédente — 10 µs
  par section de terrain, deux fois ce qu'elle coûtait sur un bâtiment. La
  rangée se bâtit dans un registre, la carte se remplit après : 2,9 µs.
- **Une fusion qui balaie les cases VIDES pour trouver les pleines.** La
  gloutonne parcourait les 256 cases de chaque tranche non vide, jusqu'à
  96 tranches par section. Une occupation par rangée en bits, visitée par
  `trailing_zeros` : 22,8 → 12,3 µs par section bâtie, les mêmes quads dans
  le même ordre — croisé à la version d'avant, recopiée dans le test.
- **Un banc qui bâtit son voisinage à sa façon mesure sa façon.**
  `mailler_build` remplissait le sien chunk par chunk, la peau horizontale
  en air, chaque case de peau cherchant sa section dans une liste. Ses
  24 µs ressemblaient à ceux de l'application par coïncidence. Il passe
  maintenant par `Grille::voisinage` : ce qu'un banc mesure doit être le
  chemin de l'application, pas une copie.
- **Une image lente sous lavapipe n'est pas une image lente.** Toutes les
  images de vol au-delà de 6 ms étaient des images où un tampon GPU
  grandit : le fil principal y travaillait 0,3 ms, et `soumettre` de 5 à
  14 ms — le pilote logiciel exécute sur le processeur la copie GPU → GPU
  de l'ancien contenu, qu'une vraie carte fait de son côté. Un pic
  s'attribue image par image (`TF_PHASES=1`), jamais à la médiane.
- **Réinterner par NOM ce qui a déjà un numéro.** Le chargeur renumérotait
  chaque entrée de palette d'une cellule par son texte : un hachage de
  chaîne par entrée, un million par région bâtie, 48 ms sur son fil. Une
  table indexée par l'identifiant, réutilisée d'une cellule à l'autre et
  effacée seulement là où elle a écrit : 5 ms, la même numérotation.
- **Analyser deux fois les mêmes octets.** Décoder une entrée de palette —
  nom, propriétés, tri, clé — coûte 180 ns, et une région bâtie en porte un
  million pour 866 états. Les mêmes octets donnent le même état : l'interner
  retient ceux de chaque entrée déjà vue. Décoder une région bâtie, sur un
  fil : 194 → 108 ms.
- **Une table d'états remplie en parallèle numérote dans l'ordre où les
  fils FINISSENT.** Deux lectures du même monde n'auraient plus donné les
  mêmes identifiants. Chaque fil décode dans SA table, et la fusion reprend
  les chunks dans l'ordre : mêmes sections, mêmes numéros que la lecture
  séquentielle — croisé sur du terrain et du bâti, coupés de biais. Une
  région bâtie décodée : 495 → 119 ms sur quatre cœurs.
- **Estimer la part éligible d'un raccourci, c'est la mesurer.** J'attendais
  deux tiers des sections d'un dégradé dans une bande pure ; c'est un tiers,
  parce qu'un passage court du CENTRE d'une bande au centre de la suivante :
  trois bandes égales ne laissent pures que les deux moitiés extérieures.
  Mesuré : −19 % sur le plan, −7 % sur la sphère, là où j'annonçais le
  double. Le raccourci reste juste — il n'est simplement pas le gros poste.
- **Ce que la coque demande d'office se paie à chaque opération.** Le
  comptage exact est allumé par défaut, et il dépackait chaque section que
  l'étage palette venait de ne PAS dépacker : 27,9 ms pour un remplacement
  de 1,2. Compté sur les mots packés, seize cases à la fois par entrée
  changée (`Section::compter_marquees`) : 13,5 ms, au bloc près.
- **Deux champs pour répondre à UNE question finissent par se contredire.**
  « Quel outil décide de ce clic ? » se lisait `mode == Conception && outil
  == X` à vingt-cinq endroits. Le jour où un pinceau est devenu un outil du
  MONDE, chacun de ces tests aurait répondu faux, un par un. Une seule
  question, `Etat::outil_en_main`, et `tient(X)` pour la poser.
- **Changer de mode n'est pas changer d'outil.** Lâcher les points en
  attente à chaque bascule aurait fait perdre le mur qu'on traçait pour un
  coup d'œil au Monde ; ne rien lâcher aurait fait suivre un tirage sous la
  souris de l'autre mode. La règle : un changement de mode ne lâche que ce
  que la main TENAIT (`lacher_les_gestes`) ; seul un outil du même mode
  lâche les points de celui qu'il remplace (`lacher_l_outil`), et des points
  qui attendent n'agissent pas — ni Entrée, ni Retour arrière, ni les
  chiffres. Vingt-neuf tests décrivaient l'ancien modèle.
- **Une densité plus serrée raccourcit ce qu'un test croyait assez long.**
  Passé à l'allure dense de l'ardoise, le navigateur à douze niveaux ne
  remplissait plus la vue sous son titre, et ne pouvait plus monter en haut ;
  et le dernier texte d'une section en bandeau dépassait d'UN pixel sur la
  vue au-dessus du titre amené — faute d'air sous le contenu. Les deux se
  sont vus au test qui mesure, pas à l'œil.
- **Une touche tenue se lit dans l'état du CLAVIER, pas dans l'événement.**
  La molette portait `Ctrl` dans son événement ; egui ne lit les
  modificateurs que dans l'état que l'hôte lui donne. Un test qui ne pose
  que l'événement teste un clavier qui n'existe pas.
- **Garder l'atlas complet pour dessiner des icônes.** Il pèse 9 Mo sur le
  pack du serveur, mais 144 Mo pour un pack en 128 × 128, et il ne sert
  qu'une fois : les 2 447 icônes se dessinent en 270 ms dans un fil qui
  emporte l'atlas et meurt avec lui. Restent 10 Mo d'icônes. Et elles se
  rangent sous un NUMÉRO de génération, jamais sous une adresse : une table
  neuve peut réoccuper celle d'une table jetée, avec les textures de l'autre
  pack.
- **Composer face par face une couverture FRACTIONNAIRE laisse voir le fond
  à la jonction.** Les icônes mêlaient chaque face au pixel selon la part
  qu'elle en couvrait : à l'arête de deux faces rouges, chacune couvrait sa
  moitié, et le mur bleu de DERRIÈRE transparaissait à 20 %. Aucun test ne
  le voyait — ils lisaient des pixels loin des arêtes. C'est la mutation de
  l'ordre de peinture, survivante, qui a fait écrire le test d'une colonne
  entière, et lui qui a montré le défaut. Chaque échantillon se compose
  seul, puis ils se moyennent : 216 → 270 ms pour les 2 447 icônes, dans
  leur fil.
- **La fraction d'une coupe d'`egui_dock` est celle du nœud de GAUCHE**,
  quel que soit le nouveau : `split_left(racine, 0.80, …)` donnait 80 % à la
  colonne des OUTILS, et la vue en gardait 14 %. La documentation dit « la
  part de l'ancien nœud » ; c'est faux pour `split_left` et `split_above`.
  Vu à la première capture, qu'aucun test ne regardait — un test tient
  maintenant la largeur des outils par la grille.
- **JSON n'écrit pas l'infini.** Un nœud d'`egui_dock` qu'aucune image n'a
  posé garde `Rect::NOTHING` ; `serde_json` l'écrit `null` et refuse de le
  relire : une disposition FRAÎCHE s'encodait en un fichier que son propre
  décodeur refusait — donc, au lancement suivant, la disposition par défaut,
  sans un mot. Les rectangles se ramènent à zéro avant d'écrire
  (`rects_finis`) : ils se recalculent à chaque image.
- **Une zone d'egui qui couvre la fenêtre CONSOMME tous les clics.** egui-winit
  déclare « pris » tout ce qui survole une zone, et les fenêtres rangées en
  couvrent toute la surface : sans trou, plus un outil ne recevait de clic.
  La coque rend la souris à la scène là où la vue est DESSOUS et rien d'egui
  au-dessus (`vue_sous_la_souris`) — et laisse à egui un glisser qu'il a
  commencé.
- **Une cellule de grille d'egui fait quarante points d'office.** La grille
  des outils, à boutons de 34, débordait de sa fenêtre : la septième colonne
  coupée, sans erreur. `min_col_width` à la taille d'un bouton.
- **Deux vues dans UNE soumission voient la même caméra.** `write_buffer`
  ne s'exécute qu'à la soumission suivante : deux passes enregistrées dans un
  même encodeur liraient toutes les deux la dernière caméra écrite. Une
  soumission par vue (`dessiner_zone`), croisée au pixel par un test à deux
  caméras.
- **Des onglets qui débordent sans rien le dire sont des fenêtres perdues.**
  La barre de défilement des rangées d'onglets avait été coupée pour ne pas
  manger de hauteur ; à 1 400 points de large, « Échanges » et
  « Nomenclature » sortaient alors du bord de la colonne de droite, et rien
  ne disait qu'elles existaient — la molette les aurait ramenées, encore
  fallait-il le savoir. Vu sur la capture finale, pas dans un test : la
  barre n'apparaît que quand ça déborde, et elle reste.
- **Une valeur de propriété peut être NÉGATIVE.** La liane du serveur porte
  `left_level=-1`. La première règle du fichier embarqué, écrite d'intuition
  sur le vanilla (`[a-z0-9_]`), refusait la liste ENTIÈRE à la génération —
  heureusement au moindre doute plutôt qu'à moitié. Elle reprend maintenant
  celle de `cle_de_bloc`, et un test relit chaque valeur embarquée par
  `cle_de_bloc` : deux règles qui divergeraient proposeraient au Bloc actif
  un état que le champ refuse.
- **Une option de ligne de commande peut en cacher une autre.** `--rayon`
  (pour le rayon du catalogue) tombait avant le `--rayon` du chargement
  dans le même `match` : rustc n'a dit qu'« unreachable pattern », un
  avertissement, et l'ancienne option ne répondait plus. Renommée
  `--rayon-catalogue` ; un avertissement de motif inatteignable dans ce
  `match` est une régression, pas du bruit.
- **Un angle de variante peut être NÉGATIF.** Le prolongement nord du quart
  de bloc du serveur s'écrit `"x": -90` ; lu en entier non signé, il valait
  zéro, et le morceau se dessinait couché — sans erreur, un modèle parmi
  d'autres. `rem_euclid(360)`, et un test qui l'exige.
- **`tintindex` ne veut pas dire « teinté ».** Le jeu ne teint une face
  marquée que si un gestionnaire de couleur est enregistré pour le BLOC ; le
  quart de bloc du serveur porte la marque sur toutes ses faces, pierre
  comprise (171 modèles du codex). Teindre en herbe tout ce qui la portait
  rendait vert chaque quart de pierre qu'un lissage pose — vu sur la
  vignette de la fiche, pas dans un test. L'herbe est maintenant réservée à
  ce que le jeu teint d'herbe.
- **À occupation égale, le premier dans l'ordre ALPHABÉTIQUE n'est pas le
  bon.** Le quart de bloc déclare ses arêtes, puis ses `center_axis_*`, que
  le codex dessine avec le modèle d'une arête : trié par nom,
  `center_axis_y` passait devant `north_west` et le lissage aurait posé une
  barre au milieu de la case dans le jeu. L'ordre des états est celui du
  pack — les RÈGLES d'un `multipart` —, et le croisement au vrai codex le
  tient.
- **Un seuil atteint PILE n'est pas « au-dessus ».** La pente en formes à
  45° passe exactement sur les seuils des huitièmes (¼ et ¾ de case, au
  centre de chaque quart de colonne) ; `>=` les remplissait, et la rampe
  sortait en blocs pleins coiffés d'un quart de bloc — ZÉRO escalier sur une
  rampe de huit blocs, mesuré par `une_rampe_raide_s_habille_d_escaliers`.
  Sur le seuil, le huitième est à moitié plein : à égalité, la case la moins
  pleine, comme le choix de la forme. La documentation disait déjà « passe
  au-dessus » ; c'est le code qui ne le faisait pas.
- **Une propriété qui TOMBE peut changer la forme sans rien dire.** Repeindre
  une dalle verticale du serveur en andésite : la dalle du jeu ne déclare pas
  `vertical`, la règle des propriétés la laisse tomber — juste pour un nom —,
  et la dalle verticale devenait une dalle couchée. Garder une forme se
  MESURE : l'arrivant doit remplir les mêmes huitièmes, sinon la case reste
  et se nomme.
- **Borner l'écriture d'un relief aux CASES de sa forme.** Le relief en
  formes passait la forme du trait à l'écrivain du lissage, qui n'écrit que
  dans ses cases : un trait de pinceau — une couche au niveau du sol — qui
  élève de quatre n'aurait rien pu poser AU-DESSUS de lui. Pour le relief,
  la forme ne dit que QUELLES colonnes bougent (`cases_des_changements`).
  Trouvé en relisant, pas par un test : tous posaient le relief sur une
  boîte. `un_trait_de_relief_en_formes_monte_au_dessus_de_ses_cases` le
  tient.
- **Une boîte commune n'est pas une règle par colonne.** Le relief en formes
  bornait son écriture par la BOÎTE de ce qui change ; l'écrivain, lui, lit
  les quarts d'une colonne sur ses voisines, et au bord d'un ravin il
  descend dans la berge — aussi bas que la boîte, c'est-à-dire aussi bas que
  ce qu'une AUTRE colonne avait demandé. Trois mutations de la boîte
  survivaient : aucun test ne distinguait la boîte de ce qu'elle laissait
  faire. Les cases permises se calculent maintenant colonne par colonne
  (`cases_des_changements`), et `la_berge_d_un_ravin_ne_se_creuse_pas`
  comme `contre_un_mur_la_colonne_ne_grimpe_pas` la tiennent.
- **Un plafond compté dans la mauvaise unité ne se voit pas sous zéro.** Le
  serrage du relief en formes au haut de la sélection, oublié en blocs au
  lieu de 4 096ᵉ, valait « −20 » : au-dessus de toutes les hauteurs d'un
  monde de test, qui vit entre −64 et −1. La mutation survivait ; sur un
  vrai terrain à y = 64, le sol serait redescendu vers zéro. Un test au-dessus
  de zéro la tue.
- **Une rampe douce n'a pas d'escalier — c'est juste.** Une montée de 1/6
  s'habille de dalles seules : un escalier ne remplit trois quarts de case
  que d'un côté, il n'épouse qu'une pente raide. Le test qui exigeait des
  escaliers sur une pente douce se trompait de question.
- **`cargo test --workspace` s'arrête au premier binaire rouge.** Un test de
  couleur cassé par la correction des teintes a arrêté la suite au 66ᵉ
  binaire sur 170 : tout ce qui suivait n'avait pas tourné, et le résumé ne
  le disait pas autrement que par son silence. `--no-fail-fast` pour une
  vérification complète.
- **Une miette jetée est un trou.** Le choix de forme départageait une
  égalité vers la MOINS pleine — juste pour un terrain, où une miette de
  surface ne mérite pas un bloc. Sur un toit à croupe, l'arêtier demande
  « une dalle et un huitième » (la forme d'un escalier en coin) : la dalle
  gagnait, le coin perdait son huitième, et le ciel se voyait à travers.
  Mesuré sur le pack du serveur : 28 à 30 huitièmes perdus par toit à
  croupe, 16 cases vidées aux pointes ; la capture le montrait, aucun test
  ne le disait. L'habilleur fait maintenant monter de cran toute case qui
  perd un huitième, et le test d'étanchéité boucle sur chaque forme et
  chaque pente.
- **Un rendu qui lit le pack ne se rejoue pas.** Le rendu d'un élément typé
  doit redonner ce qui a été écrit, pour que « changer le type » n'écrive
  que la différence. Lire la famille d'un toit en formes dans le pack au
  moment du rendu l'aurait lié au pack du JOUR : un autre pack, et le
  redessin effaçait ce qu'il croyait avoir posé. La famille est FIGÉE dans
  le type (`FamilleFigee`), et sa re-dérivation est croisée à celle du pack
  pour chaque demande.
